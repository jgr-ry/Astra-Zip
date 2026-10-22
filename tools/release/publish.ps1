# Astra Zip - compila esta versión EN ESTE PC, la firma con la clave de
# actualizaciones (que no sale de aquí) y la publica en el repositorio público
# de actualizaciones de JoseGR, github.com/jgr-ry/Astra-Zip-Updates:
#
#   releases/<versión>/Astra Zip_<versión>_x64-setup.exe   el instalador
#   releases/<versión>/Astra Zip_<versión>_x64-setup.exe.sig
#   releases/<versión>/NOTES.md                            novedades (7 idiomas)
#   latest.json      lo que lee cada Astra Zip instalado (raw.githubusercontent.com)
#   index.json       todas las versiones publicadas, la más nueva primero
#   README.md        la página de descargas
#   LICENSE          la licencia
#
# Antes, una vez: tools\release\new-update-key.cmd (la clave y su contraseña).
# Pide la contraseña de la clave cada vez; solo vive en la memoria de esta ventana.
#
# Guardado con BOM UTF-8: Windows PowerShell 5 lee como ANSI los que no lo llevan.
param(
  [string]$Repo = 'jgr-ry/Astra-Zip-Updates',
  [string]$Remote = ''
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path (Join-Path $PSScriptRoot '..') '..')).Path
Set-Location $root
$dev = Join-Path $root '.astrazip-dev'
New-Item -ItemType Directory -Force $dev | Out-Null
$log = Join-Path $dev 'publish.log'
"== Astra Zip publish $(Get-Date -Format s) ==" | Out-File $log -Encoding utf8
function Say($text, $color = 'Gray') { Write-Host $text -ForegroundColor $color; $text | Out-File $log -Append -Encoding utf8 }
function Fail($text) { "RESULT: FAILED - $text" | Out-File $log -Append -Encoding utf8; throw $text }
# git y tauri escriben su progreso en stderr; PowerShell 5 lo convierte en
# errores. Se ejecutan con 'Continue', al log, y se juzgan por su código de salida.
function Native([scriptblock]$cmd) {
  $ErrorActionPreference = 'Continue'
  & $cmd 2>&1 | ForEach-Object { if ($_ -is [Management.Automation.ErrorRecord]) { $_.Exception.Message } else { "$_" } } |
    Out-File $log -Append -Encoding utf8
}
$utf8 = New-Object System.Text.UTF8Encoding($false)
$inv = [Globalization.CultureInfo]::InvariantCulture

# --- Comprobaciones ------------------------------------------------------------
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$cargo = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -ne $cargo) { Fail "package.json ($version) y Cargo.toml ($cargo) no tienen la misma versión." }
$app = Join-Path (Join-Path $root 'crates') 'azapp'
$updater = Get-Content (Join-Path $app 'updater.json') -Raw | ConvertFrom-Json
if (-not $updater.pubkey -or -not $updater.endpoint) { Fail "Primero crea la clave: tools\release\new-update-key.cmd" }
$raw = "https://raw.githubusercontent.com/$Repo/main"
if ($updater.endpoint -ne "$raw/latest.json") { Fail "updater.json busca las actualizaciones en $($updater.endpoint), no en $raw/latest.json." }
$conf = Get-Content (Join-Path $app 'tauri.conf.json') -Raw | ConvertFrom-Json
if ($conf.plugins.updater.pubkey -ne $updater.pubkey) { Fail "La clave pública de tauri.conf.json no es la de updater.json: ejecuta otra vez tools\release\new-update-key.cmd." }
$key = Join-Path (Join-Path $env:USERPROFILE '.tauri') 'astra-zip-updater.key'
if (-not (Test-Path $key)) { Fail "No está la clave privada: $key" }
if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Fail "Falta git." }
if (-not (Get-Command npm -ErrorAction SilentlyContinue)) { Fail "Falta Node.js: instálalo desde https://nodejs.org (versión LTS)." }
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Fail "Falta Rust: instálalo desde https://rustup.rs (y las Build Tools de Visual Studio con C++)." }
if (-not (Test-Path (Join-Path $root 'node_modules\.bin\tauri.cmd'))) {
  Say "Instalando las dependencias de la app (solo la primera vez)..."
  Native { npm ci --no-audit --no-fund }
  if ($LASTEXITCODE -ne 0) { Fail "npm ci falló: mira .astrazip-dev\publish.log." }
}
$id = 'v' + ($version -replace '[^0-9A-Za-z]', '_')
$langs = 'es','en','ca','fr','de','it','pt'
$news = @{}
foreach ($l in $langs) {
  $cat = Get-Content (Join-Path (Join-Path $root 'locales') "$l.json") -Raw -Encoding UTF8 | ConvertFrom-Json
  $items = @($cat.whatsNew.$id)
  if (-not $items.Count -or -not $items[0]) { Fail "Faltan las novedades de $version en locales\$l.json (whatsNew.$id)." }
  $news[$l] = $items
}

# --- El repositorio de actualizaciones, junto a la compilación ----------------------
$site = Join-Path $dev 'Astra-Zip-Updates'
if (-not (Test-Path (Join-Path $site '.git'))) {
  if (-not $Remote) { $Remote = "https://github.com/$Repo.git" }
  Native { git clone $Remote $site }
  if ($LASTEXITCODE -ne 0) { Fail "git clone de $Repo falló (¿existe el repositorio público $Repo?)." }
}
# La primera vez el repositorio está vacío: no hay nada que bajar y la rama
# main se crea con la primera publicación.
Native { git -C $site ls-remote --exit-code --heads origin main }
if ($LASTEXITCODE -eq 0) {
  Native { git -C $site pull --ff-only origin main }
  if ($LASTEXITCODE -ne 0) { Fail "git pull de $Repo falló: mira .astrazip-dev\publish.log." }
} elseif ($LASTEXITCODE -eq 2) {
  Native { git -C $site symbolic-ref HEAD refs/heads/main }
} else {
  Fail "No se pudo conectar con github.com/${Repo}: mira .astrazip-dev\publish.log."
}
$dest = Join-Path (Join-Path $site 'releases') $version
if (Test-Path $dest) { Fail "$version ya está publicada. Sube la versión en package.json y Cargo.toml." }

# --- Compilar y firmar ---------------------------------------------------------------
Say "Publicando Astra Zip $version en github.com/$Repo." Cyan
$secure = Read-Host "Contraseña de la clave de actualizaciones" -AsSecureString
$bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
try {
  $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($bstr)
  Get-Process astra-zip -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Say "Compilando y firmando (unos minutos)..."
  Native { npx tauri build --bundles nsis --config crates/azapp/bundle/updater.json }
  if ($LASTEXITCODE -ne 0) { Fail "La compilación falló: mira .astrazip-dev\publish.log (¿contraseña correcta?)." }
} finally {
  [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
  Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY, Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
}
$nsis = Join-Path $root 'target\release\bundle\nsis'
$setup = Get-ChildItem (Join-Path $nsis '*-setup.exe') | Where-Object { $_.Name -like "*_${version}_*" } |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup -or -not (Test-Path "$($setup.FullName).sig")) { Fail "No está el instalador firmado en target\release\bundle\nsis." }
Say "Instalador: $($setup.Name) ($([math]::Round($setup.Length / 1MB, 1)) MB)"

# --- Los archivos del repositorio ------------------------------------------------------
$date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", $inv)
$day = (Get-Date).ToString("yyyy-MM-dd", $inv)
New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $setup.FullName (Join-Path $dest $setup.Name)
Copy-Item "$($setup.FullName).sig" (Join-Path $dest "$($setup.Name).sig")
$titles = @{ es = 'Novedades'; en = "What's new"; ca = 'Novetats'; fr = 'Nouveautés'; de = 'Neu'; it = 'Novità'; pt = 'Novidades' }
$md = "# Astra Zip $version`n`n$day`n"
foreach ($l in $langs) { $md += "`n## $($titles[$l])`n`n" + (($news[$l] | ForEach-Object { "- $_" }) -join "`n") + "`n" }
[IO.File]::WriteAllText((Join-Path $dest 'NOTES.md'), $md, $utf8)

# Las notas van en los 7 idiomas, como JSON: cada Astra Zip enseña las del suyo.
$byLang = [ordered]@{}
foreach ($l in $langs) { $byLang[$l] = @($news[$l]) }
$notes = $byLang | ConvertTo-Json -Depth 3 -Compress
$url = "$raw/releases/$version/$([Uri]::EscapeDataString($setup.Name))"
$entry = [ordered]@{ url = $url; signature = (Get-Content "$($setup.FullName).sig" -Raw).Trim() }
$latest = [ordered]@{
  version = $version
  notes = $notes
  pub_date = $date
  platforms = [ordered]@{ 'windows-x86_64-nsis' = $entry; 'windows-x86_64' = $entry }
}
[IO.File]::WriteAllText((Join-Path $site 'latest.json'), ($latest | ConvertTo-Json -Depth 5), $utf8)

$indexFile = Join-Path $site 'index.json'
$index = @([pscustomobject]@{ version = $version; date = $day; file = $setup.Name; size = $setup.Length })
if (Test-Path $indexFile) {
  $before = Get-Content $indexFile -Raw -Encoding UTF8 | ConvertFrom-Json
  foreach ($i in $before) { $index += $i }
}
[IO.File]::WriteAllText($indexFile, (ConvertTo-Json -InputObject $index -Depth 3), $utf8)
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $site 'LICENSE') -Force

$rows = ($index | ForEach-Object {
  $mb = [math]::Round([double]$_.size / 1MB, 1).ToString($inv)
  "| [$($_.version)](releases/$($_.version)/NOTES.md) | $($_.date) | [$($_.file)]($raw/releases/$($_.version)/$([Uri]::EscapeDataString($_.file))) ($mb MB) |"
}) -join "`n"
$readme = @"
# Astra Zip

**Astra Zip**, de JoseGR: comprime y extrae ZIP, 7Z, RAR, TAR y más usando todos los núcleos, con una interfaz al estilo de Apple. Para Windows 10 y 11.

## Descargar

**[Descargar Astra Zip $version para Windows]($url)** · [novedades](releases/$version/NOTES.md)

1. Abre el instalador. Como aún no está firmado con certificado, Windows puede decir "Windows protegió tu PC": pulsa *Más información* → *Ejecutar de todas formas*.
2. Elige idioma, acepta la licencia y pulsa *Instalar* (no pide administrador). Si a tu PC le falta WebView2, el instalador lo pone primero.
3. La primera vez, Astra Zip te ayuda a configurarlo: idioma, aspecto, menú del Explorador y formatos.

Astra Zip se actualiza solo desde aquí (Ajustes › Actualizaciones): cada versión va firmada por JoseGR y no instala nada que no lleve su firma.

## Versiones

| Versión | Fecha | Instalador |
|---|---|---|
$rows

---

**Astra Zip**, by JoseGR: compress and extract ZIP, 7Z, RAR, TAR and more on every CPU core, with an Apple-style interface. For Windows 10 and 11. **[Download Astra Zip $version for Windows]($url)**. Available in English, Spanish, Catalan, French, German, Italian and Portuguese. It updates itself from here and only installs versions signed by JoseGR.

© 2026 JoseGR. [LICENSE](LICENSE).
"@
[IO.File]::WriteAllText((Join-Path $site 'README.md'), $readme.Replace("`r`n", "`n"), $utf8)

# --- Publicar ----------------------------------------------------------------------------
Native { git -C $site add -A }
Native { git -C $site commit -m "Astra Zip $version" }
if ($LASTEXITCODE -ne 0) { Fail "git commit falló." }
Native { git -C $site push -u origin main }
if ($LASTEXITCODE -ne 0) { Fail "git push a $Repo falló (¿sesión de GitHub en este PC?)." }

Say ""
Say "Publicada: https://github.com/$Repo" Green
Say "Descarga directa: $url"
Say "Las copias instaladas la verán en Ajustes > Actualizaciones (y en unas horas, solas)."
"RESULT: OK" | Out-File $log -Append -Encoding utf8
