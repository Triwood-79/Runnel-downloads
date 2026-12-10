# Manual desktop probe: inspect only sequence/format flags, never save an image.
[CmdletBinding()]
param([ValidateRange(5,45)][int]$MaxWaitSeconds = 45)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class ReservoirScreenshotProbe {
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] public static extern bool IsClipboardFormatAvailable(uint format);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern uint RegisterClipboardFormat(string name);
}
'@
$before = [ReservoirScreenshotProbe]::GetClipboardSequenceNumber()
$png = [ReservoirScreenshotProbe]::RegisterClipboardFormat('PNG')
Write-Output 'Select only the dedicated synthetic fixture. For cancellation test press Esc. No screenshot pixels will be read or saved by this probe.'
Start-Process -FilePath 'ms-screenclip:'
$timer = [Diagnostics.Stopwatch]::StartNew()
$newImage = $false
while ($timer.Elapsed.TotalSeconds -lt $MaxWaitSeconds) {
    if ([ReservoirScreenshotProbe]::GetClipboardSequenceNumber() -ne $before) {
        $newImage = [ReservoirScreenshotProbe]::IsClipboardFormatAvailable($png) -or
                    [ReservoirScreenshotProbe]::IsClipboardFormatAvailable(17) -or
                    [ReservoirScreenshotProbe]::IsClipboardFormatAvailable(8)
        if ($newImage) { break }
    }
    Start-Sleep -Milliseconds 100
}
[ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    windowsBuild = [Environment]::OSVersion.Version.Build
    newImageFormatDetected = $newImage
    sequenceChanged = ([ReservoirScreenshotProbe]::GetClipboardSequenceNumber() -ne $before)
    elapsedMilliseconds = $timer.ElapsedMilliseconds
    result = if ($newImage) { 'completion-image-format-detected' } else { 'cancel-or-timeout-needs-user-confirmation' }
    imageContentRead = $false
    imageSaved = $false
} | ConvertTo-Json
