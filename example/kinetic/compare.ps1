# Supply release binaries and their matching test harnesses under target/perf.
param([string[]]$Stages=@('previous','lean'),[int]$Pairs=5,[switch]$Desktop,[switch]$GpuOnly,[switch]$GpuMemory,[switch]$Studio,[switch]$SoftwareOnly)
$ErrorActionPreference='Stop'
if ($Pairs -lt 3 -or $Pairs%2 -eq 0) {throw 'Expected an odd number of measured rounds >= 3'}
$root=if($Studio){(Resolve-Path (Join-Path $PSScriptRoot '../motion-studio')).Path}else{$PSScriptRoot}
$dir=Join-Path $root 'target/perf'
if($SoftwareOnly -and ($GpuOnly -or $GpuMemory)){throw 'Conflicting benchmark modes'}
if($Studio -and ($GpuOnly -or $GpuMemory)){throw 'Direct3D benchmark modes apply only to Kinetic'}
$pattern=if($Studio){'tiles \+ card median=(\d+)us p95=(\d+)us(?: p99=(\d+)us)?'}else{'frame_us median=(\d+) p95=(\d+)(?: p99=(\d+))?'}
if($GpuMemory -and !$Desktop){throw '-GpuMemory requires -Desktop'}
$modes=@(foreach($stage in $Stages){
    if ($stage -notmatch '^\w+$'){throw 'Use simple stage names'}
    if(!$GpuOnly){$stage}
    if($Studio -or $SoftwareOnly){continue}
    if ($stage -ne 'base' -and $stage -ne 'cpu'){"$stage-d3d"}
    if(!$Desktop -and $stage -in 'lean','resident','input','buffers','trim','control','light','standard','deferred','css','engine','studio','labels','before','core','after','prior','next','baseline','limits','checked','candidate','runtime','lifecycle','recover','wrappers','runtimebase','finalrt','sdk','dxbase','dxdev','dxparts','dxstate','editbase','editing','styles','formbase','clips','forms'){"$stage-native"}
})
if($GpuMemory){$category=[Diagnostics.PerformanceCounterCategory]::new('GPU Process Memory');$null=$category.ReadCategory()}
$rows=foreach ($round in 0..$Pairs){
    for($i=0;$i -lt $modes.Count;$i++){
        # Keep a rotation for both halves of a forward/reverse pair. Rotating
        # on every reversal would launch the same build first with two modes.
        $shift=[math]::Floor($round/2)
        $mode=$modes[($shift+$(if($round%2){$modes.Count-1-$i}else{$i}))%$modes.Count]
        $resident=$mode.EndsWith('-native')
        $gpu=$resident -or $mode.EndsWith('-d3d')
        $stage=$mode -replace '-(d3d|native)$',''
        $exe=Get-Item (Join-Path $dir "$stage.exe")
        $file=if ($Desktop){$exe}else{Get-Item (Join-Path $dir "$stage-test.exe")}
        $info=[Diagnostics.ProcessStartInfo]::new($file.FullName)
        $info.WorkingDirectory=$root
        $info.RedirectStandardOutput=$true
        $info.RedirectStandardError=$true
        $info.UseShellExecute=$false
        if($Studio){
            $null=$info.EnvironmentVariables.Remove('SPRIG_SCROLL')
            $null=$info.EnvironmentVariables.Remove('SPRIG_TRACE_TURNS')
            $null=$info.EnvironmentVariables.Remove('SPRIG_SHOWCASE')
            if($stage -in 'showcase','demo'){$info.EnvironmentVariables['SPRIG_SHOWCASE']='1'}
        }
        $null=$info.EnvironmentVariables.Remove('KINETIC_D3D11')
        $null=$info.EnvironmentVariables.Remove('KINETIC_RESIDENT')
        if($resident){$info.EnvironmentVariables['KINETIC_RESIDENT']='1'}
        $asyncGpu=$gpu -and $Desktop -and $stage -notin 'gpu','motion','transition','slim'
        if($gpu -and !$asyncGpu){$info.EnvironmentVariables['KINETIC_D3D11']='1'}
        $info.Arguments=if ($asyncGpu){'--measure --gpu3d'}elseif ($Desktop){'--measure'}elseif($Studio){'stress --nocapture'}else{'frame_cost --nocapture'}
        if($asyncGpu -and $stage -in 'light','deferred'){$info.Arguments+=' --compact-memory'}
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $proc=[Diagnostics.Process]::Start($info)
        try {
            $err=$proc.StandardError.ReadToEndAsync()
            if($Desktop){
                $first=$proc.StandardOutput.ReadLineAsync()
                if(!$first.Wait(15000) -or !$first.Result){throw 'No first frame'}
                $timer.Stop()
                Start-Sleep -Milliseconds 700
                $proc.Refresh()
                $ws=$proc.WorkingSet64
                $private=$proc.PrivateMemorySize64
                $dedicated=$shared=0
                if($GpuMemory -and $gpu){
                    $stats=$category.ReadCategory()
                    $keys=$stats['Dedicated Usage'].Keys | Where-Object {$_ -like "pid_$($proc.Id)_*"}
                    if(!$keys){throw "Missing GPU counters for $mode"}
                    foreach($key in $keys){
                        $dedicated+=$stats['Dedicated Usage'][$key].RawValue
                        $shared+=$stats['Shared Usage'][$key].RawValue
                    }
                }
            }else{
                $output=$proc.StandardOutput.ReadToEnd()
            }
            if(!$proc.WaitForExit(15000) -or $proc.ExitCode -or $err.Result -match 'using CPU'){throw "Failed $mode $($err.Result)"}
            if ($Desktop){
                if($gpu -and $stage -in 'swap','paced','lean','resident','input','buffers','trim','control','light','standard','deferred','css','engine','studio','labels','before','core','after','prior','next','baseline','limits','checked','candidate','runtime','lifecycle','recover','wrappers','runtimebase','finalrt','sdk','dxbase','dxdev','dxparts','dxstate','editbase','editing','styles','formbase','clips','forms' -and ($err.Result -notmatch 'Native presentation: true' -or $err.Result -match 'Direct2D:')){throw "Presentation failed $mode $($err.Result)"}
                $gap=0
                if($asyncGpu -and $stage -in 'control','light','standard','deferred','css','engine','studio','labels','before','core','after','prior','next','baseline','limits','checked','candidate','runtime','lifecycle','recover','wrappers','runtimebase','finalrt','sdk','dxbase','dxdev','dxparts','dxstate','editbase','editing','styles','formbase','clips','forms'){
                    if($err.Result -match 'Working set request failed' -or $err.Result -notmatch 'Second GPU frame gap us: (\d+)'){throw $err.Result}
                    $gap=[int]$Matches[1]/1000
                }
                $worst=0
                if($asyncGpu -and $stage -in 'standard','deferred','css','engine','studio','labels','before','core','after','prior','next','baseline','limits','checked','candidate','runtime','lifecycle','recover','wrappers','runtimebase','finalrt','sdk','dxbase','dxdev','dxparts','dxstate','editbase','editing','styles','formbase','clips','forms'){
                    if($err.Result -notmatch 'Worst GPU frame gap us: (\d+)'){throw $err.Result}
                    $worst=[int]$Matches[1]/1000
                }
                $ready=0
                if($asyncGpu){
                    if($err.Result -notmatch 'GPU frame us: (\d+)'){throw 'No GPU frame'}
                    $ready=[int]$Matches[1]/1000
                }
                $frames=[regex]::Matches($err.Result,'Paint rate: (\d+) FPS')
                if(!$frames.Count){throw "No animation frames for $mode"}
                [pscustomobject]@{Mode=$mode;Round=$round;Bytes=$exe.Length;LaunchMs=$timer.Elapsed.TotalMilliseconds;RustMs=[int]$first.Result/1000;WorkingSet=$ws;PrivateBytes=$private;ReadyMs=$ready;NextMs=$gap;WorstMs=$worst;Dedicated=$dedicated;Shared=$shared;PaintHz=[int]$frames[-1].Groups[1].Value}
            }else{
                if($resident -and $err.Result -notmatch 'resident=true'){throw "No resident pass"}
                if ($output -notmatch $pattern){throw "Missing timings $mode"}
                [pscustomobject]@{Mode=$mode;Round=$round;Bytes=$exe.Length;MedianUs=[int]$Matches[1];P95Us=[int]$Matches[2];P99Us=$(if($Matches[3]){[int]$Matches[3]}else{$null})}
            }
        }finally{$proc.Dispose()}
    }
}
$label=if($GpuMemory){'gpu-memory'}elseif($Desktop){'desktop'}else{'frames'}
$rows | Export-Csv (Join-Path $dir "$label.csv")
foreach($mode in $modes){
    $values=$rows | Where-Object {$_.Mode -eq $mode -and $_.Round -gt 0}
    $summary=[ordered]@{Mode=$mode}
    foreach($key in $values[0].PSObject.Properties.Name | Where-Object {$_ -notin 'Mode','Round'}){
        $summary[$key]=($values | Sort-Object $key)[[int](($Pairs-1)/2)].$key
    }
    [pscustomobject]$summary
}
