# Builds lazymkv's Setup file, <Out>\lazymkv-<version>-setup.exe, from a release tree with Inno Setup (the installer
# design, part 4.2). assemble.ps1 of packaging/release calls it with the tree it has checked.
#
#   1. Takes the Setup file of Inno Setup that packaging/tools.json pins (inno_setup), from main's kept copy or with
#      curl.exe, checks its SHA-256 (Secure Hash Algorithm 256) and installs it into <Work>\inno, as a portable copy
#      that leaves nothing elsewhere. When an earlier call with the same -Work did so, that copy is used again. The
#      older Inno Setup of GitHub's image is never called, and ISCC.exe must say the pinned version.
#   2. Checks the list of retired files with tree.ps1's Get-Retired.
#   3. Compiles lazymkv.iss beside this script and prints each error and each warning. A warning fails the build like an
#      error: any line on ISCC.exe's standard error does, after exit code 0 too.
#   4. Prints the size of the file it made.
#
# -Tree is the release tree, whose folders bin, resources and so on lie directly below it. -Version is the release's,
# as 0.1.0 or 0.1.0-rc.1. -Out and -Work are made when they are not there; a Setup file of the same version in -Out is
# replaced. -Retired is packaging/release/retired.txt when it is left out.
#
# PowerShell 7 on Windows; it needs curl.exe on PATH.
# Usage: build.ps1 -Tree <dir> -Version <version> -Out <dir> -Work <dir> [-Retired <file>]
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Tree,
    [Parameter(Mandatory = $true)][string]$Version,
    [Parameter(Mandatory = $true)][string]$Out,
    [Parameter(Mandatory = $true)][string]$Work,
    [string]$Retired = (Join-Path $PSScriptRoot '..\release\retired.txt')
)

$ErrorActionPreference = 'Stop'

# Get-Pinned and Get-UrlLeaf.
. (Join-Path $PSScriptRoot '..\release\archive.ps1')
# Get-Retired.
. (Join-Path $PSScriptRoot '..\release\tree.ps1')

# A path made absolute against the current location, whether or not it exists, without a backslash at its end.
function Get-FullPath([string]$Path) {
    return $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path).TrimEnd('\')
}

$Tree = Get-FullPath $Tree
$Out = Get-FullPath $Out
$Work = Get-FullPath $Work
$Retired = Get-FullPath $Retired
if ($Version -cnotmatch '^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$') { throw "'$Version' is not a version" }
if (-not (Test-Path -LiteralPath $Tree -PathType Container)) { throw "$Tree is not a folder" }
[void][IO.Directory]::CreateDirectory($Out)
[void][IO.Directory]::CreateDirectory($Work)

$manifest = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\tools.json')) | ConvertFrom-Json
$pin = $manifest.inno_setup
$inno = Join-Path $Work 'inno'
$iscc = Join-Path $inno 'ISCC.exe'
if (-not (Test-Path -LiteralPath $iscc -PathType Leaf)) {
    $setup = Join-Path $Work (Get-UrlLeaf $pin.url)
    Get-Pinned $pin.url $pin.sha256 $setup
    # Start-Process -Wait, since PowerShell does not wait for a windowed program that is started with &. It puts the
    # arguments together as they are, so each path has its own quotes.
    $log = Join-Path $Work 'inno-setup.log'
    $install = Start-Process -FilePath $setup -Wait -PassThru -ArgumentList @(
        '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-', '/PORTABLE=1', '/CURRENTUSER',
        "/DIR=`"$inno`"", "/LOG=`"$log`"")
    if ($install.ExitCode -ne 0) {
        if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log | Out-Host }
        throw "$setup exited $($install.ExitCode)"
    }
    if (-not (Test-Path -LiteralPath $iscc -PathType Leaf)) { throw "$setup installed no $iscc" }
}
$said = (@(& $iscc --version) -join ' ').Trim()
if ($LASTEXITCODE -ne 0) { throw "$iscc --version exited $LASTEXITCODE" }
if ($said -cne $pin.version) { throw "$iscc says '$said', not the pinned version $($pin.version)" }
Write-Host "Inno Setup $said"

# The script reads a copy with Windows' line ends: the help of Inno Setup does not say which ones its FileRead knows,
# and the list in the repository has line feeds alone.
[string[]]$gone = @(Get-Retired $Retired)
$list = Join-Path $Work 'retired.txt'
[IO.File]::WriteAllLines($list, $gone)
Write-Host "retired files: $($gone.Count)"

# With --messages-jsonl standard error holds the errors and the warnings and nothing else, each as one line of JSON
# (JavaScript Object Notation). So after exit code 0 each line there is a warning, and none has to be read for that.
# Start-Process gives the program the two files themselves, so PowerShell puts nothing of its own into them.
$progress = Join-Path $Work 'iscc-output.txt'
$messages = Join-Path $Work 'iscc-messages.jsonl'
$compile = Start-Process -FilePath $iscc -Wait -PassThru -NoNewWindow `
    -RedirectStandardOutput $progress -RedirectStandardError $messages -ArgumentList @(
        '--messages-jsonl', '--no-ide-signtools', "--output-dir=`"$Out`"", "--define=Version=$Version",
        "--define=Tree=`"$Tree`"", "--define=Retired=`"$list`"", "`"$(Join-Path $PSScriptRoot 'lazymkv.iss')`"")
Get-Content -LiteralPath $progress | Out-Host
[string[]]$lines = @(Get-Content -LiteralPath $messages | Where-Object { $_.Trim() -ne '' })
$lines | Out-Host
if ($compile.ExitCode -ne 0) { throw "ISCC.exe exited $($compile.ExitCode) on lazymkv.iss" }
if ($lines.Count -ne 0) { throw "ISCC.exe exited 0 on lazymkv.iss, but with $($lines.Count) warnings" }

$made = Join-Path $Out "lazymkv-$Version-setup.exe"
if (-not (Test-Path -LiteralPath $made -PathType Leaf)) { throw "ISCC.exe made no $made" }
Write-Host "the Setup file: $((Get-Item -LiteralPath $made).Length) bytes"
