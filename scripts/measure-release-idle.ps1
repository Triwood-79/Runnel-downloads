# Build with the same ignored configuration before running this probe.
# Every comparison uses a fresh resourcecheck identity; existing data is never deleted.
[CmdletBinding()]
param(
 [string]$ConfigPath = "artifacts/performance/tauri-resource-check.json",
 [string]$ReportPath = "docs/evidence/m2-release-idle.json"
)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$exe=Join-Path $repo 'target/release/reservoir-desktop.exe'
$configPath=[IO.Path]::GetFullPath((Join-Path $repo $ConfigPath))
$dest=[IO.Path]::GetFullPath((Join-Path $repo $ReportPath))
if(-not $dest.StartsWith(($repo+[IO.Path]::DirectorySeparatorChar),[StringComparison]::OrdinalIgnoreCase)){throw 'Report must stay inside the checkout'}
if(Test-Path -LiteralPath $dest){throw 'Choose a new report path; preserve previous measurements'}
$config=Get-Content -LiteralPath $configPath -Raw | ConvertFrom-Json
if($config.identifier -notmatch '^com\.placeholder\.reservoir\.resourcecheck(?:\.[a-z0-9]+)*$'){throw 'Expected isolated release build configuration'}
$data=Join-Path ([Environment]::GetFolderPath('ApplicationData')) $config.identifier
if(Test-Path -LiteralPath (Join-Path $data 'reservoir.db')){throw 'Use a fresh isolated release identity; do not measure an existing database'}
if(Get-Process reservoir-desktop -ErrorAction SilentlyContinue){throw 'Stop the known owned dev process before the release probe'}
Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue
Remove-Item Env:RESERVOIR_TEST_DATA_DIR -ErrorAction SilentlyContinue
$report=[ordered]@{timestamp=(Get-Date -Format o);machine=$env:COMPUTERNAME;identity=$config.identifier;scope='Release build with dedicated empty app identity; all windows hidden via --autostart; no app connection to CDP/Vite; no fixtures, no autostart setting change. Includes owned WebView process tree.';executableSha256=(Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant();samples=@();productionPerformanceAccepted=$false}
$appProcess=$null
try{
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $appProcess=Start-Process -FilePath $exe -ArgumentList '--autostart' -WindowStyle Hidden -PassThru
 $initialized=$false
 while($timer.Elapsed.TotalSeconds -lt 15){
  if($appProcess.HasExited){throw 'Release process exited unexpectedly'}
  $logs=@(Get-ChildItem -LiteralPath (Join-Path $data 'logs') -Filter 'app*log*' -File -ErrorAction SilentlyContinue)
  if($logs | Where-Object {Select-String -LiteralPath $_.FullName -SimpleMatch 'desktop initialized' -Quiet}){$initialized=$true;break}
  Start-Sleep -Milliseconds 50
 }
 $report.nativeInitializationObservedMs=$timer.Elapsed.TotalMilliseconds
 $report.nativeInitializationObserved=$initialized
 if(-not $initialized){throw "Expected isolated release did not initialize in time; rebuild with the selected configuration"}
 foreach($seconds in @(5,15,30)){
  while($timer.Elapsed.TotalSeconds -lt $seconds){Start-Sleep -Milliseconds 100}
  $all=Get-CimInstance Win32_Process
  $ids=[Collections.Generic.HashSet[int]]::new();[void]$ids.Add($appProcess.Id)
  do{$changed=$false;foreach($p in $all){if($ids.Contains([int]$p.ParentProcessId) -and $ids.Add([int]$p.ProcessId)){$changed=$true}}}while($changed)
  $rows=@(foreach($n in $ids){$p=Get-Process -Id $n -ErrorAction SilentlyContinue;if($p){
   $role='browser';$metadata=$all|Where-Object ProcessId -EQ $n
   if($n -eq $appProcess.Id){$role='native'}elseif($metadata.CommandLine -match '--type=([a-z-]+)'){$role=$Matches[1]}
   [pscustomobject]@{pid=$n;name=$p.ProcessName;role=$role;workingSet=$p.WorkingSet64;privateBytes=$p.PrivateMemorySize64;root=($n -eq $appProcess.Id)}
  }})
  $report.samples+=@{elapsedSeconds=$timer.Elapsed.TotalSeconds;processCount=$rows.Count;processes=$rows;root=$rows|Where-Object root;workingSetTotal=($rows|Measure-Object workingSet -Sum).Sum;privateBytesTotal=($rows|Measure-Object privateBytes -Sum).Sum}
 }
 $last=$report.samples[-1]
 $report.idleBelow120DecimalMB=($last.privateBytesTotal -lt 120000000)
 $report.workingSetCaveat='Summed working sets can double-count shared pages. Private bytes are committed private process memory, not unique resident memory.'
 $report.startupCaveat='Native initialization log is not first fully painted interactive window, and filesystem/runtime caches were not cleared. This is not a cold-start acceptance result.'
 $report.passed=$initialized
}catch{$report.passed=$false;$report.error=$_.Exception.Message;throw}finally{
 if($appProcess -and -not $appProcess.HasExited){Stop-Process -Id $appProcess.Id -ErrorAction SilentlyContinue; $appProcess.WaitForExit(5000)|Out-Null}
 $report|ConvertTo-Json -Depth 7|Set-Content -LiteralPath $dest -Encoding utf8
 $report|ConvertTo-Json -Depth 7
}
