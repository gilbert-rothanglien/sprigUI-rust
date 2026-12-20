param([int]$Pairs=7)
$ErrorActionPreference='Stop'
if ($Pairs -lt 3 -or $Pairs%2 -eq 0) { throw 'Use an odd count >=3' }
$dir=Join-Path $PSScriptRoot 'target/compare'
$previous=$env:SPRIG_FRAMES
try {
    $rows=foreach ($round in 0..$Pairs) {
        $modes=if ($round%2) { 'new','old' } else { 'old','new' }
        foreach ($mode in $modes) {
            $env:SPRIG_FRAMES=(New-Item -ItemType Directory -Force (Join-Path $dir "${mode}frames")).FullName
            $info=[Diagnostics.ProcessStartInfo]::new((Join-Path $dir "${mode}test.exe"))
            $info.UseShellExecute=$false
            $info.RedirectStandardOutput=$true
            $info.Arguments='format_frames --nocapture'
            $process=[Diagnostics.Process]::Start($info)
            try {
                $log=$process.StandardOutput.ReadToEnd()
                $process.WaitForExit()
                $result=$log -split "\r?\n" | Where-Object { $_ -match '^formats,' }
                if ($process.ExitCode -or !$result) { throw "Format test failed for $mode" }
            } finally { $process.Dispose() }
            $fields=$result.Split(',')
            [pscustomobject]@{Run=$round; Mode=$mode; ClickLayoutUs=[int]$fields[1]; TotalUs=[int]$fields[2]}
        }
        foreach ($index in 0..14) {
            $hashes=foreach ($mode in $modes) { (Get-FileHash (Join-Path $dir "${mode}frames/$index.bgra")).Hash }
            if ($hashes[0] -ne $hashes[1]) { throw "Frame $index differs in round $round" }
        }
    }
} finally { $env:SPRIG_FRAMES=$previous }
$rows | Export-Csv (Join-Path $dir 'formats.csv')
foreach ($mode in 'old','new') {
    $values=$rows | Where-Object {$_.Mode -eq $mode -and $_.Run -gt 0}
    $mid=[int](($Pairs-1)/2)
    [pscustomobject]@{
        Mode=$mode
        ClickLayoutUs=($values | Sort-Object ClickLayoutUs)[$mid].ClickLayoutUs
        TotalUs=($values | Sort-Object TotalUs)[$mid].TotalUs
    }
}
