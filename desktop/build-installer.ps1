#requires -Version 7.0
param([switch]$Sign)
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    $oldFlags = $env:RUSTFLAGS
    $oldTarget = $env:CARGO_TARGET_DIR
    $root = (Get-Item ..).FullName
    try {
        $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/build --remap-path-prefix=$root=/source"
        $env:CARGO_TARGET_DIR = Join-Path $PWD 'build/release-target'
        & .\build-rust.ps1
        python ../tools/rust_notices.py
        if ($LASTEXITCODE) { throw 'License inventory failed' }
    } finally { $env:RUSTFLAGS = $oldFlags; $env:CARGO_TARGET_DIR = $oldTarget }
    $version = (Get-Item dist/rust/MyMusic.exe).VersionInfo.ProductVersion
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Invalid version $version" }
    $iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "$([Environment]::GetFolderPath('ProgramFilesX86'))\Inno Setup 6\ISCC.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if (!$iscc) { throw 'Install Inno Setup 6 first' }
    & $iscc /Qp "/DAppVersion=$version" packaging/MyMusic.iss
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    Push-Location dist/rust
    try {
        $setup = 'MyMusic-Setup.exe'
        $files = @($setup, 'MyMusic.exe', 'THIRD-PARTY.txt')
        if ($Sign) {
            $key = [Security.Cryptography.CngKey]::Open('Holorigg.MyMusic.Release.v1')
            $rsa = [Security.Cryptography.RSACng]::new($key)
            try {
                $expected = [IO.File]::ReadAllBytes((Resolve-Path ../../rust/src/release-public.der))
                if ([Convert]::ToBase64String($rsa.ExportRSAPublicKey()) -cne [Convert]::ToBase64String($expected)) { throw 'Release key mismatch' }
                $hash = (Get-FileHash $setup).Hash.ToLowerInvariant()
                $message = [Text.Encoding]::UTF8.GetBytes("v$version" + [char]10 + $hash + [char]10)
                $signature = $rsa.SignData($message, 'SHA256', [Security.Cryptography.RSASignaturePadding]::Pkcs1)
                [IO.File]::WriteAllBytes((Join-Path $PWD "$setup.sig"),$signature)
                $files += "$setup.sig"
            } finally { $rsa.Dispose(); $key.Dispose() }
        }
        $files | ForEach-Object { (Get-FileHash $_).Hash.ToLowerInvariant() + '  ' + $_ } | Set-Content SHA256SUMS.txt -Encoding ascii
    } finally { Pop-Location }
} finally { Pop-Location }
