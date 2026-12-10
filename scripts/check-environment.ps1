[CmdletBinding()]
param([string]$ReportPath)
$ErrorActionPreference = 'Stop'

function Read-ToolVersion([string]$Name, [string]$Argument) {
    $command = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $command) { return [ordered]@{ available = $false; version = $null } }
    try {
        $version = (& $command.Source $Argument 2>&1 | Out-String).Trim()
        return [ordered]@{ available = ($LASTEXITCODE -eq 0); version = $version }
    } catch { return [ordered]@{ available = $false; version = $null; error = $_.Exception.Message } }
}

$tools = [ordered]@{}
foreach ($name in @('rustc', 'cargo', 'node', 'pnpm', 'git')) {
    $tools[$name] = Read-ToolVersion $name '--version'
}
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$cpp = $false
if (Test-Path -LiteralPath $vswhere) {
    $installation = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $cpp = -not [string]::IsNullOrWhiteSpace(($installation | Out-String))
}
$webview = @()
foreach ($root in @('C:\Program Files (x86)\Microsoft\EdgeWebView\Application', 'C:\Program Files\Microsoft\EdgeWebView\Application')) {
    if (Test-Path -LiteralPath $root) {
        $webview += @(Get-ChildItem -LiteralPath $root -Directory | Where-Object Name -Match '^\d+\.' | Select-Object -ExpandProperty Name)
    }
}
$nodeMajor = 0
if ($tools.node.available -and $tools.node.version -match '^v(\d+)\.') { $nodeMajor = [int]$Matches[1] }
$report = [ordered]@{
    timestamp = [DateTimeOffset]::Now.ToString('o')
    computer = $env:COMPUTERNAME
    architecture = $env:PROCESSOR_ARCHITECTURE
    windowsBuild = [Environment]::OSVersion.Version.Build
    tools = $tools
    cppBuildToolsDetected = $cpp
    windowsSdk = 'Not individually verified; verify after installing the C++ workload.'
    webview2Versions = $webview
    nodeLtsCandidate = ($nodeMajor -gt 0 -and $nodeMajor % 2 -eq 0)
    nodeLtsNote = 'An even major is only a candidate, not proof of an actively supported LTS release.'
    nativeBuildPrerequisitesDetected = ($tools.rustc.available -and $tools.cargo.available -and $cpp -and $webview.Count -gt 0)
}
$json = $report | ConvertTo-Json -Depth 8
if ($ReportPath) {
    $destination = [IO.Path]::GetFullPath($ReportPath)
    $repo = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
    if (-not $destination.StartsWith($repo + '\', [StringComparison]::OrdinalIgnoreCase)) { throw 'Report must remain inside this checkout.' }
    [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($destination)) | Out-Null
    [IO.File]::WriteAllText($destination, $json, [Text.UTF8Encoding]::new($false))
}
$json
