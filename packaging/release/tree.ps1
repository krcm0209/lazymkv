# What a release tree holds, and the text of its menu-runtime\runtime.json (notes of release step 4, MR4-R3 and
# MR4-R7 to MR4-R9). It is for assemble.ps1: the runtime file it writes, and the list it holds the whole tree to, both
# ways, before it makes the zip. The list's history is here too, for earlier.ps1 and packaging/installer/build.ps1:
# retired.txt names the files that an earlier release had and this one does not, which Setup deletes at an update.
#
#   Get-RuntimeNames <version>          the menu runtime's three files, for libbluray's version, written with /.
#   Get-RuntimeText <version> <hashes>  the text of runtime.json: <hashes> are the three files' SHA-256 (Secure Hash
#                                       Algorithm 256) values in lower-case hex, in the names' order.
#   Get-ReleaseFiles <version>          the tree's 36 files, for libbluray's version, written with \, in ordinal order.
#   Get-ReleaseProblem <tree> <version> '' when the folder <tree> holds those files and nothing else; otherwise the
#                                       first file it lacks, or else the first thing in it that no release ships.
#   Get-Retired <file>                  the lines of retired.txt, empty ones left out; fails on a line that is no plain
#                                       path below a release's folder, or that is there twice.
#   Get-RetiredProblem <retired> <today> <earlier>
#                                       '' when <retired> names no file of <today> and every file of <earlier> is in
#                                       one of the two; otherwise the first that is not so.
#
# It only defines functions: it sets no preference and runs nothing when dot-sourced, and each function takes what it
# needs as parameters. It parses under Windows PowerShell 5.1 as well as PowerShell 7.
# Usage: . (Join-Path <this folder> 'tree.ps1')

# The menu runtime's three files (MR4-R3). The version goes into two file names, so anything but digits and dots, at
# most 16 characters, is refused.
function Get-RuntimeNames([string]$Version) {
    if ($Version.Length -gt 16 -or $Version -cnotmatch '\A[0-9]+(\.[0-9]+)*\z') {
        throw "'$Version' is not a libbluray version"
    }
    return @('menu-drive.exe', "java/libbluray-j2se-$Version.jar", "java/libbluray-awt-j2se-$Version.jar")
}

# The text of runtime.json (MR4-R7): the keys in the design's order, one space of indent a level, line feeds, and one
# line feed at the end. It is built from fixed lines, since ConvertTo-Json spaces its text differently in the two
# PowerShell versions. It is ASCII; whoever writes it must add no byte order mark.
function Get-RuntimeText([string]$Version, [string[]]$Hashes) {
    $names = @(Get-RuntimeNames $Version)
    if ($Hashes.Count -ne $names.Count) { throw "the runtime file takes three SHA-256 values, not $($Hashes.Count)" }
    foreach ($hash in $Hashes) {
        if ($hash -cnotmatch '\A[0-9a-f]{64}\z') { throw "'$hash' is not a SHA-256 in lower-case hex" }
    }
    $lines = @(
        '{',
        ' "form": "lazymkv menu runtime v2",',
        ' "result": "last-line",',
        " `"driver`": `"$($names[0])`",",
        " `"libbluray`": `"$Version`",",
        ' "files": {',
        "  `"$($names[0])`": `"$($Hashes[0])`",",
        "  `"$($names[1])`": `"$($Hashes[1])`",",
        "  `"$($names[2])`": `"$($Hashes[2])`"",
        ' }',
        '}'
    )
    return ($lines -join "`n") + "`n"
}

# The 36 files of a release tree (MR4-R8), relative to its top folder.
function Get-ReleaseFiles([string]$Version) {
    $programs = 'lazymkv-engine.exe', 'lazymkvctl.exe', 'lazymkv-ocr.exe', 'lazymkv-menu-run.exe',
        'lazymkv-menu.exe', 'lazymkv-menu-launch.exe', 'lazymkv.exe'
    $resources = 'mkvmerge.exe', 'ffprobe.exe', 'ffmpeg.exe'
    $runtime = @('runtime.json') + @(Get-RuntimeNames $Version)
    # The three texts of the repository, the seven of the bundled tools, the eight of the menu runtime (MR4-R9), and the
    # four of the desktop app: the licences of its three fonts and the notices of its crates.
    $licences = 'lazymkv-LICENSE.txt', 'ocrs-models.txt', 'crate-notices.txt',
        'mkvtoolnix-COPYING.txt', 'ffmpeg-COPYING.LGPLv2.1.txt', 'ffmpeg-LICENSE.md', 'ffmpeg-build-settings.txt',
        'zlib-LICENSE.txt', 'mingw-w64-runtime-copyright.txt', 'SOURCES.txt',
        'libbluray-COPYING.txt', 'asm-LICENSE.txt', 'freetype-LICENSE.TXT', 'freetype-FTL.TXT',
        'freetype-other-notices.txt', 'gcc-runtime-copyright.txt', 'menu-runtime-notice.txt',
        'menu-runtime-build-settings.txt', 'Anton-OFL.txt', 'Barlow-OFL.txt', 'Jersey10-OFL.txt',
        'app-crate-notices.txt'
    [string[]]$files = @($programs | ForEach-Object { "bin\$_" }) +
        @($resources | ForEach-Object { "resources\$_" }) +
        @($runtime | ForEach-Object { 'menu-runtime\' + $_.Replace('/', '\') }) +
        @($licences | ForEach-Object { "licenses\$_" })
    # Sort-Object would sort by the culture's rules.
    [Array]::Sort($files, [StringComparer]::Ordinal)
    return $files
}

# The first problem of the folder $Tree, or '': first the listed files it lacks, in the list's order, then what it holds
# that is not listed, in ordinal order. Paths are compared ordinally, letter case included. Hidden files count. A link
# (a junction or a symbolic link) is never entered: it is itself something no release ships, and a listed file at or
# below it is not reported as lacking. An empty folder is something no release ships too.
function Get-ReleaseProblem([string]$Tree, [string]$Version) {
    $listed = [string[]]@(Get-ReleaseFiles $Version)
    $files = [System.Collections.Generic.List[string]]::new()
    $links = [System.Collections.Generic.List[string]]::new()
    $extra = [System.Collections.Generic.List[string]]::new()
    # The folders still to read, relative to $Tree; '' is $Tree itself. The list grows while it is walked.
    $folders = [System.Collections.Generic.List[string]]::new()
    if (Test-Path -LiteralPath $Tree -PathType Container) { $folders.Add('') }
    for ($i = 0; $i -lt $folders.Count; $i++) {
        $folder = $folders[$i]
        $path = $Tree
        if ($folder -ne '') { $path = Join-Path $Tree $folder }
        $entries = @(Get-ChildItem -LiteralPath $path -Force -ErrorAction Stop)
        if ($entries.Count -eq 0 -and $folder -ne '') { $extra.Add($folder) }
        foreach ($entry in $entries) {
            $name = $entry.Name
            if ($folder -ne '') { $name = "$folder\$name" }
            if ($entry.Attributes.HasFlag([System.IO.FileAttributes]::ReparsePoint)) {
                $links.Add($name)
                $extra.Add($name)
            } elseif ($entry.PSIsContainer) {
                $folders.Add($name)
            } else {
                $files.Add($name)
                if ([Array]::IndexOf($listed, $name) -lt 0) { $extra.Add($name) }
            }
        }
    }
    foreach ($file in $listed) {
        if ($files.Contains($file)) { continue }
        $behind = $false
        foreach ($link in $links) {
            if ([string]::Equals($file, $link, [StringComparison]::Ordinal) -or
                $file.StartsWith("$link\", [StringComparison]::Ordinal)) { $behind = $true }
        }
        if (-not $behind) { return "the release tree lacks $file" }
    }
    if ($extra.Count -eq 0) { return '' }
    $extra.Sort([StringComparer]::Ordinal)
    return "the release tree holds $($extra[0]), which no release ships"
}

# The files of retired.txt, in its order, without empty lines. Setup deletes what a line names, so each must be a plain
# path to one file below bin\, resources\, menu-runtime\ or licenses\, and stand there once. The expression lists
# what a line may hold, not what it may not: Windows reads more than the eye does as a wildcard or as another file
# (< and >, a last dot or space, a short name as A~1.EXE), and Setup deletes with an administrator's rights.
function Get-Retired([string]$File) {
    $seen = @()
    foreach ($line in @(Get-Content -LiteralPath $File -ErrorAction Stop)) {
        if ($line.Length -eq 0) { continue }
        if ($line -cnotmatch '\A(bin|resources|menu-runtime|licenses)(\\[0-9A-Za-z_+-]+([ .][0-9A-Za-z_+-]+)*)+\z') {
            throw "retired.txt has '$line', which is not a plain path below a folder of the release"
        }
        # -contains ignores letter case, as Windows does.
        if ($seen -contains $line) { throw "retired.txt names $line twice" }
        $seen += $line
    }
    return $seen
}

# The first problem of retired.txt's lines $Retired, or '': one that names a file of this release ($Today), or else a
# file of an earlier one ($Earlier) that is neither in this one nor among the lines. -contains ignores letter case.
function Get-RetiredProblem([string[]]$Retired, [string[]]$Today, [string[]]$Earlier) {
    foreach ($file in $Retired) {
        if ($Today -contains $file) { return "retired.txt names $file, which this release ships" }
    }
    foreach ($file in $Earlier) {
        if ($Today -notcontains $file -and $Retired -notcontains $file) {
            return "an earlier release had $file, which is neither in this one nor in retired.txt"
        }
    }
    return ''
}
