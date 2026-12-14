#!/bin/sh
# Builds Rust Data Search Watcher with Apple's own tools, with no library from outside and nothing fetched:
#   sh watcher/build.sh            the checks of its deciding part, and the program as it is handed over
# Writes into work/watcher/ of the project:
#   watcher-checks                   the checks (Sources/Core.swift with Checks/main.swift)
#   Rust Data Search Watcher.app     the program, for both kinds of chip in one file, sealed as a whole in the
#                                    way that names nobody, as the engine is
# The Mac only: the watcher is a Mac program.
top="$(cd "$(dirname "$0")/.." && pwd -P)" || exit 2
cd "$top" || exit 2
[ "$(uname -s)" = Darwin ] || { echo "the watcher is a Mac program: not built on $(uname -s)"; exit 3; }
command -v swiftc >/dev/null 2>&1 || { echo "Apple's Swift compiler was not found"; exit 2; }
version="$(sed -n 's/^let watcherVersion = "\(.*\)"$/\1/p' watcher/Sources/Core.swift)"
[ -n "$version" ] || { echo "the version of the watcher could not be read"; exit 2; }
out=work/watcher
mkdir -p "$out" || exit 1
flags="-swift-version 5 -O -warnings-as-errors"
# macOS 14 (Sonoma) at the least: for older systems the linker needs a part that Apple's tools here hold for
# Apple's chips only, and says so in a warning.

swiftc $flags watcher/Sources/Core.swift watcher/Checks/main.swift -o "$out/watcher-checks" || exit 1

app="$out/Rust Data Search Watcher.app"
rm -rf "$app" "$out/halves" && mkdir -p "$app/Contents/MacOS" "$out/halves" || exit 1
for arch in arm64 x86_64; do
  swiftc $flags -parse-as-library -target "$arch-apple-macos14.0" watcher/Sources/Core.swift watcher/Sources/Icon.swift watcher/Sources/App.swift -o "$out/halves/$arch" || exit 1
done
lipo -create -output "$app/Contents/MacOS/rust-data-search-watcher" "$out/halves/arm64" "$out/halves/x86_64" || exit 1
rm -rf "$out/halves"
sed "s/WATCHER_VERSION/$version/g" watcher/Info.plist > "$app/Contents/Info.plist" || exit 1
codesign --force --sign - "$app" >/dev/null 2>&1 || { echo "the program could not be sealed"; exit 1; }
codesign --verify --strict "$app" >/dev/null 2>&1 || { echo "macOS does not find the seal of the program intact"; exit 1; }
echo "$version"
