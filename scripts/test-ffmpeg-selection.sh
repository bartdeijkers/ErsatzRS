#!/usr/bin/env bash
# Offline regression checks for local Linux runners.
set -euo pipefail
cd "$(dirname "$0")"
source ./test-ffmpeg.sh

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp/home"
unset ERSATZRS_APP_STATE_DIR ERSATZRS_FFMPEG_DIR ERSATZRS_FFMPEG_RELEASE_TAG
unset ErsatzRS_FFMPEG__PATH ErsatzRS_FFPROBE__PATH ERSATZRS_FFMPEG__PATH ERSATZRS_FFPROBE__PATH
unset FFMPEG_PATH FFPROBE_PATH ERSATZRS_FFPROBE
bin="$HOME/.ersatzrs/ffmpeg/current/bin"
mkdir -p "$bin" "$tmp/override/bin"

fake_tool() {
  printf '#!/bin/sh\necho "%s version %s"\n' "${1##*/}" "$2" > "$1"
  chmod +x "$1"
}

for tool in ffmpeg ffprobe; do
  fake_tool "$bin/$tool" n9.1-ErsatzRS-2.1.0
  fake_tool "$tmp/override/bin/$tool" custom
done
export PATH="$tmp/override/bin:$PATH"

(
  configure_test_ffmpeg rust
  [[ "$(command -v ffprobe)" == "$bin/ffprobe" && "$(command -v ffmpeg)" == "$bin/ffmpeg" ]]
  [[ -z "${FFMPEG_PATH:-}${FFPROBE_PATH:-}${ERSATZRS_FFPROBE:-}${ErsatzRS_FFMPEG__PATH:-}${ErsatzRS_FFPROBE__PATH:-}" ]]
)
(
  configure_test_ffmpeg server
  [[ "$ErsatzRS_FFMPEG__PATH" == "$bin/ffmpeg" && "$FFPROBE_PATH" == "$bin/ffprobe" ]]
)
(
  export ERSATZRS_FFMPEG_DIR="$tmp/override"
  configure_test_ffmpeg
  [[ "$FFMPEG_PATH" == "$tmp/override/bin/ffmpeg" && "$FFPROBE_PATH" == "$tmp/override/bin/ffprobe" ]]
)
(
  export ERSATZRS_APP_STATE_DIR="$tmp/empty"
  configure_test_ffmpeg server
  [[ "${ERSATZRS_FFMPEG_RELEASE_TAG:-}" == 2.1.1 && -z "${FFMPEG_PATH:-}" ]]
)
(
  export FFMPEG_PATH="$tmp/override/bin/ffmpeg"
  configure_test_ffmpeg
  [[ "$FFPROBE_PATH" == "$tmp/override/bin/ffprobe" ]]
)
(
  configure_test_ffmpeg app
  [[ -z "${FFMPEG_PATH:-}${FFPROBE_PATH:-}${ErsatzRS_FFMPEG__PATH:-}${ErsatzRS_FFPROBE__PATH:-}" ]]
  export ERSATZRS_FFMPEG_RELEASE_TAG=test-pin
  configure_test_ffmpeg server
  [[ -z "${FFMPEG_PATH:-}" ]]
  if configure_test_ffmpeg acquired; then echo "accepted an unverified pin" >&2; exit 1; fi
  echo test-pin > "$bin/../../current-tag"
  configure_test_ffmpeg acquired
  [[ "$FFPROBE_PATH" == "$bin/ffprobe" ]]
)
(
  export ERSATZRS_FFPROBE="$tmp/override/bin/ffprobe"
  configure_test_ffmpeg
  [[ "$FFMPEG_PATH" == "$tmp/override/bin/ffmpeg" && "$FFPROBE_PATH" == "$ERSATZRS_FFPROBE" ]]
)
(
  configure_rust_test_ffmpeg -p ersatzrs-scanner --run-ignored ignored-only
  [[ "$FFMPEG_PATH" == "$bin/ffmpeg" && "$ERSATZRS_FFPROBE" == "$bin/ffprobe" ]]
)
(
  export ERSATZRS_APP_STATE_DIR="$tmp/empty"
  configure_rust_test_ffmpeg -p ersatzrs-core --run-ignored ignored-only
  if configure_rust_test_ffmpeg -p ersatzrs-scanner --run-ignored=ignored-only; then
    echo "missing tools allowed a silent skip" >&2
    exit 1
  fi
)
(
  export GITHUB_ACTIONS=true ERSATZRS_FFMPEG_RELEASE_TAG=2.1.1
  export ERSATZRS_FFMPEG_DIR="$tmp/override" ERSATZRS_FFMPEG_DOWNLOAD=false
  export FFMPEG_PATH="$tmp/override/bin/ffmpeg" ERSATZRS_FFPROBE="$tmp/override/bin/ffprobe"
  clear_ci_ffmpeg_overrides
  [[ -z "${ERSATZRS_FFMPEG_DOWNLOAD+x}${FFMPEG_PATH+x}${ERSATZRS_FFPROBE+x}" ]]
  if configure_test_ffmpeg acquired; then echo "accepted stale release" >&2; exit 1; fi
  echo 2.1.1 > "$bin/../../current-tag"
  configure_test_ffmpeg acquired
  [[ "$FFMPEG_PATH" == "$bin/ffmpeg" && "$FFPROBE_PATH" == "$bin/ffprobe" ]]
)
fake_tool "$bin/ffprobe" n9.1-20261223
if configure_test_ffmpeg; then echo "accepted mismatched builds" >&2; exit 1; fi
fake_tool "$bin/ffmpeg" n9.1-20261223
./test-ffmpeg.sh ffprobe -version | grep -Fx 'ffprobe version n9.1-20261223'
for tool in ffmpeg ffprobe; do fake_tool "$bin/$tool" n9.10; done
if configure_test_ffmpeg; then echo "accepted a different minor version" >&2; exit 1; fi
if GITHUB_ACTIONS=true ERSATZRS_FFMPEG_RELEASE_TAG=2.1.1 configure_test_ffmpeg acquired; then
  echo "accepted a wrong CI version with a matching tag" >&2
  exit 1
fi
echo 'Managed FFmpeg selection checks passed'
