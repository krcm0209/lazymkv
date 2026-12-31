# The pinned downloads' functions of the release (design part 11.4): fetching a file whose SHA-256 (Secure Hash
# Algorithm 256) is pinned. assemble.ps1 dot-sources it for its step 1, ci.yml's Windows tests get their FFmpeg with
# it, and packaging/installer/build.ps1 gets Inno Setup.
#
#   Get-Sha256 <file>                 the file's SHA-256, lower-case hex.
#   Get-UrlLeaf <url>                 the URL's last segment.
#   Get-Pinned <url> <sha256> <file>  writes the URL's file to <file>, from main's kept copy or with curl.exe; fails
#                                     unless its SHA-256 is the pinned one.
#
# It only defines functions: it sets no preference and runs nothing when dot-sourced, and each function takes what it
# needs as parameters. Its progress goes to the host, so a function's return value is only what it returns. It needs
# curl.exe on PATH, and it parses under Windows PowerShell 5.1 as well as PowerShell 7.
# Usage: . (Join-Path <this folder> 'archive.ps1')

# The lower-case hex SHA-256 of a file.
function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

# The last segment of a URL, the name its file is kept under.
function Get-UrlLeaf([string]$Url) {
    return $Url.Substring($Url.LastIndexOf('/') + 1)
}

# fetch: writes $Url's file to $File and fails unless its SHA-256 is $Sha256. LAZYMKV_DOWNLOADS may name a folder of
# copies, each named after its SHA-256 (.github/actions/kept-downloads). A copy with the right bytes is taken in place
# of a download, so a server that is down stops nothing.
function Get-Pinned([string]$Url, [string]$Sha256, [string]$File) {
    $kept = "$env:LAZYMKV_DOWNLOADS\$Sha256"
    if ($env:LAZYMKV_DOWNLOADS -and (Test-Path -LiteralPath $kept -PathType Leaf) -and
        (Get-Sha256 $kept) -eq $Sha256) {
        Write-Host "taking the kept copy of $Url"
        Copy-Item -LiteralPath $kept -Destination $File
    } else {
        Write-Host "fetching $Url"
        # Tried again after any error, a missing file too: an address may send each request on to another mirror, and
        # one mirror may lack the file (FreeType's does). A server that says nothing for two minutes counts as a failed
        # try.
        & curl.exe --fail --location --silent --show-error --retry 6 --retry-delay 15 --retry-all-errors `
            --connect-timeout 30 --speed-limit 1 --speed-time 120 --output $File $Url
        if ($LASTEXITCODE -ne 0) { throw "curl.exe could not download $Url (exit $LASTEXITCODE)" }
    }
    $got = Get-Sha256 $File
    if ($got -ne $Sha256) { throw "$Url has SHA-256 $got, not the pinned $Sha256" }
    Write-Host "  SHA-256 $got, as pinned"
}
