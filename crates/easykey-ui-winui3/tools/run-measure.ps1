# One command from extracted artifact: pwsh -File .\run-measure.ps1
# Run with an interactive desktop, no elevation unless trace access requires it.
param([switch]$Recover,[switch]$CiProbe,[ValidateRange(1,5)][int]$Runs=5,[string]$OutputDir)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/measure-settings.ps1"
if($Recover){Restore-BenchmarkSettings;exit 0}
if(!$OutputDir){$OutputDir=Join-Path $PSScriptRoot ('results-'+(Get-Date -Format 'yyyyMMdd-HHmmss'))}
$OutputDir=[IO.Path]::GetFullPath($OutputDir)
if(Test-Path -LiteralPath $OutputDir){throw 'Output directory must be new.'}
$hashes=@(Get-Content "$PSScriptRoot/hashes.json" -Raw|ConvertFrom-Json)
foreach($file in @('baseline/EasyKey.exe','winui/EasyKey.exe','PresentMon.exe')){
 $expected=@($hashes|Where-Object {($_.File.Replace([char]92,[char]47)) -eq $file})
 if($expected.Count -ne 1 -or (Get-FileHash (Join-Path $PSScriptRoot $file)).Hash -ne $expected[0].Hash){throw "Missing or changed benchmark executable: $file"}
}
New-Item -ItemType Directory $OutputDir|Out-Null
try {
 & "$PSScriptRoot/measure-gate.ps1" -BaselineExe "$PSScriptRoot/baseline/EasyKey.exe" -TrialExe "$PSScriptRoot/winui/EasyKey.exe" -PresentMonExe "$PSScriptRoot/PresentMon.exe" -OutputDir $OutputDir -Runs $Runs -CiProbe:$CiProbe
} catch {
 $_.ToString() | Set-Content -Encoding utf8 "$OutputDir/error.txt"
 throw
} finally {
 if(Test-Path -LiteralPath $OutputDir){
  $zip="$OutputDir.zip"
  Compress-Archive -Path "$OutputDir/*" -DestinationPath $zip -Force
  Write-Host "Results (no private backup): $zip"
 }
}
