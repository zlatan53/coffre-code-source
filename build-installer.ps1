# Fabrique CoffreSetup.exe et le dépose dans Téléchargements.
#
#   powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
#
# C'est le même programme que coffre.exe : quand il s'appelle « CoffreSetup », il s'installe.

param([switch]$SansTests)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not $SansTests) {
    Write-Host "Tests..."
    cargo test --workspace --quiet
    if ($LASTEXITCODE -ne 0) { throw "Un test échoue : pas d'installateur." }
}

Write-Host "Compilation finale..."
cargo build --profile dist -p coffre
if ($LASTEXITCODE -ne 0) { throw "La compilation a échoué." }

$downloads = (New-Object -ComObject Shell.Application).Namespace("shell:Downloads").Self.Path
$dest = Join-Path $downloads "CoffreSetup.exe"
Copy-Item "target\dist\coffre.exe" $dest -Force
$size = [math]::Round((Get-Item $dest).Length / 1MB, 1)
Write-Host "Prêt : $dest ($size Mo)"
