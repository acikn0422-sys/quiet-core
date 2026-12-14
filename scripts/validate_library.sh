#!/bin/bash
# Reproducible private acceptance. Keeps its generated evidence; never edits user music.
# cargo must be on PATH. Set QUIET_CORE_NATIVE=1 to opt into a muted real-output probe.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
workspace=$(mktemp -d "${TMPDIR:-/tmp}/quiet-core-task011-acceptance.XXXXXX")
music="$workspace/music"
data="$workspace/app-data"
echo "Evidence directory: $workspace"
python3 "$repo/scripts/make_library_fixtures.py" --output "$music"
cd "$repo/src-tauri"
cargo build --locked --offline --example task011_probe
probe="$repo/src-tauri/target/debug/examples/task011_probe"
"$probe" scan "$music" "$data" > "$workspace/scan.log" 2>&1
cat "$workspace/scan.log"
# A separate process must read the index even with the original source path unavailable.
mv "$music" "$workspace/music-offline"
if "$probe" restart "$music" "$data" > "$workspace/restart.log" 2>&1; then
  mv "$workspace/music-offline" "$music"
else
  mv "$workspace/music-offline" "$music"
  cat "$workspace/restart.log"
  exit 1
fi
cat "$workspace/restart.log"
"$probe" mutate "$music" "$data" > "$workspace/mutate.log" 2>&1
cat "$workspace/mutate.log"
if [ "${QUIET_CORE_NATIVE:-0}" = 1 ]; then
  "$probe" native "$music" "$data" > "$workspace/native.log" 2>&1
  cat "$workspace/native.log"
fi
echo "PASS: evidence retained in $workspace"
