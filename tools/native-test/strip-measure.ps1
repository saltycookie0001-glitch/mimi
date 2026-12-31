param($Base, $New, [int]$Samples = 3, [int]$Secs = 60)
# CPU in ms/s of closed Mimi: asleep with no strip, with a focus round (a countdown once a second on the new build) and
# with an alarm countdown. Run through hidden.ps1. $Base is the build without strips. Release builds; nothing rings:
# the alarm is 9 minutes away and each run ends after 90 s.
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture
$Exe = $New
. "$PSScriptRoot\measure-lib.ps1"
(Get-Process -Id $PID).PriorityClass = 'Normal'  # the app inherits this value
$me = $PID; $c0 = [H]::Cycles($me); $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 2000) {}; $PerMs = ([H]::Cycles($me) - $c0) / $sw.Elapsed.TotalMilliseconds
function Load { [int](Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average }
$root = $env:APPDATA
foreach ($s in 1..$Samples) {
  foreach ($case in 'base:asleep', 'new:asleep', 'base:timer', 'new:timer', 'new:alarm') {
    $build, $state = $case.Split(':')
    $Exe = if ($build -eq 'base') { $Base } else { $New }
    $env:APPDATA = Join-Path $root "$build-$state-$s"
    $data = Join-Path $env:APPDATA 'com.mimi.island.native-dev'
    New-Item -ItemType Directory -Force $data | Out-Null
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    if ($state -eq 'timer') { Set-Content "$data\focus.json" "{`"end_at`":$($now + 1475000),`"len_min`":25,`"days`":[],`"best`":0}" -Encoding Ascii }
    if ($state -eq 'alarm') { Set-Content "$data\alarms.json" "{`"alarms`":[{`"id`":`"a1`",`"label`":`"Stand up`",`"at`":$($now + 540000),`"source`":`"manual`",`"stage`":1}]}" -Encoding Ascii }
    Copy-Item -Recurse -Force $data (Join-Path $env:APPDATA 'com.mimi.island.rust-trial')
    $p = Start-Mimi @('--no-input', '--lang', '1', '--quit-after', "$($Secs + 30)")
    Start-Sleep 15
    $l = Load; $x = [H]::Cycles($p.Id); $w = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep $Secs; $y = [H]::Cycles($p.Id)
    $body = [H]::Find($p.Id, 'MimiNativeDevBody'); $r = Rect $body
    "sample $s $build $state cpu={0:F3} ms/s load={1}/{2}% window=$($r.R-$r.L)x$($r.B-$r.T) $(Mem $p)" -f (($y - $x) / $PerMs / $w.Elapsed.TotalSeconds), $l, (Load)
    Stop-Mimi $p | Out-Null
  }
}
