# Publicar versiones y actualizaciones

Astra Zip se actualiza solo desde **Ajustes › Actualizaciones**, como Astra. Al arrancar y cada 6 horas mira `latest.json` en el repositorio **público** de JoseGR **`jgr-ry/Astra-Zip-Updates`**, y solo instala lo que va firmado con su clave. El código sigue en este repositorio privado. En `Astra-Zip-Updates` solo van los instaladores, sus firmas, las novedades, `latest.json` y la página de descargas.

Se compila, se firma y se publica **desde el PC de JoseGR**: la clave que firma no sale de él.

## Una sola vez

0. En el PC hacen falta [Node.js](https://nodejs.org) (LTS), [Rust](https://rustup.rs) con las Build Tools de Visual Studio (C++) y git. Las dependencias de la app (`npm ci`) las instalan los propios scripts la primera vez.
1. Crea en GitHub el repositorio **público y vacío** `Astra-Zip-Updates`.
2. Ejecuta `tools\release\new-update-key.cmd`. Hace dos cosas:
   - crea `%USERPROFILE%\.tauri\astra-zip-updater.key`, con una contraseña que te pide dos veces;
   - escribe su parte pública en `crates/azapp/updater.json` y en `crates/azapp/tauri.conf.json` (`plugins.updater.pubkey`).

   Haz commit de los dos: solo llevan la parte pública.
3. **Guarda la clave y su contraseña en un sitio seguro** (un USB, un gestor de contraseñas). Sin ellas, ninguna copia instalada podrá actualizarse más.

## Cada versión

1. Sube la versión en `package.json` (y ejecuta `npm install --package-lock-only`) y en `Cargo.toml` (`[workspace.package]`).
2. Escribe sus novedades en los 7 idiomas de `locales/*.json`: `whatsNew.v0_2_0` (la versión, con todo lo que no sea letra o número cambiado por `_`).
   - La app las enseña una vez tras actualizar.
   - También son las notas de la versión.
   - Un test falla si falta alguna.
3. Ejecuta `tools\release\publish.cmd`. Primero comprueba que todo cuadra y te pide la contraseña de la clave. Después:
   - compila el instalador firmado;
   - lo sube con `git push` a `Astra-Zip-Updates`, junto con `releases/<versión>/` (instalador, `.sig`, `NOTES.md`), `latest.json`, `index.json`, `README.md` y `LICENSE`.

   El informe queda en `.astrazip-dev\publish.log`.
4. Desde ese momento, las copias instaladas ven la versión nueva en Ajustes › Actualizaciones, y en unas horas les aparece sola.

## GitHub Actions

`ci.yml` y `release.yml` compilan el instalador **sin firmar**, como build de prueba. Ninguna copia instalada lo ve, porque todas leen solo `Astra-Zip-Updates`. No le des la clave a GitHub: se publica desde tu PC o no se publica.
