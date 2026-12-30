# The smoke run of lazymkv's release zip (notes C1 and call 13, Review Focus 5; design parts 3.6 and 11.5). It
# extracts the zip into -Root, makes Administrators (S-1-5-32-544) the owner of the whole tree, gives -Root the
# protected access list D:PAI(A;OICI;FA;;;SY)(A;OICI;FA;;;BA), which lets only SYSTEM and Administrators write,
# with every file and folder below inheriting it (an owner other than those two would count as able to write, W17),
# then runs bin\lazymkv-menu-launch.exe once with no argument and waits up to 30 s: the shipped launcher makes nothing
# then, exits 64 and prints one line that starts "SBRUN rc=64 cause=refused reason=usage" on standard output and
# nothing on standard error. A line that holds left_out= is a test build's, which leaves one protection out, and fails
# the run; the line is printed (MR4-R11). The script then runs bin\lazymkvctl.exe status once and goes on only when it
# answers that no engine is running (exit 4 with that message as its first line; a second line may follow, saying why
# an earlier start on this machine was refused), since an engine already running would answer this script's status and
# selftest and be stopped by its stop, then starts bin\lazymkv-engine.exe --data <Data> hidden
# with its standard error to a file, waits up to 60 s for bin\lazymkvctl.exe status to answer, runs bin\lazymkvctl.exe
# selftest and reads its JSON (JavaScript Object Notation). mkvmerge, ffprobe and ffmpeg must each be ok, found in
# resources, at the expected version; MakeMKV is not required, so the self-test as a whole need not pass. Four rows are
# about agent mode's menu runtime, each of which must be there once. -Data is fresh, so agent mode is off and these rows
# pass either way; what they found is read (MR4-R12): menu_runtime must have found resources, have the tree's own
# menu-runtime\runtime.json as its path (compared as full paths, ignoring case) and the detail "agent mode is off;
# found, files unchanged", and menu_launcher the detail "agent mode is off; beside the engine". menu_access and
# menu_java are printed and not judged. When a row misses, the access lists of the tree's tools, of bin\ and the menu
# launcher and of menu-runtime\ are printed. The expected versions are -Mkvmerge and -Ffmpeg when given; when one is
# not, the script reads it from the manifest one folder up, mkvtoolnix.version or ffmpeg.version of
# packaging\tools.json, before it extracts the zip, and fails like any other failure if the manifest is missing, cannot
# be read or has no such version (the review of pull request #21 (X7)). It prints each expected version and where it
# came from. Then bin\lazymkvctl.exe stop, a wait of up to 30 s for the engine to exit, and a kill if it has not.
#
# Then the watcher (the installer design, part 6.2): the engine is started once more, with --no-window, so the process
# that was started watches a second lazymkv-engine.exe, its child, which is the engine. Once status answers, that child
# is ended from outside and status is waited for once more, up to 60 s: the process that was started must still run and
# have one new child, and <Data>\engine.log must say that the engine before ended by itself. Then lazymkvctl stop, and
# the process that was started must exit 0 within 30 s.
#
# The desktop app. An engine that runs with --no-window starts the bin\lazymkv.exe of its tree at once, unless an app
# runs already, so the second start above starts it, and lazymkvctl stop leaves it running. Once the new engine answers,
# the script waits up to 30 s for the tree's app and prints how long that took, with the lines of engine.log about the
# desktop app. None within that time fails the run where no lazymkv.exe ran before the watcher was started, as on
# GitHub's runner. Where one ran, from whatever folder, it is only printed (SP-E104). What the app then does is not
# judged: app.yml tries the program itself. After the watcher and its engine are gone, also after a failure, the script
# ends the lazymkv.exe that runs from this tree, told apart by its full path, and no other. The app keeps its log in the
# folder lazymkv-app of Windows' ProgramData, whatever -Data says. The script removes that folder when it was not there
# before; on a PC where it was, the app's log there stays, with this run's lines.
#
# The engine takes its notification addresses from the user's
# Credential Manager whatever -Data says, so on a PC with stored addresses this trial sends the real message about a
# restart.
#
# Last, once no engine runs, bin\lazymkvctl.exe setup check (the installer design, part 5.6), which changes nothing: its
# exit code is printed. On a hosted runner ($env:GITHUB_ACTIONS), where lazymkv was never installed, it must exit 0.
# Elsewhere it need not, since a PC with lazymkv on it may have a reason to be refused. Such a reason can name an
# account, so the sentence is printed only on a hosted runner or when the exit code is 0.
#
# The owner and the list are set with icacls.exe, which ships with every Windows and behaves the same under Windows
# PowerShell 5.1 and PowerShell 7, on a hosted runner (the job runs elevated) and in an administrator's SSH (Secure
# Shell) session: /setowner to a group the elevated token holds needs no extra privilege, and its exit code says
# whether every file took it. Then Get-Acl reads the result back, and the script fails unless -Root's list is
# protected and holds exactly those two entries and every item of the tree is owned by Administrators.
#
# Whatever happens, no process that the script started is left running (the watcher is ended before its engine, and the
# desktop app after both), -Data and the engine's standard error file are removed, and the last line is exactly
# "SMOKE-DONE status=ok" (exit 0) or "SMOKE-DONE status=error" (exit 1). -Root is left for the caller. The script prints
# no account name and no host name: access lists are printed in SDDL (Security Descriptor Definition Language) form with
# every S-1-5-21-... SID (security identifier) written <sid>, the engine's and lazymkvctl's messages with the account,
# host and domain names written <account>, <host> and <domain>, and the only paths printed are the ones given as
# parameters and the names under them.
#
# For Windows PowerShell 5.1 (the mini PC, Task 6) and PowerShell 7 (release.yml's package job), run elevated.
# -Root and -Data must not exist; their parent folders must. Give -Root a name of its own directly below %ProgramFiles%:
# the engine starts no desktop app when an ordinary program could change a folder above it (SH-R13), as one can in the
# user's own folders and mostly in a folder that was made by hand in a drive's root.
# Usage: powershell -NoProfile -File packaging/release/smoke.ps1 -Zip <file> -Root <folder> -Data <folder>
#            [-Mkvmerge <version>] [-Ffmpeg <version>]
# Either version, when left out, is the manifest's (packaging\tools.json, one folder up from this script).
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Zip,
    [Parameter(Mandatory = $true)][string]$Root,
    [Parameter(Mandatory = $true)][string]$Data,
    [string]$Mkvmerge = '',
    [string]$Ffmpeg = ''
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$expectedDacl = @('(A;OICI;FA;;;SY)', '(A;OICI;FA;;;BA)')

function Get-FullPath([string]$Path) {
    return $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
}

# $Text with every account SID written <sid> and the account, host and domain names written as placeholders.
function Hide-Names([string]$Text) {
    if ($null -eq $Text) { return '' }
    $hidden = [regex]::Replace($Text, 'S-1-5-21(-[0-9]+)+', '<sid>')
    $names = @(@($env:USERNAME, '<account>'), @($env:COMPUTERNAME, '<host>'), @($env:USERDOMAIN, '<domain>'))
    foreach ($pair in $names) {
        $name = [string]$pair[0]
        if ($name.Length -ge 3) {
            $options = [System.Text.RegularExpressions.RegexOptions]::IgnoreCase
            $hidden = [regex]::Replace($hidden, [regex]::Escape($name), $pair[1], $options)
        }
    }
    return $hidden
}

function Write-Line([string]$Text) {
    Write-Host (Hide-Names $Text)
}

# Runs a native program with its output captured as UTF-8 and waits up to $Seconds for it; a program still running
# then is killed and the call fails. Returns its exit code and both streams.
function Invoke-Program([string]$File, [string]$Arguments, [int]$Seconds) {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $File
    $info.Arguments = $Arguments
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = New-Object System.Text.UTF8Encoding -ArgumentList $false
    $info.StandardErrorEncoding = New-Object System.Text.UTF8Encoding -ArgumentList $false
    $process = [System.Diagnostics.Process]::Start($info)
    $stderr = $process.StandardError.ReadToEndAsync()
    $stdout = $process.StandardOutput.ReadToEndAsync()
    if (-not $process.WaitForExit($Seconds * 1000)) {
        try { $process.Kill() } catch { Write-Line "could not kill $File $($Arguments): $($_.Exception.Message)" }
        throw "$File $Arguments did not exit within $Seconds s"
    }
    # The wait without a timeout lets the redirected streams finish.
    $process.WaitForExit()
    return [pscustomobject]@{ Code = $process.ExitCode; Out = $stdout.Result; Err = $stderr.Result }
}

# The owner and access list of one path in SDDL form, names hidden.
function Get-Sddl([string]$Path) {
    $sections = [System.Security.AccessControl.AccessControlSections]::Owner -bor
        [System.Security.AccessControl.AccessControlSections]::Group -bor
        [System.Security.AccessControl.AccessControlSections]::Access
    return Hide-Names (Get-Acl -LiteralPath $Path).GetSecurityDescriptorSddlForm($sections)
}

# Prints the tree's owner and access list: -Root, the tree, resources\ and each tool's file in it, bin\ and the menu
# launcher in it, and menu-runtime\ and everything below it.
function Write-Acls([string]$Tree) {
    $paths = @($Root, $Tree, (Join-Path $Tree 'resources'))
    foreach ($tool in @('mkvmerge.exe', 'ffprobe.exe', 'ffmpeg.exe')) { $paths += Join-Path $Tree "resources\$tool" }
    $paths += @((Join-Path $Tree 'bin'), (Join-Path $Tree 'bin\lazymkv-menu-launch.exe'))
    $runtime = Join-Path $Tree 'menu-runtime'
    $paths += $runtime
    if (Test-Path -LiteralPath $runtime) {
        $paths += @(Get-ChildItem -LiteralPath $runtime -Recurse -Force | ForEach-Object { $_.FullName })
    }
    foreach ($path in $paths) {
        if (Test-Path -LiteralPath $path) {
            Write-Line "  $path : $(Get-Sddl $path)"
        } else {
            Write-Line "  $path : missing"
        }
    }
}

# The last lines of the engine's standard error, names hidden.
function Write-EngineErr([string]$Path) {
    if (Test-Path -LiteralPath $Path -PathType Leaf) {
        Write-Line "the engine's standard error, last 40 lines:"
        foreach ($line in @(Get-Content -LiteralPath $Path -Tail 40)) { Write-Line "  $line" }
    }
}

# Asks lazymkvctl status until it answers, for at most 60 s, and returns the whole seconds that took. Fails when
# $Started, the process the script started, exits first.
function Wait-Status([string]$Ctl, [System.Diagnostics.Process]$Started) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $last = $null
    while ($clock.Elapsed.TotalSeconds -lt 60) {
        if ($Started.HasExited) { throw "the engine exited $($Started.ExitCode) before it answered status" }
        $last = Invoke-Program $Ctl 'status' 15
        if ($last.Code -eq 0) { return [int]$clock.Elapsed.TotalSeconds }
        Start-Sleep -Milliseconds 500
    }
    throw "lazymkvctl status did not answer within 60 s; it last exited $($last.Code): $($last.Err.Trim())"
}

# Asks lazymkvctl status until it says that no engine is running, for at most 30 s, and fails when it never does.
function Wait-NoEngine([string]$Ctl) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $last = $null
    while ($clock.Elapsed.TotalSeconds -lt 30) {
        $last = Invoke-Program $Ctl 'status' 15
        $said = ($last.Err.Trim() -split '\r?\n')[0]
        if ($last.Code -eq 4 -and $said -eq 'lazymkvctl: no engine is running') { return }
        Start-Sleep -Milliseconds 500
    }
    throw "an engine still ran 30 s after lazymkvctl stop; status last exited $($last.Code): $($last.Err.Trim())"
}

# The engines that $Parent started and that run, as process objects that hold their handles: each lazymkv-engine.exe
# whose parent has its number and that began no earlier than $Since, its start. Windows' conhost.exe can be its child
# too. The caller holds $Parent's handle, so no other process has had that number since.
function Get-ChildEngines([System.Diagnostics.Process]$Parent, $Since) {
    $filter = "ParentProcessId = $($Parent.Id) AND Name = 'lazymkv-engine.exe'"
    foreach ($row in @(Get-CimInstance -ClassName Win32_Process -Filter $filter)) {
        if ($row.CreationDate -lt $Since) { continue }
        $child = Get-Process -Id $row.ProcessId -ErrorAction SilentlyContinue
        if ($null -eq $child -or $child.ProcessName -ne 'lazymkv-engine') { continue }
        try { $null = $child.Handle } catch { continue }
        if ($child.HasExited) { continue }
        Write-Output $child
    }
}

# The desktop apps that run from the file $Program, as process objects that hold their handles. The paths are compared
# whole, ignoring case, so an app of another folder is not among them.
function Get-Apps([string]$Program) {
    foreach ($app in @(Get-Process -Name 'lazymkv' -ErrorAction SilentlyContinue)) {
        try { $null = $app.Handle; $path = $app.Path } catch { continue }
        if ($path -ine $Program -or $app.HasExited) { continue }
        Write-Output $app
    }
}

# Ends each desktop app that runs from $Program, waits up to 30 s for each, and fails if one still runs then.
function Stop-Apps([string]$Program) {
    foreach ($app in @(Get-Apps $Program)) {
        # An app that ended in the meantime cannot be killed, and need not be.
        try { $app.Kill() } catch { if (-not $app.HasExited) { throw } }
        if (-not $app.WaitForExit(30000)) { throw "the desktop app $Program did not exit within 30 s of the kill" }
        Write-Line "ended the desktop app $Program"
    }
    if (@(Get-Apps $Program).Count -gt 0) { throw "a desktop app $Program still runs" }
}

# Waits up to $Seconds for a desktop app that runs from the file $Program. Returns the whole seconds that took, or -1
# when none came.
function Wait-App([string]$Program, [int]$Seconds) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while (@(Get-Apps $Program).Count -eq 0) {
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) { return -1 }
        Start-Sleep -Milliseconds 500
    }
    return [int]$clock.Elapsed.TotalSeconds
}

$status = 'error'
$ctl = $null
$engine = $null
$watcher = $null
$watcherStarted = $null
$engineErr = $null
$mayRemove = $false
$tree = $null
$appExe = $null
$appData = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'lazymkv-app'
$appDataMade = $false
try {
    $Zip = Get-FullPath $Zip
    $Root = Get-FullPath $Root
    $Data = Get-FullPath $Data
    $engineErr = "$Data.engine-stderr.txt"
    if (-not (Test-Path -LiteralPath $Zip -PathType Leaf)) { throw "the zip $Zip is not a file" }
    if (Test-Path -LiteralPath $Root) { throw "-Root $Root exists; it must not" }
    if (Test-Path -LiteralPath $Data) { throw "-Data $Data exists; it must not" }
    if (Test-Path -LiteralPath $engineErr) { throw "$engineErr exists; it must not" }
    # The engine's arguments are one string, so -Data is quoted there and may hold no quote or trailing backslash.
    if ($Data.Contains('"') -or $Data.EndsWith('\')) { throw "-Data $Data holds a quote or ends with a backslash" }
    # From here on -Data and the standard error file are this run's, so the cleanup may remove them.
    $mayRemove = $true

    # The expected versions: a value given on the command line wins and then needs no manifest; otherwise the manifest
    # one folder up from this script gives it (the review of pull request #21 (X7)). Only its name is printed.
    $manifestName = 'packaging\tools.json'
    $manifest = $null
    if ($Mkvmerge -eq '' -or $Ffmpeg -eq '') {
        $manifestPath = Join-Path $PSScriptRoot '..\tools.json'
        if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
            throw "the manifest $manifestName is missing, and -Mkvmerge or -Ffmpeg was not given"
        }
        try {
            $manifest = [IO.File]::ReadAllText($manifestPath) | ConvertFrom-Json
        } catch {
            throw "the manifest $manifestName cannot be read or is not JSON, and -Mkvmerge or -Ffmpeg was not given"
        }
    }
    $mkvmergeFrom = 'the command line'
    if ($Mkvmerge -eq '') {
        if ($null -ne $manifest -and $null -ne $manifest.mkvtoolnix -and $manifest.mkvtoolnix.version -is [string]) {
            $Mkvmerge = $manifest.mkvtoolnix.version
        }
        if ($Mkvmerge -eq '') { throw "the manifest $manifestName has no mkvtoolnix.version" }
        $mkvmergeFrom = "the manifest $manifestName"
    }
    $ffmpegFrom = 'the command line'
    if ($Ffmpeg -eq '') {
        if ($null -ne $manifest -and $null -ne $manifest.ffmpeg -and $manifest.ffmpeg.version -is [string]) {
            $Ffmpeg = $manifest.ffmpeg.version
        }
        if ($Ffmpeg -eq '') { throw "the manifest $manifestName has no ffmpeg.version" }
        $ffmpegFrom = "the manifest $manifestName"
    }
    Write-Line "expected mkvmerge version $Mkvmerge (from $mkvmergeFrom)"
    Write-Line "expected ffprobe and ffmpeg version $Ffmpeg (from $ffmpegFrom)"

    Expand-Archive -LiteralPath $Zip -DestinationPath $Root
    $entries = @(Get-ChildItem -LiteralPath $Root -Force)
    if ($entries.Count -ne 1 -or -not $entries[0].PSIsContainer -or -not $entries[0].Name.StartsWith('lazymkv-')) {
        throw "the zip holds $($entries.Count) top-level entries, not one folder lazymkv-<version>"
    }
    $tree = $entries[0].FullName
    Write-Line "extracted $Zip into $Root ($($entries[0].Name))"
    $engineExe = Join-Path $tree 'bin\lazymkv-engine.exe'
    $ctl = Join-Path $tree 'bin\lazymkvctl.exe'
    $launcher = Join-Path $tree 'bin\lazymkv-menu-launch.exe'
    $appExe = Join-Path $tree 'bin\lazymkv.exe'
    foreach ($program in @($engineExe, $ctl, $launcher, $appExe)) {
        if (-not (Test-Path -LiteralPath $program -PathType Leaf)) { throw "the tree has no $program" }
    }

    # The owner of every item, then -Root's protected list, then every item below reset to inherit it only.
    & icacls.exe $Root /setowner '*S-1-5-32-544' /T /C /Q
    if ($LASTEXITCODE -ne 0) { throw "icacls /setowner exited $LASTEXITCODE" }
    & icacls.exe $Root /inheritance:r /grant:r '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' /Q
    if ($LASTEXITCODE -ne 0) { throw "icacls /inheritance:r /grant:r exited $LASTEXITCODE" }
    & icacls.exe $tree /reset /T /C /Q
    if ($LASTEXITCODE -ne 0) { throw "icacls /reset exited $LASTEXITCODE" }

    $rootAcl = Get-Acl -LiteralPath $Root
    $dacl = $rootAcl.GetSecurityDescriptorSddlForm([System.Security.AccessControl.AccessControlSections]::Access)
    $match = [regex]::Match($dacl, '^D:([A-Z]*)((\([^)]*\))*)$')
    $aces = @()
    if ($match.Success) {
        $aces = @([regex]::Matches($match.Groups[2].Value, '\([^)]*\)') | ForEach-Object { $_.Value })
    }
    $sameAces = $aces.Count -eq $expectedDacl.Count -and
        @($aces | Where-Object { $expectedDacl -notcontains $_ }).Count -eq 0 -and
        @($expectedDacl | Where-Object { $aces -notcontains $_ }).Count -eq 0
    if (-not $match.Success -or -not $match.Groups[1].Value.Contains('P') -or -not $sameAces) {
        throw "-Root's access list is $(Hide-Names $dacl), not protected with exactly $($expectedDacl -join '')"
    }
    $items = @(Get-Item -LiteralPath $Root) + @(Get-ChildItem -LiteralPath $Root -Recurse -Force)
    $ownerSection = [System.Security.AccessControl.AccessControlSections]::Owner
    foreach ($item in $items) {
        $owner = (Get-Acl -LiteralPath $item.FullName).GetSecurityDescriptorSddlForm($ownerSection)
        if ($owner -ne 'O:BA') { throw "$($item.FullName) has the owner $(Hide-Names $owner), not O:BA" }
    }
    Write-Line "owner O:BA on $($items.Count) items; -Root's access list: $(Hide-Names $dacl)"

    # MR4-R11: with no argument the launcher refuses its command line and makes nothing. A test build, which leaves a
    # protection out, says so in its line, and is looked for first: under the shipped name it does not exit 64. One
    # line end at the end of the output is not part of the line.
    $asked = Invoke-Program $launcher '' 30
    $said = [regex]::Replace($asked.Out, '\r?\n\z', '')
    Write-Line "the launcher with no argument: exit $($asked.Code), $said"
    if ($said.Contains('left_out=')) {
        throw "the launcher printed '$said', not a line without left_out=: it is a test build, not the shipped one"
    }
    if ($asked.Code -ne 64) { throw "the launcher with no argument exited $($asked.Code), not 64" }
    if ($asked.Err -ne '') {
        throw "the launcher with no argument wrote '$($asked.Err.Trim())' to standard error, where nothing was expected"
    }
    if ($said -match '[\r\n]') { throw "the launcher with no argument printed '$said', not one line" }
    $start = 'SBRUN rc=64 cause=refused reason=usage'
    if ($said -cnotmatch '^SBRUN rc=64 cause=refused reason=usage( |\z)') {
        throw "the launcher with no argument printed '$said', not a line that starts '$start'"
    }

    # No engine may be running before this script starts its own: only exit 4 with the no-engine message lets it go
    # on. Exit 0 is another engine answering; any other exit, or exit 4 for another reason (an engine that refused the
    # connection, or one only an elevated client may reach), is a failure with its code.
    $before = Invoke-Program $ctl 'status' 15
    if ($before.Code -eq 0) { throw 'an engine is already running on this machine; stop it first' }
    if ($before.Code -ne 4 -or ($before.Err.Trim() -split '\r?\n')[0] -ne 'lazymkvctl: no engine is running') {
        throw "lazymkvctl status before the start exited $($before.Code): $($before.Err.Trim())"
    }
    Write-Line 'no engine is running before the start'

    $engine = Start-Process -FilePath $engineExe -ArgumentList ('--data "' + $Data + '"') -WindowStyle Hidden `
        -RedirectStandardError $engineErr -PassThru
    # Reading the handle now keeps the exit code readable after the process ends (Windows PowerShell 5.1).
    $null = $engine.Handle
    Write-Line "started the engine with --data $Data"

    Write-Line "the engine answered status after $(Wait-Status $ctl $engine) s"

    $selftest = Invoke-Program $ctl 'selftest' 300
    if ($selftest.Code -ne 0) { throw "lazymkvctl selftest exited $($selftest.Code): $($selftest.Err.Trim())" }
    $checks = @(($selftest.Out | ConvertFrom-Json).checks)
    $expected = @(
        [pscustomobject]@{ Name = 'mkvmerge'; Version = $Mkvmerge },
        [pscustomobject]@{ Name = 'ffprobe'; Version = $Ffmpeg },
        [pscustomobject]@{ Name = 'ffmpeg'; Version = $Ffmpeg }
    )
    $missed = $false
    foreach ($want in $expected) {
        $found = @($checks | Where-Object { $_.name -eq $want.Name })
        if ($found.Count -ne 1) {
            Write-Line "$($want.Name): the self-test has $($found.Count) checks of this name, not one"
            $missed = $true
            continue
        }
        $check = $found[0]
        $line = "$($want.Name): ok=$($check.ok) found=$($check.found) version=$($check.version) detail=$($check.detail)"
        Write-Line $line
        if ($check.ok -ne $true -or $check.found -ne 'resources' -or $check.version -ne $want.Version) {
            Write-Line "  a miss: wanted ok=True found=resources version=$($want.Version)"
            $missed = $true
        }
    }
    # MR4-R12: what the menu rows found. A row without a wanted detail is printed and not judged.
    $menu = @(
        [pscustomobject]@{ Name = 'menu_runtime'; Detail = 'agent mode is off; found, files unchanged' },
        [pscustomobject]@{ Name = 'menu_launcher'; Detail = 'agent mode is off; beside the engine' },
        [pscustomobject]@{ Name = 'menu_access'; Detail = $null },
        [pscustomobject]@{ Name = 'menu_java'; Detail = $null }
    )
    $runtimeFile = [IO.Path]::GetFullPath((Join-Path $tree 'menu-runtime\runtime.json'))
    foreach ($want in $menu) {
        $found = @($checks | Where-Object { $_.name -eq $want.Name })
        if ($found.Count -ne 1) {
            Write-Line "$($want.Name): the self-test has $($found.Count) checks of this name, not one"
            $missed = $true
            continue
        }
        $check = $found[0]
        $line = "$($want.Name): ok=$($check.ok) found=$($check.found) version=$($check.version) detail=$($check.detail)"
        Write-Line $line
        if ($null -ne $want.Detail -and $check.detail -cne $want.Detail) {
            Write-Line "  a miss: wanted detail=$($want.Detail)"
            $missed = $true
        }
        if ($want.Name -eq 'menu_runtime') {
            # The engine spells the path through bin\..; both are compared as full paths, and -ne ignores case.
            $path = ''
            if ($check.path) { $path = [IO.Path]::GetFullPath($check.path) }
            if ($check.found -cne 'resources' -or $path -ne $runtimeFile) {
                Write-Line "  a miss: wanted found=resources path=$runtimeFile, had path=$($check.path)"
                $missed = $true
            }
        }
    }
    if ($missed) {
        Write-Line "the tree's owner and access lists:"
        Write-Acls $tree
        throw 'the self-test did not find what the release ships: see the lines marked above'
    }

    $stop = Invoke-Program $ctl 'stop' 60
    if ($stop.Code -ne 0) { throw "lazymkvctl stop exited $($stop.Code): $($stop.Err.Trim())" }
    if (-not $engine.WaitForExit(30000)) { throw 'the engine did not exit within 30 s of lazymkvctl stop' }
    $engine.WaitForExit()
    if ($engine.ExitCode -ne 0) { throw "the engine exited $($engine.ExitCode) after lazymkvctl stop" }
    Write-Line 'the engine stopped and exited 0'

    # Looked at before anything can start the app, which makes the folder.
    $appDataMade = -not (Test-Path -LiteralPath $appData)
    # While an app runs, also one of another folder, the engine starts none.
    $appBefore = @(Get-Process -Name 'lazymkv' -ErrorAction SilentlyContinue).Count -gt 0
    $watcher = Start-Process -FilePath $engineExe -ArgumentList ('--no-window --data "' + $Data + '"') `
        -WindowStyle Hidden -RedirectStandardError $engineErr -PassThru
    $null = $watcher.Handle
    $watcherStarted = $watcher.StartTime
    Write-Line "started the engine with --no-window --data $Data"
    Write-Line "the watcher's engine answered status after $(Wait-Status $ctl $watcher) s"
    $first = @(Get-ChildEngines $watcher $watcherStarted)
    if ($first.Count -ne 1) { throw "the watcher has $($first.Count) engines as children, not one" }
    Stop-Process -InputObject $first[0] -Force
    if (-not $first[0].WaitForExit(30000)) { throw "the watcher's engine did not exit within 30 s of being ended" }
    Write-Line "ended the watcher's engine from outside"
    Write-Line "an engine answered status again after $(Wait-Status $ctl $watcher) s"
    if ($watcher.HasExited) { throw "the watcher exited $($watcher.ExitCode) after its engine was ended" }
    $second = @(Get-ChildEngines $watcher $watcherStarted)
    if ($second.Count -ne 1) { throw "the watcher has $($second.Count) engines as children, not one" }
    if ($second[0].Id -eq $first[0].Id) { throw 'the engine that was ended still has its process number' }
    $log = Get-Content -LiteralPath (Join-Path $Data 'engine.log') -Raw
    if (-not $log.Contains('ended by itself with the code')) {
        throw 'engine.log does not say that the engine before ended by itself'
    }
    # Either engine can have started it: the first one before it was ended, or the one that came after.
    $appSeconds = Wait-App $appExe 30
    $log = Get-Content -LiteralPath (Join-Path $Data 'engine.log') -Raw -Encoding UTF8
    $appLines = @($log -split '\r?\n' | Where-Object { $_.Contains('the desktop app') })
    Write-Line "engine.log about the desktop app, $($appLines.Count) lines:"
    foreach ($line in $appLines) { Write-Line "  $line" }
    if ($appSeconds -ge 0) {
        Write-Line "the tree's desktop app ran $appSeconds s after the engine answered again"
    } elseif ($appBefore) {
        Write-Line "the tree's desktop app did not run within 30 s; not judged, since a lazymkv.exe ran before"
    } else {
        throw "the engine did not start the tree's desktop app within 30 s"
    }

    $stop = Invoke-Program $ctl 'stop' 60
    if ($stop.Code -ne 0) { throw "lazymkvctl stop exited $($stop.Code): $($stop.Err.Trim())" }
    if (-not $watcher.WaitForExit(30000)) { throw 'the watcher did not exit within 30 s of lazymkvctl stop' }
    $watcher.WaitForExit()
    if ($watcher.ExitCode -ne 0) { throw "the watcher exited $($watcher.ExitCode) after lazymkvctl stop" }
    Write-Line 'the engine was started again, stopped, and the watcher exited 0'

    $setup = Invoke-Program $ctl 'setup check' 120
    $said = ''
    if ($env:GITHUB_ACTIONS -or $setup.Code -eq 0) { $said = ": $($setup.Out.Trim()) $($setup.Err.Trim())" }
    Write-Line "lazymkvctl setup check exited $($setup.Code)$said"
    if ($env:GITHUB_ACTIONS -and $setup.Code -ne 0) { throw 'lazymkv could not be installed on this hosted runner' }
    $status = 'ok'
} catch {
    Write-Line "smoke: $($_.Exception.Message)"
} finally {
    if ($null -ne $watcher) {
        # The watcher first, so that it starts no engine again. Ending it leaves its engine running.
        try {
            if (-not $watcher.HasExited) {
                Write-Line 'the watcher is still running; killing it'
                $status = 'error'
                $watcher.Kill()
                if (-not $watcher.WaitForExit(30000)) { Write-Line 'the watcher did not exit within 30 s of the kill' }
            }
        } catch {
            Write-Line "could not stop the watcher: $($_.Exception.Message)"
            $status = 'error'
        }
        # Its engine is looked for here again, since the script may have failed before it had its number.
        try {
            foreach ($child in @(Get-ChildEngines $watcher $watcherStarted)) {
                if ($child.HasExited) { continue }
                Write-Line "the watcher's engine is still running; killing it"
                $status = 'error'
                $child.Kill()
                if (-not $child.WaitForExit(30000)) { Write-Line 'that engine did not exit within 30 s of the kill' }
            }
        } catch {
            Write-Line "could not stop the watcher's engine: $($_.Exception.Message)"
            $status = 'error'
            # The engine is then asked to stop itself.
            if ($null -ne $ctl) {
                try {
                    $stopped = Invoke-Program $ctl 'stop' 60
                    if ($stopped.Code -eq 0) {
                        # stop is answered while the engine still closes its files, some of them in -Data.
                        Wait-NoEngine $ctl
                        Write-Line 'lazymkvctl stop worked'
                    } else {
                        Write-Line "lazymkvctl stop did not work: it exited $($stopped.Code): $($stopped.Err.Trim())"
                    }
                } catch {
                    Write-Line "lazymkvctl stop did not work: $($_.Exception.Message)"
                }
            }
        }
    }
    if ($null -ne $engine) {
        try {
            if (-not $engine.HasExited) {
                Write-Line 'the engine is still running; killing it'
                $engine.Kill()
                if (-not $engine.WaitForExit(30000)) { Write-Line 'the engine did not exit within 30 s of the kill' }
                $status = 'error'
            }
        } catch {
            Write-Line "could not stop the engine: $($_.Exception.Message)"
            $status = 'error'
        }
        if ($status -ne 'ok') { Write-EngineErr $engineErr }
    }
    # Only now, when no engine of this run is left to start the app again.
    if ($null -ne $appExe) {
        try {
            Stop-Apps $appExe
        } catch {
            Write-Line "could not end the desktop app: $($_.Exception.Message)"
            $status = 'error'
        }
    }
    if ($appDataMade -and (Test-Path -LiteralPath $appData)) {
        try {
            Remove-Item -LiteralPath $appData -Recurse -Force
        } catch {
            Write-Line "could not remove $($appData): $($_.Exception.Message)"
        }
    }
    # -Data must go; the standard error file is only this script's record, so failing to remove it is noted only.
    if ($mayRemove -and (Test-Path -LiteralPath $Data)) {
        try {
            Remove-Item -LiteralPath $Data -Recurse -Force
        } catch {
            Write-Line "could not remove -Data $($Data): $($_.Exception.Message)"
            $status = 'error'
        }
    }
    if ($mayRemove -and (Test-Path -LiteralPath $engineErr)) {
        try {
            Remove-Item -LiteralPath $engineErr -Force
        } catch {
            Write-Line "could not remove $($engineErr): $($_.Exception.Message)"
        }
    }
    Write-Host "SMOKE-DONE status=$status"
}
if ($status -eq 'ok') { exit 0 }
exit 1
