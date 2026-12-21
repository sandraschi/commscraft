param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

# A PowerShell 7 parent hands Windows PowerShell 5.1 its PSModulePath; 5.1 then cannot
# load Get-FileHash and 20 other built-in commands (BUG-095). Put its own modules first.
if ($PSVersionTable.PSEdition -eq 'Desktop') {
    $ownModules = Join-Path $PSHOME 'Modules'
    if ($env:PSModulePath -notlike "$ownModules*") { $env:PSModulePath = "$ownModules;$env:PSModulePath" }
}
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "[commscraft] Running format & clippy gates..."
cargo fmt --all --check
if ($LASTEXITCODE -ne 0) { throw "cargo fmt --all --check failed" }

cargo clippy --workspace --all-targets --all-features -- -D warnings
if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed" }

cargo xtask layers
if ($LASTEXITCODE -ne 0) { throw "cargo xtask layers failed" }

if (-not $SkipTests) {
    Write-Host "[commscraft] Running workspace test suite..."
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }
}

Write-Host "[commscraft] Building release binaries..."
cargo build --release --workspace
if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

$distDir = Join-Path $repoRoot "dist"
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

$exes = @(
    (Join-Path $repoRoot "target\release\commscraft.exe"),
    (Join-Path $repoRoot "target\release\commscraft-mcp.exe")
)
foreach ($exe in $exes) {
    if (-not (Test-Path $exe)) { throw "Missing release binary: $exe" }
    Copy-Item -Force $exe $distDir
}

$cargoToml = Get-Content -Raw (Join-Path $repoRoot "Cargo.toml")
$verMatch = [regex]::Match($cargoToml, '(?m)^\s*version\s*=\s*"([^"]+)"')
if (-not $verMatch.Success) { throw "Could not parse workspace version from Cargo.toml" }
$version = $verMatch.Groups[1].Value

Get-ChildItem -Path $distDir -Filter "commscraft-*-setup.exe" -ErrorAction SilentlyContinue | Remove-Item -Force

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source)
if (-not $makensis -and (Test-Path "C:\Program Files (x86)\NSIS\makensis.exe")) {
    $makensis = "C:\Program Files (x86)\NSIS\makensis.exe"
}
if ($makensis) {
    Write-Host "[commscraft] Building current-user NSIS installer via $makensis..."
    & $makensis "/DVERSION=$version" (Join-Path $repoRoot "installer\installer.nsi")
    if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
}

$sums = @()
Get-ChildItem -Path $distDir -Filter "*.exe" | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLowerInvariant()
    $sums += "$hash  $($_.Name)"
    $mb = [math]::Round($_.Length / 1MB, 2)
    Write-Host ("  staged {0} ({1} MB)" -f $_.Name, $mb)
}
Set-Content -Path (Join-Path $distDir "SHA256SUMS.txt") -Value ($sums -join "`n") -Encoding ascii
Write-Host "[commscraft] Release staging complete in dist/ (plain exes + optional NSIS + SHA256SUMS.txt)."
