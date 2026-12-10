[CmdletBinding()]
param(
    [ValidateSet('debug', 'release')][string]$Configuration = 'debug',
    [switch]$Check
)
$ErrorActionPreference = 'Stop'
$checkoutRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$executable = Join-Path $checkoutRoot "target/$Configuration/reservoir-desktop.exe"
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw "Build the $Configuration desktop executable before opening the normal application."
}
# Packaged hosts can virtualize AppData for child processes. Use Explorer's
# ordinary user context, matching the taskbar shortcut; never silently fall back.
$shell = New-Object -ComObject Shell.Application
$desktopHandle = 0
$desktop = $shell.Windows().FindWindowSW(0, 0, 8, [ref]$desktopHandle, 1)
if ($null -eq $desktop) { throw 'Explorer desktop is unavailable; normal launch was not attempted.' }
if ($Check) {
    [pscustomobject]@{ ready = $true; configuration = $Configuration; launchContext = 'Explorer'; dataModified = $false }
    return
}
$desktop.Document.Application.ShellExecute($executable, '', $checkoutRoot, 'open', 1)
