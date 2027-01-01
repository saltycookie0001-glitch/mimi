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
# Client px of the panel: the More slot of the section row, and Settings on the More page (ui/panels/home.slint).
function GoMore($panel) { [H]::Click($panel, 436, 28) }
function GoSettings($panel) { [H]::Click($panel, 407, 120) }
# Esc goes back one page at a time; press it until the panel is gone.
function Shut($p) { for ($k = 0; $k -lt 4 -and [H]::Find($p.Id, 'MimiNativeDevPanel') -ne [IntPtr]::Zero; $k++) { [H]::Key([H]::Find($p.Id, 'MimiNativeDevPanel'), 0x1B); Start-Sleep -Milliseconds 800 } }
foreach ($s in 1..$Samples) {
  "--- sample $s"
  $p = Start-Mimi @('--no-input', '--lang', '1'); Start-Sleep -Seconds 6
  $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $body = [H]::Find($p.Id, 'MimiNativeDevBody')
  "closed: $(Mem $p) load=$([math]::Round((Load)))%"
  "cpu rest closed: $(Cpu $p 10)"
  "cpu open anim: $(OpenCost $p { [H]::Click($hit, 66, 20) }) load $([math]::Round((Load)))%"
  Start-Sleep -Seconds 2
  $panel = [H]::Find($p.Id, 'MimiNativeDevPanel')
  # A click opens the music card while a song plays (hidden.ps1 default), Tasks with -Music nap.
  "first page: $(Mem $p) load=$([math]::Round((Load)))%"
  "cpu rest first page: $(Cpu $p 10)"
  "cpu more anim: $(OpenCost $p { GoMore $panel }) load $([math]::Round((Load)))%"
  Start-Sleep -Seconds 2
  "more: $(Mem $p) load=$([math]::Round((Load)))%"
  "cpu rest more: $(Cpu $p 10)"
  "cpu settings anim: $(OpenCost $p { GoSettings $panel }) load $([math]::Round((Load)))%"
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
  "cpu eye follow open: $(Cpu $p 10)"
  Stop-Mimi $p
}
"--- UI gaps (separate pass: the probe costs CPU)"
foreach ($s in 1..$Samples) {
  $p = Start-Mimi @('--no-input', '--lang', '1'); Start-Sleep -Seconds 6
  $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $body = [H]::Find($p.Id, 'MimiNativeDevBody')
  [H]::ProbeStart($body); [H]::Click($hit, 66, 20); Start-Sleep -Milliseconds 750; $u = [H]::ProbeStop()
  "sample $s load $([math]::Round((Load)))% ui probe first open: $u"
  Start-Sleep -Seconds 2; $panel = [H]::Find($p.Id, 'MimiNativeDevPanel')
  GoMore $panel; Start-Sleep -Seconds 2
  [H]::ProbeStart($body); GoSettings $panel; Start-Sleep -Milliseconds 750; $u = [H]::ProbeStop()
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
  if ($i % 2) { GoMore $panel; Start-Sleep -Milliseconds 800; GoSettings $panel; Start-Sleep -Milliseconds 800 }
  Shut $p
  if ($i -eq 1 -or $i % 5 -eq 0 -or $i -eq $Cycles) { Start-Sleep -Seconds 5; "after $($i): $(Mem $p) load=$([math]::Round((Load)))% open=$([H]::Find($p.Id, 'MimiNativeDevPanel') -ne [IntPtr]::Zero)" }
}
Start-Sleep -Seconds 10
"end +10s: $(Mem $p) load=$([math]::Round((Load)))%"
Stop-Mimi $p
