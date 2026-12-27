use super::{error, Runner};
use ersatzrs_core::scheduling::{
    PlayoutBuildMode, SchedulingError, SchedulingMediaItem, SchedulingReferenceData,
    SchedulingRequest, SchedulingResult, ScriptedScheduleCommand, ScriptedSchedulingEngine,
};
use ersatzrs_domain::Playout;
use ersatzrs_time::{Duration, TimeZone, Utc};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration as Timeout, Instant},
};

fn interpreter() -> PathBuf {
    ["python3", "python"]
        .into_iter()
        .find_map(|name| {
            let output = Command::new(name)
                .args([
                    "-I",
                    "-B",
                    "-X",
                    "utf8",
                    "-c",
                    "import sys; print(sys.executable)",
                ])
                .output()
                .ok()?;
            let path = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
            (output.status.success() && path.is_absolute() && path.is_file()).then_some(path)
        })
        .expect("Python 3 is required for the scripted scheduling driver tests")
}

fn request() -> SchedulingRequest {
    let start = Utc.with_ymd_and_hms(2026, 5, 1, 10, 0, 0).unwrap();
    let mut reference_data = SchedulingReferenceData::default();
    reference_data.collections_by_name.insert(
        "Main series".to_owned(),
        (1..=4)
            .map(|id| SchedulingMediaItem::new(id, Duration::minutes(3)))
            .collect(),
    );
    reference_data
        .watermark_ids_by_name
        .extend([("a".to_owned(), 11), ("b".to_owned(), 12)]);
    reference_data
        .graphics_ids_by_path
        .extend([("ticker".to_owned(), 21), ("clock".to_owned(), 22)]);
    SchedulingRequest {
        playout: Playout {
            id: 100,
            ..Playout::default()
        },
        start,
        finish: start + Duration::minutes(3),
        mode: PlayoutBuildMode::Reset,
        reference_data,
    }
}

fn run(
    source: &str,
    request: SchedulingRequest,
    timeout: Timeout,
) -> Result<SchedulingResult, SchedulingError> {
    let dir = tempfile::tempdir().unwrap();
    let command = ScriptedScheduleCommand::parse(r#""my show.py" "Main series" "a;b""#).unwrap();
    fs::write(dir.path().join(&command.file), source).unwrap();
    let (interpreter, script) = command
        .python_paths_in(dir.path(), &interpreter())
        .map_err(error)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let runner = Runner {
        runtime: runtime.handle(),
        cancelled: None,
        deadline: Instant::now() + timeout,
    };
    ScriptedSchedulingEngine::schedule_with_driver(request, None, &mut |call| {
        runner.run(&interpreter, &script, &command.arguments, call)
    })
}

#[test]
fn python_hooks_resume_rotation_and_apply_reset_controls_once() {
    let script = r#"
import sys
from etv_client.api.scripted_schedule_api import ScriptedScheduleApi
from etv_client.models import ContentCollection, ControlGraphicsOn, ControlWatermarkOn, PlayoutContext
from etv_client.models.playout_count import PlayoutCount

def define_content(api: ScriptedScheduleApi, ctx: PlayoutContext, build_id):
    print("ordinary script output")
    assert sys.argv[1:] == ["Main series", "a;b"]
    source = ContentCollection(key="episodes", collection=sys.argv[1], order="chronological")
    assert api.add_collection(build_id, content_collection=source) is None

def reset_playout(api, ctx, build_id):
    assert api.watermark_on(build_id, ControlWatermarkOn(watermark=["a", "b"])) is None
    graphics = ControlGraphicsOn(graphics=["ticker", "clock"], variables={"showTitle": "News"})
    assert api.graphics_on(build_id, graphics) is None

def build_playout(api, ctx, build_id):
    assert not ctx.is_done and ctx.current_time == ctx.start_time
    assert api.peek_next(build_id, "episodes").milliseconds == 180000
    item = PlayoutCount(content="episodes", count=1, customTitle="Morning")
    ctx = api.add_count(build_id=build_id, playout_count=item)
    assert ctx.is_done and ctx.current_time == ctx.finish_time
"#;
    let mut next = request();
    let first = run(script, next.clone(), Timeout::from_secs(10)).unwrap();
    assert_eq!(first.added_items.len(), 1);
    let item = &first.added_items[0];
    assert_eq!(item.media_item_id, 1);
    assert_eq!(item.custom_title.as_deref(), Some("Morning"));
    assert_eq!(item.watermark_ids, [11, 12]);
    assert_eq!(item.graphics_element_ids, [21, 22]);
    let variables: serde_json::Value =
        serde_json::from_str(item.graphics_elements[0].variables.as_deref().unwrap()).unwrap();
    assert_eq!(variables["showTitle"], "News");
    next.mode = PlayoutBuildMode::Continue;
    next.playout.anchor = first.anchor;
    next.reference_data.existing_items = first.added_items;
    next.reference_data.existing_history = first.added_history;
    next.reference_data.existing_scripted_checkpoints = first.scripted_checkpoints;
    let boundary = next.finish;
    next.finish += Duration::minutes(3);
    let resumed = run(script, next, Timeout::from_secs(10)).unwrap();
    assert_eq!(resumed.added_items.len(), 1);
    let item = &resumed.added_items[0];
    assert_eq!(item.start, boundary);
    assert_eq!(item.media_item_id, 2);
    assert!(item.watermark_ids.is_empty());
    assert!(item.graphics_element_ids.is_empty());
}

#[test]
fn python_preserves_inline_playlist_order_and_duplicate_entries() {
    let script = r#"
from etv_client import ContentCollection, ContentCreatePlaylist, PlaylistItem, PlayoutCount

def define_content(api, ctx, build_id):
    for key in ["z", "a"]:
        api.add_collection(build_id, ContentCollection(key=key, collection=key))
    items = [PlaylistItem(content=key, count=1) for key in ["z", "a", "z"]]
    api.create_playlist(build_id, ContentCreatePlaylist(key="mix", items=items))

def reset_playout(api, ctx, build_id):
    return ctx

def build_playout(api, ctx, build_id):
    api.add_count(build_id, PlayoutCount(content="mix", count=3))
"#;
    let mut input = request();
    for (name, id) in [("z", 8), ("a", 9)] {
        input.reference_data.collections_by_name.insert(
            name.to_owned(),
            vec![SchedulingMediaItem::new(id, Duration::minutes(1))],
        );
    }
    let result = run(script, input, Timeout::from_secs(10)).unwrap();
    let ids: Vec<_> = result
        .added_items
        .iter()
        .map(|item| item.media_item_id)
        .collect();
    assert_eq!(ids, [8, 9, 8]);
}

#[test]
fn python_duration_beyond_build_finish_stops_after_the_last_item() {
    let source = r#"
from datetime import timedelta
from etv_client import ContentCollection, PlayoutDuration

def define_content(api, ctx, build_id):
    api.add_collection(build_id, ContentCollection(key="series", collection="Main series", order="Chronological"))

def reset_playout(api, ctx, build_id):
    api.skip_items(build_id, {"content":"series", "count":1})
    return api.get_context(build_id)

def build_playout(api, ctx, build_id):
    api.start_epg_group(build_id, {"customTitle":"Double feature"})
    ctx = api.add_duration(build_id, PlayoutDuration(content="series", duration=timedelta(hours=1)))
    api.stop_epg_group(build_id)
    assert ctx.is_done
"#;
    let result = run(source, request(), Timeout::from_secs(10)).unwrap();
    assert_eq!(result.added_items.len(), 1);
    assert_eq!(result.added_items[0].media_item_id, 2);
    assert_eq!(
        result.added_items[0].custom_title.as_deref(),
        Some("Double feature")
    );
}

#[test]
fn python_discards_incomplete_builds_and_rejects_malformed_frames() {
    let partial = r#"
def define_content(api, ctx, build_id):
    api.add_collection(build_id, {"key":"show", "collection":"Main series"})

def reset_playout(api, ctx, build_id):
    return ctx

def build_playout(api, ctx, build_id):
    api.add_count(build_id, {"content":"show", "count":1})
    raise RuntimeError("private script details")
"#;
    for source in [
        partial,
        "def broken(",
        "import sys; print('bad frame', file=sys.__stdout__)",
    ] {
        let err = run(source, request(), Timeout::from_secs(10)).unwrap_err();
        assert!(matches!(err, SchedulingError::Script(_)));
        assert!(!err.to_string().contains("private script details"));
    }
}

#[test]
fn python_stops_unresponsive_script_at_deadline() {
    let err = run(
        "import time; time.sleep(60)",
        request(),
        Timeout::from_millis(250),
    )
    .unwrap_err();
    assert!(err.to_string().contains("timed out"));
}

#[test]
fn python_only_resolves_scripts_inside_trusted_directory() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("trusted");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("schedule.py"), "").unwrap();
    fs::write(root.join("schedule.lua"), "").unwrap();
    let outside = dir.path().join("outside.py");
    fs::write(&outside, "").unwrap();
    let python = interpreter();
    let resolve = |file: &Path, interpreter: &Path| {
        ScriptedScheduleCommand {
            file: file.to_string_lossy().into_owned(),
            arguments: vec![],
        }
        .python_paths_in(&root, interpreter)
    };
    assert!(resolve(Path::new("schedule.py"), &python).is_ok());
    assert!(resolve(Path::new("schedule.lua"), &python).is_err());
    assert!(resolve(Path::new("../outside.py"), &python).is_err());
    assert!(resolve(&outside, &python).is_err());
    assert!(resolve(Path::new("schedule.py"), Path::new("relative")).is_err());
    assert!(resolve(Path::new("schedule.py"), &root.join("missing")).is_err());
}

#[test]
fn python_add_all_plays_the_configured_playlist_and_honors_skip() {
    let source = r#"
from etv_client import ContentAll, ControlPreRollOn, ControlSkipItems

def define_content(api, ctx, build_id):
    for key in ["a", "b", "episode"]:
        api.add_collection(build_id, {"key":key, "collection":key})
    api.create_playlist(build_id, {"key":"intro", "items":[
        {"content":"a", "count":1}, {"content":"b", "count":1}]})

def reset_playout(api, ctx, build_id):
    api.skip_items(build_id, ControlSkipItems(content="intro", count=1))
    api.pre_roll_on(build_id, ControlPreRollOn(playlist="intro"))

def build_playout(api, ctx, build_id):
    ctx = api.add_all(build_id, ContentAll(content="episode"))
    assert ctx.is_done
"#;
    let mut input = request();
    for (name, id) in [("a", 1), ("b", 2), ("episode", 3)] {
        input.reference_data.collections_by_name.insert(
            name.to_owned(),
            vec![SchedulingMediaItem::new(id, Duration::minutes(1))],
        );
    }
    let result = run(source, input, Timeout::from_secs(10)).unwrap();
    let ids: Vec<_> = result
        .added_items
        .iter()
        .map(|item| item.media_item_id)
        .collect();
    assert_eq!(ids, [2, 1, 3]);
    assert!(result.added_items[..2]
        .iter()
        .all(|item| item.filler_kind == ersatzrs_domain::FillerKind::PreRoll));
}

#[test]
fn python_duration_overrun_keeps_the_complete_programme() {
    let source = r#"
from etv_client import PlayoutDuration

def define_content(api, ctx, build_id):
    api.add_collection(build_id, {"key":"series", "collection":"Main series"})

def reset_playout(api, ctx, build_id):
    return ctx

def build_playout(api, ctx, build_id):
    duration = PlayoutDuration(content="series", duration="00:01:00", stopBeforeEnd=False)
    assert api.add_duration(build_id, duration).is_done
"#;
    let result = run(source, request(), Timeout::from_secs(10)).unwrap();
    assert_eq!(result.added_items.len(), 1);
    let item = &result.added_items[0];
    assert_eq!(item.finish - item.start, Duration::minutes(3));
}
