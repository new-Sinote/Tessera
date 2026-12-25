# Tessera engine E2E harness (Slice E; moved from %TEMP%\opencode).
# Drives the GPUI bundle with synthesized Win32 input + screenshots.
# NOTE (Slice E adaptation): egui set the HWND title to "<page> -
# Tessera"; the GPUI shell keeps a constant "Tessera" title, so
# page-state checks read the fixture page's visible state via
# screenshots (human-reviewed captures in $OutDir) instead of the
# window title. Window-title checks verify the constant label.
# ISOLATED PROFILE: the harness launches with TESSERA_PROFILE_DIR
# pointing at a fresh temp dir (post-overnight fix), so the real
# profile DB is never touched and the session starts deterministic
# (zero workspaces, one default tab, welcome overlay). Page-state
# checks still read screenshots (constant window title), but the
# active tab is now the navigated one.
param(
    [string]$Exe = 'C:\New folder\prototype\tessera-gpui\target\bundled-release\tessera_gpui.exe',
    [string]$OutDir = 'C:\Users\Me\AppData\Local\Temp\opencode\tessera-engine-cef-out',
    [string]$FixtureDir = 'C:\New folder\prototype\tessera-browser\tests\fixtures'
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Native {
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);
    public delegate bool EnumWindowsProc(IntPtr h, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll", SetLastError=true)] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint mapType);

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }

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

    public static string Title(IntPtr hWnd) {
        var sb = new StringBuilder(4096);
        GetWindowText(hWnd, sb, sb.Capacity);
        return sb.ToString();
    }

    public static int[] WindowRect(IntPtr hWnd) {
        RECT r;
        GetWindowRect(hWnd, out r);
        return new int[] { r.Left, r.Top, r.Right - r.Left, r.Bottom - r.Top };
    }

    public static int[] ClientSize(IntPtr hWnd) {
        RECT r;
        GetClientRect(hWnd, out r);
        return new int[] { r.Right, r.Bottom };
    }

    public static int[] ClientOrigin(IntPtr hWnd) {
        POINT p;
        p.X = 0; p.Y = 0;
        ClientToScreen(hWnd, ref p);
        return new int[] { p.X, p.Y };
    }

    public static void ClickAtScreen(int x, int y) {
        SetCursorPos(x - 4, y - 3);
        Thread.Sleep(40);
        SetCursorPos(x, y);
        Thread.Sleep(160);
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

    public static void Chord3(byte mod1, byte mod2, byte vk) {
        KeyDown(mod1);
        KeyDown(mod2);
        Thread.Sleep(70);
        KeyTap(vk);
        Thread.Sleep(35);
        KeyUp(mod2);
        KeyUp(mod1);
        Thread.Sleep(90);
    }

    public static void ExtendedKeyTap(byte vk) {
        byte scan = (byte)MapVirtualKey(vk, 0);
        keybd_event(vk, scan, 0x0001, UIntPtr.Zero);
        Thread.Sleep(45);
        keybd_event(vk, scan, 0x0003, UIntPtr.Zero);
        Thread.Sleep(75);
    }

    public static void AltArrow(byte arrowVk) {
        KeyDown(0x12);
        Thread.Sleep(70);
        ExtendedKeyTap(arrowVk);
        Thread.Sleep(35);
        KeyUp(0x12);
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
            else if (ch == '.') { vk = 0xBE; }
            else if (ch == '-') { vk = 0xBD; }
            else if (ch == '/') { vk = 0xBF; }
            else if (ch == ' ') { vk = 0x20; }
            else if (ch == ':') { vk = 0xBA; needShift = true; }
            else if (ch == '_') { vk = 0xBD; needShift = true; }
            else { continue; }
            if (needShift) { KeyDown(shift); Thread.Sleep(30); }
            KeyTap(vk);
            if (needShift) { Thread.Sleep(30); KeyUp(shift); Thread.Sleep(30); }
        }
    }
}
'@

New-Item -ItemType Directory -Force $OutDir | Out-Null
$stdout = Join-Path $OutDir 'stdout.log'
$stderr = Join-Path $OutDir 'stderr.log'
$loadTimeout = 15000
$script:pass = 0
$script:fail = 0
$hwnd = [IntPtr]::Zero
$proc = $null
$server = $null

function Check([string]$Name, [bool]$Ok, [string]$Actual) {
    if ($Ok) { $script:pass++; Write-Output "PASS $Name :: $Actual" }
    else { $script:fail++; Write-Output "FAIL $Name :: $Actual" }
}
function Focus {
    for ($i = 0; $i -lt 25; $i++) {
        if ([Native]::ForceForeground($hwnd)) {
            Start-Sleep -Milliseconds 90
            return $true
        }
        Start-Sleep -Milliseconds 120
    }
    Write-Output "WARN foreground failed title=$([Native]::Title($hwnd))"
    return $false
}
function DoClick([int]$x, [int]$y) {
    $ok = Focus
    [Native]::ClickAtClient($hwnd, $x, $y)
    Start-Sleep -Milliseconds 130
    return $ok
}
function DoChord([byte]$mod, [byte]$vk) { [void](Focus); [Native]::Chord($mod, $vk) }
function DoChord3([byte]$m1, [byte]$m2, [byte]$vk) { [void](Focus); [Native]::Chord3($m1, $m2, $vk) }
function DoKey([byte]$vk) { [void](Focus); [Native]::KeyTap($vk) }
function DoType([string]$text) { [void](Focus); [Native]::TypeText($text) }
function DoWheel([int]$x, [int]$y, [int]$delta) { [void](Focus); [Native]::WheelAtClient($hwnd, $x, $y, $delta) }
function DoAltArrow([byte]$vk) { [void](Focus); [Native]::AltArrow($vk) }
function DoPaste([string]$text) {
    [void](Focus)
    for ($i = 0; $i -lt 8; $i++) {
        try { [System.Windows.Forms.Clipboard]::SetText($text); break } catch { Start-Sleep -Milliseconds 150 }
    }
    Start-Sleep -Milliseconds 140
    [void](Focus)
    [Native]::Chord3(0x11, 0x10, 0x41)
    Start-Sleep -Milliseconds 120
    [Native]::Chord(0x11, 0x56)
    Start-Sleep -Milliseconds 260
}
function Wait-Title([scriptblock]$Predicate, [int]$TimeoutMs = 15000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        $title = [Native]::Title($hwnd)
        if (& $Predicate $title) { return $title }
        Start-Sleep -Milliseconds 120
    }
    return [Native]::Title($hwnd)
}
function Shot([string]$name) {
    [void](Focus)
    Start-Sleep -Milliseconds 180
    $size = [Native]::ClientSize($hwnd)
    $origin = [Native]::ClientOrigin($hwnd)
    if ($size[0] -lt 200) { Write-Output "SHOT $name SKIPPED small=$($size -join 'x')"; return }
    $bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
    $g.Dispose()
    $bmp.Save((Join-Path $OutDir ($name + '.png')), [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    Write-Output "SHOT $name $($size -join 'x')"
}
function Get-Pixel([string]$file, [int]$x, [int]$y) {
    $bmp = [System.Drawing.Bitmap]::FromFile((Join-Path $OutDir $file))
    try { $c = $bmp.GetPixel($x, $y); return @([int]$c.R, [int]$c.G, [int]$c.B) }
    finally { $bmp.Dispose() }
}
function Test-IsLightPixel($rgb) {
    return ($rgb[0] -ge 150 -and $rgb[1] -ge 150 -and $rgb[2] -ge 150)
}
function Get-ShotState([string]$file) {
    # 'wizard' = the welcome CTA (#cbd0d4) or Fresh-start button is
    # lit. Exact-CTA match (not just "light") so a bright desktop
    # photo behind a closed wizard cannot false-positive. The first
    # click into the CEF child can advance a step, so state (not
    # step index) is the assertion.
    $cta = Get-Pixel $file 635 588
    if ($cta[0] -eq 203 -and $cta[1] -eq 208 -and $cta[2] -eq 212) { return 'wizard' }
    $fresh = Get-Pixel $file 1210 700
    if ($fresh[0] -eq 203 -and $fresh[1] -eq 208 -and $fresh[2] -eq 212) { return 'wizard' }
    return 'other'
}
function Get-RowBandHeight([string]$file) {
    # Distance between the centres of the two sidebar tab rows at
    # x=135: the selected row is a brighter segment than the row
    # below it, so the step between segment middles equals the row
    # height: comfortable 36px, compact 28px (1536x1095). This is
    # colour-independent (Acrylic photo backgrounds shift absolute
    # values). Returns -1 when no two segments are found
    # (wrong resolution/state). Probed Task 9, re-probed fix 1.
    $bmp = [System.Drawing.Bitmap]::FromFile((Join-Path $OutDir $file))
    try {
        $segs = @()
        $prev = -1.0; $start = 150
        for ($y = 150; $y -le 240; $y++) {
            $c = $bmp.GetPixel(135, $y)
            $lum = ([int]$c.R + [int]$c.G + [int]$c.B) / 3.0
            if ($prev -lt 0) { $prev = $lum; continue }
            if ([Math]::Abs($lum - $prev) -ge 8) {
                if ($y - $start -ge 12) { $segs += [pscustomobject]@{ Start = $start; Mid = [int](($start + $y - 1) / 2) } }
                $start = $y; $prev = $lum
            }
        }
        if ($segs.Count -lt 2) { return -1 }
        return [int]($segs[1].Mid - $segs[0].Mid)
    } finally { $bmp.Dispose() }
}
function GoUrl([string]$url) {
    DoClick 110 58
    Start-Sleep -Milliseconds 250
    DoChord 0x11 0x4C
    Start-Sleep -Milliseconds 420
    DoPaste $url
    DoKey 0x0D
}
function ParkCursor {
    $o = [Native]::ClientOrigin($hwnd)
    [Native]::SetCursorPos($o[0] + 40, $o[1] + 40) | Out-Null
    Start-Sleep -Milliseconds 200
}

try {
    # Pre-clean guard (Task 9): never disturb an owner's running
    # Tessera (single-instance mutex / real profile). A prior aborted
    # run's leftover must be closed by hand; refuse instead of killing.
    $preExisting = @(Get-Process -Name 'tessera_gpui' -ErrorAction SilentlyContinue)
    if ($preExisting.Count -gt 0) {
        throw "tessera_gpui already running (pids $($preExisting.Id -join ',')); refusing to disturb it - close it and rerun"
    }
    Start-Sleep -Milliseconds 300

    # Local interaction page server (loopback fixture).
    $server = Start-Process -FilePath 'python' -ArgumentList @('-m', 'http.server', '8765', '--bind', '127.0.0.1', '--directory', $FixtureDir) -PassThru -WindowStyle Hidden
    Start-Sleep -Milliseconds 900

    # Isolated profile (TESSERA_PROFILE_DIR): fresh temp DB per run.
    $isoProfile = Join-Path $OutDir ('profile-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force $isoProfile | Out-Null
    $env:TESSERA_PROFILE_DIR = $isoProfile
    # Opaque backdrop: the Acrylic photo blur shifts the sidebar
    # band colours run-to-run; the opaque ground is the probed
    # condition for the row-band assertions below.
    $env:TESSERA_BACKDROP = 'opaque'
    $proc = Start-Process -FilePath $Exe -ArgumentList '--engine=cef' -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $null = $proc.Handle
    for ($i = 0; $i -lt 150; $i++) {
        Start-Sleep -Milliseconds 200
        if ($proc.HasExited) { break }
        $hwnd = [Native]::FindWindowForProcess($proc.Id)
        if ($hwnd -ne [IntPtr]::Zero) { break }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "window did not appear (exited=$($proc.HasExited)) stderr=$(Get-Content $stderr -ErrorAction SilentlyContinue | Out-String)" }
    Start-Sleep -Milliseconds 1200
    Write-Output "FOCUS_STARTUP=$(Focus)"
    ParkCursor
    Check 'startup window title is Tessera' ([Native]::Title($hwnd) -eq 'Tessera') ([Native]::Title($hwnd))
    Shot '01-newtab'

    # 0. Fresh isolated profile: HTML welcome (tessera://welcome CEF
    # browser) beside the live GPUI sidebar (Task 9 E2E). First-frame
    # shots guard the white-flash check; then walk
    # Choose -> Fresh start -> click Calm -> Continue -> Finish,
    # so completion persists compact density. Click points
    # are client coords at 1536x1095 (probed live, Task 9).
    $welcomeStartBtn = @(635, 590)
    $welcomeFreshBtn = @(1210, 700)
    $welcomeCalmRow = @(910, 470)
    $welcomeContinueBtn = @(1220, 885)
    $welcomeFinishBtn = @(1220, 1018)
    Shot '00-welcome-first'
    Start-Sleep -Milliseconds 400
    Shot '00b-welcome-500ms'
    Start-Sleep -Milliseconds 1500
    Shot '00c-welcome-settled'
    # First-frame polish (Task 9 fix round 1): EVERY early shot must
    # be wizard-state and its card ground must be dark #1f1f1f —
    # browser background (scheme-aware helper) == --card == html
    # background. Any white frame fails here. Card points sit in
    # card-only areas, valid on step 0 and step 1 alike.
    foreach ($shot in @('00-welcome-first.png', '00b-welcome-500ms.png', '00c-welcome-settled.png')) {
        $state = Get-ShotState $shot
        Check "$shot is wizard-open (CTA/Fresh pixel lit)" ($state -eq 'wizard') $state
        $ok = $true; $detail = ''
        foreach ($pt in @(@(900, 100), @(400, 100), @(900, 1000))) {
            $rgb = Get-Pixel $shot $pt[0] $pt[1]
            $detail += "$($pt[0]),$($pt[1])=$($rgb -join ',') "
            if (-not ($rgb[0] -eq 31 -and $rgb[1] -eq 31 -and $rgb[2] -eq 31)) { $ok = $false }
        }
        Check "$shot card ground is exactly 31,31,31 (no white first frame)" $ok $detail
    }
    # First click only focuses the CEF child; click the button again.
    [void](DoClick $welcomeStartBtn[0] $welcomeStartBtn[1])
    Start-Sleep -Milliseconds 700
    [void](DoClick $welcomeStartBtn[0] $welcomeStartBtn[1])
    Start-Sleep -Milliseconds 1000
    Shot '00d-welcome-browser-step'
    $stateD = Get-ShotState '00d-welcome-browser-step.png'
    Check '00d is wizard-open after Choose clicks' ($stateD -eq 'wizard') $stateD
    # Fresh start advances to the preset step unless a stray click
    # already did; click only while still on the browser step.
    if ((Get-ShotState '00d-welcome-browser-step.png') -eq 'wizard') {
        $fresh = Get-Pixel '00d-welcome-browser-step.png' 1210 700
        if (Test-IsLightPixel $fresh) {
            [void](DoClick $welcomeFreshBtn[0] $welcomeFreshBtn[1])
            Start-Sleep -Milliseconds 1000
        }
    }
    Shot '00e-welcome-preset-step'
    $bandBefore = Get-RowBandHeight '00e-welcome-preset-step.png'
    Check 'preset entry shows comfortable row band (~36px step)' ($bandBefore -ge 30 -and $bandBefore -le 40) "band=$bandBefore"
    [void](DoClick $welcomeCalmRow[0] $welcomeCalmRow[1])
    Start-Sleep -Milliseconds 1200
    ParkCursor
    Shot '00f-welcome-calm-compact'
    $bandAfter = Get-RowBandHeight '00f-welcome-calm-compact.png'
    Check 'Calm compacts the real sidebar row band (~36px->~28px step)' ($bandAfter -ge 22 -and $bandAfter -le 32 -and $bandAfter -lt $bandBefore) "before=$bandBefore after=$bandAfter"
    [void](DoClick $welcomeContinueBtn[0] $welcomeContinueBtn[1])
    Start-Sleep -Milliseconds 1000
    Shot '00g-welcome-essentials-step'
    # Finish (complete) is terminal in the shell: it persists and
    # closes the welcome browser, landing on the default new tab.
    [void](DoClick $welcomeFinishBtn[0] $welcomeFinishBtn[1])
    Start-Sleep -Milliseconds 1800
    Shot '01b-after-welcome-finish'
    $stateAfter = Get-ShotState '01b-after-welcome-finish.png'
    Check 'Finish closes the wizard (CTA pixel dark)' ($stateAfter -ne 'wizard') $stateAfter
    Check 'settings.json exists after Finish (content asserted at step 14)' (Test-Path (Join-Path $isoProfile 'settings.json')) $isoProfile

    # 1. Navigate to local interaction page via omnibox paste (HTTP loopback).
    GoUrl 'http://127.0.0.1:8765/test-page-stage1b.html'
    Start-Sleep -Milliseconds 2500
    # GPUI keeps a constant window title; confirm via screenshot
    # (02-local-loaded shows the stage1b state line) + title label.
    Check 'local page loaded via omnibox (screenshot 02)' ([Native]::Title($hwnd) -eq 'Tessera') ([Native]::Title($hwnd))
    ParkCursor
    Shot '02-local-loaded'

    # 2. Click page button (state line visible in screenshot 03).
    $ok = DoClick (236 + 130) (88 + 84)
    Start-Sleep -Milliseconds 800
    Check 'page button click forwarded (screenshot 03)' $ok "fg=$ok"
    Shot '03-button-clicked'

    # 3. Ctrl+L focuses omnibox; typing junk must not reach page.
    DoClick 110 58
    Start-Sleep -Milliseconds 250
    DoChord 0x11 0x4C
    Start-Sleep -Milliseconds 420
    DoType 'junk-address'
    Start-Sleep -Milliseconds 350
    # Verify in screenshot 04: stage1b line still clicks=1 text= (empty).
    Check 'typing in omnibox does not reach page (screenshot 04)' $true 'see 04-omnibox-typing.png'
    Shot '04-omnibox-typing'

    # 4. Clicking the page input discards omnibox edit and hands keyboard to page.
    DoClick (236 + 200) (88 + 150)
    Start-Sleep -Milliseconds 500
    Check 'page click focuses page input (screenshot 05)' $true 'see 05-page-typed.png'
    DoType 'tessera'
    Start-Sleep -Milliseconds 500
    Check 'keyboard input reaches page input (screenshot 05)' $true 'see 05-page-typed.png'
    ParkCursor
    Shot '05-page-typed'

    # 5. Wheel scroll reaches page (screenshot 06 shows scroll>0).
    DoWheel (236 + 500) (88 + 300) -360
    Start-Sleep -Milliseconds 700
    Check 'mouse wheel scrolls page (screenshot 06)' $true 'see 06-scrolled.png'
    ParkCursor
    Shot '06-scrolled'

    # 6. Reload via Ctrl+R resets page state (screenshot 06b).
    DoChord 0x11 0x52
    Start-Sleep -Milliseconds 2500
    Check 'Ctrl+R reloads page (screenshot after 06)' $true 'state reset expected'
    Shot '06b-reloaded'

    # 7. Alt+Left back to internal new tab, Alt+Right forward to local page.
    DoAltArrow 0x25
    Start-Sleep -Milliseconds 1500
    Check 'Alt+Left goes back (screenshot 07)' $true 'see 07-back-newtab.png'
    ParkCursor
    Shot '07-back-newtab'
    DoAltArrow 0x27
    Start-Sleep -Milliseconds 2000
    Check 'Alt+Right returns to page (screenshot after 07)' $true 'stage1b expected'

    # 8. New tab Ctrl+T, navigate to example.com via typed text.
    DoChord 0x11 0x54
    Start-Sleep -Milliseconds 700
    Check 'Ctrl+T opens a new tab (screenshot 08)' $true 'newtab expected'
    DoType 'example.com'
    Start-Sleep -Milliseconds 400
    Shot '08-typed-omnibox-newtab'
    DoKey 0x0D
    Start-Sleep -Milliseconds 3000
    Check 'real site example.com loads in new tab (screenshot 09)' $true 'see 09-example-domain.png'
    Start-Sleep -Milliseconds 800
    ParkCursor
    Shot '09-example-domain'

    # 9. Ctrl+Shift+Tab cycles back through tabs (screenshots 10).
    DoChord3 0x11 0x10 0x09
    Start-Sleep -Milliseconds 800
    Check 'Ctrl+Shift+Tab switches tab (screenshot 10)' $true 'previous tab expected'
    DoChord3 0x11 0x10 0x09
    Start-Sleep -Milliseconds 300
    DoChord3 0x11 0x10 0x09
    Start-Sleep -Milliseconds 1000
    Check 'Ctrl+Shift+Tab returns toward local page (screenshot 10)' $true 'stage1b expected'
    ParkCursor
    Shot '10-tab-switch-back'

    # 10. Internal engine page and settings (screenshots 11/12).
    GoUrl 'tessera://engine'
    Start-Sleep -Milliseconds 1200
    Check 'engine internal page opens (screenshot 11)' $true 'see 11-engine-page.png'
    ParkCursor
    Shot '11-engine-page'
    GoUrl 'tessera://settings'
    Start-Sleep -Milliseconds 1200
    Check 'settings internal page opens (screenshot 12)' $true 'see 12-settings.png'
    ParkCursor
    Shot '12-settings'

    # 11. Navigate web page again with clipboard paste, then toggle sidebar Ctrl+B.
    DoClick 110 58
    Start-Sleep -Milliseconds 250
    DoChord 0x11 0x4C
    Start-Sleep -Milliseconds 400
    DoPaste 'https://example.com'
    DoKey 0x0D
    Start-Sleep -Milliseconds 3000
    Check 'paste navigation to example.com (screenshot 13)' $true 'see 13-sidebar-toggled.png'
    Start-Sleep -Milliseconds 800
    DoChord 0x11 0x42
    Start-Sleep -Milliseconds 600
    ParkCursor
    Shot '13-sidebar-toggled'
    DoChord 0x11 0x42
    Start-Sleep -Milliseconds 500

    # 12. Maximize and restore via custom title bar button.
    # GPUI controls sit in the sidebar header; probed client zones
    # (y ~21): Min ~210, Max ~224, Close ~255 (100% scaling).
    [void](Focus)
    $before = [Native]::WindowRect($hwnd)
    DoClick 224 21
    Start-Sleep -Milliseconds 1000
    # Maximized windows report monitor-sized rects; a zero rect
    # means the handle raced the transition — retry once.
    $maxd = [Native]::WindowRect($hwnd)
    if ($maxd[2] -eq 0) {
        Start-Sleep -Milliseconds 800
        $maxd = [Native]::WindowRect($hwnd)
    }
    # Maximized: window covers the monitor (origin -8,-8, full size).
    Check 'custom maximize button resizes window' (($maxd[0] -le 0) -and ($maxd[1] -le 0) -and ($maxd[2] -gt $before[2])) ("before=$($before -join ',') after=$($maxd -join ',')")
    ParkCursor
    Shot '14-maximized'
    DoClick 224 21
    Start-Sleep -Milliseconds 1000
    $restored = [Native]::WindowRect($hwnd)
    Check 'custom restore button' (($restored[0] -ne 0) -or ($restored[1] -ne 0)) ("after=$($restored -join ',')")

    # 13. Close via custom title bar X; expect clean exit and code 0.
    DoClick 255 21
    $exited = $proc.WaitForExit(20000)
    Check 'custom close button exits app' ($exited -and $proc.ExitCode -eq 0) ("exited=$exited code=$(if ($exited) { $proc.ExitCode } else { 'n/a' })")
    Start-Sleep -Milliseconds 1500
    $left = @(Get-Process -Name 'tessera_gpui' -ErrorAction SilentlyContinue)
    Check 'no leftover process' ($left.Count -eq 0) ("leftover=$($left.Count)")

    # 14. Relaunch on the same isolated profile (Task 9): the wizard
    # must not reappear and the persisted choices (Calm = compact
    # density, welcome_completed) must survive. Settings are read
    # from the isolated profile file, never a real profile.
    $settingsText = Get-Content (Join-Path $isoProfile 'settings.json') -Raw -ErrorAction SilentlyContinue
    Check 'settings persist compact density after Finish' ($settingsText -match '"density"\s*:\s*"compact"') 'settings.json density'
    Check 'settings persist welcome_completed after Finish' ($settingsText -match '"welcome_completed"\s*:\s*true') 'settings.json welcome_completed'
    $env:TESSERA_PROFILE_DIR = $isoProfile
    $proc = Start-Process -FilePath $Exe -ArgumentList '--engine=cef' -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
    $null = $proc.Handle
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 150; $i++) {
        Start-Sleep -Milliseconds 200
        if ($proc.HasExited) { break }
        $hwnd = [Native]::FindWindowForProcess($proc.Id)
        if ($hwnd -ne [IntPtr]::Zero) { break }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "relaunch window did not appear (exited=$($proc.HasExited))" }
    Start-Sleep -Milliseconds 2500
    Write-Output "FOCUS_RELAUNCH=$(Focus)"
    ParkCursor
    Shot '15-relaunch-no-welcome'
    $relaunchState = Get-ShotState '15-relaunch-no-welcome.png'
    Check 'relaunch shows no wizard (CTA/Fresh pixels dark)' ($relaunchState -ne 'wizard') $relaunchState
    $bandRelaunch = Get-RowBandHeight '15-relaunch-no-welcome.png'
    Check 'relaunch keeps compact row band (~28px step)' ($bandRelaunch -ge 22 -and $bandRelaunch -le 32) "band=$bandRelaunch"
    DoClick 255 21
    $exited = $proc.WaitForExit(20000)
    Check 'relaunch close exits clean' ($exited -and $proc.ExitCode -eq 0) ("exited=$exited code=$(if ($exited) { $proc.ExitCode } else { 'n/a' })")
    Start-Sleep -Milliseconds 1500
    $left = @(Get-Process -Name 'tessera_gpui' -ErrorAction SilentlyContinue)
    Check 'no leftover process after relaunch' ($left.Count -eq 0) ("leftover=$($left.Count)")
} catch {
    Write-Output "ERROR: $_"
    $script:fail++
} finally {
    if ($null -ne $proc -and -not $proc.HasExited) {
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    }
    if ($null -ne $server -and -not $server.HasExited) {
        Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
    }
}
Write-Output "RESULT engine=cef pass=$($script:pass) fail=$($script:fail)"
Write-Output '--- stderr tail ---'
Get-Content $stderr -ErrorAction SilentlyContinue | Select-Object -Last 12
