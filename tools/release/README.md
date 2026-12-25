# Publicar versiones y actualizaciones

Astra Zip se actualiza desde **Ajustes › Actualizaciones**. Al arrancar y cada 6 horas mira la última Release de `github.com/jgr-ry/Astra-Zip` y, si es más nueva, la descarga de fondo y la instala cuando nadie está usando el PC (o al pulsar «Instalar ahora»). Solo acepta un instalador de ese repositorio cuyo tamaño y SHA-256 sean los que da GitHub.

No hay claves ni nada que guardar en el PC. El repositorio tiene que ser **público** para que las copias instaladas vean sus versiones.

## Cada versión

1. Sube la versión en `package.json` (y ejecuta `npm install --package-lock-only`) y en `Cargo.toml` (`[workspace.package]`).
2. Escribe sus novedades en los 7 idiomas de `locales/*.json`: `whatsNew.v0_4_0` (la versión, con todo lo que no sea letra o número cambiado por `_`). Un test falla si falta alguna.
3. Haz commit y `git push`.
4. Ejecuta `tools\release\publish.cmd`: compila el instalador en tu PC y crea la Release con las novedades en español e inglés. Con `-Ensayo` lo prepara todo sin publicar.

También puedes hacerlo a mano en la web de GitHub: una Release con la etiqueta `v0.4.0` y el archivo `Astra Zip_0.4.0_x64-setup.exe` adjunto.

## Copias antiguas

La 0.3.0 y anteriores no llevan este sistema: hay que instalarles la 0.3.1 a mano una vez.
