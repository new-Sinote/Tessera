param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\debug\servo-stage1b-gate.exe'),
    [string]$EvidenceDir = (Join-Path $PSScriptRoot '..\evidence'),
    [int]$WaitSeconds = 8
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class GateNative {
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
        Thread.Sleep(200);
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
if (-not (Test-Path $Exe)) { throw "executable not found: $Exe" }

$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = $Exe
$psi.UseShellExecute = $false
$psi.RedirectStandardError = $true
$psi.RedirectStandardOutput = $true
$psi.CreateNoWindow = $true
$proc = [System.Diagnostics.Process]::Start($psi)
$stderrTask = $proc.StandardError.ReadToEndAsync()
$stdoutTask = $proc.StandardOutput.ReadToEndAsync()

$hwnd = [IntPtr]::Zero
$sw = [System.Diagnostics.Stopwatch]::StartNew()
while ($sw.ElapsedMilliseconds -lt 20000 -and $hwnd -eq [IntPtr]::Zero) {
    if ($proc.HasExited) { break }
    $hwnd = [GateNative]::FindWindowForProcess($proc.Id)
    if ($hwnd -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 150 }
}
if ($hwnd -eq [IntPtr]::Zero) {
    if (-not $proc.HasExited) { $proc.Kill() }
    throw "window not found; exit=$($proc.ExitCode) stderr=$($stderrTask.Result)"
}

$foreground = [GateNative]::ForceForeground($hwnd)
$title = [GateNative]::Title($hwnd)
$size = [GateNative]::ClientSize($hwnd)
$origin = [GateNative]::ClientOrigin($hwnd)
Start-Sleep -Seconds $WaitSeconds

# Re-assert the gate window above other windows for a clean client capture.
[void][GateNative]::ForceForeground($hwnd)
[void][GateNative]::SetWindowPos($hwnd, [IntPtr](-1), 0, 0, 0, 0, 0x0001 -bor 0x0002 -bor 0x0040)
Start-Sleep -Milliseconds 500
$size = [GateNative]::ClientSize($hwnd)
$origin = [GateNative]::ClientOrigin($hwnd)
Write-Host ("capture client={0}x{1} origin={2},{3}" -f $size[0], $size[1], $origin[0], $origin[1])
$screenshotPath = Join-Path $EvidenceDir 'gate-first-frame.png'
$bmp = New-Object System.Drawing.Bitmap $size[0], $size[1]
$graphics = [System.Drawing.Graphics]::FromImage($bmp)
$graphics.CopyFromScreen($origin[0], $origin[1], 0, 0, (New-Object System.Drawing.Size($size[0], $size[1])))
$graphics.Dispose()
$bmp.Save($screenshotPath, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()
[void][GateNative]::SetWindowPos($hwnd, [IntPtr](-2), 0, 0, 0, 0, 0x0001 -bor 0x0002 -bor 0x0040)

$proc.Refresh()
$workingSet = $proc.WorkingSet64
$privateBytes = $proc.PrivateMemorySize64
$processCount = @(Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq $proc.Id }).Count

[void][GateNative]::PostMessage($hwnd, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
$exited = $proc.WaitForExit(20000)
if (-not $exited) { $proc.Kill(); throw "process did not exit after WM_CLOSE" }
$exitCode = $proc.ExitCode
$stderrText = $stderrTask.Result
$stdoutText = $stdoutTask.Result
Set-Content -Path (Join-Path $EvidenceDir 'gate-stderr.log') -Value $stderrText -Encoding UTF8
Set-Content -Path (Join-Path $EvidenceDir 'gate-stdout.log') -Value $stdoutText -Encoding UTF8

$result = [ordered]@{
    exe = $Exe
    exe_bytes = (Get-Item $Exe).Length
    window_title = $title
    client_width = $size[0]
    client_height = $size[1]
    foreground = $foreground
    wait_seconds = $WaitSeconds
    working_set_bytes = $workingSet
    private_bytes = $privateBytes
    processes_in_tree = $processCount
    exit_code = $exitCode
    screenshot = $screenshotPath
    stderr = $stderrText
}
$result | ConvertTo-Json -Depth 4 | Set-Content -Path (Join-Path $EvidenceDir 'gate-results.json') -Encoding UTF8

Write-Host ("title={0} client={1}x{2} foreground={3}" -f $title, $size[0], $size[1], $foreground)
Write-Host ("working_set={0:N2} MB private={1:N2} MB exit_code={2}" -f ($workingSet / 1MB), ($privateBytes / 1MB), $exitCode)
if ($exitCode -ne 0) { exit 1 }
