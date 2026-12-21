# Profile only the Kinetic process launched here. Requires 64-bit PowerShell.
param([string]$Stage='standard',[int]$SampleMs=700,[switch]$Software,[switch]$Readback,[switch]$Sync)
$ErrorActionPreference='Stop'
if([IntPtr]::Size -ne 8 -or $Stage -notmatch '^\w+$'){throw 'Use 64-bit PowerShell and a simple stage name'}
if(!('KineticPages' -as [type])){
Add-Type -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class KineticPages {
    [DllImport("kernel32",SetLastError=true)]
    static extern bool K32QueryWorkingSet(IntPtr process, [Out] long[] entries, int bytes);
    [StructLayout(LayoutKind.Sequential)]
    struct Region {
        public long Base, Allocation;
        public int Protection, Partition;
        public long Size;
        public int State, Access, Type;
    }
    [DllImport("kernel32")]
    static extern IntPtr VirtualQueryEx(IntPtr process, long address, out Region info, int bytes);
    public class Row {
        public string Name;
        public long Bytes, Shareable, Private;
    }
    public static IEnumerable<Row> Sample(Process p) {
        long[] pages=new long[131073];
        if(!K32QueryWorkingSet(p.Handle,pages,pages.Length*8))
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        var modules=new Dictionary<long,string>();
        foreach(ProcessModule module in p.Modules) modules[module.BaseAddress.ToInt64()]=module.ModuleName;
        var rows=new Dictionary<string,Row>();
        Array.Sort(pages,1,(int)pages[0]);
        Region r=default(Region);
        for(int i=1;i<=pages[0];i++){
            long address=pages[i] & ~4095L;
            if(address>=r.Base+r.Size && VirtualQueryEx(p.Handle,address,out r,Marshal.SizeOf(typeof(Region)))==IntPtr.Zero)
                throw new InvalidOperationException("Cannot classify resident page");
            string name;
            if(!modules.TryGetValue(r.Allocation,out name))
                name=r.Type==0x20000?"[private regions]":r.Type==0x40000?"[mapped files]":"[other]";
            Row row;
            if(!rows.TryGetValue(name,out row)) rows[name]=row=new Row{Name=name};
            row.Bytes+=4096;
            if((pages[i]&256)!=0)row.Shareable+=4096;else row.Private+=4096;
        }
        return rows.Values;
    }
}
"@
}
$dir=Join-Path $PSScriptRoot 'target/perf'
$info=[Diagnostics.ProcessStartInfo]::new((Get-Item (Join-Path $dir "$Stage.exe")).FullName)
$info.UseShellExecute=$false
$info.RedirectStandardOutput=$true
$info.RedirectStandardError=$true
$info.Arguments='--measure'
$null=$info.EnvironmentVariables.Remove('KINETIC_D3D11')
if(!$Software){$info.Arguments+=' --gpu3d'}
if($Readback){$info.Arguments+=' --readback'}
if($Sync){$info.EnvironmentVariables['KINETIC_D3D11']='1'}
if($Stage -in 'light','deferred'){$info.Arguments+=' --compact-memory'}
$p=[Diagnostics.Process]::Start($info)
try{
    $err=$p.StandardError.ReadToEndAsync()
    if(!$p.StandardOutput.ReadLine()){throw 'No first frame'}
    Start-Sleep -Milliseconds $SampleMs
    $p.Refresh()
    $ws=$p.WorkingSet64
    $rows=[KineticPages]::Sample($p) | Sort-Object Bytes -Descending
    if(!$p.WaitForExit(10000) -or $p.ExitCode -or $err.Result -match 'using CPU|Direct2D:|Working set request failed'){throw $err.Result}
    if(!$Software -and !$Readback -and $err.Result -notmatch 'Native presentation: true'){throw 'Expected native presentation'}
    $mode=if($Software){'cpu'}elseif($Readback){'readback'}elseif($Sync){'sync'}else{'gpu'}
    $rows | Export-Csv (Join-Path $dir "$Stage-$mode-$SampleMs.csv")
    Write-Host "$Stage $mode WS=$ws private resident=$(($rows|Measure-Object Private -Sum).Sum)"
    $rows
}finally{$p.Dispose()}
