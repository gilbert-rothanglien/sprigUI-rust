# Desktop-only endurance checks. All window operations target child processes started here.
[CmdletBinding()]
param(
    [string[]]$Stages=@('baseline','candidate'),
    [ValidateRange(12,86400)][int]$Seconds=30,
    [ValidateRange(0,4096)][double]$PrivateGrowthMB=8,
    [switch]$SoftwareOnly,
    [switch]$GpuOnly,
    [switch]$MoveAcrossMonitors
)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
if($GpuOnly -and $SoftwareOnly){throw 'Choose one rendering mode'}
if(!('SprigDesktop' -as [type])){
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class SprigDesktop {
    [DllImport("user32")] public static extern int GetSystemMetrics(int n);
    [DllImport("user32")] public static extern uint GetGuiResources(IntPtr process,uint kind);
    [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32")] public static extern bool IsIconic(IntPtr h);
    [DllImport("user32")] public static extern bool ShowWindowAsync(IntPtr h,int cmd);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h,out Rect r);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [StructLayout(LayoutKind.Sequential)] public struct Rect {public int L,T,R,B;}
    public static Rect Bounds(IntPtr h){
        Rect r;
        if(!GetWindowRect(h,out r))throw new InvalidOperationException();
        return r;
    }
    public static void Size(IntPtr h,Rect r,int dx,int dy){
        // SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS
        if(!SetWindowPos(h,IntPtr.Zero,r.L,r.T,r.R-r.L+dx,r.B-r.T+dy,0x4014))
            throw new InvalidOperationException();
    }
}
"@
}
function Wait-SprigState($process,$handle,$minimized){
    $limit=[Diagnostics.Stopwatch]::StartNew()
    do{
        Start-Sleep -Milliseconds 50
        if($process.HasExited -or $limit.ElapsedMilliseconds -gt 5000){throw 'Window did not change state'}
    }until([SprigDesktop]::IsIconic($handle) -eq $minimized)
}
function Read-SprigSample($process,$handle,$step){
    $process.Refresh()
    if($process.HasExited){throw 'Window exited during sampling'}
    [pscustomobject]@{
        Step=$step
        Dpi=[SprigDesktop]::GetDpiForWindow($handle)
        WS=$process.WorkingSet64
        Private=$process.PrivateMemorySize64
        Handles=$process.HandleCount
        Gdi=[SprigDesktop]::GetGuiResources($process.Handle,0)
        User=[SprigDesktop]::GetGuiResources($process.Handle,1)
        CpuMs=$process.TotalProcessorTime.TotalMilliseconds
    }
}
function Invoke-SprigCycle($app,$stage,$gpu){
    $perf=Join-Path $root "example/$app/target/perf"
    $info=[Diagnostics.ProcessStartInfo]::new((Get-Item -LiteralPath "$perf/$stage.exe").FullName)
    if($gpu){$info.Arguments='--gpu3d'}
    $info.UseShellExecute=$false
    $info.RedirectStandardError=$true
    foreach($name in 'KINETIC_D3D11','KINETIC_RESIDENT','SPRIG_SHOWCASE','SPRIG_SCROLL'){
        $null=$info.EnvironmentVariables.Remove($name)
    }
    $p=[Diagnostics.Process]::Start($info)
    try{
        $err=$p.StandardError.ReadToEndAsync()
        $watch=[Diagnostics.Stopwatch]::StartNew()
        do{
            Start-Sleep -Milliseconds 100
            $p.Refresh()
            if($p.HasExited -or $watch.ElapsedMilliseconds -gt 10000){throw 'Missing window'}
            $h=$p.MainWindowHandle
        }while(!$h)
        Start-Sleep -Milliseconds 1500
        $original=[SprigDesktop]::Bounds($h)
        $samples=foreach($i in 0..($Seconds-1)){
            $rect=$original
            if($MoveAcrossMonitors -and $i%6 -eq 4){
                if([SprigDesktop]::GetSystemMetrics(80) -lt 2){throw 'A second monitor is required'}
                Add-Type -AssemblyName System.Windows.Forms
                $screen=[System.Windows.Forms.Screen]::AllScreens | Where-Object {
                    $_.DeviceName -ne [System.Windows.Forms.Screen]::FromHandle($h).DeviceName
                } | Select-Object -First 1
                $rect.R=$screen.WorkingArea.Left+($original.R-$original.L)
                $rect.B=$screen.WorkingArea.Top+($original.B-$original.T)
                $rect.L=$screen.WorkingArea.Left
                $rect.T=$screen.WorkingArea.Top
            }
            if($i%3 -eq 1 -and $i -ne $Seconds-1){[SprigDesktop]::Size($h,$rect,-440,-100)}
            else{[SprigDesktop]::Size($h,$rect,0,0)}
            Start-Sleep -Milliseconds 1000
            if($i%3 -eq 1 -and $i -ne $Seconds-1 -and !$MoveAcrossMonitors){
                $resized=[SprigDesktop]::Bounds($h)
                if($resized.R-$resized.L -ge $original.R-$original.L){throw 'Resize did not take effect'}
            }
            Read-SprigSample $p $h $i
        }
        $null=[SprigDesktop]::ShowWindowAsync($h,6)
        Wait-SprigState $p $h $true
        Start-Sleep -Milliseconds 250
        $idle=Read-SprigSample $p $h 'minimized'
        Start-Sleep -Milliseconds 2000
        $last=Read-SprigSample $p $h 'idle'
        $null=[SprigDesktop]::ShowWindowAsync($h,9)
        Wait-SprigState $p $h $false
        Start-Sleep -Milliseconds 1000
        $restored=Read-SprigSample $p $h 'restored'
        $p.Refresh()
        if(!$p.Responding -or $restored.CpuMs -le $last.CpuMs){throw 'Animation failed to resume'}
        $mode=if($gpu){'gpu'}else{'cpu'}
        ($samples+@($idle,$last,$restored)) | Export-Csv "$perf/$stage-$mode-lifecycle.csv"
        if(!$p.CloseMainWindow() -or !$p.WaitForExit(5000) -or $p.ExitCode -ne 0){throw 'Unclean shutdown'}
        if($err.Result -match 'using CPU|Direct2D:|failed|unavailable'){throw $err.Result}
        $first=$samples[2]
        $end=$samples[-1]
        $cpu=$last.CpuMs-$idle.CpuMs
        [pscustomobject]@{
            App=$app;Stage=$stage;Mode=$mode;Seconds=$Seconds
            Dpi=($samples.Dpi | Sort-Object -Unique) -join ','
            IdleCpuMs=$cpu
            DeltaHandles=$end.Handles-$first.Handles
            DeltaGdi=$end.Gdi-$first.Gdi
            DeltaUser=$end.User-$first.User
            DeltaPrivateMB=[math]::Round(($end.Private-$first.Private)/1e6,3)
            EndWSMB=[math]::Round($end.WS/1e6,2)
        }
        if($end.Private-$first.Private -gt $PrivateGrowthMB*1e6){
            throw 'Private memory growth exceeded the configured budget. Inspect lifecycle CSV.'
        }
        if($cpu -gt 100){throw 'Minimized CPU exceeded 100 ms over two seconds'}
        if($end.Gdi-$first.Gdi -gt 4 -or $end.User-$first.User -gt 4 -or $end.Handles-$first.Handles -gt 12){
            throw 'Possible handle leak. Inspect lifecycle CSV.'
        }
    }finally{
        if(!$p.HasExited){$null=$p.CloseMainWindow();$null=$p.WaitForExit(5000)}
        $p.Dispose()
    }
}
foreach($stage in $Stages){
    if($stage -notmatch '^\w+$'){throw 'Use simple stage names'}
    if(!$GpuOnly){
        Invoke-SprigCycle 'motion-studio' $stage $false
        Invoke-SprigCycle 'kinetic' $stage $false
    }
    if(!$SoftwareOnly){Invoke-SprigCycle 'kinetic' $stage $true}
}
