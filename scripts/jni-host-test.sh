#!/bin/sh
set -eu
cd "$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
if [ -z "${JAVA_HOME:-}" ] && [ "$(uname -s)" = Darwin ]; then
    JAVA_HOME=$(/usr/libexec/java_home -v 21)
    export JAVA_HOME
fi
if [ -n "${JAVA_HOME:-}" ]; then
    PATH="$JAVA_HOME/bin:$PATH"
    export PATH
fi
cargo build -p gazette-core
mkdir -p build/hosttest
javac -encoding UTF-8 -d build/hosttest android/hosttest/io/github/damorisu/gazette/Core.java android/hosttest/io/github/damorisu/gazette/HostTest.java
test_dir=$(mktemp -d)
trap 'rm -rf "$test_dir"' EXIT
java -Djava.library.path=target/debug -cp build/hosttest io.github.damorisu.gazette.HostTest "$PWD/tests/fixtures" "$test_dir"
