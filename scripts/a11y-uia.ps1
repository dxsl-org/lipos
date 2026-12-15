# SPDX-License-Identifier: MIT OR Apache-2.0
# Screen-reader check on Windows: read and drive the `a11y` example over UI
# Automation (what Narrator and NVDA use), as scripts/a11y-atspi-probe.py
# does over AT-SPI on Linux. Checks the messages, the Markdown list items,
# the field's placeholder and the Send button, moves the focus to the field
# and clicks Send, then finds the draft as the last message.
# Usage: scripts/a11y-uia.ps1 [path\to\a11y.exe]. Exits 1 on the first
# failed check.
param([string]$Exe = 'target\debug\examples\a11y.exe')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$AE = [System.Windows.Automation.AutomationElement]
$Draft = 'hello from a screen reader'
$Title = 'Lipos: accessible chat'

function Check($ok, $what) {
    if ($ok) { "a11y-uia: ok: $what" } else { "a11y-uia: FAILED: $what"; Stop-Process $app -Force; exit 1 }
}

# Every element under $e, depth-first, as @(depth, control type, name, element).
function Walk($e, $depth = 0) {
    $c = $e.Current
    , @($depth, $c.ControlType.ProgrammaticName.Replace('ControlType.', ''), $c.Name, $e)
    $walker = [System.Windows.Automation.TreeWalker]::RawViewWalker
    $child = $walker.GetFirstChild($e)
    while ($child) {
        Walk $child ($depth + 1)
        $child = $walker.GetNextSibling($child)
    }
}

$app = Start-Process -FilePath $Exe -ArgumentList '--close-after', '20000', '--draft', "`"$Draft`"" -PassThru
$byName = New-Object System.Windows.Automation.PropertyCondition($AE::NameProperty, $Title)
$window = $null
for ($i = 0; $i -lt 60 -and -not $window; $i++) {
    Start-Sleep -Milliseconds 300
    $window = $AE::RootElement.FindFirst('Children', $byName)
}
Check ($null -ne $window) "window '$Title' found"
Start-Sleep -Milliseconds 1000

$nodes = @(Walk $window)
foreach ($n in $nodes) { "a11y-uia: " + ('  ' * $n[0]) + "$($n[1]) '$($n[2])'" }
$items = @($nodes | Where-Object { $_[1] -eq 'ListItem' -and $_[2] -eq '' })
Check ($items.Count -eq 3) 'three messages as list items'
Check (@($nodes | Where-Object { $_[2] -eq 'Haily: Hello! What can I do for you?' }).Count -eq 1) 'first message read'
Check (@($nodes | Where-Object { $_[1] -eq 'ListItem' -and $_[2] -eq 'two bugs were fixed' }).Count -eq 1) 'Markdown list item read'
$field = ($nodes | Where-Object { $_[1] -eq 'Edit' } | Select-Object -First 1)
Check ($null -ne $field) 'text field present'
$field = $field[3]
Check ($field.Current.HelpText -eq 'Message Haily') 'field placeholder (help text)'
$send = ($nodes | Where-Object { $_[1] -eq 'Button' -and $_[2] -eq 'Send' } | Select-Object -First 1)
Check ($null -ne $send) 'Send button present'
$send = $send[3]

$field.SetFocus()
Start-Sleep -Milliseconds 800
# Readers see focus only in the foreground window, which a session
# without a user may never give the app.
Add-Type 'using System; using System.Runtime.InteropServices; public static class Fg { [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); }'
if ([Fg]::GetForegroundWindow() -eq [IntPtr]$window.Current.NativeWindowHandle) {
    Check ($field.Current.HasKeyboardFocus) 'focus moved to the field'
} else {
    'a11y-uia: skipped: focus (the window is not in the foreground)'
}

$send.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 1500
$texts = @(Walk $window | Where-Object { $_[1] -eq 'Group' } | ForEach-Object { $_[2] })
Check ($texts.Count -gt 0 -and $texts[-1] -eq "You: $Draft") 'the draft became the last message'
Stop-Process $app -Force
exit 0
