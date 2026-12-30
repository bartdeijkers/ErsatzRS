#!/usr/bin/env bash
# Self-hosted runners may inherit the operator's settings. Keep the job's
# release tag and let only the managed package provide executable paths.
clear_ci_ffmpeg_overrides() {
  unset ERSATZRS_FFMPEG_DIR FFMPEG_PATH FFPROBE_PATH ERSATZRS_FFMPEG ERSATZRS_FFPROBE
  unset ErsatzRS_FFMPEG__PATH ErsatzRS_FFPROBE__PATH ERSATZRS_FFMPEG__PATH ERSATZRS_FFPROBE__PATH
  unset ERSATZRS_NEXT_TEST_FFMPEG ERSATZRS_NEXT_TEST_FFPROBE ERSATZRS_TELETEXT_TEST_FFMPEG
  unset ERSATZRS_FFMPEG_DOWNLOAD
}

# Source before isolating HOME or ERSATZRS_APP_STATE_DIR in a test runner.
# Standalone playback checks require the pair. Server startup can acquire it,
# and ordinary Rust tests can run without media tools.
configure_test_ffmpeg() {
  local mode="${1:-required}" state="${ERSATZRS_APP_STATE_DIR:-$HOME/.ersatzrs}"
  local root="${ERSATZRS_FFMPEG_DIR:-$state/ffmpeg/current}" suffix="" version
  local ffmpeg="${ErsatzRS_FFMPEG__PATH:-${ERSATZRS_FFMPEG__PATH:-${FFMPEG_PATH:-}}}"
  local ffprobe="${ErsatzRS_FFPROBE__PATH:-${ERSATZRS_FFPROBE__PATH:-${FFPROBE_PATH:-${ERSATZRS_FFPROBE:-}}}}"

  # Normal server startup owns discovery, validation and updates. Only
  # disposable servers need paths from the caller before HOME changes.
  if [[ -z "$ffmpeg$ffprobe${ERSATZRS_FFMPEG_DIR:-}" ]]; then
    [[ "$mode" != app ]] || return 0
    if [[ "$mode" == server && -n "${ERSATZRS_FFMPEG_RELEASE_TAG:-}" ]]; then
      return 0
    fi
  fi
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
      suffix=.exe
      root="$(cygpath -u "$root")"
      if [[ -n "$ffmpeg" ]]; then ffmpeg="$(cygpath -u "$ffmpeg")"; fi
      if [[ -n "$ffprobe" ]]; then ffprobe="$(cygpath -u "$ffprobe")"; fi
      ;;
  esac

  if [[ -n "$ffmpeg" || -n "$ffprobe" ]]; then
    if [[ -n "$ffmpeg" && "$ffmpeg" != */* ]]; then ffmpeg="$(command -v "$ffmpeg")" || return 1; fi
    if [[ -n "$ffprobe" && "$ffprobe" != */* ]]; then ffprobe="$(command -v "$ffprobe")" || return 1; fi
    # Derive a missing sibling from the operator's directory, never from another install.
    [[ -n "$ffmpeg" ]] || ffmpeg="$(dirname "$ffprobe")/ffmpeg$suffix"
    [[ -n "$ffprobe" ]] || ffprobe="$(dirname "$ffmpeg")/ffprobe$suffix"
  else
    ffmpeg="$root/bin/ffmpeg$suffix"
    ffprobe="$root/bin/ffprobe$suffix"
    if [[ "$mode" == acquired && -n "${ERSATZRS_FFMPEG_RELEASE_TAG:-}" ]]; then
      if [[ ! -f "$root/../current-tag" || "$(<"$root/../current-tag")" != "$ERSATZRS_FFMPEG_RELEASE_TAG" ]]; then
        echo "Expected managed FFmpeg release $ERSATZRS_FFMPEG_RELEASE_TAG after startup" >&2
        return 1
      fi
    fi
    # Local operators may pin a different release. CI always requires 9.1.
    if [[ -z "${ERSATZRS_FFMPEG_DIR:-}" ]] &&
       [[ "$mode" != acquired || "${GITHUB_ACTIONS:-}" == true || -z "${ERSATZRS_FFMPEG_RELEASE_TAG:-}" ]]; then
      local tool build="" name
      for tool in "$ffmpeg" "$ffprobe"; do
        name="${tool##*/}"
        if [[ ! -x "$tool" ]] || ! version=$("$tool" -version 2>/dev/null) ||
            [[ ! "$version" =~ ^"${name%.exe} version "(n?9\.1([.-][^[:space:]]+)?)([[:space:]]|$) ]] ||
            [[ -n "$build" && "$build" != "${BASH_REMATCH[1]}" ]]; then
          echo "Managed ErsatzRS-FFmpeg 9.1 unavailable at $root/bin." >&2
          case "$mode" in
            server) export ERSATZRS_FFMPEG_RELEASE_TAG="${ERSATZRS_FFMPEG_RELEASE_TAG:-2.1.1}"; return 0 ;;
            rust) return 0 ;;
            *) echo "Provision the managed runtime or set ERSATZRS_FFMPEG_DIR." >&2; return 1 ;;
          esac
        fi
        build="${BASH_REMATCH[1]}"
      done
    fi
  fi
  if [[ ! -x "$ffmpeg" || ! -x "$ffprobe" ]]; then
    echo "Expected executable FFmpeg and ffprobe at $ffmpeg and $ffprobe" >&2
    return 1
  fi

  local bin lib
  bin="$(cd "$(dirname "$ffmpeg")" && pwd)"
  ffmpeg="$bin/${ffmpeg##*/}"
  ffprobe="$(cd "$(dirname "$ffprobe")" && pwd)/${ffprobe##*/}"
  lib="$(dirname "$bin")/lib"
  if [[ -d "$bin/lib" ]]; then lib="$bin/lib"; fi
  export PATH="$bin:$PATH"
  if [[ -n "$suffix" ]]; then
    ffmpeg="$(cygpath -m "$ffmpeg")"
    ffprobe="$(cygpath -m "$ffprobe")"
  elif [[ -d "$lib" && "$lib" != /usr/lib && "$lib" != /lib ]]; then
    export LD_LIBRARY_PATH="$lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
  fi
  # Runtime-manager tests must not inherit synthetic application overrides.
  if [[ "$mode" != rust ]]; then
    export ErsatzRS_FFMPEG__PATH="$ffmpeg" ErsatzRS_FFPROBE__PATH="$ffprobe"
    export FFMPEG_PATH="$ffmpeg" FFPROBE_PATH="$ffprobe"
  fi
  if [[ "$mode" == media ]]; then
    # The scanner's ignored fixtures consult this alias before searching PATH.
    export ERSATZRS_FFPROBE="$ffprobe"
  fi
  export ERSATZRS_FFMPEG="${ERSATZRS_FFMPEG:-$ffmpeg}"
  export ERSATZRS_NEXT_TEST_FFMPEG="${ERSATZRS_NEXT_TEST_FFMPEG:-$ffmpeg}"
  export ERSATZRS_NEXT_TEST_FFPROBE="${ERSATZRS_NEXT_TEST_FFPROBE:-$ffprobe}"
}

# Do not let an explicitly requested media fixture silently skip or use a
# system tool. Ordinary unit tests must still exercise runtime discovery.
configure_rust_test_ffmpeg() {
  local args=" $* "
  if [[ "$args" =~ --run-ignored[=[:space:]]ignored-only[[:space:]] &&
        "$args" =~ ersatzrs-scanner|ffmpeg|ffprobe|hardware_graph|local_music_video|local_scan|local_television|playback|teletext|drawvg ]]; then
    configure_test_ffmpeg media
  else
    configure_test_ffmpeg rust
  fi
}

# Also wrap direct commands that generate media before launching a server.
if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  set -euo pipefail
  if [[ $# -eq 0 ]]; then
    echo "Usage: $0 COMMAND [ARGS...]" >&2
    exit 2
  fi
  configure_test_ffmpeg
  exec "$@"
fi
