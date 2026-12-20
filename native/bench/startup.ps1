param([int]$Pairs=7,[string]$Document="", [string]$Before="before", [string]$After="after")
$ErrorActionPreference='Stop'
if($Pairs -lt 3 -or $Pairs%2 -eq 0){throw 'Use an odd number of pairs >= 3'}
$rows=& "$PSScriptRoot/../measure.ps1" -Compare -Before $Before -After $After -Pairs $Pairs -Document $Document
$output=if ($Before -eq "before" -and $After -eq "after") {"startup"} else {"$Before-$After-startup"}
$rows | Export-Csv "$PSScriptRoot/../target/compare/$output.csv"
$bad=$false
foreach($metric in 'RustMs','LaunchMs','PrivateBytes','WorkingSet'){
    $values=foreach($name in $Before,$After){
        $samples=$rows | Where-Object {$_.Mode -eq $name -and $_.Run -gt 0} | Sort-Object $metric
        $samples[[int][Math]::Floor($Pairs/2)].$metric
    }
    $limit=if($metric.EndsWith('Ms')){1.10}else{1.05}
    $bad=$bad -or $values[1] -gt $values[0]*$limit
    [pscustomobject]@{Metric=$metric;Before=$values[0];After=$values[1]}
}
if($bad){throw 'Startup or memory regression'}

