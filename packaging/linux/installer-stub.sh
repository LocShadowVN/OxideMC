#!/usr/bin/env sh
set -eu

PREFIX="${OXIDEMC_PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
LIB_DIR="$PREFIX/lib/oxidemc"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"

echo "Installing OxideMC Launcher to $PREFIX ..."
mkdir -p "$BIN_DIR" "$LIB_DIR" "$APP_DIR" "$ICON_DIR"

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

ARCHIVE_LINE="$(awk '/^__ARCHIVE_BELOW__$/{print NR + 1; exit 0;}' "$0")"
tail -n +"$ARCHIVE_LINE" "$0" | tar -xz -C "$TMP_DIR"

# Atomic install via temp + mv avoids ETXTBSY when self-updating a running OxideMC instance
install -m 0755 "$TMP_DIR/oxidemc" "$BIN_DIR/oxidemc.new"
mv -f "$BIN_DIR/oxidemc.new" "$BIN_DIR/oxidemc"
install -m 0644 "$TMP_DIR/liboxidemc_native.so" "$LIB_DIR/liboxidemc_native.so.new"
mv -f "$LIB_DIR/liboxidemc_native.so.new" "$LIB_DIR/liboxidemc_native.so"
if [ -f "$TMP_DIR/oxide-companion.jar" ]; then
  install -m 0644 "$TMP_DIR/oxide-companion.jar" "$LIB_DIR/oxide-companion.jar.new"
  mv -f "$LIB_DIR/oxide-companion.jar.new" "$LIB_DIR/oxide-companion.jar"
fi
install -m 0644 "$TMP_DIR/oxidemc.svg" "$ICON_DIR/oxidemc.svg"

sed "s|Exec=/usr/bin/oxidemc|Exec=$BIN_DIR/oxidemc|" "$TMP_DIR/oxidemc.desktop" > "$APP_DIR/oxidemc.desktop"
chmod 0644 "$APP_DIR/oxidemc.desktop"

cat > "$BIN_DIR/oxidemc-uninstall" <<EOF
#!/usr/bin/env sh
set -eu
rm -f "$BIN_DIR/oxidemc" "$BIN_DIR/oxidemc-uninstall" "$APP_DIR/oxidemc.desktop" "$ICON_DIR/oxidemc.svg"
rm -rf "$LIB_DIR"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" || true
echo "OxideMC uninstalled from $PREFIX."
EOF
chmod 0755 "$BIN_DIR/oxidemc-uninstall"

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APP_DIR" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" || true

echo "OxideMC installed successfully!"
echo "Launch from your application menu or run: $BIN_DIR/oxidemc"
echo "To uninstall later, run: $BIN_DIR/oxidemc-uninstall"
exit 0
__ARCHIVE_BELOW__
