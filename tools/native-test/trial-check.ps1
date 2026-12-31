param($Normal, $Hooks, $Root)
# The trial copy beside the installed Mimi. Run through hidden.ps1 (scratch APPDATA and LOCALAPPDATA). Plants decoy
# folders of the installed Mimi, runs a normal start and a start on a seeded shelf, and lists what was written.
$Exe = $Normal
. "$PSScriptRoot\measure-lib.ps1"
$env:MIMI_TEST_MUTE = '1'
$decoys = "$env:APPDATA\com.mimi.island", "$env:LOCALAPPDATA\com.mimi.island"
foreach ($d in $decoys) { New-Item -ItemType Directory -Force "$d\shelf" | Out-Null; Set-Content "$d\lang" 'ru'; Set-Content "$d\alarms.json" '{"alarms":[]}'; Set-Content "$d\shelf\index.json" '{"v":1,"items":[]}' }
# Content and write time (Get-FileHash does not load in this shell).
function Hashes { Get-ChildItem $decoys -Recurse -File | Sort-Object FullName | ForEach-Object { "$($_.FullName)|$($_.LastWriteTimeUtc.Ticks)|$([Convert]::ToBase64String([IO.File]::ReadAllBytes($_.FullName)))" } }
$before = Hashes
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$runBefore = (Get-ItemProperty $run | Out-String)
$shelf = "$env:LOCALAPPDATA\com.mimi.island.rust-trial\shelf"
New-Item -ItemType Directory -Force $shelf | Out-Null
Add-Type -AssemblyName System.Drawing
$bmp = [Drawing.Bitmap]::new(64, 64); $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Orange); $g.FillEllipse([Drawing.Brushes]::Navy, 12, 12, 40, 40); $bmp.Save("$shelf\s.png"); $bmp.Save("$shelf\1-a.t.jpg", [Drawing.Imaging.ImageFormat]::Jpeg); $g.Dispose(); $bmp.Dispose()
$at = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
[IO.File]::WriteAllText("$shelf\index.json", "{`"v`":1,`"items`":[{`"id`":`"1-a`",`"kind`":`"shot`",`"name`":`"Seeded`",`"file`":`"s.png`",`"w`":64,`"h`":64,`"bytes`":$((Get-Item "$shelf\s.png").Length),`"at`":$at}]}")
$p = Start-Mimi @('--autostart', '--quit-after', '8')
"normal start with --autostart: exited=$($p.WaitForExit(20000)) code=$($p.ExitCode)"
$Exe = $Hooks
New-Item -ItemType Directory -Force $Root | Out-Null
$p = Start-Mimi @('--lang', '1', '--open', 'shelf', '--no-input', '--quit-after', '20', '--log-input', "`"$Root\log.txt`"", '--dump-png', "`"$Root`"")
Start-Sleep 4; Dump $p 1; Start-Sleep 1
Stop-Mimi $p | Out-Null
"decoy entries with content: $(@($before | Where-Object { ($_ -split '\|')[2] }).Count)"
"decoys unchanged: $((($before -join ';') -eq ((Hashes) -join ';'))) ($($before.Count) files)"
"Run key unchanged: $($runBefore -eq (Get-ItemProperty $run | Out-String))"
'folders written:'; Get-ChildItem $env:APPDATA, $env:LOCALAPPDATA | ForEach-Object { "  $($_.FullName.Replace($env:TEMP,'%TEMP%'))" }
'trial data:'; Get-ChildItem "$env:APPDATA\com.mimi.island.rust-trial" -Recurse -File | ForEach-Object { "  $($_.Name) $($_.Length)" }
'--- mimi.log'; Get-Content "$env:APPDATA\com.mimi.island.rust-trial\mimi.log" -Encoding UTF8
