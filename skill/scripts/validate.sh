#!/usr/bin/env bash
# Validates the files of an OpenECraft project with the engine (SKILL.md, step 4):
#   bash scripts/validate.sh <project.oecproj | project.oecp>
# OPENECRAFT_CLI: the command line program (default: openecraft-cli on the path).
# OPENECRAFT_FAIL_ON: error (default) or warning, the messages of `check` that fail it.
set -euo pipefail
if [ $# -ne 1 ]; then
  echo "usage: validate.sh <project.oecproj | project.oecp>" >&2
  exit 2
fi
project=$1
cli=${OPENECRAFT_CLI:-openecraft-cli}
fail_on=${OPENECRAFT_FAIL_ON:-error}
"$cli" check_files --path "$project" >/dev/null
"$cli" fmt --path "$project" --check true >/dev/null
"$cli" --project "$project" check --fail_on "$fail_on" >/dev/null
echo "valid: $project"
