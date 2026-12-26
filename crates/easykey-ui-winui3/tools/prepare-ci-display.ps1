# Disposable hosted runner only. Registry DPI is a request, not proof.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class CiDisplay {
 [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
 public struct DevMode {
 [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string device;
 public ushort spec, driver, size, extra; public uint fields;
 public int x,y; public uint orientation,fixedOutput;
 public short color,duplex,yResolution,ttOption,collate;
 [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string form;
 public ushort logPixels; public uint bits,width,height,flags,frequency,icmMethod,icmIntent,mediaType,ditherType,reserved1,reserved2,panningWidth,panningHeight;
 }
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettings(string device,int mode,ref DevMode dm);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsEx(string device,ref DevMode dm,IntPtr hwnd,uint flags,IntPtr param);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
 public static int Change(int width,int height) {
  var dm=new DevMode();dm.size=(ushort)Marshal.SizeOf(typeof(DevMode));
  if(!EnumDisplaySettings(null,-1,ref dm)) return -100;
  dm.width=(uint)width;dm.height=(uint)height;dm.fields=0x00180000;
  int rc=ChangeDisplaySettingsEx(null,ref dm,IntPtr.Zero,2,IntPtr.Zero); // CDS_TEST
  if(rc!=0)return rc;
  return ChangeDisplaySettingsEx(null,ref dm,IntPtr.Zero,0,IntPtr.Zero);
 }
}
"@
[void][CiDisplay]::SetThreadDpiAwarenessContext([IntPtr](-4))
foreach($size in @(@(1920,1080),@(1920,1200),@(2560,1440))){
  try {
    $rc=[CiDisplay]::Change($size[0],$size[1])
    Write-Host "ChangeDisplaySettingsEx $($size -join 'x'): $rc"
    Start-Sleep -Milliseconds 500
    $bounds=[Windows.Forms.Screen]::PrimaryScreen.Bounds
    if($bounds.Width -ge 1720 -and $bounds.Height -ge 1156){break}
  } catch {Write-Warning "Resolution attempt failed: $_"}
}
try {
 Set-ItemProperty 'HKCU:\Control Panel\Desktop' -Name LogPixels -Type DWord -Value 192
 Set-ItemProperty 'HKCU:\Control Panel\Desktop' -Name Win8DpiScaling -Type DWord -Value 1
 Set-ItemProperty 'HKCU:\Control Panel\Desktop' -Name Wallpaper -Value ''
 Set-ItemProperty 'HKCU:\Control Panel\Colors' -Name Background -Value '128 128 128'
 & rundll32.exe user32.dll,UpdatePerUserSystemParameters 1,True
 Write-Host "rundll32 exit: $LASTEXITCODE"
} catch {Write-Warning "Display preferences could not be applied: $_"}
Get-CimInstance Win32_VideoController | Format-List Name,DriverVersion,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate
Write-Host "Live primary bounds: $([Windows.Forms.Screen]::PrimaryScreen.Bounds); system DPI: $([CiDisplay]::GetDpiForSystem()). Actual window DPI is checked per capture."
# Diagnostic commands cannot poison this step's exit code.
exit 0
