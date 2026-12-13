#!/usr/bin/env bash
# Create the playback fixture once in a newly bootstrapped test database.
set -euo pipefail

number="${2:-1}"
[[ "$number" =~ ^[0-9]+([.][0-9]+)?$ ]] || { echo "Invalid fixture channel number" >&2; exit 1; }
sqlite3 -bail -cmd '.timeout 30000' -cmd 'PRAGMA foreign_keys=ON' \
  -cmd ".parameter set :number \"'$number'\"" "$1" < "$(dirname "$0")/seed-channel.sql"
