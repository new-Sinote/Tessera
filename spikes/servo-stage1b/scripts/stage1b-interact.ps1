param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\servo-stage1b-gate.exe'),
    [string]$Page = (Join-Path $PSScriptRoot '..\test-page-stage1b.html'),
    [string]$EvidenceDir = (Join-Path $PSScriptRoot '..\evidence\interaction')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Stage1bNative {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT pt);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int h, bool repaint);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint mapType);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();

    public static bool ForceForeground(IntPtr hWnd) {
        ShowWindow(hWnd, 5);
        uint pid;
        uint targetThread = GetWindowThreadProcessId(hWnd, out pid);
        uint currentThread = GetCurrentThreadId();
        IntPtr fg = GetForegroundWindow();
        uint fgPid;
        uint fgThread = fg != IntPtr.Zero ? GetWindowThreadProcessId(fg, out fgPid) : 0;
        bool attachedTarget = targetThread != 0 && targetThread != currentThread && AttachThreadInput(currentThread, targetThread, true);
        bool attachedFg = fgThread != 0 && fgThread != currentThread && AttachThreadInput(currentThread, fgThread, true);
        const uint flags = 0x0001 | 0x0002 | 0x0040;
        BringWindowToTop(hWnd);
        SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, flags);
        SetWindowPos(hWnd, new IntPtr(-2), 0, 0, 0, 0, flags);
        SetForegroundWindow(hWnd);
        if (attachedFg) { AttachThreadInput(currentThread, fgThread, false); }
        if (attachedTarget) { AttachThreadInput(currentThread, targetThread, false); }
        Thread.Sleep(150);
        return GetForegroundWindow() == hWnd;
    }

    public static IntPtr FindWindowForProcess(int pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) => {
            uint wpid;
            GetWindowThreadProcessId(h, out wpid);
            if (wpid == (uint)pid && IsWindowVisible(h)) {
                var sb = new StringBuilder(1024);
                GetWindowText(h, sb, sb.Capacity);
                if (sb.Length > 0) { found = h; return false; }
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string Title(IntPtr hWnd) {
        var sb = new StringBuilder(4096);
        GetWindowText(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static int[] ClientSize(IntPtr hWnd) {
        RECT r;
        GetClientRect(hWnd, out r);
        return new int[] { r.Right - r.Left, r.Bottom - r.Top };
    }

    public static int[] ClientOrigin(IntPtr hWnd) {
        POINT p;
        p.X = 0; p.Y = 0;
        ClientToScreen(hWnd, ref p);
        return new int[] { p.X, p.Y };
    }

    public static int[] WindowRect(IntPtr hWnd) {
        RECT r;
        GetWindowRect(hWnd, out r);
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }

    public static void ClickAtScreen(int x, int y) {
        SetCursorPos(x, y);
        Thread.Sleep(140);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(90);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
    }

    public static void ClickAtClient(IntPtr hWnd, int x, int y) {
        int[] o = ClientOrigin(hWnd);
        ClickAtScreen(o[0] + x, o[1] + y);
    }

    public static void WheelAtClient(IntPtr hWnd, int x, int y, int delta) {
        int[] o = ClientOrigin(hWnd);
        SetCursorPos(o[0] + x, o[1] + y);
        Thread.Sleep(140);
        mouse_event(0x0800, 0, 0, unchecked((uint)delta), UIntPtr.Zero);
        Thread.Sleep(100);
    }

    public static void KeyDown(byte vk) {
        byte scan = (byte)MapVirtualKey(vk, 0);
        keybd_event(vk, scan, 0, UIntPtr.Zero);
    }

    public static void KeyUp(byte vk) {
        byte scan = (byte)MapVirtualKey(vk, 0);
        keybd_event(vk, scan, 2, UIntPtr.Zero);
    }

    public static void KeyTap(byte vk) {
        KeyDown(vk);
        Thread.Sleep(45);
        KeyUp(vk);
        Thread.Sleep(75);
    }

    public static void Chord(byte modifierVk, byte vk) {
        KeyDown(modifierVk);
        Thread.Sleep(70);
        KeyTap(vk);
        Thread.Sleep(35);
        KeyUp(modifierVk);
        Thread.Sleep(90);
    }

    public static void TypeText(string text) {
        byte shift = 0x10;
        foreach (char ch in text) {
            byte vk = 0;
            bool needShift = false;
            if (ch >= 'a' && ch <= 'z') { vk = (byte)Char.ToUpperInvariant(ch); }
            else if (ch >= 'A' && ch <= 'Z') { vk = (byte)ch; needShift = true; }
            else if (ch >= '0' && ch <= '9') { vk = (byte)ch; }
            else {
                switch (ch) {
                    case ':': vk = 0xBA; needShift = true; break;
                    case ';': vk = 0xBA; break;
                    case '/': vk = 0xBF; break;
                    case '?': vk = 0xBF; needShift = true; break;
                    case '.': vk = 0xBE; break;
                    case ',': vk = 0xBC; break;
                    case '-': vk = 0xBD; break;
                    case '_': vk = 0xBD; needShift = true; break;
                    case '=': vk = 0xBB; break;
                    case ' ': vk = 0x20; break;
                    case '\\': vk = 0xDC; break;
                    default: break;
                }
            }
            if (vk == 0) { continue; }
            if (needShift) { KeyDown(shift); Thread.Sleep(18); }
            byte scan = (byte)MapVirtualKey(vk, 0);
            keybd_event(vk, scan, 0, UIntPtr.Zero);
            Thread.Sleep(22);
            keybd_event(vk, scan, 2, UIntPtr.Zero);
            if (needShift) { KeyUp(shift); }
            Thread.Sleep(38);
        }
        Thread.Sleep(120);
    }
}
'@

New-Item -ItemType Directory -Force -Path $EvidenceDir | Out-Null
$Exe = (Resolve-Path $Exe).Path
$Page = (Resolve-Path $Page).Path
$stderrLog = Join-Path $EvidenceDir 'stderr-trace.log'
$stdoutLog = Join-Path $EvidenceDir 'stdout.log'
Remove-Item -LiteralPath $stderrLog, $stdoutLog -ErrorAction SilentlyContinue

function Get-TraceText {
    if (-not (Test-Path -LiteralPath $stderrLog)) { return '' }
    try {
        $fs = [System.IO.File]::Open($stderrLog, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $sr = New-Object System.IO.StreamReader($fs)
        $text = $sr.ReadToEnd()
        $sr.Close()
        $fs.Close()
        return $text
    } catch {
        return ''
    }
}

function Wait-Title {
    param([IntPtr]$Hwnd, [scriptblock]$Predicate, [int]$TimeoutMs = 30000)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        $title = [Stage1bNative]::Title($Hwnd)
        if (& $Predicate $title) { return $title }
        Start-Sleep -Milliseconds 120
    }
    return [Stage1bNative]::Title($Hwnd)
}

function Wait-Trace {
    param([scriptblock]$Predicate, [int]$TimeoutMs = 20000)
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        $text = Get-TraceText
        if (& $Predicate $text) { return $text }
        Start-Sleep -Milliseconds 120
    }
    return (Get-TraceText)
}

function Get-LastContentGeometry {
    $text = Get-TraceText
    $matches = [regex]::Matches($text, 'viewport=(\d+)x(\d+)@([\d.]+) content=([\d.]+),([\d.]+) ([\d.]+)x([\d.]+)')
    if ($matches.Count -eq 0) { return $null }
    $m = $matches[$matches.Count - 1]
    return @{
        width_px = [int]$m.Groups[1].Value
        height_px = [int]$m.Groups[2].Value
        scale = [double]$m.Groups[3].Value
        left = [double]$m.Groups[4].Value
        top = [double]$m.Groups[5].Value
        width = [double]$m.Groups[6].Value
        height = [double]$m.Groups[7].Value
    }
}

function Get-PageClickClientPoint {
    param([IntPtr]$Hwnd, [double]$PageX, [double]$PageY)
    $geo = Get-LastContentGeometry
    if ($null -eq $geo) { throw 'no trace content geometry available yet' }
    $s = $geo.scale
    $x = [int][math]::Round($geo.left * $s + $PageX * $s)
    $y = [int][math]::Round($geo.top * $s + $PageY * $s)
    return @{ x = $x; y = $y }
}

function Save-ClientScreenshot {
    param([IntPtr]$Hwnd, [string]$Path)
    for ($attempt = 1; $attempt -le 6; $attempt++) {
        [void][Stage1bNative]::ForceForeground($Hwnd)
        Start-Sleep -Milliseconds 180
        $size = [Stage1bNative]::ClientSize($Hwnd)
        $origin = [Stage1bNative]::ClientOrigin($Hwnd)
        if ($size[0] -gt 0 -and $size[1] -gt 0) {
            try {
                $bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
                $graphics = [System.Drawing.Graphics]::FromImage($bmp)
                $graphics.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
                $graphics.Dispose()
                $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
                $bmp.Dispose()
                if ((Test-Path -LiteralPath $Path) -and ((Get-Item -LiteralPath $Path).Length -gt 2000)) {
                    return @{ path = $Path; width = $size[0]; height = $size[1] }
                }
            } catch {
                Start-Sleep -Milliseconds 300
            }
        }
        Start-Sleep -Milliseconds 250
    }
    throw "failed to capture screenshot $Path"
}

$results = [ordered]@{
    started_at = (Get-Date).ToString('o')
    exe = $Exe
    exe_bytes = (Get-Item $Exe).Length
    page = $Page
    steps = @()
    exit = $null
    stdout = $null
    stderr = $null
}
$steps = New-Object System.Collections.ArrayList
$proc = $null
$hwnd = [IntPtr]::Zero
$exitInfo = $null
$stderrText = ''
$stdoutText = ''

function Add-Step {
    param([string]$Name, [bool]$Passed, [string]$Expected, [string]$Actual, [string]$Screenshot = '')
    [void]$steps.Add([ordered]@{
        name = $Name
        passed = $Passed
        expected = $Expected
        actual = $Actual
        screenshot = $Screenshot
    })
    Write-Host ("[{0}] {1}: {2}" -f $(if ($Passed) { 'PASS' } else { 'FAIL' }), $Name, $Actual)
}

try {
    $env:STAGE1B_TRACE_FRAMES = '1'
    $proc = Start-Process -FilePath $Exe -ArgumentList "`"$Page`"" -PassThru -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog
    # Force PowerShell to keep the process handle so ExitCode is readable later
    # when stdout/stderr are redirected (otherwise WaitForExit leaves it null).
    $null = $proc.Handle
    Remove-Item Env:\STAGE1B_TRACE_FRAMES -ErrorAction SilentlyContinue
    Write-Host "launched pid=$($proc.Id) exe=$Exe"

    $wait = [System.Diagnostics.Stopwatch]::StartNew()
    while ($wait.ElapsedMilliseconds -lt 30000 -and $hwnd -eq [IntPtr]::Zero) {
        if ($proc.HasExited) { break }
        $hwnd = [Stage1bNative]::FindWindowForProcess($proc.Id)
        if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 150 }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "window for pid $($proc.Id) did not appear (exited=$($proc.HasExited))" }
    $focused = $false
    for ($i = 0; $i -lt 10 -and -not $focused; $i++) {
        $focused = [Stage1bNative]::ForceForeground($hwnd)
        if (-not $focused) { Start-Sleep -Milliseconds 150 }
    }
    Add-Step -Name 'window brought to foreground' -Passed $focused -Expected 'foreground=True' -Actual "foreground=$focused"

    $initialTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 30000 -Predicate {
        param($t) return $t -match '^stage1b clicks=0 text= scroll=0 focused=false - Tessera Stage 1b$'
    }
    $initialOk = $initialTitle -match '^stage1b clicks=0 text= scroll=0 focused=false - Tessera Stage 1b$'
    $traceReady = Wait-Trace -TimeoutMs 10000 -Predicate { param($t) return $t -match 'content=\d' }
    $geo = Get-LastContentGeometry
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '01-loaded.png')
    Add-Step -Name 'local interaction page loaded' -Passed ($initialOk -and $null -ne $geo) `
        -Expected 'stage1b clicks=0 ... focused=false' -Actual ("title={0} geometry={1}" -f $initialTitle, $(if ($null -ne $geo) { "viewport=$($geo.width_px)x$($geo.height_px) top=$($geo.top)" } else { 'none' })) `
        -Screenshot $shot.path
    if ($null -eq $geo) { throw 'content geometry not found in trace' }

    # 1) Page button click.
    $p = Get-PageClickClientPoint -Hwnd $hwnd -PageX 130 -PageY 84
    [Stage1bNative]::ClickAtClient($hwnd, $p.x, $p.y)
    $clickTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match 'clicks=1 ' }
    $clickOk = $clickTitle -match 'clicks=1 '
    Add-Step -Name 'page button click forwarded' -Passed $clickOk -Expected 'clicks=1' -Actual $clickTitle

    # 2) Focus handoff: address bar edits, then page click restores page keyboard.
    [Stage1bNative]::Chord(0x11, 0x4C) # Ctrl+L
    Start-Sleep -Milliseconds 350
    [Stage1bNative]::TypeText('junk-address')
    $addressTrace = Wait-Trace -TimeoutMs 5000 -Predicate {
        param($t) return $t -match 'focus effective=Chrome requested=Chrome window_focused=True egui_focus=True'
    }
    $addressFocused = $addressTrace -match 'focus effective=Chrome requested=Chrome window_focused=True egui_focus=True'
    Add-Step -Name 'Ctrl+L focuses address bar and removes page keyboard' -Passed $addressFocused `
        -Expected 'focus trace shows Chrome/egui_focus=True' -Actual ("address_focus_trace={0}" -f $addressFocused)

    $p = Get-PageClickClientPoint -Hwnd $hwnd -PageX 200 -PageY 150
    [Stage1bNative]::ClickAtClient($hwnd, $p.x, $p.y)
    Start-Sleep -Milliseconds 350
    $focusedOnInput = Wait-Title -Hwnd $hwnd -TimeoutMs 8000 -Predicate { param($t) return $t -match 'clicks=1 text= scroll=0 focused=true' }
    Add-Step -Name 'page click surrenders address bar and focuses input' -Passed ($focusedOnInput -match 'focused=true') `
        -Expected 'clicks=1 ... focused=true' -Actual $focusedOnInput
    [Stage1bNative]::TypeText('tessera')
    $typedTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match 'clicks=1 text=tessera scroll=0 focused=true' }
    $typedOk = $typedTitle -match 'clicks=1 text=tessera scroll=0 focused=true'
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '02-typed-page-input.png')
    Add-Step -Name 'keyboard typing reaches focused page input' -Passed $typedOk `
        -Expected 'clicks=1 text=tessera scroll=0 focused=true' -Actual $typedTitle -Screenshot $shot.path

    # 3) Mouse wheel scrolling over the page.
    for ($i = 0; $i -lt 6; $i++) {
        [Stage1bNative]::WheelAtClient($hwnd, 700, 420, -120)
        Start-Sleep -Milliseconds 160
    }
    $scrollTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate {
        param($t)
        if ($t -notmatch 'clicks=1 text=tessera scroll=(\d+) focused=true') { return $false }
        return [int]([regex]::Match($t, 'scroll=(\d+)').Groups[1].Value) -gt 0
    }
    $scrollValue = 0
    $mScroll = [regex]::Match($scrollTitle, 'scroll=(\d+)')
    if ($mScroll.Success) { $scrollValue = [int]$mScroll.Groups[1].Value }
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '03-scrolled.png')
    Add-Step -Name 'mouse wheel scrolls page' -Passed ($scrollValue -gt 0) -Expected 'scroll > 0' `
        -Actual $scrollTitle -Screenshot $shot.path

    # Scroll back to the top so later screenshots show the top of the page.
    for ($i = 0; $i -lt 14; $i++) {
        [Stage1bNative]::WheelAtClient($hwnd, 700, 420, 120)
        Start-Sleep -Milliseconds 120
    }
    $topTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 8000 -Predicate { param($t) return $t -match 'scroll=0 ' }
    Add-Step -Name 'mouse wheel scrolls back to top' -Passed ($topTitle -match 'scroll=0 ') `
        -Expected 'scroll=0' -Actual $topTitle

    # 4) Window resize updates viewport geometry.
    $beforeSize = [Stage1bNative]::ClientSize($hwnd)
    $beforeGeo = Get-LastContentGeometry
    $wr = [Stage1bNative]::WindowRect($hwnd)
    $newOuterW = [Math]::Max(720, $wr[2] - 260)
    $newOuterH = [Math]::Max(520, $wr[3] - 180)
    [void][Stage1bNative]::MoveWindow($hwnd, $wr[0] + 30, $wr[1] + 20, $newOuterW, $newOuterH, $true)
    Start-Sleep -Milliseconds 600
    $afterSize = [Stage1bNative]::ClientSize($hwnd)
    $resizeTrace = Wait-Trace -TimeoutMs 8000 -Predicate {
        param($t)
        return $t -match ("viewport=" + $afterSize[0] + "x")
    }
    $afterGeo = Get-LastContentGeometry
    $resizeOk = ($null -ne $afterGeo) -and ($afterGeo.width_px -eq $afterSize[0]) -and ($afterSize[0] -ne $beforeSize[0]) -and ($afterGeo.height_px -lt $beforeGeo.height_px)
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '04-resized.png')
    Add-Step -Name 'resize updates viewport physical pixels' -Passed $resizeOk `
        -Expected ("viewport width={0} and height < {1}" -f $afterSize[0], $beforeGeo.height_px) `
        -Actual ("client={0}x{1} viewport={2}" -f $afterSize[0], $afterSize[1], $(if ($null -ne $afterGeo) { "$($afterGeo.width_px)x$($afterGeo.height_px)" } else { 'none' })) `
        -Screenshot $shot.path

    # 5) New tab via Ctrl+T, navigate it to HTTPS example.com.
    [Stage1bNative]::Chord(0x11, 0x54) # Ctrl+T
    $newTabTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match '^New Tab - Tessera Stage 1b$' }
    Add-Step -Name 'Ctrl+T creates second tab' -Passed ($newTabTitle -match '^New Tab - Tessera Stage 1b$') `
        -Expected 'New Tab - Tessera Stage 1b' -Actual $newTabTitle

    [Stage1bNative]::Chord(0x11, 0x4C) # Ctrl+L
    Start-Sleep -Milliseconds 400
    [Stage1bNative]::TypeText('https://example.com')
    [Stage1bNative]::KeyTap(0x0D) # Enter
    $exampleTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 45000 -Predicate { param($t) return $t -match '^Example Domain - Tessera Stage 1b$' }
    $exampleOk = $exampleTitle -match '^Example Domain - Tessera Stage 1b$'
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '05-example-domain-tab2.png')
    Add-Step -Name 'typed HTTPS URL navigates active tab' -Passed $exampleOk `
        -Expected 'Example Domain - Tessera Stage 1b' -Actual $exampleTitle -Screenshot $shot.path

    # 6) Switch back to first tab by clicking its tab label at client (60, 14).
    [Stage1bNative]::ClickAtClient($hwnd, 60, 14)
    $backToFirst = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match '^stage1b clicks=1 text=tessera scroll=0 focused=true - Tessera Stage 1b$' }
    $backToFirstOk = $backToFirst -match '^stage1b clicks=1 text=tessera scroll=0 focused=true - Tessera Stage 1b$'
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '06-tab1-restored.png')
    Add-Step -Name 'clicking first tab restores preserved page state' -Passed $backToFirstOk `
        -Expected 'stage1b clicks=1 text=tessera scroll=0 focused=true - Tessera Stage 1b' `
        -Actual $backToFirst -Screenshot $shot.path

    # 7) Click second tab label and verify it still shows Example Domain.
    $tab2Point = @{ x = 225; y = 14 }
    $traceNow = Get-TraceText
    # The tab strip layout is deterministic; tab2 starts after tab1 label + close + spacing.
    # Use a screenshot-guided click around the second tab label.
    [Stage1bNative]::ClickAtClient($hwnd, $tab2Point.x, $tab2Point.y)
    Start-Sleep -Milliseconds 500
    $secondTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 8000 -Predicate { param($t) return $t -match '^Example Domain - Tessera Stage 1b$' }
    $secondOk = $secondTitle -match '^Example Domain - Tessera Stage 1b$'
    if (-not $secondOk) {
        # Try a nearby label coordinate if the first guess missed (layout depends on tab title width).
        foreach ($candidateX in @(150, 190, 260, 300)) {
            [Stage1bNative]::ClickAtClient($hwnd, $candidateX, 14)
            Start-Sleep -Milliseconds 350
            $secondTitle = [Stage1bNative]::Title($hwnd)
            if ($secondTitle -match '^Example Domain - Tessera Stage 1b$') { $secondOk = $true; break }
        }
    }
    Add-Step -Name 'clicking second tab shows Example Domain' -Passed $secondOk `
        -Expected 'Example Domain - Tessera Stage 1b' -Actual ([Stage1bNative]::Title($hwnd))

    # 8) Close active second tab via Ctrl+W; first tab returns.
    [Stage1bNative]::Chord(0x11, 0x57) # Ctrl+W
    $afterClose = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match '^stage1b clicks=1 text=tessera scroll=0' }
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '07-after-close-tab2.png')
    Add-Step -Name 'Ctrl+W closes active tab and activates remaining tab' -Passed ($afterClose -match '^stage1b clicks=1 text=tessera scroll=0') `
        -Expected 'stage1b clicks=1 ... - Tessera Stage 1b' -Actual $afterClose -Screenshot $shot.path

    # 9) History and reload on the remaining tab: navigate local -> example.com.
    [Stage1bNative]::Chord(0x11, 0x4C)
    Start-Sleep -Milliseconds 400
    [Stage1bNative]::TypeText('https://example.com')
    [Stage1bNative]::KeyTap(0x0D)
    $histExample = Wait-Title -Hwnd $hwnd -TimeoutMs 45000 -Predicate { param($t) return $t -match '^Example Domain - Tessera Stage 1b$' }
    Add-Step -Name 'address bar navigates existing tab to HTTPS' -Passed ($histExample -match '^Example Domain - Tessera Stage 1b$') `
        -Expected 'Example Domain - Tessera Stage 1b' -Actual $histExample

    # Back button (client ~ 27, 45).
    [Stage1bNative]::ClickAtClient($hwnd, 27, 45)
    $afterBack = Wait-Title -Hwnd $hwnd -TimeoutMs 20000 -Predicate { param($t) return $t -match '^stage1b clicks=1 text=tessera scroll=0' }
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '08-after-back.png')
    Add-Step -Name 'Back button returns to previous page' -Passed ($afterBack -match '^stage1b clicks=1 text=tessera scroll=0') `
        -Expected 'stage1b clicks=1 ...' -Actual $afterBack -Screenshot $shot.path

    # Forward button (client ~ 78, 45).
    [Stage1bNative]::ClickAtClient($hwnd, 78, 45)
    $afterForward = Wait-Title -Hwnd $hwnd -TimeoutMs 45000 -Predicate { param($t) return $t -match '^Example Domain - Tessera Stage 1b$' }
    Add-Step -Name 'Forward button returns to Example Domain' -Passed ($afterForward -match '^Example Domain - Tessera Stage 1b$') `
        -Expected 'Example Domain - Tessera Stage 1b' -Actual $afterForward

    # Reload button (client ~ 142, 45).
    $reloadTraceBefore = Get-TraceText
    [Stage1bNative]::ClickAtClient($hwnd, 142, 45)
    Start-Sleep -Milliseconds 900
    $afterReload = Wait-Title -Hwnd $hwnd -TimeoutMs 20000 -Predicate { param($t) return $t -match '^Example Domain - Tessera Stage 1b$' }
    $shot = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '09-after-reload.png')
    Add-Step -Name 'Reload button keeps page loaded' -Passed ($afterReload -match '^Example Domain - Tessera Stage 1b$') `
        -Expected 'Example Domain - Tessera Stage 1b' -Actual $afterReload -Screenshot $shot.path

} catch {
    Add-Step -Name 'interaction script exception' -Passed $false -Expected 'no exception' -Actual $_.Exception.Message
} finally {
    if ($hwnd -ne [IntPtr]::Zero) {
        [void][Stage1bNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    }
    if ($null -ne $proc) {
        $closed = $proc.WaitForExit(15000)
        if (-not $closed) {
            try { $proc.Kill() } catch {}
            Write-Host 'WARNING: process did not exit within 15s after WM_CLOSE; killed'
            $exitInfo = [ordered]@{ clean = $false; code = $null }
        } else {
            $proc.WaitForExit()
            $exitCode = $proc.ExitCode
            Write-Host "process exited with code $exitCode"
            $exitInfo = [ordered]@{ clean = ($exitCode -eq 0); code = $exitCode }
        }
        Start-Sleep -Milliseconds 300
        if (Test-Path -LiteralPath $stderrLog) { $stderrText = Get-Content -LiteralPath $stderrLog -Raw -ErrorAction SilentlyContinue }
        if (Test-Path -LiteralPath $stdoutLog) { $stdoutText = Get-Content -LiteralPath $stdoutLog -Raw -ErrorAction SilentlyContinue }
    }
}

if (-not $stderrText) { $stderrText = '' }
Add-Step -Name 'clean exit on WM_CLOSE' -Passed (($null -ne $exitInfo) -and [bool]$exitInfo.clean) `
    -Expected 'exit code 0 within 15s' -Actual ("exit={0}" -f ($exitInfo | ConvertTo-Json -Compress))

# Trace-derived assertions (frames are logged to stderr-trace.log while running).
Add-Step -Name 'trace: focus handoff Chrome -> Page recorded' -Passed (
    ($stderrText -match 'focus effective=Chrome requested=Chrome window_focused=True egui_focus=True') -and
    ($stderrText -match 'focus effective=Page requested=Page window_focused=True egui_focus=False')
) -Expected 'Chrome focus trace then Page focus trace' -Actual 'see stderr-trace.log'

$navigationMatches = [regex]::Matches($stderrText, 'navigating to https://example\.com/?')
Add-Step -Name 'trace: HTTPS address navigation recorded' -Passed ($navigationMatches.Count -ge 2) `
    -Expected 'at least 2 navigating-to example.com trace lines' -Actual "count=$($navigationMatches.Count)"

$tabCreated = [regex]::Matches($stderrText, 'tab-created .*tabs=2 ')
$tabSwitched = [regex]::Matches($stderrText, 'tab-switched ')
$tabClosed = [regex]::Matches($stderrText, 'tab-closed .*tabs=1 ')
Add-Step -Name 'trace: two-tab create, switch, close recorded' -Passed (
    ($tabCreated.Count -ge 1) -and ($tabSwitched.Count -ge 1) -and ($tabClosed.Count -ge 1)
) -Expected 'tab-created tabs=2, tab-switched, tab-closed tabs=1' `
  -Actual ("created={0} switched={1} closed={2}" -f $tabCreated.Count, $tabSwitched.Count, $tabClosed.Count)

$frameMatches = [regex]::Matches($stderrText, 'frame=(\d+) t=([\d.]+)s viewport=(\d+)x(\d+)@([\d.]+) content=([\d.]+),([\d.]+) ([\d.]+)x([\d.]+)')
Add-Step -Name 'trace: frames logged with content geometry' -Passed ($frameMatches.Count -gt 0) `
    -Expected '>= 1 frame line' -Actual "frame_lines=$($frameMatches.Count)"

$results.steps = @($steps)
$results.exit = $exitInfo
# Keep logs as file references: embedding the ~400 KB trace into ConvertTo-Json
# makes Windows PowerShell 5.1 spin for hours serializing the large string.
$results.trace_log = $stderrLog
$results.stdout_log = $stdoutLog
$results.finished_at = (Get-Date).ToString('o')
$allPassed = (@($steps | Where-Object { -not $_.passed }).Count -eq 0)
$results.all_passed = $allPassed
$results | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $EvidenceDir 'interaction-results.json')

if (-not $allPassed) { exit 1 }
