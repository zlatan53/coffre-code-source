# Fabrique CoffreSetup.exe et le dépose dans Téléchargements.
#
#   powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
#   powershell -ExecutionPolicy Bypass -File .\build-installer.ps1 -Publier -Notes "Ce qui change"
#
# C'est le même programme que coffre.exe : quand il s'appelle « CoffreSetup », il s'installe.
# La version est celle de Cargo.toml. -Publier la met en ligne sur le dépôt des installateurs.

param([switch]$SansTests, [switch]$Publier, [string]$Notes = "")

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
$repo = "zlatan53/coffre-releases"

if (-not $SansTests) {
    Write-Host "Tests..."
    cargo test --workspace --quiet
    if ($LASTEXITCODE -ne 0) { throw "Un test échoue : pas d'installateur." }
}

Write-Host "Compilation finale..."
# Rust écrit le chemin des sources dans l'exécutable : on retire le nom d'utilisateur.
# Cette variable remplace les options de .cargo/config.toml, d'où leur répétition ici.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "-Ctarget-feature=+crt-static",
    "-Clink-arg=/DEPENDENTLOADFLAG:0x800",
    "--remap-path-prefix=$env:USERPROFILE=~",
    "--remap-path-prefix=$cargoHome=cargo",
    "--remap-path-prefix=$PSScriptRoot=coffre"
) -join [char]0x1f
try { cargo build --profile dist -p coffre } finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
if ($LASTEXITCODE -ne 0) { throw "La compilation a échoué." }

$exe = "target\dist\coffre.exe"
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Resolve-Path $exe)))
if ($text -match [regex]::Escape("\Users\$env:USERNAME") -or $text -match [regex]::Escape("/Users/$env:USERNAME")) {
    throw "L'exécutable contient encore un chemin de ce PC : je m'arrête là."
}

$downloads = (New-Object -ComObject Shell.Application).Namespace("shell:Downloads").Self.Path
$dest = Join-Path $downloads "CoffreSetup.exe"
Copy-Item $exe $dest -Force
$hash = (Get-FileHash $dest -Algorithm SHA256).Hash.ToLower()
$size = [math]::Round((Get-Item $dest).Length / 1MB, 1)
Write-Host "Prêt : $dest ($size Mo)"
Write-Host "SHA-256 : $hash"

if ($Publier) {
    $version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
    if (-not $Notes) { $Notes = "Coffre $version" }
    # Par un fichier : PowerShell 5.1 abîme les guillemets passés à un programme.
    $file = New-TemporaryFile
    [IO.File]::WriteAllText($file, "$Notes`n`nSHA-256 de CoffreSetup.exe : ``$hash``", (New-Object Text.UTF8Encoding $false))
    gh release create "v$version" $dest --repo $repo --title "Coffre $version" --notes-file $file
    $ok = $LASTEXITCODE -eq 0
    Remove-Item $file
    if (-not $ok) { throw "La publication a échoué." }
}
