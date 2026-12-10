[CmdletBinding(SupportsShouldProcess)]
param([Parameter(Mandatory)][ValidatePattern('^[a-p]{32}$')][string]$ExtensionId,[string]$Executable,[switch]$Remove)
$ErrorActionPreference='Stop'
$repo=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
if(-not $Executable){$Executable=Join-Path $repo 'target/debug/reservoir-desktop.exe'}
$exe=[IO.Path]::GetFullPath($Executable)
$target=[IO.Path]::GetFullPath((Join-Path $repo 'target'))+[IO.Path]::DirectorySeparatorChar
if(-not $exe.StartsWith($target,[StringComparison]::OrdinalIgnoreCase) -or [IO.Path]::GetFileName($exe) -ne 'reservoir-desktop.exe'){throw 'Use this checkout target executable.'}
if(-not (Test-Path -LiteralPath $exe -PathType Leaf)){throw 'Build the desktop executable first.'}
$directory=Join-Path $repo 'artifacts/browser-bridge'
$manifest=Join-Path $directory 'host-manifest.json'
$keys=@('HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.reservoir.capture','HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\com.reservoir.capture')
foreach($key in $keys){
 if(Test-Path -LiteralPath $key){
  $existing=(Get-Item -LiteralPath $key).GetValue('')
  if($existing -ne $manifest){throw 'A different Runnel browser host is registered. No changes made.'}
 }
}
if($Remove){
 foreach($key in $keys){if((Test-Path -LiteralPath $key) -and $PSCmdlet.ShouldProcess($key,'Remove this checkout native host registration')){Remove-Item -LiteralPath $key}}
 Write-Output 'Removed only this checkout browser registrations; extension and captured data remain.'
 exit
}
if($PSCmdlet.ShouldProcess('Current-user Chrome and Edge native messaging','Register the local Runnel executable')){
 [IO.Directory]::CreateDirectory($directory)|Out-Null
 $record=[ordered]@{name='com.reservoir.capture';description='Runnel local capture bridge';path=$exe;type='stdio';allowed_origins=@("chrome-extension://$ExtensionId/")}
 [IO.File]::WriteAllText($manifest,($record|ConvertTo-Json -Depth 4),[Text.UTF8Encoding]::new($false))
 foreach($key in $keys){New-Item -Path $key -Force|Out-Null;Set-Item -LiteralPath $key -Value $manifest}
 Write-Output 'Registered for this Windows user. Keep Runnel open; right-click collection still requires green-check confirmation.'
}
