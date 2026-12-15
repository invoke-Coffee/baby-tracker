#!/bin/sh
# Downloads the WHO growth standard tables the backend embeds at build time, from
# the WHO's anthro repository at a fixed commit, and checks them. See README.md.
set -eu
cd "$(dirname "$0")"
REV=8b30b3581e93bc4efaab0ef3deaf40c1d993ea88
BASE=https://raw.githubusercontent.com/WorldHealthOrganization/anthro/$REV/data-raw/growthstandards

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }

# Keep these in step with the ADD lines in the Dockerfile.
while read -r sum file; do
  [ -f "$file" ] && [ "$(sha "$file")" = "$sum" ] && continue
  curl -fsSL -o "$file.part" "$BASE/$file"
  if [ "$(sha "$file.part")" != "$sum" ]; then
    rm -f "$file.part"; echo "$file: checksum mismatch" >&2; exit 1
  fi
  mv "$file.part" "$file"
  echo "fetched $file"
done <<SUMS
bc15a6a623dd1d5beaeed1497666332aa54bc4ccd15ff9658c487d79694ab77b weianthro.txt
709f7a11881451daf7820f022d363d5bdb93746b5361d6bd9218af6ff838e0c2 lenanthro.txt
e794e46f06b91223ad2c6435148dc08794a1d75b67613a652c3151201a98bf7c hcanthro.txt
SUMS
