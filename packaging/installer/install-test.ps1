# Tries lazymkv's Setup file and its uninstaller on a Windows of its own (the installer design, part 9.1): it installs,
# repairs, updates and removes with them, brings about each failure and each refusal, and looks after each step at the
# exit code, at the log and at the PC. release.yml's job install runs each part on a fresh runner.
#
#   update    Setup beside a stranger's task (100), the installation (0), the same version again (0), a file that is
#             held open (5), an update whose engine does not start (101), the same update again (0). Then the zip's
#             lazymkvctl must say that no ordinary program can change what was installed. Then the removal: without /ALL
#             the settings and the stored passwords stay, and Setup finds the settings again; with /ALL both go too, but
#             no file of a stranger, whether it is in the program's folder or in the data folder.
#   refused   After an installation: another folder, an earlier task with a data folder of its own, a newer version that
#             was here before, and an engine that works on a disc, also with an odd name of the temporary folder. Each
#             time Setup must end with 7 and change nothing: the same engine answers, and each file is as it was, the
#             settings too. The removal with /ALL must do the same with 1 while the engine works on a disc, and when a
#             program of lazymkv is missing. At the end Setup repairs lazymkv, and that removal leaves nothing.
#
# It changes the PC for good: it installs lazymkv, writes into its data folder, makes tasks in Task Scheduler and stores
# made-up passwords, and a part that fails leaves all that behind. So it runs on a hosted runner of GitHub alone, with
# administrator rights, and refuses a PC on which lazymkv is or was.
#
# -Setup is the release's Setup file, lazymkv-<version>-setup.exe, with the release's zip beside it. -Update is a second
# one of the same version, which build.ps1 made from the same tree and a list of retired files with the one line
# bin\retired-test.txt. -Out gets the log of each run of the two, 01-setup.log, 02-remove.log and so on, and lazymkv's
# own logs as they are before each removal, with that removal's number, and at the end.
# After a failure the script prints what is needed to understand it: the last log of Setup or the uninstaller, the
# program's files, the tasks, the programs that run, lazymkv's data folders with their owners, and the ends of lazymkv's
# logs. Then it fails.
#
# PowerShell 7 on Windows. Nothing here names a tool of the release: they come from tree.ps1's list.
# Usage: install-test.ps1 -Setup <exe> -Update <exe> -Part update|refused -Out <dir>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Setup,
    [Parameter(Mandatory = $true)][string]$Update,
    [Parameter(Mandatory = $true)][ValidateSet('update', 'refused')][string]$Part,
    [Parameter(Mandatory = $true)][string]$Out
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Get-ReleaseFiles.
. (Join-Path $PSScriptRoot '..\release\tree.ps1')

$app = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) 'lazymkv'
$ctl = Join-Path $app 'bin\lazymkvctl.exe'
$data = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'lazymkv'
$appData = "$data-app"
$settings = Join-Path $data 'settings.json'
$menuEntry = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'lazymkv.lnk'
$listEntry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\lazymkv_is1'
# The test's own files. The busy job names this folder.
$ci = 'C:\lazymkv-ci'
# The ID of the busy job.
$job = '0000000000000000000000000000c1c1-1'
# How many times Setup or the uninstaller ran, the log of the last time, and whether that is printed already.
$script:runs = 0
$script:log = ''
$script:shown = $true
$script:step = 0
# Whether the step that runs is one that can't be tried here.
$script:leftOut = $false
$script:clock = [System.Diagnostics.Stopwatch]::StartNew()

# Begins a step: says how long the one before took, and what this one does.
function Write-Step([string]$Text) {
    Complete-Step
    $script:step++
    Write-Host "== $Part $($script:step): $Text"
}

function Complete-Step {
    if ($script:step -gt 0) {
        $end = "passed after $([int]$script:clock.Elapsed.TotalSeconds) s"
        if ($script:leftOut) { $end = 'left out' }
        Write-Host "== $Part $($script:step) $end"
    }
    $script:leftOut = $false
    $script:clock.Restart()
}

# Says that the step that runs is not tried, and why.
function Skip-Step([string]$Why) {
    $script:leftOut = $true
    Write-Host "  left out: $Why"
}

# Runs a program of ours without a window, $Seconds at most: its exit code and what it wrote. $In is what it reads from
# its standard input, and is never printed.
function Invoke-Program([string]$File, [string]$Arguments, [int]$Seconds, [string]$In = '') {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $File
    $info.Arguments = $Arguments
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = New-Object System.Text.UTF8Encoding -ArgumentList $false
    $info.StandardErrorEncoding = New-Object System.Text.UTF8Encoding -ArgumentList $false
    if ($In -ne '') {
        $info.RedirectStandardInput = $true
        $info.StandardInputEncoding = New-Object System.Text.UTF8Encoding -ArgumentList $false
    }
    $process = [System.Diagnostics.Process]::Start($info)
    $stderr = $process.StandardError.ReadToEndAsync()
    $stdout = $process.StandardOutput.ReadToEndAsync()
    if ($In -ne '') {
        $process.StandardInput.Write($In)
        $process.StandardInput.Close()
    }
    if (-not $process.WaitForExit($Seconds * 1000)) {
        $process.Kill($true)
        throw "$File $Arguments did not end within $Seconds s"
    }
    # Result waits until the stream was read to its end.
    return [pscustomobject]@{ Code = $process.ExitCode; Out = $stdout.Result; Err = $stderr.Result }
}

# Runs lazymkvctl, the installed one when no other is named, and gives what it wrote. Another exit code than $Code is a
# failure.
function Invoke-Ctl([string]$Arguments, [int]$Code = 0, [string]$Program = $ctl, [string]$In = '') {
    $ran = Invoke-Program $Program $Arguments 300 $In
    # The others say one sentence. These print pages.
    if ($Arguments -notin @('status', 'selftest', 'settings get')) {
        Write-Host "  lazymkvctl $Arguments ended with $($ran.Code): $($ran.Out.Trim()) $($ran.Err.Trim())"
    }
    if ($ran.Code -ne $Code) {
        throw "lazymkvctl $Arguments ended with $($ran.Code), not ${Code}: $($ran.Out.Trim()) $($ran.Err.Trim())"
    }
    return $ran.Out
}

function Invoke-Schtasks([string[]]$Arguments) {
    & schtasks.exe $Arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "schtasks.exe $($Arguments -join ' ') ended with $LASTEXITCODE" }
}

# Makes Administrators the owner of $Path and of all below it. The engine refuses a data folder with a file of another
# owner.
function Set-Owner([string]$Path) {
    & icacls.exe $Path /setowner '*S-1-5-32-544' /T /C /Q | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "icacls.exe /setowner on $Path ended with $LASTEXITCODE" }
}

function Get-Sha256Of([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash
}

# Prints the log of the last run of Setup or the uninstaller, once.
function Write-LastLog {
    if ($script:shown) { return }
    $script:shown = $true
    Write-Host "--- $($script:log)"
    if (Test-Path -LiteralPath $script:log -PathType Leaf) {
        Get-Content -LiteralPath $script:log -Encoding UTF8 | Out-Host
    } else {
        Write-Host 'it was not written'
    }
}

# Runs Setup or the uninstaller, $Exe, silently and 10 minutes at most, with the switches $More after the usual ones,
# and gives its exit code. The name of its log has the number of the run and $Name.
function Invoke-Silent([string]$Exe, [string]$Name, [string[]]$More) {
    $script:runs++
    $script:log = Join-Path $Out ('{0:d2}-{1}.log' -f $script:runs, $Name)
    $script:shown = $false
    $switches = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$($script:log)`"") + $More
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $Exe
    $info.Arguments = $switches -join ' '
    # So it gets this script's environment, with the TEMP that a step may have set.
    $info.UseShellExecute = $false
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $process = [System.Diagnostics.Process]::Start($info)
    if (-not $process.WaitForExit(600000)) {
        $process.Kill($true)
        Write-LastLog
        throw "$Exe $($info.Arguments) did not end within 10 minutes"
    }
    Write-Host "  $Exe $($info.Arguments) ended with $($process.ExitCode) after $([int]$clock.Elapsed.TotalSeconds) s"
    return $process.ExitCode
}

# The log of the last run, which ended with $Ended. Another code than $Code is a failure, for which the log is printed.
function Get-LastLog([int]$Ended, [int]$Code) {
    if ($Ended -ne $Code) {
        Write-LastLog
        throw "the run of $(Split-Path -Leaf $script:log) ended with the code $Ended, not $Code"
    }
    if (-not (Test-Path -LiteralPath $script:log -PathType Leaf)) { throw "$($script:log) was not written" }
    return [IO.File]::ReadAllText($script:log)
}

# Runs the Setup file $Exe with the switches $More, and gives its log. Another exit code than $Code is a failure.
function Invoke-Setup([string]$Exe, [int]$Code, [string[]]$More = @()) {
    $ended = Invoke-Silent $Exe 'setup' (@('/SP-') + $More)
    return Get-LastLog $ended $Code
}

# Runs the installed uninstaller with the switches $More, and gives its log. Another exit code than $Code is a failure.
# The uninstaller works in a copy of itself, _unins.tmp. After a removal that copy goes on when the code is there
# already: it deletes the last file and folders, writes the log, and until its end Setup would find lazymkv's removal
# open. So everything waits for it, 60 seconds at most.
function Invoke-Remove([int]$Code, [string[]]$More = @()) {
    Save-Logs ('{0:d2}-' -f ($script:runs + 1))
    $ended = Invoke-Silent (Join-Path $app 'unins000.exe') 'remove' $More
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while (@(Get-CimInstance -ClassName Win32_Process -Filter "Name = '_unins.tmp'").Count -ne 0) {
        if ($clock.Elapsed.TotalSeconds -ge 60) {
            Write-LastLog
            throw '_unins.tmp, the second half of the uninstaller, still runs 60 s after the first has ended'
        }
        Start-Sleep -Milliseconds 200
    }
    $text = Get-LastLog $ended $Code
    # What lazymkv's own programs said to it. A later step can fail over what one of them left.
    foreach ($line in $text.Split("`n")) {
        if ($line.Contains('It ended with the code ')) { Write-Host "  $($line.Trim())" }
    }
    return $text
}

# Fails when the log $Text does not have $Sentence, which must be on one line of it.
function Assert-Said([string]$Text, [string]$Sentence) {
    $name = Split-Path -Leaf $script:log
    if (-not $Text.Contains($Sentence)) { throw "$name does not have: $Sentence" }
    Write-Host "  $name has: $Sentence"
}

# When the engine that answers started, in Unix seconds. Fails when none answers.
function Get-EngineStart {
    $status = Invoke-Ctl 'status' | ConvertFrom-Json
    return [long]$status.engine.started_unix
}

# The engine that answers: its process number and its start. Its task runs a watcher, which starts the engine, and both
# are lazymkv-engine.exe; so the engine is the one whose parent has that name too.
function Get-Engine {
    $start = Get-EngineStart
    $all = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'lazymkv-engine.exe'")
    $numbers = @($all | ForEach-Object { $_.ProcessId })
    $engines = @($all | Where-Object { $numbers -contains $_.ParentProcessId })
    if ($engines.Count -ne 1) { throw "$($engines.Count) engines run below a watcher, not one" }
    return "process $($engines[0].ProcessId), started $start"
}

# The full names of all tasks in lazymkv's folder of Task Scheduler, and of the earlier task when it is there, sorted.
function Get-Tasks {
    $service = New-Object -ComObject Schedule.Service
    $service.Connect()
    $root = $service.GetFolder('\')
    # 1 also gives hidden ones.
    $tasks = @(foreach ($task in $root.GetTasks(1)) { if ($task.Name -eq 'lazymkv-engine') { $task.Path } })
    foreach ($folder in $root.GetFolders(0)) {
        if ($folder.Name -eq 'lazymkv') { $tasks += @(foreach ($task in $folder.GetTasks(1)) { $task.Path }) }
    }
    return $tasks | Sort-Object
}

function Assert-Tasks([string[]]$Wanted) {
    $there = @(Get-Tasks) -join ', '
    if ($there -ne ($Wanted -join ', ')) { throw "the tasks are '$there', not '$($Wanted -join ', ')'" }
    Write-Host "  the tasks: $there"
}

# lazymkv's folder must hold the release's files, the uninstaller's two, those of $Strange and nothing else.
function Assert-Files([string[]]$Strange = @()) {
    $wanted = @(Get-ReleaseFiles $libbluray) + @('unins000.dat', 'unins000.exe') + $Strange
    $there = @(Get-ChildItem -LiteralPath $app -Recurse -File -Force |
        ForEach-Object { $_.FullName.Substring($app.Length + 1) })
    $different = @(Compare-Object $wanted $there -CaseSensitive)
    foreach ($row in $different) { Write-Host "  $($row.SideIndicator) $($row.InputObject)" }
    if ($different.Count -ne 0) { throw "$app is not the release: <= is missing there, => is too many" }
    Write-Host "  $app has the $($there.Count) files that it should have"
}

# What Windows knows of an installed lazymkv: the entry in the Start menu, the two tasks, of which the engine's runs,
# and the entry in the list of apps.
function Assert-Entries {
    if (-not (Test-Path -LiteralPath $menuEntry -PathType Leaf)) { throw "the Start menu has no $menuEntry" }
    $target = (New-Object -ComObject WScript.Shell).CreateShortcut($menuEntry).TargetPath
    if ($target -ne (Join-Path $app 'bin\lazymkv.exe')) { throw "the Start menu's entry leads to '$target'" }
    Assert-Tasks @('\lazymkv\app', '\lazymkv\engine')
    $service = New-Object -ComObject Schedule.Service
    $service.Connect()
    $state = $service.GetFolder('\lazymkv').GetTask('engine').State
    # TASK_STATE_RUNNING
    if ($state -ne 4) { throw "the engine's task has the state $state, not 4, so it did not start what runs" }
    $listed = Get-ItemPropertyValue -LiteralPath $listEntry -Name DisplayVersion
    if ($listed -cne $version) { throw "Windows' list of apps has lazymkv $listed, not $version" }
}

# lazymkv is installed whole, and its engine runs because its task started it. $Strange as for Assert-Files.
function Assert-Installed([string[]]$Strange = @()) {
    Assert-Files $Strange
    Assert-Entries
    Write-Host "  $(Get-Engine)"

    $checks = @((Invoke-Ctl 'selftest' | ConvertFrom-Json).checks)
    $missed = @()
    $tools = @(Get-ReleaseFiles $libbluray | Where-Object { $_ -like 'resources\*.exe' } |
        ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) })
    $judged = 0
    foreach ($name in $tools + @('start_at_sign_in', 'makemkvcon')) {
        $rows = @($checks | Where-Object { $_.name -eq $name })
        # The release can still hold a tool that the engine does not ask for any more.
        if ($rows.Count -eq 0 -and $tools -contains $name) {
            Write-Host "  ${name}: the self-test has no row for it"
            continue
        }
        if ($rows.Count -ne 1) { throw "the self-test has $($rows.Count) rows of the name $name, not one" }
        $row = $rows[0]
        Write-Host "  ${name}: ok=$($row.ok) found=$($row.found) version=$($row.version) detail=$($row.detail)"
        # A runner has no MakeMKV.
        $good = $row.ok -eq ($name -ne 'makemkvcon')
        if ($tools -contains $name) {
            $judged++
            $good = $good -and $row.found -ceq 'resources'
        }
        if (-not $good) { $missed += $name }
    }
    if ($missed.Count -ne 0) { throw "the self-test's rows are not as after an installation: $($missed -join ', ')" }
    if ($judged -eq 0) { throw "the self-test has a row for none of the release's tools" }
}

# Each file of the program's folder, one line each, with its time and its content.
function Get-Snapshot {
    foreach ($file in @(Get-ChildItem -LiteralPath $app -Recurse -File -Force)) {
        "$($file.FullName) $($file.LastWriteTimeUtc.Ticks) $(Get-Sha256Of $file.FullName)"
    }
}

# Changes a setting, so that the settings have a file that differs from those of a new lazymkv.
function Set-Setting {
    $wish = Join-Path $ci 'settings.json'
    [IO.File]::WriteAllText($wish, '{"stall_timeout_s": 600}')
    [void](Invoke-Ctl "settings set $wish")
}

# Runs $Run, which must change nothing: the same engine answers after it, and each file of the program's folder and the
# settings are as they were.
function Assert-Unchanged([scriptblock]$Run) {
    $files = @(Get-Snapshot)
    $kept = Get-Sha256Of $settings
    # What $Run judges comes first, so this is no failure yet when no engine answers.
    $before = try { Get-Engine } catch { "no engine: $($_.Exception.Message)" }
    & $Run
    $after = Get-Engine
    if ($after -cne $before) { throw "another engine answers: $after, not $before" }
    $changed = @(Compare-Object $files @(Get-Snapshot))
    foreach ($row in $changed) { Write-Host "  $($row.SideIndicator) $($row.InputObject)" }
    if ($changed.Count -ne 0) { throw "files in $app changed: <= is how they were, => how they are" }
    if ((Get-Sha256Of $settings) -cne $kept) { throw "$settings changed" }
    Write-Host "  the same engine answers, $after, and the $($files.Count) files and the settings are as they were"
}

# Runs Setup, which must refuse with 7 and $Sentence and change nothing.
function Assert-Refused([string]$Sentence, [string[]]$More = @()) {
    Assert-Unchanged { Assert-Said (Invoke-Setup $Setup 7 $More) $Sentence }
}

# The same for the uninstaller, with 1. It gets /ALL, so that a refusal that deletes the user's data first is noticed.
function Assert-NotRemoved([string]$Sentence) {
    Assert-Unchanged { Assert-Said (Invoke-Remove 1 @('/ALL')) $Sentence }
    Assert-Entries
}

# What there is of lazymkv, one line each: each of $Folders with all that is in it, the two entries, the tasks with
# their folder, and the programs that run.
function Get-Left([string[]]$Folders) {
    foreach ($folder in $Folders) {
        if (Test-Path -LiteralPath $folder) {
            $folder
            Get-ChildItem -LiteralPath $folder -Recurse -Force | ForEach-Object { $_.FullName }
        }
    }
    foreach ($entry in @($menuEntry, $listEntry)) { if (Test-Path -LiteralPath $entry) { $entry } }
    foreach ($task in @(Get-Tasks)) { "the task $task" }
    $service = New-Object -ComObject Schedule.Service
    $service.Connect()
    foreach ($folder in $service.GetFolder('\').GetFolders(0)) {
        if ($folder.Name -eq 'lazymkv') { "the folder $($folder.Path) in Task Scheduler" }
    }
    foreach ($process in @(Get-CimInstance -ClassName Win32_Process -Filter "Name LIKE 'lazymkv%'")) {
        "the process $($process.ProcessId), $($process.Name)"
    }
}

# Fails when there is something of what Get-Left looks for.
function Assert-NothingLeft([string[]]$Folders) {
    $left = @(Get-Left $Folders)
    foreach ($thing in $left) { Write-Host "  still there: $thing" }
    if ($left.Count -ne 0) { throw "the removal left something in $($left.Count) places, first $($left[0])" }
    Write-Host "  no entry, task or program of lazymkv is left, and none of $($Folders -join ', ')"
}

# lazymkv is removed, with $All its data folder too.
function Assert-Removed([bool]$All) {
    $folders = @($app, $appData)
    if ($All) { $folders += $data }
    Assert-NothingLeft $folders
}

# $Folder must hold what $Wanted names, files and folders in the order of their names, and nothing else.
function Assert-Holds([string]$Folder, [string[]]$Wanted) {
    $there = @(Get-ChildItem -LiteralPath $Folder -Recurse -Force |
        ForEach-Object { $_.FullName.Substring($Folder.Length + 1) } | Sort-Object) -join ', '
    if ($there -ne ($Wanted -join ', ')) { throw "$Folder holds '$there', not '$($Wanted -join ', ')'" }
    Write-Host "  $Folder holds $there and nothing else"
}

# Windows must have $Count stored passwords whose names begin with $Prefix. Only names are listed, never a password.
function Assert-Stored([string]$Prefix, [int]$Count) {
    $lines = @(& cmdkey.exe /list)
    if ($LASTEXITCODE -ne 0) { throw "cmdkey.exe /list ended with $LASTEXITCODE" }
    $there = @($lines | Where-Object { $_.Contains("target=$Prefix") } | ForEach-Object { $_.Trim() })
    foreach ($line in $there) { Write-Host "  stored: $line" }
    if ($there.Count -ne $Count) { throw "Windows has $($there.Count) passwords named '$Prefix' and so on, not $Count" }
    Write-Host "  Windows has $Count passwords named '$Prefix' and so on"
}

# Makes the engine busy for 21 minutes (packaging/installer/busy-job): lays the prepared job down while no engine runs,
# starts the engine, and asks once whether it stops. It must say that it is at work.
function Start-BusyJob {
    $from = Join-Path $PSScriptRoot 'busy-job'
    $folder = Join-Path $data "jobs\$job"
    [void](Invoke-Ctl 'setup stop')
    # One of an earlier call, with its log.
    if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
    foreach ($made in @($folder, (Join-Path $ci 'library'))) { [void][IO.Directory]::CreateDirectory($made) }
    foreach ($name in @('state.json', 'settings.json')) {
        Copy-Item -LiteralPath (Join-Path $from $name) -Destination (Join-Path $folder $name)
    }
    Copy-Item -LiteralPath (Join-Path $from 'ffprobe.cmd') -Destination (Join-Path $ci 'ffprobe.cmd')
    $record = [IO.File]::ReadAllText((Join-Path $from 'state.json')) | ConvertFrom-Json
    foreach ($title in $record.titles) {
        $rip = Join-Path $ci "staging\$job\rip\$($title.key)"
        [void][IO.Directory]::CreateDirectory($rip)
        [IO.File]::WriteAllText((Join-Path $rip 'title.mkv'), '')
    }
    Set-Owner (Join-Path $data 'jobs')
    [void](Invoke-Ctl 'setup start')
    # The step's first run. The first title's comes a minute later.
    $line = 'run ffprobe-version.txt: '
    $jobLog = Join-Path $folder 'job.log'
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $text = ''
        if (Test-Path -LiteralPath $jobLog -PathType Leaf) { $text = [string](Get-Content -LiteralPath $jobLog -Raw) }
        if ($text.Contains($line)) { break }
        if ($clock.Elapsed.TotalSeconds -ge 90) { throw "the job did not begin within 90 s: no '$line' in $jobLog" }
        Start-Sleep -Milliseconds 500
    }
    [void](Invoke-Ctl 'setup stop' 3)
}

function Stop-BusyJob {
    [void](Invoke-Ctl "cancel $job")
    [void](Invoke-Ctl "discard $job --yes")
}

# The busy job's state, and the content of the file that gets a line at each change of it.
function Get-BusyJob {
    $status = Invoke-Ctl 'status' | ConvertFrom-Json
    $there = @($status.jobs | Where-Object { $_.id -ceq $job })
    if ($there.Count -ne 1) { throw "the engine has $($there.Count) jobs $job, not one" }
    $transitions = Join-Path $data "jobs\$job\transitions.jsonl"
    $content = 'none'
    if (Test-Path -LiteralPath $transitions -PathType Leaf) { $content = Get-Sha256Of $transitions }
    return "$($there[0].state.state), transitions $content"
}

# Runs $Run while the busy job runs, and fails when the job is not as it was.
function Assert-JobGoesOn([scriptblock]$Run) {
    $before = Get-BusyJob
    & $Run
    $after = Get-BusyJob
    if (-not $after.StartsWith('Inspecting, ') -or $after -cne $before) { throw "the job is $after. It was $before" }
    Write-Host "  the job is as it was: $after"
}

function Test-Update {
    $last = Join-Path $data 'last-version.txt'
    $backups = Join-Path $data 'backups'
    $gone = Join-Path $app 'bin\retired-test.txt'

    Write-Step "Setup beside a stranger's task, whose folder it needs"
    Invoke-Schtasks @('/Create', '/TN', 'lazymkv\theirs', '/TR', 'cmd.exe /c exit', '/SC', 'ONCE', '/ST', '23:59', '/F')
    # By these rights lazymkv tells its own folder from a stranger's. In its own the other task would not matter.
    $service = New-Object -ComObject Schedule.Service
    $service.Connect()
    # 7 is the owner, the group and the access list.
    Write-Host "  the folder's rights: $($service.GetFolder('\lazymkv').GetSecurityDescriptor(7))"
    $said = Invoke-Setup $Setup 100
    Assert-Said $said 'something else: theirs'
    Assert-Files
    Assert-Tasks @('\lazymkv\theirs')

    Write-Step "Setup after the stranger's task is gone"
    Invoke-Schtasks @('/Delete', '/TN', 'lazymkv\theirs', '/F')
    [void](Invoke-Setup $Setup 0)
    Assert-Installed

    Write-Step 'The same version again, over a setting that was changed'
    Set-Setting
    $kept = Get-Sha256Of $settings
    $before = Get-EngineStart
    [void](Invoke-Setup $Setup 0)
    if ((Get-Sha256Of $settings) -cne $kept) { throw "$settings changed" }
    $after = Get-EngineStart
    if ($after -eq $before) { throw "the engine that answers is the one from before Setup, started $before" }
    Write-Host "  the settings are the same, and the engine was started anew: $before, then $after"

    Write-Step 'Setup while a file of lazymkv is held open'
    $held = [IO.File]::Open((Join-Path $app 'licenses\SOURCES.txt'), 'Open', 'Read', 'None')
    try { $said = Invoke-Setup $Setup 5 } finally { $held.Dispose() }
    $unfinished = 'The update did not finish. Run this file again.'
    Assert-Said $said $unfinished
    # With a window the sentence is a box that waits for a click, so lazymkv has to run again before it.
    $start = $said.IndexOf('lazymkvctl.exe setup start', [StringComparison]::Ordinal)
    if ($start -lt 0 -or $start -gt $said.IndexOf($unfinished, [StringComparison]::Ordinal)) {
        throw "Setup did not start lazymkv before it said: $unfinished"
    }
    Write-Host '  lazymkv was started before that'
    Write-Host "  $(Get-Engine)"

    Write-Step 'An update whose engine does not start, since it cannot make its backup'
    [void](Invoke-Ctl 'setup stop')
    [IO.File]::WriteAllText($last, "0.0.9`n")
    # A file where the engine needs a folder.
    [IO.File]::WriteAllText($backups, '')
    [IO.File]::WriteAllText($gone, 'a file of an earlier release')
    foreach ($file in @($last, $backups, $gone)) { Set-Owner $file }
    $said = Invoke-Setup $Update 101
    Assert-Said $said 'could not be backed up'
    if (Test-Path -LiteralPath $gone) { throw "$gone, a retired file, is still there" }
    Assert-Files
    Assert-Tasks @('\lazymkv\app', '\lazymkv\engine')

    Write-Step 'The same update once the backup can be made'
    Remove-Item -LiteralPath $backups
    [void](Invoke-Setup $Update 0)
    Assert-Installed
    if ((Get-Sha256Of $settings) -cne $kept) { throw "$settings changed" }
    $made = @(Get-ChildItem -LiteralPath $backups -Force | ForEach-Object { $_.Name })
    if ($made.Count -ne 1 -or $made[0] -cnotlike '0.0.9-*.tar') {
        throw "$backups has '$($made -join ', ')', not one file 0.0.9-*.tar"
    }
    $noted = [IO.File]::ReadAllText($last).Trim()
    if ($noted -cne $version) { throw "$last has $noted, not $version" }
    Write-Host "  the settings are the same, the backup is $($made[0]), and the last version is $noted"

    Write-Step 'What was installed can be changed by no ordinary program'
    $unpacked = Join-Path $ci 'zip'
    Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
    $other = Join-Path $unpacked "lazymkv-$version\bin\lazymkvctl.exe"
    [void](Invoke-Ctl "setup check --installed $version" 0 $other)

    Write-Step 'The removal, which keeps the settings and the passwords'
    # Made up, and for shares that no setting names. The self-test would send a made-up key to TMDb.
    foreach ($share in @('films', 'shows')) {
        [void](Invoke-Ctl "secret set share:\\made-up-server\$share" -In "made-up-user`nmade-up-password")
    }
    & cmdkey.exe /generic:lazymkv-theirs /user:theirs /pass:made-up-password | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "cmdkey.exe /generic ended with $LASTEXITCODE" }
    Assert-Stored 'lazymkv:' 2
    [void](Invoke-Remove 0)
    Assert-Removed $false
    if ((Get-Sha256Of $settings) -cne $kept) { throw "$settings changed" }
    Write-Host '  the settings are the same'
    Assert-Stored 'lazymkv:' 2

    Write-Step 'Setup, which finds the settings again'
    [void](Invoke-Setup $Setup 0)
    Assert-Installed
    $seconds = (Invoke-Ctl 'settings get' | ConvertFrom-Json).stall_timeout_s
    if ($seconds -ne 600) { throw "the setting stall_timeout_s is '$seconds', not 600" }
    Write-Host "  the setting stall_timeout_s is $seconds"

    Write-Step "The removal with /ALL, beside a stranger's files and password"
    $theirs = @((Join-Path $app 'bin\theirs.txt'), (Join-Path $data 'theirs.txt'))
    foreach ($file in $theirs) { [IO.File]::WriteAllText($file, 'a file of somebody else') }
    Set-Owner $theirs[1]
    [void](Invoke-Remove 0 @('/ALL'))
    Assert-NothingLeft @($appData)
    Assert-Holds $app @('bin', 'bin\theirs.txt')
    Assert-Holds $data @('theirs.txt')
    Assert-Stored 'lazymkv:' 0
    # So the list is one that was read, and not empty for another reason.
    Assert-Stored 'lazymkv-theirs' 1

    Write-Step "Setup, which leaves the stranger's files alone"
    [void](Invoke-Setup $Setup 0)
    Assert-Installed @('bin\theirs.txt')
    foreach ($file in $theirs) { if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "$file is gone" } }

    Write-Step 'The removal with /ALL leaves nothing'
    foreach ($file in $theirs) { Remove-Item -LiteralPath $file }
    [void](Invoke-Remove 0 @('/ALL'))
    Assert-Removed $true
}

function Test-Refused {
    Write-Step 'Setup, and a setting that is changed'
    [void](Invoke-Setup $Setup 0)
    Set-Setting

    Write-Step 'Setup with another folder'
    $elsewhere = Join-Path $ci 'elsewhere'
    Assert-Refused "lazymkv can only be installed in $app." @("/DIR=$elsewhere")
    if (Test-Path -LiteralPath $elsewhere) { throw "Setup made $elsewhere" }

    Write-Step 'Setup beside an earlier task whose engine has a data folder of its own'
    $command = Join-Path $ci "lazymkv-engine.exe --data $(Join-Path $ci 'data')"
    Invoke-Schtasks @('/Create', '/TN', 'lazymkv-engine', '/TR', $command, '/SC', 'ONCE', '/ST', '23:59', '/F')
    Assert-Refused 'This PC starts lazymkv with a data folder of its own.'
    Invoke-Schtasks @('/Delete', '/TN', 'lazymkv-engine', '/F')

    Write-Step 'Setup after a newer version was here'
    if ($version -ceq '0.0.0') {
        Skip-Step 'a build with the version 0.0.0 refuses no version (TS-R18)'
    } else {
        $last = Join-Path $data 'last-version.txt'
        $noted = [IO.File]::ReadAllText($last)
        [IO.File]::WriteAllText($last, "99.0.0`n")
        Set-Owner $last
        Assert-Refused 'lazymkv 99.0.0 was here before.'
        [IO.File]::WriteAllText($last, $noted)
    }

    $busy = 'lazymkv is working on a disc.'
    Write-Step 'Setup while the engine works on a disc'
    Start-BusyJob
    Assert-JobGoesOn { Assert-Refused $busy }

    Write-Step 'The same with a space and a letter outside ASCII in the name of the temporary folder'
    $odd = Join-Path $ci "J$([char]0xFC)rgen und Anna"
    [void][IO.Directory]::CreateDirectory($odd)
    $usual = @($env:TMP, $env:TEMP)
    try {
        $env:TMP = $odd
        $env:TEMP = $odd
        Assert-JobGoesOn { Assert-Refused $busy }
    } finally {
        $env:TMP = $usual[0]
        $env:TEMP = $usual[1]
    }
    # Setup writes where it made its own temporary folder, so this step has tried what it is for.
    Assert-Said ([IO.File]::ReadAllText($script:log)) "temporary directory: $odd\"

    Write-Step 'The removal while the engine works on a disc'
    Assert-JobGoesOn { Assert-NotRemoved $busy }

    Write-Step 'The removal without lazymkvctl.exe'
    Stop-BusyJob
    # From here on the functions ask the engine with this copy: they see this $ctl before the script's.
    $installed = $ctl
    $ctl = Join-Path $ci 'lazymkvctl.exe'
    Copy-Item -LiteralPath $installed -Destination $ctl
    Remove-Item -LiteralPath $installed
    Assert-NotRemoved 'A part of lazymkv is missing'

    Write-Step 'Setup repairs it, and the removal with /ALL leaves nothing'
    [void](Invoke-Setup $Setup 0)
    Assert-Files
    [void](Invoke-Remove 0 @('/ALL'))
    Assert-Removed $true
}

# What a reader needs to understand a failure from the job's log alone. No look that fails hides another.
function Write-State {
    Write-LastLog
    $looks = [ordered]@{
        "the files in $app" = {
            Get-ChildItem -LiteralPath $app -Recurse -File -Force | ForEach-Object {
                "$($_.FullName.Substring($app.Length + 1)) $($_.Length) $($_.LastWriteTimeUtc.ToString('s'))"
            }
        }
        'the tasks' = {
            foreach ($task in @(Get-Tasks)) { & schtasks.exe /Query /TN $task /V /FO LIST 2>&1 }
        }
        'the programs of lazymkv that run' = {
            $names = "Name LIKE 'lazymkv%' OR Name = '_unins.tmp'"
            Get-CimInstance -ClassName Win32_Process -Filter $names | ForEach-Object {
                "$($_.ProcessId), parent $($_.ParentProcessId), session $($_.SessionId): $($_.CommandLine)"
            }
        }
        "the files in $data, $appData and $ci" = {
            foreach ($folder in @($data, $appData, $ci)) {
                if (-not (Test-Path -LiteralPath $folder)) { "$folder is not there"; continue }
                Get-ChildItem -LiteralPath $folder -Recurse -Force | ForEach-Object {
                    "$($_.FullName) $($_.Length) $((Get-Acl -LiteralPath $_.FullName).Owner)"
                }
            }
        }
    }
    foreach ($file in Get-Logs) {
        $path = $file
        $looks["the end of $path"] = { Get-Content -LiteralPath $path -Tail 80 -Encoding UTF8 }.GetNewClosure()
    }
    foreach ($look in $looks.GetEnumerator()) {
        Write-Host "--- $($look.Key)"
        try { & $look.Value | Out-Host } catch { Write-Host "could not be read: $($_.Exception.Message)" }
    }
}

# The logs of lazymkv that are there.
function Get-Logs {
    $files = @((Join-Path $data 'engine.log'), (Join-Path $data 'start-refused.json'), (Join-Path $appData 'app.log'),
        (Join-Path $data "jobs\$job\job.log"))
    return @($files | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })
}

# Copies them to $Out, with $Before in front of each name. One that can't be copied is told and does not end the test.
function Save-Logs([string]$Before = '') {
    foreach ($file in Get-Logs) {
        $to = Join-Path $Out ($Before + (Split-Path -Leaf $file))
        Copy-Item -LiteralPath $file -Destination $to -ErrorAction Continue
    }
}

if ($env:GITHUB_ACTIONS -ne 'true') { throw 'this test changes the PC for good, so it runs on a hosted runner alone' }
foreach ($folder in @($app, $data, $ci)) {
    if (Test-Path -LiteralPath $folder) { throw "$folder is there already: this test needs a PC without lazymkv" }
}
$Setup = (Resolve-Path -LiteralPath $Setup).ProviderPath
$Update = (Resolve-Path -LiteralPath $Update).ProviderPath
$Out = (New-Item -ItemType Directory -Force -Path $Out).FullName
[void][IO.Directory]::CreateDirectory($ci)
$name = [IO.Path]::GetFileName($Setup)
if ($name -cnotmatch '\Alazymkv-(.+)-setup\.exe\z') { throw "$name is not the name of a Setup file of lazymkv" }
$version = $Matches[1]
if ([IO.Path]::GetFileName($Update) -cne $name) { throw "-Update is $Update, not another $name" }
$zip = Join-Path (Split-Path -Parent $Setup) "lazymkv-$version-windows-x64.zip"
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) { throw "$zip is not there" }
$manifest = [IO.File]::ReadAllText((Join-Path $PSScriptRoot '..\tools.json')) | ConvertFrom-Json
$libbluray = [string]$manifest.menu_runtime.libbluray.version
Write-Host "the part $Part with lazymkv $version"

$whole = [System.Diagnostics.Stopwatch]::StartNew()
try {
    switch ($Part) {
        'update' { Test-Update }
        'refused' { Test-Refused }
        default { throw "no part is called $Part" }
    }
    Complete-Step
    Write-Host "== the part $Part passed after $([int]$whole.Elapsed.TotalSeconds) s"
} catch {
    Write-Host "== $Part $($script:step) failed: $($_.Exception.Message)"
    Write-State
    throw
} finally {
    Save-Logs
}
