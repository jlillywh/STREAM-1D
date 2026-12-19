param([string]$prj, [string]$plan, [int]$timeout = 600)
$exe = "C:\Program Files (x86)\HEC\HEC-RAS\7.0.2\Ras.exe"
$t = Get-Date
$p = Start-Process -FilePath $exe -ArgumentList "-c `"$prj`" `"$plan`"" -PassThru -WindowStyle Hidden
if (-not $p.WaitForExit($timeout * 1000)) { "TIMEOUT pid " + $p.Id; exit 2 }
"exit " + $p.ExitCode + " after " + [int]((Get-Date) - $t).TotalSeconds + " s"
