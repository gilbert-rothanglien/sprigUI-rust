param([string]$Prefix='windows',[switch]$InputOnly)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class Starter {
[DllImport("user32")] public static extern IntPtr GetDC(IntPtr h);
[DllImport("user32")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
[DllImport("user32")] public static extern IntPtr SendMessageW(IntPtr h, uint msg,IntPtr w,IntPtr l);
[DllImport("gdi32")] public static extern bool BitBlt(IntPtr d,int x,int y,int w,int h,IntPtr s,int a,int b,uint rop);
}
"@
function Save-StarterFrame($h,$path){
    $bitmap=[Drawing.Bitmap]::new(1040,700)
    $g=[Drawing.Graphics]::FromImage($bitmap)
    $source=[Starter]::GetDC($h)
    $dc=$g.GetHdc()
    $ok=[Starter]::BitBlt($dc,0,0,1040,700,$source,0,0,0xCC0020)
    $g.ReleaseHdc($dc)
    $null=[Starter]::ReleaseDC($h,$source)
    $g.Dispose()
    if(!$ok){throw 'capture failed'}
    $bitmap.Save($path)
    $xy=0
    for($y=680;$y -gt 100 -and !$xy;$y-=3){
        for($x=50;$x -lt 990;$x+=4){
            if(($bitmap.GetPixel($x,$y).ToArgb() -band 0xffffff) -eq 0x97ebc5 -and ($bitmap.GetPixel($x+20,$y).ToArgb() -band 0xffffff) -eq 0x97ebc5){
                $xy=(($y-10) -shl 16) -bor ($x+20)
                break
            }
        }
    }
    $bitmap.Dispose()
    return $xy
}
function Test-Editor($h) {
    function Measure-Color([int]$color) {
        $bitmap=[Drawing.Bitmap]::new(240,80)
        $graphics=[Drawing.Graphics]::FromImage($bitmap)
        $source=[Starter]::GetDC($h)
        $dc=$graphics.GetHdc()
        $null=[Starter]::BitBlt($dc,0,0,240,80,$source,270,160,0xCC0020)
        $graphics.ReleaseHdc($dc)
        $null=[Starter]::ReleaseDC($h,$source)
        $graphics.Dispose()
        $pixels=0
        for($y=0;$y -lt 80;$y+=3){
            for($x=0;$x -lt 240;$x++){
                if(($bitmap.GetPixel($x,$y).ToArgb() -band 0xffffff) -eq $color){$pixels++}
            }
        }
        $bitmap.Dispose()
        return $pixels
    }
    $xy=(205 -shl 16) -bor 315
    $null=[Starter]::SendMessageW($h,513,1,$xy)
    $null=[Starter]::SendMessageW($h,514,0,$xy)
    $samples=foreach($i in 1..13){
        Start-Sleep -Milliseconds 110
        Measure-Color 0x168bd6
    }
    if(($samples|Measure-Object -Maximum).Maximum -lt 1 -or $samples -notcontains 0){throw "caret failed $samples"}
    $null=[Starter]::SendMessageW($h,515,1,$xy)
    $null=[Starter]::SendMessageW($h,514,0,$xy)
    Start-Sleep -Milliseconds 200
    if((Measure-Color 0x86bdf6) -lt 35){throw "double click failed"}
    $null=[Starter]::SendMessageW($h,258,120,0)
    Start-Sleep -Milliseconds 200
    if((Measure-Color 0x86bdf6) -gt 0){throw "replacement failed"}
    $null=[Starter]::SendMessageW($h,513,1,($xy-16))
    $null=[Starter]::SendMessageW($h,512,1,($xy+125))
    $null=[Starter]::SendMessageW($h,514,0,($xy+125))
    Start-Sleep -Milliseconds 200
    if((Measure-Color 0x86bdf6) -lt 35){throw "drag failed"}
    "caret, double-click, replacement and drag passed"
}
$apps=if($InputOnly){"$Prefix-input"}else{"$Prefix-counter","$Prefix-scene"}
foreach($name in $apps){
    $p=[Diagnostics.Process]::Start("$PWD/target/debug/$name.exe")
    try{
        Start-Sleep -Milliseconds 1300
        $p.Refresh()
        $h=$p.MainWindowHandle
        if(!$h){throw "No $name window"}
        if($InputOnly){Test-Editor $h;continue}
        $xy=Save-StarterFrame $h "$PWD/target/$name.png"
        if(!$xy){throw 'Control not visible'}
        $null=[Starter]::SendMessageW($h,513,1,$xy)
        $null=[Starter]::SendMessageW($h,514,0,$xy)
        Start-Sleep -Milliseconds 300
        $null=Save-StarterFrame $h "$PWD/target/$name-after.png"
        if((Get-FileHash "target/$name.png").Hash -eq (Get-FileHash "target/$name-after.png").Hash){throw "$name click did not change pixels"}
        if($name.EndsWith("counter")){
            $null=[Starter]::SendMessageW($h,513,1,($xy+120))
            $null=[Starter]::SendMessageW($h,514,0,($xy+120))
            Start-Sleep -Milliseconds 350
            $null=Save-StarterFrame $h "$PWD/target/$name-reset.png"
            if((Get-FileHash "target/$name.png").Hash -ne (Get-FileHash "target/$name-reset.png").Hash){throw 'Reset failed'}
        }
        "$name click changed pixels"
    } finally{
        if(!$p.HasExited){$null=$p.CloseMainWindow();$null=$p.WaitForExit(5000)}
        $p.Dispose()
    }
}
