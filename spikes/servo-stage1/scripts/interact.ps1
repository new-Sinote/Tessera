param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\servo-stage1-spike.exe'),
    [string]$Page = (Join-Path $PSScriptRoot '..\test-page.html'),
    [string]$EvidenceDir = (Join-Path $PSScriptRoot '..\evidence')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Stage1Native {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetWindowText(IntPtr hWnd, StringBuilder sb, int max);

    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hWnd, ref POINT pt);

    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);

    [DllImport("user32.dll")]
    public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);

    [DllImport("user32.dll")]
    public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);

    [DllImport("user32.dll")]
    public static extern bool MoveWindow(IntPtr hWnd, int x, int y, int w, int h, bool repaint);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("user32.dll")]
    public static extern bool BringWindowToTop(IntPtr hWnd);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);

    [DllImport("kernel32.dll")]
    public static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int cmd);

    [DllImport("user32.dll")]
    public static extern uint MapVirtualKey(uint code, uint mapType);

    public static bool ForceForeground(IntPtr hWnd) {
        ShowWindow(hWnd, 5);
        uint pid;
        uint targetThread = GetWindowThreadProcessId(hWnd, out pid);
        uint currentThread = GetCurrentThreadId();
        IntPtr fg = GetForegroundWindow();
        uint fgPid;
        uint fgThread = fg != IntPtr.Zero ? GetWindowThreadProcessId(fg, out fgPid) : 0;
        bool attachedTarget = false;
        bool attachedFg = false;
        if (targetThread != 0 && targetThread != currentThread) {
            attachedTarget = AttachThreadInput(currentThread, targetThread, true);
        }
        if (fgThread != 0 && fgThread != currentThread) {
            attachedFg = AttachThreadInput(currentThread, fgThread, true);
        }
        const uint flags = 0x0001 | 0x0002 | 0x0040; // NOSIZE | NOMOVE | SHOWWINDOW
        BringWindowToTop(hWnd);
        SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, flags); // HWND_TOPMOST
        SetWindowPos(hWnd, new IntPtr(-2), 0, 0, 0, 0, flags); // HWND_NOTOPMOST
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
                if (sb.Length > 0) {
                    found = h;
                    return false;
                }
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
        p.X = 0;
        p.Y = 0;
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
        Thread.Sleep(120);
        mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(80);
        mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero);
    }

    public static void WheelAtScreen(int x, int y, int delta) {
        SetCursorPos(x, y);
        Thread.Sleep(120);
        mouse_event(0x0800, 0, 0, unchecked((uint)delta), UIntPtr.Zero);
    }

    public static void KeyTap(byte vk) {
        byte scan = (byte)MapVirtualKey(vk, 0);
        keybd_event(vk, scan, 0, UIntPtr.Zero);
        Thread.Sleep(40);
        keybd_event(vk, scan, 2, UIntPtr.Zero);
        Thread.Sleep(80);
    }
}
'@

New-Item -ItemType Directory -Force -Path $EvidenceDir | Out-Null
$Exe = (Resolve-Path $Exe).Path
$Page = (Resolve-Path $Page).Path
$stdoutLog = Join-Path $EvidenceDir 'stdout.log'
$stderrLog = Join-Path $EvidenceDir 'stderr.log'

function Wait-Title {
    param(
        [IntPtr]$Hwnd,
        [scriptblock]$Predicate,
        [int]$TimeoutMs = 20000
    )
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        $title = [Stage1Native]::Title($Hwnd)
        if (& $Predicate $title) {
            return $title
        }
        Start-Sleep -Milliseconds 100
    }
    return [Stage1Native]::Title($Hwnd)
}

function Save-ClientScreenshot {
    param([IntPtr]$Hwnd, [string]$Path)
    $size = [Stage1Native]::ClientSize($Hwnd)
    $origin = [Stage1Native]::ClientOrigin($Hwnd)
    $bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
    $graphics = [System.Drawing.Graphics]::FromImage($bmp)
    $graphics.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
    $graphics.Dispose()
    $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    return @{ path = $Path; width = $size[0]; height = $size[1]; origin_x = $origin[0]; origin_y = $origin[1] }
}

function Get-ProcessTreeStats {
    param([int]$RootPid)
    $all = @(Get-CimInstance Win32_Process)
    $visited = @{}
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue($RootPid)
    $rows = New-Object System.Collections.ArrayList

    while ($queue.Count -gt 0) {
        $current = [int]$queue.Dequeue()
        if ($visited.ContainsKey($current)) { continue }
        $visited[$current] = $true
        $proc = $all | Where-Object { $_.ProcessId -eq $current } | Select-Object -First 1
        if ($null -eq $proc) { continue }
        [void]$rows.Add([ordered]@{
            pid = [int]$proc.ProcessId
            parent_pid = [int]$proc.ParentProcessId
            name = [string]$proc.Name
            working_set_mb = [math]::Round([double]$proc.WorkingSetSize / 1MB, 2)
            private_mb = [math]::Round([double]$proc.PrivatePageCount / 1MB, 2)
            command_line = [string]$proc.CommandLine
        })
        foreach ($child in ($all | Where-Object { $_.ParentProcessId -eq $current -and $_.ProcessId -ne $current })) {
            $queue.Enqueue([int]$child.ProcessId)
        }
    }

    $working = 0.0
    $private = 0.0
    foreach ($row in $rows) {
        $working += [double]$row.working_set_mb
        $private += [double]$row.private_mb
    }
    return [ordered]@{
        root_pid = $RootPid
        processes = @($rows)
        totals_mb = [ordered]@{
            working_set = [math]::Round($working, 2)
            private = [math]::Round($private, 2)
        }
    }
}

function Get-CounterValue {
    param([string]$Title, [string]$Pattern)
    $match = [regex]::Match($Title, $Pattern)
    if ($match.Success) { return $match.Groups[1].Value }
    return $null
}

$results = [ordered]@{
    started_at = (Get-Date).ToString('o')
    exe = $Exe
    exe_bytes = (Get-Item $Exe).Length
    page = $Page
    os = (Get-CimInstance Win32_OperatingSystem).Caption
    steps = @()
    memory = @()
}
$steps = New-Object System.Collections.ArrayList
$memorySamples = New-Object System.Collections.ArrayList
$proc = $null
$stdoutTask = $null
$stderrTask = $null
$exitInfo = $null
$hwnd = [IntPtr]::Zero

function Add-Step {
    param([string]$Name, [bool]$Passed, [string]$Expected, [string]$Actual, $Screenshot = $null)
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
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $Exe
    $psi.Arguments = "`"$Page`""
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $proc = New-Object System.Diagnostics.Process
    $proc.StartInfo = $psi
    [void]$proc.Start()
    $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
    $stderrTask = $proc.StandardError.ReadToEndAsync()
    Write-Host "launched pid=$($proc.Id)"

    $wait = [System.Diagnostics.Stopwatch]::StartNew()
    while ($wait.ElapsedMilliseconds -lt 30000 -and $hwnd -eq [IntPtr]::Zero) {
        if ($proc.HasExited) { break }
        $hwnd = [Stage1Native]::FindWindowForProcess($proc.Id)
        if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 150 }
    }
    if ($hwnd -eq [IntPtr]::Zero) {
        throw "window for pid $($proc.Id) did not appear (exited=$($proc.HasExited))"
    }
    Write-Host "window handle=$hwnd"

    Start-Sleep -Milliseconds 250
    $focused = $false
    for ($i = 0; $i -lt 10 -and -not $focused; $i++) {
        $focused = [Stage1Native]::ForceForeground($hwnd)
        if (-not $focused) { Start-Sleep -Milliseconds 150 }
    }
    Add-Step -Name 'window brought to foreground' -Passed $focused -Expected 'foreground window is the spike window' -Actual "foreground=$focused"

    $loadedTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 45000 -Predicate {
        param($t)
        return $t -match '^stage1 clicks=0 typed=- scroll=0 size=\d+x\d+$'
    }
    $loadedPass = $loadedTitle -match '^stage1 clicks=0 typed=- scroll=0 size=\d+x\d+$'
    Add-Step -Name 'local page loaded and painted' -Passed $loadedPass `
        -Expected 'stage1 clicks=0 typed=- scroll=0 size=<w>x<h>' -Actual $loadedTitle
    $initialSize = Get-CounterValue $loadedTitle 'size=(\d+x\d+)'
    $shot1 = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '01-loaded.png')
    Start-Sleep -Milliseconds 700
    $memLoaded = Get-ProcessTreeStats -RootPid $proc.Id
    [void]$memorySamples.Add([ordered]@{ phase = 'loaded_idle'; captured_at = (Get-Date).ToString('o'); stats = $memLoaded })
    Add-Step -Name 'initial memory sample' -Passed ($memLoaded.totals_mb.working_set -gt 0) `
        -Expected 'process tree readable' -Actual ("working_set={0} MB private={1} MB processes={2}" -f $memLoaded.totals_mb.working_set, $memLoaded.totals_mb.private, $memLoaded.processes.Count)

    $origin = [Stage1Native]::ClientOrigin($hwnd)

    # Click the button at client (150, 68).
    [Stage1Native]::ClickAtScreen($origin[0] + 150, $origin[1] + 68)
    $clickTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match 'clicks=1 ' }
    $clickPass = $clickTitle -match 'clicks=1 '
    $shotClick = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '02-after-click.png')
    Add-Step -Name 'mouse click on button' -Passed $clickPass -Expected 'clicks=1' -Actual $clickTitle `
        -Screenshot $shotClick.path

    # Click the text input at client (150, 152), then type "tessera".
    [Stage1Native]::ClickAtScreen($origin[0] + 150, $origin[1] + 152)
    Start-Sleep -Milliseconds 250
    foreach ($ch in [char[]]'tessera') {
        $vk = [byte]([int][char]::ToUpper($ch))
        [Stage1Native]::KeyTap($vk)
    }
    $typedTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate { param($t) return $t -match 'typed=tessera ' }
    $typedPass = $typedTitle -match 'typed=tessera '
    $shotTyped = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '03-after-typing.png')
    Add-Step -Name 'keyboard typing in text input' -Passed $typedPass -Expected 'typed=tessera' -Actual $typedTitle `
        -Screenshot $shotTyped.path

    # Scroll down with the mouse wheel over the page.
    for ($i = 0; $i -lt 6; $i++) {
        [Stage1Native]::WheelAtScreen($origin[0] + 520, $origin[1] + 420, -120)
        Start-Sleep -Milliseconds 180
    }
    $scrollTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate {
        param($t)
        $m = [regex]::Match($t, 'scroll=(\d+)')
        return $m.Success -and [int]$m.Groups[1].Value -gt 0
    }
    $scrollValue = [int](Get-CounterValue $scrollTitle 'scroll=(\d+)')
    $scrollPass = $scrollValue -gt 0
    $shotScroll = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '04-after-scroll.png')
    Add-Step -Name 'mouse wheel scrolling' -Passed $scrollPass -Expected 'scroll > 0' -Actual $scrollTitle `
        -Screenshot $shotScroll.path

    # Resize the window smaller and check the page's viewport readout.
    $wr2 = [Stage1Native]::WindowRect($hwnd)
    $newOuterW = [Math]::Max(640, $wr2[2] - 180)
    $newOuterH = [Math]::Max(480, $wr2[3] - 130)
    [void][Stage1Native]::MoveWindow($hwnd, $wr2[0], $wr2[1], $newOuterW, $newOuterH, $true)
    Start-Sleep -Milliseconds 350
    $newClient = [Stage1Native]::ClientSize($hwnd)
    $expectedSize = "{0}x{1}" -f $newClient[0], $newClient[1]
    $resizeTitle = Wait-Title -Hwnd $hwnd -TimeoutMs 10000 -Predicate {
        param($t)
        return $t -match ("size=" + [regex]::Escape($expectedSize) + '$')
    }
    $resizePass = ($resizeTitle -match ("size=" + [regex]::Escape($expectedSize) + '$')) -and ($expectedSize -ne $initialSize)
    $shotResize = Save-ClientScreenshot -Hwnd $hwnd -Path (Join-Path $EvidenceDir '05-after-resize.png')
    Add-Step -Name 'window resize updates viewport' -Passed $resizePass `
        -Expected "size=$expectedSize (initial size=$initialSize)" -Actual $resizeTitle `
        -Screenshot $shotResize.path

    Start-Sleep -Milliseconds 700
    $memFinal = Get-ProcessTreeStats -RootPid $proc.Id
    [void]$memorySamples.Add([ordered]@{ phase = 'after_interactions'; captured_at = (Get-Date).ToString('o'); stats = $memFinal })
    Add-Step -Name 'final memory sample' -Passed ($memFinal.totals_mb.working_set -gt 0) `
        -Expected 'process tree readable' -Actual ("working_set={0} MB private={1} MB processes={2}" -f $memFinal.totals_mb.working_set, $memFinal.totals_mb.private, $memFinal.processes.Count)
}
catch {
    Add-Step -Name 'interaction script exception' -Passed $false -Expected 'no exception' -Actual $_.Exception.Message
}
finally {
    if ($hwnd -ne [IntPtr]::Zero) {
        [void][Stage1Native]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    }
    if ($null -ne $proc) {
        $closed = $proc.WaitForExit(10000)
        if (-not $closed) {
            try { $proc.Kill() } catch {}
            Write-Host 'WARNING: process did not exit within 10s after WM_CLOSE; killed'
            $exitInfo = [ordered]@{ clean = $false; code = $null }
        } else {
            $proc.WaitForExit()
            $exitCode = $proc.ExitCode
            if ($null -ne $stdoutTask -and $stdoutTask.Wait(5000)) {
                Set-Content -LiteralPath $stdoutLog -Value $stdoutTask.Result -Encoding UTF8
            }
            if ($null -ne $stderrTask -and $stderrTask.Wait(5000)) {
                Set-Content -LiteralPath $stderrLog -Value $stderrTask.Result -Encoding UTF8
            }
            Write-Host "process exited cleanly with code $exitCode"
            $exitInfo = [ordered]@{ clean = ($exitCode -eq 0); code = $exitCode }
        }
    }
    $results.steps = @($steps)
    $results.memory = @($memorySamples)
    if ($null -ne $exitInfo) { $results['exit'] = $exitInfo }
    $results.finished_at = (Get-Date).ToString('o')
    $exitOk = ($null -ne $exitInfo) -and [bool]$exitInfo.clean
    $results.all_passed = (@($steps | Where-Object { -not $_.passed }).Count -eq 0) -and $exitOk
    $results | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $EvidenceDir 'interaction-results.json')
}

if (-not $results.all_passed) { exit 1 }
