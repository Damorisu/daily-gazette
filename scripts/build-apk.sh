#!/bin/sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
CHECK=false
case "${1:-}" in
    --check) CHECK=true ;;
    '') ;;
    *) echo "사용법: $0 [--check]" >&2; exit 1 ;;
esac
SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}
latest() {
    for entry in "$1"/*; do
        [ -d "$entry" ] && basename "$entry"
    done | sort -t . -k1,1n -k2,2n -k3,3n | tail -n 1
}
ANDROID_HOME=$SDK
export ANDROID_HOME
TOOLS="$SDK/build-tools/$(latest "$SDK/build-tools")"
if [ -n "${ANDROID_PLATFORM:-}" ]; then
    PLATFORM=${ANDROID_PLATFORM#android-}
else
    PLATFORM=$(for entry in "$SDK"/platforms/android-*; do [ -d "$entry" ] && basename "$entry" | cut -d- -f2; done | sort -t . -k1,1n -k2,2n | tail -n 1)
fi
TARGET_API=${PLATFORM%%.*}
JAR="$SDK/platforms/android-$PLATFORM/android.jar"
[ -f "$JAR" ] || { echo "Android platform을 찾을 수 없습니다: $JAR" >&2; exit 1; }
for tool in aapt2 d8 zipalign apksigner; do
    [ -x "$TOOLS/$tool" ] || { echo "build-tools 도구가 없습니다: $tool" >&2; exit 1; }
done
if [ -z "${JAVA_HOME:-}" ] && [ -x /usr/libexec/java_home ]; then
    JAVA_HOME=$(/usr/libexec/java_home -v 17)
    export JAVA_HOME
fi
if [ -n "${JAVA_HOME:-}" ]; then PATH="$JAVA_HOME/bin:$PATH"; export PATH; fi
OUT="$ROOT/build/android"
mkdir -p "$OUT"
rm -rf "$OUT/classes" "$OUT/dex" "$OUT/generated" "$OUT/package" "$OUT/resources.zip"
mkdir -p "$OUT/classes" "$OUT/dex" "$OUT/generated" "$OUT/package"
VERSION_CODE=${VERSION_CODE:-$(($(date +%s) / 60))}
VERSION_NAME=${VERSION_NAME:-1.0.0}
"$TOOLS/aapt2" compile --dir "$ROOT/android/res" -o "$OUT/resources.zip"
"$TOOLS/aapt2" link -o "$OUT/resources.apk" -I "$JAR" --manifest "$ROOT/android/AndroidManifest.xml" --min-sdk-version 26 --target-sdk-version "$TARGET_API" --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" --java "$OUT/generated" "$OUT/resources.zip"
find "$ROOT/android/java" "$OUT/generated" -name '*.java' -print > "$OUT/sources.list"
while IFS= read -r source; do printf '"%s"\n' "$source"; done < "$OUT/sources.list" > "$OUT/javac.args"
javac --release 17 -classpath "$JAR" -d "$OUT/classes" @"$OUT/javac.args"
(cd "$OUT/classes" && jar cf "$OUT/classes.jar" .)
"$TOOLS/d8" --min-api 26 --lib "$JAR" --output "$OUT/dex" "$OUT/classes.jar"
if [ "$CHECK" = true ]; then
    echo "Android 리소스·Java·DEX 검사 통과"
    exit 0
fi
NDK=${ANDROID_NDK_HOME:-${ANDROID_NDK_LATEST_HOME:-}}
if [ -z "$NDK" ] && [ -d "$SDK/ndk" ]; then NDK="$SDK/ndk/$(latest "$SDK/ndk")"; fi
[ -n "$NDK" ] && [ -d "$NDK" ] || { echo "NDK가 없습니다. --check로 Java와 리소스를 검사할 수 있습니다" >&2; exit 1; }
case "$(uname -s)" in
    Darwin) HOST=darwin-x86_64 ;;
    Linux) HOST=linux-x86_64 ;;
    *) echo "지원하지 않는 빌드 호스트" >&2; exit 1 ;;
esac
if [ -z "${CARGO:-}" ]; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then CARGO="$HOME/.cargo/bin/cargo"; else CARGO=cargo; fi
fi
for ABI in ${ABIS:-arm64-v8a x86_64}; do
    case "$ABI" in
        arm64-v8a) TARGET=aarch64-linux-android; LINKER_VAR=CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER ;;
        x86_64) TARGET=x86_64-linux-android; LINKER_VAR=CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER ;;
        *) echo "지원하지 않는 ABI: $ABI" >&2; exit 1 ;;
    esac
    LINKER="$NDK/toolchains/llvm/prebuilt/$HOST/bin/${TARGET}26-clang"
    [ -x "$LINKER" ] || { echo "NDK 링커가 없습니다: $LINKER" >&2; exit 1; }
    TARGET_ENV=$(printf '%s' "$TARGET" | tr '-' '_')
    AR="$NDK/toolchains/llvm/prebuilt/$HOST/bin/llvm-ar"
    (cd "$ROOT" && env "CC_$TARGET=$LINKER" "AR_$TARGET=$AR" "CC_$TARGET_ENV=$LINKER" "AR_$TARGET_ENV=$AR" "$LINKER_VAR=$LINKER" RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-lc++_shared -C link-arg=-Wl,--no-undefined" "$CARGO" build -p gazette-app --release --lib --target "$TARGET" --target-dir "$OUT/rust")
    mkdir -p "$OUT/package/lib/$ABI"
    LIB="$OUT/rust/$TARGET/release/libgazette.so"
    cp "$LIB" "$OUT/package/lib/$ABI/"
    "$NDK/toolchains/llvm/prebuilt/$HOST/bin/llvm-readelf" -d "$LIB" > "$OUT/needed-$ABI.txt"
    "$NDK/toolchains/llvm/prebuilt/$HOST/bin/llvm-nm" -D --undefined-only "$LIB" > "$OUT/undefined-$ABI.txt"
    if grep -q '__ndk1' "$OUT/undefined-$ABI.txt" && ! grep -q 'NEEDED.*libc++_shared.so' "$OUT/needed-$ABI.txt"; then
        echo "C++ 미해결 심볼에 필요한 libc++_shared.so 의존성이 없습니다: $ABI" >&2
        exit 1
    fi
    if grep -q 'NEEDED.*libc++_shared.so' "$OUT/needed-$ABI.txt"; then
        cp "$NDK/toolchains/llvm/prebuilt/$HOST/sysroot/usr/lib/$TARGET/libc++_shared.so" "$OUT/package/lib/$ABI/"
    fi
done
cp "$OUT/resources.apk" "$OUT/unsigned.apk"
cp "$OUT/dex/"*.dex "$OUT/package/"
(cd "$OUT/package" && zip -q -r -0 "$OUT/unsigned.apk" .)
"$TOOLS/zipalign" -P 16 -f 4 "$OUT/unsigned.apk" "$OUT/aligned.apk"
if [ -n "${KEYSTORE:-}" ]; then
    : "${KEYSTORE_PASSWORD:?KEYSTORE_PASSWORD가 필요합니다}"
    KEY_ALIAS=${KEY_ALIAS:-gazette}
else
    KEYSTORE="$HOME/.android/daily-gazette-debug.keystore"
    KEYSTORE_PASSWORD=android
    KEY_ALIAS=gazette
    if [ ! -f "$KEYSTORE" ]; then
        mkdir -p "$(dirname "$KEYSTORE")"
        keytool -genkeypair -keystore "$KEYSTORE" -storepass "$KEYSTORE_PASSWORD" -keypass "$KEYSTORE_PASSWORD" -alias "$KEY_ALIAS" -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Daily Gazette Debug"
    fi
fi
export KEYSTORE_PASSWORD
"$TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-key-alias "$KEY_ALIAS" --ks-pass env:KEYSTORE_PASSWORD --key-pass env:KEYSTORE_PASSWORD --out "$OUT/gazette.apk" "$OUT/aligned.apk"
"$TOOLS/apksigner" verify "$OUT/gazette.apk"
echo "$OUT/gazette.apk"
