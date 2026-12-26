$script:ShellPattern='\\EasyKey\\[2-9]\.\d+\.\d+\\EasyKey\.exe$'
# Private account transaction. Backup NEVER goes into benchmark output/ZIP.
$script:RecoveryDir=Join-Path $env:LOCALAPPDATA 'EasyKey-Window-Benchmark-Recovery'
$script:SettingsSubkey='Software\EasyKey2'
$script:RunSubkey='Software\Microsoft\Windows\CurrentVersion\Run'
$script:SettingsPath='HKCU:\Software\EasyKey2'
function Read-RegistryValues($subkey,[string[]]$names=$null) {
 $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($subkey)
 if(!$key){return [pscustomobject]@{exists=$false;values=@()}}
 try {
  $values=@(foreach($name in $key.GetValueNames()){
   if($null -ne $names -and $name -notin $names){continue}
   [pscustomobject]@{name=$name;kind=$key.GetValueKind($name).ToString();data=$key.GetValue($name,$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)}
  })
  [pscustomobject]@{exists=$true;values=$values}
 } finally {$key.Dispose()}
}
function Restore-RegistryValues($subkey,$backup,[string[]]$names=$null) {
 $key=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($subkey,$true)
 if(!$key -and $backup.exists){$key=[Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($subkey)}
 if(!$key){return}
 try {
  foreach($name in @($key.GetValueNames())){
   if($null -ne $names -and $name -notin $names){continue}
   if($name -notin @($backup.values|ForEach-Object name)){$key.DeleteValue($name,$false)}
  }
  foreach($v in $backup.values){
   $data=switch($v.kind){'DWord'{[int]$v.data};'QWord'{[long]$v.data};'Binary'{,[byte[]]$v.data};'None'{,[byte[]]$v.data};'MultiString'{,[string[]]$v.data};default{[string]$v.data}}
   $key.SetValue([string]$v.name,$data,[Microsoft.Win32.RegistryValueKind]$v.kind)
  }
  $empty=($key.ValueCount -eq 0 -and $key.SubKeyCount -eq 0)
 } finally {$key.Dispose()}
 if(!$backup.exists -and $empty){[Microsoft.Win32.Registry]::CurrentUser.DeleteSubKey($subkey,$false)}
}
function Stop-TestCopies($paths) {
 $currentSession=(Get-Process -Id $PID).SessionId
 $test=@(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.SessionId -eq $currentSession -and $_.Path -in $paths})
 if(!$test.Count){return}
 # Prefer the shell's own quit event. Force only known benchmark copies.
 try {$e=[Threading.EventWaitHandle]::OpenExisting('Local\EasyKey2-Quit');try{[void]$e.Set()}finally{$e.Dispose()}}catch{}
 foreach($p in $test){if(!$p.WaitForExit(5000)){Stop-Process -Id $p.Id -ErrorAction Stop;[void]$p.WaitForExit(5000)}}
}
function Restore-BenchmarkSettings {
 $snapshot=Join-Path $script:RecoveryDir 'state.clixml'
 if(!(Test-Path -LiteralPath $snapshot)){throw 'No complete benchmark recovery snapshot.'}
 $state=Import-Clixml -LiteralPath $snapshot
 Stop-TestCopies $state.testPaths
 if(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.SessionId -eq (Get-Process -Id $PID).SessionId -and $_.Path -match $script:ShellPattern}){throw 'Close the running EasyKey before restoring; recovery snapshot retained.'}
 Restore-RegistryValues $script:SettingsSubkey $state.settings
 Restore-RegistryValues $script:RunSubkey $state.run @('EasyKey2')
 $actualSettings=Read-RegistryValues $script:SettingsSubkey
 $actualRun=Read-RegistryValues $script:RunSubkey @('EasyKey2')
 foreach($pair in @(@($actualSettings,$state.settings),@($actualRun,$state.run))){
  $expectedJson=@($pair[1].values|Sort-Object name)|ConvertTo-Json -Depth 8 -Compress
  $actualJson=@($pair[0].values|Sort-Object name)|ConvertTo-Json -Depth 8 -Compress
  if($expectedJson -cne $actualJson){throw 'Registry restore verification failed; recovery retained.'}
 }
 $data=Join-Path $env:LOCALAPPDATA 'EasyKey'
 foreach($file in @('keyboard-v.ico','keyboard-e.ico','keyboard-v.new','keyboard-e.new')){
  $saved=Join-Path $script:RecoveryDir $file;$dest=Join-Path $data $file
  if(Test-Path -LiteralPath $saved){New-Item -ItemType Directory -Force $data|Out-Null;Copy-Item -LiteralPath $saved $dest -Force}
  elseif(Test-Path -LiteralPath $dest){Remove-Item -LiteralPath $dest -Force}
 }
 if(!$state.dataExists -and (Test-Path -LiteralPath $data) -and !(Get-ChildItem -LiteralPath $data -Force|Select-Object -First 1)){Remove-Item -LiteralPath $data}
 if($state.originalExe){Start-Process -FilePath $state.originalExe -ArgumentList $state.originalArg}
 Remove-Item -LiteralPath $script:RecoveryDir -Recurse -Force
 Write-Host 'Original EasyKey settings restored; private backup removed.'
}
function Start-BenchmarkSettings($paths) {
 if(Test-Path -LiteralPath $script:RecoveryDir){throw 'Unfinished benchmark recovery exists. Run run-measure.ps1 -Recover first.'}
 $currentSession=(Get-Process -Id $PID).SessionId
 $running=@(Get-Process EasyKey -ErrorAction SilentlyContinue|Where-Object {$_.SessionId -eq $currentSession -and $_.Path -match $script:ShellPattern})
 $originalExe=$null;$originalArg='--tray'
 if($running.Count -gt 1){throw 'Close multiple EasyKey instances first.'}
 if($running.Count){
  $originalExe=$running[0].Path
  if(!$originalExe -or $originalExe -notmatch '(?i)\\EasyKey\\[0-9]+\.[0-9]+\.[0-9]+\\EasyKey\.exe$' -or $originalExe -in $paths){throw 'Existing executable is not a recognized installed EasyKey; close it first.'}
  if($running[0].MainWindowHandle -ne [IntPtr]::Zero){$originalArg='--settings'}
  $e=[Threading.EventWaitHandle]::OpenExisting('Local\EasyKey2-Quit')
  try{[void]$e.Set()}finally{$e.Dispose()}
  if(!$running[0].WaitForExit(15000)){throw 'EasyKey did not quit gracefully. No settings changed.'}
 }
 try {
  New-Item -ItemType Directory $script:RecoveryDir|Out-Null
  $data=Join-Path $env:LOCALAPPDATA 'EasyKey'
  foreach($file in @('keyboard-v.ico','keyboard-e.ico','keyboard-v.new','keyboard-e.new')){
   $src=Join-Path $data $file
   if(Test-Path -LiteralPath $src){Copy-Item -LiteralPath $src $script:RecoveryDir}
  }
  $state=[pscustomobject]@{settings=(Read-RegistryValues $script:SettingsSubkey);run=(Read-RegistryValues $script:RunSubkey @('EasyKey2'));dataExists=(Test-Path -LiteralPath $data);originalExe=$originalExe;originalArg=$originalArg;testPaths=$paths}
  $state|Export-Clixml -LiteralPath (Join-Path $script:RecoveryDir 'state.tmp')
  Move-Item -LiteralPath (Join-Path $script:RecoveryDir 'state.tmp') -Destination (Join-Path $script:RecoveryDir 'state.clixml')
 } catch {
  if(!(Test-Path -LiteralPath (Join-Path $script:RecoveryDir 'state.clixml')) -and (Test-Path -LiteralPath $script:RecoveryDir)){Remove-Item -LiteralPath $script:RecoveryDir -Recurse -Force}
  if($originalExe){Start-Process -FilePath $originalExe -ArgumentList $originalArg}
  throw
 }
 # Baseline and trial receive the same clean controlled settings, not the
 # person's shortcut words or preferences. Remove one-time installer choices.
 if(!(Test-Path -LiteralPath $script:SettingsPath)){New-Item $script:SettingsPath|Out-Null}
 Remove-ItemProperty $script:SettingsPath -Name SetupMaterial,SetupStartWithWindows,PassThrough,PassThroughFor -ErrorAction SilentlyContinue
 $config=@{schema_version=1;material='paper';season='none';color_mode='light';ui_language='vi';mode='v';default_mode='v';tray_icon=$true;only_two_modes=$false;auto_update=$false;start_with_windows=$false;onboarding_completed=$true;run_as_admin=$false;per_app_mode=$false;private_words=$false;learn_corrections=$false;choose_keyboard=$false;switch_notice=$false;warn_other_ime=$false;shortcuts_enabled=$false;input_method='telex';encoding='unicode';default_encoding='unicode'}
 $config|ConvertTo-Json -Compress
}
