# Run on Windows with PowerShell 7. Build or reuse paired release artifacts.
[CmdletBinding()]
param(
    [string[]]$Stages=@('baseline','candidate'),
    [string]$BaselineRoot,
    [switch]$Reuse,
    [switch]$SoftwareOnly,
    [switch]$EnforceTiming,
    [int]$Pairs=5
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
if($Stages.Count -lt 2 -or ($Stages | Select-Object -Unique).Count -ne $Stages.Count){throw 'Supply distinct stages'}
foreach($name in $Stages){if($name -notmatch '^[a-zA-Z0-9_]+$'){throw 'Invalid stage name'}}
if(!$Reuse -and (!$BaselineRoot -or $Stages.Count -ne 2)){throw 'Supply -BaselineRoot or use -Reuse with saved binaries'}
if(!$Reuse){
    $BaselineRoot=(Resolve-Path -LiteralPath $BaselineRoot).Path
    if($BaselineRoot -eq $root){throw 'Use a separate baseline checkout'}
}
foreach($key in 'KINETIC_D3D11','KINETIC_RESIDENT','SPRIG_SCROLL','SPRIG_SHOWCASE','SPRIG_TRACE_TURNS'){
    if([Environment]::GetEnvironmentVariable($key)){throw "Unset $key for the reference scene"}
}
function Save-SprigStage($source,$dest,$app,$stage){
    Push-Location -LiteralPath (Join-Path $source "example/$app")
    try {
        cargo build --locked --release
        if($LASTEXITCODE){throw "Build failed for $app"}
        $items=cargo test --locked --release --no-run --message-format=json
        if($LASTEXITCODE){throw "Test build failed for $app"}
        $tests=@($items | ForEach-Object { $_ | ConvertFrom-Json } |
            Where-Object { $_.profile.test -and $_.executable -and $_.target.name -eq "sprig-$app" })
        if($tests.Count -ne 1){throw "Missing test binary for $app"}
        Copy-Item -LiteralPath "target/release/sprig-$app.exe" -Destination "$dest/$stage.exe"
        Copy-Item -LiteralPath $tests[0].executable -Destination "$dest/$stage-test.exe"
    } finally { Pop-Location }
}
$compare=Join-Path $root 'example/kinetic/compare.ps1'
$issues=@()
foreach($app in 'motion-studio','kinetic'){
    $studio=$app -eq 'motion-studio'
    $dir=Join-Path $root "example/$app"
    $perf=Join-Path $dir 'target/perf'
    New-Item -ItemType Directory -Force $perf | Out-Null
    if(!$Reuse){
        Save-SprigStage $BaselineRoot $perf $app $Stages[0]
        Save-SprigStage $root $perf $app $Stages[1]
    }
    $frame=if($studio){'target/studio.bgra'}else{'target/preview.bgra'}
    Push-Location -LiteralPath $dir
    try{
        foreach($stage in $Stages){
            # Reject stale captures even if a filter accidentally runs zero tests.
            if(Test-Path -LiteralPath $frame){Move-Item -LiteralPath $frame -Destination "$perf/previous-frame.bgra" -Force}
            & "$perf/$stage-test.exe" --test-threads=1 --quiet | Out-Host
            if($LASTEXITCODE -or (Get-Item -LiteralPath $frame).Length -ne 1040*700*4){throw "Invalid $app frame for $stage"}
            $hash=(Get-FileHash -LiteralPath $frame).Hash
            $size=(Get-Item -LiteralPath "$perf/$stage.exe").Length
            if($stage -eq $Stages[0]){$expected=$hash;$budget=$size}
            if($hash -ne $expected){$issues+="$app $stage pixel mismatch"}
            if($size -gt $budget){$issues+="$app $stage executable grew by $($size-$budget) bytes"}
            Write-Host "$app $stage $size bytes $hash"
        }
    }finally{Pop-Location}
    $rows=@(& $compare -Stages $Stages -Pairs $Pairs -Studio:$studio -SoftwareOnly:$SoftwareOnly)
    $rows | Format-Table | Out-Host
    foreach($row in $rows){
        $suffix=$row.Mode -replace '^[^-]+',''
        $base=$rows | Where-Object Mode -eq ($Stages[0]+$suffix)
        if(!$base){throw "No reference for $($row.Mode)"}
        # Older harnesses do not emit p99. Only compare when both have samples.
        $tailSlow=$base.P99Us -and $row.P99Us -and $row.P99Us -gt 1.15*$base.P99Us
        if($row.MedianUs -gt 1.05*$base.MedianUs -or $row.P95Us -gt 1.10*$base.P95Us -or $tailSlow){
            $message="$app $($row.Mode) exceeds the timing tolerance"
            if($EnforceTiming){$issues+=$message}else{Write-Warning $message}
        }
    }
}
if($issues.Count){throw ($issues -join [Environment]::NewLine)}
