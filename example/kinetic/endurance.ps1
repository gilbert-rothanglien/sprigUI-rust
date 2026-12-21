# Sample only the processes launched by this script. Kinetic owns the window.
param([string[]]$Stages=@('standard','deferred'),[int]$Seconds=15)
$ErrorActionPreference='Stop'
if($Seconds -lt 12){throw 'Use at least 12 seconds'}
if(!('KineticRun' -as [type])){
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class KineticRun {
    [DllImport("user32")] static extern IntPtr SendMessageW(IntPtr h,uint id,IntPtr w,IntPtr l);
    [DllImport("user32")] static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h,out Rect rect);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
    [StructLayout(LayoutKind.Sequential)] public struct Rect {public int L,T,R,B;}
    [StructLayout(LayoutKind.Sequential)] struct Counters {
        public uint Size,Faults;
        public UIntPtr Peak,Resident,Paged,Pool,Nonpaged,Other,Pagefile,PeakFile;
    }
    [DllImport("kernel32")] static extern bool K32GetProcessMemoryInfo(IntPtr h,out Counters data,int size);
    public static uint Faults(IntPtr h){
        Counters c;
        if(!K32GetProcessMemoryInfo(h,out c,Marshal.SizeOf(typeof(Counters)))) throw new InvalidOperationException();
        return c.Faults;
    }
    public static void Click(IntPtr h,int x,int y){
        var dpi=GetDpiForWindow(h);
        var xy=(IntPtr)((int)(x*dpi/96) | ((int)(y*dpi/96)<<16));
        SendMessageW(h,513,(IntPtr)1,xy);
        SendMessageW(h,514,IntPtr.Zero,xy);
    }
    public static Rect Bounds(IntPtr h){
        Rect r;
        if(!GetWindowRect(h,out r))throw new InvalidOperationException();
        return r;
    }
    public static void Resize(IntPtr h,Rect r,int amount){
        if(!SetWindowPos(h,IntPtr.Zero,0,0,r.R-r.L+amount,r.B-r.T,22))throw new InvalidOperationException();
    }
}
"@
}
$dir=Join-Path $PSScriptRoot 'target/perf'
foreach($stage in $Stages){
    if($stage -notmatch '^\w+$'){throw 'Use simple stage names'}
    $info=[Diagnostics.ProcessStartInfo]::new((Get-Item (Join-Path $dir "$stage.exe")).FullName,'--gpu3d')
    $info.UseShellExecute=$false
    $info.RedirectStandardError=$true
    $null=$info.EnvironmentVariables.Remove('KINETIC_D3D11')
    if($Stage -in 'light','deferred'){$info.Arguments+=' --compact-memory'}
    $p=[Diagnostics.Process]::Start($info)
    try{
        $err=$p.StandardError.ReadToEndAsync()
        $watch=[Diagnostics.Stopwatch]::StartNew()
        $samples=foreach($tick in 1..($Seconds*4)){
            $wait=$tick*250-$watch.ElapsedMilliseconds
            if($wait -gt 0){Start-Sleep -Milliseconds $wait}
            $p.Refresh()
            if($p.HasExited){throw $err.Result}
            if($tick -eq 4){
                $hwnd=$p.MainWindowHandle
                $bounds=[KineticRun]::Bounds($hwnd)
            }
            switch($tick){
                8  {[KineticRun]::Click($hwnd,840,245)}
                12 {[KineticRun]::Click($hwnd,840,288)}
                16 {[KineticRun]::Click($hwnd,840,394)}
                20 {[KineticRun]::Click($hwnd,840,440)}
                24 {[KineticRun]::Resize($hwnd,$bounds,-630)}
                28 {[KineticRun]::Resize($hwnd,$bounds,0)}
                32 {[KineticRun]::Click($hwnd,670,585)}
            }
            [pscustomobject]@{Stage=$stage;Ms=$watch.ElapsedMilliseconds;WorkingSet=$p.WorkingSet64;Commit=$p.PrivateMemorySize64;Faults=[KineticRun]::Faults($p.Handle)}
        }
        $samples|Export-Csv (Join-Path $dir "$stage-endurance.csv")
        $samples | Where-Object {$_.Ms%1000 -lt 120}
    }finally{
        if(!$p.HasExited){$null=$p.CloseMainWindow();$null=$p.WaitForExit(5000)}
        $p.Dispose()
    }
    if($err.Result -match 'using CPU|Direct2D:|Working set request failed'){throw $err.Result}
}
