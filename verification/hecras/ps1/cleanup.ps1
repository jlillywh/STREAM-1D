# Stop ONLY Ras* processes started strictly after $sinceTicks (UTC .NET ticks).
param([long]$sinceTicks)
$names = @("Ras", "RasPlotDriver", "RasSteady", "RasSteady64", "RasUnsteady", "RasUnsteady64", "RasGeomPreprocess", "RasGeomPreprocess64")
Get-Process -Name $names -ErrorAction SilentlyContinue | ForEach-Object {
  try {
    if ($_.StartTime.ToUniversalTime().Ticks -gt $sinceTicks) {
      Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
      "stopped $($_.ProcessName) pid $($_.Id)"
    }
  } catch {}
}
