# The copy trial (phase 3, pull request 6): MakeMKV's scan of a whole-disc copy that exists already, run again
# under other flags, to tell what a crashed scan depends on. No disc is needed, and nothing is written to the share.
# The copy is $Staging\<Slug>\backup\, as backup-disc.ps1 made it. The evidence goes to
# $Recordings\<Slug>\backup\ (C:\lazymkv\phase0\recordings\<Slug>\backup\), one recording per variant:
#   rescan-<variant>.txt with .timing.jsonl, .stderr and .exit.json
# With -Tag the name is rescan-<variant>-<tag>.txt, so that a run under another MakeMKV version keeps the earlier
# version's recording of the same variant.
# The variants:
#   same   the flags of backup-disc.ps1's scan (Get-MkFlags): does the same run give the same result?
#   bare   -r and the two output flags only: no --debug, --minlength, --cache or --profile
#   long   the flags of "same" with --minlength=3600 in place of 120: fewer titles are processed
#   robot  -r only: MakeMKV's own choice of where messages and progress go
#   plain  no flag at all: the output is for people, so it has no TCOUNT line and only the exit code tells
#   mapped the flags of "same", with the copy named through a drive letter in place of its \\server\share path.
#          The letter is mapped to the share for this run only (net use, not persistent) and removed after it.
# A recording of the same variant and tag is replaced. MakeMKV's exit code is recorded, never judged (spec 9.2).
# One line is printed per variant, and the last line is "RESULT done".
param(
    [Parameter(Mandatory)][string]$Slug,
    [string[]]$Variants = @('same', 'bare', 'long'),
    [string]$Tag = ''
)
. C:\lazymkv\src\scripts\phase0\env.ps1

Assert-Slug $Slug
if ($Tag -and $Tag -notmatch '^[a-z0-9]+$') { throw "the tag '$Tag' may hold only small letters and digits" }
if (-not (Test-Path -LiteralPath $CAP)) { throw "missing $CAP" }
$rec = "$Recordings\$Slug\backup"
$dest = "$Staging\$Slug\backup"
if (-not (Test-Path -LiteralPath $rec)) { throw "$rec is missing: backup-disc.ps1 has not copied $Slug" }

# The copy's root, as backup-disc.ps1 finds it: the folder itself, or the one folder below it.
$root = $null
if ((Test-Path -LiteralPath "$dest\BDMV") -or (Test-Path -LiteralPath "$dest\VIDEO_TS")) {
    $root = $dest
} else {
    $top = @(Get-ChildItem -LiteralPath $dest -Force -ErrorAction Stop)
    $inner = @($top | Where-Object { $_.PSIsContainer -and ((Test-Path -LiteralPath "$($_.FullName)\BDMV") -or (Test-Path -LiteralPath "$($_.FullName)\VIDEO_TS")) })
    if ($inner.Count -eq 1) { $root = $inner[0].FullName }
}
if (-not $root) { throw "no BDMV or VIDEO_TS folder in $dest, nor in exactly one folder below it" }

foreach ($variant in $Variants) {
    $flags = switch ($variant) {
        'same' { Get-MkFlags }
        'bare' { @('-r', '--messages=-stdout', '--progress=-same') }
        'long' { Get-MkFlags | ForEach-Object { if ($_ -eq '--minlength=120') { '--minlength=3600' } else { $_ } } }
        'robot' { @('-r') }
        'plain' { @() }
        'mapped' { Get-MkFlags }
        default { throw "unknown variant '$variant': use same, bare, long, robot, plain or mapped" }
    }
    # Only one MakeMKV at a time (spec 10.4); the GUI counts too.
    $running = @(Get-Process -Name makemkvcon64, makemkvcon, makemkv -ErrorAction SilentlyContinue)
    if ($running.Count -gt 0) { throw "MakeMKV is still running ($($running[0].Name).exe, process id $($running[0].Id))" }
    $out = if ($Tag) { "$rec\rescan-$variant-$Tag.txt" } else { "$rec\rescan-$variant.txt" }
    Remove-Item -LiteralPath $out, "$out.exit.json", "$out.stderr", "$out.timing.jsonl" -Force -ErrorAction SilentlyContinue
    $target = $root
    $letter = $null
    if ($variant -eq 'mapped') {
        if ($root -notmatch '^(\\\\[^\\]+\\[^\\]+)(\\.*)?$') { throw "the copy is not on a share: $root" }
        $share = $Matches[1]
        $rest = $Matches[2]
        $used = @([IO.DriveInfo]::GetDrives() | ForEach-Object { $_.Name.Substring(0, 1) })
        $letter = 'Z', 'Y', 'X', 'W', 'V', 'U', 'T' | Where-Object { $used -notcontains $_ } | Select-Object -First 1
        if (-not $letter) { throw 'no free drive letter between T and Z' }
        & net.exe use "${letter}:" $share /persistent:no | Out-Null
        if ($LASTEXITCODE -ne 0) { $letter = $null; throw "net use could not map $share (exit $LASTEXITCODE)" }
        $target = "${letter}:$rest"
    }
    try {
        & $CAP record --out $out -- $MK @flags info "file:$target" | Out-Null
    } finally {
        if ($letter) { & net.exe use "${letter}:" /delete /y | Out-Null }
    }
    $exitJson = [string](Get-Content -LiteralPath "$out.exit.json" -Raw -ErrorAction SilentlyContinue)
    $raw = [string](Get-Content -LiteralPath $out -Raw -ErrorAction SilentlyContinue)
    $done = [regex]::IsMatch($raw, '(?m)^MSG:5011,')
    $count = [regex]::Match($raw, '(?m)^TCOUNT:(\d+)')
    $titles = if ($count.Success) { $count.Groups[1].Value } else { 'NO-TCOUNT-LINE' }
    "rescan ${variant}: path_form=$(if ($letter) { 'drive letter' } else { 'share' }) exit.json=$(if ($exitJson) { $exitJson.Trim() } else { 'MISSING' }) msg_5011=$done titles=$titles"
}
'RESULT done'
