param([string]$Exe, [string]$Dir)
. "$PSScriptRoot\measure-lib.ps1"
New-Item -ItemType Directory -Force $Dir | Out-Null
$env:MIMI_TEST_MUTE = '1'
function T($p, $n) { [void][H]::PostMessage([H]::Find($p.Id,'MimiNativeDevBody'), 0x8007, [IntPtr]$n, [IntPtr]::Zero); Start-Sleep -Milliseconds 120 }
function HitSize($p) { $r = Rect ([H]::Find($p.Id,'MimiNativeDevHit')); "$($r.R-$r.L)x$($r.B-$r.T)" }
function Has($p, $c) { $h=[H]::Find($p.Id,$c); $h -ne [IntPtr]::Zero -and [H]::IsWindowVisible($h) }
$script:bad = 0
function Check($ok, $what) { if ($ok) { "PASS $what" } else { "FAIL $what"; $script:bad++ } }
function Said($what) { (Select-String -Path "$Dir\log.txt" -SimpleMatch $what | Measure-Object).Count }
$p = Start-Mimi @('--no-input','--lang','1','--log-input',"$Dir\log.txt",'--dump-png',$Dir); Start-Sleep 2
$hit=[H]::Find($p.Id,'MimiNativeDevHit')
T $p 13; Start-Sleep -Milliseconds 500; Check (Has $p 'MimiNativeDevLoupe') 'pick starts'
T $p 17; Start-Sleep 1.2; Check (-not (Has $p 'MimiNativeDevLoupe') -and (Said 'test: clipboard #FF8A65') -eq 1) 'left click picks, fake clipboard'; Start-Sleep 7
T $p 13; Start-Sleep -Milliseconds 400; T $p 16; Start-Sleep -Milliseconds 700; Check (-not (Has $p 'MimiNativeDevLoupe') -and (Said 'pick done picked=false') -eq 1) 'Esc cancels'; Start-Sleep 3
T $p 13; Start-Sleep -Milliseconds 400; T $p 18; Start-Sleep -Milliseconds 700; Check (-not (Has $p 'MimiNativeDevLoupe') -and (Said 'pick done picked=false') -eq 2) 'right click cancels'; Start-Sleep 3
T $p 14; Start-Sleep 1; Check ((HitSize $p) -eq '88x15') 'tuck by hotkey'
T $p 14; Start-Sleep 1; Check ((HitSize $p) -eq '132x40') 'untuck by hotkey'
[H]::Drag($hit,66,35,66,1,6,15); Start-Sleep 1; Check ((HitSize $p) -eq '88x15') 'tuck by drag'
[H]::Drag($hit,40,3,40,30,6,15); Start-Sleep 1; Check ((HitSize $p) -eq '132x40') 'untuck by pull'
[H]::Click($hit,66,20); Start-Sleep 1.5; $panel=[H]::Find($p.Id,'MimiNativeDevPanel'); [H]::Click($panel,233,159); Start-Sleep 1.5; Dump $p 1; [H]::Click($panel,235,72); Start-Sleep -Milliseconds 300; foreach ($c in 'T','e','a') { [H]::TypeChar($panel,[int][char]$c.ToUpper(),0,[char]$c) }; Start-Sleep -Milliseconds 400; [H]::Click($panel,419,238); Start-Sleep 1.5; Dump $p 5
$t = Said ' tucked'; $k = Said 'event Host(Key(Tuck))'
T $p 14; Start-Sleep 1.2; Dump $p 2; Check ((Has $p 'MimiNativeDevPanel') -and (Said 'event Host(Key(Tuck))') -eq ($k + 1) -and (Said ' tucked') -eq $t) 'meeting setup: tuck refused, panel stays'
Stop-Mimi $p
# Rings (muted).
$a = "$env:APPDATA\com.mimi.island.rust-trial\alarms.json"
function Arm($s) { $at = [DateTimeOffset]::UtcNow.AddSeconds($s).ToUnixTimeMilliseconds(); Set-Content -Encoding ascii $a ('{"alarms":[{"id":"t' + $at + '","label":"Tea","at":' + $at + ',"source":"manual"}],"dismissed":[]}') }
Arm 8; Remove-Item "$Dir\log.txt"
$p = Start-Mimi @('--no-input','--lang','1','--log-input',"$Dir\log.txt",'--dump-png',$Dir); Start-Sleep 3
T $p 13; Start-Sleep -Milliseconds 500; Check (Has $p 'MimiNativeDevLoupe') 'pick before the ring'
Start-Sleep 8; Check (-not (Has $p 'MimiNativeDevLoupe') -and (Has $p 'MimiNativeDevPanel') -and (Said 'pick done picked=false') -eq 1) 'ring ends the pick'; Dump $p 3
T $p 13; Start-Sleep -Milliseconds 500; Check (-not (Has $p 'MimiNativeDevLoupe')) 'no pick during the ring'
T $p 1; Start-Sleep 3; Stop-Mimi $p
Arm 12; Remove-Item "$Dir\log.txt"
$p = Start-Mimi @('--no-input','--lang','1','--log-input',"$Dir\log.txt",'--dump-png',$Dir); Start-Sleep 2
T $p 14; Start-Sleep 6.5; Check ((HitSize $p) -eq '88x15' -and -not (Has $p 'MimiNativeDevPanel') -and (Said ' tucked') -eq 1) 'tucked before the ring (after its warning card)'
Start-Sleep 5; Check (Has $p 'MimiNativeDevPanel') 'tucked Mimi comes out for the ring'; Dump $p 4
T $p 1; Start-Sleep 3; Check (-not (Has $p 'MimiNativeDevPanel') -and (HitSize $p) -eq '88x15') 'back to the line after the ring'
Stop-Mimi $p
"failed checks: $script:bad"
exit $script:bad
