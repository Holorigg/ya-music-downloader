$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot 'rust')
try {
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $dir = Join-Path $PSScriptRoot 'dist\rust'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $exe = Join-Path $dir 'MyMusic.exe'
    $target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
    Copy-Item -LiteralPath (Join-Path $target 'release\my-music.exe') -Destination $exe
    Get-FileHash -LiteralPath $exe -Algorithm SHA256
} finally {
    Pop-Location
}
