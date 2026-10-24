# Astra Zip

**[Español](#español) · [English](#english)**

---

## Español

*Comprimir y descomprimir, sin esperar.*

Astra Zip es un compresor de archivos para Windows (y Linux/macOS) hecho para sustituir a WinRAR. Abre todo lo que abre WinRAR (RAR, ZIP, 7Z, ISO, CAB, ARJ, LZH, TAR, GZ, BZ2, XZ, Z, UUE…) y crea ZIP, 7Z, TAR y autoextraíbles `.exe` usando **todos los núcleos del procesador**. Cifra con AES-256, repara ZIP dañados, analiza con Microsoft Defender y busca dentro de tus archivos, todo con una interfaz limpia, al estilo de las apps de Apple. Es la hermana de [Astra](https://github.com/jgr-ry/ASTRA-UPDATES). La ha hecho **JoseGR**, con código propio en Rust.

![Astra Zip](docs/screenshots/browser-light.png)

<p align="center"><img src="docs/file-icons.png" alt="Icono de la app y de cada tipo de archivo" width="900"></p>

La app tiene su propio logo. Cada formato tiene también su propio icono en el Explorador de Windows, como en WinRAR: `.zip`, `.rar`, `.7z`, `.tar`, `.gz`, `.xz`, `.bz2`, `.zst`, `.iso`, `.cab`, `.arj`, `.lzh`, `.Z`, `.lz`, `.uue`, volúmenes `.001` y autoextraíbles.

### Astra Zip frente a WinRAR

| Función | WinRAR | Astra Zip |
|---|---|---|
| Abrir RAR, ZIP, 7Z, ISO, CAB, ARJ, LZH, TAR, GZ, BZ2, XZ, Z, UUE, JAR | ✓ | ✓ todos, y además ZST, LZ (lzip), XXE, ZIPX con PPMd y las ISO UDF de Windows |
| Crear ZIP | ✓ | ✓, **en paralelo**: varios archivos a la vez y cada archivo grande partido en trozos |
| Crear 7Z / TAR.* | – / – | ✓ / ✓ |
| Crear RAR | ✓ | – (formato cerrado; Astra Zip lo abre todo, pero no escribe RAR) |
| Cifrado AES-256 y nombres ocultos | ✓ | ✓ (ZIP AES-256 y 7Z con nombres cifrados) |
| Volúmenes (dividir en partes) | ✓ | ✓ (`.001`, compatibles con 7-Zip) |
| Autoextraíble `.exe` | ✓ | ✓ |
| Comentario del archivo | ✓ | ✓ |
| Añadir, borrar y renombrar dentro del archivo | ✓ | ✓, sin recomprimir lo que no cambia |
| Probar | ✓ | ✓, en todos los núcleos |
| Reparar | ✓ (RAR y ZIP) | ✓ ZIP, también descargas cortadas sin directorio central; cada archivo recuperado se verifica |
| Convertir entre formatos | ✓ | ✓ (también a autoextraíble) |
| Buscar archivos dentro de los comprimidos | ✓ | ✓ |
| Analizar con antivirus | ✓ | ✓ (Microsoft Defender) |
| Contraseñas guardadas | ✓ | ✓, en el Administrador de credenciales de Windows, y se prueban solas |
| Benchmark | ✓ | ✓ (todos los códecs) |
| Menú contextual del Explorador | ✓ submenú con iconos y nombres reales | ✓ igual: «Extraer en "Fotos\\"», «Añadir a "Fotos.zip"», con iconos |
| Hacerse app predeterminada | ✓ (casillas de asociación) | ✓ casillas y un botón «Hacer predeterminada»; si Windows pide confirmarlo, abre Configuración en la página de Astra Zip y marca los formatos que Windows abre con otra app |
| Arrastrar al Explorador | ✓ | ✓ al momento, aunque sean archivos grandes: se extraen al soltar, como en 7-Zip |
| Seleccionar con un recuadro arrastrando | ✓ | ✓ en lista e iconos, con Ctrl/Mayús y desplazamiento automático |
| Abrir un comprimido dentro de otro | ✓ | ✓ |
| Extraer varios archivos a la vez | ✓ | ✓, cada uno en su carpeta |
| Borrar el comprimido o los originales al terminar | ✓ | ✓, y solo tras comprobar el resultado |
| Ver un archivo sin extraerlo | ✓ (visor de texto) | ✓ Vista rápida con la barra espaciadora: textos, código, imágenes y hex |
| Checksums CRC32 / SHA-256 / BLAKE3 | Parcial | ✓, con comparación |
| No recomprimir fotos y vídeos | – | ✓ (ahorra tiempo sin perder nada) |
| "Marca de la web" en lo extraído (SmartScreen) | ✓ | ✓ |
| Aspecto | Temas | Estilo Apple, claro/oscuro, Mica y color de acento |
| Herramienta de terminal | `rar`/`unrar` | `az` |
| Idiomas | Muchos (versiones separadas) | 7 en la misma app, cambiables al momento |
| Actualizaciones | Aviso de versión nueva | Se descarga, se verifica la firma y se instala sola |
| Gratis, sin avisos de licencia | Prueba de 40 días | ✓ |

Lo único de WinRAR que no tiene es lo propio del formato RAR, crear RAR y su registro de recuperación, porque su licencia no permite escribirlo. Astra Zip sí extrae cualquier RAR, usando el código oficial de RARLAB.

### Qué hace

| | |
|---|---|
| **Abrir** | ZIP y ZIPX (Deflate, Deflate64, BZip2, LZMA, XZ, Zstandard, PPMd, Implode/Shrink/Reduce antiguos, AES y ZipCrypto; también JAR, APK, CBZ…), **7Z** (LZMA/LZMA2, PPMd, BZip2, AES, cabeceras cifradas), **RAR** 4 y 5 (cifrados, sólidos, multivolumen y autoextraíbles), **ISO** (ISO 9660 con Joliet y Rock Ridge, y UDF 1.02–2.60, que es lo que usan las ISO de Windows), **CAB** (MSZIP y LZX, también juegos de varios .cab), **ARJ** (métodos 0–4 y volúmenes `.a01`), **LZH/LHA** (lh0–lh7), TAR, TAR.GZ/XZ/BZ2/ZST/Z/LZ, GZ, XZ, BZ2, ZST, **Z** (compress de Unix), **LZ** (lzip), **UUE/XXE/base64** y volúmenes `.001`. Los formatos se reconocen por su contenido, aunque estén renombrados. Se pueden abrir comprimidos dentro de comprimidos. |
| **Crear** | ZIP, 7Z, TAR (+GZ/XZ/BZ2/ZST), GZ/XZ/BZ2/ZST de un solo archivo y **autoextraíbles `.exe`**. Hay seis niveles, de "sin compresión" a "ultra". Opciones: contraseña AES-256, nombres cifrados (7Z), archivos sólidos, volúmenes, exclusiones (`*.tmp`, `node_modules`…), comentario y borrar los originales al terminar. Los originales solo se borran después de comprobar el archivo nuevo, y solo lo que entró en él. |
| **Extraer** | Todo o una selección. Puedes elegir carpeta o usar "Extraer aquí" inteligente, que solo crea carpeta si hace falta. Si un archivo ya existe: Reemplazar, Omitir, Renombrar, "Si es más nuevo" o Preguntar (con "aplicar a todos"). También se pueden extraer varios comprimidos a la vez, arrastrar archivos al Explorador y borrar el comprimido al terminar. |
| **Editar** | Añadir, borrar, renombrar, crear carpetas y editar el comentario. En ZIP no se recomprime nada: borrar un archivo de un ZIP de 10 GB tarda segundos. |
| **Probar · Reparar · Convertir** | Comprueba cada archivo (CRC, HMAC). Reconstruye ZIP dañados leyendo sus cabeceras. Convierte de cualquier formato a cualquiera que se pueda crear (RAR → 7Z, ZIP → `.exe`…). |
| **Buscar** | Busca nombres (`*.pdf`, `factura`…) dentro de todos los comprimidos de una carpeta y sus subcarpetas. |
| **Seguridad** | Análisis con Microsoft Defender. Contraseñas guardadas en el Administrador de credenciales. |
| **Vista rápida** | Con la barra espaciadora ves textos, código, imágenes o el volcado hexadecimal sin extraer nada. |
| **Herramientas** | Checksums (CRC32, SHA-256, BLAKE3), dividir y unir, exportar la lista del archivo (TXT, CSV o HTML) y benchmark. |
| **Windows** | Menú contextual como el de WinRAR: submenú *Astra Zip* con iconos y los nombres reales («Abrir con Astra Zip», «Extraer ficheros…», «Extraer en "Fotos\\"», «Extraer aquí», «Añadir al archivo…», «Añadir a "Fotos.zip"»). En Windows 11 está en «Mostrar más opciones». Lo que se lanza desde ese menú abre solo una ventanita con el progreso (no la app entera) y, al terminar, reutiliza la ventana del Explorador que ya muestra la carpeta en vez de abrir otra. Iconos propios por formato, "Abrir con", botón **Hacer predeterminada**, efecto Mica, claro/oscuro y color de acento. |
| **Idiomas** | Español, English, Català, Français, Deutsch, Italiano y Português. Se cambia al momento y en "Automático" sigue el idioma de Windows. El menú del Explorador, los tipos de archivo, el autoextraíble y el instalador hablan el mismo idioma. |
| **Actualizaciones** | Como Astra: busca versiones nuevas al arrancar y cada 6 horas, avisa, las descarga, comprueba la firma de JoseGR y se instala sola. Nunca instala nada sin esa firma. Tras actualizar enseña las novedades. |
| **Terminal** | `az a`, `az x`, `az l`, `az t`, `az repair`, `az convert`, `az hash`, `az split`, `az join`, `az bench` (`--json` para scripts). |

### Por qué es más rápido

- **ZIP en paralelo**: cada archivo se comprime en un núcleo distinto y un solo hilo los escribe en orden. Los archivos grandes se parten en trozos de 1 MB que se comprimen a la vez y se unen en un único flujo Deflate válido (la técnica de *pigz*). Así hasta un solo archivo de 10 GB usa todos los núcleos.
- **Extracción en paralelo**: los ZIP y los bloques 7z no sólidos se descomprimen en todos los núcleos a la vez, empezando por los archivos más grandes.
- **No recomprime lo que ya está comprimido** (fotos, vídeos, música, otros archivos): se guarda tal cual, que es el mismo resultado al que llega WinRAR después de perder tiempo intentándolo.
- **TAR.GZ y TAR.BZ2 en paralelo**; TAR.XZ, TAR.ZST y 7Z con codificadores multihilo; zlib-rs para Deflate.
- **Memoria acotada**: los archivos enormes van en streaming, nunca enteros a la RAM.

Medido en un servidor de solo **2 núcleos** con 236 MB repartidos en 10.717 archivos de código (en un PC de 8–16 núcleos la diferencia crece):

| | Herramienta clásica | Astra Zip |
|---|---|---|
| Crear ZIP | `zip -6`: 4,18 s, 33,9 MB | **2,10 s**, 33,5 MB |
| Extraer ZIP | `unzip`: 1,51 s | **0,54 s** |
| Crear TAR.GZ | `tar czf`: 4,73 s, 28,4 MB | **1,65 s**, 28,0 MB |

### Sin doble espacio y a prueba de apagones

El problema de siempre con juegos y descargas grandes: para extraer un archivo de 60 GB hacen falta 60 GB más, y para comprimir, otra copia entera. Astra Zip no lo necesita:

- **Extraer normal no toca nunca tu archivo comprimido.** Ni lo borra ni lo cambia: si quieres quitarlo, lo borras tú.
- **Ahorrar espacio, solo si lo pides** (ZIP, 7z, TAR y RAR por partes): el archivo comprimido se va gastando a medida que salen los archivos y, si todo sale bien, desaparece al terminar. Viene apagado; si la extracción no cabe en el disco, Astra Zip te lo ofrece con un aviso claro antes de empezar. En NTFS se liberan los trozos ya extraídos sin mover nada; en FAT32/exFAT se extrae desde el final y el archivo se va recortando; en los RAR por partes cada `.partN.rar` se borra en cuanto todo lo que contiene está fuera.
- **Comprobar antes de gastar** (opcional): lee y verifica el archivo entero antes de soltar el primer byte. Si está dañado, no se toca nada.
- **Parar aquí**: si pausas o cancelas, lo que queda sigue siendo un archivo válido (ZIP, 7z, TAR o las partes RAR restantes) con solo lo que faltaba por extraer. Lo mismo con los archivos que decides no sobrescribir o los que vienen dañados: nunca se pierden.
- **Mover al archivo comprimido** (ZIP): cada original se borra solo cuando su copia está escrita, comprobada leyéndola de nuevo y anotada en el diario.
- **Partes .001/.002…** se escriben directamente en partes, y dividir o unir trabaja recortando y añadiendo en el sitio, sin copia entera. Añadir archivos a un ZIP grande escribe solo lo nuevo.
- **Reanudar**: extraer, comprimir moviendo, dividir, unir y añadir llevan un diario en disco. Si se va la luz, se cuelga el PC o se llena el disco, al volver aparecen en *Inicio › Trabajos interrumpidos* con **Continuar**. También desde la consola: `az jobs`, `az resume`.
- **El orden que lo hace seguro**: nada se libera del archivo comprimido (ni se borra un original) hasta que su copia está en el disco de verdad (`fsync`) y anotada en el diario. Un corte en cualquier momento deja siempre una de las dos copias. Un archivo dañado nunca se libera; un ZIP que no pudo vaciarse del todo se queda como un ZIP válido con solo lo que faltaba. Se comprueban antes el espacio libre, el límite de 4 GB de FAT32, si el archivo se puede modificar y si destino y archivo están en el mismo disco.
- **Cuándo no se puede ahorrar espacio** (y Astra Zip lo explica): formatos de un solo flujo como `.tar.gz`, 7z o RAR sólidos de un único bloque y RAR de un solo volumen.

### Seguridad

- **Ninguna ruta sale de la carpeta de destino**: se bloquean `../`, las rutas absolutas y las unidades `C:`.
- **Nombres prohibidos en Windows** (`CON`, `aux.txt`, `CONIN$`, `:`…): se corrigen en vez de fallar.
- **Nombres que solo cambian en mayúsculas** no se pisan entre sí.
- **Enlaces simbólicos**: se crean al final y solo si de verdad apuntan dentro del destino.
- **Marca de la web**: lo extraído de un archivo descargado la conserva, así que SmartScreen y la Vista protegida de Office siguen avisando.
- **Comprobaciones fallidas**: lo que no pasa su comprobación se borra (o se conserva si lo pides) y se avisa.
- **Cifrado AES-256**:
  - En ZIP, WinZip AE-2: lo leen 7-Zip, WinRAR y la mayoría de compresores; el Explorador de Windows no abre ZIP con AES.
  - En 7Z, 2¹⁹ rondas de SHA-256, como 7-Zip.
- **Escritura segura**: crear y editar escriben primero en un archivo temporal y solo sustituyen al original cuando el nuevo está completo. Si cancelas o hay un error, nunca queda un archivo a medias. Un 7Z o TAR con daños no se reconstruye sin avisar.
- **Privacidad**: sin servidor, sin cuentas, sin telemetría.

Revisado por un auditor independiente. Cada fallo que encontró tiene ya su prueba automática. Las casi 100 pruebas del motor comprueban cada formato byte a byte con archivos hechos por las herramientas originales: `unzip`, `tar`, `gzip`, `bzip2`, `pyzipper`, `py7zr`, `compress`, `lzip`, `uuencode`, 7-Zip, `arj`, `lha`, `gcab`, `genisoimage` y `mkudffs`, más los CAB de prueba de libmspack. Los lectores de los formatos antiguos se prueban también con miles de archivos dañados a propósito: ninguno los cuelga ni los hace fallar.

### Instalar

Descarga `Astra Zip_x.y.z_x64-setup.exe` y ábrelo. Las versiones firmadas se publican en `jgr-ry/Astra-Zip-Updates`; las de prueba, en *Actions › CI › artifacts*.

- **Instalador:** está en 7 idiomas con selector y muestra la licencia. No pide administrador (se instala para tu usuario) e instala WebView2 si falta. Crea la entrada en el menú Inicio, y al terminar puede abrir Astra Zip.
- **Integración con Windows:** al instalar se añaden el menú contextual, los iconos de cada formato y la asociación de archivos (todos menos ISO, que Windows monta con doble clic; se puede marcar). Al actualizar se respeta lo que hayas elegido.
- **Predeterminada:** *Ajustes › Integración con Windows › Hacer predeterminada*. Si antes elegiste otra app con "Usar siempre", Windows exige confirmarlo: Astra Zip abre Configuración justo en su página y basta un clic.
- **Desinstalar:** se quita todo, y puedes borrar también tus ajustes.
- **Primera vez:** una configuración corta para elegir idioma, aspecto, integración con Windows y actualizaciones. Todo se puede cambiar después en *Ajustes*.
- **Otros programas:** si una extensión ya la abría otro programa, Astra Zip se la devuelve cuando la desactivas. Lo que elijas en "Abrir con → Usar siempre" de Windows sigue mandando.

### Publicar una versión

Se hace desde el PC de JoseGR con `tools\release\publish.cmd`, con la clave de firma que solo está en ese PC. Los pasos están en [tools/release/README.md](tools/release/README.md).

### Compilar

Requisitos: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 20+ y, en Windows, *Visual Studio Build Tools* con "Desarrollo para el escritorio con C++".

```sh
npm ci
npx tauri dev                  # la app en modo desarrollo
npx tauri build                # instalador de Windows (target/release/bundle/nsis)
cargo test -p azcore           # pruebas del motor
cargo build --release -p az    # la herramienta de terminal
npm run dev                    # solo la interfaz en el navegador, con datos de ejemplo
```

### Estructura

```
crates/azcore   el motor: formatos, escritor ZIP propio, reparar, editar, convertir, buscar…
crates/azcli    `az`, la herramienta de terminal
crates/azsfx    el programa autoextraíble que va dentro de cada .exe
crates/azshell  el menú del Explorador (extensión de Windows, como la de WinRAR)
crates/azapp    la app de escritorio (Tauri 2): comandos, trabajos, integración con Windows
ui/             la interfaz (Svelte 5 + TypeScript), en 7 idiomas
locales/        textos del menú del Explorador, avisos y novedades (7 idiomas)
tools/release/  crear la clave de firma y publicar versiones
assets/         iconos de cada formato (SVG)
tools/icons/    iconos del menú del Explorador
docs/API.md     el contrato entre la interfaz y el motor
```

La extracción de RAR usa el código de UnRAR de RARLAB bajo su licencia: solo extrae, y Astra Zip no crea RAR. Licencias de terceros en [THIRD-PARTY.md](THIRD-PARTY.md).

---

## English

Astra Zip is a fast archive manager with an Apple-style interface, meant to replace WinRAR.

**Opens** everything WinRAR opens, and more:
- ZIP/ZIPX (incl. PPMd), 7Z and RAR (v4/v5, encrypted, solid, multi-volume, self-extracting);
- ISO (ISO 9660, Joliet, Rock Ridge and UDF up to 2.60), CAB (MSZIP, LZX), ARJ and LZH;
- TAR and its compressed variants, GZ/XZ/BZ2/ZST, Z, LZ and UUE/XXE;
- split volumes, and archives nested inside archives.

**Creates** ZIP, 7Z, TAR and self-extracting `.exe` files, using every CPU core:
- its own parallel ZIP writer, with chunk-parallel Deflate;
- ZIP64;
- AES-256 encryption.

**No double space, and safe against power cuts:**
- A normal extraction never touches or deletes your archive; deleting it is up to you.
- *Save space* (opt-in; offered with a warning when the extraction would not fit; ZIP, 7z, TAR, multi-part RAR): the archive is used up as files come out and is gone at the end (sparse holes on NTFS, cutting from the end on FAT32/exFAT, deleting each `.partN.rar` once it is used up). Optional full check first. Stopping halfway leaves a valid archive with whatever is left; skipped or damaged files are never lost.
- *Move into the archive* (ZIP): each original is deleted only once its copy is written, read back and journaled.
- Split archives are written straight into their pieces; split and join work in place; adding to a ZIP appends in place.
- Every long job is journaled: after a power cut, crash or full disk it continues from *Home › Interrupted jobs* (or `az jobs` / `az resume`). Nothing is released or deleted before its copy is flushed to disk and journaled.

**Other tools:**
- edits ZIPs without recompressing;
- tests, repairs, converts, finds files inside archives, scans with Microsoft Defender, hashes, splits/joins and benchmarks;
- saved passwords are kept in Windows Credential Manager.

**Windows integration:**
- a WinRAR-style Explorer menu (its own shell extension, with icons and real names such as *Extract to "Photos\\"*);
- its own icon per archive format;
- a *Make default* button;
- jobs started from the Explorer menu show only a small progress window, and the folder's existing Explorer window is reused;
- dragging files out to the desktop starts at once (they are extracted at the drop, as 7-Zip does);
- "Open with", drag-out and Mica.

It ships with `az`, a command-line twin. Build with `npm ci && npx tauri build`. Made by JoseGR.

© 2026 JoseGR. See [LICENSE](LICENSE).
