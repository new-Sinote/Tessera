# Post-M1 Task 6 shutdown harness: repeated launch -> WM_CLOSE cycles
# (no-browser single tab, 3 live web-tab browsers, navigation-in-flight),
# each timed and gated: clean only if no fallback line, no startup
# failure, exit code 0, and the scenario's expected browser/navigation
# state actually happened (verified via the Task 5 probe log).
# Requires the screen-driver script (local tooling, actions keys/goto):
#   -Driver C:\Users\Me\AppData\Local\Temp\opencode\youtube-signin.ps1
# Per-cycle stdout/stderr + probe logs land in -OutDir.
param(
  [string]$Label = 'run',
  [string]$Exe = 'C:\New folder\prototype\tessera-browser\target\bundled-debug\tessera_browser.exe',
  [string]$Profile = 'C:\Users\Me\AppData\Local\Temp\opencode\tessera-test-profile17',
  [string]$Driver = 'C:\Users\Me\AppData\Local\Temp\opencode\youtube-signin.ps1',
  [string]$OutDir = 'C:\Users\Me\AppData\Local\Temp\opencode\shutdown-runs',
  [int]$Single = 5,
  [int]$Multi = 3,
  [int]$Pending = 3
)

$ErrorActionPreference = 'Continue'
$driver = $Driver
$outDir = $OutDir
New-Item -ItemType Directory -Force $outDir | Out-Null

Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class HarnessWin {
  [UnmanagedFunctionPointer(CallingConvention.StdCall)]
  public delegate bool EnumWindowsProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder sb, int max);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr hProc, out uint lpExitCode);
  public static int ExitCodeOf(IntPtr hProc) {
    uint c;
    return GetExitCodeProcess(hProc, out c) ? (int)c : -1;
  }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  // GW_OWNER = 4: only ownerless top-level windows (not CEF children/popups).
  public static IntPtr FindMain(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != (uint)pid || !IsWindowVisible(h)) return true;
      if (GetWindow(h, 4) != IntPtr.Zero) return true;
      var sb = new StringBuilder(512); GetWindowText(h, sb, sb.Capacity);
      string t = sb.ToString();
      if (t != "Tessera" && !t.EndsWith(" - Tessera")) return true;
      RECT r; GetWindowRect(h, out r);
      if (r.Right - r.Left < 800) return true;
      found = h; return false;
    }, IntPtr.Zero);
    return found;
  }

}
'@

function Wait-ProcessGone([int]$PidToWait, [int]$TimeoutSec = 5) {
  $sw = [System.Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $TimeoutSec) {
    if (-not (Get-Process -Id $PidToWait -ErrorAction SilentlyContinue)) { return $true }
    Start-Sleep -Milliseconds 250
  }
  return $false
}

function Invoke-Cycle([string]$Name, [scriptblock]$Setup, [string]$Expect = '') {
  $tag = "$Label-$Name"
  $stdout = Join-Path $outDir "$tag-stdout.log"
  $stderr = Join-Path $outDir "$tag-stderr.log"
  Remove-Item $stdout, $stderr -Force -ErrorAction SilentlyContinue
  $env:LOCALAPPDATA = $Profile
  $env:TESSERA_REQUEST_PROBE = '1'
  $p = Start-Process -FilePath $Exe -ArgumentList '--engine=cef' -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
  # Capture the raw handle now: Process.Handle throws after exit (PS 5.1).
  $rawHandle = $p.Handle
  $procHandle = if ($rawHandle -is [IntPtr]) { $rawHandle } else { $rawHandle.DangerousGetHandle() }
  try {
    $hw = [IntPtr]::Zero
    $waitSw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($waitSw.Elapsed.TotalSeconds -lt 10) {
      if ($p.HasExited) { return "$tag pid=$($p.Id) SECONDARY_OR_EARLY_EXIT code=$($p.ExitCode)" }
      $hw = [HarnessWin]::FindMain($p.Id)
      if ($hw -ne [IntPtr]::Zero) { break }
      Start-Sleep -Milliseconds 250
    }
    if ($hw -eq [IntPtr]::Zero) {
      & taskkill.exe /PID $p.Id /T /F 2>&1 | Out-Null
      [void](Wait-ProcessGone $p.Id)
      return "$tag pid=$($p.Id) NO_WINDOW"
    }
    if ($Setup) { & $Setup $hw $p.Id }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    [HarnessWin]::PostMessage($hw, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
    # Poll HasExited: WaitForExit(int) return value differs by PS edition.
    $exited = $false
    while ($sw.Elapsed.TotalSeconds -lt 15) {
      if ($p.HasExited) { $exited = $true; break }
      Start-Sleep -Milliseconds 50
    }
    $sw.Stop()
    if (-not $exited) {
      $d = [Math]::Round($sw.Elapsed.TotalSeconds, 2)
      & taskkill.exe /PID $p.Id /T /F 2>&1 | Out-Null
      [void](Wait-ProcessGone $p.Id)
      return "$tag pid=$($p.Id) TIMEOUT after ${d}s (killed tree)"
    }
    $exitCode = [HarnessWin]::ExitCodeOf($procHandle)
    $fallback = $false
    $navSeen = $false
    $startupFailed = $false
    $tabCount = 0
    if (Test-Path $stderr) {
      $fallback = [bool](Select-String -Path $stderr -Pattern 'did not close in time' -Quiet)
      $startupFailed = [bool](Select-String -Path $stderr -Pattern 'startup failed' -Quiet)
      $navSeen = [bool](Select-String -Path $stderr -Pattern 'before_browse.*(example\.com|10\.255\.255\.1)' -Quiet)
      $ids = Get-Content $stderr -ErrorAction SilentlyContinue |
        Where-Object { $_ -match 'before_browse tab=(\d+)' } |
        ForEach-Object { $Matches[1] } | Sort-Object -Unique
      $tabCount = @($ids).Count
    }
    # Gated classification: a cycle only counts as clean cef-shutdown if
    # the fallback line is absent, exit code is 0, and the scenario's
    # expected navigation/browsers actually happened.
    $ok = (-not $fallback) -and (-not $startupFailed) -and ($exitCode -eq 0)
    if ($Expect -match 'nav' -and -not $navSeen) { $ok = $false }
    if ($Expect -match 'tabs3' -and $tabCount -lt 3) { $ok = $false }
    if ($Expect -match 'nobrowse' -and $tabCount -ne 0) { $ok = $false }
    if ($Expect -match 'navpending' -and $tabCount -lt 1) { $ok = $false }
    $d = [Math]::Round($sw.Elapsed.TotalSeconds, 2)
    $via = if ($fallback) { 'FALLBACK-exit' } elseif ($ok) { 'cef-shutdown' } else { 'BAD-exit' }
    return "$tag pid=$($p.Id) exited=${d}s via=$via nav=$navSeen tabs=$tabCount exitcode=$exitCode"
  } catch {
    & taskkill.exe /PID $p.Id /T /F 2>&1 | Out-Null
    [void](Wait-ProcessGone $p.Id)
    return "$tag pid=$($p.Id) ERROR $($_.Exception.Message) (tree killed)"
  }
}

$results = @()
for ($i = 1; $i -le $Single; $i++) { $results += Invoke-Cycle "single$i" $null 'nobrowse'; Start-Sleep -Seconds 1 }
for ($i = 1; $i -le $Multi; $i++) {
  # Three WEB tabs = three live CEF browsers (internal tabs create none).
  $results += Invoke-Cycle "multi$i" {
    param($hw, $pid2)
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action goto -OnlyPid $pid2 -Url 'https://example.com' -WaitSec 5 | Out-Null
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action keys -OnlyPid $pid2 -Url 'ctrl+t' -WaitSec 2 | Out-Null
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action goto -OnlyPid $pid2 -Url 'https://example.com' -WaitSec 5 | Out-Null
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action keys -OnlyPid $pid2 -Url 'ctrl+t' -WaitSec 2 | Out-Null
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action goto -OnlyPid $pid2 -Url 'https://example.com' -WaitSec 5 | Out-Null
  } 'nav tabs3'
  Start-Sleep -Seconds 1
}
for ($i = 1; $i -le $Pending; $i++) {
  $results += Invoke-Cycle "pending$i" {
    param($hw, $pid2)
    # Unroutable IP: connect hangs ~30s, so the navigation is definitely
    # still in flight when we close right after the driver returns.
    powershell -NoProfile -ExecutionPolicy Bypass -File $driver -Action goto -OnlyPid $pid2 -Url 'http://10.255.255.1/' -WaitSec 1 | Out-Null
  } 'navpending'
  Start-Sleep -Seconds 1
}
$results | ForEach-Object { Write-Output $_ }
Write-Output "SUMMARY cycles=$($results.Count) fallback=$(($results | Where-Object { $_ -match 'FALLBACK' }).Count) bad=$(($results | Where-Object { $_ -match 'TIMEOUT|NO_WINDOW|ERROR|SECONDARY|BAD-exit' }).Count)"
