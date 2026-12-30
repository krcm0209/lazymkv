# Starts the desktop app's trial program (crates/ui with the feature demo) as its task would, and looks at what it does,
# and then, for a short time, the shipped program:
#
# 1. The first start gets --elevated --probe <file> and has 60 s to write the line `started`, then 60 s more to write
#    `window open`.
# 2. The second start gets the same arguments. It must end within 5 s with exit code 0, since the first one runs.
# 3. The first one must still run after 30 s more, in which nobody touches it, and only one window opened so far.
# 4. Close in the window's own bar is pressed as a screen reader does it. The program must write `window closed` within
#    10 s and go on running. It lets go of the graphics then.
# 5. One more start, with code 0 within 5 s, must open the window again within 10 s. So the graphics come back.
# 6. The bar at the top of the window, which the app draws itself, must do what Windows' own does:
#    - Minimize, Maximize and Restore work when they are pressed as a screen reader does it.
#    - Windows is told what is under the mouse: each of the three buttons, the ground that moves the window (the empty
#      part and the name), and Status and Help as ordinary parts of the window. By this Windows 11 offers the places
#      to snap the window to on Maximize. That offer itself is not looked at here.
#    - What the mouse rests on is lit after one jump from Help to Close, and after one back. A press on Minimize shows,
#      and does nothing when the mouse is moved off the button and let go there. This goes by the colors on the screen.
#    - A click on Maximize makes the window fill the screen, and a double-click on the empty part puts it back.
#    - After one jump from Help to the empty part a press there moves the window with the mouse.
#    - The three buttons answer 2 pixels below the window's edge too, where the mouse changes the window's size beside
#      them, and a click on Maximize works there. After one jump from the edge to Maximize the mouse has the arrow
#      again, and not the two arrows for the size, without another move. This goes by the picture that the window gave
#      the mouse last. It is there also when Windows shows no mouse, as on a runner.
#    - Close is in the corner of the window, whether it fills the screen or not, and is not cut off. When the window
#      fills the screen Close goes to the screen's last pixel, also after the window was told of a new scale. The scale
#      that it is told is the one it has.
#    - Alt+Space and a right-click on the empty part open the window's menu, the second one at the mouse, and Esc closes
#      it.
#    - A click on Close closes the window, and the program goes on running as in 4.
# 7. The window is opened again as in 5 and made so small that the button "End this app" is below its edge, and the
#    button is pressed as a screen reader does it. The program must end within 15 s with exit code 0 and have written
#    `ended`. This press and those in 6 are the only tests of their kind, since GPUI's test window cannot make one.
# 8. The shipped program, which has no probe file, is started as the engine starts it, with --elevated --quiet. Once it
#    has written its log, a further start of the same kind must end with code 0, so it holds the release's names; the
#    time from the first start to that end is printed. 10 s after its start it must still run and have no window. A
#    start without --quiet must end with code 0, and the first one must open its window within 10 s. Then it is ended.
#
# At any time a line `window failed` is a failure, told with the line of the app's log, where Windows' error code is if
# there is one, and so is a crash in that log. Everything else is only printed: whose window is in front once the app's
# is open, whether the taskbar took the icon, a picture of the screen and one with the mouse on Close, the memory and
# the processor time of the 30 s, what UI Automation finds in the bar, and the names of the window's buttons.
#
# In 6 the script moves the real mouse, but only to places where the app's window is the one that is seen. For that it
# keeps the window above all others meanwhile. It lets go of the mouse's button whatever happens. It presses keys only
# while the window is in front. It counts on a screen with a scale of 100%, as a runner's is.
#
# A hosted runner's user is an administrator without Windows' question for raised rights. So this shows what the program
# does once it has the rights, and nothing of how it gets them: not the task, not the question, not its refusals.
#
# The trial program makes its own data folder, `data` beside the folder it is in, and the probe file is in there. The
# shipped one keeps its log in the folder lazymkv-app of Windows' ProgramData, so 8 is for a PC where no lazymkv.exe
# runs. -Kept gets the pictures, the probe file and both logs, also after a failure. The script ends each program it
# started, whatever happens, and no other. Its output is one line for each result, as a list for the job's summary. It
# needs a desktop, which a hosted Windows runner has.
#
# For PowerShell 7 (app.yml), run elevated.
# Usage: pwsh -NoProfile -File .github/scripts/app-start.ps1 -Program <file> -Shipped <file> -Kept <folder>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Program,
    [Parameter(Mandatory = $true)][string]$Shipped,
    [Parameter(Mandatory = $true)][string]$Kept
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Program = (Resolve-Path -LiteralPath $Program).ProviderPath
$Kept = (New-Item -ItemType Directory -Force -Path $Kept).FullName
$data = Join-Path (Split-Path (Split-Path $Program)) 'data'
$probe = Join-Path $data 'probe.txt'
$log = Join-Path $data 'app.log'
$Shipped = (Resolve-Path -LiteralPath $Shipped).ProviderPath
$shippedLog = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'lazymkv-app\app.log'
$started = New-Object 'System.Collections.Generic.List[System.Diagnostics.Process]'
$pressed = @{ LetGo = 0 } # by what the mouse's button that is down is let go, or 0 while none is

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type -Namespace AppStart -Name User32 -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)]
public struct Place { public int X; public int Y; }

[StructLayout(LayoutKind.Sequential)]
public struct Box { public int Left; public int Top; public int Right; public int Bottom; }

[StructLayout(LayoutKind.Sequential)]
public struct ThreadState {
    public int Size;
    public uint Flags;
    public IntPtr Active;
    public IntPtr Focus;
    public IntPtr Capture;
    public IntPtr MenuOwner;
    public IntPtr MoveSize;
    public IntPtr Caret;
    public Box CaretBox;
}

[StructLayout(LayoutKind.Sequential)]
public struct MouseState { public int Size; public uint Flags; public IntPtr Picture; public Place Where; }

[DllImport("user32.dll")]
public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll")]
public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")]
public static extern bool IsZoomed(IntPtr window);
[DllImport("user32.dll")]
public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")]
public static extern bool ShowWindowAsync(IntPtr window, int how);
[DllImport("user32.dll")]
public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint how);
[DllImport("user32.dll")]
public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")]
public static extern void mouse_event(uint what, uint x, uint y, uint data, UIntPtr extra);
[DllImport("user32.dll")]
public static extern void keybd_event(byte key, byte scan, uint what, UIntPtr extra);
[DllImport("user32.dll")]
public static extern bool GetCursorPos(out Place place);
[DllImport("user32.dll", SetLastError = true)]
public static extern bool GetCursorInfo(ref MouseState state);
[DllImport("user32.dll")]
public static extern IntPtr GetCursor();
[DllImport("user32.dll", SetLastError = true)]
public static extern bool AttachThreadInput(uint thread, uint to, bool attach);
[DllImport("kernel32.dll")]
public static extern uint GetCurrentThreadId();
[DllImport("user32.dll")]
public static extern int GetSystemMetrics(int number);
[DllImport("user32.dll")]
public static extern IntPtr LoadCursorW(IntPtr module, IntPtr name);
[DllImport("user32.dll")]
public static extern IntPtr WindowFromPoint(Place place);
[DllImport("user32.dll")]
public static extern IntPtr GetAncestor(IntPtr window, uint which);
[DllImport("user32.dll")]
public static extern uint GetDpiForWindow(IntPtr window);
[DllImport("user32.dll")]
public static extern bool GetWindowRect(IntPtr window, out Box box);
[DllImport("user32.dll")]
public static extern bool GetClientRect(IntPtr window, out Box box);
[DllImport("user32.dll")]
public static extern bool ClientToScreen(IntPtr window, ref Place place);
[DllImport("user32.dll")]
public static extern bool GetGUIThreadInfo(uint thread, ref ThreadState state);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern int GetClassNameW(IntPtr window, System.Text.StringBuilder name, int size);
[DllImport("user32.dll")]
public static extern IntPtr SendMessageTimeoutW(
    IntPtr window, uint message, IntPtr first, IntPtr second, uint how, uint limit, out IntPtr answer);
[DllImport("user32.dll", EntryPoint = "SendMessageTimeoutW")]
public static extern IntPtr SendMessageWithBox(
    IntPtr window, uint message, IntPtr first, ref Box second, uint how, uint limit, out IntPtr answer);

// The kinds (class names) of the windows of this process that are on the screen. A box of Windows' own is "#32770".
public static string[] SeenWindowsOf(int process) {
    var kinds = new System.Collections.Generic.List<string>();
    IntPtr window = IntPtr.Zero;
    while ((window = FindWindowExW(IntPtr.Zero, window, null, null)) != IntPtr.Zero) {
        uint owner;
        GetWindowThreadProcessId(window, out owner);
        if (owner != process || !IsWindowVisible(window)) { continue; }
        var kind = new System.Text.StringBuilder(256);
        GetClassNameW(window, kind, kind.Capacity);
        kinds.Add(kind.ToString());
    }
    return kinds.ToArray();
}

// The program's window that is seen at this place of the screen, or the one of another program that covers it.
public static IntPtr WindowAt(int x, int y) {
    return GetAncestor(WindowFromPoint(new Place { X = x, Y = y }), 2); // GA_ROOT
}

// What the window says is at this place (WM_NCHITTEST), or -1 when it does not answer within 2 s.
public static int PartAt(IntPtr window, int x, int y) {
    IntPtr answer;
    IntPtr place = (IntPtr)((y << 16) | (x & 0xFFFF));
    IntPtr done = SendMessageTimeoutW(window, 0x84, IntPtr.Zero, place, 2, 2000, out answer); // SMTO_ABORTIFHUNG
    return done == IntPtr.Zero ? -1 : (int)answer;
}

// The edges of a window on the screen: left, top, right and bottom.
public static int[] EdgesOf(IntPtr window) {
    Box box;
    if (!GetWindowRect(window, out box)) { return new int[4]; }
    return new int[] { box.Left, box.Top, box.Right, box.Bottom };
}

// The edges of what the window draws in, in the same way.
public static int[] InsideOf(IntPtr window) {
    Box box;
    Place corner = new Place();
    if (!GetClientRect(window, out box) || !ClientToScreen(window, ref corner)) { return new int[4]; }
    return new int[] { corner.X, corner.Y, corner.X + box.Right, corner.Y + box.Bottom };
}

// Tells a window that fills the screen of a new scale (WM_DPICHANGED), which is the one it has. A place for the window
// goes with the message, for one that does not fill the screen, and that is the place it has too. False when the window
// does not fill the screen or does not take the message within 2 s.
public static bool TellScale(IntPtr window) {
    Box place;
    IntPtr answer;
    if (!IsZoomed(window) || !GetWindowRect(window, out place)) { return false; }
    uint dpi = GetDpiForWindow(window);
    IntPtr both = (IntPtr)(long)((dpi << 16) | dpi);
    return SendMessageWithBox(window, 0x2E0, both, ref place, 2, 2000, out answer) != IntPtr.Zero; // SMTO_ABORTIFHUNG
}

// Where the mouse is.
public static int[] MousePlace() {
    Place place;
    if (!GetCursorPos(out place)) { return new int[2]; }
    return new int[] { place.X, place.Y };
}

// The picture that the thread of this window gave the mouse last, also when Windows shows no mouse. Windows keeps one
// for each thread, and GetCursor gives a thread its own. So this thread shares the input of the other one for as long
// as it takes to read that. Windows forgets then which keys are down, and may take it for a move of the mouse.
public static IntPtr PictureFrom(IntPtr window) {
    uint process;
    uint here = GetCurrentThreadId();
    uint there = GetWindowThreadProcessId(window, out process);
    if (!AttachThreadInput(here, there, true)) {
        throw new InvalidOperationException("AttachThreadInput gave error " + Marshal.GetLastWin32Error());
    }
    IntPtr picture;
    bool apart;
    try { picture = GetCursor(); } finally { apart = AttachThreadInput(here, there, false); }
    if (!apart) { throw new InvalidOperationException("the script still shares the window's input"); }
    return picture;
}

// What Windows itself says of the mouse, to understand a failure by.
public static string MouseFacts() {
    MouseState state = new MouseState();
    state.Size = Marshal.SizeOf(typeof(MouseState));
    string says = GetCursorInfo(ref state)
        ? "flags " + state.Flags + " and picture " + state.Picture
        : "error " + Marshal.GetLastWin32Error();
    return "SM_MOUSEPRESENT is " + GetSystemMetrics(19) + ", GetCursorInfo gives " + says;
}

// The menu of this process that is on the screen, or zero. Its windows have a kind of their own.
public static IntPtr MenuOf(int process) {
    IntPtr menu = IntPtr.Zero;
    while ((menu = FindWindowExW(IntPtr.Zero, menu, "#32768", null)) != IntPtr.Zero) {
        uint owner;
        GetWindowThreadProcessId(menu, out owner);
        if (owner == process && IsWindowVisible(menu)) { return menu; }
    }
    return IntPtr.Zero;
}

public static bool HasMenu(int process) {
    return MenuOf(process) != IntPtr.Zero;
}

// Whether the keys go to a menu of this window, also while none is on the screen.
public static bool IsInMenu(IntPtr window) {
    uint process;
    ThreadState state = new ThreadState();
    state.Size = Marshal.SizeOf(typeof(ThreadState));
    bool known = GetGUIThreadInfo(GetWindowThreadProcessId(window, out process), ref state);
    return known && (state.Flags & 0x1C) != 0; // GUI_INMENUMODE, GUI_SYSTEMMENUMODE and GUI_POPUPMENUMODE
}
'@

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
            # The app writes its log before the probe file, so the line is there.
            throw "the window did not open: $(@(Get-Content -LiteralPath $log) -match ' window failed')"
        }
        if (@($happened -eq $Line).Count -ge $Times) { return }
        if ($ended) { throw "the program ended with code $($Process.ExitCode) before it wrote `"$Line`"" }
        if ($clock.Elapsed.TotalSeconds -ge $Seconds) { throw "no line `"$Line`" ($Times) after $Seconds s" }
        Start-Sleep -Milliseconds 200
    }
}

# Waits until the window is closed for the $Times. time, and makes sure that the program goes on without it.
function Wait-Closed([Diagnostics.Process]$Process, [int]$Times) {
    Wait-Happened $Process 'window closed' 10 -Times $Times
    if ($Process.WaitForExit(2000)) { throw "the program ended with its window, with code $($Process.ExitCode)" }
    '- Window closed: the program still runs'
}

# Starts the program once more, which must open the window for the $Times. time.
function Open-Again([Diagnostics.Process]$Process, [int]$Times) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Again
    Wait-Happened $Process 'window open' 10 -Times $Times
    "- Window again: ``window open`` after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s"
}

# The window of $Process, as UI Automation has it.
function Get-Window([Diagnostics.Process]$Process) {
    $element = [Windows.Automation.AutomationElement]
    $ofProcess = [Windows.Automation.PropertyCondition]::new($element::ProcessIdProperty, $Process.Id)
    $window = $element::RootElement.FindFirst([Windows.Automation.TreeScope]::Children, $ofProcess)
    if ($null -eq $window) { throw 'UI Automation finds no window of the program' }
    return $window
}

# Presses a button as a screen reader does: through UI Automation.
function Invoke-Button($Button) {
    $Button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

# Asks $Is again and again until it says yes, for up to $Seconds. Where it throws, that is the reason for a no.
function Wait-Until([string]$What, [scriptblock]$Is, [int]$Seconds = 5) {
    $waited = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $why = ''
        try { if (& $Is) { return } } catch { $why = ": $($_.Exception.Message)" }
        if ($waited.Elapsed.TotalSeconds -ge $Seconds) { throw "$What did not come within $Seconds s$why" }
        Start-Sleep -Milliseconds 200
    }
}

# Every part of $Window that UI Automation has, from the whole of it down.
function Get-Parts($Window) {
    $all = [Windows.Automation.Condition]::TrueCondition
    return @($Window.FindAll([Windows.Automation.TreeScope]::Descendants, $all))
}

# Waits until the bar of $Window has the button $Size, which is Maximize or Restore, and Close is in the window's
# corner, on the screen. Gives the parts of the bar by their names. UI Automation may add the buttons of a title bar of
# Windows' own, which have the same names. Those are left out.
function Wait-Bar($Window, [IntPtr]$Handle, [string]$Size, [int]$Seconds = 5) {
    $found = @{}
    Wait-Until "the bar with `"$Size`"" -Seconds $Seconds -Is {
        $titleBar = [Windows.Automation.ControlType]::TitleBar
        $walker = [Windows.Automation.TreeWalker]::ControlViewWalker
        $wanted = @('lazymkv', 'Status', 'Help', 'Minimize', $Size, 'Close')
        $bar = @{}
        foreach ($part in Get-Parts $Window) {
            $name = $part.Current.Name
            if ($name -notin $wanted -or $part.Current.ControlType -eq $titleBar) { continue }
            $around = $walker.GetParent($part)
            if ($null -ne $around -and $around.Current.ControlType -eq $titleBar) { continue }
            $bar[$name] = $part
        }
        $missing = @($wanted | Where-Object { -not $bar.ContainsKey($_) })
        if ($missing.Count -gt 0) { throw "no $($missing -join ', ')" }
        $box = $bar['Close'].Current.BoundingRectangle
        $inside = [AppStart.User32]::InsideOf($Handle)
        if ([Math]::Abs($box.Right - $inside[2]) -gt 1 -or [Math]::Abs($box.Top - $inside[1]) -gt 1) {
            throw "Close has its corner at $($box.Right), $($box.Top), and the window at $($inside[2]), $($inside[1])"
        }
        $screen = [Windows.Forms.Screen]::FromHandle($Handle).Bounds
        if ($box.Right -gt $screen.Right -or $box.Top -lt $screen.Top) {
            throw "Close has its corner at $($box.Right), $($box.Top), which is not on the screen"
        }
        $found.Bar = $bar
        $true
    }
    return $found.Bar
}

# Prints what UI Automation has in the first 72 pixels of the window, which is the bar. It is only to look at: whether
# there are buttons of Windows' own beside the app's.
function Show-Bar($Window, [IntPtr]$Handle) {
    try {
        $end = [AppStart.User32]::InsideOf($Handle)[1] + 72
        $parts = foreach ($part in Get-Parts $Window) {
            $box = $part.Current.BoundingRectangle
            if (-not $box.IsEmpty -and $box.Top -ge $end) { continue }
            $kind = $part.Current.ControlType.ProgrammaticName -replace '^ControlType\.'
            "$kind `"$($part.Current.Name)`"$(if ($box.IsEmpty) { ' (no place)' })"
        }
        "- In the bar: $($parts -join ', ')"
    } catch {
        "- In the bar: not known, $($_.Exception.Message)"
    }
}

# The middle of a part, on the screen.
function Get-Middle($Part) {
    $box = $Part.Current.BoundingRectangle
    return @([int](($box.Left + $box.Right) / 2), [int](($box.Top + $box.Bottom) / 2))
}

# The middle of the widest room between two parts of $Bar, on the line through the middle of the window's buttons.
function Get-EmptyPlace($Bar) {
    $x, $y = Get-Middle $Bar['Minimize']
    $boxes = @('lazymkv', 'Status', 'Help', 'Minimize' | ForEach-Object { $Bar[$_].Current.BoundingRectangle })
    $boxes = @($boxes | Where-Object { $_.Top -le $y -and $_.Bottom -ge $y } | Sort-Object -Property Left)
    $widest = 0
    for ($i = 1; $i -lt $boxes.Count; $i++) {
        $room = $boxes[$i].Left - $boxes[$i - 1].Right
        if ($room -gt $widest) {
            $widest = $room
            $x = [int]($boxes[$i].Left - $room / 2)
        }
    }
    if ($widest -lt 20) { throw "the bar has no empty part, only $widest pixels" }
    return @($x, $y)
}

# Moves the mouse to $Place, which is on $Part of the app's window, in one move, and waits until the window says $Code
# of it. The mouse is not moved a second time for that. With -Rest it then stays there until the window has drawn what
# comes of it.
#
# The window goes by the last place of the mouse that it was told of, for whatever place it is asked. It takes only
# Windows' own question as a move of the mouse, and not one from another program, such as this. So it says here what it
# was told by Windows, and the question lights nothing.
function Move-Mouse([IntPtr]$Handle, [string]$Part, [int[]]$Place, [int]$Code, [switch]$Rest) {
    $x, $y = $Place
    $done = @{ Moved = $false }
    Wait-Until "$Code from the window for the mouse on $Part" {
        if (-not $done.Moved) {
            if ([AppStart.User32]::WindowAt($x, $y) -ne $Handle) { throw "another window is at $x, $y" }
            if (-not [AppStart.User32]::SetCursorPos($x, $y)) { throw 'the mouse cannot be moved' }
            $done.Moved = $true
        }
        $says = [AppStart.User32]::PartAt($Handle, $x, $y)
        if ($says -ne $Code) { throw "it says $says at $x, $y" }
        $true
    }
    if ($Rest) { Start-Sleep -Milliseconds 500 }
}

# Makes sure that the picture that the window gave the mouse last is $Number of Windows' own. By it Windows shows what
# it takes the place under the mouse for. Reads it once and says yes, or throws with all that is known of the mouse.
function Confirm-Picture([IntPtr]$Handle, [string]$What, [int]$Number) {
    $wanted = [AppStart.User32]::LoadCursorW([IntPtr]::Zero, [IntPtr]$Number)
    if ($wanted -eq [IntPtr]::Zero) { throw "Windows has no picture $Number for the mouse" }
    $picture = [AppStart.User32]::PictureFrom($Handle)
    if ($picture -ne $wanted) {
        throw "$What has the picture $picture and not $wanted ($([AppStart.User32]::MouseFacts()))"
    }
    return $true
}

# Presses a button of the mouse where it is.
function Push-MouseButton([switch]$Right) {
    $down, $up = if ($Right) { 0x08, 0x10 } else { 0x02, 0x04 } # MOUSEEVENTF_RIGHTDOWN and so on
    $pressed.LetGo = $up
    [AppStart.User32]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 50
}

# Lets go of the button of the mouse that is down, if one is.
function Undo-MouseButton {
    if ($pressed.LetGo -eq 0) { return }
    [AppStart.User32]::mouse_event($pressed.LetGo, 0, 0, 0, [UIntPtr]::Zero)
    $pressed.LetGo = 0
    Start-Sleep -Milliseconds 50
}

# Presses a button of the mouse where it is, and lets it go.
function Invoke-Click([int]$Times = 1, [switch]$Right) {
    for ($i = 0; $i -lt $Times; $i++) {
        Push-MouseButton -Right:$Right
        Undo-MouseButton
    }
}

# The color of the screen at $Place, as red, green and blue. The mouse itself is not in it.
function Get-Color([int[]]$Place) {
    $pixel = [Drawing.Bitmap]::new(1, 1)
    try {
        $graphics = [Drawing.Graphics]::FromImage($pixel)
        try { $graphics.CopyFromScreen($Place[0], $Place[1], 0, 0, $pixel.Size) } finally { $graphics.Dispose() }
        $color = $pixel.GetPixel(0, 0)
        return @([int]$color.R, [int]$color.G, [int]$color.B)
    } finally {
        $pixel.Dispose()
    }
}

# Waits until the screen has $Color, which is #RRGGBB, at $Place. Red, green and blue can each be a little off. The
# mouse is not moved meanwhile.
function Wait-Color([string]$Part, [int[]]$Place, [string]$Color) {
    $wanted = @(1, 3, 5 | ForEach-Object { [Convert]::ToInt32($Color.Substring($_, 2), 16) })
    Wait-Until "$Color on $Part" {
        $red, $green, $blue = Get-Color $Place
        $off = @(($red - $wanted[0]), ($green - $wanted[1]), ($blue - $wanted[2]) | ForEach-Object { [Math]::Abs($_) })
        if (($off | Measure-Object -Maximum).Maximum -gt 8) {
            throw ('it is #{0:X2}{1:X2}{2:X2} at {3}, {4}' -f $red, $green, $blue, $Place[0], $Place[1])
        }
        $true
    }
}

# Presses these keys one after the other and lets them go in the other order, while the app's window is in front.
function Send-Keys([IntPtr]$Handle, [byte[]]$Keys) {
    Wait-Until "the app's window in front" { [AppStart.User32]::GetForegroundWindow() -eq $Handle }
    foreach ($key in $Keys) { [AppStart.User32]::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
    [Array]::Reverse($Keys)
    foreach ($key in $Keys) { [AppStart.User32]::keybd_event($key, 0, 2, [UIntPtr]::Zero) } # KEYEVENTF_KEYUP
}

# Whether two places on the screen are the same, but for the few pixels that a menu's shadow or round corner can take.
function Test-Near([int]$One, [int]$Other) {
    return [Math]::Abs($One - $Other) -le 12
}

# Waits for the window's menu after $After, and closes it with Esc. With -AtMouse one of the menu's corners must be
# where the mouse is, or where the screen ends, since Windows moves a menu in from there. After Alt+Space Windows can
# take a second Esc: the first one closes the menu, and the keys still go to the place where it was.
function Close-Menu([Diagnostics.Process]$Process, [IntPtr]$Handle, [string]$After, [switch]$AtMouse) {
    Wait-Until "the window's menu after $After" { [AppStart.User32]::HasMenu($Process.Id) }
    if ($AtMouse) {
        Wait-Until 'a corner of the menu at the mouse' {
            $left, $top, $right, $bottom = [AppStart.User32]::EdgesOf([AppStart.User32]::MenuOf($Process.Id))
            $x, $y = [AppStart.User32]::MousePlace()
            $screen = [Windows.Forms.Screen]::FromHandle($Handle).Bounds
            $across = (Test-Near $left $x) -or (Test-Near $right $x) -or (Test-Near $right $screen.Right)
            $down = (Test-Near $top $y) -or (Test-Near $bottom $y) -or (Test-Near $bottom $screen.Bottom)
            if (-not ($across -and $down)) { throw "it is from $left, $top to $right, $bottom, the mouse at $x, $y" }
            $true
        }
    }
    Wait-Until "the end of the menu after $After" {
        Send-Keys $Handle 0x1B
        Start-Sleep -Milliseconds 300
        -not [AppStart.User32]::HasMenu($Process.Id) -and -not [AppStart.User32]::IsInMenu($Handle)
    }
}

# A place near the corner of one of the window's buttons, beside its sign.
function Get-Corner($Part) {
    $box = $Part.Current.BoundingRectangle
    return @([int]($box.Left + 6), [int]($box.Top + 6))
}

# Looks at the colors that the mouse gives the buttons. They are in `NEON` in crates/app-model/src/colors.rs: `black` is
# the bar's ground, `close_hover` and `hover` are under the mouse, and `pressed` is under a press.
function Test-Looks([IntPtr]$Handle, $Bar) {
    $onMinimize = Get-Corner $Bar['Minimize']
    $onClose = Get-Corner $Bar['Close']
    $box = $Bar['Help'].Current.BoundingRectangle
    $onHelp = @([int]($box.Left + 14), [int](($box.Top + $box.Bottom) / 2)) # in its face, beside the letters

    Move-Mouse $Handle 'Help' (Get-Middle $Bar['Help']) 1 -Rest
    Move-Mouse $Handle 'Close' (Get-Middle $Bar['Close']) 20 -Rest
    Save-Screen 'screen-mouse-on-close.png'
    Wait-Color 'Close, where the mouse is' $onClose '#B3122E'
    Move-Mouse $Handle 'Help' (Get-Middle $Bar['Help']) 1 -Rest
    Wait-Color 'Help, where the mouse is' $onHelp '#342B4F'
    Wait-Color 'Close without the mouse' $onClose '#0E0B12'
    '- The look: Close and Help are lit after one jump of the mouse, and only while it is there'

    Move-Mouse $Handle 'Minimize' (Get-Middle $Bar['Minimize']) 8
    Push-MouseButton
    Wait-Color 'Minimize, which is pressed' $onMinimize '#241E36'
    Move-Mouse $Handle 'the empty part' (Get-EmptyPlace $Bar) 2
    Undo-MouseButton
    Wait-Color 'Minimize without the mouse' $onMinimize '#0E0B12'
    Start-Sleep -Seconds 1 # for what must not come
    if ([AppStart.User32]::IsIconic($Handle)) { throw 'a press on Minimize, let go beside it, minimized the window' }
    '- A press on Minimize: it shows, and does nothing when it is let go beside the button'
}

# Moves the window by the empty part of the bar, where the mouse comes in one jump from Help, and puts it back.
function Test-Drag([IntPtr]$Handle, $Bar) {
    $before = [AppStart.User32]::EdgesOf($Handle)
    Move-Mouse $Handle 'Help' (Get-Middle $Bar['Help']) 1
    $x, $y = Get-EmptyPlace $Bar
    Move-Mouse $Handle 'the empty part' @($x, $y) 2
    Push-MouseButton
    # In steps, as a hand does it, and down, where the window is under the mouse even if it does not come along.
    foreach ($lower in 10, 20, 30, 40) {
        if (-not [AppStart.User32]::SetCursorPos($x, $y + $lower)) { throw 'the mouse cannot be moved' }
        Start-Sleep -Milliseconds 50
    }
    Undo-MouseButton
    Wait-Until 'the window 40 pixels lower, where the mouse took it,' {
        $now = [AppStart.User32]::EdgesOf($Handle)
        if ([Math]::Abs($now[0] - $before[0]) -gt 2 -or [Math]::Abs($now[1] - $before[1] - 40) -gt 2) {
            throw "it is at $($now[0]), $($now[1]), and was at $($before[0]), $($before[1])"
        }
        $true
    }
    # SWP_NOSIZE, SWP_NOZORDER, SWP_NOACTIVATE and SWP_ASYNCWINDOWPOS.
    $null = [AppStart.User32]::SetWindowPos($Handle, [IntPtr]::Zero, $before[0], $before[1], 0, 0, 0x4015)
    Wait-Until 'the window back in its place' { [AppStart.User32]::EdgesOf($Handle)[1] -eq $before[1] }
    '- A press on the empty part: it moves the window, after one jump of the mouse from Help'
}

# Tries the bar 2 pixels below the window's edge, and leaves the window filling the screen by a click on Maximize there.
function Test-TopEdge([IntPtr]$Handle, $Bar) {
    $top = [AppStart.User32]::InsideOf($Handle)[1] + 2
    # HTMINBUTTON, HTCLOSE, HTCAPTION, HTTOP and HTMAXBUTTON.
    Move-Mouse $Handle 'the top of Minimize' @((Get-Middle $Bar['Minimize'])[0], $top) 8
    Move-Mouse $Handle 'the top of Close' @((Get-Middle $Bar['Close'])[0], $top) 20
    # The empty part first, and only then its top, so that no button is what the window was told of last.
    Move-Mouse $Handle 'the empty part' (Get-EmptyPlace $Bar) 2
    Move-Mouse $Handle 'the top of the empty part' @((Get-EmptyPlace $Bar)[0], $top) 12
    "- The mouse here: $([AppStart.User32]::MouseFacts())"
    $edge = 'the mouse on the top of the empty part'
    Wait-Until "the arrows for the size, with $edge," { Confirm-Picture $Handle $edge 32645 } # IDC_SIZENS
    # A second time, so that it is known that reading the picture does not change it.
    Start-Sleep -Milliseconds 500
    $null = Confirm-Picture $Handle "$edge, read again," 32645
    # What the window says after this one jump is right in any case, since it was told of the place by then. The
    # picture shows what it said when Windows asked. It is read once, when Maximize is lit and so the jump is behind the
    # window, since a second reading could find what comes of the first one.
    Move-Mouse $Handle 'the top of Maximize' @((Get-Middle $Bar['Maximize'])[0], $top) 9
    Wait-Color 'Maximize, with the mouse on its top' (Get-Corner $Bar['Maximize']) '#342B4F'
    $null = Confirm-Picture $Handle 'the mouse on the top of Maximize, after one jump from the edge,' 32512 # IDC_ARROW
    Invoke-Click
    Wait-Until 'the whole screen after a click on the top of Maximize' { [AppStart.User32]::IsZoomed($Handle) }
    "- The window's top edge: it is the buttons' where they are, at once, and changes the size beside them"
}

# Makes sure that Close ends where the screen ends, while the window fills it, and that the last pixel there is Close.
function Test-RightEdge([IntPtr]$Handle, $Bar, [string]$When) {
    $end = [Windows.Forms.Screen]::FromHandle($Handle).WorkingArea.Right
    Wait-Until "the end of Close at the screen's end $When" {
        $right = $Bar['Close'].Current.BoundingRectangle.Right
        if ([Math]::Abs($right - $end) -ge 1) { throw "Close ends at $right, and the screen at $end" }
        $true
    }
    # From another part, so that it is this move by which the window says Close.
    Move-Mouse $Handle "the empty part $When" (Get-EmptyPlace $Bar) 2
    Move-Mouse $Handle "the last pixel of Close $When" @(($end - 1), (Get-Middle $Bar['Close'])[1]) 20
}

# Does all of 6 up to the click on Close, for which it leaves the mouse there.
function Test-Bar([Diagnostics.Process]$Process) {
    $window = Get-Window $Process
    $handle = [IntPtr]$window.Current.NativeWindowHandle
    # The program tells of its parts only a moment after the first question.
    $bar = Wait-Bar $window $handle 'Maximize' -Seconds 15
    Show-Bar $window $handle

    Invoke-Button $bar['Minimize']
    Wait-Until 'the window in the taskbar' { [AppStart.User32]::IsIconic($handle) }
    $null = [AppStart.User32]::ShowWindowAsync($handle, 9) # SW_RESTORE
    Wait-Until 'the window back from the taskbar' { -not [AppStart.User32]::IsIconic($handle) }
    $bar = Wait-Bar $window $handle 'Maximize'
    Invoke-Button $bar['Maximize']
    Wait-Until 'the window on the whole screen' { [AppStart.User32]::IsZoomed($handle) }
    $bar = Wait-Bar $window $handle 'Restore'
    Invoke-Button $bar['Restore']
    Wait-Until 'the old size after Restore' { -not [AppStart.User32]::IsZoomed($handle) }
    $bar = Wait-Bar $window $handle 'Maximize'
    "- A screen reader's presses: Minimize, Maximize and Restore work"

    # Above the windows of all other programs until it is closed, so that no click goes to one of them. HWND_TOPMOST;
    # SWP_NOSIZE, SWP_NOMOVE, SWP_NOACTIVATE and SWP_ASYNCWINDOWPOS.
    $null = [AppStart.User32]::SetWindowPos($handle, [IntPtr](-1), 0, 0, 0, 0, 0x4013)

    # HTMINBUTTON, HTCAPTION, HTCLIENT, HTCLOSE and HTMAXBUTTON.
    Move-Mouse $handle 'Minimize' (Get-Middle $bar['Minimize']) 8
    Move-Mouse $handle 'the name' (Get-Middle $bar['lazymkv']) 2
    Move-Mouse $handle 'Status' (Get-Middle $bar['Status']) 1
    Move-Mouse $handle 'the empty part' (Get-EmptyPlace $bar) 2
    Move-Mouse $handle 'Help' (Get-Middle $bar['Help']) 1
    Move-Mouse $handle 'Close' (Get-Middle $bar['Close']) 20
    Move-Mouse $handle 'Maximize' (Get-Middle $bar['Maximize']) 9
    '- Under the mouse: Windows is told of each part of the bar'
    Test-Looks $handle $bar

    Move-Mouse $handle 'Maximize' (Get-Middle $bar['Maximize']) 9
    Invoke-Click
    Wait-Until 'the whole screen after a click on Maximize' { [AppStart.User32]::IsZoomed($handle) }
    $bar = Wait-Bar $window $handle 'Restore'
    Move-Mouse $handle 'the empty part' (Get-EmptyPlace $bar) 2
    Invoke-Click -Times 2
    Wait-Until 'the old size after a double-click' { -not [AppStart.User32]::IsZoomed($handle) }
    $bar = Wait-Bar $window $handle 'Maximize'
    '- The mouse: a click on Maximize and a double-click on the empty part work'
    Test-Drag $handle $bar
    $bar = Wait-Bar $window $handle 'Maximize'

    Test-TopEdge $handle $bar
    $bar = Wait-Bar $window $handle 'Restore'
    Test-RightEdge $handle $bar 'before a new scale'
    if (-not [AppStart.User32]::TellScale($handle)) { throw 'the window did not take the message of a new scale' }
    Start-Sleep -Seconds 1 # until UI Automation has what comes of it, and not still the places from before
    Test-RightEdge $handle $bar 'after a new scale'
    Invoke-Button $bar['Restore']
    Wait-Until 'the old size after a new scale' { -not [AppStart.User32]::IsZoomed($handle) }
    $bar = Wait-Bar $window $handle 'Maximize'
    "- The window on the whole screen: Close goes to the screen's last pixel, also after a new scale"

    Send-Keys $handle 0x12, 0x20 # Alt and Space
    Close-Menu $Process $handle 'Alt+Space'
    Move-Mouse $handle 'the empty part' (Get-EmptyPlace $bar) 2
    Invoke-Click -Right
    Close-Menu $Process $handle 'a right-click' -AtMouse
    "- The window's menu: Alt+Space and a right-click open it, the second one at the mouse, and Esc closes it"

    Move-Mouse $handle 'Close' (Get-Middle $bar['Close']) 20
}

# Makes the window of $Process as small as it can be, waits until the button $Name is below its edge, and presses it as
# a screen reader does. Prints the names of all buttons in their order, with the window's own. The program tells of its
# buttons only a moment after the first question, and of their new places a moment after the new size, so this asks for
# up to $Seconds. One question to a program that hangs can take longer than that, but UI Automation has limits of its
# own.
function Invoke-HiddenButton([Diagnostics.Process]$Process, [string]$Name, [int]$Seconds) {
    $isButton = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Button)
    $window = Get-Window $Process
    $window.GetCurrentPattern([Windows.Automation.TransformPattern]::Pattern).Resize(640, 480)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($true) {
        $buttons = @($window.FindAll([Windows.Automation.TreeScope]::Descendants, $isButton))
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
                Invoke-Button $button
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
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while ($true) {
            [uint32]$owner = 0 # stays 0 when no window is in front
            $front = [AppStart.User32]::GetForegroundWindow()
            $null = [AppStart.User32]::GetWindowThreadProcessId($front, [ref]$owner)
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

# Starts the shipped program with these arguments.
function Start-Shipped([string]$Arguments) {
    # $Shipped is Test-Shipped's, the caller.
    $process = Start-Process -FilePath $Shipped -ArgumentList $Arguments -PassThru
    $started.Add($process)
    $null = $process.Handle
    return $process
}

# Does all of 8. Nothing is in the program that the trial's probe file would be, so it is looked at from outside.
function Test-Shipped([string]$Shipped) {
    if (@(Get-Process -Name 'lazymkv' -ErrorAction SilentlyContinue).Count -gt 0) {
        throw 'a lazymkv.exe runs already, so the shipped one cannot be tried'
    }
    $since = [DateTime]::UtcNow
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $first = Start-Shipped '--elevated --quiet'
    # The app writes its log only while it holds its names, so a further start now hands over and ends.
    # Wait-Until catches what its block throws, so an end of the program only ends the wait, and is told after it.
    Wait-Until 'the log of the shipped program' -Seconds 60 -Is {
        $first.HasExited -or
        ((Test-Path -LiteralPath $shippedLog) -and (Get-Item -LiteralPath $shippedLog).LastWriteTimeUtc -ge $since)
    }
    if ($first.HasExited) { throw "the shipped program ended with code $($first.ExitCode)" }
    $further = Start-Shipped '--elevated --quiet'
    if (-not $further.WaitForExit(5000)) { throw 'a further start of the shipped program did not end within 5 s' }
    if ($further.ExitCode -ne 0) { throw "a further start of the shipped program ended with code $($further.ExitCode)" }
    $took = [Math]::Round($clock.Elapsed.TotalSeconds, 1)
    "- Shipped program: a further start was turned away $took s after the first"

    $rest = [int](10000 - $clock.Elapsed.TotalMilliseconds)
    if ($rest -gt 0) { $null = $first.WaitForExit($rest) }
    if ($first.HasExited) { throw "the shipped program ended with code $($first.ExitCode)" }
    $seen = @([AppStart.User32]::SeenWindowsOf($first.Id))
    if ($seen.Count -gt 0) { throw "started with --quiet, the shipped program has a window: $($seen -join ', ')" }
    '- Shipped program: it runs after 10 s and has no window'

    $open = Start-Shipped '--elevated'
    if (-not $open.WaitForExit(5000)) { throw 'the start without --quiet did not end within 5 s' }
    if ($open.ExitCode -ne 0) { throw "the start without --quiet ended with code $($open.ExitCode)" }
    $clock.Restart()
    Wait-Until 'the window of the shipped program' -Seconds 10 -Is {
        @([AppStart.User32]::SeenWindowsOf($first.Id) | Where-Object { $_ -ne '#32770' }).Count -gt 0
    }
    "- Shipped program: its window after $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s, by a start without --quiet"
    if ($first.WaitForExit(2000)) { throw "the shipped program ended with code $($first.ExitCode)" }
    Save-Screen 'screen-shipped.png'
    $first.Kill()
    if (-not $first.WaitForExit(10000)) { throw 'the shipped program did not end within 10 s of the kill' }
    $crashes = @(Get-Content -LiteralPath $shippedLog) -match '^\S+ \S+ crashed( at .+:\d+)?$'
    if ($crashes.Count -gt 0) { throw "the shipped program's log has a crash: $($crashes -join '; ')" }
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

    $window = Get-Window $app
    # The program tells of its parts only a moment after the first question.
    $bar = Wait-Bar $window ([IntPtr]$window.Current.NativeWindowHandle) 'Maximize' -Seconds 15
    Invoke-Button $bar['Close']
    Wait-Closed $app 1
    Open-Again $app 2

    Test-Bar $app
    Invoke-Click
    Wait-Closed $app 2
    Open-Again $app 3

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

    Test-Shipped $Shipped
} catch {
    Save-Screen 'screen-at-the-failure.png'
    throw
} finally {
    Undo-MouseButton # down only after a failure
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
    if (Test-Path -LiteralPath $shippedLog -PathType Leaf) {
        Copy-Item -LiteralPath $shippedLog -Destination (Join-Path $Kept 'shipped-app.log') -Force
        foreach ($line in @(Get-Content -LiteralPath $shippedLog -Tail 10)) { "- Shipped program's log: $line" }
    }
    if (Test-Path -LiteralPath $log -PathType Leaf) {
        foreach ($line in @(Get-Content -LiteralPath $log -Tail 20)) { "- Log: $line" }
    } else {
        '- Log: none, so the program refused its data folder or did not come so far'
    }
}
