<#
.SYNOPSIS
  Measures CPU and private memory of Eclipse Custom and all its child processes
  (including WebView2) over a time window.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\measure.ps1 -Seconds 60
#>
param(
  [string]$ProcessName = 'eclipse-custom',
  [int]$Seconds = 60
)

$ErrorActionPreference = 'Stop'

function Get-ProcessTree([int]$RootId) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = [System.Collections.Generic.List[int]]::new()
  $ids.Add($RootId)
  $i = 0
  while ($i -lt $ids.Count) {
    $parent = $ids[$i]
    foreach ($p in $all) {
      if ($p.ParentProcessId -eq $parent -and -not $ids.Contains([int]$p.ProcessId)) {
        $ids.Add([int]$p.ProcessId)
      }
    }
    $i++
  }
  return $ids
}

function Get-Sample([int[]]$Ids) {
  $cpu = [TimeSpan]::Zero
  $mem = 0L
  foreach ($id in $Ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) {
      $cpu += $p.TotalProcessorTime
      $mem += $p.PrivateMemorySize64
    }
  }
  [pscustomobject]@{ Cpu = $cpu; Mem = $mem; Time = [DateTime]::UtcNow }
}

$root = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $root) { throw "Process '$ProcessName' is not running." }

$cores = [Environment]::ProcessorCount
$cpuSamples = @()
$memSamples = @()
$prev = Get-Sample (Get-ProcessTree $root.Id)

for ($s = 0; $s -lt $Seconds; $s++) {
  Start-Sleep -Seconds 1
  $ids = Get-ProcessTree $root.Id
  $cur = Get-Sample $ids
  $elapsed = ($cur.Time - $prev.Time).TotalSeconds
  $cpuPct = (($cur.Cpu - $prev.Cpu).TotalSeconds / $elapsed / $cores) * 100
  # 0.0, not 0: with an int literal PowerShell picks Max(int, int) and truncates.
  $cpuSamples += [Math]::Max(0.0, $cpuPct)
  $memSamples += $cur.Mem / 1MB
  $prev = $cur
}

$cpuStats = $cpuSamples | Measure-Object -Average -Maximum
$memStats = $memSamples | Measure-Object -Average -Maximum
'Processes in tree: {0}' -f (Get-ProcessTree $root.Id).Count
'CPU %  avg {0:N2}  max {1:N2}  (all {2} logical cores = 100%)' -f $cpuStats.Average, $cpuStats.Maximum, $cores
'RAM MB avg {0:N1}  max {1:N1}  (private bytes)' -f $memStats.Average, $memStats.Maximum
