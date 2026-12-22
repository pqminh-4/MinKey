<#
.SYNOPSIS
    Đồng bộ phiên bản MinKey (Cargo.toml, Cargo.lock, installer.nsi, README.md & bộ ảnh thương hiệu NSIS),
    kiểm thử đầy đủ (fmt + clippy + cargo test + release build), commit, gắn tag vX.Y.Z và đẩy lên GitHub.
    Chế độ -DryRun hoàn toàn KHÔNG sửa đổi bất kỳ tệp nào trong workspace!
.EXAMPLE
    .\scripts\publish_release.ps1 -Version 0.7.3 -DryRun
    .\scripts\publish_release.ps1 -Version 0.7.3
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

function Assert-RegexReplace {
    param(
        [Parameter(Mandatory = $true)][string]$InputText,
        [Parameter(Mandatory = $true)][string]$Pattern,
        [Parameter(Mandatory = $true)][string]$Replacement,
        [Parameter(Mandatory = $true)][string]$Label,
        [int]$Count = -1
    )
    if (-not [regex]::IsMatch($InputText, $Pattern)) {
        throw "Expected version pattern not found in $Label (pattern: $Pattern)"
    }
    if ($Count -gt 0) {
        return [regex]::Replace($InputText, $Pattern, $Replacement, $Count)
    }
    return [regex]::Replace($InputText, $Pattern, $Replacement)
}

Push-Location $Root
try {
    $tagName = "v$Version"
    $baseVer = ($Version -split '-')[0]
    $viVersion = "${baseVer}.0"

    # 1. Git preflight checks
    $branch = ([string](git rev-parse --abbrev-ref HEAD)).Trim()
    if ($LASTEXITCODE -ne 0) { throw "Failed to determine git branch." }
    if ($branch -ne "main") {
        if ($DryRun) {
            Write-Warning "[DryRun] Current branch is '$branch' (production release requires 'main')."
        } else {
            throw "Must run publish_release.ps1 from 'main' branch (current: '$branch')."
        }
    }

    $dirty = (git status --porcelain)
    if ($LASTEXITCODE -ne 0) { throw "Failed to check git status." }
    if ($dirty) {
        if ($DryRun) {
            Write-Warning "[DryRun] Working tree has uncommitted changes (production release requires clean tree)."
        } else {
            throw "Working tree is not clean. Commit or stash pending changes before publishing a release."
        }
    }

    $existingLocalTag = (("" + (git tag -l $tagName)).Trim())
    if ($existingLocalTag -eq $tagName) {
        throw "Git tag '$tagName' already exists locally."
    }

    if (-not $DryRun) {
        Invoke-Checked -FilePath "git" -Arguments @("fetch", "origin", "main", "--tags")
        $remoteTag = (("" + (git ls-remote --tags origin "refs/tags/$tagName")).Trim())
        if ($remoteTag) {
            throw "Git tag '$tagName' already exists on origin."
        }
        $behind = [int](("" + (git rev-list --count "HEAD..origin/main")).Trim())
        if ($behind -gt 0) {
            throw "Local 'main' is behind 'origin/main' by $behind commit(s). Pull before releasing."
        }
    }

    # 2. Verify CHANGELOG.md entry exists for target version (or warn in DryRun)
    $changelogPath = Join-Path $Root "CHANGELOG.md"
    if (-not (Test-Path $changelogPath)) {
        throw "Missing CHANGELOG.md at repository root."
    }
    $changelogRaw = Read-Utf8Text -Path $changelogPath
    $changelogPattern = "(?m)^##\s+\[?v?$([regex]::Escape($Version))\]?"
    if (-not [regex]::IsMatch($changelogRaw, $changelogPattern)) {
        if ($DryRun) {
            Write-Warning "[DryRun] CHANGELOG.md does not yet have a section header for '$Version'."
        } else {
            throw "CHANGELOG.md is missing a release notes section '## [$Version]' (or '## v$Version')."
        }
    }

    # 3. Validate all version replacement regexes IN MEMORY first!
    $cargoPath = Join-Path $Root "Cargo.toml"
    $cargoRaw = Read-Utf8Text -Path $cargoPath
    $cargoNew = Assert-RegexReplace -InputText $cargoRaw -Pattern '(?m)^version\s*=\s*"[^"]+"' -Replacement "version = `"$Version`"" -Label "Cargo.toml" -Count 1

    $nsiPath = Join-Path $Root "packaging\installer.nsi"
    $nsiRaw = Read-Utf8Text -Path $nsiPath
    $nsiNew = Assert-RegexReplace -InputText $nsiRaw -Pattern '(?m)!define APP_VERSION "[^"]+"' -Replacement "!define APP_VERSION `"$Version`"" -Label "packaging/installer.nsi (APP_VERSION)" -Count 1
    $nsiNew = Assert-RegexReplace -InputText $nsiNew -Pattern '(?m)!define APP_VI_VERSION "[^"]+"' -Replacement "!define APP_VI_VERSION `"$viVersion`"" -Label "packaging/installer.nsi (APP_VI_VERSION)" -Count 1

    $readmePath = Join-Path $Root "README.md"
    $readmeRaw = Read-Utf8Text -Path $readmePath
    $readmeNew = Assert-RegexReplace -InputText $readmeRaw -Pattern 'MinKey_[\d.]+(?:-[0-9A-Za-z.-]+)?_x64-setup\.exe' -Replacement "MinKey_${Version}_x64-setup.exe" -Label "README.md (setup.exe)"
    $readmeNew = Assert-RegexReplace -InputText $readmeNew -Pattern 'MinKey_[\d.]+(?:-[0-9A-Za-z.-]+)?_x64_portable\.exe' -Replacement "MinKey_${Version}_x64_portable.exe" -Label "README.md (portable.exe)"

    if ($DryRun) {
        Write-Host "[DryRun] All version regex patterns validated in memory (zero files modified)." -ForegroundColor Yellow
    } else {
        Write-Host "Updating version to $Version across Cargo.toml, installer.nsi, README.md, and NSIS brand assets..." -ForegroundColor Cyan
        Write-Utf8NoBom -Path $cargoPath -Content $cargoNew
        Write-Utf8NoBom -Path $nsiPath -Content $nsiNew
        Write-Utf8NoBom -Path $readmePath -Content $readmeNew

        Write-Host "Syncing Cargo.lock and regenerating NSIS brand assets for $tagName..." -ForegroundColor Cyan
        Invoke-Checked -FilePath "cargo" -Arguments @("update", "--workspace", "--offline")
        Invoke-Checked -FilePath "python" -Arguments @("scripts/generate_brand_assets.py")
    }

    # 4. Full Rust verification (fmt + clippy + unit/integration tests + vendored minstudio crates + release build)
    Write-Host "Running full Rust verification (fmt + clippy + tests + vendored crates + release build)..." -ForegroundColor Cyan
    Invoke-Checked -FilePath "cargo" -Arguments @("fmt", "--all", "--", "--check")
    Invoke-Checked -FilePath "cargo" -Arguments @("clippy", "--workspace", "--all-targets", "--", "-D", "warnings")
    Invoke-Checked -FilePath "cargo" -Arguments @("clippy", "-p", "minkey-desktop", "--features", "dev-preview", "--all-targets", "--", "-D", "warnings")
    Invoke-Checked -FilePath "cargo" -Arguments @("test", "--workspace")
    Invoke-Checked -FilePath "cargo" -Arguments @("test", "-p", "minstudio-tokens")
    Invoke-Checked -FilePath "cargo" -Arguments @("test", "-p", "minstudio-ui")
    Invoke-Checked -FilePath "cargo" -Arguments @("build", "--release", "-p", "minkey-desktop")

    if ($DryRun) {
        Write-Host ""
        Write-Host "[DryRun] Verification succeeded cleanly with ZERO workspace mutations!" -ForegroundColor Green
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
    Write-Host "Done! GitHub Actions is now building, signing, verifying, and publishing MinKey $tagName!" -ForegroundColor Green
    Write-Host "Watch workflow: https://github.com/pqminh-4/MinKey/actions" -ForegroundColor Cyan
}
finally {
    Pop-Location
}
