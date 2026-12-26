# Compare vertical centres and aligned edges, not UIA container dimensions.
# TextPattern range rectangles are preferred; fallback is an explicit layout proxy.
# Neither UIA proxy nor 100% diagnostics is a glyph/200% pixel verdict.
param(
 [Parameter(Mandatory)][IntPtr]$Handle,
 [Parameter(Mandatory)][int]$ClientX,
 [Parameter(Mandatory)][int]$ClientY,
 [Parameter(Mandatory)][int]$Dpi,
 [AllowEmptyString()][string]$Reference,
 [Parameter(Mandatory)][string]$Output,
 [switch]$HorizontalOnly
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=[System.Windows.Automation.AutomationElement]::FromHandle($Handle)
$raw=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
$scale=$Dpi/96.0
$observed=@(foreach($e in $raw) {
 try {
  $v=$e.Current
  if ($v.ControlType -ne [System.Windows.Automation.ControlType]::Text -or !$v.Name) {continue}
  $r=$v.BoundingRectangle
  $method='UIA container centre/edge proxy'
  $pattern=$null
  if($e.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern,[ref]$pattern)){
    try {
      $rects=@($pattern.DocumentRange.GetBoundingRectangles()|Where-Object {!$_.IsEmpty})
      if($rects.Count){
        $r=$rects[0]
        foreach($box in $rects|Select-Object -Skip 1){$r.Union($box)}
        $method='UIA TextPattern range centre/edge'
      }
    }catch{}
  }
  if (!$r.IsEmpty) {[pscustomobject]@{label=$v.Name;x=($r.X-$ClientX)/$scale;y=($r.Y-$ClientY)/$scale;w=$r.Width/$scale;h=$r.Height/$scale;offscreen=$v.IsOffscreen;method=$method}}
 } catch { Write-Warning "UIA element unavailable: $_" }
})
$hasReference=!!($Reference -and (Test-Path -LiteralPath $Reference -PathType Leaf))
$wanted=@(if($hasReference){Get-Content $Reference -Raw | ConvertFrom-Json | Where-Object {$_.role -eq 'Text' -and $_.label}})
$used=[System.Collections.Generic.HashSet[int]]::new()
$results=@(foreach($ref in $wanted) {
 $best=-1;$distance=[double]::PositiveInfinity
 for($i=0;$i -lt $observed.Count;$i++) {
  if ($used.Contains($i) -or $observed[$i].offscreen -or $observed[$i].label -cne $ref.label){continue}
  $o=$observed[$i]
  $dx=[math]::Abs(($o.x+$o.w/2)-($ref.x+$ref.w/2))
  $dy=[math]::Abs(($o.y+$o.h/2)-($ref.y+$ref.h/2))
  $d=$dx+$dy
  if($d -lt $distance){$distance=$d;$best=$i}
 }
 if($best -lt 0){[pscustomobject]@{reference=$ref;status='missing';actual=$null};continue}
 [void]$used.Add($best)
 $act=$observed[$best]
 # Reference JSON doesn't always declare text alignment. Preserve all three
 # anchor deltas and label the closest anchor as inferred, never measure width/height as error.
 $anchors=@(
   [pscustomobject]@{name='left';delta=($act.x-$ref.x)},
   [pscustomobject]@{name='centre';delta=($act.x+$act.w/2-$ref.x-$ref.w/2)},
   [pscustomobject]@{name='right';delta=($act.x+$act.w-$ref.x-$ref.w)}
 )
 $anchor=$anchors | Sort-Object {[math]::Abs($_.delta)} | Select-Object -First 1
 $dx=$anchor.delta
 $dy=$act.y+$act.h/2-$ref.y-$ref.h/2
 $dw=$act.w-$ref.w;$dh=$act.h-$ref.h
 $delta=[math]::Max([math]::Abs($dx),[math]::Abs($dy))
 $limit=if($Dpi -eq 96){1.0}else{0.5}
 [pscustomobject]@{reference=$ref;actual=$act;dx=$dx;dy=$dy;dw=$dw;dh=$dh;anchor=$anchor.name;anchors=$anchors;method=$act.method;status=$(if($delta -le $limit){'pass'}else{'mismatch'})}

})
$failed=@($results | Where-Object status -ne 'pass').Count
$status=if(!$hasReference -or !$wanted.Count){'reference unavailable'}elseif($failed){'mismatch'}else{'pass'}
[pscustomobject]@{status=$status;reference=$Reference;dpi=$Dpi;method='UIA TextPattern range or container centre/edge proxy; not glyph ink; aligned edge inferred';horizontalOnly=$false;observed=$observed;results=$results;unmatched=@(for($i=0;$i -lt $observed.Count;$i++){if(!$used.Contains($i)){$observed[$i]}})} | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $Output
Write-Host "Text bounds: $($results.Count) labelled reference entries; $failed missing/mismatched. Centre/edge proxy, not measured glyph ink."
