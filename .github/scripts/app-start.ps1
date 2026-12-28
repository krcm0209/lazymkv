# Starts the desktop app's trial program (crates/ui with the feature demo) as its task would, and looks at what it does:
#
# 1. The first start gets --elevated --probe <file> and has 60 s to write the line `started`, then 60 s more to write
#    `window open`.
# 2. The second start gets the same arguments. It must end within 5 s with exit code 0, since the first one runs.
# 3. The first one must still run after 30 s more, in which nobody touches it, and only one window opened so far.
# 4. Its window is closed as with the X. The program must write `window closed` within 10 s and go on running. It lets
#    go of the graphics then.
# 5. One more start, with code 0 within 5 s, must open the window again within 10 s. So the graphics come back.
# 6. The window is made so small that the button "End this app" is below its edge, and the button is pressed as a screen
#    reader does it. The program must end within 15 s with exit code 0 and have written `ended`. This is the only test
#    of such a press, since GPUI's test window cannot make one.
#
# At any time a line `window failed` is a failure, told with the reason from the app's log, and so is a crash in that
# log. Everything else is only printed: whose window is in front once the app's is open, whether the taskbar took the
# icon, a picture of the screen, the memory and the processor time of the 30 s, and the names of the window's buttons.
#
# A hosted runner's user is an administrator without Windows' question for raised rights. So this shows what the program
# does once it has the rights, and nothing of how it gets them: not the task, not the question, not its refusals.
#
# The program makes its own data folder, `data` beside the folder it is in, and the probe file is in there. -Kept gets
# the picture, the probe file and the app's log, also after a failure. The script ends each program it started,
# whatever happens, and no other. Its output is one line for each result, as a list for the job's summary. It needs a
# desktop, which a hosted Windows runner has.
#
# For PowerShell 7 (app.yml), run elevated.
# Usage: pwsh -NoProfile -File .github/scripts/app-start.ps1 -Program <file> -Kept <folder>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Program,
    [Parameter(Mandatory = $true)][string]$Kept
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Program = (Resolve-Path -LiteralPath $Program).ProviderPath
$Kept = (New-Item -ItemType Directory -Force -Path $Kept).FullName
$data = Join-Path (Split-Path (Split-Path $Program)) 'data'
$probe = Join-Path $data 'probe.txt'
$log = Join-Path $data 'app.log'
$started = New-Object 'System.Collections.Generic.List[System.Diagnostics.Process]'

# The lines of the probe file so far. The file is opened so that the program can still write to it.
function Get-Happened {
    if (-not (Test-Path -LiteralPath $probe -PathType Leaf)) { return }
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $reader = [IO.StreamReader]::new([IO.File]::Open($probe, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share))
    try { $text = $reader.ReadToEnd() } finally { $reader.Dispose() }
    $text -split "`n" | Where-Object { $_ -ne '' }
}

# Starts the program as its task does.
function Start-App {
    $process = Start-Process -FilePath $Program -ArgumentList "--elevated --probe `"$probe`"" -PassThru
    $started.Add($process)
    # Without its handle, taken while it runs, a process that has ended gives no exit code.
    $null = $process.Handle
    return $process
}

# Starts the program once more while the first one runs, which is to hand over and end at once.
function Start-Again {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $again = Start-App
    if (-not $again.WaitForExit(5000)) { throw 'a further start did not end within 5 s' }
    if ($again.ExitCode -ne 0) { throw "a further start ended with code $($again.ExitCode)" }
    "- Further start: code 0 after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
}

# Waits up to $Seconds until the probe file has $Line, $Times times.
function Wait-Happened([Diagnostics.Process]$Process, [string]$Line, [int]$Seconds, [int]$Times = 1) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        # Asked before the file is read, so that the last lines of a program that ends are seen.
        $ended = $Process.HasExited
        $happened = @(Get-Happened)
        if ($happened -contains 'window failed') {
            # The app writes its log before the probe file, so the reason is there.
            throw "the window did not open: $(@(Get-Content -LiteralPath $log) -match ' window failed: ')"
        }
        if (@($happened -eq $Line).Count -ge $Times) { return }
        if ($ended) { throw "the program ended with code $($Process.ExitCode) before it wrote `"$Line`"" }
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) { throw "no line `"$Line`" ($Times) after $Seconds s" }
        Start-Sleep -Milliseconds 200
    }
}

# Makes the window of $Process as small as it can be, waits until the button $Name is below its edge, and presses it as
# a screen reader does: through UI Automation. Prints the names of all buttons in their order; Windows' own in the title
# bar may be among them. The program tells of its buttons only a moment after the first question, and of their new
# places a moment after the new size, so this asks for up to $Seconds. One question to a program that hangs can take
# longer than that, but UI Automation has limits of its own.
function Invoke-HiddenButton([Diagnostics.Process]$Process, [string]$Name, [int]$Seconds) {
    Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
    $element = [Windows.Automation.AutomationElement]
    $scope = [Windows.Automation.TreeScope]
    $ofProcess = [Windows.Automation.PropertyCondition]::new($element::ProcessIdProperty, $Process.Id)
    $isButton = [Windows.Automation.PropertyCondition]::new(
        $element::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
    $window = $element::RootElement.FindFirst($scope::Children, $ofProcess)
    if ($null -eq $window) { throw 'UI Automation finds no window of the program' }
    $window.GetCurrentPattern([Windows.Automation.TransformPattern]::Pattern).Resize(640, 480)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $buttons = @($window.FindAll($scope::Descendants, $isButton))
        $names = @($buttons | ForEach-Object { $_.Current.Name })
        $place = [Array]::IndexOf($names, $Name)
        if ($place -ge 0) {
            $button = $buttons[$place]
            $view = $window.Current.BoundingRectangle
            $box = $button.Current.BoundingRectangle
            # Below the window and not beside it: until the page is drawn at the new size the button has its old place,
            # which is beside the small window, and there a click at its middle would still reach it.
            if ($box.Top -ge $view.Bottom -and $box.Left -ge $view.Left -and $box.Right -le $view.Right) {
                "- Buttons: $($names -join ', ')"
                $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                return
            }
        }
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) {
            throw "no button `"$Name`" below the window's edge after $Seconds s; the buttons: $($names -join ', ')"
        }
        Start-Sleep -Milliseconds 500
    }
}

# Says whether the window in front of all others belongs to $Process. The program writes `window open` just before it
# asks for the front, so this waits up to 3 s for it. What a hosted runner gives is not known yet, so nothing here is a
# failure.
function Get-Front([Diagnostics.Process]$Process) {
    try {
        $user32 = Add-Type -Namespace AppStart -Name User32 -PassThru -MemberDefinition @'
[DllImport("user32.dll")]
public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
'@
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            [uint32]$owner = 0 # stays 0 when no window is in front
            $null = $user32::GetWindowThreadProcessId($user32::GetForegroundWindow(), [ref]$owner)
            if ($owner -eq $Process.Id) {
                "- In front: the app's window, after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
                return
            }
            if ($clock.Elapsed.TotalSeconds -ge 3) { break }
            Start-Sleep -Milliseconds 200
        }
        if ($owner -eq 0) { "- In front: no window, so not the app's"; return }
        "- In front: not the app's window but one of $((Get-Process -Id $owner).ProcessName)"
    } catch {
        "- In front: not known, $($_.Exception.Message)"
    }
}

# Saves a picture of the whole screen. It is only to look at, so none is no failure.
function Save-Screen([string]$Name) {
    try {
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $screen = [Windows.Forms.SystemInformation]::VirtualScreen
        $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
        try {
            $graphics = [Drawing.Graphics]::FromImage($picture)
            try { $graphics.CopyFromScreen($screen.Location, [Drawing.Point]::Empty, $screen.Size) }
            finally { $graphics.Dispose() }
            $picture.Save((Join-Path $Kept $Name), [Drawing.Imaging.ImageFormat]::Png)
        } finally {
            $picture.Dispose()
        }
        "- Picture of the screen: $Name, $($screen.Width) by $($screen.Height)"
    } catch {
        "- Picture of the screen: none, $($_.Exception.Message)"
    }
}

try {
    # A file from an earlier run would answer for this one.
    if (Test-Path -LiteralPath $probe) { Remove-Item -LiteralPath $probe }

    $clock = [Diagnostics.Stopwatch]::StartNew()
    $app = Start-App
    Wait-Happened $app 'started' 60
    "- Start: ``started`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
    Wait-Happened $app 'window open' 60
    "- Window: ``window open`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
    Get-Front $app # before the second start, which asks for the front once more

    Start-Again
    Start-Sleep -Seconds 3 # for what the second start asks of the first
    Save-Screen 'screen.png'

    $app.Refresh()
    $before = $app.TotalProcessorTime
    if ($app.WaitForExit(30000)) { throw "the program ended by itself with code $($app.ExitCode)" }
    $app.Refresh()
    $seconds = [Math]::Round(($app.TotalProcessorTime - $before).TotalSeconds, 2)
    "- Processor time in 30 s: $seconds s, on a PC with $([Environment]::ProcessorCount) processors"
    $memory = @($app.WorkingSet64, $app.PrivateMemorySize64) | ForEach-Object { [Math]::Round($_ / 1MB) }
    "- Memory: $($memory[0]) MB (working set), $($memory[1]) MB (private)"

    $happened = @(Get-Happened)
    "- Icon: $(if ($happened -contains 'icon added') { 'the taskbar took it' } else { 'the taskbar did not take it' })"
    $windows = @($happened -eq 'window open').Count
    if ($windows -gt 1) { throw "$windows windows were opened" }

    $app.Refresh() # or it would remember what its window was before
    if (-not $app.CloseMainWindow()) { throw 'the program has no window that can be closed' }
    Wait-Happened $app 'window closed' 10
    if ($app.WaitForExit(2000)) { throw "the program ended with its window, with code $($app.ExitCode)" }
    '- Window closed: the program still runs'

    $clock.Restart()
    Start-Again
    Wait-Happened $app 'window open' 10 -Times 2
    "- Window again: ``window open`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"

    Invoke-HiddenButton $app 'End this app' 15
    $clock.Restart()
    if (-not $app.WaitForExit(15000)) { throw 'the program did not end within 15 s after "End this app"' }
    if ($app.ExitCode -ne 0) { throw "the program ended with code $($app.ExitCode) after `"End this app`"" }
    $happened = @(Get-Happened)
    "- All lines: $($happened -join ', ')"
    if ($happened -notcontains 'ended') { throw 'the program ended without the line "ended"' }
    "- End: code 0 after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"

    # As `log::crash` in crates/app-model writes it, after the date and the time.
    $crashes = @(Get-Content -LiteralPath $log) -match '^\S+ \S+ crashed( at .+:\d+)?$'
    if ($crashes.Count -gt 0) { throw "the app's log has a crash: $($crashes -join '; ')" }
} catch {
    Save-Screen 'screen-at-the-failure.png'
    throw
} finally {
    # Still there only after a failure.
    foreach ($process in $started) {
        if (-not $process.HasExited) {
            try {
                $process.Kill()
                if (-not $process.WaitForExit(10000)) { "- Process $($process.Id) did not end within 10 s" }
            } catch {
                "- Process $($process.Id) could not be ended: $($_.Exception.Message)"
            }
        }
    }
    foreach ($file in @($probe, $log, (Join-Path $data 'app.previous.log'))) {
        if (Test-Path -LiteralPath $file -PathType Leaf) { Copy-Item -LiteralPath $file -Destination $Kept -Force }
    }
    if (Test-Path -LiteralPath $log -PathType Leaf) {
        foreach ($line in @(Get-Content -LiteralPath $log -Tail 20)) { "- Log: $line" }
    } else {
        '- Log: none, so the program refused its data folder or did not come so far'
    }
}
