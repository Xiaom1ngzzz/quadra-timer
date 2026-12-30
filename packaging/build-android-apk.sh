#!/bin/sh
set -eu

ROOT="$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)"
ANDROID_HOME="${ANDROID_HOME:-$HOME/.local/android-sdk}"
NDK="$ANDROID_HOME/ndk/26.3.11579264"
BUILD_TOOLS="$ANDROID_HOME/build-tools/34.0.0"
ANDROID_JAR="$ANDROID_HOME/platforms/android-34/android.jar"
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
OUT_DIR="$ROOT/dist/android"
APK_UNSIGNED="$OUT_DIR/quadrant-focus-unsigned.apk"
APK_ALIGNED="$OUT_DIR/quadrant-focus-aligned.apk"
APK_OUT="$ROOT/dist/quadrant-focus-huawei-arm64.apk"
KEYSTORE="${ANDROID_KEYSTORE:-$ROOT/dist/quadrant-focus.jks}"
KEYSTORE_PASS="${ANDROID_KEYSTORE_PASSWORD:-quadrant-focus}"
export KEYSTORE_PASS
WORK="$OUT_DIR/work"

export PATH="$TOOLCHAIN:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android24-clang"
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar"

cd "$ROOT"
python3 packaging/make-icons.py
rustup target add aarch64-linux-android >/dev/null
cargo build --release --target aarch64-linux-android --features mobile
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"

rm -rf "$WORK"
mkdir -p \
  "$WORK/compiled" \
  "$WORK/gen" \
  "$WORK/classes" \
  "$WORK/dex" \
  "$WORK/apk/lib/arm64-v8a" \
  "$OUT_DIR"

cp "$TARGET_DIR/aarch64-linux-android/release/quadrant-focus" "$WORK/apk/lib/arm64-v8a/libquadrantfocus.so"
chmod 755 "$WORK/apk/lib/arm64-v8a/libquadrantfocus.so"

"$BUILD_TOOLS/aapt2" compile --dir packaging/android/res -o "$WORK/compiled"
# aapt2 compile writes one .flat file per resource into the output directory.
MANIFEST="$WORK/AndroidManifest.xml"
cp packaging/android/AndroidManifest.xml "$MANIFEST"
# 发布流程通过 RELEASE_VERSION 传入标签里的版本号，并换算成递增的 versionCode。
if [ -n "${RELEASE_VERSION:-}" ]; then
  VERSION_CODE="$(echo "$RELEASE_VERSION" | awk -F. '{ print $1 * 1000000 + $2 * 1000 + $3 }')"
  sed -i \
    -e "s/android:versionCode=\"[0-9]*\"/android:versionCode=\"$VERSION_CODE\"/" \
    -e "s/android:versionName=\"[^\"]*\"/android:versionName=\"$RELEASE_VERSION\"/" \
    "$MANIFEST"
fi

"$BUILD_TOOLS/aapt2" link \
  -o "$WORK/resources.apk" \
  -I "$ANDROID_JAR" \
  --manifest "$MANIFEST" \
  --java "$WORK/gen" \
  --min-sdk-version 24 \
  --target-sdk-version 34 \
  "$WORK"/compiled/*.flat

javac -encoding UTF-8 --release 8 \
  -classpath "$ANDROID_JAR" \
  -d "$WORK/classes" \
  packaging/android/src/cn/quadrant/focus/MainActivity.java \
  "$WORK/gen/cn/quadrant/focus/R.java"

"$BUILD_TOOLS/d8" --min-api 24 --output "$WORK/dex" $(find "$WORK/classes" -name '*.class')

cp "$WORK/resources.apk" "$APK_UNSIGNED"
(
  cd "$WORK/apk"
  zip -q -r "$APK_UNSIGNED" lib
)
(
  cd "$WORK/dex"
  zip -q "$APK_UNSIGNED" classes.dex
)

"$BUILD_TOOLS/zipalign" -f 4 "$APK_UNSIGNED" "$APK_ALIGNED"

if [ ! -f "$KEYSTORE" ]; then
  if [ -n "${ANDROID_KEYSTORE:-}" ]; then
    echo "找不到签名密钥：$KEYSTORE" >&2
    exit 1
  fi
  keytool -genkeypair \
    -keystore "$KEYSTORE" \
    -alias quadrant \
    -keyalg RSA \
    -keysize 2048 \
    -validity 10000 \
    -storepass quadrant-focus \
    -keypass quadrant-focus \
    -dname "CN=象限专注, OU=local, O=quadrant, L=local, ST=local, C=CN" \
    >/dev/null
fi

"$BUILD_TOOLS/apksigner" sign \
  --ks "$KEYSTORE" \
  --ks-pass env:KEYSTORE_PASS \
  --key-pass env:KEYSTORE_PASS \
  --out "$APK_OUT" \
  "$APK_ALIGNED"

"$BUILD_TOOLS/apksigner" verify "$APK_OUT"
echo "$APK_OUT"
