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
    [ -s "$SCREENS/today.png" ] || cp "$SCREENS/final.png" "$SCREENS/today.png" 2>/dev/null || true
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
"$ADB" -s "$SERIAL" shell wm size 1080x2400
"$ADB" -s "$SERIAL" shell wm density 420
"$ADB" -s "$SERIAL" shell input keyevent 82
demo() {
    "$ADB" -s "$SERIAL" shell am broadcast -a com.android.systemui.demo -e command "$@" >/dev/null || true
}
"$ADB" -s "$SERIAL" shell settings put global sysui_demo_allowed 1 || true
demo enter
demo clock -e hhmm 0900
demo battery -e level 100 -e plugged false
demo network -e wifi show -e level 4 -e fully true
demo network -e mobile show -e datatype none -e level 4 -e fully true
demo notifications -e visible false
sleep 20
"$ADB" -s "$SERIAL" install -r "$APK"
"$ADB" -s "$SERIAL" logcat -c
"$ADB" -s "$SERIAL" shell am start -W -n io.github.damorisu.gazette/android.app.NativeActivity
for attempt in $(seq 1 30); do sleep 2; done
"$ADB" -s "$SERIAL" exec-out screencap -p > "$SCREENS/today.png"
"$ADB" -s "$SERIAL" logcat -d > "$SCREENS/logcat.txt"
if grep -Ei 'FATAL|panicked' "$SCREENS/logcat.txt"; then echo "앱 충돌을 발견했습니다" >&2; exit 1; fi
"$ADB" -s "$SERIAL" shell pidof io.github.damorisu.gazette > "$SCREENS/process.txt"
[ -s "$SCREENS/process.txt" ] || { echo "앱 프로세스가 종료되었습니다" >&2; exit 1; }
