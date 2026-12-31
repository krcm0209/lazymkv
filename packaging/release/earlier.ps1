# Holds packaging\release\retired.txt against every earlier release, so that none of them had a file that an update
# from it would leave on a PC (IN-R17). The release workflow's package job runs it before the assembly.
#
# It asks origin for the v* tags and fetches them, takes each one's packaging/release/tree.ps1 and packaging/tools.json
# with git show, and calls that tag's Get-ReleaseFiles. It fails on a line of retired.txt that is no plain path, on one
# that names a file of this release, and on a file an earlier release had that is neither in this one nor in
# retired.txt. It fails too when the tags or a tag's files can't be read. This commit's files are read the same way
# first, in every run. Without a tag it says so and passes.
#
# It needs git on PATH, and it parses under Windows PowerShell 5.1 as well as PowerShell 7.
# Usage: earlier.ps1

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'tree.ps1')
$repo = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)

# The lines git prints for the arguments, run in the repository; it fails unless git ends with 0.
function Invoke-Git([string[]]$Words) {
    $lines = & git -C $repo @Words
    if ($LASTEXITCODE -ne 0) { throw "git $($Words -join ' ') ended with $LASTEXITCODE" }
    return $lines
}

# The files of the release at $Ref: what that commit's Get-ReleaseFiles names for its packaging/tools.json's libbluray.
# It fails when there is none.
function Get-FilesAt([string]$Ref) {
    $text = @(Invoke-Git @('show', "${Ref}:packaging/release/tree.ps1")) -join "`n"
    $pins = @(Invoke-Git @('show', "${Ref}:packaging/tools.json")) -join "`n" | ConvertFrom-Json
    # & runs the block in a scope of its own: what the commit's text defines there is gone at its end, and today's
    # functions stay. The first definition is there so that a text without Get-ReleaseFiles can't reach today's.
    $files = @(& {
        param([string]$Text, [string]$Version)
        function Get-ReleaseFiles { throw 'its tree.ps1 defines no Get-ReleaseFiles' }
        . ([scriptblock]::Create($Text))
        Get-ReleaseFiles $Version
    } $text ([string]$pins.menu_runtime.libbluray.version))
    if ($files.Count -eq 0) { throw 'its Get-ReleaseFiles names no file' }
    return $files
}

$manifest = [IO.File]::ReadAllText((Join-Path $repo 'packaging\tools.json')) | ConvertFrom-Json
$today = @(Get-ReleaseFiles ([string]$manifest.menu_runtime.libbluray.version))
$retired = @(Get-Retired (Join-Path $PSScriptRoot 'retired.txt'))
$problem = Get-RetiredProblem $retired $today @()
if ($problem -ne '') { throw $problem }

# This commit's files are read as a tag's are, so that this code runs in every run and not first at a release. They are
# held against nothing: with changes that are not committed, today's list may differ.
$null = Get-FilesAt 'HEAD'

# The remote is asked first: git fetch --depth 1 ends with 1 when no tag matches, which would look like a failure.
# An annotated tag has a second line, its name followed by ^{}.
$tags = @(Invoke-Git @('ls-remote', 'origin', 'refs/tags/v*') |
    ForEach-Object { ($_ -split "`t")[1] } |
    Where-Object { $_ -and -not $_.EndsWith('^{}') })
if ($tags.Count -eq 0) {
    Write-Host 'no earlier release'
    return
}

# --depth only in a clone that is shallow already, as the job's is: in a full one it would cut off the history.
$depth = @()
if ((Invoke-Git @('rev-parse', '--is-shallow-repository')) -eq 'true') { $depth = @('--depth', '1') }
Invoke-Git (@('fetch') + $depth + @('origin', '+refs/tags/v*:refs/tags/v*'))

foreach ($tag in $tags) {
    $name = $tag.Substring('refs/tags/'.Length)
    try {
        $files = @(Get-FilesAt $tag)
    } catch {
        throw "the files of the release $name can't be listed: $($_.Exception.Message)"
    }
    $problem = Get-RetiredProblem $retired $today $files
    if ($problem -ne '') { throw "${name}: $problem" }
    Write-Host "${name}: nothing is forgotten"
}
