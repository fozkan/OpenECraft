#!/usr/bin/env bash
# Writes the demo and every example project as a project folder and validates each with
# validate.sh, failing on warnings too (roadmap 3.21; run by the CI job `skill`):
#   bash scripts/validate-examples.sh [openecraft-cli]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export OPENECRAFT_CLI=${1:-${OPENECRAFT_CLI:-openecraft-cli}}
export OPENECRAFT_FAIL_ON=warning
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
names=$("$OPENECRAFT_CLI" list_examples | grep -o '"name": "[^"]*"' | cut -d'"' -f4)
[ -n "$names" ] || { echo "no examples listed" >&2; exit 1; }
"$OPENECRAFT_CLI" new_project --demo true --path "$dir/demo/demo.oecproj" >/dev/null
bash "$here/validate.sh" "$dir/demo/demo.oecproj"
for name in $names; do
  "$OPENECRAFT_CLI" new_project --example "$name" --path "$dir/$name/$name.oecproj" >/dev/null
  bash "$here/validate.sh" "$dir/$name/$name.oecproj"
done
