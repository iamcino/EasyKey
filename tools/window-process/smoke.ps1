# Disposable Windows CI runner: exercise the real executable, not a fixture.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Output)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted'){throw 'This smoke test requires a disposable GitHub-hosted runner.'}
$exe=(Resolve-Path -LiteralPath $Exe).Path
if(Get-Process EasyKey -ErrorAction SilentlyContinue){throw 'Expected clean runner with no EasyKey process.'}
New-Item -ItemType Directory -Force -Path $Output|Out-Null
$out=(Resolve-Path -LiteralPath $Output).Path
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
public static class WindowSmoke {
 [StructLayout(LayoutKind.Sequential)] struct RECT {public int l,t,r,b;}
 delegate bool E(IntPtr h,IntPtr p);
 [DllImport("user32.dll")] static extern bool EnumWindows(E p,IntPtr l);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out RECT r);
 [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint m,IntPtr w,IntPtr l);
 public static IntPtr Settings(int p) {
  IntPtr result=IntPtr.Zero;
  EnumWindows((h,l)=>{uint owner;GetWindowThreadProcessId(h,out owner);RECT r;
   if(owner==(uint)p && IsWindowVisible(h)&&GetClientRect(h,out r)){
    uint dpi=GetDpiForWindow(h);if(dpi>0 && Math.Abs((r.r-r.l)*96.0/dpi-440)<2 && Math.Abs((r.b-r.t)*96.0/dpi-528)<2){result=h;return false;}
   }return true;},IntPtr.Zero);return result;
 }
}
"@
$rows=[System.Collections.Generic.List[object]]::new()
function Copies { @(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq $exe}) }
function Record($name,$shellPid) {
 $p=@(Copies)
 $records=@(foreach($proc in $p){
  $proc.Refresh()
  $modules=@($proc.Modules|Select-Object -ExpandProperty ModuleName)
  [pscustomobject]@{pid=$proc.Id;privateBytes=$proc.PrivateMemorySize64;d3d12=($modules -contains 'd3d12.dll');modules=$modules}
 })
 $rows.Add([pscustomobject]@{step=$name;time=(Get-Date -Format o);shellPid=$shellPid;processes=$records;totalPrivateBytes=($records|Measure-Object privateBytes -Sum).Sum})
 if($shellPid -and @($records|Where-Object {$_.pid -eq $shellPid -and $_.d3d12}).Count){throw "${name}: shell loaded d3d12.dll"}
}
function WaitChild($shellPid,[int]$seconds=30) {
 $deadline=(Get-Date).AddSeconds($seconds)
 do{
  $p=@(Copies|Where-Object Id -ne $shellPid)
  if($p.Count -eq 1){
   $window=[WindowSmoke]::Settings($p[0].Id)
   if($window -ne [IntPtr]::Zero){return [pscustomobject]@{pid=$p[0].Id;hwnd=$window}}
  }
  Start-Sleep -Milliseconds 100
 }while((Get-Date)-lt $deadline)
 throw 'No visible settings child'
}
function OpenSettings {
 $helper=Start-Process -FilePath $exe -ArgumentList '--settings' -PassThru -WindowStyle Hidden
 if(!$helper.WaitForExit(10000) -or $helper.ExitCode -ne 0){throw 'Second instance did not return normally'}
}
function HideSettings($child) {
 if(![WindowSmoke]::PostMessageW($child.hwnd,0x10,[IntPtr]::Zero,[IntPtr]::Zero)){throw 'Close message was not posted'}
 $deadline=(Get-Date).AddSeconds(5)
 do{Start-Sleep -Milliseconds 50}while([WindowSmoke]::Settings($child.pid) -ne [IntPtr]::Zero -and (Get-Date)-lt $deadline)
 if([WindowSmoke]::Settings($child.pid) -ne [IntPtr]::Zero){throw 'Child did not hide'}
}
$shell=$null
try {
 $manual=Start-Process -FilePath $exe -ArgumentList '--window' -PassThru -WindowStyle Hidden
 if(!$manual.WaitForExit(8000)){throw 'Standalone --window did not exit'}
 Record 'manual-window-exit' 0
 New-Item -Path HKCU:\Software\EasyKey2 -Force|Out-Null
 $config=@{schema_version=1;material='paper';season='none';color_mode='light';ui_language='vi';mode='v';default_mode='v';tray_icon=$true;only_two_modes=$false;auto_update=$false;start_with_windows=$false;onboarding_completed=$true;run_as_admin=$false;per_app_mode=$false}
 Set-ItemProperty HKCU:\Software\EasyKey2 -Name SettingsJson -Value ($config|ConvertTo-Json -Compress)
 $shell=Start-Process -FilePath $exe -ArgumentList '--tray' -PassThru -WindowStyle Hidden
 Start-Sleep -Seconds 5
 if(@(Copies).Count -ne 1){throw 'Expected only the shell before opening settings'}
 Record 'tray-only' $shell.Id
 OpenSettings
 $child=WaitChild $shell.Id
 Record 'settings-open' $shell.Id
 HideSettings $child
 Start-Sleep -Seconds 2
 OpenSettings
 $warm=WaitChild $shell.Id
 if($warm.pid -ne $child.pid){throw 'Child not retained inside 30 seconds'}
 Record 'warm-open-same-pid' $shell.Id
 HideSettings $warm
 Start-Sleep -Seconds 40
 if(@(Copies).Count -ne 1 -or (Copies)[0].Id -ne $shell.Id){throw 'Expected same shell, child gone after 40 seconds'}
 Record 'closed-40s' $shell.Id
 OpenSettings
 $second=WaitChild $shell.Id
 if($second.pid -eq $warm.pid){throw 'Expected a new child after timeout'}
 Record 'cold-reopen-different-pid' $shell.Id
 Stop-Process -Id $shell.Id -Force
 $deadline=(Get-Date).AddSeconds(2)
 do{Start-Sleep -Milliseconds 30}while(@(Copies).Count -and (Get-Date)-lt $deadline)
 if(@(Copies).Count){throw 'Job did not close child after shell terminated'}
 Record 'job-closed-child' 0
 'Stage-one smoke completed on CI; not physical GPU benchmark.' | Set-Content "$out/status.txt"
} catch {
 $_.Exception.Message | Set-Content "$out/error.txt"
 throw
} finally {
 $rows | ConvertTo-Json -Depth 6 | Set-Content "$out/processes.json"
 foreach($proc in Copies){Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue}
}
