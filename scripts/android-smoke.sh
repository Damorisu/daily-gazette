#!/bin/sh
set -eu
[ "$#" -eq 2 ] || { echo "사용법: $0 <apk> <화면 폴더>" >&2; exit 1; }
[ "${CI:-}" = true ] || { echo "CI에서만 실행할 수 있습니다" >&2; exit 1; }
SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}
ADB="$SDK/platform-tools/adb"
PORT=${EMULATOR_PORT:-5580}
SERIAL="emulator-$PORT"
APK=$1
SCREENS=$2
mkdir -p "$SCREENS"
"$SDK/emulator/emulator" -avd "${AVD:-gazette}" -port "$PORT" -no-window -no-audio -no-boot-anim -gpu swiftshader_indirect -no-snapshot -no-metrics -memory 2048 -cores 2 -feature -Vulkan > "$SCREENS/emulator.log" 2>&1 &
EMULATOR_PID=$!
cleanup() {
    "$ADB" -s "$SERIAL" exec-out screencap -p > "$SCREENS/final.png" 2>/dev/null || true
    "$ADB" -s "$SERIAL" logcat -d > "$SCREENS/logcat.txt" 2>&1 || true
    "$ADB" -s "$SERIAL" emu kill >/dev/null 2>&1 || true
    kill "$EMULATOR_PID" >/dev/null 2>&1 || true
    wait "$EMULATOR_PID" 2>/dev/null || true
}
trap cleanup EXIT
trap 'exit 1' INT TERM
READY=false
for attempt in $(seq 1 180); do
    kill -0 "$EMULATOR_PID" 2>/dev/null || { echo "에뮬레이터가 종료되었습니다" >&2; exit 1; }
    if [ "$("$ADB" -s "$SERIAL" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then READY=true; break; fi
    sleep 2
done
[ "$READY" = true ] || { echo "부팅 시간 초과" >&2; exit 1; }
"$ADB" -s "$SERIAL" shell settings put global window_animation_scale 0
"$ADB" -s "$SERIAL" shell settings put global transition_animation_scale 0
"$ADB" -s "$SERIAL" shell settings put global animator_duration_scale 0
"$ADB" -s "$SERIAL" shell wm size 720x1280
"$ADB" -s "$SERIAL" shell wm density 240
"$ADB" -s "$SERIAL" shell input keyevent 82
sleep 20
"$ADB" -s "$SERIAL" shell am force-stop com.google.android.apps.nexuslauncher
"$ADB" -s "$SERIAL" shell input keyevent 4
"$ADB" -s "$SERIAL" shell 'echo "chrome --no-first-run --disable-fre --no-default-browser-check" > /data/local/tmp/chrome-command-line'
"$ADB" -s "$SERIAL" shell am set-debug-app --persistent com.android.chrome
"$ADB" -s "$SERIAL" install -r "$APK"
"$ADB" -s "$SERIAL" logcat -c
"$ADB" -s "$SERIAL" shell am start -W -n io.github.damorisu.gazette/.MainActivity
POPULATED=false
for attempt in $(seq 1 60); do
    "$ADB" -s "$SERIAL" shell uiautomator dump /sdcard/gazette.xml >/dev/null 2>&1 || true
    "$ADB" -s "$SERIAL" pull /sdcard/gazette.xml "$SCREENS/today.xml" >/dev/null 2>&1 || true
    if grep -Eq 'text="\[(논문|모델|스페이스|뉴스|글)\]' "$SCREENS/today.xml"; then POPULATED=true; break; fi
    sleep 2
done
[ "$POPULATED" = true ] || { echo "오늘 목록을 확인할 수 없습니다" >&2; exit 1; }
"$ADB" -s "$SERIAL" exec-out screencap -p > "$SCREENS/today.png"
"$ADB" -s "$SERIAL" shell am force-stop io.github.damorisu.gazette
"$ADB" -s "$SERIAL" shell am start -W -n io.github.damorisu.gazette/.MainActivity --ez open_first true
OPENED=false
for attempt in $(seq 1 30); do
    "$ADB" -s "$SERIAL" shell dumpsys activity activities > "$SCREENS/activities.txt"
    if grep -E 'mResumedActivity|topResumedActivity' "$SCREENS/activities.txt" | grep -Eq 'com.android.chrome/|com.google.android.apps.chrome/'; then OPENED=true; break; fi
    sleep 2
done
[ "$OPENED" = true ] || { echo "외부 브라우저 열기를 확인할 수 없습니다" >&2; exit 1; }
sleep 5
"$ADB" -s "$SERIAL" shell uiautomator dump /sdcard/gazette-open.xml >/dev/null
"$ADB" -s "$SERIAL" pull /sdcard/gazette-open.xml "$SCREENS/open.xml" >/dev/null
DISMISS=$(python3 - "$SCREENS/open.xml" <<'PYTHON'
import re
import sys
import xml.etree.ElementTree as ET
for node in ET.parse(sys.argv[1]).iter('node'):
    if node.get('text') == 'No thanks':
        left, top, right, bottom = map(int, re.findall(r'\d+', node.get('bounds')))
        print((left + right) // 2, (top + bottom) // 2)
        break
PYTHON
)
if [ -n "$DISMISS" ]; then
    "$ADB" -s "$SERIAL" shell input tap $DISMISS
fi
sleep 15
"$ADB" -s "$SERIAL" exec-out screencap -p > "$SCREENS/open.png"
"$ADB" -s "$SERIAL" logcat -d > "$SCREENS/logcat.txt"
if grep -q 'FATAL EXCEPTION' "$SCREENS/logcat.txt"; then echo "앱 충돌을 발견했습니다" >&2; exit 1; fi
