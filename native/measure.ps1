param([string]$Binary='viewer',[int]$Pairs=3,[string]$Document='', [switch]$Compare, [ValidatePattern("^\w+$")][string]$Before="before", [ValidatePattern("^\w+$")][string]$After="after")
$ErrorActionPreference='Stop'
if (!$Compare) {$exe=(Get-Item (Join-Path $PSScriptRoot "target/release/$Binary.exe")).FullName}
foreach ($i in 0..$Pairs) {
  $order=if ($i%2) {'software','gpu'} else {'gpu','software'}
  if ($Compare) {
    $order=if ($i%2) {$Before,$After} else {$After,$Before}
  }
  foreach ($mode in $order) {
    if ($Compare) {$exe=(Get-Item (Join-Path $PSScriptRoot "target/compare/$mode.exe")).FullName}
    $info=[Diagnostics.ProcessStartInfo]::new($exe)
    $info.UseShellExecute=$false
    $info.RedirectStandardOutput=$true
    $info.Arguments='--measure'
    if (!$Compare -and $mode -eq 'gpu') {$info.Arguments+=' --gpu'}
    if ($Document) {$info.Arguments+=' "'+(Resolve-Path -LiteralPath $Document).Path+'"'}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $proc=[Diagnostics.Process]::Start($info)
    $line=$proc.StandardOutput.ReadLineAsync()
    if (!$line.Wait(10000) -or !$line.Result) {throw 'No frame reported'}
    $timer.Stop()
    Start-Sleep -Milliseconds 550
    $proc.Refresh()
    $private=$proc.PrivateMemorySize64
    $resident=$proc.WorkingSet64
    if (!$proc.WaitForExit(6000) -or $proc.ExitCode -ne 0) {throw 'Unclean exit'}
    $proc.Dispose()
    [pscustomobject]@{Run=$i;Mode=$mode;RustMs=[double]$line.Result/1000;LaunchMs=$timer.Elapsed.TotalMilliseconds;PrivateBytes=$private;WorkingSet=$resident}
  }
}


