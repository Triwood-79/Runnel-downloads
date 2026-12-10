$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'project-tools.ps1')
Push-Location $repoRoot
try { & pnpm tauri dev; if ($LASTEXITCODE) { throw 'Desktop development launch failed' } } finally { Pop-Location }
