# Window helpers for the native Mimi measures (posted messages only; no SendInput, no screen capture). Dot-source it.
# Test harness for mimi-native. Posted messages only: no SendInput, no SetCursorPos, no clipboard.
if ($env:MIMI_SCRATCH -ne '1') { throw 'run this through hidden.ps1 (scratch APPDATA, fake music)' }
Add-Type @'
using System;
using System.Text;
using System.Threading;
using System.Diagnostics;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class H {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr h, out ulong c);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();

  public static string Class(IntPtr h) { var s = new StringBuilder(128); GetClassName(h, s, 128); return s.ToString(); }
  public static uint Pid(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }
  // The visible or hidden top-level window of this process and class.
  public static IntPtr Find(int pid, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { if (Pid(h) == pid && Class(h) == cls) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static string At(int x, int y) {
    var h = GetAncestor(WindowFromPoint(new POINT { X = x, Y = y }), 2);
    return Class(h) + "/" + Pid(h);
  }
  static IntPtr LP(int x, int y) { return (IntPtr)(((y & 0xFFFF) << 16) | (x & 0xFFFF)); }
  public static void Post(IntPtr h, uint m, int w, int x, int y) { PostMessage(h, m, (IntPtr)w, LP(x, y)); }
  static Random rng = new Random(7);
  // A human click at a client point: move, press, a small movement, a hold of 80 to 150 ms, release.
  public static void Click(IntPtr h, int x, int y) {
    Post(h, 0x200, 0, x - 3, y - 2); Thread.Sleep(20);
    Post(h, 0x200, 0, x, y); Thread.Sleep(20);
    Post(h, 0x201, 1, x, y); Thread.Sleep(30 + rng.Next(30));
    int dx = 1 + rng.Next(4), dy = rng.Next(4);
    Post(h, 0x200, 1, x + dx, y + dy); Thread.Sleep(50 + rng.Next(40));
    Post(h, 0x202, 0, x + dx, y + dy);
  }
  public static void Drag(IntPtr h, int x, int y, int x2, int y2, int steps, int ms) {
    Post(h, 0x200, 0, x, y); Thread.Sleep(20);
    Post(h, 0x201, 1, x, y);
    for (int i = 1; i <= steps; i++) { Thread.Sleep(ms); Post(h, 0x200, 1, x + (x2 - x) * i / steps, y + (y2 - y) * i / steps); }
    Thread.Sleep(30); Post(h, 0x202, 0, x2, y2);
  }
  // Mouse wheel: lparam is in screen coordinates.
  public static void Wheel(IntPtr h, int delta, int sx, int sy) { PostMessage(h, 0x20A, (IntPtr)(delta << 16), LP(sx, sy)); }
  public static void Key(IntPtr h, int vk) { PostMessage(h, 0x100, (IntPtr)vk, (IntPtr)1); Thread.Sleep(40); PostMessage(h, 0x101, (IntPtr)vk, unchecked((IntPtr)(long)0xC0000001)); }
  public static void Type(IntPtr h, int vk, int scan) { PostMessage(h, 0x100, (IntPtr)vk, (IntPtr)(1 | (scan << 16))); Thread.Sleep(30); PostMessage(h, 0x101, (IntPtr)vk, unchecked((IntPtr)(long)(0xC0000001u | (uint)(scan << 16)))); Thread.Sleep(30); }
  // One typed character: key down, WM_CHAR and key up together (WM_CHAR alone types nothing).
  public static void TypeChar(IntPtr h, int vk, int scan, char c) {
    PostMessage(h, 0x100, (IntPtr)vk, (IntPtr)(1 | (scan << 16)));
    PostMessage(h, 0x102, (IntPtr)c, (IntPtr)(1 | (scan << 16)));
    PostMessage(h, 0x101, (IntPtr)vk, unchecked((IntPtr)(long)(0xC0000001u | (uint)(scan << 16))));
    Thread.Sleep(30);
  }
  public static double Cycles(int pid) { ulong c; QueryProcessCycleTime(Process.GetProcessById(pid).Handle, out c); return c; }
  // Round trips of an empty message to a window of the UI thread: the longest one is the longest busy time seen.
  static volatile bool probing; static double worst; static int count; static Thread probe;
  public static void ProbeStart(IntPtr h) {
    probing = true; worst = 0; count = 0;
    probe = new Thread(() => { var w = Stopwatch.StartNew(); while (probing) { IntPtr r; double a = w.Elapsed.TotalMilliseconds; SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 0, 2000, out r); double d = w.Elapsed.TotalMilliseconds - a; if (d > worst) worst = d; count++; Thread.Sleep(2); } });
    probe.Start();
  }
  public static string ProbeStop() { probing = false; probe.Join(); return "worst_ms=" + worst.ToString("F1") + " probes=" + count; }
}
'@
[void][H]::SetProcessDPIAware()
if (-not $Exe) { $Exe = $env:MIMI_TEST_EXE }   # hidden.ps1 -Exe
if (-not $Exe) {
  $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\..\..\target" }
  $Exe = [IO.Path]::GetFullPath("$target\release\mimi-native.exe")
}
function Start-Mimi([string[]]$a) {
  # -NoNewWindow: a debug exe is a console program, and a new console opens a terminal window on the owner's screen.
  $p = Start-Process -FilePath $Exe -ArgumentList $a -PassThru -NoNewWindow
  $null = $p.Handle  # without it ExitCode is empty after the exit
  Start-Sleep -Milliseconds 1200
  $p
}
function Dump($p, [int]$n) { [void][H]::PostMessage([H]::Find($p.Id, 'MimiNativeDevBody'), 0x8004, [IntPtr]$n, [IntPtr]::Zero); Start-Sleep -Milliseconds 200 }
function DumpMove($p, [int]$n) { [void][H]::PostMessage([H]::Find($p.Id, 'MimiNativeDevBody'), 0x8006, [IntPtr]$n, [IntPtr]::Zero) }
function Stop-Mimi($p) {
  if (-not $p.HasExited) { $h = [H]::Find($p.Id, 'MimiNativeDevBody'); [void][H]::PostMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero); if (-not $p.WaitForExit(5000)) { Get-Process mimi-native -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe -and $_.Id -eq $p.Id } | Stop-Process -Force; "forced stop" } }
  "exit=$($p.ExitCode)"
}
function Rect($h) { $r = New-Object H+RECT; [void][H]::GetWindowRect($h, [ref]$r); $r }
function Info($p) {
  foreach ($c in 'MimiNativeDevBody','MimiNativeDevHit','MimiNativeDevPanel') { $h = [H]::Find($p.Id, $c); if ($h -ne [IntPtr]::Zero) { $r = Rect $h; "$c h=$h vis=$([H]::IsWindowVisible($h)) rect=$($r.L),$($r.T),$($r.R-$r.L)x$($r.B-$r.T) ex=0x$('{0:X8}' -f [H]::GetWindowLong($h,-20))" } else { "$c none" } }
}
function Mem($p) {
  $p.Refresh()
  $w = (Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($p.Id)").WorkingSetPrivate
  "private_ws_mb={0:F1} private_bytes_mb={1:F1} ws_mb={2:F1}" -f ($w/1MB), ($p.PrivateMemorySize64/1MB), ($p.WorkingSet64/1MB)
}
