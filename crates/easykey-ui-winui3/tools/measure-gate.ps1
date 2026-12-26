# Interactive Windows console. Use published 2.1.0 and the actual release-profile WinUI.
# Settings are temporarily controlled and restored, including on Ctrl+C via finally.
# A hard process termination or power loss requires run-measure.ps1 -Recover.
param(
 [Parameter(Mandatory)][string]$BaselineExe,
 [Parameter(Mandatory)][string]$TrialExe,
 [Parameter(Mandatory)][string]$PresentMonExe,
 [Parameter(Mandatory)][string]$OutputDir,
 [ValidateRange(1,5)][int]$Runs=5,
 [switch]$CiProbe
)
$ErrorActionPreference='Stop'
$root=[IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Force $root | Out-Null
if (!$CiProbe -and $Runs -ne 5) {throw 'Acceptance uses 5 runs; use -CiProbe for diagnostics only.'}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Drawing,System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Text;
public static class GateNative {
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
function Owned([string]$Path) {
 $all=@(Get-Process EasyKey -ErrorAction SilentlyContinue)
 $same=@($all|Where-Object {$_.Path -eq $Path})
 if($all.Count -ne $same.Count -or $same.Count -ne 1){throw "Expected exactly one EasyKey at $Path, including after restart."}
 return $same[0]
}
function FindTray {
 $explorer=@(Get-Process explorer -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
 $desktop=[System.Windows.Automation.AutomationElement]::RootElement
 $bars=$desktop.FindAll([System.Windows.Automation.TreeScope]::Children,[System.Windows.Automation.Condition]::TrueCondition)
 $matches=@(foreach($bar in $bars){
  if($bar.Current.ProcessId -notin $explorer -or $bar.Current.ClassName -notin @('Shell_TrayWnd','Shell_SecondaryTrayWnd','NotifyIconOverflowWindow','TopLevelWindowForOverflowXamlIsland')){continue}
  foreach($e in $bar.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)){
   if($e.Current.Name -like '*EasyKey*' -and $e.Current.ControlType -in @([System.Windows.Automation.ControlType]::Button,[System.Windows.Automation.ControlType]::MenuItem) -and !$e.Current.IsOffscreen){$e}
  }
 })
 if($matches.Count -ne 1){throw "Expected one visible EasyKey tray icon, found $($matches.Count); no substitute launch timing."}
 $r=$matches[0].Current.BoundingRectangle
 return @([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))
}
function WaitMain([int]$targetPid) {
 $deadline=(Get-Date).AddSeconds(20)
 do {$h=[GateNative]::Main($targetPid);if($h -ne [IntPtr]::Zero){return $h};Start-Sleep -Milliseconds 10}while((Get-Date)-lt $deadline)
 throw 'Main window not visible (or wrong client size).'
}
# A full desktop screenshot is safe only on the disposable GitHub-hosted CI
# runner. On a physical PC only capture an owned foreground client, never an
# unrelated desktop or another app. Window lists contain no titles.
function Save-FailureEvidence([string]$file,[string]$path,[string]$reason) {
 $diagnostic=[ordered]@{reason=$reason;time=(Get-Date -Format o);foreground=[GateNative]::GetForegroundWindow().ToInt64();windows=@();screenshot=$null;screenshotError=$null}
 try {
  $owned=@(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.Path -eq $path})
  $diagnostic.windows=@(foreach($proc in $owned){[GateNative]::Windows($proc.Id)})
  $bounds=$null;$printHwnd=[IntPtr]::Zero
  if($CiProbe -and $env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted'){
   $bounds=[Windows.Forms.SystemInformation]::VirtualScreen
  } else {
   $win=@($diagnostic.windows|Where-Object {$_.Visible -and $_.Foreground -and $_.ClientWidth -gt 0 -and $_.ClientHeight -gt 0})
   if($win.Count -eq 1){
    $bounds=[Drawing.Rectangle]::new($win[0].X,$win[0].Y,$win[0].ClientWidth,$win[0].ClientHeight)
    $printHwnd=[IntPtr]$win[0].Handle
   }
  }
  if($bounds -and $bounds.Width -gt 0 -and $bounds.Height -gt 0){
   $bmp=[Drawing.Bitmap]::new($bounds.Width,$bounds.Height)
   try {
    $g=[Drawing.Graphics]::FromImage($bmp)
    try {
     if($printHwnd -eq [IntPtr]::Zero){$g.CopyFromScreen($bounds.Location,[Drawing.Point]::Empty,$bounds.Size)}
     else{
      $dc=$g.GetHdc()
      try {if(![GateNative]::PrintWindow($printHwnd,$dc,3)){throw 'Owned client PrintWindow failed; desktop not captured.'}}finally{$g.ReleaseHdc($dc)}
     }
    }finally{$g.Dispose()}
    $bmp.Save("$file.png",[Drawing.Imaging.ImageFormat]::Png)
    $diagnostic.screenshot=[IO.Path]::GetFileName("$file.png")
   }finally{$bmp.Dispose()}
  } else {$diagnostic.screenshotError='No safe foreground client screenshot available.'}
 } catch {$diagnostic.screenshotError=$_.ToString()}
 try {[pscustomobject]$diagnostic|ConvertTo-Json -Depth 6|Set-Content "$file.json"}catch{Write-Warning "Failed to write diagnostic: $_"}
}
function EnsureForeground($h) {
 if([GateNative]::GetForegroundWindow() -eq $h){return}
 if($CiProbe){[void][GateNative]::SetForegroundWindow($h);Start-Sleep -Milliseconds 100}
 if([GateNative]::GetForegroundWindow() -ne $h){throw 'Main did not own the foreground.'}
}
function ClickClient($h,[double]$x,[double]$y) {
 if([GateNative]::GetForegroundWindow() -ne $h){throw 'Wrong foreground window; refusing to click.'}
 $p=[GateNative+POINT]::new()
 if(![GateNative]::ClientToScreen($h,[ref]$p)){throw 'ClientToScreen failed'}
 $scale=[GateNative]::GetDpiForWindow($h)/96.0
 [GateNative]::Click([int]($p.x+$x*$scale),[int]($p.y+$y*$scale))
}
function Snapshot($p,$label) {
 $p.Refresh();[pscustomobject]@{label=$label;pid=$p.Id;privateMB=[math]::Round($p.PrivateMemorySize64/1MB,3);cpuMs=$p.TotalProcessorTime.TotalMilliseconds;qpc=(Qpc)}
}
function Idle($path,$label) {
 $a=Snapshot (Owned $path) "$label-start";Start-Sleep -Seconds 20;$b=Snapshot (Owned $path) "$label-end"
 if($a.pid -ne $b.pid){throw "PID changed while measuring $label"}
 return [pscustomobject]@{label=$label;cpuMs=$b.cpuMs-$a.cpuMs;privateMB=$b.privateMB;pid=$b.pid}
}
$traces=[System.Collections.Generic.List[object]]::new()
function BeginTrace($targetPid,$file,[int]$seconds) {
 $trace=Start-Process -FilePath $pm -ArgumentList @('--process_id',"$targetPid",'--output_file',"`"$file`"",'--qpc_time','--v1_metrics','--exclude_dropped','--no_console_stats','--timed',"$seconds",'--terminate_after_timed') -PassThru -WindowStyle Hidden
 $traces.Add($trace)
 return $trace
}
function EndTrace($trace,$file) {
 if(!$trace.WaitForExit(25000)){Stop-Process -Id $trace.Id;throw 'PresentMon timed out'}
 if($trace.ExitCode -ne 0 -or !(Test-Path $file)){throw "PresentMon failed: $($trace.ExitCode)"}
 $rows=@(Import-Csv $file)
 if(!$rows.Count -or !($rows[0].PSObject.Properties.Name -contains 'QPCTime')){throw 'PresentMon has no valid QPC frames'}
 return $rows
}
function FrameStats($rows,$clicks,$end) {
 # Count displayed intervals only when both frames are within the same input
 # burst and swap chain. Retain raw CSV for inspection, never merge chains.
 $times=@()
 foreach($chain in ($rows | Group-Object SwapChainAddress)){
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
 if(!$ordered.Count){return [pscustomobject]@{status='no displayed intervals';count=0}}
 $slow=@($ordered|Select-Object -Last ([math]::Max(1,[math]::Ceiling($ordered.Count*0.01))))
 [pscustomobject]@{status='measured displayed intervals';count=$ordered.Count;medianMs=(Median $ordered);slowest1pctMeanMs=($slow|Measure-Object -Average).Average;over34ms=@($ordered|Where-Object {$_ -gt 34}).Count}
}
$system=[pscustomobject]@{probe=[bool]$CiProbe;date=(Get-Date -Format o);cpu=(Get-CimInstance Win32_Processor|Select-Object Name);gpu=(Get-CimInstance Win32_VideoController|Select-Object Name,DriverVersion,CurrentRefreshRate,CurrentHorizontalResolution,CurrentVerticalResolution);windows=(Get-CimInstance Win32_OperatingSystem|Select-Object Caption,Version,LastBootUpTime);runtime=@(Get-AppxPackage '*WindowsAppRuntime*'|Select-Object Name,Version);frequency=$freq;baselineHash=(Get-FileHash $baseline).Hash;trialHash=(Get-FileHash $trial).Hash;presentMonHash=(Get-FileHash $pm).Hash;baselineExeBytes=(Get-Item $baseline).Length;trialExeBytes=(Get-Item $trial).Length;baselineDirectoryBytes=((Get-ChildItem (Split-Path $baseline) -Recurse -File|Measure-Object Length -Sum).Sum);trialDirectoryBytes=((Get-ChildItem (Split-Path $trial) -Recurse -File|Measure-Object Length -Sum).Sum)}
$system|ConvertTo-Json -Depth 6|Set-Content "$root/machine.json"
. "$PSScriptRoot/measure-settings.ps1"
$settingsPath=$script:SettingsPath
$ownRecovery=$false
if(Test-Path -LiteralPath $script:RecoveryDir){throw 'Recovery pending; run run-measure.ps1 -Recover.'}
try {
 $ownRecovery=$true
 $initial=Start-BenchmarkSettings @($baseline,$trial)
$results=@()
foreach($run in 1..$Runs) {
 foreach($pair in @(@('baseline',$baseline),@('winui',$trial))) {
  $name=$pair[0];$path=$pair[1];$prefix="$root/$run-$name"
  $entry=[ordered]@{run=$run;variant=$name;status='incomplete';exerciseCompleted=$false;opens=@();memory=@();idle=@();mode=$null;page=$null;fallbackCount=0;traceErrors=@()}
  try {
   Set-ItemProperty -Path $settingsPath -Name SettingsJson -Value $initial
   $p=Start-Process $path -ArgumentList '--tray' -PassThru
   Start-Sleep -Seconds 5
   $p=Owned $path
   if([GateNative]::Main($p.Id) -ne [IntPtr]::Zero){throw 'Expected app to start in tray only; finish onboarding first.'}
   $entry.memory+=Snapshot $p 'tray'
   $entry.idle+=Idle $path 'tray'
   foreach($n in 1..5) {
    $p=Owned $path
    $method='tray-double-click'
    $trace=$null
    $file="$prefix-open$n.csv"
    try {
     $tray=FindTray
     $trace=BeginTrace $p.Id $file 5
     Start-Sleep -Seconds 1
     $at=Qpc
     [GateNative]::Click($tray[0],$tray[1]);Start-Sleep -Milliseconds 60;[GateNative]::Click($tray[0],$tray[1])
     $h=WaitMain $p.Id
     $visible=(Qpc)-$at
     EnsureForeground $h
    } catch {
     Save-FailureEvidence "$prefix-open$n-tray-failed" $path $_.ToString()
     if(!$CiProbe){throw}
     if($trace -and !$trace.HasExited){if(!$trace.WaitForExit(10000)){Stop-Process -Id $trace.Id}}
     # The second process sends the normal single-instance show signal. It
     # does not substitute a fixture, edit settings, or count as tray timing.
     $method='ci-second-process-settings'
     $entry.fallbackCount++
     $p=Owned $path
     $file="$prefix-open$n-settings.csv"
     $trace=BeginTrace $p.Id $file 8
     Start-Sleep -Seconds 1
     $at=Qpc
     $helper=Start-Process -FilePath $path -ArgumentList '--settings' -PassThru
     if(!$helper.WaitForExit(10000)){throw 'Second --settings process did not yield to the shell.'}
     if($helper.ExitCode -ne 0){throw "Second --settings process exit: $($helper.ExitCode)"}
     $h=WaitMain $p.Id
     $visible=(Qpc)-$at
     EnsureForeground $h
    }
    try {$rows=EndTrace $trace $file}
    catch {
     if(!$CiProbe){throw}
     $entry.traceErrors+=("open $n ($method): "+$_.ToString());$rows=@()
    }
    $displayed=@($rows|Where-Object {[long]$_.QPCTime -ge $at -and $_.MsUntilDisplayed -match '^\d+(\.\d+)?$'}|Sort-Object {[long]$_.QPCTime})
    $first=$null
    if($displayed.Count){$first=1000.0*([long]$displayed[0].QPCTime-$at)/$freq+[double]$displayed[0].MsUntilDisplayed}
    $entry.opens+=[pscustomobject]@{number=$n;method=$method;triggerQpc=$at;visibleWindowMs=1000.0*$visible/$freq;firstDisplayedPresentMs=$first;fullFrameMs=$null;note='First present is diagnostic only; CI settings fallback is not tray timing or full-frame acceptance.'}
    if($n -eq 5){
     $entry.memory+=Snapshot (Owned $path) 'open'
     $entry.idle+=Idle $path 'open'
     foreach($task in @('mode','page')){
      $csv="$prefix-$task.csv";$trace=BeginTrace $p.Id $csv 9
      Start-Sleep -Seconds 1
      $clicks=@();$start=Qpc;$i=0
      while(((Qpc)-$start)/$freq -lt 7){
       $clicks+=Qpc
       if($task -eq 'mode'){ClickClient $h $(if($i%2){262}else{366}) 88}
       else{ClickClient $h $(if($i%2){24}else{200}) $(if($i%2){50}else{397})}
       $i++;Start-Sleep -Milliseconds 150
      }
      $end=Qpc;$clicks|Set-Content "$prefix-$task-qpc.txt"
      try {$frames=EndTrace $trace $csv}
      catch {
       if(!$CiProbe){throw}
       $entry.traceErrors+=("$task : "+$_.ToString());$frames=@()
      }
      $entry[$task]=FrameStats $frames $clicks $end
      # Return from settings if the number of page toggles was odd.
      if($task -eq 'page' -and $i%2){ClickClient $h 24 50}
     }
    }
    ClickClient $h 417 15
    Start-Sleep -Milliseconds 500
    if([GateNative]::Main($p.Id) -ne [IntPtr]::Zero){throw 'Main did not hide'}
   }
   Start-Sleep -Seconds 60
   $entry.memory+=Snapshot (Owned $path) 'closed-1m'
   Start-Sleep -Seconds 180
   $entry.memory+=Snapshot (Owned $path) 'closed-4m'
   $entry.exerciseCompleted=$true
   if($entry.traceErrors.Count -or !$entry.mode.count -or !$entry.page.count -or @($entry.opens|Where-Object {$null -eq $_.firstDisplayedPresentMs}).Count){throw 'Missing displayed frame intervals or opening present samples.'}
   $entry.status='diagnostics collected; full-frame open and UI parity not asserted'
  } catch {$entry.error=$_.ToString();Save-FailureEvidence "$prefix-failure" $path $entry.error;Write-Warning "$run $name : $_"}
  finally {
   # Never stop another executable or a previously running user's process.
   Stop-TestCopies @($path)
   Set-ItemProperty -Path $settingsPath -Name SettingsJson -Value $initial
   [pscustomobject]$entry|ConvertTo-Json -Depth 8|Set-Content "$prefix.json"
   $results+=[pscustomobject]$entry
  }
 }
}
$results|ConvertTo-Json -Depth 9|Set-Content "$root/raw.json"
$summary=@(foreach($name in 'baseline','winui'){
 $set=@($results|Where-Object {$_.variant -eq $name -and $_.status -like 'diagnostics collected*'})
 $exercised=@($results|Where-Object {$_.variant -eq $name -and $_.exerciseCompleted})
 $traySet=@($set|Where-Object {$_.fallbackCount -eq 0})
 $med=[ordered]@{}
 foreach($label in 'tray','open','closed-1m','closed-4m'){$med[$label]=(Median @($set|ForEach-Object {$_.memory|Where-Object label -eq $label|Select-Object -ExpandProperty privateMB}))}
 $cpu=[ordered]@{}
 foreach($label in 'tray','open'){$cpu[$label]=(Median @($set|ForEach-Object {$_.idle|Where-Object label -eq $label|Select-Object -ExpandProperty cpuMs}))}
 [pscustomobject]@{variant=$name;completedRuns=$set.Count;exerciseCompletedRuns=$exercised.Count;trayOnlyCompletedRuns=$traySet.Count;fallbackOpens=(@($results|Where-Object {$_.variant -eq $name}|ForEach-Object {$_.fallbackCount})|Measure-Object -Sum).Sum;diagnosticOnly=[bool]$CiProbe;privateMB=$med;idleCpuMs20s=$cpu;modeOver34ms=(Median @($set|ForEach-Object {$_.mode.over34ms}|Where-Object {$null -ne $_}));pageOver34ms=(Median @($set|ForEach-Object {$_.page.over34ms}|Where-Object {$null -ne $_}));firstPresent1Ms=(Median @($traySet|ForEach-Object {$_.opens[0].firstDisplayedPresentMs}|Where-Object {$null -ne $_}));firstPresent5Ms=(Median @($traySet|ForEach-Object {$_.opens[4].firstDisplayedPresentMs}|Where-Object {$null -ne $_}));fullFrameMs=$null;modeMedianMs=(Median @($set|ForEach-Object {$_.mode.medianMs}|Where-Object {$null -ne $_}));modeSlowest1PctMs=(Median @($set|ForEach-Object {$_.mode.slowest1pctMeanMs}|Where-Object {$null -ne $_}));pageMedianMs=(Median @($set|ForEach-Object {$_.page.medianMs}|Where-Object {$null -ne $_}));pageSlowest1PctMs=(Median @($set|ForEach-Object {$_.page.slowest1pctMeanMs}|Where-Object {$null -ne $_}))}
})
$summary|ConvertTo-Json -Depth 6|Set-Content "$root/summary.json"
$summary|Format-Table
if(@($results|Where-Object {$_.status -eq 'incomplete'}).Count){throw 'Incomplete performance probe; see per-run errors. Gate NOT passed.'}
Write-Host 'Gate NOT asserted: physical display full-frame timing, 60/120 Hz runs and visual acceptance required.'

} finally {
 foreach($trace in $traces){if(!$trace.HasExited){Stop-Process -Id $trace.Id -ErrorAction SilentlyContinue}}
 if($ownRecovery -and (Test-Path -LiteralPath (Join-Path $script:RecoveryDir 'state.clixml'))){Restore-BenchmarkSettings}
}
