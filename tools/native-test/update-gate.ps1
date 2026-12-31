param($tree = "$PSScriptRoot\..\..", $out = '', $target = '', [string]$only = '')
# The full gate of mimi-native (fmt, clippy, tests x3, debug, release, testhooks). -only <cargo args> runs one cargo call.
(Get-Process -Id $PID).PriorityClass = 'BelowNormal'
# Defaults: the repository of this script, its target folder and target\gate-logs.
function Full($p) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) }
$tree = Full $tree
$target = if ($target) { Full $target } else { Join-Path $tree 'target' }
$out = if ($out) { Full $out } else { Join-Path $target 'gate-logs' }
$drive = (Split-Path -Qualifier $target).TrimEnd(':')
if ((Get-PSDrive $drive).Free -lt 15GB) { "STOP: less than 15 GB free on $drive"; exit 99 }
$env:CARGO_TARGET_DIR = $target; $env:CARGO_BUILD_JOBS = '2'
New-Item -ItemType Directory -Force $out | Out-Null
Set-Location $tree
$script:n = 0; $script:bad = 0
function Step($name, $exe, [string[]]$a) {
  $script:n++
  & $exe @a *> "$out\$($script:n)-$name.log"
  $code = $LASTEXITCODE
  if ($code -ne 0) { $script:bad++ }
  "$($script:n) $name exit=$code"
}
if ($only) { Step 'one' cargo ($only -split ' ') }
else {
  foreach ($p in 'mimi-app','mimi-shell','mimi-core') { Step "fmt-$p" cargo @('fmt','-p',$p,'--check') }
  Step 'fmt-panels' rustfmt (@('--check','--edition','2024') + (Get-ChildItem crates\app\src\panels\*.rs).FullName)
  Step 'clippy' cargo @('clippy','--workspace','--all-targets','--','-D','warnings')
  foreach ($i in 1..3) { Step "test$i" cargo @('test','--workspace','--no-fail-fast') }
  Step 'build-debug' cargo @('build','-p','mimi-app')
  Copy-Item "$target\debug\mimi-native.exe" "$out\debug.exe"
  Step 'build-release' cargo @('build','-p','mimi-app','--release')
  Copy-Item "$target\release\mimi-native.exe" "$out\release-normal.exe"
  Step 'build-testhooks' cargo @('build','-p','mimi-app','--release','--features','mimi-core/testhooks')
  Copy-Item "$target\release\mimi-native.exe" "$out\release-testhooks.exe"
}
"failed steps: $($script:bad)"
exit $script:bad
