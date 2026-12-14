#!/bin/sh
# Looks inside a finished program for traces of the computer it was built on:
#   sh tools/no-home-path.sh <program>
# It fails when the program holds the home folder of the account that runs it, the account's name as part of a
# path, or the account's name or the computer's name on its own. Prints one line saying what was found and ends
# with 0 when nothing was, 1 when something was, 2 when the program is not there.
# A name that is also an ordinary word of the sources (the engine's code, the libraries in vendor/, the reader's
# and the watcher's code) cannot be told apart from that word: then only the home folder and the name as part of
# a path are looked for, and the line says so.
prog="$1"
[ -f "$prog" ] || { echo "the program was not found at $prog"; exit 2; }
top="$(cd "$(dirname "$0")/.." && pwd -P)" || exit 2
home="${REAL_HOME:-$HOME}"
account="$(id -un 2>/dev/null)"
computer=""
if [ "$(uname -s)" = Darwin ]; then computer="$(scutil --get ComputerName 2>/dev/null)"; fi
host="$(hostname -s 2>/dev/null)"
found=""
note=""
count_fixed() { LC_ALL=C grep -a -c -i -F -- "$1" "$prog"; }
# The home folder, written whole, in any case.
if [ -n "$home" ] && [ "$home" != / ]; then
  n="$(count_fixed "$home")"
  [ "$n" = 0 ] || found="$found the home folder ($home) in at least $n place(s);"
fi
# The account's name as a part of a path (/name/ or /name at the end of a text).
if [ -n "$account" ]; then
  plain="$(printf '%s' "$account" | sed 's/[^A-Za-z0-9_-]/./g')"
  n="$(LC_ALL=C grep -a -c -i -E -- "/$plain([^A-Za-z0-9_.-]|\$)" "$prog")"
  [ "$n" = 0 ] || found="$found the account name ($account) as part of a path in at least $n place(s);"
fi
# The account's name and the computer's names on their own.
for name in "$account" "$computer" "$host"; do
  [ -n "$name" ] || continue
  n="$(count_fixed "$name")"
  [ "$n" = 0 ] && continue
  if (cd "$top" && LC_ALL=C grep -r -q -i -F -- "$name" src vendor reader/Sources watcher/Sources 2>/dev/null); then
    note="$note \"$name\" is also a word of the sources, so it is not looked for on its own;"
  else
    found="$found the name \"$name\" in at least $n place(s);"
  fi
done
if [ -n "$found" ]; then
  echo "it holds:$found" | sed 's/;$//'
  exit 1
fi
echo "nothing found${note:+ (}$(printf '%s' "$note" | sed 's/^ //; s/;$//')${note:+)}"
exit 0
