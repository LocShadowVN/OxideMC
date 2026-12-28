#!/usr/bin/env sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
TEST_LIB=""
if [ "${1:-}" = "--test" ]; then
    TEST_LIB="${2:-}"
    OUT_DIR="${3:-$SCRIPT_DIR/build}"
else
    OUT_DIR="${1:-$SCRIPT_DIR/build}"
fi

STUBS_DIR="$OUT_DIR/stubs"
CLASSES_DIR="$OUT_DIR/classes"
TEST_DIR="$OUT_DIR/test-classes"
JAR_PATH="$OUT_DIR/oxide-companion.jar"

rm -rf "$STUBS_DIR" "$CLASSES_DIR" "$TEST_DIR"
mkdir -p "$STUBS_DIR" "$CLASSES_DIR"

# 1. Compile minimal compile-only API stubs (Mixin/ASM/MC parameter types — NEVER packaged into JAR)
STUB_SOURCES=$(find "$SCRIPT_DIR/compile-stubs" -name '*.java' | sort)
javac --release 22 -d "$STUBS_DIR" $STUB_SOURCES

# 2. Compile Oxide Companion Mod + Rust FFM ABI v8 Bridge + 24 Adaptive Mixins against stubs (Java 22+ FFM API)
MOD_SOURCES=$(find "$SCRIPT_DIR/src/main/java" -name '*.java' | sort)
javac --release 22 -cp "$STUBS_DIR" -d "$CLASSES_DIR" $MOD_SOURCES

# 3. Copy Fabric metadata, Mixin config & mod icon assets ONLY (never compile-stubs or tests)
cp "$SCRIPT_DIR/src/main/resources/fabric.mod.json" "$CLASSES_DIR/fabric.mod.json"
cp "$SCRIPT_DIR/src/main/resources/oxide-companion.mixins.json" "$CLASSES_DIR/oxide-companion.mixins.json"
if [ -d "$SCRIPT_DIR/src/main/resources/assets" ]; then
    cp -r "$SCRIPT_DIR/src/main/resources/assets" "$CLASSES_DIR/"
fi

jar cf "$JAR_PATH" -C "$CLASSES_DIR" .
echo "Built $JAR_PATH (Java 22+ FFM ABI v8 + C2 FastHandles + 24 Adaptive Mixins + F3 HUD)"

# 4. Optional live Java<->Rust FFM integration test when --test <liboxidemc_native> is provided
if [ -n "$TEST_LIB" ]; then
    mkdir -p "$TEST_DIR"
    javac --release 22 -cp "$STUBS_DIR:$CLASSES_DIR" -d "$TEST_DIR" "$SCRIPT_DIR/test/OxideBridgeIntegrationTest.java"
    java --enable-native-access=ALL-UNNAMED -cp "$STUBS_DIR:$CLASSES_DIR:$TEST_DIR" OxideBridgeIntegrationTest "$TEST_LIB"
fi
