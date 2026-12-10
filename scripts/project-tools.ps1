$repoRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..'))
$nodeEvidence = Join-Path $repoRoot 'docs/evidence/m1-node-local-install.json'
if (Test-Path -LiteralPath $nodeEvidence) {
    $nodeRecord = Get-Content -LiteralPath $nodeEvidence -Raw | ConvertFrom-Json
    $localNode = Join-Path $repoRoot $nodeRecord.installedLocation
    if (Test-Path -LiteralPath (Join-Path $localNode 'node.exe')) { $env:PATH = $localNode + ';' + $env:PATH }
}
$localDeny = Join-Path $repoRoot 'artifacts/tools/cargo-deny/bin'
if (Test-Path -LiteralPath (Join-Path $localDeny 'cargo-deny.exe')) { $env:PATH = $localDeny + ';' + $env:PATH }
$env:PATH = (Join-Path $env:USERPROFILE '.cargo/bin') + ';' + $env:PATH
$nodeVersion = & node -p 'process.versions.node'
if ($LASTEXITCODE -ne 0 -or $nodeVersion -notmatch '^24\.') { throw 'Use the approved project-local Node24 LTS or configure Node24 on this computer first.' }
