param($Exe, $Root, $Plan)
# Pictures and state checks of the strips on closed Mimi. Run through hidden.ps1 with a testhooks exe: a release
# build without it would beep and, for a ring, raise the real volume. The volume is made up (WM_TEST_HOST 40).
# Plan: one "name,theme,lang,alarm,focus,acts" per line. alarm: "-" or "<seconds from now>:<stage>:<label>";
# focus: "-" or seconds left of a 25 min round; acts (";" between): vol:<n> wait:<ms> dump:<n> click tuck open (arg in the plan).
. "$PSScriptRoot\measure-lib.ps1"
$env:MIMI_TEST_MUTE = '1'
$base = $env:APPDATA
$bad = 0
foreach ($line in Get-Content $Plan -Encoding UTF8) {
  if (-not $line.Trim()) { continue }
  $name, $theme, $lang, $alarm, $focus, $acts = $line.Split(',')
  $dir = Join-Path $Root $name
  New-Item -ItemType Directory -Force $dir | Out-Null
  Remove-Item "$dir\*.png", "$dir\log.txt" -ErrorAction SilentlyContinue
  $env:APPDATA = Join-Path $base $name
  $data = Join-Path $env:APPDATA 'com.mimi.island.native-dev'
  New-Item -ItemType Directory -Force $data | Out-Null
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  if ($alarm -ne '-') {
    $in, $stage, $label = $alarm.Split(':', 3)
    $json = @{ alarms = @(@{ id = 'a1'; label = $label; at = $now + 1000 * [long]$in; source = 'manual'; stage = [int]$stage }) } | ConvertTo-Json -Depth 4 -Compress
    [IO.File]::WriteAllText("$data\alarms.json", $json, [Text.UTF8Encoding]::new($false))
  }
  if ($focus -ne '-') { Set-Content "$data\focus.json" "{`"end_at`":$($now + 1000 * [long]$focus),`"len_min`":25,`"days`":[],`"best`":0}" -Encoding Ascii }
  # The trial branch keeps its data under another name.
  Copy-Item -Recurse -Force $data (Join-Path $env:APPDATA 'com.mimi.island.rust-trial')
  $a = @('--theme', $theme, '--lang', $lang, '--no-input', '--quit-after', '40', '--log-input', "`"$dir\log.txt`"", '--dump-png', "`"$dir`"")
  $p = Start-Mimi $a
  Start-Sleep -Milliseconds 1500
  $body = [H]::Find($p.Id, 'MimiNativeDevBody')
  foreach ($act in $acts.Split(';')) {
    $what, $n = $act.Split(':')
    switch ($what) {
      'vol' { [H]::Post($body, 0x8007, 40, [int]$n, 0) }
      'wait' { Start-Sleep -Milliseconds ([int]$n) }
      'move' { DumpMove $p ([int]$n); Start-Sleep -Milliseconds 100 }
      'dump' { Dump $p ([int]$n); for ($i = 0; $i -lt 30 -and -not (Test-Path "$dir\d$n.png"); $i++) { Start-Sleep -Milliseconds 100 } }
      'tuck' { [H]::Post($body, 0x8007, 14, 0, 0) }
      'cover' { [H]::Post($body, 0x8007, 20, 0, 0) }
      'uncover' { [H]::Post($body, 0x8007, 21, 0, 0) }
      # A mouse that stays where it is on the screen between press and release, while the window may move under it.
      'down' { $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $r = Rect $hit; $at = @(($r.L + 30), ($r.T + 20)); [H]::Post($hit, 0x201, 1, 30, 20) }
      'up' { $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $r = Rect $hit; [H]::Post($hit, 0x202, 0, $at[0] - $r.L, $at[1] - $r.T) }
      # Posted drags: a flick up to the screen edge tucks, a pull down on the line brings her back.
      'flick' { $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); [H]::Post($hit, 0x201, 1, 30, 35); Start-Sleep -Milliseconds 120; [H]::Post($hit, 0x202, 0, 30, 0) }
      'pull' { $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); [H]::Post($hit, 0x201, 1, 30, 3); Start-Sleep -Milliseconds 120; [H]::Post($hit, 0x200, 1, 30, 30); [H]::Post($hit, 0x202, 0, 30, 30) }
      'wheel' { [H]::Wheel([H]::Find($p.Id, 'MimiNativeDevHit'), $(if ($n -eq 'up') { 120 } else { -120 }), 0, 0) }
      'tray' { [H]::Post($body, 0x8007, [int]$n, 0, 0) }
      'panel' { $x, $y = $n.Split('/'); [H]::Click([H]::Find($p.Id, 'MimiNativeDevPanel'), [int]$x, [int]$y) }
      'click' { $hit = [H]::Find($p.Id, 'MimiNativeDevHit'); $r = Rect $hit; "$name hit $($r.R - $r.L)x$($r.B - $r.T)"; [H]::Click($hit, 30, 20) }
    }
  }
  $pngs = @(Get-ChildItem "$dir\d*.png" -ErrorAction SilentlyContinue).Count
  "$name pictures=$pngs"
  if (-not $pngs) { $bad++ }
  Stop-Mimi $p | Out-Null
  Select-String -Path "$dir\log.txt" -Pattern 'strip |sound:|open |close:|tucked|fault|panicked|wheel|focus' | ForEach-Object { "  $($_.Line)" } | Select-Object -First 14
}
"failed: $bad"
exit $bad
