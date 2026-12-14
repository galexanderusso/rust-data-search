#!/bin/sh
# Packs the installer: connector/ as it is, with the program for handing over inside it, as a plain zip with
# the ending .mcpb (the same form as the installers of Tresorit Files and Mail Files).
#   sh tools/pack.sh
# It runs the full check first and packs nothing when that fails. The result is unpacked somewhere fresh under
# work/ and the tests are run once more on the program that came out of the installer.
top="$(git rev-parse --show-toplevel 2>/dev/null)" || { echo "not inside the project's version history"; exit 2; }
cd "$top" || exit 2
command -v cargo >/dev/null 2>&1 || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum; else shasum -a 256; fi; }

# Since 0.2.0 the installer carries the reader of Box files beside the engine: a Mac program, built by the full
# check below (reader/build.sh). So an installer is packed on the Mac only.
[ "$(uname -s)" = Darwin ] || { echo "Nothing was packed: the installer carries the reader of Box files, a Mac program. Pack on the Mac."; exit 1; }
# The installer is made from a commit, so that it can always be said which one: everything must be committed.
[ -z "$(git status --porcelain)" ] || { echo "Nothing was packed: there are changes that are not committed."; git status --short | head -10; exit 1; }
sh tools/check.sh full || { echo; echo "Nothing was packed: the full check did not pass."; exit 1; }
version="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' connector/manifest.json | head -1)"
out="releases/rust-data-search-$version.mcpb"
if [ -e "$out" ]; then echo; echo "Nothing was packed: $out exists already. A build that differs from one already made gets a new version number."; exit 1; fi

rm -rf work/pack && mkdir -p work/pack/bundle/server work/pack/unpacked releases || exit 1
cp connector/manifest.json connector/README.md connector/icon.png work/pack/bundle/ || exit 1
cp target/handover/rust-data-search work/pack/bundle/server/rust-data-search && chmod 755 work/pack/bundle/server/rust-data-search || exit 1
cp work/reader/rust-data-search-reader work/pack/bundle/server/rust-data-search-reader && chmod 755 work/pack/bundle/server/rust-data-search-reader || exit 1
(cd work/pack/bundle && zip -q -r -X "$top/$out" .) || { echo "the installer could not be written"; exit 1; }
(cd work/pack/unpacked && unzip -q "$top/$out") || { echo "the installer could not be unpacked again"; exit 1; }

echo
echo "The installer, unpacked somewhere fresh:"
(cd work/pack/unpacked && find . -type f -exec ls -l {} + | awk '{print "  " $1, $5, $NF}')
unpacked="$top/work/pack/unpacked/server/rust-data-search"
[ "$("$unpacked" --version)" = "$version" ] || { echo "FAIL  the unpacked program does not say version $version"; exit 1; }
cmp -s work/pack/unpacked/icon.png connector/icon.png || { echo "FAIL  the icon that came out of the installer is not the one that went in"; rm -f "$out"; exit 1; }
cmp -s "$unpacked" target/handover/rust-data-search || { echo "FAIL  the program that came out of the installer is not, byte for byte, the one that went in"; rm -f "$out"; exit 1; }
cmp -s "$unpacked-reader" work/reader/rust-data-search-reader || { echo "FAIL  the reader of Box files that came out of the installer is not, byte for byte, the one that went in"; rm -f "$out"; exit 1; }
if [ "$(uname -s)" = Darwin ]; then
  codesign --verify --strict "$unpacked" >/dev/null 2>&1 || { echo "FAIL  macOS does not find the seal of the unpacked program intact"; rm -f "$out"; exit 1; }
  codesign --verify --strict "$unpacked-reader" >/dev/null 2>&1 || { echo "FAIL  macOS does not find the seal of the unpacked reader of Box files intact"; rm -f "$out"; exit 1; }
  echo "ok    the engine and the reader of Box files that came out of the installer are the ones that went in, and macOS finds their seals intact"
fi
# The tests run with a home folder under work/, as in tools/check.sh.
real_home="$HOME"
test_out="$(mkdir -p work/check/home && DATASEARCH_TEST_PROGRAM="$unpacked" CARGO_HOME="${CARGO_HOME:-$real_home/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$real_home/.rustup}" HOME="$top/work/check/home" cargo test --locked 2>&1)" || { echo "FAIL  the tests on the unpacked program"; printf '%s\n' "$test_out" | tail -30; rm -f "$out"; exit 1; }
echo "ok    the tests pass on the program that came out of the installer"
# Which commit the installer was packed from, so that it can always be said.
git rev-parse HEAD > "releases/rust-data-search-$version.commit"

# The watcher, the gold icon in the menu bar: a Mac program of its own, packed beside the installer as a zip of
# its program, once for each of its versions. The full check above has just built and looked at it.
if [ "$(uname -s)" = Darwin ]; then
  wv="$(sed -n 's/^let watcherVersion = "\(.*\)"$/\1/p' watcher/Sources/Core.swift)"
  wzip="releases/rust-data-search-watcher-$wv.zip"
  if [ -e "$wzip" ]; then
    echo "The watcher $wv is packed already ($wzip): a watcher that differs from it gets a new version."
  else
    ditto -c -k --keepParent "work/watcher/Rust Data Search Watcher.app" "$wzip" || { echo "FAIL  the watcher could not be packed"; exit 1; }
    rm -rf work/pack/watcher && mkdir -p work/pack/watcher && ditto -x -k "$wzip" work/pack/watcher || { echo "FAIL  the watcher could not be unpacked again"; exit 1; }
    codesign --verify --strict "work/pack/watcher/Rust Data Search Watcher.app" >/dev/null 2>&1 || { echo "FAIL  macOS does not find the seal of the unpacked watcher intact"; rm -f "$wzip"; exit 1; }
    cmp -s "work/pack/watcher/Rust Data Search Watcher.app/Contents/MacOS/rust-data-search-watcher" "work/watcher/Rust Data Search Watcher.app/Contents/MacOS/rust-data-search-watcher" || { echo "FAIL  the watcher that came out of its zip is not the one that went in"; rm -f "$wzip"; exit 1; }
    echo "ok    the watcher $wv is packed, and what came out of its zip is the one that went in, with its seal intact"
    echo "$wzip"
    echo "SHA-256: $(sha < "$wzip" | cut -d' ' -f1)"
  fi
fi
echo
echo "$out"
echo "SHA-256: $(sha < "$out" | cut -d' ' -f1)"
[ -f tools/private/after-packing.txt ] && cat tools/private/after-packing.txt
