#!/usr/bin/env sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
OUT_DIR="${1:-$SCRIPT_DIR/build}"
STUBS_DIR="$OUT_DIR/stubs"
CLASSES_DIR="$OUT_DIR/classes"
JAR_PATH="$OUT_DIR/oxide-companion.jar"

rm -rf "$STUBS_DIR" "$CLASSES_DIR"
mkdir -p "$STUBS_DIR" "$CLASSES_DIR"

# 1. Compile minimal compile-only API stubs (Mixin/ASM/MC parameter types — NEVER packaged into JAR)
STUB_SOURCES=$(find "$SCRIPT_DIR/compile-stubs" -name '*.java' | sort)
javac --release 22 -d "$STUBS_DIR" $STUB_SOURCES

# 2. Compile Oxide Companion Mod + Rust FFM ABI v7 Bridge + Mixins against stubs (Java 22+ FFM API)
MOD_SOURCES=$(find "$SCRIPT_DIR/src/main/java" -name '*.java' | sort)
javac --release 22 -cp "$STUBS_DIR" -d "$CLASSES_DIR" $MOD_SOURCES

# 3. Copy Fabric metadata & Mixin config ONLY (never compile-stubs)
cp "$SCRIPT_DIR/src/main/resources/fabric.mod.json" "$CLASSES_DIR/fabric.mod.json"
cp "$SCRIPT_DIR/src/main/resources/oxide-companion.mixins.json" "$CLASSES_DIR/oxide-companion.mixins.json"

jar cf "$JAR_PATH" -C "$CLASSES_DIR" .
echo "Built $JAR_PATH (Java 22+ FFM ABI v7 + C2 FastHandles + 17 Mixins + F3 HUD)"
