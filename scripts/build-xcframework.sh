#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

if [ -z "${CARGO:-}" ]; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then
        CARGO="$HOME/.cargo/bin/cargo"
    else
        CARGO=cargo
    fi
fi

export IPHONEOS_DEPLOYMENT_TARGET="${IPHONEOS_DEPLOYMENT_TARGET:-17.0}"
targets="aarch64-apple-ios aarch64-apple-ios-sim"

for target in $targets; do
    "$CARGO" build -p gazette-core --release --target "$target"
done

headers="$root/target/xcframework-headers"
output="$root/ios/GazetteCore.xcframework"
rm -rf "$headers" "$output"
mkdir -p "$headers"
cp core/include/gazette.h core/include/module.modulemap "$headers/"

set --
for target in $targets; do
    set -- "$@" -library "$root/target/$target/release/libgazette_core.a" -headers "$headers"
done
xcodebuild -create-xcframework "$@" -output "$output"
echo "$output"
