param($Exe, $Root, $Plan)
# Pictures of the app's own pixels. Run through hidden.ps1. Plan file: one "name,panel,scene,theme,lang,music,alarm,wheel" per line
# (panel "-" none; scene "-" none, else MIMI_UPDATE_FAKE; alarm 1: one alarm in three days; wheel: scroll first).
. "$PSScriptRoot\measure-lib.ps1"
$env:MIMI_TEST_MUTE = '1'
$base = $env:APPDATA
$bad = 0
foreach ($line in Get-Content $Plan) {
  if (-not $line.Trim()) { continue }
  $name, $panel, $scene, $theme, $lang, $music, $alarm, $wheel = $line.Split(',')
  $dir = Join-Path $Root $name
  New-Item -ItemType Directory -Force $dir | Out-Null
  Remove-Item "$dir\d1.png" -ErrorAction SilentlyContinue
  if ($scene -eq '-') { Remove-Item Env:MIMI_UPDATE_FAKE -ErrorAction SilentlyContinue } else { $env:MIMI_UPDATE_FAKE = $scene }
  $env:MIMI_MUSIC_FAKE = $music
  $env:APPDATA = Join-Path $base $name
  $data = Join-Path $env:APPDATA 'com.mimi.island.rust-trial'
  New-Item -ItemType Directory -Force $data | Out-Null
  if ($alarm -eq '1') {
    $at = [DateTimeOffset]::UtcNow.AddDays(3).ToUnixTimeMilliseconds()
    Set-Content "$data\alarms.json" "{`"alarms`":[{`"id`":`"a1`",`"label`":`"Stand up`",`"at`":$at,`"source`":`"manual`"}]}" -Encoding Ascii
  }
  if ($scene -eq 'waiting') {
    $d = Join-Path $env:APPDATA 'com.mimi.island.rust-trial'
    New-Item -ItemType Directory -Force $d | Out-Null
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + 600000
    Set-Content "$d\focus.json" "{`"end_at`":$end,`"len_min`":25,`"days`":[],`"best`":0}" -Encoding Ascii
  }
  $a = @('--theme', $theme, '--lang', $lang, '--no-input', '--no-sleep', '--quit-after', '20', '--log-input', "`"$dir\log.txt`"", '--dump-png', "`"$dir`"")
  if ($panel -ne '-') { $a = @('--open', $panel) + $a }
  $p = Start-Mimi $a
  # On a loaded PC the panel comes late: wait for it, then for its reveal.
  if ($panel -ne '-') { for ($i = 0; $i -lt 200 -and -not (Select-String -Path "$dir\log.txt" -SimpleMatch 'panel ready' -Quiet -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Milliseconds 100 } }
  Start-Sleep -Milliseconds 3000
  if ([int]$wheel) {
    $h = [H]::Find($p.Id, 'MimiNativeDevPanel'); $r = Rect $h
    [H]::Post($h, 0x200, 0, 235, 150); Start-Sleep -Milliseconds 100; [H]::Wheel($h, [int]$wheel, $r.L + 235, $r.T + 150); Start-Sleep -Milliseconds 900
  }
  Dump $p 1
  for ($i = 0; $i -lt 30 -and -not (Test-Path "$dir\d1.png"); $i++) { Start-Sleep -Milliseconds 100 }
  if (Test-Path "$dir\d1.png") { "ok $name" } else { "FAIL $name no picture"; $bad++ }
  Stop-Mimi $p | Out-Null
}
"failed pictures: $bad"
exit $bad
