#!/bin/sh
set -eu

ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
# 发布流程通过 RELEASE_VERSION 传入标签里的版本号。
VERSION="${RELEASE_VERSION:-0.1.4}"
ARCH="amd64"
STAGE="$ROOT/dist/linux-deb"
OUT="$ROOT/dist/quadrant-focus_${VERSION}_${ARCH}.deb"

cd "$ROOT"
python3 packaging/make-icons.py
cargo build --release --features desktop
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

rm -rf "$STAGE"
mkdir -p \
  "$STAGE/DEBIAN" \
  "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/icons/hicolor/48x48/apps" \
  "$STAGE/usr/share/icons/hicolor/64x64/apps" \
  "$STAGE/usr/share/icons/hicolor/128x128/apps" \
  "$STAGE/usr/share/icons/hicolor/256x256/apps" \
  "$STAGE/usr/share/doc/quadrant-focus"

install -m 755 "$TARGET_DIR/release/quadrant-focus" "$STAGE/usr/bin/quadrant-focus"
install -m 755 packaging/linux/quadrant-focus-desktop "$STAGE/usr/bin/quadrant-focus-desktop"
install -m 755 packaging/linux/quadrant-focus-window.py "$STAGE/usr/bin/quadrant-focus-window"
install -m 644 packaging/linux/quadrant-focus.desktop "$STAGE/usr/share/applications/quadrant-focus.desktop"
install -m 644 packaging/linux/icons/quadrant-focus-48.png "$STAGE/usr/share/icons/hicolor/48x48/apps/quadrant-focus.png"
install -m 644 packaging/linux/icons/quadrant-focus-64.png "$STAGE/usr/share/icons/hicolor/64x64/apps/quadrant-focus.png"
install -m 644 packaging/linux/icons/quadrant-focus-128.png "$STAGE/usr/share/icons/hicolor/128x128/apps/quadrant-focus.png"
install -m 644 packaging/linux/icons/quadrant-focus-256.png "$STAGE/usr/share/icons/hicolor/256x256/apps/quadrant-focus.png"
install -m 644 LICENSE "$STAGE/usr/share/doc/quadrant-focus/copyright"

cat >"$STAGE/DEBIAN/control" <<EOF
Package: quadrant-focus
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Depends: python3, python3-gi, gir1.2-gtk-3.0, gir1.2-webkit2-4.1 | gir1.2-webkit2-4.0, curl
Maintainer: mxm
Description: 象限专注
 四象限待办清单，支持分段计时和统计。
EOF

mkdir -p "$ROOT/dist"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT"
echo "$OUT"
