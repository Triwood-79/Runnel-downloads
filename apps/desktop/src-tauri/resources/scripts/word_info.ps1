param([ValidateSet('Word','WPS')][string]$Application='Word',[long]$ExpectedWindow,[switch]$WindowGuardOnly)
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
# WPS reports a document child HWND rather than the foreground top-level HWND.
# Accept only a live child of that exact top-level window in the same process or exact executable image.
if (-not ('ReservoirSourceWindow' -as [type])) {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class ReservoirSourceWindow {
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
  [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
}
"@
}
function Test-ReservoirSourceImage([string]$Actual, [string]$Expected) {
  return -not [string]::IsNullOrEmpty($Actual) -and -not [string]::IsNullOrEmpty($Expected) -and [string]::Equals($Actual,$Expected,[StringComparison]::OrdinalIgnoreCase)
}
function Test-ReservoirSourceWindow([long]$Actual, [long]$Expected) {
  if ($Actual -eq 0 -or $Expected -eq 0) { return $false }
  $actualHandle=[IntPtr]$Actual; $expectedHandle=[IntPtr]$Expected
  if (-not [ReservoirSourceWindow]::IsWindow($actualHandle) -or -not [ReservoirSourceWindow]::IsWindow($expectedHandle)) { return $false }
  # Expected is captured from the native foreground, never a COM-selected tab.
  if ([ReservoirSourceWindow]::GetAncestor($expectedHandle,2) -ne $expectedHandle) { return $false }
  if ([ReservoirSourceWindow]::GetAncestor($actualHandle,2) -ne $expectedHandle) { return $false }
  [uint32]$actualPid=0; [uint32]$expectedPid=0
  [ReservoirSourceWindow]::GetWindowThreadProcessId($actualHandle,[ref]$actualPid)|Out-Null
  [ReservoirSourceWindow]::GetWindowThreadProcessId($expectedHandle,[ref]$expectedPid)|Out-Null
  if ($actualPid -eq 0 -or $expectedPid -eq 0) { return $false }
  if ($actualPid -eq $expectedPid) { return $true }
  # WPS can host its document child in a different process of the SAME binary.
  # A matching process name alone is insufficient; unknown/different images fail closed.
  try {
    $actualImage=(Get-Process -Id $actualPid -ErrorAction Stop).Path
    $expectedImage=(Get-Process -Id $expectedPid -ErrorAction Stop).Path
    return Test-ReservoirSourceImage $actualImage $expectedImage
  } catch { return $false }
}
# Identity-only local regression seam: never attach to Office or read a document.
if ($WindowGuardOnly) { return }
$word=$null
try {
  $id=if($Application -eq 'WPS'){'KWPS.Application'}else{'Word.Application'}
  $word=[Runtime.InteropServices.Marshal]::GetActiveObject($id)
  if (-not (Test-ReservoirSourceWindow ([long]$word.ActiveWindow.Hwnd) $ExpectedWindow)) { exit 3 }
  $document=$word.ActiveDocument;$selection=$word.Selection
  $file=[string]$document.FullName;$page=[string]$selection.Information(3)
  $paragraphs=$document.Range(0,$selection.Range.Start).Paragraphs
  $heading='';$examined=0
  for($i=$paragraphs.Count;$i -ge 1 -and $examined -lt 300;$i--){
    $p=$paragraphs.Item($i);$examined++
    if($p.OutlineLevel -lt 10){$heading=$p.Range.Text.Trim();break}
  }
  if (-not (Test-ReservoirSourceWindow ([long]$word.ActiveWindow.Hwnd) $ExpectedWindow)) { exit 3 }
  [ordered]@{file=$file;page=$page;section=$heading} | ConvertTo-Json -Compress
} catch { exit 2 }
finally {
  # Never close, save, activate, or quit the user's document/application.
  if($word){try{[Runtime.InteropServices.Marshal]::ReleaseComObject($word)|Out-Null}catch{}}
}
