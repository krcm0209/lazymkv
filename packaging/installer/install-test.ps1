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
#   window    Setup and the uninstaller with their windows. The test reads them as a screen reader does, presses their
#             buttons as a click does and with the keyboard, and takes a picture of each page and box. First Setup
#             installs lazymkv on a PC without it, after "Cancel" and then "No". Then Setup runs while the engine works
#             on a disc: "Not now" and "Wait" in the box that asks, and "Not now" while Setup waits. In that wait a
#             second Setup and the uninstaller must refuse, a key that is pressed by mistake must do nothing, the window
#             is asked to close, the program behind it is ended from outside, and the disc's step ends, once alone and
#             once in the moment of "Not now". Until it ends the same engine must work on, and nothing may be changed.
#             Then the uninstaller runs, also while the engine works on a disc: its two questions, "Not now" in its box
#             and in its wait, which remove nothing, and "Stop now", which removes all but the settings and what else is
#             in the data folder. In its wait Setup must refuse, and that wait is longer than the 30 s after which the
#             script gives up a program that never began. All of it runs with an odd name of the temporary folder.
#
# It changes the PC for good: it installs lazymkv, writes into its data folder, makes tasks in Task Scheduler and stores
# made-up passwords, and a part that fails leaves all that behind. So it runs on a hosted runner of GitHub alone, with
# administrator rights, and refuses a PC on which lazymkv is or was.
#
# -Setup is the release's Setup file, lazymkv-<version>-setup.exe, with the release's zip beside it. -Update is a second
# one of the same version, which build.ps1 made from the same tree and a list of retired files with the one line
# bin\retired-test.txt. -Out gets the log of each run of the two, 01-setup.log, 02-remove.log and so on, pictures of the
# screen with the number of the run, and lazymkv's own logs as they are before each removal, with that removal's number,
# and at the end.
# After a failure the script prints what is needed to understand it: the last log of Setup or the uninstaller, all
# windows on the screen with their texts, the program's files, the tasks, the programs that run, lazymkv's data folders
# with their owners, and the ends of lazymkv's logs. It takes a picture of the screen, NN-failure.png, and fails.
#
# PowerShell 7 on Windows, for the part window with a desktop, which a hosted runner has. Nothing here names a tool of
# the release: they come from tree.ps1's list.
# Usage: install-test.ps1 -Setup <exe> -Update <exe> -Part update|refused|window -Out <dir>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Setup,
    [Parameter(Mandatory = $true)][string]$Update,
    [Parameter(Mandatory = $true)][ValidateSet('update', 'refused', 'window')][string]$Part,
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
$engineLog = Join-Path $data 'engine.log'
$menuEntry = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'lazymkv.lnk'
$listEntry = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\lazymkv_is1'
# The test's own files. The busy job names this folder.
$ci = 'C:\lazymkv-ci'
# A temporary folder with a space and a letter outside ASCII in its name.
$oddTemp = Join-Path $ci "J$([char]0xFC)rgen und Anna"
# The ID of the busy job.
$job = '0000000000000000000000000000c1c1-1'
# What Setup's windows say: the first page, the box after "Cancel" on it, the box while lazymkv works on a disc, the
# window that waits for it, the page after "Not now", and the last page.
$firstPage = "lazymkv will be installed for $([Environment]::UserName) on this PC. It starts by itself when you sign " +
    'in. It also needs MakeMKV, a program of another maker. lazymkv shows you how to get it.'
$exitSetup = 'Nothing has been changed. You can run Setup again at any time.'
$question = 'lazymkv is working on a disc. It can finish the step it is at, and the update follows by itself. ' +
    'That can take an hour or more. Nothing is lost.'
$waiting = 'lazymkv is finishing its current step. Then the update goes on by itself. You can use this PC meanwhile.'
$nothing = 'Nothing was changed, and lazymkv goes on with the disc. Run this file again at any time.'
$lastPage = 'lazymkv is installed. You''ll find it in the Start menu and as an icon beside the clock.'
# What the uninstaller's windows say: the question of Inno Setup, the two sentences of ours about the settings, the box
# while lazymkv works on a disc, the window that waits for it, the one after "Stop now", the box after "Not now", and
# the last box, which is Inno Setup's too.
$removeIt = 'Remove lazymkv from this PC?'
$settingsToo = "Also delete your settings, lazymkv's list of discs, and the stored passwords?"
$moviesStay = 'Your movies and shows stay where they are in any case, and so do unfinished rips.'
$removalQuestion = 'lazymkv is working on a disc. It can finish the step it is at, and the removal follows by ' +
    'itself. That can take an hour or more. Nothing is lost.'
$removalWaits = 'lazymkv is finishing its current step. Then the removal goes on by itself. ' +
    'You can use this PC meanwhile.'
$givesUp = 'lazymkv gives up the disc and stops. This can take some minutes.'
$nothingRemoved = 'Nothing was removed, and lazymkv goes on with the disc.'
$removed = 'lazymkv was successfully removed from your computer.'
# What Setup says while it or the uninstaller is open already, and what the uninstaller says then, from the script's
# [Messages].
$alreadyOpen = "lazymkv's Setup or its removal is open already. Finish that first, then click OK."
$removalRefused = "lazymkv's Setup or its removal is open already. Finish that first."
# What engine.log says when nobody waits any more for the end of the disc's step.
$takenBack = 'the stop was taken back'
# The keys that the test presses, with Windows' numbers for them.
$keyNumbers = @{ Tab = 0x09; Enter = 0x0D; Alt = 0x12; Esc = 0x1B; Space = 0x20; N = 0x4E }
# How many times Setup or the uninstaller ran, the log of the last time, and whether that is printed already.
$script:runs = 0
$script:log = ''
$script:shown = $true
# Setup or the uninstaller while it is open with a window: its process, its log and the number of that run.
$script:open = $null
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

# Starts Setup or the uninstaller, $Exe, with a log and the switches $Switches, and gives its process. The name of the
# log has the number of the run and $Name.
function Start-Logged([string]$Exe, [string]$Name, [string[]]$Switches = @()) {
    $script:runs++
    $script:log = Join-Path $Out ('{0:d2}-{1}.log' -f $script:runs, $Name)
    $script:shown = $false
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $Exe
    $info.Arguments = (@("/LOG=`"$($script:log)`"") + $Switches) -join ' '
    # So it gets this script's environment, with the TEMP that a step may have set.
    $info.UseShellExecute = $false
    return [System.Diagnostics.Process]::Start($info)
}

# Runs Setup or the uninstaller, $Exe, silently and 10 minutes at most, with the switches $More after the usual ones,
# and gives its exit code. $Name as for Start-Logged.
function Invoke-Silent([string]$Exe, [string]$Name, [string[]]$More) {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    $process = Start-Logged $Exe $Name (@('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') + $More)
    $ran = "$Exe $($process.StartInfo.Arguments)"
    if (-not $process.WaitForExit(600000)) {
        $process.Kill($true)
        Write-LastLog
        throw "$ran did not end within 10 minutes"
    }
    Write-Host "  $ran ended with $($process.ExitCode) after $([int]$clock.Elapsed.TotalSeconds) s"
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

# The uninstaller works in a copy of itself, _unins.tmp. After a removal that copy goes on when the code is there
# already: it deletes the last file and folders, writes the log, and until its end Setup would find lazymkv's removal
# open. So everything waits for it, 60 seconds at most.
function Wait-Remover {
    $clock = [System.Diagnostics.Stopwatch]::StartNew()
    while (@(Get-CimInstance -ClassName Win32_Process -Filter "Name = '_unins.tmp'").Count -ne 0) {
        if ($clock.Elapsed.TotalSeconds -ge 60) {
            Write-LastLog
            throw '_unins.tmp, the second half of the uninstaller, still runs 60 s after the first has ended'
        }
        Start-Sleep -Milliseconds 200
    }
}

# Runs the installed uninstaller with the switches $More, and gives its log. Another exit code than $Code is a failure.
function Invoke-Remove([int]$Code, [string[]]$More = @()) {
    Save-Logs ('{0:d2}-' -f ($script:runs + 1))
    $ended = Invoke-Silent (Join-Path $app 'unins000.exe') 'remove' $More
    Wait-Remover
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

# Every program of the part gets $oddTemp as its temporary folder from here on.
function Set-OddTemp {
    [void][IO.Directory]::CreateDirectory($oddTemp)
    $env:TMP = $oddTemp
    $env:TEMP = $oddTemp
}

# Loads what the functions for windows need, once.
function Initialize-Windows {
    if ($null -ne ('InstallTest.User32' -as [type])) { return }
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
    Add-Type -Namespace InstallTest -Name User32 -MemberDefinition @'
public delegate bool Each(IntPtr window, IntPtr extra);

[DllImport("user32.dll")]
public static extern bool EnumWindows(Each what, IntPtr extra);
[DllImport("user32.dll")]
public static extern bool EnumChildWindows(IntPtr parent, Each what, IntPtr extra);
[DllImport("user32.dll")]
public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")]
public static extern bool IsWindowEnabled(IntPtr window);
[DllImport("user32.dll")]
public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll")]
public static extern IntPtr GetAncestor(IntPtr window, uint which);
[DllImport("user32.dll")]
public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")]
public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")]
public static extern uint SendInput(uint count, Input[] inputs, int size);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, uint message, IntPtr first, IntPtr second);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int GetClassNameW(IntPtr window, System.Text.StringBuilder name, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeoutW(
    IntPtr window, uint message, IntPtr size, System.Text.StringBuilder text, uint how, uint limit, out IntPtr answer);

// What SendInput takes: something that the mouse does with Kind 0, and with Kind 1 a key.
public struct MouseInput { public int X, Y; public uint Data, Flags, Time; public UIntPtr Extra; }
public struct KeyInput { public ushort Key, Scan; public uint Flags, Time; public UIntPtr Extra; }
[StructLayout(LayoutKind.Explicit)]
public struct Either { [FieldOffset(0)] public MouseInput Mouse; [FieldOffset(0)] public KeyInput Key; }
public struct Input { public uint Kind; public Either What; }

// The windows of all programs that are on the screen, without the parts in them.
public static IntPtr[] SeenWindows() {
    var windows = new System.Collections.Generic.List<IntPtr>();
    EnumWindows((window, extra) => {
        if (IsWindowVisible(window)) { windows.Add(window); }
        return true;
    }, IntPtr.Zero);
    return windows.ToArray();
}

// The parts of a window that are windows themselves and are seen, also those in other parts.
public static IntPtr[] PartsOf(IntPtr window) {
    var parts = new System.Collections.Generic.List<IntPtr>();
    EnumChildWindows(window, (part, extra) => {
        if (IsWindowVisible(part)) { parts.Add(part); }
        return true;
    }, IntPtr.Zero);
    return parts.ToArray();
}

public static int ProcessOf(IntPtr window) {
    uint process;
    GetWindowThreadProcessId(window, out process);
    return (int)process;
}

public static string ClassOf(IntPtr window) {
    var name = new System.Text.StringBuilder(256);
    GetClassNameW(window, name, name.Capacity);
    return name.ToString();
}

// The text of a window or of a part (WM_GETTEXT), or null when it does not answer within 2 s or is gone.
public static string TextOf(IntPtr window) {
    var text = new System.Text.StringBuilder(4096);
    IntPtr length;
    IntPtr size = (IntPtr)text.Capacity;
    IntPtr done = SendMessageTimeoutW(window, 0x0D, size, text, 2, 2000, out length); // SMTO_ABORTIFHUNG
    return done == IntPtr.Zero ? null : text.ToString();
}

// Brings a window to the front, and says whether it is there now. Windows lets only a few programs do that. The one
// from which the last input came is among them, so this one first moves the mouse by nothing.
public static bool ToFront(IntPtr window) {
    if (GetForegroundWindow() == window) { return true; }
    SendInput(1, new Input[1], Marshal.SizeOf(typeof(Input)));
    SetForegroundWindow(window);
    return GetForegroundWindow() == window;
}

// Presses a button as a click does (BM_CLICK), and does not wait until its program has dealt with it. The button's
// window comes to the front before, since the press can be lost in one that is not active. False when it is gone.
public static bool Press(IntPtr button) {
    ToFront(GetAncestor(button, 2)); // GA_ROOT
    return PostMessageW(button, 0xF5, IntPtr.Zero, IntPtr.Zero);
}

// Presses keys as a keyboard does, and then lets go of them in the other order. They go to whatever window is in front,
// so none is pressed when that is not this one: -1 then. Otherwise it is how many of these inputs Windows took, two for
// each key.
public static int PressKeys(IntPtr window, ushort[] keys) {
    var inputs = new Input[2 * keys.Length];
    for (int at = 0; at < keys.Length; at++) {
        int back = inputs.Length - 1 - at;
        inputs[at].Kind = 1;
        inputs[at].What.Key.Key = keys[at];
        inputs[back].Kind = 1;
        inputs[back].What.Key.Key = keys[at];
        inputs[back].What.Key.Flags = 2; // KEYEVENTF_KEYUP
    }
    if (GetForegroundWindow() != window) { return -1; }
    return (int)SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(Input)));
}

// Asks this one window to close, as Windows does after Alt+F4 (WM_SYSCOMMAND with SC_CLOSE), and does not wait until
// its program has dealt with it. The keys themselves would close another window that came to the front. False when this
// one is gone.
public static bool AskToClose(IntPtr window) {
    return PostMessageW(window, 0x112, (IntPtr)0xF060, IntPtr.Zero);
}
'@
}

# Asks $Is again and again until it says yes, for up to $Seconds. Where it throws, that is the reason for a no.
function Wait-Until([string]$What, [scriptblock]$Is, [int]$Seconds = 60) {
    $waited = [System.Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $why = ''
        try { if (& $Is) { return } } catch { $why = ": $($_.Exception.Message)" }
        if ($waited.Elapsed.TotalSeconds -ge $Seconds) { throw "$What did not come within $Seconds s$why" }
        Start-Sleep -Milliseconds 200
    }
}

# Setup's file and the uninstaller do their work in a second program, a .tmp file, which has the windows and runs the
# script. This is its process number, or nothing when it does not run.
function Get-InnerProgram {
    $filter = "ParentProcessId = $($script:open.Process.Id) AND Name LIKE '%.tmp'"
    foreach ($process in @(Get-CimInstance -ClassName Win32_Process -Filter $filter)) { [int]$process.ProcessId }
}

# The windows of the open program that can be used now. Behind a box that waits for an answer the others can't.
function Get-OpenWindows {
    if ($null -eq $script:open) { throw 'neither Setup nor the uninstaller is open' }
    $numbers = @($script:open.Process.Id) + @(Get-InnerProgram)
    foreach ($window in [InstallTest.User32]::SeenWindows()) {
        if ($numbers -notcontains [InstallTest.User32]::ProcessOf($window)) { continue }
        if ([InstallTest.User32]::IsWindowEnabled($window)) { $window }
    }
}

function Get-Text([IntPtr]$Window) {
    $text = [InstallTest.User32]::TextOf($Window)
    if ($null -eq $text) { throw "a window of the kind $([InstallTest.User32]::ClassOf($Window)) does not answer" }
    return $text
}

# The name of a window or of a part that is one, as UI Automation has it. A screen reader reads that out. The name of a
# text is the text itself.
function Get-Name([IntPtr]$Window) {
    return [string][Windows.Automation.AutomationElement]::FromHandle($Window).Current.Name
}

# What a box of Windows' own draws itself, as UI Automation has it: its texts are no windows. Nothing for any other
# window. In Setup's own every text is one.
function Get-Drawn([IntPtr]$Window) {
    if ([InstallTest.User32]::ClassOf($Window) -cne '#32770') { return }
    $box = [Windows.Automation.AutomationElement]::FromHandle($Window)
    $all = [Windows.Automation.Condition]::TrueCondition
    return @($box.FindAll([Windows.Automation.TreeScope]::Descendants, $all))
}

# Each text in the windows of the open program that can be used now, as a screen reader gets it.
function Read-Window {
    foreach ($window in Get-OpenWindows) {
        foreach ($part in @($window) + [InstallTest.User32]::PartsOf($window)) {
            $text = Get-Name $part
            if ($text) { $text }
        }
        foreach ($element in Get-Drawn $window) {
            $text = $element.Current.Name
            if ($text) { $text }
        }
    }
}

# The buttons of the open program that can be pressed now, by their names.
function Get-Buttons {
    $buttons = @{}
    foreach ($window in Get-OpenWindows) {
        foreach ($part in [InstallTest.User32]::PartsOf($window)) {
            if ([InstallTest.User32]::ClassOf($part) -notmatch 'button\z') { continue }
            # & stands before the letter that is underlined.
            if ([InstallTest.User32]::IsWindowEnabled($part)) { $buttons[(Get-Text $part).Replace('&', '')] = $part }
        }
        foreach ($element in Get-Drawn $window) {
            $name = [string]$element.Current.Name
            $button = $element.Current.ControlType -eq [Windows.Automation.ControlType]::Button
            if ($button -and $element.Current.IsEnabled -and -not $buttons.ContainsKey($name)) {
                $buttons[$name] = $element
            }
        }
    }
    return $buttons
}

# Presses what Get-Buttons gave. False when it is gone.
function Invoke-Press($Button) {
    if ($null -eq $Button) { return $false }
    if ($Button -is [IntPtr]) { return [InstallTest.User32]::Press($Button) }
    $Button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    return $true
}

# Starts Setup or the uninstaller, $Exe, with its window, and waits for that 60 seconds at most, as the other functions
# for windows do. Push-Keys can take 120, since it waits for the focus within a wait of its own. A failure ends in
# Write-State, which prints the windows and takes a picture.
function Start-Window([string]$Exe) {
    $name = 'setup'
    if ((Split-Path -Leaf $Exe) -like 'unins*') { $name = 'remove' }
    $process = Start-Logged $Exe $name
    $script:open = @{ Process = $process; Log = $script:log; Number = $script:runs }
    Write-Host "  $Exe $($process.StartInfo.Arguments) is open as process $($process.Id)"
    Wait-Until "a window of $Exe" { @(Get-OpenWindows).Count -ne 0 }
}

# Waits until the open program shows $Text.
function Wait-Window([string]$Text) {
    Wait-Until "a window with the text '$Text'" {
        $there = @(Read-Window)
        if (@($there | Where-Object { $_.Contains($Text) }).Count -eq 0) { throw "it shows '$($there -join "', '")'" }
        $true
    }
    Write-Host "  a window says: $Text"
}

# Waits until each button of $Wanted can be pressed, and gives all buttons as that look found them. Another look could
# fail, or miss one, while the window changes.
function Wait-Buttons([string[]]$Wanted) {
    $found = @{ Buttons = $null }
    Wait-Until "the buttons '$($Wanted -join "' and '")'" {
        $there = Get-Buttons
        $found.Buttons = $there
        if (@($Wanted | Where-Object { -not $there.ContainsKey($_) }).Count -ne 0) {
            throw "it has the buttons '$(@($there.Keys) -join "', '")'"
        }
        $true
    }
    if ($Wanted.Count -ne 0) { Write-Host "  it has the buttons: $($Wanted -join ', ')" }
    return $found.Buttons
}

# Fails when a window of the open program has a button $Name, also one that is turned off: Get-Buttons leaves that out.
function Assert-NoButton([string]$Name) {
    if (@(Read-Window | Where-Object { $_.Replace('&', '') -ceq $Name }).Count -ne 0) {
        throw "the window has a button '$Name'"
    }
}

function Push-Button([string]$Name) {
    $button = (Wait-Buttons @($Name))[$Name]
    if (-not (Invoke-Press $button)) { throw "the button $Name was gone before it was pressed" }
    Write-Host "  pressed: $Name"
}

# The part of any window that the keys go to now, as a screen reader gets it: its name, and a line about it.
function Get-Focus {
    $part = [Windows.Automation.AutomationElement]::FocusedElement.Current
    # & stands before the letter that is underlined.
    $name = ([string]$part.Name).Replace('&', '')
    return @{ Name = $name; Line = "'$name' ($($part.ControlType.ProgrammaticName), $($part.ClassName))" }
}

# Brings the window of the open program that can be used now to the front, and gives it. The one of the class
# TApplication is seen too, but has no size and nothing in it.
function Get-FrontWindow {
    $windows = @(Get-OpenWindows | Where-Object { [InstallTest.User32]::ClassOf($_) -cne 'TApplication' })
    if ($windows.Count -ne 1) { throw "$($windows.Count) windows can be used, not one" }
    if (-not [InstallTest.User32]::ToFront($windows[0])) { throw 'its window did not come to the front' }
    return $windows[0]
}

# Waits until the window of the open program is in front and its part $Name has the focus, and gives that window. A
# button can have a second line, which may be in its name too.
function Wait-Focus([string]$Name) {
    $found = @{ Window = [IntPtr]::Zero }
    Wait-Until "the focus on '$Name'" {
        $found.Window = Get-FrontWindow
        $there = Get-Focus
        if ($there.Name -cnotmatch "\A$([regex]::Escape($Name))(\s|\z)") { throw "it is on $($there.Line)" }
        $true
    }
    return $found.Window
}

# Presses the keys $Held together on the keyboard, once the part $On of the open program has the focus. When another
# window comes to the front in the last moment, none is pressed, and it waits for the focus again. It fails when Windows
# took only some of them.
function Push-Keys([string[]]$Held, [string]$On) {
    $numbers = [uint16[]]@($Held | ForEach-Object { $keyNumbers[$_] })
    $sent = @{ Taken = 0 }
    Wait-Until "the moment to press $($Held -join '+')" {
        $window = Wait-Focus $On
        $sent.Taken = [InstallTest.User32]::PressKeys($window, $numbers)
        if ($sent.Taken -lt 0) { throw 'another window came to the front before the press' }
        $true
    }
    if ($sent.Taken -ne 2 * $numbers.Count) {
        throw "Windows took only $($sent.Taken) of the $(2 * $numbers.Count) inputs of $($Held -join '+')"
    }
    Write-Host "  on the keyboard: $($Held -join '+'), with the focus on '$On'"
}

# Says of a page or a box what has the focus as it comes and what a screen reader gets of the whole, and takes a
# picture. This is for a reader of the log. What it must be is asked elsewhere, so a look that fails is only told.
function Write-Page([string]$Picture) {
    try {
        Write-Host "  the focus is on $((Get-Focus).Line)"
        $texts = @(Read-Window | Select-Object -Unique) -join ' | '
        Write-Host "  a screen reader gets: $($texts -replace '\s+', ' ')"
        [void](Get-FrontWindow)
    } catch {
        Write-Host "  this page could not be looked at: $($_.Exception.Message)"
    }
    Save-Picture $Picture
}

# Takes a picture of the whole screen for the job's artifact. Its name has $Name and the number of the open program's
# run, as its log has, or of the last run when none is open. That there is none is only told.
function Save-Picture([string]$Name) {
    try {
        Initialize-Windows
        # A new window can still be fading in.
        Start-Sleep -Milliseconds 500
        $number = $script:runs
        if ($null -ne $script:open) { $number = $script:open.Number }
        $file = '{0:d2}-{1}.png' -f $number, $Name
        $screen = [Windows.Forms.SystemInformation]::VirtualScreen
        $picture = New-Object System.Drawing.Bitmap -ArgumentList $screen.Width, $screen.Height
        try {
            $graphics = [Drawing.Graphics]::FromImage($picture)
            try { $graphics.CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size) }
            finally { $graphics.Dispose() }
            $picture.Save((Join-Path $Out $file), [Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $picture.Dispose()
        }
        Write-Host "  a picture of the screen: $file"
    } catch {
        Write-Host "  no picture of the screen: $($_.Exception.Message)"
    }
}

# Waits until the open program has ended, and gives its log. Another exit code than $Code is a failure.
function Wait-End([int]$Code) {
    $process = $script:open.Process
    $script:log = $script:open.Log
    $script:shown = $false
    if (-not $process.WaitForExit(60000)) { throw "process $($process.Id) still runs after 60 s" }
    $script:open = $null
    Wait-Remover
    Write-Host "  process $($process.Id) ended with $($process.ExitCode)"
    return Get-LastLog $process.ExitCode $Code
}

# Ends the open program with all that it started. Only a failure leaves it open.
function Stop-Open {
    if ($null -eq $script:open) { return }
    try { $script:open.Process.Kill($true) } catch { Write-Host "it could not be ended: $($_.Exception.Message)" }
}

# How many lines engine.log has now. Those that come after them are the new ones.
function Get-EngineLogEnd {
    return @(Get-Content -LiteralPath $engineLog -Encoding UTF8).Count
}

# Whether engine.log has $Sentence in a line after its first $End ones.
function Test-EngineSaid([string]$Sentence, [int]$End) {
    $new = @(Get-Content -LiteralPath $engineLog -Encoding UTF8 | Select-Object -Skip $End)
    return @($new | Where-Object { $_.Contains($Sentence) }).Count -ne 0
}

# Opens Setup and presses Install, while the engine works on a disc. Setup must then ask what to do. Gives the buttons.
function Open-Box {
    Start-Window $Setup
    Push-Button 'Install'
    Wait-Window $question
    return Wait-Buttons @('Wait', 'Not now')
}

# Opens the uninstaller. Its first question must come. lazymkv's logs are copied before, since a removal can end them.
function Open-Remover {
    Save-Logs ('{0:d2}-' -f ($script:runs + 1))
    Start-Window (Join-Path $app 'unins000.exe')
    Wait-Window $removeIt
}

# Waits for the uninstaller's box about the disc in work.
function Wait-RemovalBox {
    Wait-Window $removalQuestion
    $buttons = Wait-Buttons @('Wait', 'Not now')
    if (@($buttons.Keys | Where-Object { $_ -like 'Stop now*' }).Count -eq 0) {
        throw "the box does not offer to give up the disc: it has the buttons '$(@($buttons.Keys) -join "', '")'"
    }
}

# Opens the uninstaller, says "Yes" to the removal and "No" to that of the settings, and waits for that box.
function Open-RemovalBox {
    Open-Remover
    Push-Button 'Yes'
    Wait-Window $settingsToo
    Push-Button 'No'
    Wait-RemovalBox
}

# Presses "Wait" in the box of Setup or the uninstaller, with Enter where $ByKey says so, and waits for the window with
# $Text and until the engine knows it. Gives where engine.log ended before that.
function Start-Waiting([string]$Text, [switch]$ByKey) {
    $end = Get-EngineLogEnd
    if ($ByKey) { Push-Keys @('Enter') 'Wait' } else { Push-Button 'Wait' }
    Wait-Window $Text
    [void](Wait-Buttons @('Not now'))
    Wait-Until 'the line of a stop that waits in engine.log' {
        Test-EngineSaid "a stop waits for the running steps of $job" $end
    }
    Write-Host '  engine.log says that a stop waits'
    return $end
}

# Fails when the open program does not wait any more: its window with $Text is there and has its button, and the engine
# still has the stop. $End is where engine.log ended before that.
function Assert-Waits([string]$Text, [int]$End) {
    Wait-Window $Text
    [void](Wait-Buttons @('Not now'))
    if (Test-EngineSaid $takenBack $End) { throw 'nobody waits any more: the stop was taken back' }
    Write-Host '  engine.log does not say that the stop was taken back'
}

# Opens Setup until it waits. Gives where engine.log ended before that.
function Open-Waiting([switch]$ByKey) {
    [void](Open-Box)
    return Start-Waiting $waiting -ByKey:$ByKey
}

# Whether the log of the open program has $Sentence.
function Test-OpenSaid([string]$Sentence) {
    return ([string](Get-Content -LiteralPath $script:open.Log -Encoding UTF8 -Raw)).Contains($Sentence)
}

# What must be as it was where Setup changed nothing, one line each: the engine, its job, the settings and the files.
function Get-Whole {
    "the engine: $(Get-Engine)"
    "the job: $(Get-BusyJob)"
    "the settings: $(Get-Sha256Of $settings)"
    Get-Snapshot
}

function Assert-AsBefore([string[]]$Before) {
    $different = @(Compare-Object $Before @(Get-Whole) -CaseSensitive)
    foreach ($row in $different) { Write-Host "  $($row.SideIndicator) $($row.InputObject)" }
    if ($different.Count -ne 0) { throw 'not everything is as it was: <= is how it was, => how it is' }
    Write-Host '  the same engine works on, and the files and the settings are as they were'
}

# What follows "Not now" while Setup or the uninstaller waits: the engine's line, after line $End of engine.log.
function Wait-TakenBack([int]$End) {
    Wait-Until 'the line of a stop taken back in engine.log' { Test-EngineSaid $takenBack $End }
    Write-Host '  engine.log says that the stop was taken back'
}

# How Setup ends after "Not now": it says so, ends with 7, and all is as in $Before. Gives its log.
function Assert-PutOff([string[]]$Before) {
    Wait-Window $nothing
    Write-Page 'not-now'
    Push-Button 'Cancel'
    $said = Wait-End 7
    Assert-AsBefore $Before
    return $said
}

# How the uninstaller ends after "Not now": it says so in a box, ends with 1, and all is as in $Before.
function Assert-RemovalPutOff([string[]]$Before) {
    Wait-Window $nothingRemoved
    Write-Page 'removal-not-now'
    Push-Button 'OK'
    [void](Wait-End 1)
    Assert-AsBefore $Before
    Assert-Entries
}

# The desktop app must run, and have no window: lazymkv is there as an icon beside the clock. A window of another
# program that shows a program of lazymkv, as a terminal does, is only told.
function Assert-NoWindow {
    $ours = "Name = 'lazymkv.exe'"
    Wait-Until 'a lazymkv.exe that runs' { @(Get-CimInstance -ClassName Win32_Process -Filter $ours).Count -ne 0 }
    $apps = @(Get-CimInstance -ClassName Win32_Process -Filter $ours | ForEach-Object { [int]$_.ProcessId })
    foreach ($window in [InstallTest.User32]::SeenWindows()) {
        $title = [InstallTest.User32]::TextOf($window)
        if ($apps -contains [InstallTest.User32]::ProcessOf($window)) { throw "lazymkv.exe has a window: '$title'" }
        if ($title -like "*$app*") {
            $small = [InstallTest.User32]::IsIconic($window)
            Write-Host "  a $([InstallTest.User32]::ClassOf($window)) has the title '$title', minimized: $small"
        }
    }
    Write-Host "  lazymkv.exe runs as process $($apps -join ', ') and has no window"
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
    $said = Invoke-Setup $Setup 0
    # The version comes from Windows' list of apps, which has lazymkv since the step before.
    Assert-Said $said "setup check --installed $version"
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
    $said = Invoke-Remove 0
    # lazymkvctl says this for --remove alone.
    Assert-Said $said 'lazymkv can be removed.'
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
    # So it is /ALL that deletes them, and nothing before it.
    Assert-Stored 'lazymkv:' 2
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
    $usual = @($env:TMP, $env:TEMP)
    try {
        Set-OddTemp
        Assert-JobGoesOn { Assert-Refused $busy }
    } finally {
        $env:TMP = $usual[0]
        $env:TEMP = $usual[1]
    }
    # Setup writes where it made its own temporary folder, so this step has tried what it is for.
    Assert-Said ([IO.File]::ReadAllText($script:log)) "temporary directory: $oddTemp\"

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

function Test-Window {
    Initialize-Windows
    Set-OddTemp

    Write-Step 'Setup with its window on a PC without lazymkv'
    Start-Window $Setup
    Wait-Window $firstPage
    # The name on the page is the one that lazymkvctl gave.
    if (-not (Test-OpenSaid 'lazymkvctl.exe setup who')) { throw 'Setup did not ask lazymkvctl for the name' }
    Assert-NoButton 'Back'
    Write-Page 'first-page'
    # "Cancel" asks first, and has the focus again after "No".
    Push-Keys @('Tab') 'Install'
    Push-Button 'Cancel'
    Wait-Window $exitSetup
    Write-Page 'exit-setup'
    Push-Button 'No'
    Wait-Window $firstPage
    Push-Keys @('Tab') 'Cancel'

    Write-Step 'Enter, which presses "Install"'
    Push-Keys @('Enter') 'Install'
    Wait-Window $lastPage
    Write-Page 'last-page'
    Push-Keys @('Enter') 'Finish'
    [void](Wait-End 0)
    Assert-Installed
    Assert-NoWindow

    Write-Step 'Setup with its window while the engine works on a disc'
    Set-Setting
    Start-BusyJob
    $before = @(Get-Whole)
    $buttons = Open-Box
    # In the removal's box that button has a second line.
    if (@($buttons.Keys | Where-Object { $_ -like 'Stop now*' }).Count -ne 0) {
        throw 'Setup offers to give up the disc, which only the removal does'
    }
    Write-Page 'box'

    Write-Step '"Not now" in the box'
    Push-Button 'Not now'
    # Setup writes where it made its own temporary folder, so this part runs with the odd one.
    Assert-Said (Assert-PutOff $before) "temporary directory: $oddTemp\"

    Write-Step 'Setup again, and "Wait" with Enter'
    # Of Windows' own box this expects only that "Wait" has the focus when it comes. Tab is tried in the last step.
    $end = Open-Waiting -ByKey
    Write-Page 'waiting'

    Write-Step 'A second Setup and the uninstaller while the first Setup waits'
    # Both would also fail over the disc in work, with other words.
    Assert-Said (Invoke-Setup $Setup 1) $alreadyOpen
    Assert-Said (Invoke-Remove 1) $removalRefused
    Assert-Waits $waiting $end

    Write-Step 'Keys that do nothing while Setup waits, and "Not now" with Tab and Enter'
    foreach ($key in @('Enter', 'Space', 'N')) { Push-Keys @($key) $waiting }
    # The window gets the keys one after the other. So once Setup tells of the last one, the others did nothing either.
    Wait-Until 'the line about the letter N in the log of Setup' {
        Test-OpenSaid 'The letter N without Alt does not press "Not now".'
    }
    if (Test-OpenSaid '"Not now" was pressed.') { throw 'Enter, Space or the letter N pressed "Not now"' }
    Write-Host '  Setup waits on'
    Push-Keys @('Tab') $waiting
    Push-Keys @('Enter') 'Not now'
    Wait-TakenBack $end
    [void](Assert-PutOff $before)

    Write-Step '"Not now" with Esc while Setup waits, and by closing the window'
    $end = Open-Waiting
    Push-Keys @('Esc') $waiting
    Wait-TakenBack $end
    [void](Assert-PutOff $before)
    # The last step asks a window to close that must stay. This one shows that the message arrives.
    $end = Open-Waiting
    if (-not [InstallTest.User32]::AskToClose((Wait-Focus $waiting))) { throw 'the window was gone' }
    Wait-TakenBack $end
    [void](Assert-PutOff $before)

    Write-Step "The program that runs Setup's script is ended while it waits"
    $end = Open-Waiting
    $inner = @(Get-InnerProgram)
    if ($inner.Count -ne 1) { throw "Setup runs $($inner.Count) programs of the kind .tmp, not one" }
    $waiters = "Name = 'lazymkvctl.exe'"
    if (@(Get-CimInstance -ClassName Win32_Process -Filter $waiters).Count -eq 0) { throw 'no lazymkvctl.exe waits' }
    Stop-Process -Id $inner[0] -Force
    Wait-Until 'the end of lazymkvctl.exe, and the line of a stop taken back in engine.log,' -Seconds 10 -Is {
        $left = @(Get-CimInstance -ClassName Win32_Process -Filter $waiters).Count
        if ($left -ne 0) { throw "$left lazymkvctl.exe still run" }
        Test-EngineSaid $takenBack $end
    }
    Write-Host '  no lazymkvctl.exe runs, and engine.log says that the stop was taken back'
    if (-not $script:open.Process.WaitForExit(60000)) { throw "Setup's file still runs 60 s after its second program" }
    Write-Host "  Setup's file ended with $($script:open.Process.ExitCode)"
    $script:open = $null
    Assert-AsBefore $before

    Write-Step "The disc's step ends while Setup waits"
    [void](Open-Waiting)
    [void](Invoke-Ctl "cancel $job")
    Wait-Window $lastPage
    Save-Picture 'last-page'
    Push-Button 'Finish'
    [void](Wait-End 0)
    Assert-Installed

    Write-Step '"Not now" in the moment in which the step ends'
    Start-BusyJob
    [void](Open-Waiting)
    $button = (Wait-Buttons @('Not now'))['Not now']
    [void](Invoke-Ctl "cancel $job")
    $pressed = Invoke-Press $button
    $way = @{ Text = '' }
    Wait-Until 'the last page, or the one that says that nothing was changed,' {
        $there = @(Read-Window)
        foreach ($text in @($lastPage, $nothing)) {
            if (@($there | Where-Object { $_.Contains($text) }).Count -ne 0) { $way.Text = $text }
        }
        if ($way.Text -eq '') { throw "it shows '$($there -join "', '")'" }
        $true
    }
    Write-Host "  the button was there for the press: $pressed. Setup says: $($way.Text)"
    if ($way.Text -ceq $nothing) {
        Push-Button 'Cancel'
        [void](Wait-End 7)
    } else {
        Push-Button 'Finish'
        [void](Wait-End 0)
    }
    Wait-Until 'the answer of an engine' { [void](Get-EngineStart); $true }
    Write-Host "  $(Get-Engine)"
    # The engine refuses the first stop of the next step until the job has ended.
    Wait-Until 'the end of the job' {
        $now = Get-BusyJob
        if ($now.StartsWith('Inspecting, ')) { throw "the job is $now" }
        Write-Host "  the job is $now"
        $true
    }

    Write-Step 'The uninstaller with its window while the engine works on a disc'
    Start-BusyJob
    $before = @(Get-Whole)
    Open-Remover
    Write-Page 'remove-it'
    Push-Button 'Yes'
    Wait-Window $settingsToo
    Wait-Window $moviesStay
    Write-Page 'settings-too'
    foreach ($name in @('No', 'Yes')) { Push-Keys @('Tab') $name }

    Write-Step 'Enter, which presses "No", and the box about the disc in work'
    Push-Keys @('Enter') 'No'
    Wait-RemovalBox
    Write-Page 'removal-box'

    Write-Step '"Not now" in the box of the uninstaller'
    Push-Button 'Not now'
    Assert-RemovalPutOff $before

    Write-Step 'The uninstaller again, "Wait", and "Not now" with Alt+N while it waits'
    Open-RemovalBox
    $end = Start-Waiting $removalWaits
    Write-Page 'removal-waiting'
    # It would fail over the disc in work too, with other words.
    Assert-Said (Invoke-Setup $Setup 1) $alreadyOpen
    # The script takes an answer file that is not there after 30 s for a lazymkvctl that never began. This one is there
    # and is held, as in each wait for a real disc. The engine is busy for 21 minutes, so the wait can't end by itself.
    Start-Sleep -Seconds 35
    Assert-Waits $removalWaits $end
    Push-Keys @('Alt', 'N') $removalWaits
    Wait-TakenBack $end
    Assert-RemovalPutOff $before

    Write-Step 'The uninstaller again, and "Stop now"'
    # The window that is to be seen here stands for 10 s at least: the engine waits that long after it has ended the run
    # for a film (S56). It does not after the job's first run, which asks for the tool's version.
    $jobLog = Join-Path $data "jobs\$job\job.log"
    Wait-Until "the run for the job's first film in its log" -Seconds 90 -Is {
        ([string](Get-Content -LiteralPath $jobLog -Raw)).Contains('run t01/ffprobe-streams.json: ')
    }
    $kept = Get-Sha256Of $settings
    Open-RemovalBox
    foreach ($name in @('Wait', 'Stop now', 'Not now', 'Wait')) { Push-Keys @('Tab') $name }
    Push-Keys @('Enter') 'Stop now'
    Wait-Window $givesUp
    Write-Page 'gives-up'
    $buttons = Wait-Buttons @()
    if ($buttons.Count -ne 0) { throw "the window has the buttons '$(@($buttons.Keys) -join "', '")'" }
    Assert-NoButton 'Not now'
    if (-not [InstallTest.User32]::AskToClose((Wait-Focus $givesUp))) { throw 'the window was gone' }
    foreach ($key in @('Esc', 'Enter')) { Push-Keys @($key) $givesUp }
    [void](Wait-Focus $givesUp)
    Write-Host '  the window is still there, and has no button'
    Wait-Window $removed
    Write-Page 'removed'
    Push-Button 'OK'
    [void](Wait-End 0)
    Assert-Removed $false
    if ((Get-Sha256Of $settings) -cne $kept) { throw "$settings changed" }
    Write-Host '  the settings are the same'
}

# Every window on the screen with its class, its title and its program, and below it what is in it: 80 lines at most.
function Get-Screen {
    Initialize-Windows
    foreach ($window in [InstallTest.User32]::SeenWindows()) {
        $number = [InstallTest.User32]::ProcessOf($window)
        $program = (Get-Process -Id $number -ErrorAction SilentlyContinue).ProcessName
        $state = ''
        if (-not [InstallTest.User32]::IsWindowEnabled($window)) { $state = ', behind a box' }
        $title = [InstallTest.User32]::TextOf($window)
        "$([InstallTest.User32]::ClassOf($window)) '$title' of $program ($number)$state"
        try {
            $parts = @(foreach ($part in [InstallTest.User32]::PartsOf($window)) {
                $state = ''
                if (-not [InstallTest.User32]::IsWindowEnabled($part)) { $state = ', turned off' }
                "    $([InstallTest.User32]::ClassOf($part)) '$(Get-Text $part)'$state"
            })
            $parts += @(foreach ($element in Get-Drawn $window) {
                "    drawn: $($element.Current.ControlType.ProgrammaticName) '$($element.Current.Name)'"
            })
            $parts | Select-Object -First 80
        } catch {
            "    what is in it could not be read: $($_.Exception.Message)"
        }
    }
}

# What a reader needs to understand a failure from the job's log alone. No look that fails hides another.
function Write-State {
    Save-Picture 'failure'
    Write-LastLog
    $looks = [ordered]@{
        'the windows on the screen' = { Get-Screen }
        'the log of the open Setup or uninstaller' = {
            if ($null -eq $script:open) { 'none is open'; return }
            if ($script:open.Log -ceq $script:log) { 'it is the one above'; return }
            Get-Content -LiteralPath $script:open.Log -Encoding UTF8
        }
        'what lazymkvctl wrote for Setup' = {
            foreach ($file in @(Get-ChildItem -LiteralPath $ci -Recurse -File -Force -Filter 'stop-*')) {
                "$($file.FullName):"
                try { [IO.File]::ReadAllText($file.FullName) } catch { "could not be read: $($_.Exception.Message)" }
            }
        }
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
    $files = @($engineLog, (Join-Path $data 'start-refused.json'), (Join-Path $appData 'app.log'),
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
        'window' { Test-Window }
        default { throw "no part is called $Part" }
    }
    Complete-Step
    Write-Host "== the part $Part passed after $([int]$whole.Elapsed.TotalSeconds) s"
} catch {
    Write-Host "== $Part $($script:step) failed: $($_.Exception.Message)"
    Write-State
    throw
} finally {
    Stop-Open
    Save-Logs
}
