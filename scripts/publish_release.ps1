<#
.SYNOPSIS
    Đồng bộ phiên bản MinKey (Cargo.toml, package.json, src-tauri/tauri.conf.json),
    commit, gắn tag vX.Y.Z và đẩy lên GitHub để GitHub Actions tự build + ký Ed25519 + phát hành Release.
.EXAMPLE
    .\scripts\publish_release.ps1 -Version 0.3.0
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root

try {
    Write-Host "Updating version to $Version across Cargo.toml, package.json, and src-tauri/tauri.conf.json..." -ForegroundColor Cyan

    # 1. Cargo.toml ([workspace.package] version)
    $cargoPath = Join-Path $Root "Cargo.toml"
    $cargo = Get-Content $cargoPath -Raw
    $cargo = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1)
    Set-Content -Path $cargoPath -Value $cargo -NoNewline -Encoding UTF8

    # 2. package.json
    $pkgPath = Join-Path $Root "package.json"
    $pkg = Get-Content $pkgPath -Raw
    $pkg = [regex]::Replace($pkg, '"version"\s*:\s*"[^"]+"', "`"version`": `"$Version`"", 1)
    Set-Content -Path $pkgPath -Value $pkg -NoNewline -Encoding UTF8

    # 3. src-tauri/tauri.conf.json
    $tauriPath = Join-Path $Root "src-tauri\tauri.conf.json"
    $tauri = Get-Content $tauriPath -Raw
    $tauri = [regex]::Replace($tauri, '"version"\s*:\s*"[^"]+"', "`"version`": `"$Version`"", 1)
    Set-Content -Path $tauriPath -Value $tauri -NoNewline -Encoding UTF8

    Write-Host "Running quick verification (typecheck + cargo test)..." -ForegroundColor Cyan
    pnpm run typecheck
    cargo test --lib --tests

    git add Cargo.toml Cargo.lock package.json src-tauri/tauri.conf.json
    git commit -m "release: bump version to v$Version"
    git tag "v$Version"
    git push origin main
    git push origin "v$Version"

    Write-Host ""
    Write-Host "Done! GitHub Actions is now building, signing, and publishing MinKey v$Version!" -ForegroundColor Green
    Write-Host "Watch workflow: https://github.com/pqminh-4/MinKey/actions" -ForegroundColor Cyan
}
finally {
    Pop-Location
}
