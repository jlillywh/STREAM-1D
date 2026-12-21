param([string]$prj, [string]$plan, [int]$timeout = 600)
$exe = "C:\Program Files (x86)\HEC\HEC-RAS\7.0.2\Ras.exe"
$t = Get-Date
$p = Start-Process -FilePath $exe -ArgumentList "-c `"$prj`" `"$plan`"" -PassThru -WindowStyle Hidden
$rc = 0
try {
  if (-not $p.WaitForExit($timeout * 1000)) {
    "TIMEOUT pid " + $p.Id
    $rc = 2
  } else {
    "exit " + $p.ExitCode + " after " + [int]((Get-Date) - $t).TotalSeconds + " s"
    $rc = $p.ExitCode
  }
} finally {
  # Always terminate this Ras.exe and any child RasSteady/RasPlotDriver it spawned so no idle
  # HEC-RAS windows or runaway solvers are left behind after the run completes or times out.
  try {
    Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id)" -ErrorAction SilentlyContinue | ForEach-Object {
      Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
    }
  } catch {}
  if (-not $p.HasExited) {
    Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
  }
}
exit $rc
