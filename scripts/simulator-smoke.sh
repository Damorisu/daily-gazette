#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
app="$root/ios/build/Debug-iphonesimulator/Gazette.app"
out="${1:-$root/ios/build/screens}"
bundle=io.github.damorisu.dailygazette

[ -d "$app" ] || { echo "앱이 없음: $app" >&2; exit 1; }
mkdir -p "$out"

device=$(xcrun simctl list devices available | grep -E '^ +iPhone' | head -1 | sed -E 's/.*\(([0-9A-F-]{36})\).*/\1/')
[ -n "$device" ] || { echo "iPhone 시뮬레이터가 없음" >&2; exit 1; }
echo "시뮬레이터: $device"

xcrun simctl boot "$device" 2>/dev/null || true
xcrun simctl bootstatus "$device" -b
xcrun simctl install "$device" "$app"

xcrun simctl launch "$device" "$bundle"
sleep "${WAIT_LIST:-45}"
xcrun simctl io "$device" screenshot "$out/today.png"

xcrun simctl terminate "$device" "$bundle"
xcrun simctl launch "$device" "$bundle" -open-first
sleep "${WAIT_OPEN:-20}"
xcrun simctl io "$device" screenshot "$out/open.png"

data=$(xcrun simctl get_app_container "$device" "$bundle" data)
items="$data/Library/Application Support/Gazette/items.jsonl"
count=$(wc -l < "$items" | tr -d ' ')
echo "저장된 항목: $count"
[ "$count" -gt 0 ]
