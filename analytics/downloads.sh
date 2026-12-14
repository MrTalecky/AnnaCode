#!/bin/sh
# Read-only GitHub counters. Do not mix updater archives or checksums with DMGs.
set -eu
data=$(gh api --paginate --slurp 'repos/MrTalecky/AnnaCode/releases?per_page=100')
printf '%s' "$data" | jq '
  [ .[][] | select(.draft == false) | .tag_name as $v | .assets[]
    | select(.name | endswith(".dmg")) | {release:$v, file:.name, downloads:.download_count} ]
  | {total: (map(.downloads) | add // 0), files:.}'
