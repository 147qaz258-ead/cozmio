$ErrorActionPreference = "Continue"

New-Item -ItemType Directory -Force ".claude/tmp" | Out-Null
"dirty" | Set-Content ".claude/tmp/dirty.flag"

$changed = git diff --name-only 2>$null
if ($changed) {
    $changed | Set-Content ".claude/tmp/changed_files.txt"
}

exit 0