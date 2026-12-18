# Dump weir/bridge output at every bridge node of the listed reaches (updn 0 and 1 only).
param([string]$prj, [string]$river, [string]$reaches, [int]$nprof = 3)
. C:\Users\jason\AppData\Local\Temp\stream1d_hecras\rascom.ps1
$vars = @(2,3,9,94,95,96,97,98,99,100,102,106,107,113,114,116,132)
$ras = New-Object -ComObject RAS702.HECRASController
try {
  $ras.Project_Open($prj); $ras.Output_Initialize()
  $riv = $ras.Output_GetRiver($river)
  foreach ($reach in ($reaches -split ",")) {
    $rch = $ras.Output_GetReach($riv, $reach)
    $r = [RasCom]::Call($ras, "Output_GetNodes", @([int]$riv, [int]$rch, [int]0, [string[]]::new(0), [string[]]::new(0)))
    $rs = @($r[4] | ForEach-Object { $_ }); $ty = @($r[5] | ForEach-Object { $_ })
    "$reach count $($r[3]) types: " + (($r[5] | Select-Object -Unique) -join "|") + " rs: " + (($r[4] | Select-Object -First 5) -join "|")
    for ($i = 0; $i -lt $r[3]; $i++) {
      if (-not ([string]$ty[$i] -match "BR")) { continue }
      $n = $i + 1
      foreach ($u in 0,1) {
        foreach ($v in $vars) {
          $vals = @(); for ($p = 1; $p -le $nprof; $p++) { $vals += $ras.Output_NodeOutput($riv, $rch, $n, $u, $p, $v) }
          "$reach`t$($rs[$i])`tupdn$u`t$v`t" + ($vals -join "`t")
        }
      }
    }
  }
} catch { "ERR " + $_ } finally { $ras.QuitRas() | Out-Null; [System.Runtime.InteropServices.Marshal]::ReleaseComObject($ras) | Out-Null }
