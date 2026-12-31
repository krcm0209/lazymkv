# What a release tree holds, and the text of its menu-runtime\runtime.json (notes of release step 4, MR4-R3 and
# MR4-R7 to MR4-R9). It is for assemble.ps1: the runtime file it writes, the list it holds the whole tree to, both
# ways, before it makes the zip, and the list it holds the archive of the library sources to (LS-R7).
#
#   Get-RuntimeNames <version>          the menu runtime's three files, for libbluray's version, written with /.
#   Get-RuntimeText <version> <hashes>  the text of runtime.json: <hashes> are the three files' SHA-256 (Secure Hash
#                                       Algorithm 256) values in lower-case hex, in the names' order.
#   Get-ReleaseFiles <version>          the tree's 37 files, for libbluray's version, written with \, in ordinal order.
#   Get-ReleaseProblem <tree> <version> '' when the folder <tree> holds those files and nothing else; otherwise the
#                                       first file it lacks, or else the first thing in it that no release ships.
#   Get-LibrarySourcesText <manifest>   SOURCES.txt of the archive of the sources of the libraries inside mkvmerge.exe:
#                                       what packaging/mkvmerge/libraries.sh list prints for that manifest.
#   Get-LibrarySourcesProblem <folder> <list>
#                                       '' when that archive's one folder, unpacked, holds what <list> says, the text of
#                                       Get-LibrarySourcesText; otherwise the first thing that is wrong with it.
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

# The 37 files of a release tree (MR4-R8), relative to its top folder.
function Get-ReleaseFiles([string]$Version) {
    $programs = 'lazymkv-engine.exe', 'lazymkvctl.exe', 'lazymkv-ocr.exe', 'lazymkv-menu-run.exe',
        'lazymkv-menu.exe', 'lazymkv-menu-launch.exe', 'lazymkv.exe'
    $resources = 'mkvmerge.exe', 'ffprobe.exe', 'ffmpeg.exe'
    $runtime = @('runtime.json') + @(Get-RuntimeNames $Version)
    # The three texts of the repository, the eight of the bundled tools, the eight of the menu runtime (MR4-R9), and the
    # four of the desktop app: the licences of its three fonts and the notices of its crates.
    $licences = 'lazymkv-LICENSE.txt', 'ocrs-models.txt', 'crate-notices.txt',
        'mkvtoolnix-COPYING.txt', 'mkvmerge-libraries.txt', 'ffmpeg-COPYING.LGPLv2.1.txt', 'ffmpeg-LICENSE.md',
        'ffmpeg-build-settings.txt', 'zlib-LICENSE.txt', 'mingw-w64-runtime-copyright.txt', 'SOURCES.txt',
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

# SOURCES.txt of the archive of the library sources, as libraries.sh list prints it (LS-R7): "<sha256>  <file>" for each
# entry of mkvtoolnix.library_sources, in the manifest's order, then for the recipes' archive, mxe-<the commit's first
# nine digits>.tar, each line ended by one line feed. $Manifest is packaging/tools.json parsed with ConvertFrom-Json.
function Get-LibrarySourcesText($Manifest) {
    $text = ''
    foreach ($library in $Manifest.mkvtoolnix.library_sources) {
        $text += "$($library.sha256)  $($library.file)`n"
    }
    $recipes = $Manifest.mkvtoolnix.recipes
    $commit = [string]$recipes.commit
    $text += "$($recipes.sha256)  mxe-$($commit.Substring(0, 9)).tar`n"
    return $text
}

# The first problem of $Folder, the archive's one folder, unpacked (LS-R7), or ''. $Folder is an absolute path and $List
# the text of Get-LibrarySourcesText. In this order: SOURCES.txt is $List byte for byte; each file that $List names is
# there, and README.txt; nothing else is there; and each file that $List names has its SHA-256, in the list's order.
# Names are compared with their letter case. Hidden files and folders count, and a link is never one of the files.
function Get-LibrarySourcesProblem([string]$Folder, [string]$List) {
    $copy = Join-Path $Folder 'SOURCES.txt'
    if (-not (Test-Path -LiteralPath $copy -PathType Leaf)) {
        return 'the archive of the library sources lacks SOURCES.txt'
    }
    # UTF-8 without a byte order mark.
    $utf8 = New-Object System.Text.UTF8Encoding -ArgumentList $false
    $wantList = [Convert]::ToBase64String($utf8.GetBytes($List))
    if ([Convert]::ToBase64String([IO.File]::ReadAllBytes($copy)) -cne $wantList) {
        return 'the archive of the library sources holds another list than packaging/tools.json'
    }
    # Each line of the list is "<sha256>  <file>"; the files are the listed archives and the recipes' archive.
    $files = @()
    foreach ($line in $List.TrimEnd([char]10).Split([char]10)) {
        $sha256, $name = $line -split '  ', 2
        $files += [pscustomobject]@{ Name = $name; Sha256 = $sha256 }
    }
    $names = @($files | ForEach-Object { $_.Name })
    foreach ($wanted in ($names + @('README.txt'))) {
        if (-not (Test-Path -LiteralPath (Join-Path $Folder $wanted) -PathType Leaf)) {
            return "the archive of the library sources lacks $wanted"
        }
    }
    $expected = $names + @('SOURCES.txt', 'README.txt')
    foreach ($entry in @(Get-ChildItem -LiteralPath $Folder -Force -ErrorAction Stop)) {
        if ($expected -cnotcontains $entry.Name -or $entry.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
            return "the archive of the library sources holds $($entry.Name), which the list does not name"
        }
    }
    foreach ($file in $files) {
        $path = Join-Path $Folder $file.Name
        $got = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($got -cne $file.Sha256) {
            return ("the archive of the library sources holds $($file.Name) with SHA-256 $got, " +
                "not the manifest's $($file.Sha256)")
        }
    }
    return ''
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
