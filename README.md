# Astra Zip

**[Español](#español) · [English](#english)**

---

## Español

*Comprimir y descomprimir, sin esperar.*

Astra Zip es un compresor de archivos para Windows (y Linux/macOS) hecho para sustituir a WinRAR: abre todo lo habitual, crea ZIP, 7Z y TAR usando **todos los núcleos del procesador**, cifra con AES-256, repara ZIP dañados y lo hace con una interfaz limpia, al estilo de las apps de Apple. Es la hermana de [Astra](https://github.com/jgr-ry/ASTRA-UPDATES). Hecha por **JoseGR**, con código propio en Rust.

![Astra Zip](docs/screenshots/browser-light.png)

### Qué hace

| | |
|---|---|
| **Abrir** | ZIP (Deflate, Deflate64, BZip2, LZMA, XZ, Zstandard, AES y ZipCrypto), **7Z** (LZMA/LZMA2, PPMd, BZip2, AES, cabeceras cifradas), **RAR** 4 y 5 (incluidos cifrados, sólidos y multivolumen), TAR, TAR.GZ, TAR.XZ, TAR.BZ2, TAR.ZST, GZ, XZ, BZ2, ZST y volúmenes divididos `.001`. |
| **Crear** | ZIP, 7Z, TAR (+GZ/XZ/BZ2/ZST) y GZ/XZ/BZ2/ZST de un solo archivo. Seis niveles (de "sin compresión" a "ultra"), contraseña AES-256, nombres cifrados (7Z), archivos sólidos, división en volúmenes, exclusiones (`*.tmp`, `node_modules`…), comentario y borrar los originales al terminar (solo después de comprobar el archivo nuevo). |
| **Extraer** | Todo o una selección, a donde quieras o con "Extraer aquí" inteligente (crea carpeta solo si hace falta), con Reemplazar / Omitir / Renombrar / "Si es más nuevo" / Preguntar (con "aplicar a todos"). |
| **Editar** | Añadir, borrar, renombrar, nuevas carpetas y comentario. En ZIP sin recomprimir nada: borrar un archivo de un ZIP de 10 GB tarda segundos. |
| **Probar** | Comprueba cada archivo (CRC, HMAC) sin escribir nada. |
| **Reparar** | Reconstruye un ZIP sin directorio central (una descarga cortada) leyendo sus cabeceras, y deja fuera solo lo que de verdad está dañado. |
| **Convertir** | De cualquier formato a cualquiera que se pueda crear (RAR → 7Z, ZIP → TAR.ZST…). |
| **Vista rápida** | Barra espaciadora: textos, código, imágenes y volcado hexadecimal sin extraer. |
| **Checksums** | CRC32, SHA-256 y BLAKE3 de varios archivos a la vez, con comparación. |
| **Dividir / Unir** | Partes `.001`, `.002`… compatibles con 7-Zip. |
| **Benchmark** | Mide la velocidad de cada códec en tu equipo. |
| **Windows** | Menú contextual del Explorador (Comprimir…, Comprimir en ZIP aquí, Extraer aquí, Extraer en carpeta, Extraer en…), "Abrir con" para todos los formatos, efecto Mica, claro/oscuro y color de acento. |
| **Terminal** | `az`: la misma potencia en scripts (`az a`, `az x`, `az t`, `az repair`, `az convert`, `az bench`…). |

### Por qué es más rápido

- **ZIP en paralelo**: cada archivo se comprime en un núcleo distinto y uno solo escribe en orden. Los archivos grandes se parten en trozos de 1 MB que se comprimen a la vez y se unen en un único flujo Deflate válido (la técnica de *pigz*), así hasta un solo archivo de 10 GB usa todos los núcleos.
- **Extracción en paralelo**: los ZIP y los bloques 7z no sólidos se descomprimen en todos los núcleos a la vez, empezando por los archivos más grandes.
- **No recomprime lo que ya está comprimido** (fotos, vídeos, música, otros archivos): se guardan tal cual, que es lo mismo que haría WinRAR tras perder el tiempo intentándolo.
- **TAR.GZ y TAR.BZ2 en paralelo**, TAR.XZ y TAR.ZST con los codificadores multihilo de xz y zstd; zlib-rs para Deflate.

Medido en un servidor de solo **2 núcleos** con 236 MB / 10.717 archivos de código (en un PC de 8–16 núcleos la diferencia crece):

| | Herramienta clásica | Astra Zip |
|---|---|---|
| Crear ZIP | `zip -6`: 4,18 s, 33,9 MB | **2,10 s**, 33,5 MB |
| Extraer ZIP | `unzip`: 1,51 s | **0,54 s** |
| Crear TAR.GZ | `tar czf`: 4,73 s, 28,4 MB | **1,65 s**, 28,0 MB |

### Seguridad

- Ningún archivo puede escribir fuera de la carpeta de destino (`../`, rutas absolutas, unidades `C:`), los nombres prohibidos en Windows (`CON`, `aux.txt`, `:`…) se corrigen en vez de fallar, y los enlaces simbólicos solo se crean si apuntan dentro del destino.
- Lo que falla su comprobación se borra (o se conserva si lo pides) y se avisa.
- Cifrado AES-256: WinZip AE-2 en ZIP (lo leen 7-Zip, WinRAR y la mayoría de compresores; el Explorador de Windows no abre ZIP con AES) y AES-256 con 2¹⁹ rondas de SHA-256 en 7Z, como 7-Zip.
- Crear y editar escriben siempre a un archivo temporal que solo sustituye al original cuando está completo: cancelar o un error nunca dejan un archivo a medias.
- Sin servidor, sin cuentas, sin telemetría.

### Compilar

Requisitos: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 20+, y en Windows *Visual Studio Build Tools* con "Desarrollo para el escritorio con C++".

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
crates/azcore   el motor (formatos, escritor ZIP propio, reparar, editar, convertir…)
crates/azcli    `az`, la herramienta de terminal
crates/azapp    la app de escritorio (Tauri 2): comandos, trabajos, integración con Windows
ui/             la interfaz (Svelte 5 + TypeScript)
docs/API.md     el contrato entre la interfaz y el motor
```

La extracción de RAR usa el código de UnRAR de RARLAB bajo su licencia (solo extraer; Astra Zip no crea RAR). Licencias de terceros en [THIRD-PARTY.md](THIRD-PARTY.md).

---

## English

Astra Zip is a fast, Apple-styled archive manager meant to replace WinRAR. It opens ZIP, 7Z, RAR (v4/v5, encrypted, solid, multi-volume), TAR and its compressed variants, GZ/XZ/BZ2/ZST and split `.001` volumes; creates ZIP, 7Z and TAR on every CPU core (its own parallel ZIP writer with chunk-parallel Deflate, ZIP64 and WinZip AES-256); edits ZIPs without recompressing; tests, repairs, converts, hashes, splits/joins and benchmarks. It integrates with Explorer (context menu, "Open with"), uses Mica on Windows 11, and comes with `az`, a command-line twin. Build with `npm ci && npx tauri build`. Made by JoseGR.

© 2026 JoseGR. See [LICENSE](LICENSE).
