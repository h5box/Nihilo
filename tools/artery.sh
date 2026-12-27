#!/bin/bash
# artery.sh DIR FILE SHA256 TO PATTERN..: an archive from Artery's pages, and what of it fits the patterns to TO. For
# at32-library.sh and at32-motor.sh. DIR keeps the archive; "" is nowhere.
set -e
keep=$1 file=$2 sum=$3 to=$4
shift 4
here=${keep:-$(mktemp -d)}
mkdir -p "$here"
archive=$here/$(basename "$file")
if [ ! -f "$archive" ]; then
  curl -sSfL --retry 8 --retry-all-errors --retry-max-time 300 -o "$archive.part" "https://www.arterychip.com/download/$file"
  mv "$archive.part" "$archive"
fi
echo "$sum  $archive" | sha256sum -c -
rm -rf "$to" && mkdir -p "$to"
unzip -q "$archive" -d "$to" "$@"
[ -n "$keep" ] || rm -r "$here"
