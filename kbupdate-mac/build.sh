#!/bin/bash
# Builds kbupdate-mac.app: the window (SwiftUI), the machine runner (signed
# for macOS's Virtualization framework), the helper, and the first program of
# the little Linux machine (built in Docker with the image mb-rust).
set -eu
cd "$(dirname "$0")"
OUT=build/kbupdate-mac.app
rm -rf build; mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources"
echo "- the machine's first program (Linux, arm64)"
(cd init && docker run --rm -v "$PWD":/src -v mb-target2:/target -e CARGO_TARGET_DIR=/target -e RUSTFLAGS="-C target-feature=+crt-static" -w /src mb-rust \
    sh -c 'cargo build --release --offline --target aarch64-unknown-linux-gnu -q && cp /target/aarch64-unknown-linux-gnu/release/kbvm-init /src/kbvm-init')
echo "- the machine runner"
swiftc -O vm/kbupdate-vm.swift -o "$OUT/Contents/Resources/kbupdate-vm"
codesign -f -s - --entitlements vm/vm.entitlements "$OUT/Contents/Resources/kbupdate-vm" 2>/dev/null
echo "- the window"
swiftc -O -parse-as-library app/KBUpdate.swift -o "$OUT/Contents/MacOS/kbupdate-mac"
cp init/kbvm-init guest/kbvm.sh app/kbupdate-run.sh "$OUT/Contents/Resources/"
chmod 755 "$OUT/Contents/Resources/"{kbvm-init,kbvm.sh,kbupdate-run.sh}
cp ../image/megabyte.icns "$OUT/Contents/Resources/megabyte.icns"
cat > "$OUT/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>kbupdate-mac</string>
  <key>CFBundleIdentifier</key><string>io.github.jgm240.kbupdate-mac</string>
  <key>CFBundleName</key><string>kbupdate-mac</string>
  <key>CFBundleDisplayName</key><string>kbupdate-mac</string>
  <key>CFBundleIconFile</key><string>megabyte</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>1.0</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign -f -s - "$OUT" 2>/dev/null
echo "built $OUT"
