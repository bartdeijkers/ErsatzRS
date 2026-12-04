//! Runtime controller for file-backed `FFmpeg` `drawtext` overlays.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ersatzrs_time::{DateTime, SecondsFormat, Utc};
use minijinja::{Environment, UndefinedBehavior};
use serde_json::{json, Map, Number, Value};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

const MAX_DYNAMIC_TEXT_BYTES: usize = 64 * 1024;
const MIN_REFRESH_INTERVAL: Duration = Duration::from_millis(250);
const MAX_REFRESH_INTERVAL: Duration = Duration::from_mins(1);
const TEMPLATE_NAME: &str = "dynamic-text";

#[derive(Debug, thiserror::Error)]
pub enum DynamicTextError {
    #[error("dynamic text template exceeds the 64 KiB limit")]
    TemplateTooLarge,
    #[error("dynamic text output exceeds the 64 KiB limit")]
    OutputTooLarge,
    #[error("dynamic text {kind} contains a NUL character")]
    ContainsNul { kind: &'static str },
    #[error("dynamic text {kind} starts with a UTF-8 byte-order mark")]
    ContainsBom { kind: &'static str },
    #[error("dynamic text variables must be a JSON object")]
    InvalidVariables,
    #[error("dynamic text template error: {0}")]
    Template(#[from] minijinja::Error),
    #[error("dynamic text I/O error for {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// Dynamic values added to the existing graphics variable tree for one render.
#[derive(Debug, Clone, Copy)]
pub struct DynamicTextRenderContext {
    pub now: DateTime<Utc>,
    pub playback_elapsed_seconds: f64,
    pub playback_duration_seconds: f64,
}

/// A validated minijinja template used by a dynamic text controller.
pub struct DynamicTextTemplate {
    environment: Environment<'static>,
}

impl DynamicTextTemplate {
    /// Compile and validate a bounded template.
    ///
    /// # Errors
    ///
    /// Returns an error when the source exceeds its bounds, contains unsafe
    /// characters, or is not valid minijinja syntax.
    pub fn compile(source: String) -> Result<Self, DynamicTextError> {
        validate_text("template", &source, MAX_DYNAMIC_TEXT_BYTES)?;
        let mut environment = crate::minijinja_compat::environment();
        environment.set_undefined_behavior(UndefinedBehavior::Strict);
        environment.add_template_owned(TEMPLATE_NAME, source)?;
        // Force syntax validation now rather than on the first controller tick.
        let _ = environment.get_template(TEMPLATE_NAME)?;
        Ok(Self { environment })
    }

    /// Render against the existing serde-json graphics tree plus live values.
    ///
    /// # Errors
    ///
    /// Returns an error when variables are not an object, rendering fails, or
    /// the rendered output violates the dynamic-text bounds.
    pub fn render(
        &self,
        variables: &Value,
        context: DynamicTextRenderContext,
    ) -> Result<String, DynamicTextError> {
        let mut variables = variables
            .as_object()
            .cloned()
            .ok_or(DynamicTextError::InvalidVariables)?;
        insert_dynamic_context(&mut variables, context);
        let rendered = self
            .environment
            .get_template(TEMPLATE_NAME)?
            .render(minijinja::value::Serde(Value::Object(variables)))?;
        validate_text("output", &rendered, MAX_DYNAMIC_TEXT_BYTES)?;
        Ok(rendered)
    }
}

/// Parameters needed to prepare and refresh one `FFmpeg` text file.
pub struct DynamicTextControllerRequest {
    pub element_id: i64,
    pub template: String,
    pub variables: Value,
    pub text_file: PathBuf,
    pub refresh_interval_milliseconds: u64,
    pub playback_offset_seconds: f64,
    pub playback_duration_seconds: f64,
    pub broadcast_start_time: Option<DateTime<Utc>>,
    pub metadata_refresh: Option<DynamicTextMetadataRefresh>,
}

/// Producer-owned repository refresh. The controller bounds and cancels each read.
#[async_trait::async_trait]
pub trait DynamicTextVariables: Send + Sync {
    /// Resolve variables at this render instant, preserving historical preview time.
    ///
    /// # Errors
    /// Returns a repository error; the controller retains the last good file.
    async fn load(&self, render_time: DateTime<Utc>) -> Result<Value, String>;
}

pub struct DynamicTextMetadataRefresh {
    pub source: Arc<dyn DynamicTextVariables>,
    pub interval_seconds: u64,
}

/// Owns the refresh task for one reloadable `FFmpeg` `drawtext` text file.
pub struct DynamicTextController {
    element_id: i64,
    text_file: PathBuf,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl DynamicTextController {
    /// Drive a producer-owned text file from a live source with a short deadline.
    pub(crate) fn start_live<F>(
        element_id: i64,
        text_file: PathBuf,
        mut load: impl FnMut() -> F + Send + 'static,
    ) -> Result<Self, DynamicTextError>
    where
        F: std::future::Future<Output = String> + Send,
    {
        atomic_replace_if_changed(&text_file, b"\n")?;
        let (shutdown, mut shutdown_rx) = oneshot::channel();
        let task_text_file = text_file.clone();
        let task = tokio::spawn(async move {
            let mut interval = tokio::time::interval(MIN_REFRESH_INTERVAL);
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    biased;
                    _ = &mut shutdown_rx => break,
                    _ = interval.tick() => {}
                }
                let next = tokio::select! {
                    biased;
                    _ = &mut shutdown_rx => break,
                    next = tokio::time::timeout(MIN_REFRESH_INTERVAL, load()) => next,
                };
                let bytes = next.as_deref().map_or(b"\n".as_slice(), str::as_bytes);
                if let Err(error) = atomic_replace_if_changed(&task_text_file, bytes) {
                    tracing::debug!(element_id, %error, "could not replace live graphics text");
                }
            }
        });
        Ok(Self {
            element_id,
            text_file,
            shutdown: Some(shutdown),
            task: Some(task),
        })
    }

    /// Validate and render the initial file before starting the refresh task.
    ///
    /// # Errors
    ///
    /// Returns an error when template validation or initial rendering fails,
    /// or when the controller cannot create and atomically write its text file.
    pub async fn start(request: DynamicTextControllerRequest) -> Result<Self, DynamicTextError> {
        let DynamicTextControllerRequest {
            element_id,
            template,
            mut variables,
            text_file,
            refresh_interval_milliseconds,
            playback_offset_seconds,
            playback_duration_seconds,
            broadcast_start_time,
            metadata_refresh,
        } = request;
        let template = DynamicTextTemplate::compile(template)?;
        if let Some(parent) = text_file.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|source| DynamicTextError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
        }

        let started_at = Instant::now();
        let initial = template.render(
            &variables,
            DynamicTextRenderContext {
                now: broadcast_start_time.unwrap_or_else(Utc::now),
                playback_elapsed_seconds: playback_offset_seconds,
                playback_duration_seconds,
            },
        )?;
        atomic_replace_if_changed(&text_file, initial.as_bytes())?;

        let refresh_interval = clamp_refresh_interval(refresh_interval_milliseconds);
        let (shutdown, mut shutdown_rx) = oneshot::channel();
        let task_text_file = text_file.clone();
        let task = tokio::spawn(async move {
            let mut next_metadata_refresh = Instant::now();
            if let Some(refresh) = &metadata_refresh {
                next_metadata_refresh += Duration::from_secs(refresh.interval_seconds.clamp(5, 60));
            }
            let first_tick = tokio::time::Instant::now() + refresh_interval;
            let mut interval = tokio::time::interval_at(first_tick, refresh_interval);
            interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = &mut shutdown_rx => break,
                    _ = interval.tick() => {
                        let elapsed = playback_offset_seconds + started_at.elapsed().as_secs_f64();
                        let now = broadcast_start_time
                            .and_then(|start| ersatzrs_time::Duration::from_std(started_at.elapsed()).ok().and_then(|elapsed| start.checked_add_signed(elapsed)))
                            .unwrap_or_else(Utc::now);
                        if let Some(refresh) = &metadata_refresh {
                            if Instant::now() >= next_metadata_refresh {
                                let update = tokio::select! {
                                    biased;
                                    _ = &mut shutdown_rx => break,
                                    update = tokio::time::timeout(Duration::from_secs(2), refresh.source.load(now)) => update,
                                };
                                match update {
                                    Ok(Ok(updated)) if template.render(&updated, DynamicTextRenderContext {
                                        now, playback_elapsed_seconds: elapsed, playback_duration_seconds,
                                    }).is_ok() => variables = updated,
                                    Ok(Err(error)) => tracing::warn!(element_id, %error, "dynamic text metadata refresh failed; retaining last good variables"),
                                    _ => tracing::warn!(element_id, "dynamic text metadata refresh timed out or returned invalid variables; retaining last good variables"),
                                }
                                next_metadata_refresh = Instant::now() + Duration::from_secs(refresh.interval_seconds.clamp(5, 60));
                            }
                        }
                        match template
                            .render(
                                &variables,
                                DynamicTextRenderContext {
                                    now,
                                    playback_elapsed_seconds: elapsed,
                                    playback_duration_seconds,
                                },
                            )
                            .and_then(|rendered| {
                                atomic_replace_if_changed(&task_text_file, rendered.as_bytes())
                            })
                        {
                            Ok(_) => {}
                            Err(error) => tracing::warn!(
                                %error,
                                element_id,
                                text_file = %task_text_file.display(),
                                "failed to refresh dynamic text; keeping the last good file"
                            ),
                        }
                    }
                }
            }
        });

        Ok(Self {
            element_id,
            text_file,
            shutdown: Some(shutdown),
            task: Some(task),
        })
    }

    #[must_use]
    pub fn text_file(&self) -> &Path {
        &self.text_file
    }

    /// Stop refreshing and wait until the task can no longer touch its file.
    pub async fn shutdown(mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let Some(task) = self.task.take() {
            if let Err(error) = task.await {
                if !error.is_cancelled() {
                    tracing::debug!(
                        %error,
                        element_id = self.element_id,
                        text_file = %self.text_file.display(),
                        "dynamic text controller join failed"
                    );
                }
            }
        }
    }
}

impl Drop for DynamicTextController {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Gracefully stop a set of controllers before deleting their graphics directory.
pub async fn shutdown_dynamic_text_controllers(controllers: Vec<DynamicTextController>) {
    for controller in controllers {
        controller.shutdown().await;
    }
}

fn insert_dynamic_context(root: &mut Map<String, Value>, context: DynamicTextRenderContext) {
    let now = context.now;
    root.insert(
        "Now".to_owned(),
        json!({
            "Utc": now.to_rfc3339_opts(SecondsFormat::Millis, true),
            "Rfc3339": now.to_rfc3339_opts(SecondsFormat::Millis, true),
            "Date": now.format("%Y-%m-%d").to_string(),
            "Time": now.format("%H:%M:%S%.3fZ").to_string(),
            "Unix": now.timestamp(),
            "UnixMilliseconds": now.timestamp_millis(),
        }),
    );

    let elapsed = finite_nonnegative(context.playback_elapsed_seconds);
    let duration = finite_nonnegative(context.playback_duration_seconds);
    root.insert(
        "Playback".to_owned(),
        json!({
            "ElapsedSeconds": number_value(elapsed),
            "ElapsedMilliseconds": number_value(elapsed * 1_000.0),
            "ElapsedMinutes": number_value(elapsed / 60.0),
            "ElapsedHours": number_value(elapsed / 3_600.0),
            "DurationSeconds": number_value(duration),
            "RemainingSeconds": number_value((duration - elapsed).max(0.0)),
        }),
    );
}

fn finite_nonnegative(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

fn number_value(value: f64) -> Value {
    Value::Number(Number::from_f64(value).unwrap_or_else(|| Number::from(0)))
}

fn validate_text(
    kind: &'static str,
    value: &str,
    max_bytes: usize,
) -> Result<(), DynamicTextError> {
    if value.len() > max_bytes {
        return Err(if kind == "template" {
            DynamicTextError::TemplateTooLarge
        } else {
            DynamicTextError::OutputTooLarge
        });
    }
    if value.contains('\0') {
        return Err(DynamicTextError::ContainsNul { kind });
    }
    if value.starts_with('\u{feff}') {
        return Err(DynamicTextError::ContainsBom { kind });
    }
    Ok(())
}

fn clamp_refresh_interval(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds).clamp(MIN_REFRESH_INTERVAL, MAX_REFRESH_INTERVAL)
}

/// Atomically replace a file through a same-directory temporary, unless bytes are unchanged.
fn atomic_replace_if_changed(path: &Path, bytes: &[u8]) -> Result<bool, DynamicTextError> {
    match std::fs::read(path) {
        Ok(current) if current == bytes => return Ok(false),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(DynamicTextError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    }

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|source| DynamicTextError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.flush())
        .map_err(|source| DynamicTextError::Io {
            path: temporary.path().to_path_buf(),
            source,
        })?;
    temporary
        .persist(path)
        .map_err(|error| DynamicTextError::Io {
            path: path.to_path_buf(),
            source: error.error,
        })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use ersatzrs_time::{Datelike as _, TimeZone as _};
    use serde_json::json;

    use super::*;

    struct MetadataSource {
        calls: std::sync::atomic::AtomicUsize,
        mode: u8,
        started: tokio::sync::Notify,
        cancelled: Arc<std::sync::atomic::AtomicBool>,
    }

    struct CancelRead(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for CancelRead {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[async_trait::async_trait]
    impl DynamicTextVariables for MetadataSource {
        async fn load(&self, render_time: DateTime<Utc>) -> Result<Value, String> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.started.notify_one();
            match self.mode {
                0 => Ok(json!({"title": "Updated", "at": render_time.year()})),
                1 => Err("repository unavailable".into()),
                2 => Ok(json!({"unrelated": "missing title"})),
                _ => {
                    let _cancel = CancelRead(self.cancelled.clone());
                    std::future::pending().await
                }
            }
        }
    }

    async fn metadata_controller(
        mode: u8,
    ) -> (
        tempfile::TempDir,
        DynamicTextController,
        Arc<MetadataSource>,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let source = Arc::new(MetadataSource {
            calls: std::sync::atomic::AtomicUsize::new(0),
            mode,
            started: tokio::sync::Notify::new(),
            cancelled: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        });
        let controller = DynamicTextController::start(DynamicTextControllerRequest {
            element_id: 7,
            template: "{{ title }}|{{ at }}".into(),
            variables: json!({"title": "Initial", "at": 2026}),
            text_file: directory.path().join("current.txt"),
            refresh_interval_milliseconds: 250,
            playback_offset_seconds: 120.0,
            playback_duration_seconds: 300.0,
            broadcast_start_time: Some(Utc.with_ymd_and_hms(2026, 4, 15, 10, 0, 0).unwrap()),
            metadata_refresh: Some(DynamicTextMetadataRefresh {
                source: source.clone(),
                interval_seconds: 5,
            }),
        })
        .await
        .unwrap();
        (directory, controller, source)
    }

    #[tokio::test]
    async fn metadata_refresh_uses_historical_clock_and_keeps_the_previous_file_on_failure() {
        for mode in 0..=2 {
            let (_directory, controller, source) = metadata_controller(mode).await;
            tokio::time::timeout(Duration::from_secs(8), source.started.notified())
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(
                std::fs::read_to_string(controller.text_file()).unwrap(),
                if mode == 0 {
                    "Updated|2026"
                } else {
                    "Initial|2026"
                }
            );
            assert_eq!(source.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            controller.shutdown().await;
        }
    }

    #[tokio::test]
    async fn stopping_a_controller_cancels_its_owned_metadata_read() {
        let (_directory, controller, source) = metadata_controller(3).await;
        tokio::time::timeout(Duration::from_secs(8), source.started.notified())
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(1), controller.shutdown())
            .await
            .unwrap();
        assert!(source.cancelled.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(source.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_stalled_metadata_read_times_out_without_changing_the_file() {
        let (_directory, controller, source) = metadata_controller(3).await;
        tokio::time::timeout(Duration::from_secs(8), source.started.notified())
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(2250)).await;
        assert!(source.cancelled.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(
            std::fs::read_to_string(controller.text_file()).unwrap(),
            "Initial|2026"
        );
        controller.shutdown().await;
    }

    #[test]
    fn renders_static_and_dynamic_graphics_variables_deterministically() {
        let template = DynamicTextTemplate::compile(
            "{{ MediaItem_Title }}|{{ Now.Utc }}|{{ Now.Date }}|{{ Now.Time }}|{{ Now.Unix }}|{{ Playback.ElapsedSeconds }}|{{ Playback.RemainingSeconds }}".to_owned(),
        )
        .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 25, 12, 34, 56).unwrap();

        let rendered = template
            .render(
                &json!({ "MediaItem_Title": "Live" }),
                DynamicTextRenderContext {
                    now,
                    playback_elapsed_seconds: 12.5,
                    playback_duration_seconds: 30.0,
                },
            )
            .unwrap();

        assert_eq!(
            rendered,
            "Live|2026-08-25T12:34:56.000Z|2026-08-25|12:34:56.000Z|1787661296|12.5|17.5"
        );
        assert!(!rendered.starts_with('\u{feff}'));
        assert!(!rendered.ends_with('\n'));
    }

    #[test]
    fn renders_typed_graphics_variables_with_stable_spelling() {
        let template = DynamicTextTemplate::compile(
            "{{ Live }}|{{ Missing }}|{{ Count }}|{{ Ratio }}|{{ Names | join('/') }}|{{ Title | upper }}|{% if Live %}on{% else %}off{% endif %}|{{ (Playback.RemainingSeconds // 1) | int }}".to_owned(),
        )
        .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 8, 25, 12, 34, 56).unwrap();

        let rendered = template
            .render(
                &json!({
                    "Live": true,
                    "Missing": null,
                    "Count": 3,
                    "Ratio": 0.5,
                    "Names": ["Ana", "Bo"],
                    "Title": "Rock & Roll",
                }),
                DynamicTextRenderContext {
                    now,
                    playback_elapsed_seconds: 12.5,
                    playback_duration_seconds: 30.0,
                },
            )
            .unwrap();

        assert_eq!(rendered, "true|none|3|0.5|Ana/Bo|ROCK & ROLL|on|17");
    }

    #[test]
    fn rejects_unbounded_or_unsafe_text() {
        assert!(matches!(
            DynamicTextTemplate::compile("x".repeat(MAX_DYNAMIC_TEXT_BYTES + 1)),
            Err(DynamicTextError::TemplateTooLarge)
        ));
        assert!(matches!(
            DynamicTextTemplate::compile("bad\0text".to_owned()),
            Err(DynamicTextError::ContainsNul { kind: "template" })
        ));
        assert!(matches!(
            DynamicTextTemplate::compile("\u{feff}text".to_owned()),
            Err(DynamicTextError::ContainsBom { kind: "template" })
        ));
    }

    #[test]
    fn atomic_replace_skips_unchanged_bytes_and_leaves_no_sibling_tempfile() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("current.txt");

        assert!(atomic_replace_if_changed(&path, b"first").unwrap());
        assert!(!atomic_replace_if_changed(&path, b"first").unwrap());
        assert!(atomic_replace_if_changed(&path, b"second").unwrap());
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn controller_refreshes_and_drop_aborts_future_writes() {
        let directory = tempfile::tempdir().unwrap();
        let text_file = directory.path().join("current.txt");
        let controller = DynamicTextController::start(DynamicTextControllerRequest {
            broadcast_start_time: None,
            metadata_refresh: None,
            element_id: 7,
            template: "{{ Playback.ElapsedMilliseconds }}".to_owned(),
            variables: json!({}),
            text_file: text_file.clone(),
            refresh_interval_milliseconds: 1,
            playback_offset_seconds: 0.0,
            playback_duration_seconds: 10.0,
        })
        .await
        .unwrap();
        let initial = tokio::fs::read_to_string(&text_file).await.unwrap();

        tokio::time::sleep(Duration::from_millis(350)).await;
        let refreshed = tokio::fs::read_to_string(&text_file).await.unwrap();
        assert_ne!(refreshed, initial);

        drop(controller);
        let after_drop = tokio::fs::read_to_string(&text_file).await.unwrap();
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert_eq!(
            tokio::fs::read_to_string(&text_file).await.unwrap(),
            after_drop
        );
    }
}
