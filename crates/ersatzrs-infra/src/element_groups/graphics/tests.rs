use super::*;
use ersatzrs_domain::{
    DrawtextGraphicsConfig, ImageGraphicsConfig, MotionGraphicsConfig, ScriptGraphicsConfig,
    StyleDefinition, SubtitleGraphicsConfig, TextGraphicsConfig,
};

fn graphic(config: Config) -> GraphicsElement {
    GraphicsElement {
        id: 21,
        name: "Evening".into(),
        path: Some("private/source.yml".into()),
        kind: config.kind(),
        config,
        ..Default::default()
    }
}

fn image(path: &Path) -> GraphicsElement {
    graphic(Config::Image(ImageGraphicsConfig {
        image: Some(path.to_string_lossy().into_owned()),
    }))
}

#[tokio::test]
async fn png_export_preserves_alpha_and_pixels_strips_metadata_and_checks_limits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private-source.png");
    let element = image(&path);
    assert!(describe(&element).await.missing);
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .add_text_chunk("Comment".into(), "private metadata".into())
        .unwrap();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[100, 200, 80, 120]).unwrap();
    writer.finish().unwrap();
    std::fs::write(&path, &bytes).unwrap();
    let info = describe(&element).await;
    assert!(info.portable && !info.missing);
    assert_eq!(info.images, 1);
    let exported = portable(element.clone(), 1024).await.unwrap();
    let (name, png) = exported.asset.unwrap();
    assert_eq!(name, "images/graphic-21.png");
    assert!(exported.element.path.is_none());
    assert!(!serde_json::to_string(&exported.element)
        .unwrap()
        .contains("private"));
    let Config::Image(config) = exported.element.config else {
        panic!("expected image")
    };
    assert_eq!(config.image.as_deref(), Some(name.as_str()));
    assert!(!String::from_utf8_lossy(&png).contains("private"));
    let (_, pixels) =
        crate::channel_package::png::decode_static_png(&png, png::Transformations::IDENTITY)
            .unwrap();
    assert_eq!(pixels, [100, 200, 80, 120]);
    assert!(portable(element.clone(), png.len() - 1).await.is_none());
    std::fs::write(&path, &bytes[..bytes.len() - 12]).unwrap();
    assert!(portable(element.clone(), 1024).await.is_none());
    std::fs::write(&path, b"non-image").unwrap();
    assert!(portable(element, 1024).await.is_none());
}

#[tokio::test]
async fn font_paths_become_names_without_bundling_font_or_yaml_files() {
    let directory = tempfile::tempdir().unwrap();
    let font = directory.path().join("Sample.ttf");
    let element = graphic(Config::Text(TextGraphicsConfig {
        text: Some("Now {{ MediaItem_Title }}".into()),
        renderer: TextGraphicsRenderer::Drawtext,
        drawtext: DrawtextGraphicsConfig {
            font_file: Some(font.to_string_lossy().into_owned()),
            ..Default::default()
        },
        include_fonts_from: Some("private/fonts".into()),
        styles: vec![StyleDefinition {
            font_family: Some("Example".into()),
            ..Default::default()
        }],
        ..Default::default()
    }));
    assert!(describe(&element).await.missing);
    std::fs::write(font, b"fixture").unwrap();
    let exported = portable(element, 0).await.unwrap();
    assert_eq!(exported.fonts, ["Example", "Sample.ttf"]);
    assert!(exported.asset.is_none());
    let body = serde_json::to_string(&exported.element).unwrap();
    assert!(!body.contains("private") && !body.contains(directory.path().to_str().unwrap()));
    assert!(body.contains("{{ MediaItem_Title }}"));
    let ass = graphic(Config::Subtitle(SubtitleGraphicsConfig {
        template: Some("[Script Info]\n[V4+ Styles]\nStyle: Default,Example,20\n".into()),
    }));
    assert_eq!(portable(ass, 0).await.unwrap().fonts, ["Example"]);
}

#[tokio::test]
async fn reject_unsafe_sources_scripts_and_credential_bearing_fields() {
    for path in [
        "https://example.test/asset.png",
        r"\\server\asset.png",
        "../asset.png",
        "{{ Source }}",
    ] {
        let element = image(Path::new(path));
        assert!(describe(&element).await.missing);
        assert!(portable(element, 1024).await.is_none());
    }
    for (source, missing) in [
        ("missing.lua", true),
        ("assets/short return bumper.Lua", true),
        ("return('setcolor blue')", false),
        ("return 'setcolor blue'", false),
    ] {
        let script = graphic(Config::Script(ScriptGraphicsConfig {
            command: Some(source.into()),
            ..Default::default()
        }));
        let info = describe(&script).await;
        assert_eq!(info.missing, missing, "{source}");
        assert!(!info.portable);
        assert!(portable(script, 1024).await.is_none());
    }
    let motion = graphic(Config::Motion(MotionGraphicsConfig {
        video_path: Some("missing.webm".into()),
        ..Default::default()
    }));
    assert!(missing_resource(&motion).await);
    for marker in [
        "Token = abc",
        "api_key: abc",
        "Bearer abc",
        "file:///synthetic",
        "https://example.test",
        r"Z:\fixture\example",
        "password=abc",
    ] {
        let mut element = graphic(Config::Text(TextGraphicsConfig {
            text: Some("Display".into()),
            ..Default::default()
        }));
        element.opacity_expression = Some(marker.into());
        assert!(!describe(&element).await.portable);
        assert!(portable(element, 1024).await.is_none());
    }
}
