[CmdletBinding()]
param([switch]$DoNotCopy)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$folder = Join-Path $root 'artifacts\paste-fixtures'
[IO.Directory]::CreateDirectory($folder) | Out-Null
$files = New-Object Collections.Specialized.StringCollection
$colors = @([Drawing.Color]::CornflowerBlue, [Drawing.Color]::SeaGreen, [Drawing.Color]::Coral)
for ($index = 1; $index -le 3; $index++) {
    $file = Join-Path $folder ('Reservoir-M0-' + $index + '.png')
    $bitmap = New-Object Drawing.Bitmap 160, 100
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $font = New-Object Drawing.Font 'Arial', 14
    try {
        $graphics.Clear($colors[$index - 1])
        $graphics.DrawString(('M0 image ' + $index), $font, [Drawing.Brushes]::White, 12, 35)
        $bitmap.Save($file, [Drawing.Imaging.ImageFormat]::Png)
    } finally { $font.Dispose(); $graphics.Dispose(); $bitmap.Dispose() }
    $files.Add($file) | Out-Null
}
if (-not $DoNotCopy) {
    [Windows.Forms.Clipboard]::SetFileDropList($files)
    Write-Output 'Three synthetic PNG files copied as CF_HDROP. Paste into the test client and check three attachments appear. No upload or message has been sent.'
} else { Write-Output 'Three generated fixture PNG files prepared; clipboard not changed.' }
