#!/usr/bin/env bash
set -euo pipefail
app=AutoFlow
v=$(node -p 'require("./tauri.conf.json").version')
tag=v$v
if [[ ${GITHUB_REF_TYPE:-} == tag ]]; then
  tag=$GITHUB_REF_NAME
  [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[a-zA-Z0-9.-]+)?$ ]] && [[ ${tag%%-*} = "v$v" ]] || exit 2
fi
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
out="$PWD/release"
mkdir -p "$out" "$tmp/$app/docs"
cp LICENSE README*.md "$tmp/$app/"
cp -R docs/screenshots "$tmp/$app/docs/"
for file in THIRD-PARTY.txt Setup-AI.ps1;do
  if [[ -f $file ]];then cp "$file" "$tmp/$app/";fi
done
bin=target/release
case "$(uname -s)" in
 MINGW*|MSYS*)
   cp "$bin/$app.exe" "$tmp/$app/"
   if [[ -f "$bin/WebView2Loader.dll" ]]; then cp "$bin/WebView2Loader.dll" "$tmp/$app/"; fi
   (cd "$tmp"; 7z a -tzip "$out/$app-$tag-windows-x64.zip" "$app")
   ;;
 Linux)
   cp "$bin/$app" "$tmp/$app/"
   tar czf "$out/$app-$tag-linux-x64.tar.gz" -C "$tmp" "$app";;
 Darwin)
   bundle="$tmp/$app/$app.app"
   mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
   cp "$bin/$app" "$bundle/Contents/MacOS/"
   cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>$app</string>
<key>CFBundleExecutable</key><string>$app</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIdentifier</key><string>io.github.yemuysy.autoflow</string>
<key>CFBundleShortVersionString</key><string>$v</string>
<key>CFBundleVersion</key><string>$v</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
   plutil -lint "$bundle/Contents/Info.plist"
   codesign --force --sign - "$bundle"
   codesign --verify "$bundle"
   ditto -c -k --keepParent "$tmp/$app" "$out/$app-$tag-macOS-$(uname -m).zip";;
 *) exit 2;;
esac
