param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\servo-stage1b-gate.exe'),
    [string]$Url = 'https://example.com',
    [string]$EvidenceDir = (Join-Path $PSScriptRoot '..\evidence\idle'),
    [int]$IdleSeconds = 60,
    [int]$SampleSeconds = 15,
    [int]$LoadTimeoutSeconds = 45
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Stage1bIdleNative {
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
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint idAttach, uint idAttachTo, bool attach);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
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
}
'@

New-Item -ItemType Directory -Force -Path $EvidenceDir | Out-Null
$Exe = (Resolve-Path $Exe).Path
$stderrPath = Join-Path $EvidenceDir 'trace.log'
$stdoutPath = Join-Path $EvidenceDir 'stdout.log'
$shotPath = Join-Path $EvidenceDir 'idle.png'
Remove-Item -LiteralPath $stderrPath, $stdoutPath, $shotPath -ErrorAction SilentlyContinue

function Get-TraceText {
    if (-not (Test-Path -LiteralPath $stderrPath)) { return '' }
    try {
        $fs = [System.IO.File]::Open($stderrPath, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $sr = New-Object System.IO.StreamReader($fs)
        $text = $sr.ReadToEnd()
        $sr.Close()
        $fs.Close()
        return $text
    } catch {
        return ''
    }
}

$result = [ordered]@{
    started_at = (Get-Date).ToString('o')
    exe = $Exe
    exe_bytes = (Get-Item $Exe).Length
    url = $Url
    idle_seconds_requested = $IdleSeconds
    sample_seconds_requested = $SampleSeconds
    complete = $false
    error = $null
}
$proc = $null
$hwnd = [IntPtr]::Zero
try {
    $env:STAGE1B_TRACE_FRAMES = '1'
    $proc = Start-Process -FilePath $Exe -ArgumentList $Url -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
    $null = $proc.Handle
    Remove-Item Env:\STAGE1B_TRACE_FRAMES -ErrorAction SilentlyContinue
    $result.pid = $proc.Id

    $wait = [System.Diagnostics.Stopwatch]::StartNew()
    while ($wait.ElapsedMilliseconds -lt 20000 -and $hwnd -eq [IntPtr]::Zero) {
        if ($proc.HasExited) { break }
        $hwnd = [Stage1bIdleNative]::FindWindowForProcess($proc.Id)
        if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 120 }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "window not found (exited=$($proc.HasExited))" }
    for ($i = 0; $i -lt 6; $i++) {
        if ([Stage1bIdleNative]::ForceForeground($hwnd)) { break }
        Start-Sleep -Milliseconds 150
    }
    $result.title = [Stage1bIdleNative]::Title($hwnd)

    $loadWatch = [System.Diagnostics.Stopwatch]::StartNew()
    while ($loadWatch.ElapsedMilliseconds -lt ($LoadTimeoutSeconds * 1000)) {
        if ($proc.HasExited) { break }
        $trace = Get-TraceText
        if ($trace -match 'load-status (Complete|Stopped)') { break }
        Start-Sleep -Milliseconds 200
    }
    $loadCompleteWall = Get-Date
    $trace = Get-TraceText
    $mComplete = [regex]::Match($trace, 't=([\d.]+)s load-status (Complete|Stopped)')
    $loadCompleteTraceT = $null
    if ($mComplete.Success) {
        $loadCompleteTraceT = [double]$mComplete.Groups[1].Value
        $result.load_final_status = $mComplete.Groups[2].Value
    } else {
        $result.load_final_status = 'not-observed'
    }
    $result.load_observed_after_seconds = [math]::Round($loadWatch.Elapsed.TotalSeconds, 2)

    Write-Host ("loaded status={0}; waiting {1}s idle..." -f $result.load_final_status, $IdleSeconds)
    Start-Sleep -Seconds $IdleSeconds

    $proc.Refresh()
    $idleStartWall = Get-Date
    $cpuStart = $proc.TotalProcessorTime.TotalSeconds
    $wsAtIdleStart = [math]::Round([double]$proc.WorkingSet64 / 1MB, 2)
    $privateAtIdleStart = [math]::Round([double]$proc.PrivateMemorySize64 / 1MB, 2)
    $result.title_at_idle = [Stage1bIdleNative]::Title($hwnd)

    Start-Sleep -Seconds $SampleSeconds

    $proc.Refresh()
    $idleEndWall = Get-Date
    $cpuEnd = $proc.TotalProcessorTime.TotalSeconds
    $sampleWall = ($idleEndWall - $idleStartWall).TotalSeconds
    $cpuDelta = $cpuEnd - $cpuStart
    $result.idle_window_started = $idleStartWall.ToString('o')
    $result.idle_window_ended = $idleEndWall.ToString('o')
    $result.sample_wall_seconds = [math]::Round($sampleWall, 3)
    $result.cpu_seconds_during_sample = [math]::Round($cpuDelta, 4)
    $result.cpu_percent_of_one_core = [math]::Round(($cpuDelta / $sampleWall) * 100.0, 4)
    $result.cpu_percent_system_normalized = [math]::Round(($cpuDelta / ($sampleWall * [Environment]::ProcessorCount)) * 100.0, 4)
    $result.logical_processors = [Environment]::ProcessorCount
    $result.working_set_mb_at_idle_start = $wsAtIdleStart
    $result.private_mb_at_idle_start = $privateAtIdleStart
    $result.working_set_mb_at_idle_end = [math]::Round([double]$proc.WorkingSet64 / 1MB, 2)
    $result.private_mb_at_idle_end = [math]::Round([double]$proc.PrivateMemorySize64 / 1MB, 2)
    $result.threads_at_idle_end = $proc.Threads.Count
    $result.alive_before_close = (-not $proc.HasExited)

    # Screenshot after the idle window.
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        [void][Stage1bIdleNative]::ForceForeground($hwnd)
        Start-Sleep -Milliseconds 180
        $size = [Stage1bIdleNative]::ClientSize($hwnd)
        $origin = [Stage1bIdleNative]::ClientOrigin($hwnd)
        if ($size[0] -gt 0 -and $size[1] -gt 0) {
            try {
                $bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
                $graphics = [System.Drawing.Graphics]::FromImage($bmp)
                $graphics.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
                $graphics.Dispose()
                $bmp.Save($shotPath, [System.Drawing.Imaging.ImageFormat]::Png)
                $bmp.Dispose()
                if ((Test-Path -LiteralPath $shotPath) -and ((Get-Item -LiteralPath $shotPath).Length -gt 2000)) {
                    $result.screenshot = $shotPath
                    break
                }
            } catch {
                Start-Sleep -Milliseconds 250
            }
        }
        Start-Sleep -Milliseconds 250
    }

    # Mark the sample window in trace-time terms for frame counting after exit.
    $traceAtEnd = Get-TraceText
    $frameMs = [regex]::Matches($traceAtEnd, 'frame=(\d+) t=([\d.]+)s')
    $frameTimes = @()
    foreach ($m in $frameMs) { $frameTimes += [double]$m.Groups[2].Value }
    $result.frames_total_before_exit = $frameTimes.Count
    if ($frameTimes.Count -gt 0) {
        $result.last_frame_trace_t_before_exit = $frameTimes[$frameTimes.Count - 1]
    }
} catch {
    $result.error = $_.Exception.Message
} finally {
    if ($hwnd -ne [IntPtr]::Zero) {
        [void][Stage1bIdleNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
    }
    if ($null -ne $proc) {
        $closed = $proc.WaitForExit(15000)
        if (-not $closed) {
            try { $proc.Kill() } catch {}
            $result.clean_exit = $false
            $result['exit_note'] = 'did not exit within 15s after WM_CLOSE; killed'
        } else {
            $proc.WaitForExit()
            $result.exit_code = $proc.ExitCode
            $result.clean_exit = ($proc.ExitCode -eq 0)
        }
        Start-Sleep -Milliseconds 300
        $trace = Get-TraceText
        $result.trace = $stderrPath
        $frameMs = [regex]::Matches($trace, 'stage1b: frame=(\d+) t=([\d.]+)s')
        $times = @()
        foreach ($m in $frameMs) { $times += [double]$m.Groups[2].Value }
        $result.frames_total = $times.Count
        if ($times.Count -gt 0) {
            $result.first_frame_trace_t = $times[0]
            $result.last_frame_trace_t = $times[$times.Count - 1]
        }
        # Count frames inside the idle sample window using wall time offset from
        # load completion where possible: frame trace t is relative to process start.
        if ($null -ne $result.idle_window_started) {
            # Estimate trace clock offset at idle window start from frame timestamps
            # before/after is not exact; report last frame time relative to load instead.
            if ($null -ne $loadCompleteTraceT) {
                $result.last_frame_seconds_after_load = [math]::Round($result.last_frame_trace_t - $loadCompleteTraceT, 3)
                $result.idle_window_ends_seconds_after_load_approx = $IdleSeconds + $SampleSeconds
                $result.frames_after_load_into_idle = @($times | Where-Object { ($_ - $loadCompleteTraceT) -ge $IdleSeconds }).Count
            }
        }
        # Keep stdout as a file reference. Embedding raw stdout in the
        # ConvertTo-Json object made Windows PowerShell 5.1 spin indefinitely.
        $result.stdout_path = $stdoutPath
    }
    $result.finished_at = (Get-Date).ToString('o')
    $result.complete = ($null -eq $result.error) -and [bool]$result.clean_exit
    $json = $result | ConvertTo-Json -Depth 8
    Set-Content -LiteralPath (Join-Path $EvidenceDir 'results.json') -Value $json -Encoding UTF8
}

Write-Host ("idle result: status={0} cpu_sample={1}s cpu_delta={2}s cpu_one_core={3}% ws={4}MB private={5}MB frames_total={6} last_frame_t={7}s clean_exit={8}" -f `
    $result.load_final_status, $result.sample_wall_seconds, $result.cpu_seconds_during_sample, `
    $result.cpu_percent_of_one_core, $result.working_set_mb_at_idle_end, $result.private_mb_at_idle_end, `
    $result.frames_total, $result.last_frame_trace_t, $result.clean_exit)
if (-not $result.complete) { exit 1 }
