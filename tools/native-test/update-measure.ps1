param([string]$Exe, [string]$States = 'closed,dev', [int]$Samples = 3)
# CPU in ms/s of closed rest and of the open update panel. Run through hidden.ps1. A state other than closed and dev
# sets MIMI_UPDATE_FAKE (only a build with debug assertions obeys it).
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture
. "$PSScriptRoot\measure-lib.ps1"
(Get-Process -Id $PID).PriorityClass = 'Normal'  # the app inherits this value
$me = $PID; $c0 = [H]::Cycles($me); $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 2000) {}; $PerMs = ([H]::Cycles($me) - $c0) / $sw.Elapsed.TotalMilliseconds
function Load { [int](Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average }
$base = $env:APPDATA
foreach ($s in 1..$Samples) {
  foreach ($state in $States.Split(',')) {
    Remove-Item Env:MIMI_UPDATE_FAKE -ErrorAction SilentlyContinue
    if ($state -notin 'closed','dev') { $env:MIMI_UPDATE_FAKE = $state }
    $env:APPDATA = Join-Path $base "$state-$s"
  if ($state -eq 'waiting') {
    $d = Join-Path $env:APPDATA 'com.mimi.island.rust-trial'
    New-Item -ItemType Directory -Force $d | Out-Null
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 600000
    Set-Content "$d\focus.json" "{`"end_at`":$end,`"len_min`":25,`"days`":[],`"best`":0}" -Encoding Ascii
  }
    $a = @('--no-input', '--no-sleep', '--lang', '1', '--quit-after', '60')
    if ($state -ne 'closed') { $a += @('--open', 'update') }
    $p = Start-Mimi $a; Start-Sleep 6
    $l = Load; $x = [H]::Cycles($p.Id); $w = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep 10; $y = [H]::Cycles($p.Id)
    $panel = [H]::Find($p.Id, 'MimiNativeDevPanel'); $size = if ($panel -ne [IntPtr]::Zero -and [H]::IsWindowVisible($panel)) { $r = Rect $panel; "$($r.R-$r.L)x$($r.B-$r.T)" } else { 'no panel' }
    "sample $s $state cpu={0:F2} ms/s load={1}/{2}% window=$size $(Mem $p)" -f (($y - $x) / $PerMs / $w.Elapsed.TotalSeconds), $l, (Load)
    Stop-Mimi $p | Out-Null
  }
}
