param($exe, $server, $dir, $mode, $cardY)
# One run of the whole app against the fake server on this PC. The launcher of the test updater only records.
# mode: ok | focus | bad | card | typed (a meeting title typed while a slow download runs). Exit 1 when a check fails. Run it through hidden.ps1 only (scratch APPDATA).
if ($env:MIMI_SCRATCH -ne '1') { 'run this through hidden.ps1 (scratch APPDATA)'; exit 2 }
if ($mode -notin 'ok','focus','bad','card','typed') { "unknown mode $mode"; exit 2 }
$script:failed = 0
function Get-Installers { @(Get-ChildItem $env:TEMP -Directory -Filter 'Mimi-9.9.9-updater-*' -ErrorAction SilentlyContinue).FullName }
$before = Get-Installers
function Check($cond, [string]$what) { if ($cond) { "PASS $what" } else { "FAIL $what"; $script:failed++ } }
$env:MIMI_TEST_MUTE = '1'
New-Item -ItemType Directory -Force $dir | Out-Null
Remove-Item "$dir\*" -Recurse -Force -ErrorAction SilentlyContinue
$env:MIMI_SHELL_SERVE = $dir
if ($mode -eq 'typed') { $env:MIMI_SHELL_SERVE_SLOW = '1' } else { Remove-Item Env:MIMI_SHELL_SERVE_SLOW -ErrorAction SilentlyContinue }
if ($mode -eq 'bad') { $env:MIMI_SHELL_SERVE_BAD = '1' } else { Remove-Item Env:MIMI_SHELL_SERVE_BAD -ErrorAction SilentlyContinue }
$s = Start-Process $server -PassThru -NoNewWindow -ArgumentList 'serve_a_fake_release --ignored --nocapture' -RedirectStandardOutput "$dir\server.out"
for ($i = 0; $i -lt 100 -and -not (Test-Path "$dir\server.txt"); $i++) { Start-Sleep -Milliseconds 100 }
$spec = (Get-Content "$dir\server.txt" -Raw).Trim()
$env:MIMI_UPDATE_TEST = "$spec|$dir\record.txt"
if ($mode -eq 'focus' -or $mode -eq 'card') {
    $data = Join-Path $env:APPDATA 'com.mimi.island.rust-trial'
    New-Item -ItemType Directory -Force $data | Out-Null
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + $(if ($mode -eq 'card') { 14000 } else { 600000 })
    Set-Content -Path "$data\focus.json" -Value "{`"end_at`":$end,`"len_min`":25,`"days`":[],`"best`":0}" -Encoding ASCII
}
Add-Type -Namespace W -Name U -MemberDefinition '[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr after, string c, string t); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'
$p = Start-Process $exe -PassThru -NoNewWindow -ArgumentList "--no-input --lang 1 --theme cocoa --no-sleep --quit-after $(if ($mode -in 'ok','card') { 120 } else { 45 }) --log-input `"$dir\log.txt`" --dump-png `"$dir`""
$null = $p.Handle
function Find-Window([string]$class) {
    $h = [IntPtr]::Zero
    do {
        $h = [W.U]::FindWindowEx([IntPtr]::Zero, $h, $class, [NullString]::Value)
        $owner = [uint32]0
        if ($h -ne [IntPtr]::Zero) { [void][W.U]::GetWindowThreadProcessId($h, [ref]$owner) }
    } while ($h -ne [IntPtr]::Zero -and $owner -ne $p.Id)
    $h
}
function Send-Tray([int]$n) { [void][W.U]::PostMessage((Find-Window 'MimiNativeDevBody'), 0x8007, [IntPtr]$n, [IntPtr]0) }
function Save-Picture([int]$n) { [void][W.U]::PostMessage((Find-Window 'MimiNativeDevBody'), 0x8004, [IntPtr]$n, [IntPtr]0); Start-Sleep -Milliseconds 500 }
function Send-Click([int]$x, [int]$y) {
    $h = Find-Window 'MimiNativeDevPanel'
    $l = [IntPtr](($y -shl 16) -bor $x)
    [void][W.U]::PostMessage($h, 0x200, [IntPtr]0, $l)
    [void][W.U]::PostMessage($h, 0x201, [IntPtr]1, $l)
    [void][W.U]::PostMessage($h, 0x202, [IntPtr]0, $l)
}
# The card mode needs the y of the card key; a fifth argument moves it (also used to prove that a failure is seen).
if (-not $cardY) { $cardY = 118 }
Start-Sleep 2
Send-Tray 6          # tray "Check for updates": nothing is offered yet, so it asks
Start-Sleep 2
Send-Tray 6          # now one is offered: the panel opens
Start-Sleep 2
Save-Picture 1
Check (-not (Test-Path "$dir\record.txt")) 'nothing is started before the tap'
# Keys: 28 px high at y 150, right-aligned at x 454 (update.slint); widths are for --lang 1.
Send-Click 418 164   # Install (the only key)
if ($mode -eq 'ok') {
    $gone = $p.WaitForExit(30000)
    Check ($gone -and $p.ExitCode -eq 0) 'the app quits by itself after the tap'
    Check (Test-Path "$dir\record.txt") 'the start of the installer was asked for'
} elseif ($mode -eq 'typed') {
    . "$PSScriptRoot\measure-lib.ps1" -Exe $exe
    Start-Sleep 1
    Send-Click 30 28      # Back to Home while the download runs
    Start-Sleep 1
    Send-Click 297 76     # Meeting on the More page
    Start-Sleep 1
    Send-Click 235 72     # the title field
    Start-Sleep -Milliseconds 300
    $panel = Find-Window 'MimiNativeDevPanel'
    foreach ($c in 'T','e','a') { [H]::TypeChar($panel, [int][char]$c.ToUpper(), 0, [char]$c) }
    Check (-not (Select-String -Path "$dir\log.txt" -SimpleMatch 'update-got' -Quiet)) 'the title is typed before the download ends'
    Start-Sleep 9
    Save-Picture 2        # the form with the title
    Check (Select-String -Path "$dir\log.txt" -SimpleMatch 'update-got' -Quiet) 'the download ended'
    Check (-not $p.HasExited) 'Mimi did not restart under the typed title'
    Check (-not (Test-Path "$dir\record.txt")) 'no installer is started'
} elseif ($mode -eq 'card') {
    Start-Sleep 2
    Send-Click 64 178    # an empty part of the panel closes Mimi: the cards must come when the round ends
    Start-Sleep 1
    Check (Select-String -Path "$dir\log.txt" -SimpleMatch 'close: empty click' -Quiet) 'Mimi is closed'
    Check (-not (Test-Path "$dir\record.txt")) 'a focus round holds the installer'
    Start-Sleep 9
    Save-Picture 2       # the card of the ended round is in front
    Send-Click 428 80    # its close key; the update card waits behind it
    Start-Sleep 1
    Save-Picture 3       # the update card
    Check (-not (Test-Path "$dir\record.txt")) 'the round is over: still nothing without a tap'
    Send-Click 75 $cardY # "Restart now" on the card
    $gone = $p.WaitForExit(30000)
    Check ($gone -and $p.ExitCode -eq 0) 'the app quits by itself after the tap on the card'
    Check (Test-Path "$dir\record.txt") 'the start of the installer was asked for'
} else {
    Start-Sleep 3
    Save-Picture 2
    if ($mode -eq 'bad') { Send-Click 406 164; Start-Sleep 1; Save-Picture 3 }   # Download
    if ($mode -eq 'focus') { Send-Click 322 164; Start-Sleep 2; Save-Picture 3 }  # "Restart now" while the round runs
    Check (Select-String -Path "$dir\log.txt" -SimpleMatch 'update-got' -Quiet) 'the tap landed: the download ran'
    Check (-not (Test-Path "$dir\record.txt")) 'no installer is started'
}
if (Test-Path "$dir\record.txt") {
    $r = Get-Content "$dir\record.txt"
    "record: $($r -join ' | ')"
    Check ([long]$r[2] -eq 3MB) 'the file asked for is the whole download'
    # The recorded installer was never started: remove it (only a folder of this test, in TEMP).
    $folder = Split-Path $r[0]
    if ($folder -like "$env:TEMP\Mimi-9.9.9-updater-*") { Remove-Item $folder -Recurse -Force; 'removed the test installer' }
}
# The focus and bad runs end by themselves (--quit-after): a normal exit must remove a checked installer.
if ($mode -in 'focus','bad','typed') { Check ($p.WaitForExit(45000) -and $p.ExitCode -eq 0) 'normal exit' }
# A normal exit (--quit-after) removes a checked installer; a killed app would leave it.
if (-not $p.WaitForExit(45000)) { Check $false 'the app ends by itself'; Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; $p.WaitForExit(5000) | Out-Null }
New-Item -ItemType File "$dir\stop" -Force | Out-Null
$s.WaitForExit(5000) | Out-Null
Check (-not (Get-Installers | Where-Object { $_ -notin $before })) 'this run left no test installer in TEMP'
Select-String -Path "$dir\log.txt" -Pattern 'update|test: open|event core|Quit|core flushed|not saved' | ForEach-Object { $_.Line } | Where-Object { $_ -notmatch 'weather|shelf|update-percent' } | Select-Object -First 30
"failed checks: $script:failed"
exit $script:failed
