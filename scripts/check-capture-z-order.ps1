param([switch]$RequireReviewAbove)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @"
using System;using System.Runtime.InteropServices;using System.Text;
public static class OwnedCaptureWindows {
 [DllImport("user32.dll")] public static extern IntPtr GetTopWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h,uint cmd);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder s,int n);
}
"@
$fixturePath=[IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../target/debug/reservoir-desktop.exe'))
$app=@(Get-CimInstance Win32_Process -Filter "Name='reservoir-desktop.exe'"|Where-Object {$_.ExecutablePath -eq $fixturePath})
if($app.Count -ne 1){throw 'Expected exactly one owned dev process'}
$rows=@();$h=[OwnedCaptureWindows]::GetTopWindow([IntPtr]::Zero);$index=0
while($h -ne [IntPtr]::Zero -and $index -lt 3000){
 $ownerPid=[uint32]0;[void][OwnedCaptureWindows]::GetWindowThreadProcessId($h,[ref]$ownerPid)
 if($ownerPid -eq $app[0].ProcessId -and [OwnedCaptureWindows]::IsWindowVisible($h)){$title=[Text.StringBuilder]::new(120);[void][OwnedCaptureWindows]::GetWindowText($h,$title,120);$rows+=@{zOrder=$index;title=$title.ToString()}}
 $h=[OwnedCaptureWindows]::GetWindow($h,2);$index++
}
$review=$rows|Where-Object title -eq 'Runnel capture';$screen=$rows|Where-Object title -eq 'Runnel screenshot'
$above=($null -ne $review -and $null -ne $screen -and $review.zOrder -lt $screen.zOrder)
@{scope='Visible top-level windows of exact owned dev process only, lower zOrder is above';windows=$rows;reviewAboveScreenshot=$above}|ConvertTo-Json -Depth 5
if($RequireReviewAbove -and -not $above){exit 1}
