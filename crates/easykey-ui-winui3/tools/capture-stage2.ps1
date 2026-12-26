# Run in an interactive Windows 11 console on the 200% monitor, with no RDP.
# Full 228-image matrix; historical filename retained for the stage-2 package.
# A real screen capture, not PrintWindow or a CPU-generated surrogate.
# Does NOT change wallpaper, settings, or the repository; set solid RGB 128,128,128
# and explicitly select 200% display scaling before starting. Keep the window visible.
param(
    [Parameter(Mandatory=$true)][string]$ScreensExe,
    [Parameter(Mandatory=$true)][string]$OutputDir,
    [int]$SettleSeconds = 5,
    [ValidateSet("page0","page1","page2","page3","page4","page5","page6","page7","page9","note","new","refused","shortcuts","convert","keys","welcome","tray","tray-note","tray-new","shortcuts-empty","shortcuts-edit","word-list")]
    [string[]]$Variants,
    [ValidateSet("porcelain","glass","paper","ink")]
    [string[]]$OnlyMaterials,
    [ValidateSet("vi","en")]
    [string[]]$Languages = @("vi","en"),
    [switch]$LiveGlass
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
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
$materials = @("porcelain","glass","paper","ink")
if (-not $Variants) { $Variants = @("page0","page1","page2","page3","page4","page5","page6","page7","page9","note","new","refused","shortcuts","convert","keys","welcome","tray","tray-note","tray-new") }
foreach ($lang in $Languages) {
  foreach ($i in 0..3) {
    if ($OnlyMaterials -and $materials[$i] -notin $OnlyMaterials) { continue }
    foreach ($dark in @("light","dark")) {
      # Match the 4 English material/color combinations present in the ZIP.
      if ($lang -eq "en" -and $dark -ne (@("light","dark","light","dark")[$i])) { continue }
      foreach ($variant in $variants) {
        $args = @("reference","still",$materials[$i])
        if ($lang -eq "en") { $args += "en" }
        if ($dark -eq "dark") { $args += "dark" }
        if ($variant -like "tray*") { $args += "tray" }
        if ($variant -like "*note") { $args += "note" }
        if ($variant -eq "tray-new") { $args += "new" }
        if ($variant -match "^page[1-9]$" -or $variant -in @("new","refused","shortcuts","convert","keys","welcome","shortcuts-empty","shortcuts-edit","word-list")) { $args += $variant }

        # Reference glass main window uses opaque material; real desktop
        # transparency is tested separately and must not use this flag.
        if ($i -eq 1 -and $variant -notlike "tray*" -and -not $LiveGlass) { $args += "opaque" }
        $expected = switch ($variant) {
          "tray" { @(736,760) }
          "tray-note" { @(736,840) }
          "tray-new" { @(736,1000) }
          "convert" { @(1720,1120) }
          "keys" { @(840,500) }
          "welcome" { @(1280,1156) }
          default { @(880,1056) }
        }
        $name = "$i-$dark-$variant"
        $p = Start-Process -FilePath $exe -ArgumentList $args -WorkingDirectory ([IO.Path]::GetDirectoryName($exe)) -PassThru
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
          $old = [ScreenCaptureStage2]::SetThreadDpiAwarenessContext([IntPtr](-4))
          try {
            if ([ScreenCaptureStage2]::GetDpiForWindow($h) -ne 192) { throw "Not at 200% DPI: $name" }
            $r = New-Object ScreenCaptureStage2+RECT
            $pt = New-Object ScreenCaptureStage2+POINT
            if (-not [ScreenCaptureStage2]::GetClientRect($h,[ref]$r) -or -not [ScreenCaptureStage2]::ClientToScreen($h,[ref]$pt)) { throw "Client not found: $name" }
            $w=$r.right-$r.left; $height=$r.bottom-$r.top
            if ($w -ne $expected[0] -or $height -ne $expected[1]) { throw "Size mismatch ${name}: ${w}x${height}, expected $expected" }
            [uint32]$foregroundId=0
            [void][ScreenCaptureStage2]::GetWindowThreadProcessId([ScreenCaptureStage2]::GetForegroundWindow(),[ref]$foregroundId)
            if ($foregroundId -ne $p.Id) { throw "Sample is not foreground: $name" }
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
            $bmp = [Drawing.Bitmap]::new($w,$height)
            try {
              $g = [Drawing.Graphics]::FromImage($bmp)
              try { $g.CopyFromScreen($pt.x,$pt.y,0,0,[Drawing.Size]::new($w,$height)) }
              finally { $g.Dispose() }
              $bmp.Save("$root/anh-$lang/$name.png",[Drawing.Imaging.ImageFormat]::Png)
            } finally { $bmp.Dispose() }
            Write-Host "CAPTURED $lang/$name.png ($w x $height)"
          } finally { if ($old -ne [IntPtr]::Zero) { [void][ScreenCaptureStage2]::SetThreadDpiAwarenessContext($old) } }
        } finally {
          if (-not $p.HasExited) { Stop-Process -Id $p.Id; $p.WaitForExit() }
        }
      }
    }
  }
}
