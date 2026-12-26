# Run in an interactive Windows 11 console on the 200% monitor, with no RDP.
# Full 228-image matrix; historical filename retained for the stage-2 package.
# A real screen capture, not PrintWindow or a CPU-generated surrogate.
# Does NOT change wallpaper, settings, or the repository; set solid RGB 128,128,128
# and explicitly select 200% display scaling before starting. Keep the window visible.
param(
    [Parameter(Mandatory=$true)][string]$ScreensExe,
    [Parameter(Mandatory=$true)][string]$OutputDir,
    [int]$SettleSeconds = 5,
    [ValidateSet("page0","page1","page2","page3","page4","page5","page6","page7","page9","note","new","refused","shortcuts","convert","keys","welcome","tray","tray-note","tray-new","shortcuts-empty","shortcuts-edit","word-list","reset","file","page0-open","welcome-open","page0-hover","page1-hover","page3-hover","close-hover","tray-hover","page5-keys","page7-problem","list-empty","list-hover","list-edit","list-error","words","keys-convert","convert-text","tray-two")]
    [string[]]$Variants,
    [ValidateSet("porcelain","glass","paper","ink","christmas","tet","cinder")]
    [string[]]$OnlyMaterials,
    [ValidateSet("vi","en")]
    [string[]]$Languages = @("vi","en"),
    [switch]$LiveGlass,
    [string]$ReferenceDir,
    [switch]$RequireGpu,
    [switch]$CiFallback,
    [switch]$GpuCheckpoint
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms,UIAutomationClient,UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ScreenCaptureStage2 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left, top, right, bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x,y; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr ctx);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,uint flags);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h,System.Text.StringBuilder text,int max);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,System.Text.StringBuilder text,int max);
  public static string Class(IntPtr h) { var t=new System.Text.StringBuilder(256); GetClassName(h,t,t.Capacity); return t.ToString(); }
  public static string Title(IntPtr h) { var t=new System.Text.StringBuilder(256); GetWindowText(h,t,t.Capacity); return t.ToString(); }
}
"@
$exe = (Resolve-Path $ScreensExe).Path
$root = [IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Force -Path "$root/logs" | Out-Null
$records=[System.Collections.Generic.List[object]]::new()
$materials = @("porcelain","glass","paper","ink","christmas","tet","cinder")
$explicitVariants = [bool]$Variants
# Do not silently pass an empty manifest or a missing reference folder.
if($ReferenceDir){
 foreach($lang in $Languages){if(!(Test-Path "$ReferenceDir/anh-$lang" -PathType Container)){throw "Reference folder missing: $lang"}}
}
if (-not $Variants) { $Variants = @("page0","page1","page2","page3","page4","page5","page6","page7","page9","note","new","refused","shortcuts","convert","keys","welcome","tray","tray-note","tray-new") }
foreach ($lang in $Languages) {
  foreach ($i in 0..6) {
    if ($OnlyMaterials -and $materials[$i] -notin $OnlyMaterials) { continue }
    foreach ($dark in @("light","dark")) {
      # Match the 4 English material/color combinations present in the ZIP.
      if (-not $ReferenceDir -and !$GpuCheckpoint -and ($i -ge 4 -or ($lang -eq "en" -and $dark -ne (@("light","dark","light","dark")[$i])))) { continue }
      $selected = if ($ReferenceDir) {
        Get-ChildItem "$ReferenceDir/anh-$lang/$i-$dark-*.webp" | ForEach-Object {$_.BaseName -replace "^$i-$dark-",""} | Where-Object { -not $explicitVariants -or $_ -in $Variants }
      } else { $variants }
      foreach ($variant in $selected) {
        $fixtureArgs = @("reference","still",$materials[$i])
        if ($lang -eq "en") { $fixtureArgs += "en" }
        if ($dark -eq "dark") { $fixtureArgs += "dark" }
        if ($variant -like "tray*") { $fixtureArgs += "tray" }
        if ($variant -like "*note") { $fixtureArgs += "note" }
        if ($variant -eq "tray-new") { $fixtureArgs += "new" }
        if ($variant -match "^page[1-9]$" -or $variant -in @("new","refused","shortcuts","convert","keys","welcome","shortcuts-empty","shortcuts-edit","word-list","reset","file","page5-keys","page7-problem","list-empty","list-hover","list-edit","list-error","words","keys-convert","convert-text","tray-two")) { $fixtureArgs += $variant }
        if ($variant -eq "welcome-open") { $fixtureArgs += "welcome" }
        if ($variant -eq "page1-hover") { $fixtureArgs += "page1" }
        if ($variant -eq "page3-hover") { $fixtureArgs += "page3" }

        # Reference glass main window uses opaque material; real desktop
        # transparency is tested separately and must not use this flag.
        if ($i -eq 1 -and $variant -notlike "tray*" -and -not $LiveGlass) { $fixtureArgs += "opaque" }
        $expected = switch ($variant) {
          "tray" { @(736,728) }
          "tray-hover" { @(736,728) }
          "tray-note" { @(736,753) }
          "tray-new" { @(736,952) }
          "tray-two" { @(736,638) }
          "convert" { @(1720,1040) }
          "convert-text" { @(1720,1040) }
          "keys" { @(840,548) }
          "keys-convert" { @(840,548) }
          "welcome-open" { @(1280,1156) }
          "welcome" { @(1280,1156) }
          default { @(880,1056) }
        }
        $name = "$i-$dark-$variant"
        New-Item -ItemType Directory -Force "$root/logs" | Out-Null
        $stderr = "$root/logs/$lang-$name.stderr.txt"
        $stdout = "$root/logs/$lang-$name.stdout.txt"
        $env:EASYKEY_LOG_PRESENT = '1'
        $p = $null
        $record=[ordered]@{language=$lang;name=$name;dpi=$null;capture="failed";render="unknown";cardContrast=$null;cardEdgeContrast=$null;focusVerified=$null;focusError=$null;text="not run";error=$null}
        try {
          $p = Start-Process -FilePath $exe -ArgumentList $fixtureArgs -WorkingDirectory ([IO.Path]::GetDirectoryName($exe)) -RedirectStandardError $stderr -RedirectStandardOutput $stdout -PassThru
          $deadline = (Get-Date).AddSeconds(45)
          do {
            Start-Sleep -Milliseconds 200
            $p.Refresh()
            if ($p.HasExited) { throw "Sample exited before capture: $name" }
          } until ($p.MainWindowHandle -ne [IntPtr]::Zero -or (Get-Date) -ge $deadline)
          $h = $p.MainWindowHandle
          if ($h -eq [IntPtr]::Zero) { throw "No sample window: $name" }
          $class=[ScreenCaptureStage2]::Class($h)
          $title=[ScreenCaptureStage2]::Title($h)
          if($class -eq '#32770'){throw "Startup dialog, not a WinUI client: $title ($class)"}
          [void][ScreenCaptureStage2]::SetForegroundWindow($h)
          Start-Sleep -Seconds $SettleSeconds
          if ($RequireGpu) {
            $deadline=(Get-Date).AddSeconds(40)
            $presentSeen=$false
            do {
              $gpuLog=[string](Get-Content $stderr -Raw -ErrorAction SilentlyContinue)
              if($gpuLog -match 'DX12 unavailable|pipeline failed|CPU:') {throw "GPU failed: $name; $gpuLog"}
              if($gpuLog -match 'Present OK' -and @($gpuLog -split '\r?\n' | Where-Object {$_ -match '^SURFACE (GPU attached|CPU )'} | Select-Object -Last 1) -match 'SURFACE GPU attached'){$presentSeen=$true;break}
              $p.Refresh()
              if($p.HasExited){throw "Sample exited waiting for DX12 present: $name"}
              Start-Sleep -Milliseconds 250
            } until ((Get-Date) -gt $deadline)
            if (!$presentSeen) {throw "No attached GPU surface: $name (window $title / $class)"}
            Start-Sleep -Milliseconds 300
          }
          $old = [ScreenCaptureStage2]::SetThreadDpiAwarenessContext([IntPtr](-4))
          try {
            $dpi=[ScreenCaptureStage2]::GetDpiForWindow($h)
            $record.dpi=$dpi
            Write-Host "ACTUAL DPI $dpi; requested 192: $name; screen $([Windows.Forms.Screen]::FromHandle($h).Bounds)"
            if ($dpi -ne 192 -and !($CiFallback -and $dpi -eq 96)) { throw "Unsupported capture DPI: $name ($dpi)" }
            $scale=$dpi/96.0
            $dest=if($CiFallback){"$root/$([int]($dpi/96*100))-percent/anh-$lang"}else{"$root/anh-$lang"}
            New-Item -ItemType Directory -Force $dest | Out-Null
            if($dpi -eq 96){Write-Host "100% diagnostic only: runner did not apply requested 200% DPI."}
            $r = New-Object ScreenCaptureStage2+RECT
            $pt = New-Object ScreenCaptureStage2+POINT
            if (-not [ScreenCaptureStage2]::GetClientRect($h,[ref]$r) -or -not [ScreenCaptureStage2]::ClientToScreen($h,[ref]$pt)) { throw "Client not found: $name" }
            $w=$r.right-$r.left; $height=$r.bottom-$r.top
            $expectedW=$expected[0]*$dpi/192.0; $expectedH=$expected[1]*$dpi/192.0
            if ([math]::Abs($w-$expectedW) -gt $(if($dpi -eq 192){0}else{0.5}) -or [math]::Abs($height-$expectedH) -gt $(if($dpi -eq 192){0}else{0.5})) { throw "Size mismatch ${name}: ${w}x${height}, expected ${expectedW}x${expectedH}" }
            # Recenter only if the entire client can fit; do not resize it.
            $screen=[Windows.Forms.Screen]::FromHandle($h).Bounds
            $bounds=[Drawing.Rectangle]::new($pt.x,$pt.y,$w,$height)
            if (!$screen.Contains($bounds) -and $w -le $screen.Width -and $height -le $screen.Height) {
              [void][ScreenCaptureStage2]::SetWindowPos($h,[IntPtr]::Zero,($screen.X+[int](($screen.Width-$w)/2)),($screen.Y+[int](($screen.Height-$height)/2)),0,0,0x0005)
              Start-Sleep -Milliseconds 300
              $pt=[ScreenCaptureStage2+POINT]::new()
              if(![ScreenCaptureStage2]::ClientToScreen($h,[ref]$pt)){throw "Client reposition failed"}
            }
            [uint32]$foregroundId=0
            [void][ScreenCaptureStage2]::GetWindowThreadProcessId([ScreenCaptureStage2]::GetForegroundWindow(),[ref]$foregroundId)
            if ($foregroundId -ne $p.Id) { throw "Sample is not foreground: $name" }
            if ($variant -in @("keys","keys-convert")) {
              # The reference is a focused hotkey field. Prove native focus,
              # rather than asking the renderer to paint a cosmetic outline.
              $record.focusVerified=$false
              try {
                $automation=[System.Windows.Automation.AutomationElement]::FromHandle($h)
                $condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Edit)
                $field=$automation.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
                if(!$field){throw "Hotkey Edit automation element absent"}
                try {$field.SetFocus()} catch {Write-Warning "UIA SetFocus: $_"}
                Start-Sleep -Milliseconds 150
                if(!$field.Current.HasKeyboardFocus){
                  $cursor=New-Object ScreenCaptureStage2+POINT
                  if(![ScreenCaptureStage2]::GetCursorPos([ref]$cursor)){throw}
                  try {
                    $fieldY=if($variant -eq "keys"){166}else{148}
                    [void][ScreenCaptureStage2]::SetCursorPos($pt.x+[int](60*$scale),$pt.y+[int]($fieldY*$scale))
                    [ScreenCaptureStage2]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
                    [ScreenCaptureStage2]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
                  } finally {[void][ScreenCaptureStage2]::SetCursorPos($cursor.x,$cursor.y)}
                }
                Start-Sleep -Milliseconds 500
                $focused=[System.Windows.Automation.AutomationElement]::FocusedElement
                $record.focusVerified=($field.Current.HasKeyboardFocus -and $focused.Current.ProcessId -eq $p.Id)
                if(!$record.focusVerified){throw "Hotkey Edit did not acquire keyboard focus"}
              } catch {$record.focusError=$_.ToString()}
            }
            $point = switch ($variant) {
              "page0-hover" { @(200,221) }; "page0-open" { @(200,221) }; "welcome-open" { @(200,139) }
              "page1-hover" { @(150,70) }; "page3-hover" { @(190,150) }; "tray-hover" { @(180,170) }
              "close-hover" { @(417,15) }; "list-hover" { @(200,232) }; "list-edit" { @(200,232) }; "list-error" { @(200,232) }
              default { $null }
            }
            if ($point) {
              [void][ScreenCaptureStage2]::SetCursorPos(($pt.x+$scale*$point[0]),($pt.y+$scale*$point[1]))
              if ($variant -like "*-open" -or $variant -in @("list-edit","list-error")) {
                [ScreenCaptureStage2]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
                [ScreenCaptureStage2]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
                [void][ScreenCaptureStage2]::SetCursorPos(($pt.x-5),($pt.y-5))
              }
              Start-Sleep -Milliseconds 700
            }
            if ($variant -eq "shortcuts-edit") {
              # Interact with the real first visible row, never paint a fake edited state.
              # Fixture default reference data has 3 rows and no search box/error.
              $savedCursor = New-Object ScreenCaptureStage2+POINT
              if (-not [ScreenCaptureStage2]::GetCursorPos([ref]$savedCursor)) { throw "Cannot read cursor: $name" }
              try {
                if (-not [ScreenCaptureStage2]::SetCursorPos($pt.x+[int](80*$scale),$pt.y+[int](180*$scale))) { throw "Cannot reach editable row: $name" }
                [ScreenCaptureStage2]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
                [ScreenCaptureStage2]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
                Start-Sleep -Milliseconds 500
              } finally { [void][ScreenCaptureStage2]::SetCursorPos($savedCursor.x,$savedCursor.y) }
              Start-Sleep -Milliseconds 250
              [uint32]$foregroundId=0
              [void][ScreenCaptureStage2]::GetWindowThreadProcessId([ScreenCaptureStage2]::GetForegroundWindow(),[ref]$foregroundId)
              if ($foregroundId -ne $p.Id) { throw "Sample lost focus: $name" }
            }
            $bounds=[Drawing.Rectangle]::new($pt.x,$pt.y,$w,$height)
            if (-not @([Windows.Forms.Screen]::AllScreens | Where-Object {$_.Bounds.Contains($bounds)}).Count) {throw "Client does not fit one screen: $name $bounds"}
            $bmp = [Drawing.Bitmap]::new($w,$height)
            try {
              $g = [Drawing.Graphics]::FromImage($bmp)
              try { $g.CopyFromScreen($pt.x,$pt.y,0,0,[Drawing.Size]::new($w,$height)) }
              finally { $g.Dispose() }
              # Determine the renderer actually visible now, not merely any earlier Present.
              $surface=@(([string](Get-Content $stderr -Raw -ErrorAction SilentlyContinue)) -split '\r?\n' | Where-Object {$_ -match '^SURFACE (GPU attached|CPU )'} | Select-Object -Last 1)
              $record.render=if($surface -match 'GPU attached'){'GPU'}elseif($surface -match 'CPU'){'CPU'}else{'unknown'}
              if($variant -in @('page0','reset','file')){
                # At these fixed strips, compare the card interior against its adjacent
                # backdrop, bypassing text/icons. This is a missing-card smoke check,
                # not the 0.3% reference-image acceptance test.
                $y0=if($variant -eq 'page0'){90}else{100}
                $y1=if($variant -eq 'page0'){119}else{139}
                $sum=0.;$n=0
                foreach($y in $y0..$y1){
                  foreach($x in 0..3){
                    $a=$bmp.GetPixel([int](($x+30)*$scale),[int]($y*$scale))
                    $b=$bmp.GetPixel([int](($x+12)*$scale),[int]($y*$scale))
                    $sum+=([math]::Abs([int]$a.R-[int]$b.R)+[math]::Abs([int]$a.G-[int]$b.G)+[math]::Abs([int]$a.B-[int]$b.B))/3.
                    $n++
                  }
                }
                $record.cardContrast=[math]::Round($sum/$n,3)
                # Locate a coherent vertical edge at the known 24-DIP card
                # boundary. Subtract the strongest nearby backdrop gradient.
                # Unlike the interior mean this still detects dimmed Tết cards.
                $edgeMax=0.;$groundMax=0.
                foreach($band in @(@(20,29),@(8,17))){
                  $peak=0.
                  foreach($x in $band[0]..$band[1]){
                    $rowSum=0.;$rowN=0
                    foreach($y in $y0..$y1){
                      $a=$bmp.GetPixel([int]($x*$scale),[int]($y*$scale))
                      $b=$bmp.GetPixel([int](($x+1)*$scale),[int]($y*$scale))
                      $rowSum+=([math]::Abs([int]$a.R-[int]$b.R)+[math]::Abs([int]$a.G-[int]$b.G)+[math]::Abs([int]$a.B-[int]$b.B))/3.
                      $rowN++
                    }
                    $peak=[math]::Max($peak,$rowSum/$rowN)
                  }
                  if($band[0] -eq 20){$edgeMax=$peak}else{$groundMax=$peak}
                }
                $record.cardEdgeContrast=[math]::Round($edgeMax-$groundMax,3)
              }
              $bmp.Save("$dest/$name.png",[Drawing.Imaging.ImageFormat]::Png)
            } finally { $bmp.Dispose() }
            Write-Host "CAPTURED $lang/$name.png ($w x $height)"
            $record.capture='success'
            if($record.focusVerified -eq $false){throw "Hotkey focus not verified: $name ($($record.focusError))"}
            if($RequireGpu -and $record.render -ne 'GPU'){throw "Image is not GPU-rendered: $name ($($record.render))"}
            if($GpuCheckpoint -and $null -ne $record.cardEdgeContrast){
              # Regression: 42 review10 visible cards had edge excess >=1.96;
              # all 12 known missing glass/paper cards in review9 <=0.11.
              if($record.cardEdgeContrast -lt 1.5){throw "Card edge contrast below threshold: $name ($($record.cardEdgeContrast) < 1.5)"}
            }
            try {
              $ref=if($ReferenceDir){"$ReferenceDir/vi-tri/$lang-$variant.json"}else{''}
              & "$PSScriptRoot/measure-text.ps1" -Handle $h -ClientX $pt.x -ClientY $pt.y -Dpi $dpi -Reference $ref -Output "$root/logs/$lang-$name.text.json" -HorizontalOnly:($variant -eq 'convert')
              $report=Get-Content "$root/logs/$lang-$name.text.json" -Raw|ConvertFrom-Json
              $record.text=$report.status
            } catch {$record.text='failed';throw}

          } finally { if ($old -ne [IntPtr]::Zero) { [void][ScreenCaptureStage2]::SetThreadDpiAwarenessContext($old) } }
        } catch {
          $record.error=$_.ToString()
          if($record.render -eq 'unknown'){
            $last=@(([string](Get-Content $stderr -Raw -ErrorAction SilentlyContinue)) -split '\r?\n' | Where-Object {$_ -match '^SURFACE (GPU attached|CPU )'} | Select-Object -Last 1)
            if($last -match 'GPU attached'){$record.render='GPU'}elseif($last -match 'CPU'){$record.render='CPU'}
          }
          Write-Warning "$lang/$name : $($record.error)"
        } finally {
          if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; [void]$p.WaitForExit(5000) }
          $records.Add([pscustomobject]$record)
        }
      }
    }
  }
}

$records | ConvertTo-Json -Depth 5 | Set-Content -Encoding utf8 "$root/capture-status.json"
$records | Export-Csv -NoTypeInformation -Encoding utf8 "$root/capture-status.csv"
$allText=@(foreach($f in Get-ChildItem "$root/logs/*.text.json"){
 $r=Get-Content $f.FullName -Raw|ConvertFrom-Json
 if(!$r.results.Count){[pscustomobject]@{image=$f.BaseName;dpi=$r.dpi;label='';status=$r.status;dx=$null;dy=$null;dw=$null;dh=$null;anchor='';method=$r.method}}
 foreach($e in $r.results){[pscustomobject]@{image=$f.BaseName;dpi=$r.dpi;label=$e.reference.label;status=$e.status;dx=$e.dx;dy=$e.dy;dw=$e.dw;dh=$e.dh;anchor=$e.anchor;method=$e.method}}
})
$allText | Export-Csv -NoTypeInformation -Encoding utf8 "$root/text-bounds.csv"
if(!$records.Count -or @($records|Where-Object {$_.capture -ne 'success' -or $_.error -or $_.text -eq 'failed' -or $_.text -eq 'mismatch'}).Count){throw 'Capture or text bounds incomplete/mismatched; see capture-status.csv and text-bounds.csv. All attempted.'}
