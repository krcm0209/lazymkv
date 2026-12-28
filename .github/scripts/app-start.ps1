# Starts the desktop app's trial program (crates/ui with the feature demo) as its task would, and looks at what it does:
#
# 1. The first start gets --elevated --probe <file> and has 60 s to write the line `started`, then 60 s more to say what
#    became of its window: `window open` or `window failed`.
# 2. The second start gets the same arguments. It must end within 5 s with exit code 0, since the first one runs.
# 3. The first one must still run after 30 s more, in which nobody touches it, and there must be at most one
#    `window open` in all.
#
# Everything else is only printed: whether the taskbar took the icon, a picture of the screen, and the memory and the
# processor time of those 30 s. A hosted runner may have no desktop session, and then there is no icon and no window:
# `window failed` is an answer like the other.
#
# A hosted runner's user is an administrator without Windows' question for raised rights. So this shows what the program
# does once it has the rights, and nothing of how it gets them: not the task, not the question, not its refusals.
#
# The program makes its own data folder, `data` beside the folder it is in, and the probe file is in there. -Kept gets
# the picture, the probe file and the app's log, also after a failure. The script ends each program it started,
# whatever happens, and no other. Its output is one line for each result, as a list for the job's summary.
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

# Waits up to $Seconds until the probe file has one of $Lines, and gives the one it has.
function Wait-Happened([Diagnostics.Process]$Process, [string[]]$Lines, [int]$Seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        # Asked before the file is read, so that the last lines of a program that ends are seen.
        $ended = $Process.HasExited
        $found = @(Get-Happened | Where-Object { $Lines -contains $_ })
        if ($found.Count -gt 0) { return $found[0] }
        $wanted = $Lines -join '" or "'
        if ($ended) { throw "the program ended with code $($Process.ExitCode) before it wrote `"$wanted`"" }
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) { throw "no line `"$wanted`" after $Seconds s" }
        Start-Sleep -Milliseconds 200
    }
}

# Saves a picture of the whole screen. Without a desktop there is none, which is no failure.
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
    $null = Wait-Happened $app @('started') 60
    "- Start: ``started`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
    $window = Wait-Happened $app @('window open', 'window failed') 60
    "- Window: ``$window`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"

    $clock.Restart()
    $second = Start-App
    if (-not $second.WaitForExit(5000)) { throw 'the second start did not end within 5 s' }
    if ($second.ExitCode -ne 0) { throw "the second start ended with code $($second.ExitCode)" }
    "- Second start: code 0 after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"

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
    "- All lines: $($happened -join ', ')"
    $windows = @($happened | Where-Object { $_ -eq 'window open' }).Count
    if ($windows -gt 1) { throw "$windows windows were opened" }
} catch {
    Save-Screen 'screen-at-the-failure.png'
    throw
} finally {
    # Still there only when it was not to end by itself, or did not.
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
    foreach ($name in @('probe.txt', 'app.log', 'app.previous.log')) {
        $file = Join-Path $data $name
        if (Test-Path -LiteralPath $file -PathType Leaf) { Copy-Item -LiteralPath $file -Destination $Kept -Force }
    }
    $log = Join-Path $Kept 'app.log'
    if (Test-Path -LiteralPath $log -PathType Leaf) {
        foreach ($line in @(Get-Content -LiteralPath $log -Tail 20)) { "- Log: $line" }
    } else {
        '- Log: none, so the program refused its data folder or did not come so far'
    }
}
