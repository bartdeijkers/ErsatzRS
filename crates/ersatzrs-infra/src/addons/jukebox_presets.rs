//! Optional native presets shipped alongside the v7 jukebox manifest.
use super::{database_error, package_io_error, repository_error, AddonError, StagedAddonPackage};
use ersatzrs_core::repositories::validate_authored_graphics;
use ersatzrs_domain::{GraphicsElementConfig, GraphicsElementKind, TextGraphicsRenderer};
use tokio::io::AsyncReadExt as _;

pub(super) async fn install(
    transaction: &mut sqlx::Transaction<'_, crate::db::Db>,
    package: &StagedAddonPackage,
    previous: Option<&ersatzrs_addon_contract::AddonManifest>,
) -> Result<(), AddonError> {
    if package.manifest.jukebox_graphics.is_empty() {
        return Ok(());
    }
    if let Some(previous) = previous {
        for (role, current) in &package.manifest.jukebox_graphics {
            let Some(old) = previous.jukebox_graphics.get(role) else {
                continue;
            };
            if old.template == current.template {
                continue;
            }
            sqlx::query(
                "UPDATE GraphicsElement SET Config=json_set(Config,'$.template',?)
                 WHERE Config->>'$.template'=? AND Id IN (
                     SELECT GraphicsElementId FROM JukeboxTickerGraphic WHERE AddonId=? AND ?='ticker'
                     UNION ALL SELECT GraphicsElementId FROM JukeboxPackageGraphic WHERE AddonId=? AND Role=?
                 )",
            )
            .bind(&current.template).bind(&old.template)
            .bind(&package.manifest.id).bind(role)
            .bind(&package.manifest.id).bind(role)
            .execute(&mut **transaction).await.map_err(database_error)?;
        }
    }
    for (name, kind) in [
        ("song-title", GraphicsElementKind::Text),
        ("station-logo", GraphicsElementKind::Image),
        ("alternating-qr", GraphicsElementKind::Image),
        ("request-qr", GraphicsElementKind::Image),
    ] {
        let relative = format!("graphics/{name}.yml");
        // Stable across package snapshots and operator renames.
        let key = format!("addon:{}/{relative}", package.manifest.id);
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM GraphicsElement WHERE Path=?)")
                .bind(&key)
                .fetch_one(&mut **transaction)
                .await
                .map_err(database_error)?;
        if exists {
            continue;
        }
        let file = match tokio::fs::File::open(package.destination.join(relative)).await {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(package_io_error(error)),
        };
        let mut yaml = String::new();
        file.take(64 * 1024 + 1)
            .read_to_string(&mut yaml)
            .await
            .map_err(package_io_error)?;
        if yaml.len() > 64 * 1024 {
            return Err(AddonError::Validation(
                "jukebox preset exceeds 64 KiB".into(),
            ));
        }
        let mut element = crate::graphics_import::graphics_element_from_yaml(0, kind, key, &yaml)
            .map_err(|error| AddonError::Validation(error.to_string()))?;
        validate_authored_graphics(&element)
            .map_err(|error| AddonError::Validation(error.to_string()))?;
        // A preset can only use the operator's selected logo, the packaged font,
        // or the QR source already declared in the manifest.
        let supported = match &element.config {
            GraphicsElementConfig::Image(image) => {
                matches!(
                    image.image.as_deref(),
                    Some("{{ JukeboxLogoPath }}" | "qr:{{ JukeboxRequestUrl }}")
                )
            }
            GraphicsElementConfig::Text(text) => {
                text.renderer == TextGraphicsRenderer::Drawtext
                    && text.drawtext.font_file.is_none()
                    && text.include_fonts_from.is_none()
            }
            _ => false,
        };
        if !supported {
            return Err(AddonError::Validation(format!(
                "unsupported jukebox preset {name}"
            )));
        }
        if name == "request-qr" {
            // The v7 compatibility starter and the Image preset share one id.
            // Keep the existing binding if the operator customized it.
            let stock = stock_qr(transaction, package).await?;
            if let Some((id, original_name)) = stock {
                element.id = id;
                element.name = original_name;
                crate::repositories::upsert_graphics_element(&mut **transaction, &element)
                    .await
                    .map_err(repository_error)?;
                continue;
            }
        }
        crate::repositories::insert_graphics_element(&mut **transaction, &element)
            .await
            .map_err(repository_error)?;
    }
    Ok(())
}

async fn stock_qr(
    transaction: &mut sqlx::Transaction<'_, crate::db::Db>,
    package: &StagedAddonPackage,
) -> Result<Option<(i64, String)>, AddonError> {
    sqlx::query_as(
                "SELECT g.Id,g.Name FROM JukeboxPackageGraphic p JOIN GraphicsElement g ON g.Id=p.GraphicsElementId
                 WHERE p.AddonId=? AND p.Role='qr' AND g.Kind=2 AND g.Path IS NULL AND g.Config->>'$.template'=?
                 AND g.OpacityExpression IS NULL AND g.OpacityPercent IS NULL AND g.ZIndex=10000
                 AND g.Location=0 AND g.LocationX IS NULL AND g.LocationY IS NULL
                 AND g.HorizontalMarginPercent IS NULL AND g.VerticalMarginPercent IS NULL
                 AND g.Scale=0 AND g.ScaleWidthPercent IS NULL AND g.PlaceWithinSourceContent=0 AND g.EpgEntries=0",
            )
    .bind(&package.manifest.id)
    .bind(package.manifest.jukebox_graphics.get("qr").map(|qr| &qr.template))
             .fetch_optional(&mut **transaction).await.map_err(database_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::{load_installed_addon, persist_sideloaded_addon, tests::fixture_manifest};
    use ersatzrs_addon_contract::JukeboxGraphicStarter;

    fn fixture_jukebox_manifest() -> ersatzrs_addon_contract::AddonManifest {
        let mut manifest = fixture_manifest("org.example.addon.jukebox");
        manifest
            .capabilities
            .push(ersatzrs_addon_contract::AddonCapability {
                id: ersatzrs_addon_contract::CAPABILITY_JUKEBOX_VIEWER_V1.into(),
                options: Vec::new(),
            });
        for (role, template) in [("qr", "[Script Info]\nOld"), ("request", "Old request")] {
            manifest.jukebox_graphics.insert(
                role.into(),
                JukeboxGraphicStarter {
                    name: role.into(),
                    template: template.into(),
                },
            );
        }
        manifest
    }

    #[tokio::test]
    async fn jukebox_presets_upgrade_stock_graphics_and_preserve_operator_edits() {
        let temp = tempfile::tempdir().unwrap();
        let pool = crate::db::init(&format!(
            "sqlite:{}",
            temp.path().join("fixture.db").display()
        ))
        .await
        .unwrap();
        let graphics = temp.path().join("graphics");
        std::fs::create_dir(&graphics).unwrap();
        let mut staged = StagedAddonPackage {
            manifest: fixture_jukebox_manifest(),
            package_sha256: "package".into(),
            content_sha256: "content".into(),
            destination: temp.path().into(),
        };
        persist_sideloaded_addon(&pool, None, &staged, None)
            .await
            .unwrap();
        let initial = load_installed_addon(&pool, &staged.manifest.id)
            .await
            .unwrap()
            .unwrap();
        sqlx::query("UPDATE GraphicsElement SET Config=json_set(Config,'$.template','Edited') WHERE Name='request'")
            .execute(&pool).await.unwrap();
        staged
            .manifest
            .jukebox_graphics
            .get_mut("qr")
            .unwrap()
            .template = "[Script Info]\nNew".into();
        staged
            .manifest
            .jukebox_graphics
            .get_mut("request")
            .unwrap()
            .template = "New request".into();
        std::fs::write(
            graphics.join("song-title.yml"),
            "name: Song title\nrenderer: drawtext\ntext: Synthetic title\n",
        )
        .unwrap();
        std::fs::write(
            graphics.join("station-logo.yml"),
            "name: Logo\nimage: '{{ JukeboxLogoPath }}'\n",
        )
        .unwrap();
        std::fs::write(graphics.join("alternating-qr.yml"), "name: Alternating QR\nimage: 'qr:{{ JukeboxRequestUrl }}'\nopacity_expression: time_of_day_seconds % 30 >= 15\n").unwrap();
        persist_sideloaded_addon(&pool, Some(&initial), &staged, None)
            .await
            .unwrap();

        let stock: String =
            sqlx::query_scalar("SELECT Config->>'$.template' FROM GraphicsElement WHERE Name='qr'")
                .fetch_one(&pool)
                .await
                .unwrap();
        let edited: String = sqlx::query_scalar(
            "SELECT Config->>'$.template' FROM GraphicsElement WHERE Name='request'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(stock, "[Script Info]\nNew");
        assert_eq!(edited, "Edited");
        let song: i64 =
            sqlx::query_scalar("SELECT Id FROM GraphicsElement WHERE Name='Song title'")
                .fetch_one(&pool)
                .await
                .unwrap();
        sqlx::query("UPDATE GraphicsElement SET Name='My credits' WHERE Id=?")
            .bind(song)
            .execute(&pool)
            .await
            .unwrap();
        let previous = load_installed_addon(&pool, &staged.manifest.id)
            .await
            .unwrap()
            .unwrap();
        persist_sideloaded_addon(&pool, Some(&previous), &staged, None)
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM GraphicsElement WHERE Path LIKE 'addon:%'"
            )
            .fetch_one(&pool)
            .await
            .unwrap(),
            3
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT Id FROM GraphicsElement WHERE Name='My credits'")
                .fetch_one(&pool)
                .await
                .unwrap(),
            song
        );
    }
}
