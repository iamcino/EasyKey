# Elevation invariant guard.
#
# EasyKey's at-rest boundary is signature verification before elevation, not
# file location: the exe may live in any user-writable folder, and a swapped
# file only ever runs unelevated because every elevation path goes through
# Updater::launchElevatedVerified, which verifies the pinned signature on a
# held handle before the runas launch. This guard keeps that invariant true
# by construction: any elevation callsite outside the approved path fails.
#
# Rules over the scanned tree (comments stripped, strings honored):
#   - a "runas" verb literal may appear only in Updater.cpp, exactly once
#   - ShellExecuteEx may appear only in Updater.cpp
#   - __COMPAT_LAYER and TASK_RUNLEVEL_HIGHEST may appear nowhere
#   - ShellExecute's verb argument must be the literal "open" (or NULL)
#   - Updater::launchElevatedVerified() callers are exactly the allowlist
#     below; adding a caller is a deliberate act that updates this list
#
# Usage: check-elevation-invariant.ps1 [-Root <dir>]   (default: Sources)
# Exit 0 = invariant holds; exit 1 = findings listed on stdout.

param([string]$Root = 'Sources')

$ErrorActionPreference = 'Stop'
$allowedCallers = @('main.cpp', 'SettingsWindow.cpp')
$findings = @()

function Strip-Comments([string]$text) {
    $sb = New-Object Text.StringBuilder
    $i = 0; $n = $text.Length
    $inStr = $false; $inChar = $false
    while ($i -lt $n) {
        $c = $text[$i]
        $next = if ($i + 1 -lt $n) { $text[$i + 1] } else { [char]0 }
        if ($inStr) {
            [void]$sb.Append($c)
            if ($c -eq '\') { if ($i + 1 -lt $n) { [void]$sb.Append($next); $i++ } }
            elseif ($c -eq '"') { $inStr = $false }
            $i++; continue
        }
        if ($inChar) {
            [void]$sb.Append($c)
            if ($c -eq '\') { if ($i + 1 -lt $n) { [void]$sb.Append($next); $i++ } }
            elseif ($c -eq "'") { $inChar = $false }
            $i++; continue
        }
        if ($c -eq '"') { $inStr = $true; [void]$sb.Append($c); $i++; continue }
        if ($c -eq "'") { $inChar = $true; [void]$sb.Append($c); $i++; continue }
        if ($c -eq '/' -and $next -eq '/') {
            while ($i -lt $n -and $text[$i] -ne "`n") { $i++ }
            continue
        }
        if ($c -eq '/' -and $next -eq '*') {
            $i += 2
            while ($i + 1 -lt $n -and -not ($text[$i] -eq '*' -and $text[$i + 1] -eq '/')) {
                if ($text[$i] -eq "`n") { [void]$sb.Append("`n") }
                $i++
            }
            $i += 2
            continue
        }
        [void]$sb.Append($c); $i++
    }
    return $sb.ToString()
}

$files = Get-ChildItem -Path $Root -Recurse -File -Include *.cpp, *.h, *.hpp, *.c
$runasInUpdater = 0
$callersFound = @()
foreach ($f in $files) {
    $code = Strip-Comments ([IO.File]::ReadAllText($f.FullName))
    $isUpdater = $f.Name -eq 'Updater.cpp'
    $lines = $code -split "`n"
    for ($ln = 0; $ln -lt $lines.Count; $ln++) {
        $line = $lines[$ln]
        $where = "$($f.FullName):$($ln + 1)"
        if ($line -match '__COMPAT_LAYER') {
            $findings += "$where __COMPAT_LAYER is an elevation path outside the verified helper"
        }
        if ($line -match 'TASK_RUNLEVEL_HIGHEST') {
            $findings += "$where TASK_RUNLEVEL_HIGHEST is an elevation path outside the verified helper"
        }
        if ($line -match '"runas"') {
            if ($isUpdater) { $runasInUpdater++ }
            else { $findings += "$where runas verb outside Updater.cpp" }
        }
        if ($line -match 'ShellExecuteEx\s*\(' -and -not $isUpdater) {
            $findings += "$where ShellExecuteEx outside Updater.cpp"
        }
        if ($line -match 'ShellExecute\s*\(') {
            # verb is the second argument; require a literal "open" or NULL
            if ($line -match 'ShellExecute\s*\(\s*[^,]+,\s*(L|_T\s*\()?\s*"open"') { }
            elseif ($line -match 'ShellExecute\s*\(\s*[^,]+,\s*NULL\s*,') { }
            else { $findings += "$where ShellExecute with a non-literal or non-open verb" }
        }
        if ($line -match 'Updater::launchElevatedVerified\s*\(\s*\)' -and $line -notmatch 'bool\s+Updater::launchElevatedVerified') {
            $callersFound += $f.Name
            if ($allowedCallers -notcontains $f.Name) {
                $findings += "$where launchElevatedVerified caller not on the allowlist ($($f.Name))"
            }
        }
    }
}

# Positive side: the approved path itself must exist exactly as approved.
# Only meaningful on the real source tree; a fixture tree legitimately lacks it.
$hasUpdater = $files | Where-Object Name -eq 'Updater.cpp'
if ($hasUpdater) {
    if ($runasInUpdater -ne 1) {
        $findings += "Updater.cpp must contain exactly one runas verb literal (found $runasInUpdater)"
    }
    foreach ($c in $allowedCallers) {
        if ($callersFound -notcontains $c) {
            $findings += "approved caller $c no longer calls launchElevatedVerified; review the allowlist"
        }
    }
}

if ($findings.Count -gt 0) {
    Write-Host "ELEVATION INVARIANT VIOLATED ($($findings.Count) finding(s)):"
    $findings | ForEach-Object { Write-Host "  $_" }
    exit 1
}
Write-Host "Elevation invariant holds under $Root."
exit 0
