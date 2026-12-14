#!/bin/sh
# The checks of this project. Run from anywhere inside it:
#   sh tools/check.sh quick    before every commit (the hook in tools/hooks does this)
#   sh tools/check.sh full     before a step is called finished and before anything is packed
#   sh tools/check.sh record   after a change made on purpose to the libraries or to the wording of the tools:
#                              writes tools/expected/ anew. Commit it with the change.
# The script must give the same verdict on the Mac and on Linux. It uses the plain shell, git, Rust's own tools
# and the system's tool that lists what a program asks of the system (nm). Nothing is fetched: see .cargo/config.toml.
# A check that does not exist yet is named at the end of every run, so that a pass is never read as more than it is.

mode="${1:-quick}"
case "$mode" in quick|full|record) ;; *) echo "usage: sh tools/check.sh quick|full|record"; exit 2 ;; esac
# The project folder is the one this script lies in. Where the folder is under version history (the working
# project), git says which files belong to it. Where it is not (a copy unpacked from archives made by the version
# history), every file in it does, apart from what a build and a test run leave behind.
top="$(cd "$(dirname "$0")/.." && pwd -P)" || exit 2
[ -f "$top/Cargo.toml" ] || { echo "this script is not inside the project: no Cargo.toml in $top"; exit 2; }
cd "$top" || exit 2
if [ "$(git rev-parse --show-toplevel 2>/dev/null)" = "$top" ]; then in_git=1; else in_git=0; fi
own_files() { # the files of the project itself, without the libraries, each name ended by a zero byte
  if [ "$in_git" = 1 ]; then git ls-files -z -- . ':(exclude)vendor'
  else find . -type f -not -path './vendor/*' -not -path './target/*' -not -path './work/*' -not -path './releases/*' -not -path './.git/*' -print0; fi
}
command -v cargo >/dev/null 2>&1 || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
command -v cargo >/dev/null 2>&1 || { echo "Rust is not on this computer (cargo was not found)"; exit 2; }

# The tests are run with the home folder set to a folder under work/, so that nothing they start can find the
# real home folder by itself, and every copy of the engine they start is given a home folder under work/ as
# well (tests/common, which refuses any other). Where the engine is installed on the same Mac, the real engine
# folder exists and the installed engine writes in it while it runs: it can then not be compared before and
# after. Rust and its tools are still found in the real home folder.
real_home="$HOME"
tests_home="$top/work/check/home"
run_tests() { mkdir -p "$tests_home" && HOME="$tests_home" CARGO_HOME="${CARGO_HOME:-$real_home/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$real_home/.rustup}" "$@"; }
failed=0
say() { # say <0 for pass, anything else for fail> <what was checked> [details]
  if [ "$1" = 0 ]; then printf 'ok    %s\n' "$2"; else printf 'FAIL  %s\n' "$2"; [ -n "$3" ] && printf '%s\n' "$3" | sed 's/^/        /'; failed=1; fi
}
sha() { if command -v sha256sum >/dev/null 2>&1; then sha256sum; else shasum -a 256; fi; }
expected=tools/expected
mkdir -p "$expected" work/check

# ---- No long dash ---------------------------------------------------------------------------------------------
# Nothing written for the user may contain one, and the reply texts of the engine are in the code. So no file
# of this project under version history may hold one (the two long dashes, U+2014 and U+2015). The signs are
# built from their bytes here, so that this script does not hold one itself. Files that are not text are skipped
# by grep -I. The libraries in vendor/ are other people's writing, kept exactly as fetched: they are left out.
long_dash() {
  d1="$(printf '\342\200\224')"; d2="$(printf '\342\200\225')"
  hits="$(own_files | LC_ALL=C xargs -0 grep -I -n -e "$d1" -e "$d2" -- 2>/dev/null | cut -c1-160 | head -20)"
  n="$(own_files | tr -cd '\0' | wc -c | tr -d ' ')"
  if [ "$n" -lt 20 ]; then say 1 'no long dash in any file of the project' "only $n files were found to look at: the check proves nothing"; return; fi
  if [ -z "$hits" ]; then say 0 "no long dash in any file of the project ($n files looked at)"; else say 1 'no long dash in any file of the project' "$hits"; fi
}

# ---- No record of Content Credentials ---------------------------------------------------------------------------
# Some tools add to a picture a signed record of how it was made and by what ("Content Credentials"). In a PNG it
# lies in a chunk of its own, named with the letters c, a, B, X; in any kind of file it carries the short name of
# its standard, the letters c, 2, p, a, in any capitals. No file of this project may hold either: the icon handed
# over with the engine says nothing of how it was made. The two marks are built from pieces here, so that this
# script does not hold them itself. grep -a looks inside files that are not text as well. Left out: vendor/ (other
# people's files, kept exactly as fetched; one library names the standard in its own tests) and notes/ (the
# private record of this project, which speaks of it by name). Both folders are absent from a public copy.
content_credentials() {
  m1="c2""pa"; m2="ca""BX"
  hits="$(own_files | grep -z -v -E '^(\./)?notes/' | LC_ALL=C xargs -0 sh -c 'a="$1"; b="$2"; shift 2; for f; do if grep -a -q -i -e "$a" -- "$f" || grep -a -q -e "$b" -- "$f"; then echo "$f"; fi; done' look "$m1" "$m2" 2>/dev/null | head -20)"
  n="$(own_files | grep -z -v -E '^(\./)?notes/' | tr -cd '\0' | wc -c | tr -d ' ')"
  if [ "$n" -lt 20 ]; then say 1 'no record of Content Credentials in any file of the project' "only $n files were found to look at: the check proves nothing"; return; fi
  if [ -z "$hits" ]; then say 0 "no record of Content Credentials in any file of the project ($n files looked at)"; else say 1 'no record of Content Credentials in any file of the project' "$(printf '%s\n' "$hits" | sed 's/$/: holds such a record, or the name of its standard/')"; fi
}

# ---- The version in its places --------------------------------------------------------------------------------
version_of_toml() { awk '/^\[package\]/{p=1; next} /^\[/{p=0} p && /^version *= */{gsub(/"/,"",$3); print $3; exit}' Cargo.toml; }
version_of_lock() { awk '/^\[\[package\]\]/{n=""} /^name = /{n=$3} n=="\"rust-data-search\"" && /^version = /{gsub(/"/,"",$3); print $3; exit}' Cargo.lock; }
version_of_sheet() { sed -n 's/^  "version": "\(.*\)",$/\1/p' connector/manifest.json | head -1; }
version() {
  a="$(version_of_toml)"; b="$(version_of_lock)"; c="$(version_of_sheet)"
  if [ -n "$a" ] && [ "$a" = "$b" ] && [ "$a" = "$c" ]; then say 0 "the version is $a in its three places"; else say 1 'the version is the same in its three places' "Cargo.toml: $a
Cargo.lock: $b
connector/manifest.json: $c"; fi
}

# ---- The libraries exactly as recorded ------------------------------------------------------------------------
# Three records in tools/expected/: every library with its version and the fingerprint the library store gives
# it; the names of the folders in vendor/; and one fingerprint over every file in vendor/ (full run only: it
# reads 360 MB). The build itself refuses a library file that differs from the fingerprints kept beside it.
libraries_now() { awk '/^\[\[package\]\]/{n="";v=""} /^name = /{n=$3} /^version = /{v=$3} /^checksum = /{print n, v, $3}' Cargo.lock | tr -d '"' | LC_ALL=C sort; }
folders_now() { ls vendor | LC_ALL=C sort; }
vendor_fingerprint() { (cd vendor && find . -type f -print0 | LC_ALL=C sort -z | xargs -0 cat | sha | cut -d' ' -f1; find . -type f | LC_ALL=C sort | sha | cut -d' ' -f1) | tr '\n' ' ' | sed 's/ $//'; }
libraries() {
  libraries_now > work/check/libraries.txt; folders_now > work/check/vendor-folders.txt
  d="$(diff "$expected/libraries.txt" work/check/libraries.txt 2>&1 | head -12)"
  if [ -z "$d" ]; then say 0 "the libraries are the $(wc -l < work/check/libraries.txt | tr -d ' ') recorded ones, each at its recorded version and fingerprint"; else say 1 'the libraries are exactly the recorded ones' "$d"; fi
  d="$(diff "$expected/vendor-folders.txt" work/check/vendor-folders.txt 2>&1 | head -12)"
  if [ -z "$d" ]; then say 0 'vendor/ holds exactly the recorded folders'; else say 1 'vendor/ holds exactly the recorded folders' "$d"; fi
  d="$(grep -n -E '^(replace-with|directory|offline) ' .cargo/config.toml | tr '\n' ';')"
  if [ "$d" = '3:replace-with = "vendored-sources";6:directory = "vendor";9:offline = true;' ]; then say 0 'a build takes every library from vendor/ and may fetch nothing'; else say 1 'a build takes every library from vendor/ and may fetch nothing' ".cargo/config.toml reads: $d"; fi
  if [ "$mode" = full ]; then
    now="$(vendor_fingerprint)"
    if [ "$now" = "$(cat "$expected/vendor-fingerprint.txt" 2>/dev/null)" ]; then say 0 'every file in vendor/ is as recorded (one fingerprint over all of them)'; else say 1 'every file in vendor/ is as recorded' "now:      $now
recorded: $(cat "$expected/vendor-fingerprint.txt" 2>/dev/null)"; fi
  fi
}

# ---- Nothing can open a connection ----------------------------------------------------------------------------
# Three looks. (a) The engine's own code names nothing that opens a connection, the local kind included.
# (b) No library known for opening connections or fetching is among the libraries. (c) The finished program
# asks the system for no call that opens a connection: this is the look that also covers what the libraries
# do, because a call that is not in the finished program cannot be made. Names are compared whole.
OWN_WORDS='std::net|os::unix::net|TcpStream|TcpListener|UdpSocket|UnixStream|UnixListener|UnixDatagram|SocketAddr|libc::(socket|connect|connectx|bind|listen|accept|accept4|socketpair|sendto|recvfrom|sendmsg|recvmsg|getaddrinfo|gethostbyname)'
NET_LIBRARIES='tokio|tokio-.*|mio|socket2|hyper|hyper-.*|reqwest|ureq|hf-hub|native-tls|rustls|rustls-.*|openssl|openssl-.*|curl|curl-sys|h2|h3|http|http-body|httparse|tungstenite|tokio-tungstenite|async-std|async-io|async-net|smol|isahc|attohttpc|minreq|quinn|quinn-.*|hickory-.*|trust-dns-.*|tonic|zmq|interprocess|nng|surf|actix-.*|warp|axum|tiny_http|rouille|webpki|webpki-roots|dns-lookup|pnet|pnet_.*|nanomsg|ssh2|libssh2-sys|git2|libgit2-sys|object_store|aws-.*|azure_.*|google-cloud-.*|cached-path'
SYSTEM_CALLS='socket|connect|connectx|bind|listen|accept|accept4|socketpair|send|recv|shutdown|sendto|recvfrom|sendmsg|recvmsg|sendmmsg|recvmmsg|getaddrinfo|freeaddrinfo|getnameinfo|gethostbyname|gethostbyname2|gethostbyaddr|getpeername|getsockname|setsockopt|getsockopt|res_query|res_search|res_init|dns_.*|nw_.*|CFSocket.*|CFStreamCreatePairWithSocket.*|CFNetwork.*|CFHTTP.*|CFHost.*|NSURL.*|curl_.*|SSL_.*|SecureTransport.*|SSLHandshake|xpc_connection_.*|bootstrap_look_up|mach_port_.*register.*'
# On Linux, and only there (since 0.1.16), three names of the local kind may be in the program. They come from the way Rust's own library starts another
# program on Linux (it hands a number to itself through a private pair), brought in by the library gemm-common,
# which runs "lscpu" there. They are not in the program for the Mac, and they cannot reach another computer.
# They pass only while no other name of the list is in the program: one such name, and the look fails as
# before, the three included. On the Mac the look is as strict as it was.
# A fourth name, recv, joins the three: it is in the Linux program beside them, from the same way of starting a
# program, and was put on the list of this look only in 0.1.16.
this_system="$(uname -s)"
LET_THROUGH_ON_LINUX='socketpair|sendmsg|recvmsg|recv'
asked_of_system() { # the names a finished program asks of the system, one per line, without decoration
  case "$(uname -s)" in
    # Nearly every name has an underscore in front on the Mac, and a few have none (dyld_stub_binder). Both
    # are read. (Until 0.1.15 only the first kind was, and one name was missed.)
    # A name ends where its plain letters end, so that a decorated one (connect$NOCANCEL) is compared as connect.
    Darwin) nm -u -arch all "$1" 2>/dev/null | sed -n -e '/for architecture/d' -e 's/^ *_\{0,1\}\([A-Za-z0-9_][A-Za-z0-9_]*\).*$/\1/p' ;;
    *) nm -D --undefined-only "$1" 2>/dev/null | awk '{print $NF}' | sed 's/@.*$//' ;;
  esac | LC_ALL=C sort -u
}
connections_in_code() {
  hits="$(grep -R -n -E "$OWN_WORDS" src 2>/dev/null | cut -c1-200 | head -12)"
  if [ -z "$hits" ]; then say 0 "(a) the engine's own code names nothing that opens a connection"; else say 1 "(a) the engine's own code names nothing that opens a connection" "$hits"; fi
  hits="$(awk '/^name = /{gsub(/"/,"",$3); print $3}' Cargo.lock | grep -x -E "$NET_LIBRARIES" | tr '\n' ' ')"
  if [ -z "$hits" ]; then say 0 '(b) no library known for opening connections or fetching is among the libraries'; else say 1 '(b) no library known for opening connections or fetching is among the libraries' "$hits"; fi
}
connections_in_program() { # connections_in_program <program> <what it is>
  if [ ! -x "$1" ]; then say 1 "(c) $2 asks the system for no call that opens a connection" "the program was not found at $1"; return; fi
  asked_of_system "$1" > work/check/asked-of-system.txt
  n="$(wc -l < work/check/asked-of-system.txt | tr -d ' ')"
  if [ "$n" -lt 10 ]; then say 1 "(c) $2 asks the system for no call that opens a connection" "the list of what it asks of the system could not be read ($n names): the check proves nothing"; return; fi
  hits="$(grep -x -E "$SYSTEM_CALLS" work/check/asked-of-system.txt | tr '\n' ' ')"
  let_through=""
  if [ "$this_system" = Linux ] && [ -n "$hits" ]; then
    others="$(grep -x -E "$SYSTEM_CALLS" work/check/asked-of-system.txt | grep -v -x -E "$LET_THROUGH_ON_LINUX" | tr '\n' ' ')"
    if [ -z "$others" ]; then let_through="$hits"; hits=""; fi
  fi
  if [ -n "$hits" ]; then say 1 "(c) $2 asks the system for no call that opens a connection" "it asks for: $hits"
  elif [ -n "$let_through" ]; then say 0 "(c) $2 asks the system for no call that reaches another computer ($n names looked at). LET THROUGH on Linux, by the rule written in tools/check.sh: ${let_through}(the local kind, from the way Rust's own library starts another program on Linux; not in the program for the Mac)"
  else say 0 "(c) $2 asks the system for no call that opens a connection ($n names looked at)"; fi
  if [ "$this_system" = Darwin ]; then
    hits="$(otool -L -arch all "$1" 2>/dev/null | grep -i -E 'CFNetwork|Network\.framework|libcurl|libnetwork|libresolv|libssl|libcrypto|Security\.framework' | sed 's/^[[:space:]]*//' | LC_ALL=C sort -u | head -6)"
    if [ -z "$hits" ]; then say 0 "(c) $2 is tied to no part of the system that is made for connections"; else say 1 "(c) $2 is tied to no part of the system that is made for connections" "$hits"; fi
  fi
}

# ---- No trace of the computer it was built on -------------------------------------------------------------
# What is handed over (the engine, the reader of Box files and the watcher) must not hold the home folder of the
# account that built it, the account's name or the computer's name: they would go out with every copy. The engine
# is built with its paths rewritten (release_program below); the look itself is tools/no-home-path.sh.
no_home_path() { # no_home_path <program> <what it is>
  out="$(REAL_HOME="$real_home" sh tools/no-home-path.sh "$1" 2>&1)"; rc=$?
  if [ $rc = 0 ]; then say 0 "$2 holds no path of this computer, no account name and no name of the computer: $out"; else say 1 "$2 holds no path of this computer, no account name and no name of the computer" "$out"; fi
}

# ---- What can start another program -----------------------------------------------------------------------------
# A fourth look, since 0.1.16. A program that can start another program
# can reach the network through that one, whatever its own list of names says, and look (c) cannot see it:
# the finished program asks the system for the calls that start a program in any case, because the engine
# asks the Mac's own power tool about the battery (src/power.rs). So two things are held fast here. The
# engine's own code names the starting of a program in that one file and nowhere else. And the files of the
# libraries that name it, outside their build scripts, tests and examples, are a record in tools/expected/:
# when the libraries change, the difference in that record is what has to be read before it is recorded anew.
# (As read when the libraries were recorded: on the Mac none of them starts a program while the engine runs. gemm-common
# starts "lscpu", on Linux only.)
STARTS='process::Command|Command::new|libc::(fork|vfork|execv|execve|execvp|posix_spawn|posix_spawnp|system|popen)[^a-z_]'
starters_now() { grep -R -l -E "$STARTS" vendor --include='*.rs' 2>/dev/null | grep -v -E '^vendor/[^/]+/build\.rs$|^vendor/[^/]+/build/|/(tests?|examples|benches)/' | LC_ALL=C sort; }
starts_programs() {
  # Since 0.2.0 a second place: src/reader.rs starts the reader of Box files,
  # the program of this project carried beside the engine in the install, and nothing else.
  hits="$(grep -n -E "$STARTS|process::\{" src/*.rs 2>/dev/null | grep -v -E '^src/(power|reader)\.rs:' | cut -c1-160 | head -6)"
  n="$(grep -c -E "$STARTS|process::\{" src/power.rs)"
  r="$(grep -c -E "$STARTS|process::\{" src/reader.rs)"
  rn="$(grep -c 'Command::new(program)' src/reader.rs)"
  if [ -z "$hits" ] && [ "$n" -ge 1 ] && [ "$r" -ge 1 ] && [ "$rn" = 1 ]; then say 0 "(d) the engine's own code starts another program in two places only: where it asks the Mac's power tool, and where it starts the reader of Box files"; else say 1 "(d) the engine's own code starts another program in two places only: where it asks the Mac's power tool, and where it starts the reader of Box files" "$hits
src/power.rs names it $n time(s), src/reader.rs $r time(s), the reader's program started $rn time(s) (1 expected)"; fi
  starters_now > work/check/starts-programs.txt
  d="$(diff "$expected/starts-programs.txt" work/check/starts-programs.txt 2>&1 | head -12)"
  if [ -z "$d" ] && [ -s work/check/starts-programs.txt ]; then say 0 "(d) the files of the libraries that name the starting of a program are the $(wc -l < work/check/starts-programs.txt | tr -d ' ') recorded ones"; else say 1 '(d) the files of the libraries that name the starting of a program are the recorded ones' "$d"; fi
}

# ---- The watcher -----------------------------------------------------------------------------------------------
# Rust Data Search Watcher, the gold icon in the menu bar, is a Mac
# program of its own, built with Apple's own tools and no library from outside (watcher/build.sh). It only reads
# the engine's file of progress: it writes nothing, starts no other program, opens no connection and never
# controls the engine. Look (c) reads the plain names a program asks of the system; a program of Apple's kind
# also asks for whole classes of the system by name, and those are read here as well.
# One exception since 0.1.2, on the user's click only: the line "Open at login" asks macOS to open the watcher
# itself at login (SMAppService.mainApp, of ServiceManagement). The looks below hold it to that: the parts of the
# system it is tied to are a record (tools/expected/watcher-frameworks.txt), the other ways of opening a program
# at login are forbidden, and register( is written once, inside the action of that line.
WATCHER_CLASSES='NSURLSession|NSURLConnection|NSURLDownload|NSURLRequest|NSMutableURLRequest|NSNetService|NSNetServiceBrowser|NSStream|NSInputStream|NSOutputStream|NSSocketPort|NSPort|NSMachPort|NSXPCConnection|NSDistributedNotificationCenter|NSTask|NSUserScriptTask|NSUserUnixTask|NSAppleScript|NSWorkspace|NSPasteboard|NSFileHandle'
WATCHER_WORDS='NSClassFromString|NSSelectorFromString|perform\(|dlopen|dlsym|LSOpen|objc_getClass|objc_lookUpClass|URLSession|URLRequest|URLConnection|NWConnection|NWListener|NWPathMonitor|import Network|CFSocket|CFStream|CFNetwork|Process\(|NSTask|NSWorkspace|openURL|NSAppleScript|NSPasteboard|FileHandle|FileManager\.default\.(createFile|removeItem|moveItem|copyItem|createDirectory|trashItem|setAttributes)|\.write\(|fopen|open\(|socket\(|system\(|posix_spawn|exec[lv]|SMLoginItemSetEnabled|SMJobBless|SMJobSubmit|SMJobRemove|LSSharedFileList|SMAppService\.(loginItem|agent|daemon)|SMAppService\(|launchctl|LaunchAgents'
# The other ways a program can have macOS open a program, at login or otherwise, by the names it asks of the
# system: none of them is in the watcher.
WATCHER_OPENERS='SMLoginItemSetEnabled|SMJobBless|SMJobSubmit|SMJobRemove|SMCopyAllJobDictionaries|LSSharedFileList[A-Za-z]*|LSRegisterURL|AuthorizationExecuteWithPrivileges'
watcher_frameworks_now() { otool -L -arch all "work/watcher/Rust Data Search Watcher.app/Contents/MacOS/rust-data-search-watcher" 2>/dev/null | grep '/System/Library/Frameworks/' | sed 's/^[[:space:]]*//; s/ (.*//' | LC_ALL=C sort -u; }
# Names by which a program finds a class, a function or a program while it runs, which a look at the classes it
# names cannot see (since 0.1.19): none of them is in the watcher.
WATCHER_LOOKUPS='NSClassFromString|NSSelectorFromString|NSProtocolFromString|objc_getClass|objc_lookUpClass|objc_getRequiredClass|objc_getMetaClass|objc_getProtocol|objc_copyClassList|sel_registerName|sel_getUid|dlopen|dlopen_preflight|dlsym|NSCreateObjectFileImageFromFile|CFBundleLoadExecutable|CFBundleGetFunctionPointerForName|CFBundleGetDataPointerForName|LSOpen[A-Za-z]*|_LSOpen[A-Za-z]*'
watcher_checks() {
  if [ "$(uname -s)" != Darwin ]; then printf 'NOTE  the watcher is a Mac program: it is not built or checked on %s\n' "$(uname -s)"; return; fi
  out="$(sh watcher/build.sh 2>&1)"; rc=$?
  if [ $rc = 0 ] && ! printf '%s\n' "$out" | grep -q -i 'warning'; then
    say 0 "the watcher $(printf '%s\n' "$out" | tail -1) builds with Apple's own tools for both kinds of chip, without a warning, and is sealed as a whole"
  else say 1 "the watcher builds with Apple's own tools, without a warning" "$(printf '%s\n' "$out" | tail -20)"; return; fi
  out="$(work/watcher/watcher-checks 2>&1)"; rc=$?
  if [ $rc = 0 ]; then say 0 "the checks of the watcher pass ($(printf '%s\n' "$out" | sed -n 's/.*(\([0-9]*\) checks).*/\1/p') checks)"; else say 1 "the checks of the watcher pass" "$out"; fi
  bin="work/watcher/Rust Data Search Watcher.app/Contents/MacOS/rust-data-search-watcher"
  connections_in_program "$bin" 'the watcher'
  no_home_path "$bin" 'the watcher'
  hits="$(nm -u -arch all "$bin" 2>/dev/null | grep -o -E "OBJC_CLASS_\\\$_($WATCHER_CLASSES)\\b" | LC_ALL=C sort -u | tr '\n' ' ')"
  n="$(nm -u -arch all "$bin" 2>/dev/null | grep -c 'OBJC_CLASS_')"
  if [ "$n" -lt 3 ]; then say 1 '(c) the watcher asks the system for no class that reaches outside it' "only $n classes were found to look at: the look proves nothing"
  elif [ -z "$hits" ]; then say 0 "(c) the watcher asks the system for no class that reaches outside it: connections, other programs, other files ($n classes looked at)"
  else say 1 '(c) the watcher asks the system for no class that reaches outside it' "it asks for: $hits"; fi
  n="$(nm -u -arch all "$bin" 2>/dev/null | wc -l | tr -d ' ')"
  hits="$(nm -u -arch all "$bin" 2>/dev/null | sed 's/^ *//' | grep -E "^_+($WATCHER_LOOKUPS)\$" | LC_ALL=C sort -u | tr '\n' ' ')"
  if [ "$n" -lt 20 ]; then say 1 '(c) the watcher looks up no class, function or program by name while it runs' "only $n names were found to look at: the look proves nothing"
  elif [ -z "$hits" ]; then say 0 "(c) the watcher looks up no class, function or program by name while it runs ($n names looked at)"
  else say 1 '(c) the watcher looks up no class, function or program by name while it runs' "it asks for: $hits"; fi
  hits="$(nm -u -arch all "$bin" 2>/dev/null | sed 's/^ *//' | grep -E "^_+($WATCHER_OPENERS)\$" | LC_ALL=C sort -u | tr '\n' ' ')"
  watcher_frameworks_now > work/check/watcher-frameworks.txt
  d="$(diff "$expected/watcher-frameworks.txt" work/check/watcher-frameworks.txt 2>&1 | head -8)"
  if [ -n "$hits" ]; then say 1 '(c) the watcher has macOS open no program but itself, at login' "it asks for: $hits"
  elif [ -n "$d" ] || [ ! -s work/check/watcher-frameworks.txt ]; then say 1 '(c) the watcher is tied to the recorded parts of the system only' "$d"
  else say 0 "(c) the watcher is tied to the $(wc -l < work/check/watcher-frameworks.txt | tr -d ' ') recorded parts of the system only (ServiceManagement for \"Open at login\"), and asks for no other way to have macOS open a program"; fi
  # "Open at login": register( and unregister( once each in the code, both inside openAtLoginClicked, which is
  # the action of the menu line and of nothing else, and SMAppService only as the watcher itself (mainApp).
  body="$(awk '/func openAtLoginClicked\(/{inside=1} inside{print} inside && /^    }$/{exit}' watcher/Sources/*.swift)"
  code="$(cat watcher/Sources/*.swift | grep -v -E '^[[:space:]]*//')"
  reg_all="$(printf '%s\n' "$code" | grep -c -E '(^|[^A-Za-z_])register\(')"
  unreg_all="$(printf '%s\n' "$code" | grep -c -E 'unregister\(')"
  reg_in="$(printf '%s\n' "$body" | grep -c -E '(^|[^A-Za-z_])register\(')"
  unreg_in="$(printf '%s\n' "$body" | grep -c -E 'unregister\(')"
  actions="$(printf '%s\n' "$code" | grep -c -E 'openAtLoginClicked')"
  menu_line="$(printf '%s\n' "$code" | grep -c -E 'NSMenuItem\(title: "Open at login", action: #selector\(openAtLoginClicked\(_:\)\)')"
  services="$(grep -n -o -E 'SMAppService[.(][A-Za-z]*' watcher/Sources/*.swift | grep -v -E 'SMAppService\.mainApp$' | head -4)"
  if [ "$reg_all" = 1 ] && [ "$reg_in" = 1 ] && [ "$unreg_all" = 1 ] && [ "$unreg_in" = 1 ] && [ "$actions" = 2 ] && [ "$menu_line" = 1 ] && [ -z "$services" ]; then
    say 0 "the watcher's code asks macOS to open it at login in one place only: the action of its menu line \"Open at login\""
  else say 1 "the watcher's code asks macOS to open it at login in one place only: the action of its menu line \"Open at login\"" "register( in the code: $reg_all, in the action: $reg_in; unregister( in the code: $unreg_all, in the action: $unreg_in
the action named $actions times (2: the menu line and the function), the menu line found $menu_line times
${services:+SMAppService other than the watcher itself: $services}"; fi
  # One line is let through by name: the watcher's answer to being opened again (0.2.1), whose name holds "open("
  # and which opens nothing. Any other open( is still caught.
  hits="$(grep -n -E "$WATCHER_WORDS" watcher/Sources/*.swift 2>/dev/null | grep -v -E '^[^:]+:[0-9]+:    func applicationShouldHandleReopen\(_ sender: NSApplication, hasVisibleWindows flag: Bool\) -> Bool \{$' | cut -c1-160 | head -6)"
  reads="$(grep -c 'Data(contentsOf:' watcher/Sources/*.swift | awk -F: '{t+=$2} END{print t+0}')"
  # The one place it reads is a file on this Mac (Data(contentsOf:) fetches a web address just as well), and the
  # one signal it sends is 0, which only asks whether a process is there.
  urls="$(grep -n -E 'URL\(|URLComponents' watcher/Sources/*.swift | grep -v -E 'URL\(fileURLWithPath:' | cut -c1-160 | head -4)"
  kills="$(grep -n -E '(^|[^A-Za-z_])kill\(' watcher/Sources/*.swift | grep -v -E 'kill\([A-Za-z_]+, 0\)' | cut -c1-160 | head -4)"
  if [ -z "$hits" ] && [ "$reads" = 1 ] && [ -z "$urls" ] && [ -z "$kills" ]; then say 0 "the watcher's code reads one file on this Mac, writes nothing, starts no program, opens no connection and sends no signal but 0"; else say 1 "the watcher's code reads one file on this Mac, writes nothing, starts no program, opens no connection and sends no signal but 0" "$hits
files read: $reads
${urls:+a place that is not a file on this Mac: $urls}
${kills:+a signal other than 0: $kills}"; fi
}

# ---- The reader of Box files -------------------------------------------------------------------------------------
# Rust Data Search Reader (since 0.2.0): a program of its own, built with
# Apple's own tools and no library from outside (reader/build.sh), carried in the engine's installer and started
# by the engine. It reads the folders of Box Drive it is given and writes only into its own folder. The same looks
# as for the watcher hold it, with what it may do written out: it writes, makes folders and removes in one place
# each (Out.put and Out.remove in reader/Sources/Core.swift, which refuse any place outside its own folder), reads
# old Word and RTF as what they are and never as a web page, and asks for no class or call that reaches outside.
READER_WORDS='URLSession|URLRequest|URLConnection|NWConnection|NWListener|import Network|import WebKit|CFSocket|CFStream|CFNetwork|Process\(|NSTask|NSWorkspace|openURL|NSAppleScript|NSPasteboard|FileHandle|NSClassFromString|NSSelectorFromString|performSelector|perform\(#selector|dlopen|dlsym|socket\(|system\(|posix_spawn|exec[lv]|fopen|(^|[^A-Za-z])moveItem|copyItem|trashItem|setAttributes|createFile|linkItem|createSymbolicLink|\.html|SMAppService|launchctl|LaunchAgents|(^|[^A-Za-z_])kill\(|shouldResolveExternalEntities *= *true'
reader_frameworks_now() { otool -L -arch all work/reader/rust-data-search-reader 2>/dev/null | grep '/System/Library/Frameworks/' | sed 's/^[[:space:]]*//; s/ (.*//' | LC_ALL=C sort -u; }
reader_checks() {
  if [ "$(uname -s)" != Darwin ]; then printf 'NOTE  the reader of Box files is a Mac program: it is not built or checked on %s\n' "$(uname -s)"; return; fi
  out="$(sh reader/build.sh 2>&1)"; rc=$?
  if [ $rc = 0 ]; then say 0 "the reader of Box files $(printf '%s\n' "$out" | tail -1) builds with Apple's own tools for both kinds of chip, without a warning, and is sealed"
  else say 1 "the reader of Box files builds with Apple's own tools, without a warning" "$(printf '%s\n' "$out" | tail -20)"; return; fi
  out="$(work/reader/reader-checks "$top/work/reader/trial" 2>&1)"; rc=$?
  if [ $rc = 0 ]; then say 0 "the checks of the reader pass on made-up files ($(printf '%s\n' "$out" | sed -n 's/.*(\([0-9]*\) checks).*/\1/p') checks)"; else say 1 "the checks of the reader pass on made-up files" "$out"; fi
  bin=work/reader/rust-data-search-reader
  # The program as it goes into the installer, started once on a made-up folder: it must read a round to its end.
  # (macOS looks a newly built program over at its first start, which can take half a minute: this first start
  # is here, and not in the middle of a test of the engine.)
  run=work/reader/run; rm -rf "$run"; mkdir -p "$run/Box-Box/Taken/Scans" "$run/Box-Box/Not taken" || return
  printf 'A made-up note for the program of the reader.\n' > "$run/Box-Box/Taken/note.txt"
  cp src/self-check-scan.png "$run/Box-Box/Taken/Scans/scan.png"; printf 'Not to be read.\n' > "$run/Box-Box/Not taken/x.txt"
  out="$("$bin" --root "$top/$run/Box-Box" --take Taken --out "$top/$run/out" --recognise yes 2>&1)"; rc=$?
  if [ $rc = 0 ] && printf '%s' "$out" | grep -q '"state":"done"' && printf '%s' "$out" | grep -q '"read":2' && grep -q sandpiper "$run"/out/text/*.txt 2>/dev/null; then say 0 "the reader's program as handed over reads a round of made-up files to its end, a made-up scan included"
  else say 1 "the reader's program as handed over reads a round of made-up files to its end, a made-up scan included" "$out"; fi
  connections_in_program "$bin" 'the reader'
  no_home_path "$bin" 'the reader'
  hits="$(nm -u -arch all "$bin" 2>/dev/null | grep -o -E "OBJC_CLASS_\\\$_($WATCHER_CLASSES)\\b" | LC_ALL=C sort -u | tr '\n' ' ')"
  n="$(printf '%s' "$WATCHER_CLASSES" | tr '|' '\n' | wc -l | tr -d ' ')"
  if [ -z "$hits" ]; then say 0 "(c) the reader asks the system for no class that reaches outside it: connections, other programs ($n classes looked at)"
  else say 1 '(c) the reader asks the system for no class that reaches outside it' "it asks for: $hits"; fi
  hits="$(nm -u -arch all "$bin" 2>/dev/null | sed 's/^ *//' | grep -E "^_+($WATCHER_LOOKUPS|$WATCHER_OPENERS|fork|vfork|execv|execve|execvp|posix_spawn|posix_spawnp|system|popen|socket|connect)\$" | LC_ALL=C sort -u | tr '\n' ' ')"
  if [ -z "$hits" ]; then say 0 "(c) the reader looks up nothing by name while it runs, and starts no program"
  else say 1 '(c) the reader looks up nothing by name while it runs, and starts no program' "it asks for: $hits"; fi
  reader_frameworks_now > work/check/reader-frameworks.txt
  d="$(diff "$expected/reader-frameworks.txt" work/check/reader-frameworks.txt 2>&1 | head -8)"
  if [ -z "$d" ] && [ -s work/check/reader-frameworks.txt ]; then say 0 "(c) the reader is tied to the $(wc -l < work/check/reader-frameworks.txt | tr -d ' ') recorded parts of the system only"; else say 1 '(c) the reader is tied to the recorded parts of the system only' "$d"; fi
  code="$(cat reader/Sources/*.swift | grep -v -E '^[[:space:]]*//')"
  hits="$(grep -n -E "$READER_WORDS" reader/Sources/*.swift 2>/dev/null | grep -v -E '^[^:]+:[0-9]+:[[:space:]]*//' | cut -c1-160 | head -6)"
  put="$(awk '/    func put\(/{inside=1} inside{print} inside && /^    }$/{exit}' reader/Sources/Core.swift)"
  remove="$(awk '/    func remove\(/{inside=1} inside{print} inside && /^    }$/{exit}' reader/Sources/Core.swift)"
  count() { printf '%s\n' "$1" | grep -c -E "$2"; }
  writes="$(count "$code" '\.write\(to:|replaceItemAt|createDirectory|removeItem')"
  in_put="$(count "$put" '\.write\(to:|replaceItemAt|createDirectory')"; in_remove="$(count "$remove" 'removeItem')"
  guards="$(count "$put$remove" 'guard inside\(target\.path, folder\.path\)')"
  types="$(printf '%s\n' "$code" | grep -o -E 'documentType: [^]]*|readAttributed\(url, \.[A-Za-z]+' | LC_ALL=C sort -u | tr '\n' ' ')"
  urls="$(grep -n -E '(^|[^A-Za-z])URL\(|URLComponents' reader/Sources/*.swift | grep -v -E 'URL\(fileURLWithPath:' | cut -c1-160 | head -4)"
  if [ -z "$hits" ] && [ "$writes" = 4 ] && [ "$in_put" = 3 ] && [ "$in_remove" = 1 ] && [ "$guards" = 2 ] && [ -z "$urls" ] && [ "$types" = 'documentType: type readAttributed(url, .docFormat readAttributed(url, .rtf ' ]; then
    say 0 "the reader's code writes and removes only through the two places that keep it in its own folder, reads old Word and RTF as what they are, starts no program and opens no connection"
  else say 1 "the reader's code writes and removes only through the two places that keep it in its own folder, reads old Word and RTF as what they are, starts no program and opens no connection" "$hits
writes in the code: $writes (4 expected), in Out.put: $in_put (3), in Out.remove: $in_remove (1), guards: $guards (2)
kinds read through AppKit: $types
${urls:+a place that is not a file on this Mac: $urls}"; fi
}

# ---- The release command ----------------------------------------------------------------------------------------
# tools/private/release.sh signs and notarises a checked build; tools/private/release-test.sh tries it in test mode
# on made-up programs, installers and marks under work/ (its seal names nobody, and it cannot reach Apple). Mac
# only. The folder tools/private/ holds what belongs to one maintainer's own releases (signing identity, the
# notarisation profile, the way builds are handed over for review). A copy of the project without it is complete:
# these checks then say NOTE, and nothing else changes.
release_checks() {
  if [ ! -f tools/private/release-test.sh ]; then printf 'NOTE  the private release tools (tools/private/) are not in this copy: their checks are not run\n'; return; fi
  if [ "$(uname -s)" != Darwin ]; then printf 'NOTE  the release command signs on a Mac: its checks are not run on %s\n' "$(uname -s)"; return; fi
  r="$(sh tools/private/release-test.sh 2>&1)"; n="$(printf '%s\n' "$r" | tail -1)"
  if printf '%s' "$n" | grep -Eq '^release: [0-9]+ passed, 0 failed$'; then say 0 "the release command refuses what it must and signs only into a new file, proven, in test mode ($n)"
  else say 1 'the release command and its proof, in test mode' "$(printf '%s\n' "$r" | grep -E 'FAIL|passed' -A2 | head -12)"; fi
}

# ---- The engine knows the user's own places only to stay out of them -----------------------------------------
# Rules 1, 2 and 13 of the brief, as far as the code itself can show them. The engine never opens the Tresorit
# folder or Mail's folder: its code names the Tresorit folder in one place only, where it refuses to keep its
# own files there, and Mail's folder nowhere. Neither the engine nor its tests name a home folder, or the
# folders listed in tools/private/places-not-named.txt where that file is present. (That the engine writes into no connector's
# folder is shown by the tests, which compare the stand-in folders before and after.)
places_in_code() {
  wrong="$( { grep -n 'Tresors' src/*.rs | grep -v '^src/config.rs:.*Mobile Documents.*CloudStorage.*Tresors'; grep -n -E 'Library/Mail|join\("Mail"\)' src/*.rs; grep -n -E '/Users/|/home/' src/*.rs tests/*.rs tests/common/*.rs; [ -f tools/private/places-not-named.txt ] && grep -n -F -f tools/private/places-not-named.txt src/*.rs tests/*.rs tests/common/*.rs; } 2>/dev/null | cut -c1-160 | head -6)"
  n="$(grep -c 'Tresors' src/config.rs)"
  if [ -z "$wrong" ] && [ "$n" = 1 ]; then say 0 "the engine's code names the Tresorit folder only to refuse it for its own files, and Mail's folder and a home folder nowhere"; else say 1 "the engine's code names the Tresorit folder only to refuse it for its own files, and Mail's folder and a home folder nowhere" "${wrong:-the one line of src/config.rs that refuses the synced places was not found as expected ($n lines name the Tresorit folder)}"; fi
}

# ---- The program and its tests --------------------------------------------------------------------------------
quiet() { grep -v -E 'unused dependency|^ +-->|^ +\||^ *[0-9]+ \||^help: consider removing|^ *$|\(manifest\) generated'; }
build_and_test() {
  out="$(cargo build --locked 2>&1)"; rc=$?
  if [ $rc = 0 ]; then say 0 'the engine builds, with nothing fetched'; else say 1 'the engine builds, with nothing fetched' "$(printf '%s\n' "$out" | quiet | tail -30)"; return; fi
  w="$(printf '%s\n' "$out" | grep -E '^warning' | grep -v -E 'unused dependency|\(manifest\) generated' | head -5)"
  if [ -z "$w" ]; then say 0 "the engine's own code builds without a warning"; else say 1 "the engine's own code builds without a warning" "$w"; fi
  connections_in_program target/debug/rust-data-search 'the program just built'
  out="$(run_tests cargo test --locked -- --nocapture 2>&1)"; rc=$?
  # The whole output is kept, so that a test that fails now and then can always be named afterwards.
  mkdir -p work/check && printf '%s\n' "$out" > work/check/tests.txt
  n="$(printf '%s\n' "$out" | awk '/^test result: ok\./{t+=$4} END{print t+0}')"
  if [ $rc = 0 ]; then say 0 "the tests of the engine pass ($n tests)"; else say 1 'the tests of the engine pass' "$(printf '%s\n' "$out" | grep -E -A12 '^thread .* panicked at' | head -40; printf 'The whole output is in work/check/tests.txt.\n')"; fi
  left_out_note "$out"
}
# A test that could not run on this computer says LEFT OUT and why. That is never passed over in silence.
left_out_note() {
  left_out="$(printf '%s\n' "$1" | grep -c 'LEFT OUT:')"
  [ "$left_out" = 0 ] || { printf 'NOTE  %s test(s) did not run on this computer:\n' "$left_out"; printf '%s\n' "$1" | grep -o 'LEFT OUT:.*' | sed 's/^/        /'; }
}
# The program as it is handed over: built for speed, on the Mac for both kinds of chip in one file.
# Its paths are rewritten as it is built, so that it holds no path of this computer: the project folder (with
# vendor/ inside it) becomes ".", Rust's own folders "cargo" and "rustup", and anything else in the home folder
# "~". (When several match, the last one given wins.) The settings are handed over in the form that keeps a
# space inside a path whole: one setting from the next by the sign 0x1f.
remapped() {
  printf '%s\037%s\037%s\037%s' "--remap-path-prefix=$real_home=~" "--remap-path-prefix=${CARGO_HOME:-$real_home/.cargo}=cargo" "--remap-path-prefix=${RUSTUP_HOME:-$real_home/.rustup}=rustup" "--remap-path-prefix=$top=."
}
release_program() {
  case "$(uname -s)" in
    Darwin)
      for t in aarch64-apple-darwin x86_64-apple-darwin; do
        out="$(CARGO_ENCODED_RUSTFLAGS="$(remapped)" cargo build --locked --release --target $t 2>&1)" || { say 1 "the program for handing over builds ($t)" "$(printf '%s\n' "$out" | quiet | tail -30)"; return 1; }
      done
      mkdir -p target/handover && lipo -create -output target/handover/rust-data-search.joined target/aarch64-apple-darwin/release/rust-data-search target/x86_64-apple-darwin/release/rust-data-search || { say 1 'the two programs join into one for both kinds of chip'; return 1; }
      mv -f target/handover/rust-data-search.joined target/handover/rust-data-search
      say 0 "the program for handing over builds for both kinds of chip: $(lipo -archs target/handover/rust-data-search)"
      # The Mac's own builder puts a seal on the half for Apple's chips only. Here the whole file is sealed the
      # same way, so that macOS finds both halves whole. The seal names nobody ("ad hoc"): it needs no
      # certificate and no connection, and it is no signature of a known developer. What Gatekeeper makes of a
      # program without such a signature is a matter for the first real install (see the notes of step 10).
      codesign --force --sign - target/handover/rust-data-search >/dev/null 2>&1
      sealed=0; for a in arm64 x86_64; do codesign --verify --strict --arch $a target/handover/rust-data-search >/dev/null 2>&1 || sealed=1; done
      codesign --verify --strict target/handover/rust-data-search >/dev/null 2>&1 || sealed=1
      if [ "$sealed" = 0 ]; then say 0 'the program for handing over is sealed as a whole, and macOS finds the seal intact for both kinds of chip'; else say 1 'the program for handing over is sealed as a whole, and macOS finds the seal intact for both kinds of chip' "$(codesign --verify --strict --verbose=2 target/handover/rust-data-search 2>&1 | head -4)"; fi ;;
    *)
      out="$(CARGO_ENCODED_RUSTFLAGS="$(remapped)" cargo build --locked --release 2>&1)" || { say 1 'the program for handing over builds' "$(printf '%s\n' "$out" | quiet | tail -30)"; return 1; }
      mkdir -p target/handover && cp target/release/rust-data-search target/handover/rust-data-search
      say 0 'the program for handing over builds' ;;
  esac
}
handover() {
  release_program || return
  connections_in_program target/handover/rust-data-search 'the program for handing over'
  no_home_path target/handover/rust-data-search 'the program for handing over'
  out="$(DATASEARCH_TEST_PROGRAM="$top/target/handover/rust-data-search" run_tests cargo test --locked -- --nocapture 2>&1)"; rc=$?
  mkdir -p work/check && printf '%s\n' "$out" > work/check/tests-handover.txt
  n="$(printf '%s\n' "$out" | awk '/^test result: ok\./{t+=$4} END{print t+0}')"
  if [ $rc = 0 ]; then say 0 "the tests pass on the program for handing over ($n tests)"; else say 1 'the tests pass on the program for handing over' "$(printf '%s\n' "$out" | grep -E -A12 '^thread .* panicked at' | head -40; printf 'The whole output is in work/check/tests-handover.txt.\n')"; fi
  left_out_note "$out"
}

# ---- The real engine folder is not touched by any of this -----------------------------------------------------
# Every test gives its copies of the engine a made-up home folder. This guard looks at the real one before and
# after: the engine's folder there must be exactly as it was (or still not exist).
real_folder() { if [ -d "$real_home/RustDataSearch" ]; then (cd "$real_home/RustDataSearch" && find . -exec ls -ld {} + 2>/dev/null | LC_ALL=C sort | sha | cut -d' ' -f1); else echo none; fi; }

if [ "$mode" = record ]; then
  libraries_now > "$expected/libraries.txt"; folders_now > "$expected/vendor-folders.txt"; vendor_fingerprint > "$expected/vendor-fingerprint.txt"; starters_now > "$expected/starts-programs.txt"
  if [ "$(uname -s)" = Darwin ]; then sh watcher/build.sh >/dev/null 2>&1 && watcher_frameworks_now > "$expected/watcher-frameworks.txt" || echo "the parts of the system the watcher is tied to could not be recorded: it did not build"; fi
  if [ "$(uname -s)" = Darwin ]; then sh reader/build.sh >/dev/null 2>&1 && reader_frameworks_now > "$expected/reader-frameworks.txt" || echo "the parts of the system the reader is tied to could not be recorded: it did not build"; fi
  DATASEARCH_RECORD=1 run_tests cargo test --locked it_introduces_itself >/dev/null 2>&1 || echo "the tool list could not be recorded: the test that writes it failed"
  echo "recorded in $expected/:"; [ "$in_git" = 1 ] && git status --short -- "$expected" | sed 's/^/  /'
  echo "Commit these with the change that made them differ, and say in the commit what was changed on purpose."
  exit 0
fi

before="$(real_folder)"
long_dash
content_credentials
version
libraries
connections_in_code
starts_programs
places_in_code
reader_checks
build_and_test
watcher_checks
release_checks
[ "$mode" = full ] && handover
after="$(real_folder)"
if [ "$before" = none ]; then
  if [ "$after" = none ]; then say 0 "the real engine folder in the home folder was not touched (there is none)"; else say 1 'the real engine folder in the home folder was not touched' "there was none before the check, and there is one now"; fi
elif [ -d "$tests_home/RustDataSearch" ]; then
  say 1 'the tests ran with their home folder under work/, and nothing they started reached the real engine folder' "something the tests started made an engine folder in the home folder given to the tests ($tests_home/RustDataSearch): it would have made one in the real home folder"
else
  say 0 "the tests ran with their home folder under work/, and every copy of the engine they started had one under work/ (the real engine folder belongs to the installed engine, which writes in it while it runs, so it is not compared before and after)"
fi

echo
echo 'Not checked yet (these checks are added in the steps named):'
echo '  - the installer as it is packed, on a Mac where the engine was never built (step 10)'
[ "$mode" = quick ] && echo 'Left to the full run: the program for handing over (both kinds of chip), and the fingerprint over every file in vendor/.'
echo
if [ "$failed" = 0 ]; then echo "check $mode: passed"; else echo "check $mode: FAILED"; fi
[ "$mode" = full ] && { mkdir -p work/check; { date; [ "$in_git" = 1 ] && git rev-parse HEAD; echo "check full: $([ "$failed" = 0 ] && echo passed || echo FAILED)"; } > work/check/verdict.txt; }
exit "$failed"
