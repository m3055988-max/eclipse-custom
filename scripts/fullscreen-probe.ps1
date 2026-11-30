<#
.SYNOPSIS
  Manual QA helper: shows a borderless window covering the primary monitor
  for a few seconds, so the fullscreen pause can be observed.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\fullscreen-probe.ps1 -Seconds 5
#>
param([int]$Seconds = 5)

Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'
$form.WindowState = 'Maximized'
$form.TopMost = $true
$form.BackColor = [System.Drawing.Color]::Black
$form.Text = 'Eclipse Custom fullscreen probe'

$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = $Seconds * 1000
$timer.Add_Tick({ $form.Close() })
$form.Add_Shown({ $form.Activate(); $timer.Start() })
[void]$form.ShowDialog()
