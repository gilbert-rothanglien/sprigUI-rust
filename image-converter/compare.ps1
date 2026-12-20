param([int]$Pairs=7,[string]$Document='', [string]$Report='startup')
$ErrorActionPreference='Stop'
if ($Pairs -lt 3 -or $Pairs%2 -eq 0 -or $Report -notmatch '^\w+$') { throw 'Use an odd count >=3 and a simple report name' }
$dir=Join-Path $PSScriptRoot 'target/compare'
$names='before','hwnd','after'
$rows=foreach ($i in 0..$Pairs) {
    # Rotate the first launch and reverse direction on alternate rounds.
    foreach ($j in 0..2) {
        $mode=$names[($i+$(if ($i%2) {2-$j} else {$j}))%3]
        $exe=if ($mode -eq 'before') {'before.exe'} else {'after.exe'}
        $file=Get-Item (Join-Path $dir $exe)
        $info=[Diagnostics.ProcessStartInfo]::new($file.FullName)
        $info.UseShellExecute=$false
        $info.RedirectStandardOutput=$true
        $info.Arguments='--measure'
        if ($mode -eq 'hwnd') {$info.Arguments+=' --hwnd'}
        if ($Document) {$info.Arguments+=' "'+(Resolve-Path -LiteralPath $Document).Path+'"'}
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $p=[Diagnostics.Process]::Start($info)
        try {
            $line=$p.StandardOutput.ReadLineAsync()
            if (!$line.Wait(15000) -or !$line.Result) {throw "Missing first frame from $mode"}
            $timer.Stop()
            Start-Sleep -Milliseconds 550
            $p.Refresh()
            $private=$p.PrivateMemorySize64
            $ws=$p.WorkingSet64
            if (!$p.WaitForExit(10000) -or $p.ExitCode) {throw "Unclean exit from $mode"}
            [pscustomobject]@{Run=$i;Mode=$mode;RustMs=[double]$line.Result/1000;LaunchMs=$timer.Elapsed.TotalMilliseconds;PrivateBytes=$private;WorkingSet=$ws;ExeBytes=$file.Length}
        } finally {$p.Dispose()}
    }
}
$rows|Export-Csv (Join-Path $dir "$Report.csv")
$bad=$false
foreach ($metric in 'RustMs','LaunchMs','PrivateBytes','WorkingSet','ExeBytes') {
    $v=foreach ($name in $names) {
        $samples=$rows|Where-Object {$_.Mode -eq $name -and $_.Run -gt 0}|Sort-Object $metric
        $samples[[int][Math]::Floor($Pairs/2)].$metric
    }
    $limit=if($metric.EndsWith('Ms')){1.10}elseif($metric -eq 'ExeBytes'){1.00}else{1.05}
    $bad=$bad -or $v[2] -gt $v[0]*$limit
    [pscustomobject]@{Metric=$metric;Before=$v[0];CompactHwnd=$v[1];CompactBitmap=$v[2]}
}
if($bad){throw 'Candidate exceeded a regression threshold'}
