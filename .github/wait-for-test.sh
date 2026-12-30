#!/usr/bin/env bash
# Tests of wait-for.sh, with a `gh` that answers from a list and a `sleep` that takes no time.
set -uo pipefail
cd "$(dirname "$0")"
at=$(mktemp -d); trap 'rm -rf "$at"' EXIT; wrong=0
cat > "$at/gh" <<'G'
#!/usr/bin/env bash
if [ "$1" = api ]; then
  s=$(head -1 "$AT/states"); [ "$(wc -l < "$AT/states")" -le 1 ] || sed 1d "$AT/states" > "$AT/rest"
  [ ! -f "$AT/rest" ] || mv "$AT/rest" "$AT/states"
  echo "asked for $JOB" >> "$AT/did"; [ "$s" != unreachable ] || exit 1; [ "$s" = none ] || echo "$s"
else echo "$*" >> "$AT/did"; fi
G
printf '#!/bin/sh\n' > "$at/sleep"; chmod +x "$at/gh" "$at/sleep"
# (what it ended with, how often it asked, whether it fetched)
of() {
  rm -f "$at/did" "$at/rest"; printf '%s\n' "$@" > "$at/states"
  AT=$at PATH=$at:$PATH TRIES=5 GITHUB_REPOSITORY=a/b GITHUB_RUN_ID=7 bash wait-for.sh "tests / Page" front build > /dev/null 2>&1
  echo "$? $(grep -c 'asked for tests / Page' "$at/did") $(grep -c '^run download 7 -R a/b -n front -D build$' "$at/did")"
}
is() { if [ "$2" = "$3" ]; then echo "ok: $1"; else echo "WRONG: $1: \"$2\" and not \"$3\""; wrong=1; fi; }
is "it waits, and fetches when the job has succeeded" "$(of none open unreachable success)" "0 4 1"
is "a job that failed" "$(of open failure)" "1 2 0"
is "a job that was stopped" "$(of cancelled)" "1 1 0"
is "one that never ends" "$(of open)" "1 5 0"
exit $wrong
