#!/usr/bin/env sh
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
OUT_DIR="${1:-$SCRIPT_DIR/build}"
CLASSES_DIR="$OUT_DIR/classes"
JAR_PATH="$OUT_DIR/oxide-companion.jar"

rm -rf "$CLASSES_DIR"
mkdir -p "$CLASSES_DIR"

javac --release 25 -d "$CLASSES_DIR" \
  "$SCRIPT_DIR/src/main/java/dev/oxidemc/bridge/OxideNativeBridge.java" \
  "$SCRIPT_DIR/src/main/java/dev/oxidemc/companion/OxideNativeRuntime.java" \
  "$SCRIPT_DIR/src/main/java/dev/oxidemc/companion/OxideCompanionMod.java"

cp "$SCRIPT_DIR/src/main/resources/fabric.mod.json" "$CLASSES_DIR/fabric.mod.json"
jar cf "$JAR_PATH" -C "$CLASSES_DIR" .
echo "Built $JAR_PATH"
