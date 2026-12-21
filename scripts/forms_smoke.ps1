param([string]$Prefix="native",[switch]$ThroughCli)
$ErrorActionPreference="Stop"
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class FormProbe{
[DllImport("user32")] public static extern IntPtr GetDlgItem(IntPtr p,int i);
[DllImport("user32")] public static extern bool IsWindowEnabled(IntPtr h);
[DllImport("user32")] public static extern IntPtr SendMessageW(IntPtr h,uint msg,IntPtr w,IntPtr l);
[DllImport("user32")] public static extern bool PostMessageW(IntPtr h,uint msg,IntPtr w,IntPtr l);
[DllImport("user32",CharSet=CharSet.Unicode,ExactSpelling=true,EntryPoint="SendMessageW")] public static extern IntPtr SetField(IntPtr h,uint msg,IntPtr w,string text);
[DllImport("user32")] public static extern bool MoveWindow(IntPtr h,int x,int y,int w,int b,bool redraw);
[DllImport("user32")] public static extern bool GetWindowRect(IntPtr h,out System.Drawing.Rectangle r);
[DllImport("user32")] public static extern IntPtr GetDC(IntPtr h);
[DllImport("user32")] public static extern int ReleaseDC(IntPtr h,IntPtr dc);
[DllImport("gdi32")] public static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int a,int b,uint rop);
}
"@
function Save-FormFrame($name){
    $bitmap=[Drawing.Bitmap]::new(1040,700)
    $g=[Drawing.Graphics]::FromImage($bitmap)
    $dc=$g.GetHdc()
    $source=[FormProbe]::GetDC($h)
    $ok=[FormProbe]::BitBlt($dc,0,0,1040,700,$source,0,0,0xCC0020)
    $null=[FormProbe]::ReleaseDC($h,$source)
    $g.ReleaseHdc($dc)
    $g.Dispose()
    if(!$ok){throw "capture failed"}
    $bitmap.Save("$PWD/target/forms-$name.png")
    $bitmap.Dispose()
}
$exe="$PWD/target/debug/$Prefix-forms.exe"
if($ThroughCli){
    if(Get-Process -Name "$Prefix-forms" -ErrorAction SilentlyContinue){throw "Close the test app first"}
    $env:CARGO_TARGET_DIR="$PWD/target"
    $runner=Start-Process "$PWD/target/debug/sprig.exe" -ArgumentList "run","--locked","-q" -WorkingDirectory "$PWD/target/$Prefix-forms" -WindowStyle Hidden -PassThru
    for($attempt=0;$attempt -lt 180 -and !$runner.HasExited;$attempt++){
        Start-Sleep -Milliseconds 250
        $p=Get-Process -Name "$Prefix-forms" -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq [IO.Path]::GetFullPath($exe) }
        if($p){break}
    }
    if(!$p){throw "sprig run failed"}
}else{
    $p=[Diagnostics.Process]::Start($exe)
}
try{
    Start-Sleep -Milliseconds 1300
    $p.Refresh()
    $h=$p.MainWindowHandle
    if($h -eq [intptr]::Zero){throw "No form window"}
    $c=foreach($i in 1000..1007){
        $child=[FormProbe]::GetDlgItem($h,$i)
        if($child -eq [intptr]::Zero){throw "Missing control $i"}
        $child
    }
    if([FormProbe]::IsWindowEnabled($c[7])){throw "Disabled control active"}
    $null=[FormProbe]::PostMessageW($h,256,9,0)
    Start-Sleep -Milliseconds 200
    $null=[FormProbe]::SetField($c[0],12,0,"Updates")
    $null=[FormProbe]::SetField($c[1],12,0,"First line`r`nSecond line")
    if([FormProbe]::SendMessageW($c[0],14,0,[intptr]0) -ne 7){throw "Text edit failed"}
    $null=[FormProbe]::SendMessageW($c[2],0x14e,1,0)
    $null=[FormProbe]::SendMessageW($h,0x111,(65536+1002),$c[2])
    $null=[FormProbe]::SendMessageW($c[3],0xf5,0,0)
    $null=[FormProbe]::SendMessageW($c[4],0xf5,0,0)
    Start-Sleep -Milliseconds 300
    if([FormProbe]::SendMessageW($c[3],0xf0,0,0) -ne 1 -or [FormProbe]::SendMessageW($c[4],0xf0,0,0) -ne 1 -or [FormProbe]::SendMessageW($c[5],0xf0,0,0) -ne 0){throw "Checkbox or radio failed"}
    Save-FormFrame before
    $null=[FormProbe]::SendMessageW($c[6],0xf5,0,0)
    Start-Sleep -Milliseconds 300
    Save-FormFrame result
    if((Get-FileHash target/forms-before.png).Hash -eq (Get-FileHash target/forms-result.png).Hash){throw "Preview did not update"}
    # Skip disabled Publish, activate painted Add, then enter the new list.
    $null=[FormProbe]::PostMessageW($c[6],256,9,0)
    Start-Sleep -Milliseconds 200
    $null=[FormProbe]::PostMessageW($h,256,32,0)
    Start-Sleep -Milliseconds 400
    if([FormProbe]::GetDlgItem($h,1017) -eq [intptr]::Zero){throw "Mixed Tab or insert failed"}
    $null=[FormProbe]::PostMessageW($h,256,9,0)
    Start-Sleep -Milliseconds 300
    Save-FormFrame inserted
    $first=[FormProbe]::GetDlgItem($h,1009)
    if($first -eq [intptr]::Zero){throw "Missing first row"}
    $null=[FormProbe]::SetField($first,12,0,"Edited")
    $null=[FormProbe]::SendMessageW([FormProbe]::GetDlgItem($h,1010),0xf5,0,0)
    Start-Sleep -Milliseconds 400
    Save-FormFrame removed
    if([FormProbe]::GetDlgItem($h,1009) -eq $first){throw "Remove failed"}
    $null=[FormProbe]::PostMessageW($h,256,33,0)
    Start-Sleep -Milliseconds 200
    $null=[FormProbe]::MoveWindow($h,40,40,840,470,$true)
    Start-Sleep -Milliseconds 400
    $a=[Drawing.Rectangle]::Empty
    $b=[Drawing.Rectangle]::Empty
    $null=[FormProbe]::GetWindowRect($c[0],[ref]$a)
    $null=[FormProbe]::PostMessageW($h,256,34,0)
    Start-Sleep -Milliseconds 350
    $null=[FormProbe]::GetWindowRect($c[0],[ref]$b)
    if($b.Y -ge $a.Y){throw "Page Down did not move controls"}
    "Windows native form passed"
}finally{
    if(!$p.HasExited){$null=$p.CloseMainWindow();$null=$p.WaitForExit(4000)}
    $p.Dispose()
}
