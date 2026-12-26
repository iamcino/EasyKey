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
    [switch]$RequireGpu
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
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
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
"@
$exe = (Resolve-Path $ScreensExe).Path
$root = [IO.Path]::GetFullPath($OutputDir)
New-Item -ItemType Directory -Force -Path "$root/anh-vi","$root/anh-en" | Out-Null
$materials = @("porcelain","glass","paper","ink","christmas","tet","cinder")
$explicitVariants = [bool]$Variants
if (-not $Variants) { $Variants = @("page0","page1","page2","page3","page4","page5","page6","page7","page9","note","new","refused","shortcuts","convert","keys","welcome","tray","tray-note","tray-new") }
foreach ($lang in $Languages) {
  foreach ($i in 0..6) {
    if ($OnlyMaterials -and $materials[$i] -notin $OnlyMaterials) { continue }
    foreach ($dark in @("light","dark")) {
      # Match the 4 English material/color combinations present in the ZIP.
      if (-not $ReferenceDir -and ($i -ge 4 -or ($lang -eq "en" -and $dark -ne (@("light","dark","light","dark")[$i])))) { continue }
      $selected = if ($ReferenceDir) {
        Get-ChildItem "$ReferenceDir/anh-$lang/$i-$dark-*.webp" | ForEach-Object {$_.BaseName -replace "^$i-$dark-",""} | Where-Object { -not $explicitVariants -or $_ -in $Variants }
      } else { $variants }
      foreach ($variant in $selected) {
        $args = @("reference","still",$materials[$i])
        if ($lang -eq "en") { $args += "en" }
        if ($dark -eq "dark") { $args += "dark" }
        if ($variant -like "tray*") { $args += "tray" }
        if ($variant -like "*note") { $args += "note" }
        if ($variant -eq "tray-new") { $args += "new" }
        if ($variant -match "^page[1-9]$" -or $variant -in @("new","refused","shortcuts","convert","keys","welcome","shortcuts-empty","shortcuts-edit","word-list","reset","file","page5-keys","page7-problem","list-empty","list-hover","list-edit","list-error","words","keys-convert","convert-text","tray-two")) { $args += $variant }
        if ($variant -eq "welcome-open") { $args += "welcome" }
        if ($variant -eq "page1-hover") { $args += "page1" }
        if ($variant -eq "page3-hover") { $args += "page3" }

        # Reference glass main window uses opaque material; real desktop
        # transparency is tested separately and must not use this flag.
        if ($i -eq 1 -and $variant -notlike "tray*" -and -not $LiveGlass) { $args += "opaque" }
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
        $p = Start-Process -FilePath $exe -ArgumentList $args -WorkingDirectory ([IO.Path]::GetDirectoryName($exe)) -RedirectStandardError $stderr -RedirectStandardOutput $stdout -PassThru
        try {
          $deadline = (Get-Date).AddSeconds(45)
          do {
            Start-Sleep -Milliseconds 200
            $p.Refresh()
            if ($p.HasExited) { throw "Sample exited before capture: $name" }
          } until ($p.MainWindowHandle -ne [IntPtr]::Zero -or (Get-Date) -ge $deadline)
          $h = $p.MainWindowHandle
          if ($h -eq [IntPtr]::Zero) { throw "No sample window: $name" }
          [void][ScreenCaptureStage2]::SetForegroundWindow($h)
          Start-Sleep -Seconds $SettleSeconds
          if ($RequireGpu) {
            $deadline=(Get-Date).AddSeconds(40)
            do { $gpuLog=Get-Content $stderr -Raw -ErrorAction SilentlyContinue; if($gpuLog -match 'DX12 unavailable|pipeline failed|CPU:') {throw "GPU failed: $name; $gpuLog"}; if($gpuLog -match 'Present OK'){break}; Start-Sleep -Milliseconds 250 } until ((Get-Date) -gt $deadline)
            if ($gpuLog -notmatch 'Present OK') {throw "No actual DX12 present: $name"}
          }
          $old = [ScreenCaptureStage2]::SetThreadDpiAwarenessContext([IntPtr](-4))
          try {
            $dpi=[ScreenCaptureStage2]::GetDpiForWindow($h)
            Write-Host "ACTUAL DPI $dpi; expected 192: $name"
            if ($dpi -ne 192) { throw "Not at 200% DPI: $name ($dpi)" }
            $r = New-Object ScreenCaptureStage2+RECT
            $pt = New-Object ScreenCaptureStage2+POINT
            if (-not [ScreenCaptureStage2]::GetClientRect($h,[ref]$r) -or -not [ScreenCaptureStage2]::ClientToScreen($h,[ref]$pt)) { throw "Client not found: $name" }
            $w=$r.right-$r.left; $height=$r.bottom-$r.top
            if ($w -ne $expected[0] -or $height -ne $expected[1]) { throw "Size mismatch ${name}: ${w}x${height}, expected $expected" }
            [uint32]$foregroundId=0
            [void][ScreenCaptureStage2]::GetWindowThreadProcessId([ScreenCaptureStage2]::GetForegroundWindow(),[ref]$foregroundId)
            if ($foregroundId -ne $p.Id) { throw "Sample is not foreground: $name" }
            $point = switch ($variant) {
              "page0-hover" { @(200,221) }; "page0-open" { @(200,221) }; "welcome-open" { @(200,139) }
              "page1-hover" { @(150,70) }; "page3-hover" { @(190,150) }; "tray-hover" { @(180,170) }
              "close-hover" { @(417,15) }; "list-hover" { @(200,232) }; "list-edit" { @(200,232) }; "list-error" { @(200,232) }
              default { $null }
            }
            if ($point) {
              [void][ScreenCaptureStage2]::SetCursorPos(($pt.x+2*$point[0]),($pt.y+2*$point[1]))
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
                if (-not [ScreenCaptureStage2]::SetCursorPos($pt.x+160,$pt.y+360)) { throw "Cannot reach editable row: $name" }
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
              $bmp.Save("$root/anh-$lang/$name.png",[Drawing.Imaging.ImageFormat]::Png)
            } finally { $bmp.Dispose() }
            Write-Host "CAPTURED $lang/$name.png ($w x $height)"
            if ($ReferenceDir -and (Test-Path "$ReferenceDir/vi-tri/$lang-$variant.json")) {
              & "$PSScriptRoot/measure-text.ps1" -Handle $h -ClientX $pt.x -ClientY $pt.y -Dpi $dpi -Reference "$ReferenceDir/vi-tri/$lang-$variant.json" -Output "$root/logs/$lang-$name.text.json" -HorizontalOnly:($variant -eq 'convert')
            }
          } finally { if ($old -ne [IntPtr]::Zero) { [void][ScreenCaptureStage2]::SetThreadDpiAwarenessContext($old) } }
        } finally {
          if (-not $p.HasExited) { Stop-Process -Id $p.Id; $p.WaitForExit() }
        }
      }
    }
  }
}
