param([string]$Script, [string]$Out, [int]$Secs = 120, [string]$Rest = '', [string]$Exe = '', [string]$AppData = '', [string]$Music = 'card')
# Usage: pwsh -File hidden.ps1 -Script <abs.ps1> -Out <abs log> [-Secs 120] [-Rest 'args'] [-Exe <abs mimi-native.exe>] [-AppData <scratch dir>] [-Music <scene>]
# Run it with pwsh 7: Windows PowerShell 5.1 splits the -Rest quoting.
# A -Rest value that starts with "-" and has quotes in it fails under pwsh -File: write it as -Rest:<value>.
# -Exe reaches a script that dot-sources measure-lib.ps1 and gets no exe of its own (MIMI_TEST_EXE). Others take it in -Rest.
# The test gets a scratch %APPDATA% (no saved alarm of an earlier build can ring) and fake music (MIMI_MUSIC_FAKE).
if ($PSVersionTable.PSVersion.Major -lt 7) { "use pwsh 7"; exit 2 }
# A full path: the leftover check below compares it with the path of the process.
if ($Exe) { $Exe = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Exe) }
$given = $Exe
if (-not $Exe) {
  $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\..\..\target" }
  $Exe = [IO.Path]::GetFullPath("$target\release\mimi-native.exe")
}
if (-not $AppData) { $AppData = "$env:TEMP\mimi-test-appdata\$([guid]::NewGuid().ToString('N'))" }
$AppData = [IO.Path]::GetFullPath($AppData)
if ($AppData.TrimEnd('\') -eq [Environment]::GetFolderPath('ApplicationData')) { "refused: -AppData is the real APPDATA"; exit 2 }
# powershell -File drops a quoted argument that starts with "--": put a space in front of it (st-uia.ps1 trims it).
$Rest = $Rest -replace '(^|\s)"--', '$1" --'
# One instance only. Another run may own the running one: do not start and do not stop it.
if (Get-Process mimi-native -ErrorAction SilentlyContinue) { "busy: mimi-native runs already"; exit 2 }
# Runs a test script on its own Win32 desktop, which is never shown, at BelowNormal priority.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct SI { public int cb; public string r, desktop, title; public int x, y, cx, cy, ccx, ccy, fill, flags; public short show, r2; public IntPtr r3, hin, hout, herr; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr process, thread; public uint pid, tid; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr CreateDesktopW(string n, IntPtr a, IntPtr b, int f, uint access, IntPtr s);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr h);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern bool CreateProcessW(string app, System.Text.StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit, uint flags, IntPtr env, string dir, ref SI si, out PI pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr h, uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  public static string Run(string cmd, int ms) {
    IntPtr desk = CreateDesktopW("mimi-test-hidden", IntPtr.Zero, IntPtr.Zero, 0, 0x10000000, IntPtr.Zero);
    if (desk == IntPtr.Zero) return "no desktop";
    var si = new SI(); si.cb = Marshal.SizeOf(typeof(SI)); si.desktop = "winsta0\\mimi-test-hidden"; PI pi;
    // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS; children inherit both the desktop and the priority.
    if (!CreateProcessW(null, new System.Text.StringBuilder(cmd), IntPtr.Zero, IntPtr.Zero, false, 0x08004000, IntPtr.Zero, null, ref si, out pi)) { CloseDesktop(desk); return "start failed " + Marshal.GetLastWin32Error(); }
    string result;
    if (WaitForSingleObject(pi.process, (uint)ms) != 0) {
      // Stop the whole tree that this script started, not only cmd.
      var kill = System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("taskkill", "/PID " + pi.pid + " /T /F") { UseShellExecute = false, CreateNoWindow = true });
      kill.WaitForExit(); TerminateProcess(pi.process, 9); result = "timeout";
    } else { uint code; GetExitCodeProcess(pi.process, out code); result = "done exit=" + code; }
    CloseHandle(pi.thread); CloseHandle(pi.process); CloseDesktop(desk);
    return result;
  }
}
'@
$cmd = "cmd /c powershell -NoProfile -ExecutionPolicy Bypass -File `"$Script`" $Rest > `"$Out`" 2>&1"
New-Item -ItemType Directory -Force $AppData | Out-Null
$old = $env:APPDATA, $env:MIMI_MUSIC_FAKE, $env:MIMI_SCRATCH, $env:LOCALAPPDATA, $env:MIMI_TEST_EXE
$env:MIMI_TEST_EXE = $given   # empty removes it: each script then keeps its own default
# The local folder is scratch too: the trial build keeps its shelf pictures there.
New-Item -ItemType Directory -Force "$AppData-local" | Out-Null
$env:LOCALAPPDATA = "$AppData-local"
$env:APPDATA = $AppData; $env:MIMI_MUSIC_FAKE = $Music; $env:MIMI_SCRATCH = '1'   # the child inherits these
"exe=$Exe"; "appdata=$AppData music=$Music"
try { $r = [D]::Run($cmd, $Secs * 1000) } finally { $env:APPDATA, $env:MIMI_MUSIC_FAKE, $env:MIMI_SCRATCH, $env:LOCALAPPDATA, $env:MIMI_TEST_EXE = $old }
"hidden: $r"
Get-Content $Out
Get-Process mimi-native -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe } | ForEach-Object { "leftover $($_.Id), stopped"; $_ | Stop-Process -Force }
if ($r -match '^done exit=(-?\d+)$') { exit [int]$Matches[1] } else { exit 1 }
