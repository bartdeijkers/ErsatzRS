#!/usr/bin/env bash
# Each Next fixture may write channel1 reports and prepared media. Leave the
# data root absent for the background-gap fixture until the test creates it.
set -euo pipefail
root="$(mktemp -d "${TMPDIR:?}/case-XXXXXXXX")"
export TMPDIR="$root"
export ERSATZRS_APP_DATA_DIR="$root/app-data"
export ERSATZRS_APP_STATE_DIR="$root/state"
exec "$@"
