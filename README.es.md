<div align="center">

<img src="docs/readme/hero-es.jpg" alt="Astra Zip — comprimir y descomprimir, sin esperar" width="100%">

<p><a href="README.md">English</a> · <b>Español</b></p>

<a href="https://github.com/jgr-ry/Astra-Zip/releases/latest"><img src="https://img.shields.io/github/v/release/jgr-ry/Astra-Zip?style=for-the-badge&label=release&color=5a4bf5" alt="Última versión"></a>
<a href="https://github.com/jgr-ry/Astra-Zip/releases"><img src="https://img.shields.io/github/downloads/jgr-ry/Astra-Zip/total?style=for-the-badge&label=descargas&color=b44dff" alt="descargas"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licencia-uso_gratuito-34c759?style=for-the-badge" alt="licencia"></a>
<a href="https://github.com/jgr-ry/Astra-Zip/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jgr-ry/Astra-Zip/ci.yml?branch=main&style=for-the-badge&label=CI" alt="CI"></a>
<br>
<img src="https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 | 11">
<img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
<img src="https://img.shields.io/badge/Rust-1.85%2B-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.85+">
<img src="https://img.shields.io/badge/Svelte-5-FF3E00?style=flat-square&logo=svelte&logoColor=white" alt="Svelte 5">
<img src="https://img.shields.io/badge/idiomas-ES_%C2%B7_EN_%C2%B7_CA_%C2%B7_FR_%C2%B7_DE_%C2%B7_IT_%C2%B7_PT-8a7dff?style=flat-square" alt="idiomas ES · EN · CA · FR · DE · IT · PT">

<br><br>

<a href="https://github.com/jgr-ry/Astra-Zip/releases/latest"><img src="https://img.shields.io/badge/Descargar_para_Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Descargar para Windows" height="44"></a>

<p>
<a href="#highlights">Lo mejor</a> ·
<a href="#install">Instalar</a> ·
<a href="#features">Todo lo que hace</a> ·
<a href="#privacy">Privacidad</a> ·
<a href="#build">Compilar</a> ·
<a href="#contributing">Colaborar</a>
</p>

</div>

---

**Astra Zip** es un compresor hecho para sustituir a WinRAR. Abre RAR, ZIP, 7Z, ISO, CAB, TAR y muchos más, y crea ZIP, 7Z, TAR y autoextraíbles `.exe` usando **todos los núcleos del procesador**, con una interfaz limpia que encaja en Windows 11.

Es **gratis**, la ha hecho [JoseGR](https://github.com/jgr-ry) con su propio motor en Rust, para **Windows 10 y 11**, en siete idiomas. Sin anuncios, sin avisos de licencia, sin cuentas y sin telemetría.

> *Tu archivo no se toca nunca, salvo que tú lo pidas.*

<a id="highlights"></a>

## ✨ Lo mejor

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/browser-es.jpg" alt="Archivos como carpetas">
<h3>🗂️ Archivos como carpetas</h3>
Navega, busca, añade, renombra y borra dentro de un archivo, abre uno dentro de otro y <b>arrastra directamente</b> al escritorio.
</td>
<td width="50%" valign="top">
<img src="docs/readme/compress-es.jpg" alt="Todos los núcleos a la vez">
<h3>⚡ Todos los núcleos a la vez</h3>
ZIP, 7Z, TAR o un <code>.exe</code> autoextraíble, con AES-256 y volúmenes. Los archivos grandes se <b>parten y comprimen en paralelo</b>; fotos y vídeos se guardan tal cual.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/space-es.jpg" alt="¿No cabe? No pasa nada">
<h3>💽 ¿No cabe? No pasa nada</h3>
Si no cabe, Astra Zip te ofrece <b>ahorrar espacio</b>: el archivo se va gastando a medida que salen los suyos. Viene apagado y siempre avisa claro.
</td>
<td width="50%" valign="top">
<img src="docs/readme/resume-es.jpg" alt="Aguanta un apagón">
<h3>🔌 Aguanta un apagón</h3>
Los trabajos largos llevan un diario en disco. Tras un apagón, un cuelgue o un disco lleno, pulsa <b>Continuar</b>.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/quicklook-es.jpg" alt="Vista rápida">
<h3>👀 Vista rápida</h3>
Pulsa la barra espaciadora para ver textos, código, imágenes o bytes <b>sin extraer nada</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/checksums-es.jpg" alt="Checksums y reparación">
<h3>🔏 Checksums y reparación</h3>
CRC32, SHA-256 y BLAKE3 con comparación, pruebas en todos los núcleos y <b>reparación de ZIP dañados</b>, también descargas cortadas.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/windows-es.jpg" alt="Parte de Windows">
<h3>🪟 Parte de Windows</h3>
Menú del Explorador con nombres reales (<i>Extraer en «Fotos\»</i>), un icono para cada formato y un botón <b>Hacer predeterminada</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/formats-es.jpg" alt="Todo sobre un archivo">
<h3>🔎 Todo sobre un archivo</h3>
Tamaño real, ahorro, cifrado y método de un vistazo, con el análisis de <b>Microsoft Defender</b> a un clic.
</td>
</tr>
</table>

<a id="install"></a>

## 📥 Instalar

1. Descarga **`Astra.Zip_<versión>_x64-setup.exe`** de la [última versión](https://github.com/jgr-ry/Astra-Zip/releases/latest).
2. Ábrelo. Se instala solo para tu usuario (sin administrador) y añade WebView2 si tu PC no lo tiene.
3. Una configuración corta te deja elegir idioma, aspecto, integración con Windows y actualizaciones.

> [!NOTE]
> El instalador aún no está firmado, así que Windows SmartScreen puede avisar la primera vez: elige **Más información → Ejecutar de todas formas**.

**Actualizaciones:** se instalan solas, como en Astra. Busca versiones nuevas al arrancar y cada 6 horas, las descarga de fondo y las instala cuando no estás usando el PC, nunca con una tarea en marcha ni un archivo abierto. Puedes desactivarlo en *Ajustes › Actualizaciones* o pulsar *Instalar ahora*. Solo acepta archivos de las versiones de este repositorio y comprueba su tamaño y SHA-256.

**Predeterminada:** *Ajustes › Integración con Windows › Hacer predeterminada*. Si Windows pide confirmarlo, Astra Zip abre la página correcta de Configuración. En Windows 11, el menú del Explorador está en *Mostrar más opciones*.

<a id="features"></a>

## 🧭 Todo lo que hace

<p align="center"><img src="docs/file-icons.png" alt="Un icono para cada formato" width="900"></p>

<details open>
<summary><b>Qué abre, qué crea y qué hace</b></summary>

| Qué | Qué hace |
|---|---|
| **Abrir** | ZIP y ZIPX, 7Z, RAR 4 y 5 (cifrados, sólidos, multivolumen, autoextraíbles), ISO (ISO 9660, Joliet, Rock Ridge, UDF hasta 2.60), CAB, ARJ, LZH, TAR y sus variantes, GZ, XZ, BZ2, ZST, Z, LZ, UUE/XXE y volúmenes `.001`. Se reconocen por su contenido, no por el nombre. |
| **Crear** | ZIP, 7Z, TAR (+GZ/XZ/BZ2/ZST), GZ/XZ/BZ2/ZST de un archivo y autoextraíbles `.exe`; seis niveles, AES-256, nombres ocultos (7Z), sólidos, volúmenes, exclusiones y comentarios. |
| **Extraer** | Todo o una selección, un *Extraer aquí* inteligente y varios archivos a la vez; reemplazar, omitir, renombrar, quedarse el más nuevo o preguntar. |
| **Editar** | Añadir, borrar, renombrar, crear carpetas y editar el comentario. El resto de un ZIP no se recomprime. |
| **Probar · Reparar · Convertir** | Comprueba cada archivo, reconstruye ZIP dañados y convierte entre formatos (RAR → 7Z, ZIP → `.exe`…). |
| **Buscar** | Nombres (`*.pdf`, `factura`…) dentro de todos los comprimidos de una carpeta. |
| **Herramientas** | Checksums, dividir y unir, exportar la lista en TXT, CSV o HTML, y benchmark. |
| **Contraseñas** | Guardadas en el Administrador de credenciales de Windows, y se prueban solas. |
| **Terminal** | `az a`, `az x`, `az l`, `az t`, `az repair`, `az convert`, `az hash`, `az split`, `az join`, `az bench`, `az jobs`, `az resume`; `--json` para scripts. |

</details>

<details>
<summary><b>Astra Zip y WinRAR, lado a lado</b></summary>

|  | WinRAR | Astra Zip |
|---|---|---|
| Abrir RAR, ZIP, 7Z, ISO, CAB, ARJ, LZH, TAR, GZ, BZ2, XZ, Z, UUE | ✓ | ✓ y además ZST, LZ, XXE, ZIPX con PPMd y las ISO UDF de Windows |
| Crear ZIP | ✓ | ✓ en paralelo, partiendo también los archivos grandes |
| Crear 7Z / TAR | – | ✓ |
| Crear RAR | ✓ | – (formato cerrado: los abre, no puede escribirlos) |
| AES-256 y nombres ocultos | ✓ | ✓ (nombres ocultos en 7Z) |
| Volúmenes, autoextraíble `.exe`, comentarios | ✓ | ✓ |
| Reparar | ✓ RAR y ZIP | ✓ ZIP, también descargas cortadas |
| Cambiar un ZIP sin recomprimir el resto | ✓ | ✓ |
| Ver sin extraer | ✓ texto | ✓ texto, código, imágenes y hex |
| Checksums | parcial | ✓ CRC32, SHA-256 y BLAKE3, con comparación |
| Precio | prueba de 40 días | gratis |

Lo único importante que le falta es crear RAR: la licencia del formato no lo permite.

</details>

<details>
<summary><b>¿Cómo es de rápida?</b></summary>

Medido en un servidor pequeño de solo **2 núcleos**, con 236 MB en 10.717 archivos de código:

|  | Herramienta clásica | Astra Zip |
|---|---|---|
| Crear ZIP | `zip -6`: 4,18 s, 33,9 MB | **2,10 s**, 33,5 MB |
| Extraer ZIP | `unzip`: 1,51 s | **0,54 s** |
| Crear TAR.GZ | `tar czf`: 4,73 s, 28,4 MB | **1,65 s**, 28,0 MB |

Cada archivo va a un núcleo; los grandes se parten en trozos de 1 MB que se unen en un único flujo válido. Los enormes se procesan por partes, nunca enteros en memoria.

</details>

<details>
<summary><b>Ahorrar espacio, paso a paso</b></summary>

- **Una extracción normal no toca nunca tu archivo.**
- **Ahorrar espacio** funciona con ZIP, 7z, TAR y RAR por partes. El archivo se va gastando a medida que salen los suyos y desaparece si todo ha ido bien.
- **Comprobar antes** (opcional) lee el archivo entero antes de soltar el primer byte.
- **Parar aquí** deja un archivo válido con lo que faltaba. Lo omitido o dañado nunca se pierde.
- **Mover al archivo** (ZIP) borra cada original solo cuando su copia está escrita, releída y anotada en el diario.
- **No se libera nada hasta que su copia está a salvo en el disco.**
- **Cuándo no se puede:** formatos de un solo flujo como `.tar.gz`, 7z o RAR sólidos de un bloque, y RAR de un solo volumen. La app lo explica.

</details>

<a id="privacy"></a>

## 🔒 Privacidad

- **Sin servidor, sin cuentas, sin telemetría.** Solo se conecta para buscar actualizaciones en este repositorio.
- **Nada sale de la carpeta de destino:** se bloquean `../`, las rutas absolutas, las unidades y los enlaces que apuntan fuera.
- **Se conserva la marca de la web**, así que SmartScreen y la Vista protegida de Office siguen avisando de lo descargado.
- **Cifrado de verdad:** AES-256 en ZIP (WinZip AE-2, que leen 7-Zip y WinRAR; el Explorador de Windows no) y en 7Z.
- **Escritura segura:** un archivo nuevo solo sustituye al anterior cuando está completo.

Las pruebas del motor comprueban los formatos byte a byte con archivos hechos por las herramientas originales, y a los lectores de formatos antiguos se les dan miles de archivos dañados a propósito.

<a id="build"></a>

## 🛠️ Compilar

Necesitas: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 20+ y, en Windows, *Visual Studio Build Tools* con «Desarrollo para el escritorio con C++».

```sh
npm ci
npx tauri dev                  # la app en modo desarrollo
npx tauri build                # instalador de Windows (target/release/bundle/nsis)
cargo test -p azcore           # pruebas del motor
cargo build --release -p az    # la herramienta de terminal
npm run dev                    # solo la interfaz, en el navegador, con datos de ejemplo
```

<details>
<summary><b>Estructura del proyecto</b></summary>

```
crates/azcore   el motor: formatos, escritor ZIP en paralelo, reparar, editar, convertir, buscar…
crates/azcli    az, la herramienta de terminal
crates/azsfx    el autoextraíble que va dentro de cada .exe
crates/azshell  el menú del Explorador
crates/azapp    la app de escritorio (Tauri 2)
ui/             la interfaz (Svelte 5 + TypeScript), en 7 idiomas
locales/        textos del menú del Explorador, avisos y novedades
tools/release/  publicar una versión
docs/API.md     el contrato entre la interfaz y el motor
```

</details>

<a id="contributing"></a>

## 🤝 Colaborar

Los avisos de errores y las ideas son muy bienvenidos: abre una [incidencia](https://github.com/jgr-ry/Astra-Zip/issues) y cuenta qué versión usas, qué hiciste y qué esperabas. El código está aquí para poder leerlo, pero no es de código abierto, así que abre una incidencia antes de escribir nada.

Si Astra Zip te resulta útil, una ⭐ en el repositorio ayuda a que más gente la descubra.

## 📄 Licencia

© 2026 JoseGR. Todos los derechos reservados. Astra Zip se puede **instalar y usar gratis**, para uso personal o profesional; su código fuente no se puede copiar ni redistribuir. Ver [LICENSE](LICENSE). La extracción de RAR usa el código UnRAR de RARLAB bajo su licencia: solo extrae. Las licencias de terceros están en [THIRD-PARTY.md](THIRD-PARTY.md).

<div align="center">
<br>
<img src="ui/public/icon.svg" width="56" alt="">
<br>
<sub>Hecha con cariño por <a href="https://github.com/jgr-ry">JoseGR</a> · De la familia de <a href="https://github.com/jgr-ry/Astra">Astra</a>. WinRAR, 7-Zip y Windows son de sus dueños; Astra Zip no está afiliada a ellos.</sub>
</div>
