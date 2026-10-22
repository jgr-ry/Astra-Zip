# Astra Zip - crea la clave que firma las actualizaciones, EN ESTE PC, y pone
# su parte pública (y dónde buscar las actualizaciones) en
# crates/azapp/updater.json y crates/azapp/tauri.conf.json.
#
# La clave privada no sale de este PC. Guarda una copia de ella y de su
# contraseña en un sitio seguro (un USB, un gestor de contraseñas): sin ellas
# ninguna copia instalada de Astra Zip podrá volver a actualizarse.
#
# Guardado con BOM UTF-8: Windows PowerShell 5 lee como ANSI los que no lo llevan.
param(
  [string]$Endpoint = 'https://raw.githubusercontent.com/jgr-ry/Astra-Zip-Updates/main/latest.json'
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..\..')
Set-Location $root
if (-not $Endpoint.StartsWith('https://')) { throw "La dirección de actualizaciones debe empezar por https://" }

$dir = Join-Path $env:USERPROFILE '.tauri'
$key = Join-Path $dir 'astra-zip-updater.key'
New-Item -ItemType Directory -Force $dir | Out-Null
if (Test-Path $key) {
  Write-Host "Ya existe $key : no se sobrescribe (una clave nueva dejaría sin actualizaciones a quien ya tenga Astra Zip)." -ForegroundColor Yellow
} else {
  if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { throw "Falta Node.js: instálalo desde https://nodejs.org (versión LTS) y vuelve a ejecutar esto." }
  if (-not (Test-Path (Join-Path $root 'node_modules\.bin\tauri.cmd'))) {
    Write-Host "Instalando las dependencias de la app (solo la primera vez, un minuto)..."
    npm ci --no-audit --no-fund
    if ($LASTEXITCODE -ne 0) { throw "npm ci falló" }
  }
  Write-Host "Creando la clave (te pedirá una contraseña; apúntala en un lugar seguro)..."
  & (Join-Path $root 'node_modules\.bin\tauri.cmd') signer generate -w $key
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path "$key.pub")) { throw "tauri signer generate falló" }
}

$pub = (Get-Content "$key.pub" -Raw).Trim()
$json = [ordered]@{ pubkey = $pub; endpoint = $Endpoint } | ConvertTo-Json
$utf8 = New-Object System.Text.UTF8Encoding($false)
[IO.File]::WriteAllText((Join-Path $root 'crates\azapp\updater.json'), $json + "`n", $utf8)
# La misma clave pública en tauri.conf.json: `tauri build` comprueba la firma con ella.
$confPath = Join-Path $root 'crates\azapp\tauri.conf.json'
$conf = [IO.File]::ReadAllText($confPath, [Text.Encoding]::UTF8)
$conf = [regex]::Replace($conf, '"pubkey":\s*"[^"]*"', ('"pubkey": "' + $pub + '"'))
[IO.File]::WriteAllText($confPath, $conf, $utf8)
Write-Host ""
Write-Host "Listo: crates\azapp\updater.json y tauri.conf.json llevan la clave pública (y la dirección)." -ForegroundColor Green
Write-Host "Clave privada: $key (y su .pub). Haz commit de esos dos archivos (solo llevan la parte pública)."
Write-Host ""
Write-Host "IMPORTANTE: guarda una copia de $key y de su contraseña en un sitio seguro." -ForegroundColor Yellow
Write-Host "Sin ellas, nadie que tenga Astra Zip instalado podrá recibir más actualizaciones."
