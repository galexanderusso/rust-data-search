#!/bin/sh
# Builds Rust Data Search Reader with Apple's own tools, with no library from outside and nothing fetched:
#   sh reader/build.sh            its checks, and the program as it goes into the engine's installer
# Writes into work/reader/ of the project:
#   reader-checks                 the checks (reader/Checks/main.swift on made-up files)
#   rust-data-search-reader       the program, for both kinds of chip in one file, sealed in the way that names
#                                 nobody, as the engine and the watcher are
# The Mac only: the reader is a Mac program, as Box Drive is.
top="$(cd "$(dirname "$0")/.." && pwd -P)" || exit 2
cd "$top" || exit 2
[ "$(uname -s)" = Darwin ] || { echo "the reader is a Mac program: not built on $(uname -s)"; exit 3; }
command -v swiftc >/dev/null 2>&1 || { echo "Apple's Swift compiler was not found"; exit 2; }
version="$(sed -n 's/^let readerVersion = "\(.*\)"$/\1/p' reader/Sources/Core.swift)"
[ -n "$version" ] || { echo "the version of the reader could not be read"; exit 2; }
out=work/reader
mkdir -p "$out" || exit 1
flags="-swift-version 5 -O -warnings-as-errors"
parts="reader/Sources/Core.swift reader/Sources/Read.swift reader/Sources/Round.swift"

swiftc $flags $parts reader/Checks/main.swift -o "$out/reader-checks" || exit 1

rm -rf "$out/halves" && mkdir -p "$out/halves" || exit 1
for arch in arm64 x86_64; do
  swiftc $flags -target "$arch-apple-macos14.0" $parts reader/Sources/main.swift -o "$out/halves/$arch" || exit 1
done
lipo -create -output "$out/rust-data-search-reader" "$out/halves/arm64" "$out/halves/x86_64" || exit 1
rm -rf "$out/halves"
codesign --force --sign - --identifier rust-data-search-reader "$out/rust-data-search-reader" >/dev/null 2>&1 || { echo "the program could not be sealed"; exit 1; }
codesign --verify --strict "$out/rust-data-search-reader" >/dev/null 2>&1 || { echo "macOS does not find the seal of the program intact"; exit 1; }
echo "$version"
