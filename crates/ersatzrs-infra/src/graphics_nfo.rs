//! Read an item's registered local NFO as data, outside the graphics sandbox.
use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use quick_xml::{events::Event, Reader, XmlVersion};
use serde::Serialize;
use serde_json::{Map, Value};
use tokio::sync::Semaphore;

use crate::{db::DbPool, repositories::SqlxResultExt as _};
use ersatzrs_core::repositories::Result;

// Bound both the input and the number of tables created inside the 16 MiB Lua VM.
const MAX_BYTES: u64 = 512 * 1024;
const MAX_NODES: usize = 4096;
const MAX_DEPTH: usize = 24;
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);
static READERS: Semaphore = Semaphore::const_new(4);

#[derive(Default, Serialize)]
struct Node {
    name: String,
    text: String,
    attributes: BTreeMap<String, String>,
    fields: BTreeMap<String, Vec<Self>>,
}

impl Node {
    fn number(&self, field: &str) -> Option<i64> {
        self.fields.get(field)?.first()?.text.trim().parse().ok()
    }
}

fn parse(xml: &str, expected: &[&str], episode: Option<i64>) -> Option<Value> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut stack: Vec<Node> = Vec::new();
    let mut roots = Vec::new();
    let mut remaining = MAX_NODES;
    loop {
        match reader.read_event().ok()? {
            Event::Start(start) => {
                remaining = remaining.checked_sub(1)?;
                if stack.len() >= MAX_DEPTH {
                    return None;
                }
                let mut node = Node {
                    name: start.name().into_inner().to_owned(),
                    ..Node::default()
                };
                for attribute in start.attributes() {
                    remaining = remaining.checked_sub(1)?;
                    let attr = attribute.ok()?;
                    node.attributes.insert(
                        attr.key.into_inner().to_owned(),
                        attr.normalized_value(XmlVersion::Implicit1_0)
                            .ok()?
                            .into_owned(),
                    );
                }
                stack.push(node);
            }
            Event::End(_) => {
                let child = stack.pop()?;
                if let Some(parent) = stack.last_mut() {
                    parent
                        .fields
                        .entry(child.name.clone())
                        .or_default()
                        .push(child);
                } else if expected
                    .iter()
                    .any(|name| child.name.eq_ignore_ascii_case(name))
                {
                    roots.push(child);
                } else {
                    return None;
                }
            }
            Event::Text(text) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&text);
                } else if !text.trim().is_empty() {
                    return None;
                }
            }
            Event::CData(text) => stack.last_mut()?.text.push_str(&text),
            Event::GeneralRef(reference) => {
                let text = &mut stack.last_mut()?.text;
                if let Some(ch) = reference.resolve_char_ref().ok()? {
                    text.push(ch);
                } else {
                    text.push_str(quick_xml::escape::resolve_xml_entity(&reference)?);
                }
            }
            // Empty elements are expanded into Start/End pairs above.
            Event::Empty(_) | Event::DocType(_) => return None,
            Event::Eof => break,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
        }
    }
    if !stack.is_empty() || roots.is_empty() {
        return None;
    }
    let selected = if roots.len() == 1 {
        0
    } else {
        let number = episode?;
        roots
            .iter()
            .position(|node| node.number("episode") == Some(number))?
    };
    let mut result = serde_json::to_value(roots.remove(selected)).ok()?;
    result["xml"] = Value::String(xml.to_owned());
    result["additional"] = serde_json::to_value(roots).ok()?;
    Some(result)
}

fn document(root: &Path, path: &Path, expected: &[&str], episode: Option<i64>) -> Option<Value> {
    let metadata = path.symlink_metadata().ok()?;
    if !metadata.is_file()
        || metadata.len() > MAX_BYTES
        || !path.canonicalize().ok()?.starts_with(root)
    {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let (xml, _, malformed) = encoding_rs::UTF_8.decode(&bytes);
    if malformed {
        return parse(
            &encoding_rs::WINDOWS_1252.decode(&bytes).0,
            expected,
            episode,
        );
    }
    parse(&xml, expected, episode)
}

fn discover(
    root: &Path,
    media: &Path,
    kind: &str,
    episode: Option<i64>,
) -> Option<Map<String, Value>> {
    if !root.is_absolute() || !media.is_absolute() || !media.is_file() {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let parent = media.parent()?.canonicalize().ok()?;
    if !parent.starts_with(&root) || !media.canonicalize().ok()?.starts_with(&root) {
        return None;
    }
    let mut result = Map::new();
    let expected: &[&str] = if kind == "other" {
        &["movie", "musicvideo", "episodedetails"]
    } else {
        &[kind]
    };
    let entry = document(&root, &media.with_extension("nfo"), expected, episode).or_else(|| {
        (kind == "movie")
            .then(|| document(&root, &parent.join("movie.nfo"), expected, None))
            .flatten()
    });
    if let Some(entry) = entry {
        result.insert("Nfo".into(), entry);
    }
    if kind == "episodedetails" {
        if let Some(season) = document(&root, &parent.join("season.nfo"), &["season"], None) {
            result.insert("SeasonNfo".into(), season);
        }
        for folder in parent.ancestors().take_while(|p| p.starts_with(&root)) {
            if let Some(show) = document(&root, &folder.join("tvshow.nfo"), &["tvshow"], None) {
                result.insert("ShowNfo".into(), show);
                break;
            }
        }
    }
    Some(result)
}

pub(super) async fn load(pool: &DbPool, item: i64, media: &str) -> Result<Map<String, Value>> {
    if !Path::new(media).is_absolute() {
        return Ok(Map::new());
    }
    // A caller-supplied path, another edition, or a remote URL cannot grant file access.
    let row = sqlx::query_as::<_, (String, String, Option<i64>)>(
        r"SELECT lp.Path,
                 CASE WHEN v.MovieId IS NOT NULL THEN 'movie'
                      WHEN v.EpisodeId IS NOT NULL THEN 'episodedetails'
                      WHEN v.MusicVideoId IS NOT NULL THEN 'musicvideo'
                      WHEN v.SongId IS NOT NULL THEN 'song'
                      WHEN v.ImageId IS NOT NULL THEN 'image' ELSE 'other' END,
                 ep.EpisodeNumber
          FROM MediaItem i
          JOIN LibraryPath lp ON lp.Id = i.LibraryPathId
          JOIN LocalLibrary l ON l.Id = lp.LibraryId
          JOIN MediaVersion v ON v.MovieId=i.Id OR v.EpisodeId=i.Id OR v.MusicVideoId=i.Id
              OR v.OtherVideoId=i.Id OR v.SongId=i.Id OR v.ImageId=i.Id
          JOIN MediaFile f ON f.MediaVersionId=v.Id
          LEFT JOIN EpisodeMetadata ep ON ep.EpisodeId=v.EpisodeId
          WHERE i.Id=? AND f.Path=? ORDER BY ep.Id LIMIT 1",
    )
    .bind(item)
    .bind(media)
    .fetch_optional(pool)
    .await
    .repository()?;
    let Some((root, kind, episode)) = row else {
        return Ok(Map::new());
    };
    let path = PathBuf::from(media);
    Ok(discover_bounded(&READERS, move || {
        discover(Path::new(&root), &path, &kind, episode)
    })
    .await)
}

async fn discover_bounded(
    readers: &'static Semaphore,
    read: impl FnOnce() -> Option<Map<String, Value>> + Send + 'static,
) -> Map<String, Value> {
    // A stalled filesystem call can outlive the caller's timeout or cancellation.
    // Keep its slot until the blocking work ends and skip optional reads when full.
    let Ok(permit) = readers.try_acquire() else {
        return Map::new();
    };
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        read()
    });
    tokio::time::timeout(DISCOVERY_TIMEOUT, task)
        .await
        .ok()
        .and_then(std::result::Result::ok)
        .flatten()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_domain::{
        GraphicsElement, GraphicsElementConfig, GraphicsElementKind, ScriptGraphicsConfig,
    };
    use ersatzrs_ffmpeg::{FrameSize, GraphicsRenderContext, GraphicsTemplateRenderer};

    #[test]
    fn graphics_nfo_preserves_xml_names_values_and_lua_lists() {
        let xml = r#"<movie custom="a &amp; b"><title>One &amp; Two &#x21;</title><tag>first</tag>
            <actor><name><![CDATA[<Cast>]]></name></actor><tag>Kijkwijzer:angst</tag>
            <rating name="test"><value>7.90</value></rating><empty/><x:extension>custom</x:extension></movie>"#;
        let mut data = serde_json::json!({"Nfo": parse(xml, &["movie"], None).unwrap()});
        assert_eq!(data["Nfo"]["xml"], xml);
        let text = super::super::render_graphics_template(
            "{{ Nfo.fields.title[0].text }} {{ Nfo.fields.tag[1].text }} {{ Nfo.fields.actor[0].fields.name[0].text }} {{ Nfo.fields.rating[0].attributes.name }}",
            &data,
        ).unwrap();
        assert_eq!(text, "One & Two ! Kijkwijzer:angst <Cast> test");
        let element = GraphicsElement {
            id: 1,
            name: "NFO".into(),
            kind: GraphicsElementKind::Script,
            config: GraphicsElementConfig::Script(ScriptGraphicsConfig {
                command: Some(
                    r#"
                    local root = variables.Nfo
                    local fields = root.fields
                    assert(root.attributes.custom == "a & b")
                    assert(fields.tag[2].text == "Kijkwijzer:angst")
                    assert(fields.rating[1].fields.value[1].text == "7.90")
                    assert(fields.empty[1].text == "")
                    assert(fields["x:extension"][1].text == "custom")
                    assert(io == nil)
                    return "setcolor red\nrect 0 0 2 2 fill\n"
                "#
                    .into(),
                ),
                ..ScriptGraphicsConfig::default()
            }),
            ..GraphicsElement::default()
        };
        let size = FrameSize::new(1920, 1080);
        let context = GraphicsRenderContext::new(size, size).with_nfo_variables(&mut data);
        let out = tempfile::tempdir().unwrap();
        let rendered = GraphicsTemplateRenderer::new(out.path())
            .render_graphics_elements(&[element], &BTreeMap::new(), &context)
            .unwrap();
        assert_eq!(rendered.len(), 1);
    }

    #[test]
    fn graphics_nfo_rejects_malformed_oversized_and_external_data() {
        for xml in [
            "<movie><broken>",
            "<movie>&unknown;</movie>",
            "<!DOCTYPE movie><movie/>",
            "<other/>",
            "release information",
            &"<movie>".repeat(MAX_DEPTH + 1),
        ] {
            assert!(parse(xml, &["movie"], None).is_none());
        }
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("large.nfo");
        std::fs::File::create(&path)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(document(folder.path(), &path, &["movie"], None).is_none());
    }

    #[test]
    fn graphics_nfo_selects_episode_and_scoped_series_files() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Season");
        std::fs::create_dir(&folder).unwrap();
        let media = folder.join("Both.mkv");
        std::fs::write(&media, []).unwrap();
        std::fs::write(
            root.path().join("tvshow.nfo"),
            "<tvshow><title>Show</title></tvshow>",
        )
        .unwrap();
        std::fs::write(folder.join("season.nfo"), "<season/>").unwrap();
        std::fs::write(media.with_extension("nfo"),
            "<episodedetails><episode>1</episode></episodedetails><episodedetails><episode>2</episode></episodedetails>").unwrap();
        let data = discover(root.path(), &media, "episodedetails", Some(2)).unwrap();
        assert_eq!(data["Nfo"]["fields"]["episode"][0]["text"], "2");
        assert_eq!(
            data["Nfo"]["additional"][0]["fields"]["episode"][0]["text"],
            "1"
        );
        assert_eq!(data["ShowNfo"]["fields"]["title"][0]["text"], "Show");
        assert_eq!(data["SeasonNfo"]["name"], "season");
        let data = discover(&folder, &media, "episodedetails", Some(2)).unwrap();
        assert!(!data.contains_key("ShowNfo"));
    }

    #[tokio::test(start_paused = true)]
    async fn graphics_nfo_timeout_keeps_the_reader_slot_until_io_finishes() {
        static SLOT: Semaphore = Semaphore::const_new(1);
        let sample = || Some(Map::from_iter([("Nfo".to_owned(), Value::Null)]));
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, stalled) = std::sync::mpsc::channel();
        let first = tokio::spawn(discover_bounded(&SLOT, move || {
            started.send(()).unwrap();
            stalled.recv_timeout(Duration::from_secs(10)).unwrap();
            sample()
        }));

        ready.await.unwrap();
        tokio::time::advance(DISCOVERY_TIMEOUT + Duration::from_millis(1)).await;
        assert!(first.await.unwrap().is_empty());
        assert_eq!(SLOT.available_permits(), 0);
        assert!(discover_bounded(&SLOT, sample).await.is_empty());

        release.send(()).unwrap();
        let _available = tokio::time::timeout(Duration::from_secs(1), SLOT.acquire())
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn graphics_nfo_requires_the_selected_local_file_and_reloads_without_a_scan() {
        let root = tempfile::tempdir().unwrap();
        let db = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TABLE MediaItem(Id INTEGER, LibraryPathId INTEGER);
             CREATE TABLE LocalLibrary(Id INTEGER);
             CREATE TABLE LibraryPath(Id INTEGER, LibraryId INTEGER, Path TEXT);
             CREATE TABLE MediaVersion(Id INTEGER, MovieId INTEGER, EpisodeId INTEGER,
                 MusicVideoId INTEGER, OtherVideoId INTEGER, SongId INTEGER, ImageId INTEGER);
             CREATE TABLE MediaFile(MediaVersionId INTEGER, Path TEXT);
             CREATE TABLE EpisodeMetadata(Id INTEGER, EpisodeId INTEGER, EpisodeNumber INTEGER);
             INSERT INTO MediaItem VALUES(1,2);
             INSERT INTO LocalLibrary VALUES(3);
             INSERT INTO MediaVersion(Id,MovieId) VALUES(4,1);",
        )
        .execute(&db)
        .await
        .unwrap();
        sqlx::query("INSERT INTO LibraryPath VALUES(2,3,?)")
            .bind(root.path().to_str().unwrap())
            .execute(&db)
            .await
            .unwrap();
        let media = root.path().join("Feature.mkv");
        let path = media.to_str().unwrap();
        std::fs::write(&media, []).unwrap();
        std::fs::write(
            root.path().join("movie.nfo"),
            "<movie><title>Folder</title></movie>",
        )
        .unwrap();
        let nfo = media.with_extension("nfo");
        std::fs::write(&nfo, "release notes").unwrap();
        assert!(load(&db, 1, path).await.unwrap().is_empty());
        sqlx::query("INSERT INTO MediaFile VALUES(4,?)")
            .bind(path)
            .execute(&db)
            .await
            .unwrap();
        assert_eq!(
            load(&db, 1, path).await.unwrap()["Nfo"]["fields"]["title"][0]["text"],
            "Folder"
        );
        std::fs::write(&nfo, b"<movie><title>Caf\xe9</title></movie>").unwrap();
        assert_eq!(
            load(&db, 1, path).await.unwrap()["Nfo"]["fields"]["title"][0]["text"],
            "Café"
        );
        std::fs::write(&nfo, "<movie><title>Revised</title></movie>").unwrap();
        assert_eq!(
            load(&db, 1, path).await.unwrap()["Nfo"]["fields"]["title"][0]["text"],
            "Revised"
        );
        sqlx::query("DELETE FROM LocalLibrary")
            .execute(&db)
            .await
            .unwrap();
        assert!(load(&db, 1, path).await.unwrap().is_empty());
    }
}
