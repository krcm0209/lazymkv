# Generated clips named as spec 8.9 prescribes, with extras in their folders, for the owner to look at on a media
# server (phase 5: do the folders of extras show correctly?). Two parts, run one after the other, with a scan of the
# two test libraries after each. Run as a job (the share is reachable only from one); job.sh looks in scripts\phase0,
# so the script is named from there, and no argument may contain quotes:
#   scripts/phase0/job.sh '..\phase5\make-extras-library.ps1' <run> -Part Main|Extras
#       -Movies <folder> -Shows <folder> -FilmId <id> -ShowAId <id> -ShowBId <id> [-Force]
# -Movies and -Shows are two existing folders that the owner made for this test, written as
# \\server\share\<folder>[\<folder>...] and not in or under a share's Movies or Shows folder.
# -FilmId, -ShowAId and -ShowBId are the TMDb ids of the film and the two shows named below, looked up at
# themoviedb.org before the run; both parts take the same three.
# -Part Main places the film in two versions and one episode of each show. Both folders may hold other things, but
# none of the three title folders may be there yet:
#   -Movies\A Trip to the Moon (1902) {tmdb-<FilmId>}
#   -Shows\The Lone Ranger (1949) {tmdb-<ShowAId>}
#   -Shows\Dragnet (1951) {tmdb-<ShowBId>}
# -Part Extras places the extras; the files of Main must be there and none of its own.
# Clean-up afterwards, by hand: delete exactly these three folders, and nothing else.
# The script creates neither folder, never overwrites a file and never deletes anything in them. All clips of a part
# are made on C: before the first copy, so a failed encode leaves the libraries untouched; the clips are removed when
# the script ends.
# Every clip shows ffmpeg's test picture with a band of its own colour across the top third and has a tone of its own.
# The summary $P0\phase5-extras\summary-<part>.json is evidence: an existing one is refused unless -Force is given.
# The last line is "RESULT ok" or "RESULT FAILED: <reason>"; after a failure the script throws.
param(
    [string]$Part = '',
    [string]$Movies = '',
    [string]$Shows = '',
    [int]$FilmId = 0,
    [int]$ShowAId = 0,
    [int]$ShowBId = 0,
    [switch]$Force
)
. C:\lazymkv\src\scripts\phase0\env.ps1

# Old, public entries of TMDb. Title and year are those of the record whose id is given.
$FilmName     = 'A Trip to the Moon (1902)'
$ShowAName    = 'The Lone Ranger (1949)'
$ShowAEpisode = 'Enter the Lone Ranger'
$ShowBName    = 'Dragnet (1951)'
$ShowBEpisode = 'The Human Bomb'

# One 8-second clip of the given size, band colour and tone. ffmpeg's exit code and the output file are both checked.
function New-Clip([string]$Size, [string]$Colour, [int]$Tone, [string]$Out) {
    $band = "drawbox=x=0:y=0:w=iw:h=ih/3:color=${Colour}:t=fill"
    & $FFMPEG -nostdin -v error -y -f lavfi -i "testsrc2=size=${Size}:rate=24" -f lavfi -i "sine=frequency=${Tone}:sample_rate=48000" -t 8 -vf $band -c:v libx264 -preset ultrafast -crf 30 -pix_fmt yuv420p -c:a aac $Out | Out-Null
    $code = $LASTEXITCODE
    if ($code -ne 0 -or -not (Test-Path -LiteralPath $Out) -or (Get-Item -LiteralPath $Out).Length -eq 0) { throw "ffmpeg did not write $Out (exit $code)" }
}

# .NET calls: a bracket or brace in a name is never read as a wildcard, File.Copy never overwrites, and a failure is
# always a terminating error.
function Place([string]$Source, [string]$Destination) {
    [System.IO.Directory]::CreateDirectory([System.IO.Path]::GetDirectoryName($Destination)) | Out-Null
    try { [System.IO.File]::Copy($Source, $Destination, $false) }
    catch { throw "cannot copy to ${Destination}: $($_.Exception.Message)" }
    $length = (Get-Item -LiteralPath $Destination -ErrorAction Stop).Length
    if ($length -ne (Get-Item -LiteralPath $Source -ErrorAction Stop).Length) { throw "short copy: $Destination" }
    [void]$placed.Add([pscustomobject]@{ path = $Destination; bytes = $length })
}

# A test library folder, checked before anything is created or copied; returns it without a trailing backslash.
# Nothing may be written into Movies or Shows (owner's rule). A plain string comparison misses another name for the
# same place (a mapped drive letter, \\?\UNC\..., a "/", a "." or ".." segment, a name Windows trims), so only the one
# form this check can judge is accepted. -match ignores case.
function Assert-TestFolder([string]$Name, [string]$Path) {
    if (-not $Path) { throw "give $Name, a test folder of the owner's" }
    $folder = $Path.TrimEnd('\')
    if ($folder -notmatch '^\\\\[A-Za-z0-9.-]+\\[A-Za-z0-9_-]+(\\[A-Za-z0-9_-]+)+$' -or $folder -match '^\\\\[^\\]+(\\[^\\]+)?\\(Movies|Shows)(\\|$)') {
        throw "$Name $folder is not a folder of the form \\server\share\<folder> outside a share's Movies and Shows (names of letters, digits, - and _ only)"
    }
    if (-not (Test-Path -LiteralPath $folder -PathType Container)) { throw "$Name $folder does not exist or cannot be reached; the owner creates the test folder first" }
    $folder
}

function New-Entry([string]$Destination, [string]$Size, [string]$Colour, [int]$Tone) {
    [pscustomobject]@{ destination = $Destination; size = $Size; colour = $Colour; tone = $Tone }
}

$failure = $null
$summary = $null
$placed = New-Object System.Collections.ArrayList
$clips = New-Object System.Collections.ArrayList
$tmp = "$P0\tmp\phase5-extras"
try {
    if (@('Main', 'Extras') -cnotcontains $Part) { throw "-Part must be Main or Extras, not '$Part'" }
    if ($FilmId -le 0 -or $ShowAId -le 0 -or $ShowBId -le 0) { throw 'give -FilmId, -ShowAId and -ShowBId, the TMDb ids of the film and the two shows' }
    if (-not $FFMPEG) { throw 'ffmpeg.exe not found' }

    # The libraries are checked before anything is created or copied.
    $movieRoot = Assert-TestFolder '-Movies' $Movies
    $showRoot = Assert-TestFolder '-Shows' $Shows
    if ("$movieRoot\".StartsWith("$showRoot\", [StringComparison]::OrdinalIgnoreCase) -or "$showRoot\".StartsWith("$movieRoot\", [StringComparison]::OrdinalIgnoreCase)) {
        throw '-Movies and -Shows must be two folders, neither inside the other'
    }

    $film = "$FilmName {tmdb-$FilmId}"
    $filmDir = "$movieRoot\$film"
    $showADir = "$showRoot\$ShowAName {tmdb-$ShowAId}"
    $showBDir = "$showRoot\$ShowBName {tmdb-$ShowBId}"

    $main = @(
        New-Entry "$filmDir\$film - 2160p.mkv" '3840x2160' 'red' 220
        New-Entry "$filmDir\$film - 1080p.mkv" '1920x1080' 'green' 294
        New-Entry "$showADir\Season 01\$ShowAName - S01E01 - $ShowAEpisode.mkv" '1920x1080' 'blue' 370
        New-Entry "$showBDir\Season 01\$ShowBName - S01E01 - $ShowBEpisode.mkv" '1920x1080' 'yellow' 440
    )
    $extras = @(
        New-Entry "$filmDir\Featurettes\Making the Movie.mkv" '1920x1080' 'magenta' 523
        New-Entry "$filmDir\Deleted Scenes\The Long Walk.mkv" '1920x1080' 'cyan' 622
        New-Entry "$filmDir\Trailers\Trailer.mkv" '1920x1080' 'white' 740
        New-Entry "$filmDir\Other\Extra 01 (12 min).mkv" '1920x1080' 'black' 880
        New-Entry "$showADir\Featurettes\Season 01 - Gag Reel.mkv" '1920x1080' 'orange' 1047
        New-Entry "$showADir\Other\Season 01 Disc 2 - Extra 01 (12 min).mkv" '1920x1080' 'purple' 1245
        New-Entry "$showBDir\Season 01\Other\Extra 01 (12 min).mkv" '1920x1080' 'brown' 1480
    )

    if ($Part -eq 'Main') {
        # A folder or a file of one of these names means an earlier run or a title of the owner's: nothing is added.
        $there = @($filmDir, $showADir, $showBDir | Where-Object { Test-Path -LiteralPath $_ })
        if ($there.Count -gt 0) { throw "already there: $($there -join ', '); -Part Main needs its three title folders to be new" }
        $wanted = $main
    } else {
        foreach ($entry in $main) {
            if (-not (Test-Path -LiteralPath $entry.destination -PathType Leaf)) { throw "$($entry.destination) is not there; run -Part Main first, with the same folders and ids" }
        }
        foreach ($entry in $extras) {
            if (Test-Path -LiteralPath $entry.destination) { throw "$($entry.destination) is already there; nothing is overwritten" }
        }
        $wanted = $extras
    }

    $run = $Part.ToLowerInvariant()
    $expDir = "$P0\phase5-extras"
    $summaryFile = "$expDir\summary-$run.json"
    if ((Test-Path -LiteralPath $summaryFile) -and -not $Force) {
        throw "$summaryFile already exists and is kept as evidence; use -Force only where the plan says so"
    }

    New-Item -ItemType Directory -Force -Path $expDir -ErrorAction Stop | Out-Null
    New-Item -ItemType Directory -Force -Path $tmp -ErrorAction Stop | Out-Null
    $summary = [ordered]@{
        ok = $false; result = $null; part = $Part; movies = $movieRoot; shows = $showRoot
        started = (Get-Date).ToString('yyyy-MM-dd HH:mm:ss'); files = @()
    }

    # All clips first: nothing is copied to the share unless every one exists.
    foreach ($entry in $wanted) {
        $clip = "$tmp\$($entry.colour).mkv"
        [void]$clips.Add($clip)
        New-Clip $entry.size $entry.colour $entry.tone $clip
    }
    foreach ($entry in $wanted) { Place "$tmp\$($entry.colour).mkv" $entry.destination }
} catch {
    $failure = $_.Exception.Message
}

foreach ($clip in $clips) { Remove-Item -LiteralPath $clip -Force -ErrorAction SilentlyContinue }
if ($null -ne $summary) {
    try {
        # What to tell the owner: which colour and tone is which file.
        foreach ($file in $placed) {
            $entry = $wanted | Where-Object { $_.destination -eq $file.path }
            '{0}  {1:N0} bytes  ({2}, {3} Hz)' -f $file.path, $file.bytes, $entry.colour, $entry.tone
        }
        $summary['files'] = @($placed | ForEach-Object {
            $path = $_.path
            $entry = $wanted | Where-Object { $_.destination -eq $path }
            [ordered]@{ path = $path; bytes = $_.bytes; colour = $entry.colour; tone = $entry.tone }
        })
        if (-not $failure -and $placed.Count -ne $wanted.Count) { $failure = "expected $($wanted.Count) files, placed $($placed.Count)" }
    } catch {
        if (-not $failure) { $failure = "listing the files failed: $($_.Exception.Message)" }
    }
    $summary['ok'] = -not $failure
    $summary['result'] = if ($failure) { "FAILED: $failure" } else { 'ok' }
    $json = $summary | ConvertTo-Json -Depth 4
    try { Set-Content -LiteralPath $summaryFile -Value $json -Encoding UTF8 -ErrorAction Stop } catch { if (-not $failure) { $failure = "cannot write ${summaryFile}: $($_.Exception.Message)" } }
    $json
}
if ($failure) {
    "RESULT FAILED: $failure"
    throw "make-extras-library.ps1: $failure"
}
'RESULT ok'
