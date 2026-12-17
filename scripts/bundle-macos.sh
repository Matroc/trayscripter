#!/bin/sh
# Wrap a built binary in a minimal Trayscripter.app.
#
# macOS registers a URL scheme through a bundle's `Info.plist` and delivers the
# URL as an Apple Event to the bundle's own executable, so the app is needed
# even when the binary was built with cargo. The release workflow and the Nix
# package both call this script, so there is one bundle to keep correct.
#
#   scripts/bundle-macos.sh target/release/trayscripter dist 0.1.0
#
# prints the path of the bundle it wrote.
set -eu

binary=${1:?usage: bundle-macos.sh <binary> <out-dir> <version>}
out=${2:?usage: bundle-macos.sh <binary> <out-dir> <version>}
version=${3:?usage: bundle-macos.sh <binary> <out-dir> <version>}
if [ ! -f "$binary" ]; then
  echo "bundle-macos.sh: no binary at $binary" >&2
  exit 1
fi
# The plist's version is the release's; the binary's is the crate's, plus a
# `+<commit>` suffix in a nightly build. A release build must match exactly, or
# the bundle lies about what it contains; a nightly is allowed the suffix and
# keeps the plain version in the plist.
built=$("$binary" --version)
case "$built" in
  "trayscripter $version" | "trayscripter $version+"*) ;;
  *)
    printf '%s\n' "bundle-macos.sh: the binary reports '$built', expected 'trayscripter $version'" >&2
    exit 1
    ;;
esac

app="$out/Trayscripter.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$binary" "$app/Contents/MacOS/trayscripter"
chmod 0755 "$app/Contents/MacOS/trayscripter"
# The bundle's icon is what Finder and macOS notifications show.
cp "$(dirname "$0")/../assets/Trayscripter.icns" "$app/Contents/Resources/Trayscripter.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>com.trayscripter.app</string>
  <key>CFBundleName</key><string>Trayscripter</string>
  <key>CFBundleDisplayName</key><string>Trayscripter</string>
  <key>CFBundleExecutable</key><string>trayscripter</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>Trayscripter</string>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>com.trayscripter.url</string>
      <key>CFBundleURLSchemes</key><array><string>trayscripter</string></array>
    </dict>
  </array>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST

# The notification center ties permission to the app's identity and refuses an
# unsigned copy (`UNUserNotificationCenter` answers UNErrorCode 1). An ad-hoc
# signature gives the bundle a stable one and needs no certificate. `codesign`
# is addressed absolutely: a Nix build's PATH does not carry /usr/bin.
if [ -x /usr/bin/codesign ]; then
  /usr/bin/codesign --force --sign - "$app"
else
  printf '%s\n' "bundle-macos.sh: /usr/bin/codesign is missing; macOS will refuse this app's notifications" >&2
fi

printf '%s\n' "$app"
