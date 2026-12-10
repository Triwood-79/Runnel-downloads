$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'project-tools.ps1')
Push-Location $repoRoot
try {
    & pnpm install --frozen-lockfile
    if ($LASTEXITCODE) { throw 'Dependency installation failed' }
    & pnpm build
    if ($LASTEXITCODE) { throw 'Frontend build failed' }
    & node scripts/test-source-titles.cjs
    if ($LASTEXITCODE) { throw 'Source-title regression check failed' }
    & pnpm run licenses
    if ($LASTEXITCODE) { throw 'Frontend license check failed' }
    & cargo test --workspace --locked
    if ($LASTEXITCODE) { throw 'Rust tests failed' }
    & cargo deny check licenses bans sources
    if ($LASTEXITCODE) { throw 'Rust dependency policy failed' }
} finally { Pop-Location }
