param([string]$Exe = '', [int]$Samples = 3, [int]$Cycles = 20)
# Run it on the hidden desktop: hidden.ps1 -Script <abs>\measure.ps1 -Out <abs log> -Secs 600
[Threading.Thread]::CurrentThread.CurrentCulture = [Globalization.CultureInfo]::InvariantCulture
. "$PSScriptRoot\measure-lib.ps1"
if (Get-Process mimi-native -ErrorAction SilentlyContinue) { "busy: mimi-native runs already"; exit 2 }
(Get-Process -Id $PID).PriorityClass = 'Normal'  # hidden.ps1 starts at BelowNormal; the app inherits this value
# TSC cycles per ms: spin this process for 2 s.
$me = [Diagnostics.Process]::GetCurrentProcess().Id
$c0 = [H]::Cycles($me); $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt 2000) {}; $PerMs = ([H]::Cycles($me) - $c0) / $sw.Elapsed.TotalMilliseconds
"cycles per ms=$([math]::Round($PerMs))"
function Load { (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average }
function Cpu($p, $secs) { $l = Load; $a = [H]::Cycles($p.Id); $w = [Diagnostics.Stopwatch]::StartNew(); Start-Sleep -Milliseconds ($secs * 1000); $b = [H]::Cycles($p.Id); "{0:F2} ms/s (load {1:F0}/{2:F0}%)" -f (($b - $a) / $PerMs / $w.Elapsed.TotalSeconds), $l, (Load) }
function OpenCost($p, $block) { $a = [H]::Cycles($p.Id); & $block; Start-Sleep -Milliseconds 750; "{0:F1} ms" -f (([H]::Cycles($p.Id) - $a) / $PerMs) }
foreach ($s in 1..$Samples) {
  "--- sample $s"
  $p = Start-Mimi @('--no-input', '--lang', '1'); Start-Sleep -Seconds 6
  $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $body = [H]::Find($p.Id, 'MimiNativeDevBody')
  "closed: $(Mem $p) load=$([math]::Round((Load)))%"
  "cpu rest closed: $(Cpu $p 10)"
  "cpu open anim: $(OpenCost $p { [H]::Click($hit, 66, 20) }) load $([math]::Round((Load)))%"
  Start-Sleep -Seconds 2
  $panel = [H]::Find($p.Id, 'MimiNativeDevPanel')
  "home: $(Mem $p) load=$([math]::Round((Load)))%"
  "cpu rest home: $(Cpu $p 10)"
  "cpu settings anim: $(OpenCost $p { [H]::Click($panel, 440, 28) }) load $([math]::Round((Load)))%"
  Start-Sleep -Seconds 2
  "settings: $(Mem $p) load=$([math]::Round((Load)))%"
  Info $p   # window rects in px: record the largest one
  if ($s -eq 1) { "modules: " + ((Get-Process -Id $p.Id).Modules | ForEach-Object ModuleName | Sort-Object) -join ' ' }
  "cpu rest settings: $(Cpu $p 10)"
  [H]::Key($panel, 0x1B); Start-Sleep -Milliseconds 900
  "cpu close anim: $(OpenCost $p { [H]::Key($panel, 0x1B) }) load $([math]::Round((Load)))%"
  Start-Sleep -Seconds 5
  "after close: $(Mem $p) load=$([math]::Round((Load)))%"
  Stop-Mimi $p
  $p = Start-Mimi @('--no-input', '--lang', '1', '--follow-loop', '3'); Start-Sleep -Seconds 4
  "cpu eye follow closed: $(Cpu $p 10)"
  $hit = [H]::Find($p.Id, 'MimiNativeDevHit')
  [H]::Click($hit, 66, 20); Start-Sleep -Seconds 2
  "cpu eye follow home: $(Cpu $p 10)"
  Stop-Mimi $p
}
"--- UI gaps (separate pass: the probe costs CPU)"
foreach ($s in 1..$Samples) {
  $p = Start-Mimi @('--no-input', '--lang', '1'); Start-Sleep -Seconds 6
  $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $body = [H]::Find($p.Id, 'MimiNativeDevBody')
  [H]::ProbeStart($body); [H]::Click($hit, 66, 20); Start-Sleep -Milliseconds 750; $u = [H]::ProbeStop()
  "sample $s load $([math]::Round((Load)))% ui probe first open: $u"
  Start-Sleep -Seconds 2; $panel = [H]::Find($p.Id, 'MimiNativeDevPanel')
  [H]::ProbeStart($body); [H]::Click($panel, 440, 28); Start-Sleep -Milliseconds 750; $u = [H]::ProbeStop()
  "sample $s load $([math]::Round((Load)))% ui probe settings: $u"
  Stop-Mimi $p
}
"--- $Cycles open and close cycles"
$p = Start-Mimi @('--no-input', '--lang', '1'); Start-Sleep -Seconds 6
$hit = [H]::Find($p.Id, 'MimiNativeDevHit')
"start: $(Mem $p) load=$([math]::Round((Load)))%"
foreach ($i in 1..$Cycles) {
  [H]::Click($hit, 66, 20); Start-Sleep -Milliseconds 800
  $panel = [H]::Find($p.Id, 'MimiNativeDevPanel')
  if ($i % 2) { [H]::Click($panel, 440, 28); Start-Sleep -Milliseconds 800; [H]::Key($panel, 0x1B); Start-Sleep -Milliseconds 800 }
  [H]::Key($panel, 0x1B); Start-Sleep -Milliseconds 800
  if ($i -eq 1 -or $i % 5 -eq 0 -or $i -eq $Cycles) { "after $($i): $(Mem $p) load=$([math]::Round((Load)))% open=$([H]::Find($p.Id, 'MimiNativeDevPanel') -ne [IntPtr]::Zero)" }
}
Start-Sleep -Seconds 10
"end +10s: $(Mem $p) load=$([math]::Round((Load)))%"
Stop-Mimi $p
