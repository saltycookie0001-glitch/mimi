param([string]$Exe, [string]$Build, [string]$State = 'asleep', [int]$Secs = 60)
# CPU of closed Mimi over $Secs seconds, six slices. State asleep: without --no-sleep; awake: with it. Run through hidden.ps1.
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture
. "$PSScriptRoot\measure-lib.ps1" -Exe $Exe
if (Get-Process mimi-native -ErrorAction SilentlyContinue) { 'busy'; exit 2 }
(Get-Process -Id $PID).PriorityClass = 'Normal'  # the app inherits this value
$me = $PID; $c0 = [H]::Cycles($me); $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 2000) {}; $PerMs = ([H]::Cycles($me) - $c0) / $sw.Elapsed.TotalMilliseconds
function Load { [int](Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average }
$a = @('--no-input', '--lang', '1', '--log-input', "`"$env:APPDATA\app.log`"")
if ($State -eq 'awake') { $a += '--no-sleep' }
$p = Start-Mimi $a; Start-Sleep 8
$slices = @(); $loads = @(Load); $start = [H]::Cycles($p.Id); $prev = $start; $pt = 0; $w = [Diagnostics.Stopwatch]::StartNew()
foreach ($i in 1..6) {
  while ($w.Elapsed.TotalSeconds -lt $i * $Secs / 6) { Start-Sleep -Milliseconds 50 }
  $n = [H]::Cycles($p.Id); $t = $w.Elapsed.TotalSeconds; $slices += '{0:F2}' -f (($n - $prev) / $PerMs / ($t - $pt)); $prev = $n; $pt = $t; $loads += Load
}
"RES build=$Build state=$State ms_s={0:F2} slices={1} load={2:F0}(max {3}) $(Mem $p)" -f (($prev - $start) / $PerMs / $pt), ($slices -join ','), ($loads | Measure-Object -Average).Average, ($loads | Measure-Object -Maximum).Maximum
Stop-Mimi $p | Out-Null
