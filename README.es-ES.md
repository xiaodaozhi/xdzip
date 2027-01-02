<p align="center">
  <img src="design/assets/brand/xdzip-128.png" width="80" height="80" alt="Icono de xdzip">
</p>

<h1 align="center">xdzip</h1>

<p align="center"><a href="README.md">English</a> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja-JP.md">日本語</a> | <a href="README.ko-KR.md">한국어</a> | <a href="README.fr-FR.md">Français</a> | <a href="README.de-DE.md">Deutsch</a> | Español | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.ru-RU.md">Русский</a></p>

<p align="center"><strong>Comprimir y descomprimir, un poco más fácil</strong></p>

<p align="center">xdzip es un gestor de archivos comprimidos multiplataforma y de código abierto. Sus formatos están implementados en Rust y funcionan sin programas externos de extracción. Permite explorar y buscar entradas, extraer una selección, trabajar con archivos cifrados y divididos en volúmenes y modificar entradas en formatos compatibles.<br>Admite ZIP, 7z, RAR, TAR, CAB, ISO/UDF y otros formatos en Windows, macOS y Linux.</p>

<p align="center">
  <a href="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml"><img src="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml/badge.svg?branch=main" alt="Integración continua"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="Apache License 2.0"></a>
</p>

<p align="center">
  <a href="#xdzip-download-and-install">Descargar</a> / <a href="#xdzip-using-xdzip">Uso</a> / <a href="#xdzip-format-support">Formatos compatibles</a> / <a href="#xdzip-build-from-source">Compilar desde el código fuente</a> / <a href="docs/es-ES/README.md">Documentación</a> / <a href="https://github.com/xiaodaozhi/xdzip/issues">Comentarios</a>
</p>

![Pantalla de inicio de xdzip](docs/es-ES/images/main-window.png)

<a name="xdzip-download-and-install"></a>

## Descargar e instalar

En Windows 11 x64, busca **XDZip** en Microsoft Store. Para descargar directamente u obtener la CLI autónoma, elige tu sistema en la [última versión estable de GitHub](https://github.com/xiaodaozhi/xdzip/releases/latest).

| Sistema | Entorno compatible | Descarga de GitHub |
| --- | --- | --- |
| Windows | Versiones de Windows 11 aún mantenidas, x86_64 | `setup.exe` por usuario o `.zip` portátil |
| macOS | macOS 14 o posterior, Apple Silicon (arm64), Intel (x86_64) a partir de la versión 0.3.2 | `.dmg` o paquete de aplicación `.app.zip` |
| Linux | Ubuntu 24.04 LTS, x86_64, X11, glibc 2.39 o posterior | Paquete `.deb` o directorio de ejecución `.tar.gz` |

Los archivos de escritorio empiezan por `xdzip-<version>-`. Los de la [CLI](#xdzip-command-line) autónoma empiezan por `xdzip-cli-<version>-`. Usa `SHA256SUMS` en la página de la versión para verificar la descarga directa. El instalador de Windows de GitHub no está firmado. La descarga de macOS usa una firma ad hoc de integridad y no está notarizada. Consulta la [guía de instalación](docs/es-ES/user-guide/install.md) para iniciar cada paquete y configurar las asociaciones de archivos.

Microsoft Store administra las actualizaciones de su edición y la publica independientemente de GitHub. Para las descargas de GitHub, comprueba si hay actualizaciones en **Acerca de xdzip**. La instalación desde la aplicación está disponible para las instalaciones de Windows por usuario que cumplan los requisitos, las aplicaciones de macOS instaladas en Aplicaciones y las instalaciones mediante DEB en Ubuntu. Actualiza las copias portátiles manualmente. Consulta [ajustes y actualizaciones](docs/es-ES/user-guide/settings-and-updates.md) y la [política de compatibilidad](docs/es-ES/engineering/support-policy.md).

**Nota sobre las versiones.** Esta página describe las funciones del código fuente actual. Para los paquetes publicados, consulta las notas de la versión correspondiente. Las compilaciones a partir del código fuente son versiones experimentales de desarrollo.

<a name="xdzip-using-xdzip"></a>

## Usar xdzip

Abre un archivo comprimido para explorar sus carpetas, buscar y ordenar entradas y elegir qué extraer. Las carpetas aparecen primero en ambos sentidos de ordenación. La interfaz ofrece vistas de lista y cuadrícula, propiedades de archivos, diez idiomas de interfaz seleccionables en Ajustes, temas claro y oscuro, y ajustes de tamaño de texto y densidad. El idioma predeterminado sigue el del sistema cuando es compatible y usa inglés de Estados Unidos en los demás casos. Un ZIP o ZIP64 ordinario de un solo archivo puede indexar hasta un millón de registros para la navegación. La mayoría de los demás formatos tienen límites inferiores. La extracción, la verificación del archivo completo y la modificación tienen límites independientes. Consulta el [manual de usuario](docs/es-ES/user-guide/README.md) y la [indexación de archivos grandes](docs/es-ES/engineering/large-index.md).

- **Vista previa del contenido.** Con la tarjeta de propiedades visible, selecciona un solo archivo para previsualizar automáticamente texto sin formato, imágenes de mapa de bits o SVG estático compatibles. macOS también admite HEIC y HEIF. La vista previa aparece una vez leído todo el contenido y realizadas las comprobaciones previstas por el formato. Puedes cancelar la operación. Consulta los [formatos y límites de la vista previa](docs/es-ES/engineering/content-preview.md), incluidos los tamaños y el presupuesto de descodificación.
- **Extraer y abrir.** Elige el destino y la regla para los conflictos de nombres, consulta el progreso y solicita la cancelación si es necesario. Los textos y las imágenes compatibles se abren por defecto en ventanas integradas. Puedes configurar cómo se abre cada tipo. La aplicación asociada abre una copia temporal verificada.
- **Crear y modificar.** Crea archivos ZIP, TAR, TAR.GZ, GZIP, BZip2, TAR.BZ2, Brotli, TAR.BR, XZ, TAR.XZ, LZ4, TAR.LZ4, Zstandard, TAR.ZST, LZH y 7z e imágenes de datos UDF 1.02 / ISO9660/Joliet. Windows x64 también permite crear ZIP autoextraíbles. Añade, reemplaza, mueve, renombra o elimina entradas en los archivos regulares de un único archivo que cumplan los requisitos. También puedes arrastrar archivos fuera de la lista o soltarlos en ella y confirmar que quieres añadirlos. Consulta la tabla para conocer los formatos y límites.
- **Verificar.** Comprueba un archivo completo en segundo plano sin escribir archivos. Las comprobaciones dependen del formato. TAR, ISO, UDF y Compound File (MSI), por ejemplo, permiten comprobar la estructura y la legibilidad sin sumas de comprobación del contenido por archivo. Consulta la [verificación de integridad](docs/es-ES/engineering/archive-checking.md).
- **Varios archivos comprimidos.** Se abren en pestañas nuevas de forma predeterminada. También puedes configurarlos para que se abran en ventanas nuevas. La sesión de inicio comparte el proceso de la aplicación y su icono en la bandeja. Las tareas en segundo plano siguen accesibles desde la lista de tareas al cerrar las vistas de navegación.
- **Acciones del gestor de archivos.** En las ediciones instaladas de Windows 11, usa **Mostrar más opciones** para el menú clásico. La edición de Microsoft Store también puede aparecer en el menú moderno. En Ubuntu usa Archivos (Nautilus) con la extensión instalada. En macOS, activa la extensión de Finder en los ajustes del sistema o usa el servicio de Finder registrado. Consulta la [extracción desde el gestor de archivos](docs/es-ES/user-guide/extract.md#xdzip-from-the-file-manager).

Al crear archivos comprimidos o añadir archivos se omiten los archivos `.DS_Store` y las carpetas `__MACOSX` y `_MACOSX`. La extracción comprueba las rutas y los permisos del destino, gestiona los conflictos de nombres y prepara los archivos en una ubicación temporal. Los formatos compatibles también verifican el contenido. El tratamiento de objetos especiales y enlaces depende del formato y del sistema. Consulta las [reglas de extracción segura](docs/es-ES/engineering/zip-safe-extraction.md).

<a name="xdzip-format-support"></a>

## Formatos compatibles

Consulta la tabla para saber si xdzip puede abrir, crear o modificar un archivo. «Modificar» incluye añadir, reemplazar, mover, renombrar o eliminar entradas dentro del archivo existente. La lectura y la verificación dependen del contenido real, el método de compresión y el tipo de registro. Al abrir un archivo por su extensión se inicia la detección. Para conocer los límites detallados, consulta el [registro de formatos integrados](docs/es-ES/engineering/format-registry.md) y la [guía de verificación de integridad](docs/es-ES/user-guide/checks-and-tasks.md).

| Formato | Explorar, extraer y verificar | Crear | Modificar |
| --- | --- | --- | --- |
| ZIP y archivos candidatos ZIPX/XPI/APK/IPA/CBZ | Store, Deflate, Deflate64, Shrink, Reduce, Implode, DCL Implode, PPMd, Zstandard, BZip2, LZMA y XZ, con perfiles ZipCrypto, AES-128/192/256 y multivolumen admitidos | ZIP con Store, Deflate, Zstandard, AES-256 y volúmenes numerados | Archivos ZIP/ZIPX aptos que usan los métodos indicados |
| TAR, TAR.GZ (incluido `.tgz`) | Archivos normales y carpetas. Las entradas dispersas GNU PAX 0.0, 0.1, 1.0 y GNU clásico de TAR se leen como bytes lógicos. Linux y macOS pueden restaurar enlaces simbólicos TAR que apunten a archivos y directorios seleccionados. | Compatible. TAR agrupa archivos sin comprimirlos | Archivos regulares de un solo archivo que cumplan los requisitos |
| GZIP (`.gz`) | Un archivo lógico, incluidos los miembros GZIP concatenados. Un TAR dentro de GZIP muestra su árbol TAR | Un archivo normal, Deflate 0/1/6/9 | No compatible |
| BZip2 | Un archivo normal, dentro de los límites de flujo y memoria | 1/6/9 | No compatible |
| LZMA Alone, Lzip v1 | Un archivo normal, dentro de los límites de flujo y memoria | No compatible | No compatible |
| TAR.BZ2 | Archivos normales y carpetas | 1/6/9 | Archivos que cumplan los requisitos |
| TAR.LZMA, TAR.LZ | Archivos normales y carpetas | No compatible | Archivos que cumplan los requisitos |
| XZ, TAR.XZ (incluido `.txz`) | Comprobaciones declaradas, LZMA2, Delta/BCJ y flujos concatenados | LZMA2 en los niveles 1/6/9, XZ con un archivo normal | TAR.XZ |
| LZ4, TAR.LZ4 | Tramas estándar, bloques independientes o enlazados, concatenación y comprobaciones declaradas | LZ4 en los niveles 1/6/9, LZ4 ordinario con un archivo normal | TAR.LZ4 |
| Zstandard, TAR.ZST (incluido `.tzst`) | Tramas estándar, ventanas admitidas, Huffman/FSE, desplazamientos repetidos y comprobaciones declaradas | Zstandard en los niveles 1/6/9, Zstandard ordinario con un archivo normal | TAR.ZST |
| 7z | Contraseñas, nombres de archivo cifrados, archivos sólidos y volúmenes numerados | Cifrado, archivos sólidos y volúmenes numerados | Archivos compatibles sin cifrar y de un solo volumen |
| DEB | Miembros ar habituales, vistas TAR de control y datos, perfiles admitidos de GZIP/XZ/Zstandard/BZip2/LZMA | No compatible | No compatible |
| LHA/LZH | Cabeceras de nivel 0–3, Store, LH1–LH7, LZS/LZ5 y CRC declarados | LH5 en los niveles 1/6/9, cabeceras de nivel 2, archivos normales y carpetas | Archivos aptos de nivel 2 con CRC por entrada |
| [PMA](docs/es-ES/engineering/pma-streams.md) | Nivel 0 con PM0/PM1/PM2, estructura CP/M exacta y CRC declarados | No compatible | No compatible |
| [ARJ](docs/es-ES/engineering/arj-streams.md) | Store y métodos 1–4, cabeceras verificadas y CRC-32 completo de los miembros, XOR | No compatible | No compatible |
| [ARC](docs/es-ES/engineering/arc-streams.md) | Store antiguo y nuevo, métodos 3–9, estructura exacta y CRC-16 completo de los miembros | No compatible | No compatible |
| [BH](docs/es-ES/engineering/bh-containers.md) | Miembros ordinarios `BH 05 07`, método 8 Deflate sin envoltura, tamaños exactos y CRC-32 | No compatible | No compatible |
| [ALZ](docs/es-ES/engineering/ace-alz-egg-format-sources.md) | Miembros de un solo volumen o de volúmenes divididos con Store, Deflate sin envoltura y BZip2 modificado por ALZ, tamaños exactos y CRC-32, ZipCrypto | No compatible | No compatible |
| [EGG](docs/es-ES/engineering/ace-alz-egg-format-sources.md) | EGG admite Store, Deflate sin envoltura, BZip2, AZO y LZMA con uno o varios bloques en archivos no sólidos, incluso con ZipCrypto o AES-128/256, LEA-128/256. Puede abrir un archivo EGG dividido desde cualquier volumen del mismo directorio. XDZip enlaza los volúmenes por los identificadores de sus cabeceras. Los grupos sólidos admiten los mismos perfiles si todos los segmentos cifrados usan la misma contraseña. | No compatible | No compatible |
| [PEA](docs/es-ES/engineering/disk-image-archive-format-sources.md) | PEA 1.x de un volumen, nombres UTF-8 y PCOMPRESS0–3. Admite contraseñas con AES, Twofish y Serpent en modo EAX de 128 y 256 bits, además de AES-128 HMAC-SHA1. El EAX triple admite además la derivación de claves con PBKDF2, scrypt y el modo híbrido. | No compatible | No compatible |
| [Compound File (MSI)](docs/es-ES/engineering/wim-msi-installer-format-sources.md#xdzip-compound-file-and-msi) | Explora almacenamientos y extrae flujos sin interpretar. Comprueba la estructura y la legibilidad | No compatible | No compatible |
| [NSIS (`.exe`)](docs/es-ES/engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx) | Explorar, comprobar y extraer archivos ordinarios de instaladores NSIS 3 Unicode compatibles. | No compatible | No compatible |
| ASAR | Archivos y carpetas almacenados, rangos de datos compartidos y SHA-256 declarados de archivos y bloques | No compatible | No compatible |
| Z, TAR.Z (incluido `.taz`) | Unix compress LZW, diccionarios de 9–16 bits y perfiles admitidos de CLEAR y alineación | No compatible | TAR.Z |
| Brotli, TAR.BR | Flujos ordinarios RFC 7932, ventanas de 10–24 bits y todas las transformaciones del diccionario estático | 1/6/9 | TAR.BR |
| AES Crypt (`.aes`) | Versiones 0–3, contraseña de apertura, HMAC de todo el texto cifrado y reglas de longitud específicas de la versión | No compatible | No compatible |
| UU/UUE, XXE | Líneas tradicionales con longitud declarada y envolturas begin-base64 admitidas, también con varios miembros | No compatible | No compatible |
| RAR | Formatos antiguos, RAR5 y extensiones de RAR 7, incluidas contraseñas y archivos sólidos y multivolumen | No compatible | No compatible |
| [WIM](docs/es-ES/engineering/wim-msi-installer-format-sources.md) | WIM y SWM sin compresión, XPRESS/LZX en bloques de 32 KiB o LZMS y ESD con uno o más grupos sólidos LZMS. Se pueden mostrar nombre, arquitectura y versión. La aplicación de escritorio muestra las imágenes y carga los directorios al elegir una. La búsqueda desde la raíz y la comprobación usan un índice paginado de hasta 8.388.608 entradas. Los índices grandes requieren espacio temporal privado. | No compatible | No compatible |
| VHD, VHDX, GHO | VHD/VHDX fijos, dinámicos y diferenciales con FAT, exFAT, NTFS (LZNT1) o ext2, ext3 o ext4 y desmontaje limpio. Flujos de sectores GHO/GHS experimentales. Lee archivos FAT y NTFS de una o varias particiones de Ghost 11.5.1 sin compresión o con compresión rápida o alta, incluidos los volúmenes GHS. Con la contraseña correcta se leen directamente los registros de archivo FAT y NTFS compatibles de Ghost 11.5.1 y las partes GHS. No se necesita Ghost, WSL2 ni un VHD intermedio. También se pueden leer registros de archivos NTFS sin cifrar en la estructura probada de Norton Ghost 2003. | No compatible | No compatible |
| CAB | Store, MSZip, Quantum, LZX y volúmenes en la misma carpeta | No compatible | No compatible |
| ISO | ISO9660, Joliet y Rock Ridge | Imagen de datos ISO9660 + Joliet | [XDZip ISO9660/Joliet](docs/es-ES/engineering/iso-creation.md) |
| UDF | UDF | UDF 1.02 | No compatible |
| ZIP SFX | ZIP autoextraíbles validados | Windows x64, Store/Deflate, `.sfx.exe` | No compatible |

- La lectura de ZIP admite ZipCrypto tradicional y WinZip AES-128/192/256. El cifrado cubre el contenido de los archivos y sus nombres siguen visibles. Los archivos divididos se pueden leer con `.zip.001`, PKZIP `.z01` y convenciones relacionadas. La creación usa volúmenes numerados. Consulta [extraer con contraseña](docs/es-ES/engineering/password-extraction.md) y [abrir archivos divididos](docs/es-ES/engineering/archive-opening.md).
- ZIP usa Deflate de forma predeterminada. Seleccione **ZIP (Zstandard)** o `--method zstd` para el método 93. El destinatario necesita un lector compatible. ZIP SFX solo admite Store y Deflate.
- Los flujos independientes LZMA Alone y Lzip v1 son de solo lectura. LZMA carece de suma de comprobación del contenido. La comprobación abarca la estructura, los tamaños y la legibilidad. Consulta [especificación de flujos de un solo archivo](docs/es-ES/engineering/single-file-streams.md) para las extensiones, las entradas, los límites de memoria y la admisión.
- XZ ejecuta las comprobaciones de contenido que declara cada flujo. Los flujos que declaran None solo permiten comprobar la estructura y la legibilidad. ZIPX lee los métodos ZIP indicados. Esto incluye WavPack para WAV sin pérdida y PPMd I con reinicio o recorte del modelo. Al editar ZIP/ZIPX se conservan los datos comprimidos y el método de las entradas que permanecen. Las entradas nuevas usan Deflate.
- Al modificar un 7z, se escriben por bloques los archivos conservados y añadidos en un archivo nuevo. Los límites son 8 GiB por archivo y 20 GiB por tarea. Los archivos ZIP (AE-2) y 7z compatibles con AES-256 y una sola contraseña conservan la protección al modificarlos. Los conjuntos numerados compatibles se pueden editar en una copia nueva sin modificar los originales. Consulta la [modificación de archivos comprimidos](docs/es-ES/engineering/archive-transfers.md).
- RAR / CAB son de solo lectura. La [creación de imágenes ISO](docs/es-ES/engineering/iso-creation.md) admite archivos normales y carpetas, un solo volumen, archivos de menos de 4 GiB y nombres Joliet de hasta 64 caracteres UCS-2 por componente. Solo pueden editarse las imágenes ISO que coincidan con la estructura de datos ISO9660/Joliet de XDZip. Las demás ISO y las UDF existentes son de solo lectura. Leer una imagen nunca la monta ni la ejecuta. Consulta la [especificación de RAR](docs/es-ES/engineering/rar-format-sources.md) y la [especificación de los motores de formato](docs/es-ES/engineering/native-codecs.md).
- La [creación de SFX](docs/es-ES/engineering/sfx-creation.md) produce un extractor ZIP autónomo para Windows x64 sin Qt ni una instalación de xdzip. Permite elegir el destino, tratar conflictos y cancelar, y nunca ejecuta los archivos extraídos. No admite contraseñas, volúmenes ni comandos de inicio automático. Los `.exe` genéricos quedan fuera de las asociaciones de archivos.
- DEB muestra `members/`, `control/` y `data/` como vistas de exportación. Extraer todo incluye los miembros sin procesar y el contenido expandido. No se instala nada ni se ejecutan scripts. Control admite datos sin comprimir, GZIP, XZ y Zstandard. Datos admite también BZip2 y LZMA. La verificación confirma la legibilidad del contenedor y las comprobaciones declaradas, sin autenticar el paquete. Consulta la [especificación de DEB](docs/es-ES/engineering/deb-containers.md).
- Z y TAR.Z permiten comprobar la estructura y la legibilidad, sin sumas de comprobación. No se pueden crear archivos Z independientes ni reparar flujos antiguos dañados. Consulta [especificación de Unix compress](docs/es-ES/engineering/compress-streams.md).
- UU/UUE y XXE comprueban la estructura y la legibilidad sin sumas de comprobación. Las rutas y modos de las cabeceras no conceden permisos de escritura ni de ejecución. La codificación GNU de nombres y la reparación de archivos en varias partes quedan fuera del [perfil de envolturas de texto](docs/es-ES/engineering/text-envelopes.md).
- Abrir o extraer un ASAR de solo lectura no inicia su aplicación. Los datos externos `unpacked` y los enlaces declarados son visibles, pero están fuera del alcance. No se accede a carpetas vecinas ni se restaura el permiso de ejecución. Los hashes opcionales detectan daños. Sin hash solo se comprueba la estructura y la legibilidad. Consulta la [especificación de ASAR](docs/es-ES/engineering/asar-containers.md).
- Abre los instaladores NSIS compatibles con el selector de archivos. XDZip lee los archivos como datos del contenedor y comprueba el CRC del instalador cuando está presente.
- La creación LHA/LZH utiliza LH5, cabeceras de nivel 2 y nombres UTF-8. Las herramientas antiguas de Windows pueden mostrar los nombres con su página de códigos. Se pueden modificar los archivos aptos de nivel 2. Los nombres antiguos se descodifican antes de interpretar los separadores. La descodificación del contenido verifica los CRC presentes. Las entradas antiguas sin CRC solo permiten comprobar la estructura y la legibilidad. No se admiten contraseñas, volúmenes ni reparación. PMA utiliza un perfil separado de solo lectura. Consulta [especificación de LHA](docs/es-ES/engineering/lha-containers.md).
- ARJ es de solo lectura. Los miembros binarios y de texto antiguo entregan los bytes cubiertos por el CRC sin convertir los saltos de línea. No se admiten volúmenes, perfiles de recuperación o seguridad, enlaces ni objetos especiales. Los métodos desconocidos siguen visibles e impiden que la verificación del archivo completo tenga éxito.
- ARC sigue siendo de solo lectura. Use `--password-stdin` con `xdzip test` o `xdzip extract` para leer ARC Garble con contraseña ASCII. Sin contraseña se comprueba como ARC ordinario. [ARC](docs/es-ES/engineering/arc-streams.md)
- BH admite para lectura el perfil `BH 05 07` de método 8 Deflate sin envoltura. Excluye métodos desconocidos, cifrado, carpetas, volúmenes, datos finales y prefijos SFX.

- Puedes verificar un ZIP con índice en disco completo y extraer los archivos normales seleccionados dentro de los límites de la tarea. La modificación sigue deshabilitada. [indexación de archivos grandes](docs/es-ES/engineering/large-index.md)
- Los GZIP ordinarios y los candidatos XPI/APK/IPA/CBZ derivados de ZIP siguen la [especificación de flujos de un solo archivo](docs/es-ES/engineering/single-file-streams.md). Las codificaciones antiguas se detectan cuando es posible. Los nombres cortos o las codificaciones mezcladas no siempre se pueden identificar de forma inequívoca. Consulta la [codificación de nombres](docs/es-ES/engineering/filename-encoding.md).

- AES Crypt requiere la contraseña de apertura antes de mostrar metadatos. Todos los MAC del texto cifrado deben ser válidos. Las versiones 0–2 dejan sin autenticar el resto de la longitud final y las extensiones no otorgan permisos. Consulta la [especificación de AES Crypt](docs/es-ES/engineering/aescrypt-envelopes.md).

- La detección de Brotli y TAR.BR sin firma inequívoca exige validar todo el contenido. El formato no incluye suma de comprobación. Brotli usa una ventana de 64 KiB, metabloques sin comprimir y referencias hacia atrás. La salida puede ser mayor. Se pueden editar archivos TAR.BR compatibles. Los diccionarios compartidos y las extensiones de ventana grande no se admiten en [perfil de Brotli admitido](docs/es-ES/engineering/brotli-streams.md).

<a name="xdzip-command-line"></a>

## Línea de comandos

La CLI autónoma funciona sin Qt ni sesión gráfica. Puede listar, extraer, crear, ampliar y probar archivos comprimidos, y generar JSON. Descomprime el archivo de distribución `xdzip-cli-<version>-` y ejecuta `./bin/xdzip --help` en macOS o Linux, o `.\bin\xdzip.exe --help` en Windows PowerShell. Mantén el proceso auxiliar incluido junto al ejecutable. La [guía rápida de la CLI](docs/es-ES/integration/README.md) explica los primeros comandos y cómo instalarla en PATH. También puedes compilarla desde el código fuente.

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/cli.py build
python3 scripts/cli.py test
build/cli/bin/xdzip --help
build/cli/bin/xdzip list archive.zip --json
build/cli/bin/xdzip list archive.zip --include "*.txt" --jsonl
build/cli/bin/xdzip batch jobs.jsonl
build/cli/bin/xdzip volumes data.zip.002 -C output
build/cli/bin/xdzip volumes data.7z.001 -C output --volume-size 10MiB
build/cli/bin/xdzip recover damaged.zip --json
build/cli/bin/xdzip extract archive.zip -C output
```

En Windows, usa `python` y añade `.exe` al nombre del ejecutable. En Linux, la ejecución requiere OpenSSL 3 y los certificados del sistema. Para compilar se necesitan también `libssl-dev` y `pkg-config`. Consulta la [guía de la CLI](docs/es-ES/engineering/command-line.md) para ver el uso de contraseñas, el modo no interactivo, los códigos de salida, la instalación del comando y los límites de actualización.

<a name="xdzip-build-from-source"></a>

## Compilar desde el código fuente

La interfaz de escritorio usa Qt Quick/QML y se conecta al núcleo Rust mediante una capa fina de C++. Los formatos, las consultas y las tareas son independientes de Qt. Los lectores de 7z, RAR, CAB, ISO y UDF y el escritor de 7z usan procesos auxiliares aislados. La creación de ISO se ejecuta en el proceso principal de Rust. El SFX autónomo de Windows usa cuadros de diálogo del sistema sin Qt.

La documentación está en `docs/`. Los parámetros visuales, la terminología y las listas de dependencias que usan los generadores y las comprobaciones se encuentran en `specs/`. Los diseños de alta fidelidad se encuentran en `design/hifi/`.

Instala Python 3.10+, Git, CMake 3.24+, Ninja, rustup y el compilador y SDK de tu plataforma. A continuación, descarga el código fuente y compílalo. Si ya has clonado el repositorio para la CLI, empieza por `prepare`.

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/desktop.py prepare --install-rust --install-qt
python3 scripts/desktop.py doctor
python3 scripts/desktop.py build
python3 scripts/desktop.py test
```

En Windows, usa un entorno de desarrollo MSVC x64. En macOS, usa un terminal Apple Silicon nativo y Xcode Command Line Tools. La cadena de herramientas predeterminada de Qt 6.8.2 está en `build/toolchain/`. Usa `--qt-prefix` si ya tienes Qt instalado. La [guía de compilación](docs/es-ES/engineering/developer-build.md) cubre dependencias, inicio, empaquetado y verificación. La CLI y el escritorio usan puntos de entrada de compilación independientes. La compilación de escritorio también incluye una CLI privada cuyo punto de entrada debe activarse de forma explícita.

Los paquetes de desarrollo son experimentales. También puedes descargar los archivos de desarrollo de Windows y Linux de ejecuciones manuales correctas del [flujo de componentes de Qt](https://github.com/xiaodaozhi/xdzip/actions/workflows/qt-components.yml). La CI habitual no genera paquetes de desarrollo automáticamente.

<a name="xdzip-documentation-and-contributing"></a>

## Documentación y contribuciones

| Tema | Dónde empezar |
| --- | --- |
| Uso de escritorio y scripts | [Manual de usuario](docs/es-ES/user-guide/README.md), [integración por línea de comandos](docs/es-ES/integration/README.md) |
| Diseño e implementación del producto | [Referencia técnica](docs/es-ES/reference/README.md) |
| Privacidad y tratamiento de datos | [Política de privacidad](PRIVACY.md), [versión en chino](PRIVACY.zh-CN.md) |
| Compilar y contribuir | [Guía de contribución](docs/es-ES/contributing/README.md) |
| Cambios y trabajo previsto | [Registro de cambios](CHANGELOG.es-ES.md), [incidencias de GitHub](https://github.com/xiaodaozhi/xdzip/issues) |
| Contribuciones | [Normas de contribución](CONTRIBUTING.md), [código de conducta](CODE_OF_CONDUCT.md) |
| Políticas del proyecto | [Gobernanza](GOVERNANCE.md), [seguridad](SECURITY.md) |

Agradecemos los comentarios y las contribuciones. Al informar de un error, incluye la versión o el commit, el sistema y la arquitectura, los pasos para reproducirlo y el resultado obtenido. Genera tus propias muestras y evita incluir información sensible. Comunica los problemas de seguridad en privado mediante [Report a vulnerability](https://github.com/xiaodaozhi/xdzip/security/advisories/new).

<a name="xdzip-license"></a>

## Licencia

El contenido original del proyecto tiene la [licencia Apache 2.0](LICENSE). Consulta [COPYRIGHT](COPYRIGHT). Qt, los códecs, las fuentes y las demás dependencias están sujetos a sus propias licencias. La [documentación de licencias](docs/es-ES/engineering/licensing.md) enumera fuentes y avisos. Las versiones oficiales no incluyen un archivo independiente con el código fuente correspondiente. Consulta la [entrega de código fuente](docs/es-ES/engineering/source-delivery.md). Se mantienen las obligaciones aplicables sobre código fuente, reenlazado y avisos. Cada versión candidata requiere su propia revisión. Los registros históricos están en [#4](https://github.com/xiaodaozhi/xdzip/issues/4) y [#53](https://github.com/xiaodaozhi/xdzip/issues/53).
