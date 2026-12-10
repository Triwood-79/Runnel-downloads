$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'project-tools.ps1')
$cliVersion = (Get-Content -LiteralPath (Join-Path $repoRoot 'apps/desktop/node_modules/@tauri-apps/cli/package.json') -Raw | ConvertFrom-Json).version
if ($cliVersion -ne '2.12.2') { throw 'Revalidate the identity-preserving NSIS template before changing Tauri CLI version.' }

# Keep the packaging build separate from the executable the user may have open.
$originalTarget = $env:CARGO_TARGET_DIR
$originalFlags = $env:CARGO_ENCODED_RUSTFLAGS
$separator = [char]31
$releaseTarget = Join-Path $repoRoot 'target/public-release'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$flags = @(if ($originalFlags) { $originalFlags -split $separator } else { $env:RUSTFLAGS -split '\s+' | Where-Object { $_ } })
$roots = [ordered]@{
    (Join-Path $env:USERPROFILE '.') = '/runnel-build/home'
    $repoRoot = '/runnel-build/source'
    $cargoHome = '/runnel-build/cargo'
    $releaseTarget = '/runnel-build/target'
}
foreach ($entry in $roots.GetEnumerator()) {
    $localPath = [IO.Path]::GetFullPath($entry.Key)
    $pathForms = @($localPath, $localPath.Replace('\', '/')) | Select-Object -Unique
    foreach ($form in $pathForms) {
        $flags += "--remap-path-prefix=$form=$($entry.Value)"
    }
}

Push-Location (Join-Path $repoRoot 'apps/desktop')
try {
    $env:CARGO_TARGET_DIR = $releaseTarget
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join $separator
    & node (Join-Path $repoRoot 'apps/desktop/node_modules/@tauri-apps/cli/tauri.js') build --bundles nsis '--' --locked --offline
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    $payload = Join-Path $releaseTarget 'release/reservoir-desktop.exe'
    & node (Join-Path $repoRoot 'scripts/verify-release-privacy.cjs') $payload
    if ($LASTEXITCODE) { throw 'The bundled executable failed its privacy check' }
} finally {
    $env:CARGO_TARGET_DIR = $originalTarget
    $env:CARGO_ENCODED_RUSTFLAGS = $originalFlags
    Pop-Location
}
