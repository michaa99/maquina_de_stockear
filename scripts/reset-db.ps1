param(
    [switch]$Confirmed,
    [switch]$KeepImages,
    [string]$DbPath
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$manifestPath = Join-Path $repoRoot "src-tauri\Cargo.toml"

if (-not $DbPath) {
    if (-not $env:APPDATA) {
        Write-Error "No se encontró la variable APPDATA ni se pasó -DbPath."
        exit 1
    }
    $DbPath = Join-Path $env:APPDATA "com.michaa99.maquina-de-stockear\stock.db"
}

$appDir = Split-Path -Parent $DbPath
$imagesDir = Join-Path $appDir "product_images"

Write-Host "============================================================"
Write-Host " Reinicio de base de datos SQLite (maquina_de_stockear)"
Write-Host "============================================================"
Write-Host "Base objetivo: $DbPath"

if (Test-Path -LiteralPath $DbPath) {
    $info = Get-Item -LiteralPath $DbPath
    Write-Host ("Estado actual: EXISTE ({0:N0} bytes, modificado: {1})" -f $info.Length, $info.LastWriteTime)
} else {
    Write-Host "Estado actual: NO EXISTE (se creará una base nueva vacía con el esquema inicial)"
}

Write-Host "También se eliminarán si existen: $DbPath-wal y $DbPath-shm"
if ($KeepImages) {
    Write-Host "Imágenes de productos: SE CONSERVAN (-KeepImages)"
} else {
    Write-Host "Imágenes de productos: se vaciará $imagesDir"
}
Write-Host "Catálogo offline (catalogo\): NO se toca."
Write-Host ""

if (-not $Confirmed) {
    $resp = Read-Host 'Escribí SI para confirmar el borrado y recreación de la base'
    if ($resp.Trim().ToUpperInvariant() -ne 'SI') {
        Write-Host "Operación cancelada. No se modificó ningún archivo."
        exit 1
    }
}

$cargoArgs = @(
    "run",
    "--manifest-path", $manifestPath,
    "--bin", "reset_db",
    "--",
    "--yes",
    "--db", $DbPath
)
if ($KeepImages) {
    $cargoArgs += "--keep-images"
}

& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
