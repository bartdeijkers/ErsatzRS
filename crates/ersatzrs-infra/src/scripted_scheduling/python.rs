//! Synchronous scheduling worker adapter. The child owns no host listener or API key.
//! Each request completes on the scheduler thread before the next request is read.

use super::{PlayoutBuildCancellation, SqlScriptedEngine};
use ersatzrs_core::scheduling::{SchedulingError, ScriptCall, ScriptedScheduleCommand};
use std::{
    future::Future,
    path::Path,
    process::Stdio,
    time::{Duration, Instant},
};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[cfg(test)]
mod tests;

const BRIDGE: &str = include_str!("schedule.py");
const MAX_FRAME: u64 = 256 * 1024;

fn error(message: &str) -> SchedulingError {
    SchedulingError::Script(format!("Python schedule: {message}"))
}

pub(crate) async fn python_schedule_timeout(
    pool: &sqlx::SqlitePool,
) -> Result<Duration, SchedulingError> {
    let seconds =
        sqlx::query_scalar::<_, String>(r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(ersatzrs_domain::CONFIG_KEY_PLAYOUT_SCRIPTED_SCHEDULE_TIMEOUT_SECONDS)
            .fetch_optional(pool)
            .await
            .map_err(|_| error("failed to read schedule timeout"))?
            .as_deref()
            .unwrap_or("30")
            .parse::<i32>()
            .ok()
            .filter(|n| *n >= 10)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| error("invalid schedule timeout"))?;
    Ok(Duration::from_secs(u64::from(seconds)))
}

pub(super) fn schedule(
    engine: &SqlScriptedEngine,
    command: &ScriptedScheduleCommand,
    call: &mut ScriptCall<'_>,
) -> Result<(), SchedulingError> {
    let (interpreter, script) = crate::startup_config::python_paths(command).map_err(error)?;
    let timeout = engine
        .runtime
        .block_on(python_schedule_timeout(&engine.pool))?;
    Runner {
        runtime: &engine.runtime,
        cancelled: engine.cancelled.as_ref(),
        deadline: Instant::now() + timeout,
    }
    .run(&interpreter, &script, &command.arguments, call)
}

struct Runner<'a> {
    runtime: &'a tokio::runtime::Handle,
    cancelled: Option<&'a PlayoutBuildCancellation>,
    deadline: Instant,
}

impl Runner<'_> {
    fn wait<T>(&self, io: impl Future<Output = std::io::Result<T>>) -> Result<T, SchedulingError> {
        self.runtime.block_on(async {
            tokio::pin!(io);
            loop {
                if self.cancelled.is_some_and(|cancelled| cancelled()) {
                    return Err(error("build cancelled"));
                }
                let remaining = self.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(error("build timed out"));
                }
                if let Ok(result) =
                    tokio::time::timeout(remaining.min(Duration::from_millis(100)), &mut io).await
                {
                    return result.map_err(|_| error("worker communication failed"));
                }
            }
        })
    }

    fn run(
        &self,
        interpreter: &Path,
        script: &Path,
        arguments: &[String],
        call: &mut ScriptCall<'_>,
    ) -> Result<(), SchedulingError> {
        let mut command = Command::new(interpreter);
        command
            .env_clear()
            .args(["-I", "-B", "-u", "-X", "utf8", "-c", BRIDGE])
            .arg(script)
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // CPython on Windows uses SystemRoot for system library resolution.
        #[cfg(windows)]
        if let Some(root) = crate::startup_config::environment_variable("SystemRoot") {
            command.env("SystemRoot", root);
        }
        let mut child = {
            let _guard = self.runtime.enter();
            command
                .spawn()
                .map_err(|_| error("cannot start the configured interpreter"))?
        };
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| error("missing input pipe"))?;
        let mut output = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| error("missing output pipe"))?,
        );
        let result = (|| {
            let mut line = Vec::new();
            for _ in 0..100_000 {
                line.clear();
                let n = self.wait((&mut output).take(MAX_FRAME).read_until(b'\n', &mut line))?;
                if n == 0 || !line.ends_with(b"\n") {
                    return Err(error("worker stopped or exceeded the request limit"));
                }
                let (name, args): (String, Vec<serde_json::Value>) =
                    serde_json::from_slice(&line).map_err(|_| error("malformed worker request"))?;
                if name == "complete" {
                    let status = self.wait(child.wait())?;
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(error("worker failed"))
                    };
                }
                let value = call(&name, args)?;
                let mut reply =
                    serde_json::to_vec(&value).map_err(|_| error("invalid response"))?;
                reply.push(b'\n');
                self.wait(input.write_all(&reply))?;
            }
            Err(error("too many scheduling operations"))
        })();
        if result.is_err() {
            let _ = self.runtime.block_on(child.kill());
        }
        result
    }
}
