#!/bin/sh
set -eu

if [ "$#" -lt 3 ]; then
    printf '%s\n' 'Usage: macos.sh install APP_DIR BIN_DIR [--debug]' '       macos.sh package BUILD_DIR OUTPUT.pkg' >&2
    exit 2
fi

mode=$1
script_dir=$(cd "$(dirname "$0")" && pwd)
bundle_id=com.github.cesarferreira.md
version=$(awk -F '"' '/^version = "/ {print $2; exit}' "$script_dir/../Cargo.toml")
bundle_version=${version%%[-+]*}
stage=$(mktemp -d "${TMPDIR:-/tmp}/md-macos.XXXXXXXX")
trap 'rm -R "$stage"' EXIT
trap 'exit 1' HUP INT TERM

if [ "$mode" = install ]; then
    app_dir=$2
    bin_dir=$3
    shift 3
    # Keep Cargo from suggesting the temporary bin directory be added to PATH.
    PATH="$PATH:$stage/bin" cargo install --path "$script_dir" --bin md --locked --no-track --root "$stage" "$@"
    binary=$stage/bin/md
else
    binary=$2/md
fi

app=$stage/apps/md.app
plist=$app/Contents/Info.plist
iconset=$stage/AppIcon.iconset
install -d "$app/Contents/MacOS" "$app/Contents/Resources" "$iconset"
for size in 16 32 128 256 512; do
    /usr/bin/sips -Z "$size" "$script_dir/app-icon.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    /usr/bin/sips -Z "$((size * 2))" "$script_dir/app-icon.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
/usr/bin/iconutil -c icns -o "$app/Contents/Resources/AppIcon.icns" "$iconset"
install -m 755 "$binary" "$app/Contents/MacOS/md"
install -m 644 "$script_dir/Info.plist" "$plist"
/usr/bin/plutil -insert CFBundleShortVersionString -string "$bundle_version" "$plist"
/usr/bin/plutil -insert CFBundleVersion -string "$bundle_version" "$plist"
/usr/bin/codesign --force --sign - "$app"

case "$mode" in
    install)
        destination=$app_dir/md.app
        if [ -e "$destination" ] || [ -L "$destination" ]; then
            installed_id=$(/usr/bin/plutil -extract CFBundleIdentifier raw -o - "$destination/Contents/Info.plist" 2>/dev/null || true)
            if [ -L "$destination" ] || [ "$installed_id" != "$bundle_id" ]; then
                printf 'A different app already exists at %s\n' "$destination" >&2
                exit 1
            fi
        fi
        install -d "$app_dir" "$bin_dir"
        /usr/bin/ditto "$app" "$destination"
        /usr/bin/codesign --verify --strict "$destination"
        install -m 755 "$binary" "$bin_dir/md"
        printf 'Installed %s and %s\n' "$destination" "$bin_dir/md"
        ;;
    package)
        install -d "$stage/bin"
        install -m 755 "$binary" "$stage/bin/md"
        /usr/bin/pkgbuild --analyze --root "$stage/apps" "$stage/components.plist"
        /usr/bin/plutil -replace 0.BundleIsRelocatable -bool NO "$stage/components.plist"
        /usr/bin/pkgbuild --root "$stage/apps" --component-plist "$stage/components.plist" \
            --install-location /Applications --identifier "$bundle_id.app" --version "$bundle_version" "$stage/app.pkg"
        /usr/bin/pkgbuild --root "$stage/bin" --install-location /usr/local/bin \
            --identifier "$bundle_id.cli" --version "$bundle_version" "$stage/cli.pkg"
        /usr/bin/productbuild --synthesize --package "$stage/app.pkg" --package "$stage/cli.pkg" "$stage/distribution.xml"
        /usr/bin/productbuild --distribution "$stage/distribution.xml" --package-path "$stage" "$3"
        ;;
    *)
        printf 'Unknown macOS packaging mode: %s\n' "$mode" >&2
        exit 2
        ;;
esac
