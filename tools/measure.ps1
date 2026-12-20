param([int]$Pairs=5,[switch]$BaselineOnly,[switch]$CandidateOnly)
$ErrorActionPreference = 'Stop'
$folder = Join-Path $PSScriptRoot '../target/bench'
$exe = Join-Path $folder 'sample.exe'
function Measure-SprigBuild([string]$build,[int]$iteration) {
    Copy-Item -LiteralPath (Join-Path $folder "$build.exe") -Destination $exe -Force
    $info = [Diagnostics.ProcessStartInfo]::new($exe)
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.CreateNoWindow = $true
    $p = [Diagnostics.Process]::Start($info)
    $ready = $p.StandardOutput.ReadLineAsync()
    if (!$ready.Wait(30000) -or !$ready.Result) {throw 'No ready message'}
    Start-Sleep -Milliseconds 1800
    $web = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -Property ProcessId,ParentProcessId
    $ids = @($p.Id)
    do {
        $next = @($web | Where-Object {$_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids} | Select-Object -ExpandProperty ProcessId)
        $ids += $next
    } while ($next.Count)
    $group = Get-Process -Id $ids
    $total = ($group | Measure-Object PrivateMemorySize64 -Sum).Sum
    if (!$p.WaitForExit(10000) -or $p.ExitCode -ne 0) {throw 'Benchmark did not exit cleanly'}
    $p.Dispose()
    [pscustomobject]@{Build=$build;Run=$iteration;ReadyMs=[double]$ready.Result/1000;PrivateMiB=[Math]::Round($total/1MB,2);Processes=$ids.Count}
    Start-Sleep -Milliseconds 1000
}
for ($i=0; $i -le $Pairs; $i++) {
    $order = if ($BaselineOnly) {'baseline'} elseif ($CandidateOnly) {'candidate'} elseif ($i % 2) {'baseline','candidate'} else {'candidate','baseline'}
    foreach ($name in $order) { Measure-SprigBuild $name $i }
}
