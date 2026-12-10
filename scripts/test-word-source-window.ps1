$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
. (Join-Path $PSScriptRoot '../apps/desktop/src-tauri/resources/scripts/word_info.ps1') -WindowGuardOnly
Add-Type -AssemblyName System.Windows.Forms
$form=New-Object System.Windows.Forms.Form
$child=New-Object System.Windows.Forms.TextBox
$other=New-Object System.Windows.Forms.Form
$checks=@()
function Assert-WindowGuard([string]$Name,[bool]$Actual,[bool]$Expected) {
  if ($Actual -ne $Expected) { throw ('Window identity regression: '+$Name) }
  $script:checks += [ordered]@{name=$Name;passed=$true}
}
try {
  $form.Controls.Add($child)
  $root=[long]$form.Handle; $nested=[long]$child.Handle; $unrelated=[long]$other.Handle
  Assert-WindowGuard 'Exact owned top-level HWND accepted' (Test-ReservoirSourceWindow $root $root) $true
  Assert-WindowGuard 'Owned document child accepted under exact source root' (Test-ReservoirSourceWindow $nested $root) $true
  Assert-WindowGuard 'Unrelated root rejected' (Test-ReservoirSourceWindow $nested $unrelated) $false
  Assert-WindowGuard 'A child is never accepted as the expected foreground root' (Test-ReservoirSourceWindow $root $nested) $false
  Assert-WindowGuard 'Null actual rejected' (Test-ReservoirSourceWindow 0 $root) $false
  Assert-WindowGuard 'Null expected rejected' (Test-ReservoirSourceWindow $nested 0) $false
  Assert-WindowGuard 'Identical program image accepted ignoring case' (Test-ReservoirSourceImage 'C:\Fixture\wps.exe' 'c:\fixture\WPS.EXE') $true
  Assert-WindowGuard 'Same filename in different location rejected' (Test-ReservoirSourceImage 'C:\Fixture\wps.exe' 'C:\Other\wps.exe') $false
  Assert-WindowGuard 'Missing actual image rejected' (Test-ReservoirSourceImage '' 'C:\Fixture\wps.exe') $false
  Assert-WindowGuard 'Missing expected image rejected' (Test-ReservoirSourceImage 'C:\Fixture\wps.exe' '') $false
  $child.Dispose()
  Assert-WindowGuard 'Disposed child rejected' (Test-ReservoirSourceWindow $nested $root) $false
  [ordered]@{timestamp=[DateTimeOffset]::Now.ToString('o');machine=$env:COMPUTERNAME;scope='Hidden owned Windows Forms handles only; no Office document, clipboard, real title or path read';passed=$true;checks=$checks}|ConvertTo-Json -Depth 5
} finally { $other.Dispose(); $form.Dispose() }
