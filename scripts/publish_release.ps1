<#
.SYNOPSIS
    Đồng bộ phiên bản MinKey (Cargo.toml, Cargo.lock, installer.nsi, README.md & bộ ảnh thương hiệu NSIS),
    kiểm thử đầy đủ (clippy + cargo test), commit, gắn tag vX.Y.Z và đẩy lên GitHub
    để GitHub Actions tự build Native Rust + đóng gói NSIS/Portable + ký Ed25519 + phát hành Release.
.EXAMPLE
    .\scripts\publish_release.ps1 -Version 0.6.0
    .\scripts\publish_release.ps1 -Version 0.6.0-rc.1 -DryRun
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$')]
    [string]$Version,

    [switch]$DryRun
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

    $tagName = "v$Version"
    $existingTag = ("$((git tag -l $tagName))").Trim()
    if ($existingTag -eq $tagName) {
        throw "Git tag '$tagName' already exists locally."
    }

    Write-Host "Updating version to $Version across Cargo.toml, installer.nsi, README.md, and NSIS brand assets..." -ForegroundColor Cyan

    # 1. Cargo.toml ([workspace.package] version)
    $cargoPath = Join-Path $Root "Cargo.toml"
    $cargo = Read-Utf8Text -Path $cargoPath
    $cargo = [regex]::Replace($cargo, '(?m)^version\s*=\s*"[^"]+"', "version = `"$Version`"", 1)
    Write-Utf8NoBom -Path $cargoPath -Content $cargo

    # 2. packaging/installer.nsi fallback APP_VERSION & APP_VI_VERSION
    $nsiPath = Join-Path $Root "packaging\installer.nsi"
    $nsi = Read-Utf8Text -Path $nsiPath
    $viVersion = (($Version -split '-')[0]) + ".0"
    $nsi = [regex]::Replace($nsi, '(?m)!define APP_VERSION "[^"]+"', "!define APP_VERSION `"$Version`"", 1)
    $nsi = [regex]::Replace($nsi, '(?m)!define APP_VI_VERSION "[^"]+"', "!define APP_VI_VERSION `"$viVersion`"", 1)
    Write-Utf8NoBom -Path $nsiPath -Content $nsi

    # 3. README.md download filenames & feature heading version (UTF-8 safe in Windows PowerShell 5.1!)
    $readmePath = Join-Path $Root "README.md"
    $readme = Read-Utf8Text -Path $readmePath
    $readme = [regex]::Replace($readme, 'MinKey_[\d.]+(?:-[0-9A-Za-z.-]+)?_x64-setup\.exe', "MinKey_${Version}_x64-setup.exe")
    $readme = [regex]::Replace($readme, 'MinKey_[\d.]+(?:-[0-9A-Za-z.-]+)?_x64_portable\.exe', "MinKey_${Version}_x64_portable.exe")
    $headingPattern = '(?m)^(##\s+Tính năng Nổi bật\s+\()v[\d.]+(?:-[0-9A-Za-z.-]+)?(\))\r?$'
    if (-not [regex]::IsMatch($readme, $headingPattern)) {
        throw "Could not find feature heading version pattern in README.md to update."
    }
    $readme = [regex]::Replace($readme, $headingPattern, "`${1}v${Version}`${2}")
    Write-Utf8NoBom -Path $readmePath -Content $readme

    # 4. Refresh Cargo.lock and NSIS installer branding BMPs
    Write-Host "Syncing Cargo.lock and regenerating NSIS brand assets for $tagName..." -ForegroundColor Cyan
    Invoke-Checked -FilePath "cargo" -Arguments @("update", "--workspace", "--offline")
    Invoke-Checked -FilePath "python" -Arguments @("scripts/generate_brand_assets.py")

    # 5. Full Rust verification before tagging
    Write-Host "Running full Rust verification (clippy -D warnings + cargo test)..." -ForegroundColor Cyan
    Invoke-Checked -FilePath "cargo" -Arguments @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
    Invoke-Checked -FilePath "cargo" -Arguments @("test", "--workspace")

    if ($DryRun) {
        Write-Host ""
        Write-Host "[DryRun] Verification succeeded! Skipping git commit/tag/push." -ForegroundColor Yellow
        return
    }

    Invoke-Checked -FilePath "git" -Arguments @(
        "add",
        "Cargo.toml",
        "Cargo.lock",
        "packaging/installer.nsi",
        "README.md",
        "packaging/icons/"
    )
    Invoke-Checked -FilePath "git" -Arguments @("commit", "-m", "release: bump version to $tagName")
    Invoke-Checked -FilePath "git" -Arguments @("tag", "-a", $tagName, "-m", "Release MinKey $tagName")
    Invoke-Checked -FilePath "git" -Arguments @("push", "origin", "main")
    Invoke-Checked -FilePath "git" -Arguments @("push", "origin", $tagName)

    Write-Host ""
    Write-Host "Done! GitHub Actions is now building, signing, and publishing MinKey $tagName!" -ForegroundColor Green
    Write-Host "Watch workflow: https://github.com/pqminh-4/MinKey/actions" -ForegroundColor Cyan
}
finally {
    Pop-Location
}
