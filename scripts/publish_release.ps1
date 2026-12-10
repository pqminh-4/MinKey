<#
.SYNOPSIS
    Đồng bộ phiên bản MinKey (Cargo.toml, Cargo.lock, README.md & bộ ảnh thương hiệu NSIS),
    kiểm thử đầy đủ (clippy + cargo test), commit, gắn tag vX.Y.Z và đẩy lên GitHub
    để GitHub Actions tự build Native Rust + đóng gói NSIS/Portable + ký Ed25519 + phát hành Release.
.EXAMPLE
    .\scripts\publish_release.ps1 -Version 0.5.0
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$Utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Invoke-Checked {
    param(
        [Parameter(Mandatory = $true)][string]$FilePath,
        [Parameter(Mandatory = $true)][string[]]$Arguments
    )
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "Command failed with exit code ${LASTEXITCODE}: $FilePath $($Arguments -join ' ')"
    }
}

function Read-Utf8Text {
    param([Parameter(Mandatory = $true)][string]$Path)
    [System.IO.File]::ReadAllText($Path, $Utf8NoBom)
}

function Write-Utf8NoBom {
    param(
        [Parameter(Mandatory = $true)][string]$Path,
        [Parameter(Mandatory = $true)][string]$Content
    )
    [System.IO.File]::WriteAllText($Path, $Content, $Utf8NoBom)
}

Push-Location $Root
try {
    $branch = (git rev-parse --abbrev-ref HEAD).Trim()
    if ($LASTEXITCODE -ne 0) { throw "Failed to determine git branch." }
    if ($branch -ne "main") {
        throw "Must run publish_release.ps1 from 'main' branch (current: '$branch')."
    }

    $dirty = (git status --porcelain)
    if ($LASTEXITCODE -ne 0) { throw "Failed to check git status." }
    if ($dirty) {
        throw "Working tree is not clean. Commit or stash pending changes before publishing a release."
    }

    Write-Host "Updating version to $Version across Cargo.toml, README.md, and NSIS brand assets..." -ForegroundColor Cyan

    # 1. Cargo.toml ([workspace.package] version)
    $cargoPath = Join-Path $Root "Cargo.toml"
    $cargo = Read-Utf8Text -Path $cargoPath
    $cargo = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1)
    Write-Utf8NoBom -Path $cargoPath -Content $cargo

    # 2. README.md download filenames (UTF-8 safe in Windows PowerShell 5.1!)
    $readmePath = Join-Path $Root "README.md"
    $readme = Read-Utf8Text -Path $readmePath
    $readme = [regex]::Replace($readme, 'MinKey_\d+\.\d+\.\d+_x64-setup\.exe', "MinKey_${Version}_x64-setup.exe")
    $readme = [regex]::Replace($readme, 'MinKey_\d+\.\d+\.\d+_x64_portable\.exe', "MinKey_${Version}_x64_portable.exe")
    Write-Utf8NoBom -Path $readmePath -Content $readme

    # 3. Refresh Cargo.lock and NSIS installer branding BMPs
    Write-Host "Syncing Cargo.lock and regenerating NSIS brand assets for v$Version..." -ForegroundColor Cyan
    Invoke-Checked -FilePath "cargo" -Arguments @("update", "--workspace", "--offline")
    Invoke-Checked -FilePath "python" -Arguments @("scripts/generate_brand_assets.py")

    # 4. Full Rust verification before tagging
    Write-Host "Running full Rust verification (clippy -D warnings + cargo test)..." -ForegroundColor Cyan
    Invoke-Checked -FilePath "cargo" -Arguments @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
    Invoke-Checked -FilePath "cargo" -Arguments @("test", "--workspace")

    Invoke-Checked -FilePath "git" -Arguments @(
        "add",
        "Cargo.toml",
        "Cargo.lock",
        "README.md",
        "packaging/icons/"
    )
    Invoke-Checked -FilePath "git" -Arguments @("commit", "-m", "release: bump version to v$Version")
    Invoke-Checked -FilePath "git" -Arguments @("tag", "-a", "v$Version", "-m", "Release MinKey v$Version")
    Invoke-Checked -FilePath "git" -Arguments @("push", "origin", "main")
    Invoke-Checked -FilePath "git" -Arguments @("push", "origin", "v$Version")

    Write-Host ""
    Write-Host "Done! GitHub Actions is now building, signing, and publishing MinKey v$Version!" -ForegroundColor Green
    Write-Host "Watch workflow: https://github.com/pqminh-4/MinKey/actions" -ForegroundColor Cyan
}
finally {
    Pop-Location
}
