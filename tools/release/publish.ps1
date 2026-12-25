# Astra Zip - compila esta versión EN ESTE PC y la publica como Release de
# github.com/jgr-ry/Astra-Zip, que es donde la buscan las copias instaladas.
# No hay claves: solo hace falta tener sesión iniciada en GitHub (gh auth login).
#
#   publish.cmd            compila y publica
#   publish.cmd -Ensayo    compila y prepara las notas, sin publicar nada
#
# Guardado con BOM UTF-8: Windows PowerShell 5 lee como ANSI los que no lo llevan.
param([switch]$Ensayo)
$ErrorActionPreference = 'Stop'
$repo = 'jgr-ry/Astra-Zip'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
Set-Location $root
$dev = Join-Path $root '.astrazip-dev'
New-Item -ItemType Directory -Force $dev | Out-Null
function Fail($text) { Write-Host $text -ForegroundColor Red; exit 1 }

# --- Comprobaciones ---
$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$cargo = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
if ($version -ne $cargo) { Fail "package.json ($version) y Cargo.toml ($cargo) no tienen la misma versión." }
$tag = "v$version"
$gh = (Get-Command gh -ErrorAction SilentlyContinue).Source
if (-not $gh) { $gh = Join-Path $env:ProgramFiles 'GitHub CLI\gh.exe' }
if (-not $Ensayo) {
  if (-not (Test-Path $gh)) { Fail 'Falta GitHub CLI: winget install GitHub.cli, y después gh auth login.' }
  $ErrorActionPreference = 'Continue'
  if (git status --porcelain) { Fail 'Hay cambios sin guardar en git: haz commit primero.' }
  git fetch --quiet origin
  $commit = (git rev-parse HEAD).Trim()
  if (-not (git branch -r --contains $commit)) { Fail 'Este commit no está en GitHub: haz git push primero.' }
  $visible = & $gh repo view $repo --json visibility --jq .visibility
  if ($LASTEXITCODE -ne 0) { Fail 'No se pudo hablar con GitHub: ejecuta gh auth login.' }
  if ($visible -ne 'PUBLIC') { Write-Host "Aviso: $repo es privado; las copias instaladas no verán esta versión hasta que sea público." -ForegroundColor Yellow }
  $there = & $gh api "repos/$repo/releases?per_page=100" --jq '.[].tag_name'
  if ($LASTEXITCODE -ne 0) { Fail 'No se pudieron leer las versiones publicadas.' }
  if ($there -contains $tag) { Fail "$tag ya está publicada: sube la versión en package.json y Cargo.toml." }
  $ErrorActionPreference = 'Stop'
}

# --- Compilar ---
$ErrorActionPreference = 'Continue'
if (-not (Test-Path 'node_modules\.bin\tauri.cmd')) { npm ci --no-audit --no-fund; if ($LASTEXITCODE -ne 0) { Fail 'npm ci falló.' } }
$notes = Join-Path $dev 'NOTES.md'
node tools\release\notes.mjs $version $notes
if ($LASTEXITCODE -ne 0) { Fail "Faltan las novedades de $version." }
npx tauri build --bundles nsis
if ($LASTEXITCODE -ne 0) { Fail 'La compilación falló.' }
$setup = Get-ChildItem "target\release\bundle\nsis\*_${version}_x64-setup.exe" | Select-Object -First 1
if (-not $setup) { Fail 'No está el instalador en target\release\bundle\nsis.' }
Write-Host "Instalador: $($setup.FullName) ($([math]::Round($setup.Length / 1MB, 1)) MB)"
if ($Ensayo) { Write-Host "Ensayo terminado: no se ha publicado nada. Notas: $notes" -ForegroundColor Green; exit 0 }

# --- Publicar ---
& $gh release create $tag $setup.FullName --repo $repo --target $commit --title "Astra Zip $tag" --notes-file $notes --latest
if ($LASTEXITCODE -ne 0) { Fail 'No se pudo crear la Release.' }
Write-Host "Publicada: https://github.com/$repo/releases/tag/$tag" -ForegroundColor Green
