# Run from the extracted artifact in an interactive Windows 11 session.
# pwsh -File ./run-measure.ps1 -PresentMonExe C:\Tools\PresentMon.exe
# Add -PanelPrewarm to compare the optional preparation on the actual tray panel.
param([string]$PresentMonExe,[ValidateSet("Clean","Legacy")][string]$Scenario="Clean",[ValidateRange(1,5)][int]$Runs=5,[switch]$PanelPrewarm,[switch]$Recover)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/measure-settings.ps1"
if($Recover){Restore-BenchmarkSettings;return}
if($PanelPrewarm -and $Scenario -ne 'Clean'){throw 'Panel prewarm experiment requires the clean scenario.'}
$BaselineExe="$PSScriptRoot/baseline/EasyKey/2.1.1/EasyKey.exe"
$TrialExe="$PSScriptRoot/trial/EasyKey/2.1.1/EasyKey.exe"
$package=Get-Content "$PSScriptRoot/package.json" -Raw|ConvertFrom-Json
if($package.baselineVersion -ne '2.1.1' -or (Get-FileHash $BaselineExe).Hash -ne $package.baselineExeSha256 -or (Get-FileHash $TrialExe).Hash -ne $package.trialExeSha256){throw 'Package mismatch'}
$root=Join-Path $PSScriptRoot ('results-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory $root|Out-Null
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Drawing,System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text;
public static class GateNative {
 [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,uint msg,IntPtr w,IntPtr l);
 [StructLayout(LayoutKind.Sequential)] public struct RECT {public int left,top,right,bottom;}
 [StructLayout(LayoutKind.Sequential)] public struct POINT {public int x,y;}
 public delegate bool EnumProc(IntPtr hwnd,IntPtr param);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc,IntPtr param);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd,StringBuilder name,int max);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd,ref POINT point);
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd,out RECT rect);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
 public sealed class WindowInfo {
  public long Handle {get;set;} public uint Pid {get;set;} public string Class {get;set;}
  public bool Visible {get;set;} public bool Foreground {get;set;}
  public int ClientWidth {get;set;} public int ClientHeight {get;set;}
  public int X {get;set;} public int Y {get;set;} public uint Dpi {get;set;}
  public double WidthDip {get;set;} public double HeightDip {get;set;}
 }
 public static WindowInfo[] Windows(int pid) {
  var result = new List<WindowInfo>();
  var foreground=GetForegroundWindow();
  EnumWindows((h,p)=>{uint owner;GetWindowThreadProcessId(h,out owner);
   if(owner==(uint)pid) {
    RECT r; GetClientRect(h,out r);
    POINT pt=new POINT(); ClientToScreen(h,ref pt);
    var name=new StringBuilder(256); GetClassName(h,name,name.Capacity);
    uint dpi=GetDpiForWindow(h); int width=r.right-r.left, height=r.bottom-r.top;
    result.Add(new WindowInfo { Handle=h.ToInt64(),Pid=owner,Class=name.ToString(),
     Visible=IsWindowVisible(h),Foreground=h==foreground,ClientWidth=width,ClientHeight=height,
     X=pt.x,Y=pt.y,Dpi=dpi,WidthDip=dpi==0?0:width*96.0/dpi,HeightDip=dpi==0?0:height*96.0/dpi });
   }
   return true;},IntPtr.Zero);
  return result.ToArray();
 }
 public static IntPtr Main(int pid) {
  IntPtr result=IntPtr.Zero;
  EnumWindows((h,p)=>{uint owner;GetWindowThreadProcessId(h,out owner); RECT r;
   if(owner==pid && IsWindowVisible(h) && GetClientRect(h,out r)) {
    uint dpi=GetDpiForWindow(h);
    if(dpi>0 && Math.Abs((r.right-r.left)*96.0/dpi-440)<2 && Math.Abs((r.bottom-r.top)*96.0/dpi-528)<2) {result=h;return false;}
   } return true;},IntPtr.Zero);
  return result;
 }
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
 public static uint OwnerOf(IntPtr h){uint owner;GetWindowThreadProcessId(h,out owner);return owner;}
 public static uint OwnerAt(int x,int y){POINT p=new POINT{x=x,y=y};return OwnerOf(WindowFromPoint(p));}
 public static void Click(int x,int y) {SetCursorPos(x,y);mouse_event(2,0,0,0,UIntPtr.Zero);mouse_event(4,0,0,0,UIntPtr.Zero);}
}
"@
[void][GateNative]::SetThreadDpiAwarenessContext([IntPtr](-4))
$pm=(Resolve-Path $PresentMonExe).Path
$baseline=(Resolve-Path $BaselineExe).Path
$trial=(Resolve-Path $TrialExe).Path
$freq=[Diagnostics.Stopwatch]::Frequency
function Qpc { [Diagnostics.Stopwatch]::GetTimestamp() }
function Median($values) { $list=@($values|Sort-Object); if(!$list.Count){return $null}; if($list.Count%2){return $list[[int][Math]::Floor($list.Count/2)]}; return ($list[$list.Count/2-1]+$list[$list.Count/2])/2 }
function TrayElements {
 $explorer=@(Get-Process explorer -ErrorAction SilentlyContinue|Select-Object -ExpandProperty Id)
 $desktop=[System.Windows.Automation.AutomationElement]::RootElement
 $bars=$desktop.FindAll([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.Condition]::TrueCondition)
 foreach($bar in $bars){
  if($bar.Current.ProcessId -notin $explorer -or $bar.Current.ClassName -notin @('Shell_TrayWnd','Shell_SecondaryTrayWnd','NotifyIconOverflowWindow','TopLevelWindowForOverflowXamlIsland')){continue}
  foreach($e in $bar.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){
   $v=$e.Current
   if($v.IsOffscreen -or $v.ControlType -notin @([System.Windows.Automation.ControlType]::Button,[System.Windows.Automation.ControlType]::MenuItem)){continue}
   # The Windows input-method selector and app taskbar button are not the
   # application's actual NotifyItemIcon, even when their names say EasyKey.
   $isIcon=($v.AutomationId -eq 'NotifyItemIcon' -and $v.Name -match '^EasyKey(?:\s|$)')
   $isOverflow=($v.AutomationId -eq 'SystemTrayIcon' -and $v.Name -match '^(Show Hidden Icons|Hiển thị biểu tượng ẩn|Hiện biểu tượng ẩn)(?:\s|$)')
   if(!$isIcon -and !$isOverflow){continue}
   $r=$v.BoundingRectangle
   if($r.IsEmpty -or $r.Width -le 0 -or $r.Height -le 0){continue}
   [pscustomobject]@{name=$v.Name;automationId=$v.AutomationId;class=$v.ClassName;bar=$bar.Current.ClassName;kind=$(if($isIcon){'notification-icon'}else{'overflow-button'});x=[int]($r.X+$r.Width/2);y=[int]($r.Y+$r.Height/2)}
  }
 }
}
function FindTray {
 $explorer=@(Get-Process explorer|Select-Object -ExpandProperty Id)
 for($attempt=1;$attempt -le 4;$attempt++){
  $all=@(TrayElements)
  $matches=@($all|Where-Object kind -eq 'notification-icon')
  if($matches.Count -eq 1 -and [GateNative]::OwnerAt($matches[0].x,$matches[0].y) -in $explorer){return $matches[0]}
  if($matches.Count -gt 1){throw 'More than one actual EasyKey notification icon'}
  $buttons=@($all|Where-Object kind -eq 'overflow-button')
  if($buttons.Count -ne 1 -or [GateNative]::OwnerAt($buttons[0].x,$buttons[0].y) -notin $explorer){throw 'Cannot safely access overflow button'}
  # Reopen a stale/occluded overflow before the timed click. Requery each
  # time rather than reusing coordinates from an earlier observation.
  [GateNative]::Click($buttons[0].x,$buttons[0].y)
  Start-Sleep -Milliseconds 350
 }
 throw 'No visible unobscured actual EasyKey notification icon'
}
function EnsureForeground($h) {
 $deadline=(Get-Date).AddSeconds(3)
 do{
  if([GateNative]::GetForegroundWindow() -eq $h){return}
  Start-Sleep -Milliseconds 20
 }while((Get-Date) -lt $deadline)

 if([GateNative]::GetForegroundWindow() -ne $h){throw 'Main did not own the foreground.'}
}
function FindMenuItem([int]$targetPid) {
 $deadline=(Get-Date).AddSeconds(5)
 do{
  $top=[System.Windows.Automation.AutomationElement]::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.Condition]::TrueCondition)
  $items=@(foreach($win in $top){
   if($win.Current.ProcessId -ne $targetPid){continue}
   foreach($e in $win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){
    $v=$e.Current
    if(!$v.IsOffscreen -and $v.ControlType -eq [System.Windows.Automation.ControlType]::MenuItem -and $v.Name -in @('Mở EasyKey','Open EasyKey')){$e}
   }
  })
  if($items.Count -eq 1){
   $r=$items[0].Current.BoundingRectangle
   if(!$r.IsEmpty -and $r.Width -gt 0 -and $r.Height -gt 0){
    $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
    if([GateNative]::OwnerAt($x,$y) -eq [uint32]$targetPid){return [pscustomobject]@{name=$items[0].Current.Name;x=$x;y=$y;process=$targetPid}}
   }
  }
  Start-Sleep -Milliseconds 50
 }while((Get-Date)-lt $deadline)
 throw 'Expected one actual owned Open EasyKey native menu item'
}

function ClickClient($h,[double]$x,[double]$y,[switch]$Timed) {
 if([GateNative]::GetForegroundWindow() -ne $h){throw 'Wrong foreground window; refusing to click.'}
 $p=[GateNative+POINT]::new()
 if(![GateNative]::ClientToScreen($h,[ref]$p)){throw 'ClientToScreen failed'}
 $scale=[GateNative]::GetDpiForWindow($h)/96.0
 $screenX=[int]($p.x+$x*$scale);$screenY=[int]($p.y+$y*$scale)
 if([GateNative]::OwnerAt($screenX,$screenY) -ne [GateNative]::OwnerOf($h)){throw 'Client click occluded; refusing click.'}
 [void][GateNative]::SetCursorPos($screenX,$screenY)
 Start-Sleep -Milliseconds 80
 if([GateNative]::GetForegroundWindow() -ne $h -or [GateNative]::OwnerAt($screenX,$screenY) -ne [GateNative]::OwnerOf($h)){throw 'Client click occluded; refusing click.'}
 $clickAt=Qpc
 [GateNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 [GateNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 if($Timed){return $clickAt}
}
$traces=[System.Collections.Generic.List[object]]::new()
function BeginTrace($targetPid,$file,[int]$seconds) {
 $session='EasyKeyWindowTrial-'+[Guid]::NewGuid().ToString('N')
 $trace=Start-Process -FilePath $pm -ArgumentList @('--session_name',$session,'--process_name','EasyKey.exe','--output_file',"`"$file`"",'--qpc_time','--v1_metrics','--no_console_stats','--timed',"$seconds",'--terminate_after_timed') -RedirectStandardOutput "$file.stdout.txt" -RedirectStandardError "$file.stderr.txt" -PassThru -WindowStyle Hidden
 Add-Member -InputObject $trace -NotePropertyName EkSession -NotePropertyValue $session
 Add-Member -InputObject $trace -NotePropertyName EkFile -NotePropertyValue $file
 $traces.Add($trace)
 return $trace
}
function StopOwnTrace($trace){
 if($trace -and !$trace.HasExited){
  try{& $pm --session_name $trace.EkSession --terminate_existing_session *>&1 | Out-File "$($trace.EkFile).cleanup.txt"}catch{Write-Warning $_}
  if(!$trace.WaitForExit(5000)){Stop-Process -Id $trace.Id -ErrorAction SilentlyContinue;[void]$trace.WaitForExit(5000)}
 }
}
function EndTrace($trace,$file) {
 if(!$trace.WaitForExit(25000)){StopOwnTrace $trace;throw 'PresentMon timed out'}
 if($trace.ExitCode -ne 0 -or !(Test-Path $file)){
  # Session names are unique to this trace. Terminate only our failed session.
  try{& $pm --session_name $trace.EkSession --terminate_existing_session *>&1 | Out-File "$($trace.EkFile).cleanup.txt"}catch{}
  throw "PresentMon failed: $($trace.ExitCode); see recorder stdout/stderr"}
 $rows=@(Import-Csv $file)
 if(!$rows.Count -or !($rows[0].PSObject.Properties.Name -contains 'QPCTime')){throw 'PresentMon has no valid QPC frames'}
 return $rows
}
function FrameStats($rows,$clicks,$end) {
 # Keep raw dropped rows in the CSV, but only displayed presents contribute
 # to timing. Measure both multi-frame intervals within an input burst and
 # the first displayed present following each input. Static pages often have
 # exactly one displayed frame per input; that is not a slow 150-ms frame.
 $displayed=@($rows|Where-Object {$_.Dropped -eq '0' -and $_.MsUntilDisplayed -match '^\d+(\.\d+)?$'})
 $responses=@()
 for($i=0;$i -lt $clicks.Count;$i++){
  $start=[long]$clicks[$i]
  $stop=if($i+1 -lt $clicks.Count){[long]$clicks[$i+1]}else{[long]$end}
  $latencies=@($displayed|Where-Object {[long]$_.QPCTime -ge $start -and [long]$_.QPCTime -lt $stop}|ForEach-Object {1000.0*([long]$_.QPCTime-$start)/$freq+[double]$_.MsUntilDisplayed})
  $responses+=[pscustomobject]@{number=$i+1;clickQpc=$start;displayedPresents=$latencies.Count;firstPresentMs=$(if($latencies.Count){($latencies|Measure-Object -Minimum).Minimum}else{$null})}
 }
 $lat=@($responses|Where-Object {$null -ne $_.firstPresentMs}|ForEach-Object {$_.firstPresentMs})
 $times=@()
 foreach($chain in ($displayed|Group-Object SwapChainAddress)){
  $ordered=@($chain.Group|Sort-Object {[long]$_.QPCTime})
  $last=$null
  foreach($f in $ordered){
   $q=[long]$f.QPCTime
   $mark=@($clicks|Where-Object {$_ -le $q}|Select-Object -Last 1)
   if($mark.Count -and $last -ne $null -and $last -ge $mark[0] -and $q -le $end -and $f.MsBetweenDisplayChange -match '^\d+(\.\d+)?$'){
    $v=[double]$f.MsBetweenDisplayChange;if($v -gt 0){$times+=$v}
   }
   $last=$q
  }
 }
 $ordered=@($times|Sort-Object)
 $result=[ordered]@{status='no displayed intervals';count=$ordered.Count;inputs=$clicks.Count;inputsWithPresent=$lat.Count;singlePresentInputs=@($responses|Where-Object displayedPresents -eq 1).Count;firstPresentResponseMedianMs=(Median $lat);firstPresentResponseMaxMs=$(if($lat.Count){($lat|Measure-Object -Maximum).Maximum}else{$null});responses=$responses;medianMs=$null;slowest1pctMeanMs=$null;over34ms=$null}
 if($ordered.Count){
  $slow=@($ordered|Select-Object -Last ([math]::Max(1,[math]::Ceiling($ordered.Count*0.01))))
  $result.status='measured displayed intervals'
  $result.medianMs=Median $ordered
  $result.slowest1pctMeanMs=($slow|Measure-Object -Average).Average
  $result.over34ms=@($ordered|Where-Object {$_ -gt 34}).Count
 }
 [pscustomobject]$result
}
# Measure only the copies in this package; never log other process paths or titles.
function Copies($path) {
 @(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq $path -and $_.SessionId -eq (Get-Process -Id $PID).SessionId})
}
function VerifyScenario {
 $session=(Get-Process -Id $PID).SessionId
 $legacy=0;$other=0
 foreach($p in Get-Process|Where-Object SessionId -eq $session){
  $n=$p.ProcessName.ToLowerInvariant()
  if($n -in @('unikeynt','unikey','evkey','evkey32','evkey64','openkey','openkey64','gotiengviet','vietkey','vknt')){$other++}
  if($n -match '^easykey(?:$|[^a-z2])' -and $n -notlike 'easykey-setup*' -and $p.Path -notmatch $script:ShellPattern){$legacy++}
 }
 if($other -or ($Scenario -eq 'Clean' -and $legacy) -or ($Scenario -eq 'Legacy' -and !$legacy)){
  throw 'Keyboard scenario does not match. No other IME will be stopped automatically.'
 }
}
function Sample($path,$shellPid,$label){
 $processes=@(foreach($p in Copies $path){
  $p.Refresh()
  $modules=@($p.Modules|Select-Object -ExpandProperty ModuleName|Sort-Object -Unique)
  [pscustomobject]@{pid=$p.Id;role=$(if($p.Id -eq $shellPid){'shell'}else{'window'});privateBytes=$p.PrivateMemorySize64;cpuMs=$p.TotalProcessorTime.TotalMilliseconds;modules=$modules;d3d12=($modules -contains 'd3d12.dll')}
 })
 if(!@($processes|Where-Object pid -eq $shellPid).Count){throw 'Original shell lost'}
 [pscustomobject]@{label=$label;elapsedQpc=Qpc;processes=$processes;count=$processes.Count;totalPrivateMB=($processes|Measure-Object privateBytes -Sum).Sum/1MB;cpuMs=($processes|Measure-Object cpuMs -Sum).Sum;shellD3d12=(@($processes|Where-Object {$_.role -eq 'shell' -and $_.d3d12}).Count -gt 0)}
}
function SettingsHandle($path){
 foreach($p in Copies $path){
  $h=[GateNative]::Main($p.Id)
  if($h -ne [IntPtr]::Zero){return $h}
 }
 return [IntPtr]::Zero
}
function WaitMain($path){
 $deadline=(Get-Date).AddSeconds(15)
 do {
  $h=SettingsHandle $path
  if($h -ne [IntPtr]::Zero){return $h}
  Start-Sleep -Milliseconds 10
 }while((Get-Date)-lt $deadline)
 throw 'Settings did not appear'
}
function WaitHidden($path){
 $deadline=(Get-Date).AddSeconds(5)
 do{
  if((SettingsHandle $path) -eq [IntPtr]::Zero){return}
  Start-Sleep -Milliseconds 30
 }while((Get-Date)-lt $deadline)
 throw 'Settings did not close'
}
function OpenSettings($path,$shellPid,$kind,[switch]$Shortcut){
 $helper=$null
 if($Shortcut){
  # Same single-instance entry point the installed Start shortcut uses.
  $at=Qpc
  $helper=Start-Process -FilePath $path -ArgumentList '--settings' -PassThru
 }else{
  $tray=FindTray
  [void][GateNative]::SetCursorPos($tray.x,$tray.y)
  [GateNative]::mouse_event(8,0,0,0,[UIntPtr]::Zero)
  [GateNative]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  $menu=FindMenuItem $shellPid
  $at=Qpc
  [GateNative]::Click($menu.x,$menu.y)
 }
 $h=WaitMain $path
 $visible=Qpc
 EnsureForeground $h
 $foreground=Qpc
 if($helper -and (!$helper.WaitForExit(10000) -or $helper.ExitCode -ne 0)){throw 'Single-instance settings launch failed'}
 [pscustomobject]@{kind=$kind;method=$(if($Shortcut){'normal --settings entry'}else{'tray context menu'});pid=[GateNative]::OwnerOf($h);handle=$h.ToInt64();visibleMs=1000.0*($visible-$at)/$freq;foregroundMs=1000.0*($foreground-$at)/$freq}
}
function CloseSettings($path,$open){
 $h=[IntPtr]$open.handle
 ClickClient $h 417 15
 WaitHidden $path
}
function PanelVisible($shellPid){
 # The tray panel is not Settings. Confirm the actual Open EasyKey row.
 $wins=@([GateNative]::Windows($shellPid)|Where-Object {$_.Visible -and $_.ClientWidth -gt 100 -and $_.ClientHeight -gt 100})
 foreach($w in $wins){
  $e=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$w.Handle)
  foreach($row in $e.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){
   if(!$row.Current.IsOffscreen -and $row.Current.Name -in @('Mở EasyKey','Open EasyKey')){return [IntPtr]$w.Handle}
  }
 }
 return [IntPtr]::Zero
}
function TestPanel($path,$shellPid){
 $tray=FindTray
 [GateNative]::Click($tray.x,$tray.y)
 $deadline=(Get-Date).AddSeconds(5);$h=[IntPtr]::Zero
 do{
  $h=PanelVisible $shellPid
  if($h -ne [IntPtr]::Zero){break}
  Start-Sleep -Milliseconds 50
 }while((Get-Date)-lt $deadline)
 if($h -eq [IntPtr]::Zero){throw 'Actual tray panel not confirmed'}
 if([GateNative]::GetForegroundWindow() -ne $h){throw 'Tray panel does not own foreground'}
 [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
 $deadline=(Get-Date).AddSeconds(5)
 do {
  if((PanelVisible $shellPid) -eq [IntPtr]::Zero){break}
  Start-Sleep -Milliseconds 50
 }while((Get-Date)-lt $deadline)
 if((PanelVisible $shellPid) -ne [IntPtr]::Zero){throw 'Tray panel did not close'}
 Start-Sleep -Seconds 1
 Sample $path $shellPid 'panel-closed'
}
# Compare cold opening via the actual tray panel, allowing the same one
# second for the person to select Open EasyKey in both variants.
function OpenFromPanel($path,$shellPid){
 $tray=FindTray
 [GateNative]::Click($tray.x,$tray.y)
 $deadline=(Get-Date).AddSeconds(5);$h=[IntPtr]::Zero
 do{
  $h=PanelVisible $shellPid
  if($h -ne [IntPtr]::Zero){break}
  Start-Sleep -Milliseconds 50
 }while((Get-Date)-lt $deadline)
 if($h -eq [IntPtr]::Zero){throw 'Actual tray panel not confirmed'}
 Start-Sleep -Seconds 1
 if((SettingsHandle $path) -ne [IntPtr]::Zero){throw 'Prewarm created a visible settings window'}
 $before=Sample $path $shellPid 'panel-open-before-settings'
 $panel=[System.Windows.Automation.AutomationElement]::FromHandle($h)
 $matches=@($panel.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object {!$_.Current.IsOffscreen -and $_.Current.Name -in @('Mở EasyKey','Open EasyKey') -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button})
 if($matches.Count -ne 1){throw 'Expected one real Open EasyKey tray-panel button'}
 $r=$matches[0].Current.BoundingRectangle
 if($r.IsEmpty){throw 'Tray-panel Open EasyKey button has no bounds'}
 $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
 [void][GateNative]::SetCursorPos($x,$y)
 Start-Sleep -Milliseconds 80
 if([GateNative]::GetForegroundWindow() -ne $h -or [GateNative]::OwnerAt($x,$y) -ne [uint32]$shellPid){throw 'Tray-panel button not foreground or occluded'}
 $at=Qpc
 [GateNative]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 [GateNative]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 $settings=WaitMain $path
 $visible=Qpc
 EnsureForeground $settings
 $foreground=Qpc
 [pscustomobject]@{before=$before;open=[pscustomobject]@{kind='cold-panel';method='actual tray-panel button';pid=[GateNative]::OwnerOf($settings);handle=$settings.ToInt64();visibleMs=1000.0*($visible-$at)/$freq;foregroundMs=1000.0*($foreground-$at)/$freq}}
}
function MeasureFrames($open,$task,$file){
 $h=[IntPtr]$open.handle;$trace=BeginTrace $open.pid $file 15
 Start-Sleep -Seconds 1
 $clicks=@();$end=0
 try {
  foreach($i in 0..29){

   if($task -eq 'mode'){$clicks+=ClickClient $h $(if($i%2){263}else{366}) 88 -Timed}
   else{$clicks+=ClickClient $h $(if($i%2){24}else{200}) $(if($i%2){50}else{397}) -Timed}
   Start-Sleep -Milliseconds 210
   if($task -eq 'page'){
    $rootElement=[System.Windows.Automation.AutomationElement]::FromHandle($h)
    $back=@($rootElement.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|Where-Object {!$_.Current.IsOffscreen -and $_.Current.Name -in @('Quay lại','Back')})
    if(($i%2 -eq 0 -and !$back.Count) -or ($i%2 -eq 1 -and $back.Count)){throw 'Actual page transition not verified'}
   }
   if($task -eq 'mode'){
    $current=(Get-ItemProperty $script:SettingsPath -Name SettingsJson).SettingsJson|ConvertFrom-Json
    if($current.mode -ne $(if($i%2){'v'}else{'e'})){throw 'Mode did not persist from actual click'}
   }
  }
  $end=Qpc
  $clicks|Set-Content "$file.qpc.txt"
  # Name capture is restricted to EasyKey on this clean scenario; attribute
  # the recorded presents to the exact settings-window PID.
  try {
   $rows=@(EndTrace $trace $file|Where-Object {[int]$_.ProcessID -eq [int]$open.pid})
   if(!$rows.Count){throw 'No PID-matched frame rows'}
   FrameStats $rows $clicks $end
  } catch {
   [pscustomobject]@{status='frame capture unavailable';count=0;inputs=$clicks.Count;inputsWithPresent=0;slowest1pctMeanMs=$null;errorLine=$_.InvocationInfo.ScriptLineNumber}
  }
 }finally{StopOwnTrace $trace}
}
# A dedicated local form receives only synthetic characters. Stop immediately
# if another window obtains focus, rather than type into someone else's app.
$fixtureScript=Join-Path $root 'synthetic-fixture.ps1'
@'
Add-Type -AssemblyName System.Windows.Forms
$f=[Windows.Forms.Form]::new();$f.Text='EasyKey synthetic typing fixture';$f.Width=480;$f.Height=240
$t=[Windows.Forms.TextBox]::new();$t.Multiline=$true;$t.Dock='Fill';$f.Controls.Add($t)
$f.Add_Shown({$t.Focus()})
[void]$f.ShowDialog()
'@|Set-Content $fixtureScript
function StartFixture {
 $p=Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList '-NoProfile','-STA','-File',"`"$fixtureScript`"" -PassThru
 $until=(Get-Date).AddSeconds(10)
 do{
  $p.Refresh()
  if($p.MainWindowHandle -ne [IntPtr]::Zero){return $p}
  Start-Sleep -Milliseconds 50
 }while((Get-Date)-lt $until)
 if(!$p.HasExited){Stop-Process -Id $p.Id}
 throw 'Synthetic fixture did not open'
}
function TypeFortySeconds($fixture,$path,$shellPid,$closedAt){
 $h=$fixture.MainWindowHandle
 [void][GateNative]::SetForegroundWindow($h)
 EnsureForeground $h
 $count=0
 # 40s from close, not 40s after stopping input.
 while(((Qpc)-$closedAt)/$freq -lt 40){
  if([GateNative]::GetForegroundWindow() -ne $h){throw 'Fixture lost focus; typing stopped'}
  [System.Windows.Forms.SendKeys]::SendWait('tieengs vieetj ')
  $count++
  Start-Sleep -Milliseconds 180
 }
 if(!$count){throw 'No synthetic typing occurred'}
 $sample=Sample $path $shellPid 'closed-40s-typing'
 [pscustomobject]@{syntheticBursts=$count;elapsedSeconds=((Qpc)-$closedAt)/$freq;memory=$sample}
}
function StartTray($path,$initial){
 VerifyScenario
 Set-ItemProperty -Path $script:SettingsPath -Name SettingsJson -Value $initial
 $previousPrewarm=$env:EASYKEY_TRIAL_PREWARM
 try{
  if($PanelPrewarm -and $path -eq $trial){$env:EASYKEY_TRIAL_PREWARM='1'}
  else{Remove-Item Env:EASYKEY_TRIAL_PREWARM -ErrorAction SilentlyContinue}
  $p=Start-Process -FilePath $path -ArgumentList '--tray' -PassThru
 }finally{
  if($null -eq $previousPrewarm){Remove-Item Env:EASYKEY_TRIAL_PREWARM -ErrorAction SilentlyContinue}
  else{$env:EASYKEY_TRIAL_PREWARM=$previousPrewarm}
 }
 Start-Sleep -Seconds 5
 if(@(Copies $path).Count -ne 1 -or (SettingsHandle $path) -ne [IntPtr]::Zero){throw 'Expected one tray-only shell'}
 return $p
}
$gpu=@(Get-CimInstance Win32_VideoController|Select-Object Name,CurrentRefreshRate,CurrentHorizontalResolution,CurrentVerticalResolution,DriverVersion)
[pscustomobject]@{gpu=$gpu;scenario=$Scenario;panelPrewarm=[bool]$PanelPrewarm;runs=$Runs;package=$package}|ConvertTo-Json -Depth 5|Set-Content "$root/environment.json"
$results=[System.Collections.Generic.List[object]]::new()
$fixture=$null;$ownedRecovery=$false
try {
 VerifyScenario
 if(Test-Path -LiteralPath $script:RecoveryDir){throw 'Recovery already exists; run -Recover before testing.'}
 $ownedRecovery=$true
 $initial=Start-BenchmarkSettings @($baseline,$trial)
 foreach($run in 1..$Runs){
  $variants=if($run%2){@('baseline','trial')}else{@('trial','baseline')}
  foreach($variant in $variants){
   $path=if($variant -eq 'baseline'){$baseline}else{$trial}
   $prefix="$root/$run-$variant"
   $entry=[ordered]@{run=$run;variant=$variant;scenario=$Scenario;completed=$false;memory=@();opens=@();mode=$null;page=$null;typing=$null;idleCpuMs20s=$null;error=$null}
   try{
    $p=StartTray $path $initial
    if($PanelPrewarm){
     $entry.memory+=Sample $path $p.Id 'tray'
     $entry.memory+=TestPanel $path $p.Id
     if($variant -eq 'trial' -and $entry.memory[-1].count -ne 1){throw 'Unused prewarm did not exit on panel close'}
     Stop-TestCopies @($path)
     $p=StartTray $path $initial
     $prep=OpenFromPanel $path $p.Id
     $entry.memory+=$prep.before
     $entry.opens+=$prep.open
     $entry.memory+=Sample $path $p.Id 'open'
     if($variant -eq 'trial' -and ($prep.before.count -ne 2 -or $prep.open.pid -eq $p.Id -or $prep.open.pid -notin @($prep.before.processes|Where-Object role -eq 'window'|Select-Object -ExpandProperty pid))){
      throw 'Prewarm did not hand the prepared child to the actual panel click'
     }
     CloseSettings $path $prep.open
     $entry.completed=$true
     continue
    }
    if($Scenario -eq 'Clean'){
    $before=Sample $path $p.Id 'tray'
    $entry.memory+=$before
    Start-Sleep -Seconds 20
    $after=Sample $path $p.Id 'tray-20s';$entry.memory+=$after
    $entry.idleCpuMs20s=$after.cpuMs-$before.cpuMs
    $entry.memory+=TestPanel $path $p.Id
    # A fresh shell ensures the post-close test never opened the tray panel.
    Stop-TestCopies @($path)
    $p=StartTray $path $initial
    }
    $fixture=StartFixture
    $cold=OpenSettings $path $p.Id 'cold' -Shortcut
    $entry.opens+=$cold
    $entry.memory+=Sample $path $p.Id 'open'
    CloseSettings $path $cold
    Start-Sleep -Seconds 2
    $warm=OpenSettings $path $p.Id 'warm' -Shortcut
    $entry.opens+=$warm
    if($Scenario -eq 'Clean'){
     $entry.mode=MeasureFrames $warm 'mode' "$prefix-mode.csv"
     $entry.page=MeasureFrames $warm 'page' "$prefix-page.csv"
    }
    CloseSettings $path $warm
    $closedAt=Qpc
    $entry.typing=TypeFortySeconds $fixture $path $p.Id $closedAt
    $entry.memory+=$entry.typing.memory
    if(!$fixture.HasExited){Stop-Process -Id $fixture.Id}
    $fixture=$null
    $again=OpenSettings $path $p.Id 'reopen-after-timeout' -Shortcut
    $entry.opens+=$again
    $entry.memory+=Sample $path $p.Id 'reopen'
    CloseSettings $path $again
    if($variant -eq 'trial' -and ($cold.pid -ne $warm.pid -or $warm.pid -eq $again.pid -or $entry.typing.memory.count -ne 1)){throw 'Warm/cold lifecycle mismatch'}
    $entry.frameGateStatus=if($Scenario -eq 'Clean' -and $entry.mode.count -and $entry.page.count){'measured'}else{'not measured'}
    $entry.completed=$true
   }catch{
    # Keep exception types only; raw private foreground names or text are not recorded.
    $entry.error=$_.Exception.GetType().Name; $entry.errorLine=$_.InvocationInfo.ScriptLineNumber; $entry.errorCode=if($_.Exception.Message -match '^(No visible unobscured actual EasyKey notification icon|Cannot safely access overflow button|More than one actual EasyKey notification icon|Actual tray panel not confirmed|Tray panel does not own foreground|Tray panel did not close|Synthetic fixture did not open|Settings did not appear|Main did not own the foreground.|Single-instance settings launch failed|Client click occluded; refusing click.|Mode did not persist from actual click|Actual page transition not verified|Settings did not close|Fixture lost focus; typing stopped|No valid displayed-frame intervals for one or more exercises|Warm/cold lifecycle mismatch)$'){$_.Exception.Message}else{'unclassified'}
    Write-Warning "$run $variant : $($_.Exception.GetType().Name)"
   }finally{
    if($fixture -and !$fixture.HasExited){Stop-Process -Id $fixture.Id}
    $fixture=$null
    foreach($trace in $traces){StopOwnTrace $trace}
    Stop-TestCopies @($path)
    [pscustomobject]$entry|ConvertTo-Json -Depth 9|Set-Content "$prefix.json"
    $results.Add([pscustomobject]$entry)
   }
  }
 }
 $results|ConvertTo-Json -Depth 9|Set-Content "$root/raw.json"
 $pairs=@(foreach($run in 1..$Runs){
  $b=$results|Where-Object {$_.run -eq $run -and $_.variant -eq 'baseline'}
  $t=$results|Where-Object {$_.run -eq $run -and $_.variant -eq 'trial'}
  if(!$b.completed -or !$t.completed){[pscustomobject]@{run=$run;status='incomplete'};continue}
  $bm=@{};$tm=@{}
  $b.memory|ForEach-Object {$bm[$_.label]=$_};$t.memory|ForEach-Object {$tm[$_.label]=$_}
  if($PanelPrewarm){
   [pscustomobject]@{run=$run;status='measured';baselinePanelClosedMB=$bm['panel-closed'].totalPrivateMB;panelClosedMB=$tm['panel-closed'].totalPrivateMB;panelClosedCount=$tm['panel-closed'].count;panelShellD3d12=$tm['panel-closed'].shellD3d12;baselinePanelOpenMB=$bm['panel-open-before-settings'].totalPrivateMB;panelOpenMB=$tm['panel-open-before-settings'].totalPrivateMB;panelOpenCount=$tm['panel-open-before-settings'].count;baselineColdMs=$b.opens[0].visibleMs;trialColdMs=$t.opens[0].visibleMs;coldDeltaMs=$t.opens[0].visibleMs-$b.opens[0].visibleMs;openMBDelta=$tm.open.totalPrivateMB-$bm.open.totalPrivateMB}
   continue
  }
  if($Scenario -eq 'Legacy'){[pscustomobject]@{run=$run;status='measured';baselineClosedMB=$bm['closed-40s-typing'].totalPrivateMB;closedMB=$tm['closed-40s-typing'].totalPrivateMB;closedCount=$tm['closed-40s-typing'].count;closedShellD3d12=$tm['closed-40s-typing'].shellD3d12};continue}
  [pscustomobject]@{run=$run;status='measured';trayMBDelta=$tm.tray.totalPrivateMB-$bm.tray.totalPrivateMB;panelMB=$tm['panel-closed'].totalPrivateMB;panelShellD3d12=$tm['panel-closed'].shellD3d12;closedMB=$tm['closed-40s-typing'].totalPrivateMB;closedCount=$tm['closed-40s-typing'].count;closedShellD3d12=$tm['closed-40s-typing'].shellD3d12;openMBDelta=$tm.open.totalPrivateMB-$bm.open.totalPrivateMB;openShellD3d12=$tm.open.shellD3d12;coldDeltaMs=$t.opens[0].visibleMs-$b.opens[0].visibleMs;warmDeltaMs=$t.opens[1].visibleMs-$b.opens[1].visibleMs;reopenVsColdMs=$t.opens[2].visibleMs-$b.opens[0].visibleMs;modeSlow1pctDeltaMs=$(if($b.mode.count -and $t.mode.count){$t.mode.slowest1pctMeanMs-$b.mode.slowest1pctMeanMs}else{$null});pageSlow1pctDeltaMs=$(if($b.page.count -and $t.page.count){$t.page.slowest1pctMeanMs-$b.page.slowest1pctMeanMs}else{$null});idleCpuDeltaMs=$t.idleCpuMs20s-$b.idleCpuMs20s}
 })
 $pairs|ConvertTo-Json -Depth 6|Set-Content "$root/pairs.json"
 $pairs|Format-Table
 if($Runs -ne 5 -or @($pairs|Where-Object status -ne 'measured').Count){throw 'Incomplete evidence. Gate not passed.'}
 if($PanelPrewarm){Write-Host 'Five panel-prewarm pairs recorded; shortcut and post-timeout cold opens are not covered by this experiment.'}
 else{Write-Host 'Five paired runs recorded; inspect all thresholds, scenarios, adapters and frame validity before acceptance.'}
}finally{
 foreach($trace in $traces){StopOwnTrace $trace}
 if($fixture -and !$fixture.HasExited){Stop-Process -Id $fixture.Id}
 if($ownedRecovery -and (Test-Path -LiteralPath (Join-Path $script:RecoveryDir 'state.clixml'))){Restore-BenchmarkSettings}
 if(Test-Path -LiteralPath $fixtureScript){Remove-Item -LiteralPath $fixtureScript}
}
