#!/bin/sh
# Downloads recipe-gen's pinned inputs into target/recipe-src and checks each sha256.
# Run by hand; tests never fetch.
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/recipe-src"
mkdir -p "$out"
awk -F' = ' '
  /^\[/ { if (url != "") print url "\t" file "\t" sha; url = file = sha = "" }
  $1 == "url" { url = substr($2, 2, length($2) - 2) }
  $1 == "file" { file = substr($2, 2, length($2) - 2) }
  $1 == "sha256" { sha = substr($2, 2, length($2) - 2) }
  END { if (url != "") print url "\t" file "\t" sha }
' "$root/recipe/data/sources.toml" | while IFS="$(printf '\t')" read -r url file sha; do
  if [ ! -f "$out/$file" ] || [ "$(shasum -a 256 "$out/$file" | cut -d' ' -f1)" != "$sha" ]; then
    echo "fetching $file"
    curl -fsSL -o "$out/$file" "$url"
  fi
  got=$(shasum -a 256 "$out/$file" | cut -d' ' -f1)
  if [ "$got" != "$sha" ]; then
    echo "$file: sha256 $got, expected $sha" >&2
    exit 1
  fi
  echo "ok $file"
done
