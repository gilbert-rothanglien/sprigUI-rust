param([int]$Pairs=7)
$ErrorActionPreference='Stop'
if ($Pairs -lt 3 -or $Pairs%2 -eq 0) { throw 'Use an odd count >=3' }
$dir=Join-Path $PSScriptRoot 'target/compare'
$rows=foreach ($round in 0..$Pairs) {
    $order=if ($round%2) { 'new','old' } else { 'old','new' }
    foreach ($mode in $order) {
        $info=[Diagnostics.ProcessStartInfo]::new((Join-Path $dir "${mode}test.exe"))
        $info.UseShellExecute=$false
        $info.RedirectStandardOutput=$true
        $info.Arguments='slider_layout_equivalence --nocapture'
        $process=[Diagnostics.Process]::Start($info)
        try {
            $log=$process.StandardOutput.ReadToEnd()
            $process.WaitForExit()
            $results=@($log -split "\r?\n" | Where-Object { $_ -match '^slider,' })
            if ($process.ExitCode -or $results.Count -ne 3) { throw "Slider validation failed for $mode" }
            foreach ($line in $results) {
                $fields=$line.Split(',')
                [pscustomobject]@{Run=$round;Mode=$mode;Slider=$fields[1];ReferenceUs=[int]$fields[2];ClickPaintUs=[int]$fields[3]}
            }
        } finally { $process.Dispose() }
    }
}
$rows | Export-Csv (Join-Path $dir 'controls.csv')
foreach ($slider in 'quality','dpi','scale') {
    $medians=foreach ($mode in 'old','new') {
        $samples=$rows | Where-Object {$_.Mode -eq $mode -and $_.Run -gt 0 -and $_.Slider -eq $slider} | Sort-Object ClickPaintUs
        $samples[[int](($Pairs-1)/2)].ClickPaintUs
    }
    [pscustomobject]@{Slider=$slider;Before=$medians[0];After=$medians[1]}
}
