#!/usr/bin/env bash
# Audit exactly the patched source used for this candidate's packages.
set -euo pipefail

review=${1:?expected a reviewed candidate manifest}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
url=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["source_archive_url"])' "$review")
curl -fsSL --retry 3 "$url" -o "$work/source.tar.gz"
python3 scripts/release/prepare-next-source.py --source-archive "$work/source.tar.gz" --output "$work/source" --manifest "$review"
(cd "$work/source" && cargo deny --locked check advisories)
