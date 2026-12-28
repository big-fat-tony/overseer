#!/usr/bin/env bash
# The files of a release, for release.yml. DIR holds exactly the files to publish; TAG and VERSION say which release.
#   release.sh upload DIR   the installer and its signature beside the old files, then latest.json, which points apps to them; the zip, which
#                           no app loads, takes longer and may come after it. Last the checksums: they never name what is not there, or is another file
#   release.sh tidy DIR     removes every other file (those of the version before)
#   release.sh check DIR    the release holds these files, whole, and latest.json fits them
#
# An app that updates reads latest.json and then loads the installer it names, so both have to be there at every moment. Files cannot be
# replaced on GitHub, only deleted and uploaded, but they can be renamed: the new latest.json is uploaded under another name, and then
# takes the place of the old one by a deletion and a renaming. Between these two requests (under a second) there is no latest.json, and
# an app that asks just then finds no update until it asks again.
set -euo pipefail
what=$1 dir=$2 R=$GITHUB_REPOSITORY
sums=_SHA256SUMS.txt
limit=${UPLOAD_LIMIT:-60} # seconds for one try; the largest file takes about 15

api() { timeout -k 5 30 gh api "$@"; }
release_id() { api "repos/$R/releases/tags/$TAG" --jq .id; }
# Writes down what the release holds: id, state, digest, size, name. (Only this list also names files whose upload was broken off, state "starter".)
look() { api --paginate "repos/$R/releases/$id/assets?per_page=100" --jq '.[] | [.id, .state, .digest // "-", .size, .name] | @tsv' | tr -d '\r' > "$tmp/files"; }
ids() { awk -F'\t' -v n="$1" '$5 == n { print $1 }' "$tmp/files"; }
sum() { echo "sha256:$(sha256sum < "$1" | cut -d' ' -f1)"; }
# is_there NAME FILE: when last looked it was in the release, whole and with the same content
is_there() { awk -F'\t' -v n="$1" -v d="$(sum "$2")" '$5 == n && $2 == "uploaded" && $3 == d { ok = 1 } END { exit !ok }' "$tmp/files"; }
# (one that fails ends it: the next in line may only go when those before it are gone)
remove() { while read -r one; do api -X DELETE "repos/$R/releases/assets/$one" < /dev/null || return 1; done; }

# put FILE NAME: uploads it, three tries at most
put() {
  local try; cp "$1" "$tmp/$2"
  for try in 1 2 3; do
    look || continue
    if is_there "$2" "$1"; then echo "$2 is there"; return; fi
    ids "$2" | remove || continue
    timeout -k 5 "$limit" gh release upload "$TAG" "$tmp/$2" -R "$R" || echo "::warning::$2: try $try did not get through"
  done
  look; is_there "$2" "$1" || { echo "::error::$2 could not be uploaded"; return 1; }
}

upload() {
  local cur f one zip failed='' running=()
  # A run that is repeated must not put an older nightly over a newer one, nor other files under a version that is out.
  look; cur=$(ids latest.json)
  if [ -n "$cur" ]; then
    cur=$(api -H "Accept: application/octet-stream" "repos/$R/releases/assets/$cur" | jq -r .version | tr -d '\r')
    if [ "${cur##*.}" -gt "${VERSION##*.}" ]; then echo "::error::$cur is out already, newer than $VERSION"; return 1; fi
    if [ "$cur" = "$VERSION" ] && ! is_there latest.json "$dir/latest.json"; then echo "::error::$VERSION is out already, with other files"; return 1; fi
  fi
  # side by side, each with notes of its own
  for f in "$dir"/*; do
    case $f in *"$sums" | */latest.json) continue ;; esac
    (tmp=$tmp/${f##*/}.d; mkdir "$tmp"; put "$f" "${f##*/}") &
    case $f in *.zip) zip=$! ;; *) running+=($!) ;; esac
  done
  # every one of these has to be there before latest.json names them
  for one in "${running[@]}"; do wait "$one" || failed=1; done
  if [ -z "$failed" ]; then point || failed=1; fi
  wait "$zip" || failed=1
  [ -z "$failed" ] || return 1
  for f in "$dir"/*"$sums"; do put "$f" "${f##*/}"; done
}

# latest.json takes the place of the old one. (Called where bash does not stop at a fault by itself.)
point() {
  local new try
  look || return 1; if is_there latest.json "$dir/latest.json"; then return; fi
  put "$dir/latest.json" latest-new.json || return 1
  new=$(ids latest-new.json); [ -n "$new" ] || return 1
  # (before it the checksums of the last version, which name the old one)
  for try in 1 2 3 4 5; do
    { awk -F'\t' -v s="$sums" 'index($5, s) { print $1 }' "$tmp/files"; ids latest.json | { grep -vx "$new" || true; }; } | remove && api -X PATCH "repos/$R/releases/assets/$new" -f name=latest.json --silent || true
    if look && is_there latest.json "$dir/latest.json"; then echo "latest.json is $VERSION"; return; fi
    echo "::warning::latest.json: try $try did not get through"; sleep 1
  done
  echo "::error::latest.json could not be replaced"; return 1
}

whole() {
  local f; look
  for f in "$dir"/*; do is_there "${f##*/}" "$f" || { echo "::error::${f##*/} is not there, or not whole"; return 1; }; done
}

tidy() {
  local one name; whole
  while IFS=$'\t' read -r one _ _ _ name; do
    [ -e "$dir/$name" ] || { echo "removes $name"; echo "$one" | remove; }
  done < "$tmp/files"
}

check() {
  local f setup; whole; cut -f2- "$tmp/files"
  [ "$(wc -l < "$tmp/files")" -eq "$(find "$dir" -type f | wc -l)" ] || { echo "::error::the release has other files too"; return 1; }
  # as an app gets them
  setup=$(cd "$dir" && ls ./*-setup.exe); setup=${setup#./}
  for f in latest.json "$setup.sig"; do
    api -H "Accept: application/octet-stream" "repos/$R/releases/assets/$(ids "$f")" > "$tmp/got-$f"
  done
  say() { jq -r "$1" "$tmp/got-latest.json" | tr -d '\r'; }
  [ "$(say .version)" = "$VERSION" ] || { echo "::error::latest.json has another version"; return 1; }
  [ "$(say '.platforms["windows-x86_64"].url')" = "https://github.com/$R/releases/download/$TAG/$setup" ] || { echo "::error::latest.json has another address"; return 1; }
  [ "$(say '.platforms["windows-x86_64"].signature')" = "$(tr -d '\r' < "$tmp/got-$setup.sig")" ] || { echo "::error::latest.json has another signature"; return 1; }
  echo "$TAG is $VERSION: all files whole, latest.json fits the installer"
}

tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
id=$(release_id)
"$what"
