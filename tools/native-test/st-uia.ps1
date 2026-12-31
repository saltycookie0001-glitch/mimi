param($exe, $appArgs)
if ($env:MIMI_SCRATCH -ne '1') { throw 'run this through hidden.ps1 (scratch APPDATA, fake music)' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
# -NoNewWindow: a debug exe is a console program; a new console would open a terminal window on the owner's screen.
$p = Start-Process $exe -ArgumentList $appArgs.Trim() -PassThru -NoNewWindow -RedirectStandardOutput "$env:TEMP\mimi-st-uia.txt"
Start-Sleep 2
$cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ProcessIdProperty, $p.Id)
$win = [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', $cond)
if (-not $win) { "no window"; $p.Kill(); exit 1 }
[void]$win.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition); Start-Sleep 1
$all = $win.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
"elements=$($all.Count)"
foreach ($e in $all) {
  $c = $e.Current; $type = $c.ControlType.ProgrammaticName -replace 'ControlType.',''
  $extra = ''; $o = $null
  if ($e.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$o)) { $extra += " toggle=$($o.Current.ToggleState)" }
  if ($e.TryGetCurrentPattern([Windows.Automation.RangeValuePattern]::Pattern, [ref]$o)) { $extra += " range=$($o.Current.Value)/$($o.Current.Maximum)" }
  if ($e.TryGetCurrentPattern([Windows.Automation.ValuePattern]::Pattern, [ref]$o)) { $extra += " value='$($o.Current.Value)'" }
  if ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$o)) { $extra += " invoke" }
  if ($type -ne 'Text') { "$type '$($c.Name)' focusable=$($c.IsKeyboardFocusable)$extra" } else { $texts++ }
}
"text elements=$texts"
if (-not $p.WaitForExit(30000)) { $p.Kill() }  # only the process that this script started
