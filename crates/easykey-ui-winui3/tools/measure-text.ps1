# Inspect *actual* layout bounds exposed by the WinUI automation peers, not
# declared Canvas coordinates. Missing/unexposed TextBlocks are failures, not
# silently substituted with layout guesses. Text ink shapes still require pixels.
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
  if (!$r.IsEmpty) {[pscustomobject]@{label=$v.Name;x=($r.X-$ClientX)/$scale;y=($r.Y-$ClientY)/$scale;w=$r.Width/$scale;h=$r.Height/$scale;offscreen=$v.IsOffscreen}}
 } catch { Write-Warning "UIA element unavailable: $_" }
})
$hasReference=!!($Reference -and (Test-Path -LiteralPath $Reference -PathType Leaf))
$wanted=@(if($hasReference){Get-Content $Reference -Raw | ConvertFrom-Json | Where-Object {$_.role -eq 'Text' -and $_.label}})
$used=[System.Collections.Generic.HashSet[int]]::new()
$results=@(foreach($ref in $wanted) {
 $best=-1;$distance=[double]::PositiveInfinity
 for($i=0;$i -lt $observed.Count;$i++) {
  if ($used.Contains($i) -or $observed[$i].offscreen -or $observed[$i].label -cne $ref.label){continue}
  $dx=[math]::Abs($observed[$i].x-$ref.x);$dy=[math]::Abs($observed[$i].y-$ref.y)
  $d=$dx+$(if($HorizontalOnly){0}else{$dy})
  if($d -lt $distance){$distance=$d;$best=$i}
 }
 if($best -lt 0){[pscustomobject]@{reference=$ref;status='missing';actual=$null};continue}
 [void]$used.Add($best)
 $act=$observed[$best]
 $dx=[math]::Abs($act.x-$ref.x);$dy=[math]::Abs($act.y-$ref.y)
 $dw=[math]::Abs($act.w-$ref.w);$dh=[math]::Abs($act.h-$ref.h)
 $delta=[math]::Max($dx,$dw)
 if(!$HorizontalOnly){$delta=[math]::Max($delta,[math]::Max($dy,$dh))}
 [pscustomobject]@{reference=$ref;actual=$act;dx=$dx;dy=$dy;dw=$dw;dh=$dh;status=$(if($delta -le 0.5){'pass'}else{'mismatch'})}
})
$failed=@($results | Where-Object status -ne 'pass').Count
$status=if(!$hasReference -or !$wanted.Count){'reference unavailable'}elseif($failed){'mismatch'}else{'pass'}
[pscustomobject]@{status=$status;reference=$Reference;dpi=$Dpi;method='UIA exposed text bounds; not glyph ink';horizontalOnly=[bool]$HorizontalOnly;observed=$observed;results=$results;unmatched=@(for($i=0;$i -lt $observed.Count;$i++){if(!$used.Contains($i)){$observed[$i]}})} | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $Output
Write-Host "Text bounds: $($results.Count) labelled reference entries; $failed missing/mismatched. UIA peer coverage only."
