# Logging reference

ErsatzRS uses `tracing` for runtime diagnostics. Operators configure levels in
**Settings** -> **Logging** or with the base `RUST_LOG` environment filter.

## Persisted settings

Runtime binaries load ErsatzTV-compatible `ConfigElement` levels from the
database.

| Key | Purpose |
|---|---|
| `log.minimum_level` | Default minimum level |
| `log.minimum_level.scanning` | Scanner, ffprobe, and provider imports |
| `log.minimum_level.scheduling` | Scheduling and maintenance |
| `log.minimum_level.searching` | Search parsing and admin search |
| `log.minimum_level.streaming` | FFmpeg, HLS workers, and IPTV transport |
| `log.minimum_level.http` | Axum and HTTP middleware |

Accepted level names include `trace`/`verbose`, `debug`, `info`/`information`,
`warn`/`warning`, `error`/`fatal`/`critical`, and `off`. Persisted directives are
appended after `RUST_LOG`.

## Server log files

The default file is `ErsatzRS.log` in the platform local application data
`ErsatzRS/logs` directory. The Windows launcher's **Show Logs** action opens
that directory. The **Support** -> **Logging** page displays the active log in the
admin UI.

Set the following positive whole numbers under **Settings** → **Logging**.
Saving applies the changes without a server restart.

| Setting | ConfigElement key | Default |
|---|---|---|
| Events per file | `log.events_per_file` | 10,000 |
| Files to keep | `log.retained_files` | 50 |

The server archives a full file before writing the next event. A multiline
event counts once. Reducing the event limit leaves the existing file intact
until the next event. Archives have sequential names such as
`ErsatzRS.00000000000000000001.log`. The active file keeps the name
`ErsatzRS.log`.

Retention includes the active file. With the defaults, the server keeps up
to 49 archives. Lowering retention can immediately delete the oldest
archives. Set it to 1 to keep only the active log. This limit does not apply
to console output, FFmpeg reports or unrelated files.

Keep `.ErsatzRS.rotation` in the log directory. It coordinates writers and
stores the event count across restarts. When the count is unavailable, for
example on upgrade, the server counts lines in the existing log up to the
configured limit. A legacy log with multiline entries can therefore rotate
early.

## Remote Stream producer failures

A failed add-on-backed Remote Stream records one structured warning with these
safe correlation fields:

| Field | Meaning |
|---|---|
| `surface` | `hls`, `mpeg-ts`, or `probe` |
| `channel_number` | The playback channel, or `n/a` for a probe |
| `producer` | Executable file name only, never its full path |
| `seek` | Effective source-side seek, or `not-configured` |
| `failure_kind` | `producer-exit` or `producer-wait` |
| `status` / `error` | Process exit status or wait error |
| `stderr_bytes` | Size of the captured rolling stderr tail before sanitation |
| `stderr_excerpt` | Sanitized tail, bounded to 2 KiB |

Before the excerpt reaches the logger, ErsatzRS removes URL paths and query
parameters, authentication and cookie values, common token assignments, control
characters, and local filesystem paths. The excerpt is intended to retain the
add-on's error class, not its complete command or response. Cancellation and
a consumer closing a healthy producer pipe remain debug-level lifecycle events.
