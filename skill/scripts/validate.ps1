# Validates the files of an OpenECraft project with the engine (SKILL.md, step 4):
#   powershell -File scripts/validate.ps1 <project.oecproj | project.oecp>
# OPENECRAFT_CLI: the command line program (default: openecraft-cli on the path).
# OPENECRAFT_FAIL_ON: error (default) or warning, the messages of `check` that fail it.
param([Parameter(Mandatory = $true)][string]$Project)
$ErrorActionPreference = 'Stop'
$cli = if ($env:OPENECRAFT_CLI) { $env:OPENECRAFT_CLI } else { 'openecraft-cli' }
$failOn = if ($env:OPENECRAFT_FAIL_ON) { $env:OPENECRAFT_FAIL_ON } else { 'error' }
$steps = @(
    @('check_files', '--path', $Project),
    @('fmt', '--path', $Project, '--check', 'true'),
    @('--project', $Project, 'check', '--fail_on', $failOn)
)
foreach ($step in $steps) {
    & $cli @step | Out-Null
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}
Write-Output "valid: $Project"
