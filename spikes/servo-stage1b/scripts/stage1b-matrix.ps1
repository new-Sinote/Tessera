param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\servo-stage1b-gate.exe'),
    [string]$EvidenceDir = (Join-Path $PSScriptRoot '..\evidence\matrix'),
    [int]$LoadTimeoutSeconds = 35,
    [string[]]$Sites = @(
        'https://example.com',
        'https://servo.org',
        'https://en.wikipedia.org/wiki/Web_browser',
        'https://github.com',
        'https://news.ycombinator.com',
        'https://www.rust-lang.org',
        'https://developer.mozilla.org',
        'https://duckduckgo.com',
        'https://www.wikipedia.org',
        'https://www.google.com',
        'https://www.youtube.com',
        'https://www.reddit.com',
        'https://www.cloudflare.com',
        'https://www.microsoft.com',
        'https://www.bing.com'
    )
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Stage1bMatrixNative {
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

function Get-TraceText {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) { return '' }
    try {
        $fs = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
        $sr = New-Object System.IO.StreamReader($fs)
        $text = $sr.ReadToEnd()
        $sr.Close()
        $fs.Close()
        return $text
    } catch {
        return ''
    }
}

function Save-ClientScreenshot {
    param([IntPtr]$Hwnd, [string]$Path)
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        [void][Stage1bMatrixNative]::ForceForeground($Hwnd)
        Start-Sleep -Milliseconds 200
        $size = [Stage1bMatrixNative]::ClientSize($Hwnd)
        $origin = [Stage1bMatrixNative]::ClientOrigin($Hwnd)
        if ($size[0] -gt 0 -and $size[1] -gt 0) {
            try {
                $bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
                $graphics = [System.Drawing.Graphics]::FromImage($bmp)
                $graphics.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
                $graphics.Dispose()
                $bmp.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
                $bmp.Dispose()
                if ((Test-Path -LiteralPath $Path) -and ((Get-Item -LiteralPath $Path).Length -gt 2000)) {
                    return @{ ok = $true; width = $size[0]; height = $size[1] }
                }
            } catch {
                Start-Sleep -Milliseconds 250
            }
        }
        Start-Sleep -Milliseconds 250
    }
    return @{ ok = $false; width = 0; height = 0 }
}

function Get-ProcessCount {
    param([int]$RootPid)
    try {
        $all = @(Get-CimInstance Win32_Process)
        $visited = @{}
        $queue = New-Object System.Collections.Queue
        $queue.Enqueue($RootPid)
        $count = 0
        while ($queue.Count -gt 0) {
            $current = [int]$queue.Dequeue()
            if ($visited.ContainsKey($current)) { continue }
            $visited[$current] = $true
            $proc = $all | Where-Object { $_.ProcessId -eq $current } | Select-Object -First 1
            if ($null -eq $proc) { continue }
            $count += 1
            foreach ($child in ($all | Where-Object { $_.ParentProcessId -eq $current -and $_.ProcessId -ne $current })) {
                $queue.Enqueue([int]$child.ProcessId)
            }
        }
        return $count
    } catch {
        return -1
    }
}

function Get-SiteSlug {
    param([string]$Url)
    $u = [uri]$Url
    $text = ($u.Host + $u.AbsolutePath).ToLowerInvariant()
    $text = [regex]::Replace($text, '[^a-z0-9]+', '-').Trim('-')
    if ($text.Length -gt 48) { $text = $text.Substring(0, 48) }
    return $text
}

$startedAt = (Get-Date).ToString('o')
$rows = New-Object System.Collections.ArrayList
$index = 0

foreach ($site in $Sites) {
    $index += 1
    $slug = Get-SiteSlug $site
    $siteDir = Join-Path $EvidenceDir $slug
    New-Item -ItemType Directory -Force -Path $siteDir | Out-Null
    $stderrPath = Join-Path $siteDir 'trace.log'
    $stdoutPath = Join-Path $siteDir 'stdout.log'
    $shotPath = Join-Path $siteDir 'screenshot.png'
    Remove-Item -LiteralPath $stderrPath, $stdoutPath, $shotPath -ErrorAction SilentlyContinue

    Write-Host ("[{0}/{1}] {2}" -f $index, $Sites.Count, $site)
    $proc = $null
    $hwnd = [IntPtr]::Zero
    $row = [ordered]@{
        index = $index
        url = $site
        slug = $slug
        window_found = $false
        title = ''
        status_sequence = @()
        final_status = 'None'
        load_complete = $false
        load_stopped = $false
        timeout = $false
        crashed = $false
        alive_before_close = $false
        working_set_mb = 0
        private_mb = 0
        process_count = 0
        screenshot = $null
        exit_code = $null
        clean_exit = $false
        trace = $stderrPath
        error = $null
    }

    try {
        $env:STAGE1B_TRACE_FRAMES = '1'
        $proc = Start-Process -FilePath $Exe -ArgumentList $site -PassThru -RedirectStandardOutput $stdoutPath -RedirectStandardError $stderrPath
        $null = $proc.Handle
        Remove-Item Env:\STAGE1B_TRACE_FRAMES -ErrorAction SilentlyContinue

        $wait = [System.Diagnostics.Stopwatch]::StartNew()
        while ($wait.ElapsedMilliseconds -lt 20000 -and $hwnd -eq [IntPtr]::Zero) {
            if ($proc.HasExited) { break }
            $hwnd = [Stage1bMatrixNative]::FindWindowForProcess($proc.Id)
            if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 120 }
        }
        if ($hwnd -eq [IntPtr]::Zero) {
            throw "window not found (exited=$($proc.HasExited))"
        }
        $row.window_found = $true
        for ($i = 0; $i -lt 6; $i++) {
            if ([Stage1bMatrixNative]::ForceForeground($hwnd)) { break }
            Start-Sleep -Milliseconds 150
        }

        $loadWatch = [System.Diagnostics.Stopwatch]::StartNew()
        while ($loadWatch.ElapsedMilliseconds -lt ($LoadTimeoutSeconds * 1000)) {
            if ($proc.HasExited) { break }
            $trace = Get-TraceText -Path $stderrPath
            if ($trace -match 'load-status (Complete|Stopped)') { break }
            if ($trace -match 'crashed') { break }
            Start-Sleep -Milliseconds 200
        }
        $loadElapsed = [math]::Round($loadWatch.Elapsed.TotalSeconds, 2)
        $row['load_seconds'] = $loadElapsed
        Start-Sleep -Milliseconds 1500

        $trace = Get-TraceText -Path $stderrPath
        $statusMatches = [regex]::Matches($trace, 'load-status (\w+)')
        $statuses = @()
        foreach ($m in $statusMatches) { $statuses += $m.Groups[1].Value }
        $row.status_sequence = $statuses
        if ($statuses.Count -gt 0) { $row.final_status = $statuses[$statuses.Count - 1] }
        $row.load_complete = ($trace -match 'load-status Complete')
        $row.load_stopped = ($trace -match 'load-status Stopped')
        $row.crashed = ($trace -match 'crashed')
        $row.timeout = (-not $row.load_complete) -and (-not $row.load_stopped) -and (-not $row.crashed)
        $row.title = [Stage1bMatrixNative]::Title($hwnd)
        $row.alive_before_close = (-not $proc.HasExited)

        if ($row.alive_before_close) {
            try {
                $proc.Refresh()
                $row.working_set_mb = [math]::Round([double]$proc.WorkingSet64 / 1MB, 2)
                $row.private_mb = [math]::Round([double]$proc.PrivateMemorySize64 / 1MB, 2)
                $row.process_count = Get-ProcessCount -RootPid $proc.Id
            } catch {
                $row['memory_error'] = $_.Exception.Message
            }
            $shot = Save-ClientScreenshot -Hwnd $hwnd -Path $shotPath
            if ($shot.ok) { $row.screenshot = $shotPath }
        }
    } catch {
        $row.error = $_.Exception.Message
    } finally {
        if ($hwnd -ne [IntPtr]::Zero) {
            [void][Stage1bMatrixNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        if ($null -ne $proc) {
            $closed = $proc.WaitForExit(15000)
            if (-not $closed) {
                try { $proc.Kill() } catch {}
                $row.clean_exit = $false
                $row['exit_note'] = 'did not exit within 15s after WM_CLOSE; killed'
            } else {
                $proc.WaitForExit()
                $row.exit_code = $proc.ExitCode
                $row.clean_exit = ($proc.ExitCode -eq 0)
            }
        }
    }

    [void]$rows.Add($row)
    Write-Host ("    title={0}" -f $row.title)
    Write-Host ("    status={0} sequence=[{1}] timeout={2} crashed={3} complete={4} ws={5}MB private={6}MB exit={7} clean={8}" -f `
        $row.final_status, ($row.status_sequence -join ','), $row.timeout, $row.crashed, $row.load_complete, `
        $row.working_set_mb, $row.private_mb, $row.exit_code, $row.clean_exit)
}

$summary = [ordered]@{
    total = $rows.Count
    complete = @($rows | Where-Object { $_.load_complete }).Count
    stopped = @($rows | Where-Object { $_.load_stopped }).Count
    timeout = @($rows | Where-Object { $_.timeout }).Count
    crashed = @($rows | Where-Object { $_.crashed }).Count
    clean_exit = @($rows | Where-Object { $_.clean_exit }).Count
    window_found = @($rows | Where-Object { $_.window_found }).Count
}
$result = [ordered]@{
    started_at = $startedAt
    finished_at = (Get-Date).ToString('o')
    exe = $Exe
    exe_bytes = (Get-Item $Exe).Length
    load_timeout_seconds = $LoadTimeoutSeconds
    summary = $summary
    sites = @($rows)
}
$result | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $EvidenceDir 'results.json')
Write-Host ("SUMMARY total={0} complete={1} stopped={2} timeout={3} crashed={4} clean_exit={5}" -f `
    $summary.total, $summary.complete, $summary.stopped, $summary.timeout, $summary.crashed, $summary.clean_exit)
