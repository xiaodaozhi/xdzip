<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# Fuentes y licencias de WIM, MSI y formatos de instaladores

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | Español | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

Esta página describe las referencias técnicas, restricciones de licencia y requisitos para admitir WIM, MSI y formatos de instaladores. Las referencias permanecen en `build/toolchain/references` o enlazan a especificaciones públicas; ninguna es una dependencia del producto.

<a name="xdzip-wim"></a>

## WIM

- Implementación de referencia: `ebiggers/wimlib`, commit `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- El repositorio ofrece GPLv3+ para el proyecto y una opción LGPL-2.1+ condicionada para la biblioteca. La opción LGPL depende de que las dependencias de terceros, como `libntfs-3g`, no impongan condiciones GPL.

WIM y SWM sin compresión, XPRESS/LZX en bloques de 32 KiB o LZMS y ESD con uno o más grupos sólidos LZMS. Se pueden mostrar nombre, arquitectura y versión. La aplicación de escritorio muestra las imágenes y carga los directorios al elegir una. La búsqueda desde la raíz y la comprobación usan un índice paginado de hasta 8.388.608 entradas. Los índices grandes requieren espacio temporal privado.

**VHD, VHDX, GHO**

VHD/VHDX fijos, dinámicos y diferenciales con FAT, exFAT, NTFS (LZNT1) o ext2, ext3 o ext4 y desmontaje limpio. Flujos de sectores GHO/GHS experimentales. Lee archivos FAT y NTFS de una o varias particiones de Ghost 11.5.1 sin compresión o con compresión rápida o alta, incluidos los volúmenes GHS. También se pueden leer registros de archivos NTFS sin cifrar en la estructura probada de Norton Ghost 2003.

Abra `disk.gho` junto a `disk001.ghs` o `disk0001.ghs`. Los nombres cortos FAT usan GBK y, si falla, CP437. La columna de atributos muestra detalles de la imagen. Use `disk.parent.vhdx` o indique en `XDZIP_VHD_PARENT` el nombre del archivo padre de la misma carpeta. Si no se indica, se buscan coincidencias únicas de ID en hasta 1024 archivos de la carpeta. VHD sigue la misma regla, con 1024 niveles como máximo. La reproducción del registro VHDX solo puede ampliar la vista en memoria. El diagnóstico permite elegir un disco padre externo por ruta absoluta. La búsqueda automática es local y se valida cada ID. Para varios niveles use `XDZIP_VHD_PARENTS` en orden con el separador de rutas del sistema. VHD y VHDX cargan carpetas bajo demanda. Si falla un sistema de archivos, otras particiones pueden seguir accesibles. Pruebe la imagen completa.

También puede abrir una parte GHS o SWM numerada junto a la primera. Si cambió los nombres o las carpetas, indique todas las rutas absolutas en orden en `XDZIP_IMAGE_PARTS`, con el separador de listas de rutas del sistema. Abra la primera ruta. Se comprueban las cabeceras y el orden. Los atributos muestran las etiquetas disponibles y el número de discos primarios. Una entrada FAT o NTFS dañada puede mostrar una advertencia sin impedir la lectura de archivos independientes. En los archivos Ghost NTFS compatibles se verifican todos los flujos asignados y solo se extrae el flujo sin nombre.

Con la contraseña correcta se leen directamente los registros de archivo FAT y NTFS compatibles de Ghost 11.5.1 y las partes GHS. No se necesita Ghost, WSL2 ni un VHD intermedio.

Para otros formatos, use una copia autorizada de Ghost para DOS y FreeDOS 1.3 desde el diagnóstico o el script en Linux o Windows con WSL2. Proteja el VHD sin cifrar. A partir de 4 GiB en total se requiere NTFS-3G. El disco temporal con la reserva debe ocupar menos de 2 TiB.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

Indique la capacidad del disco o de la partición en MiB con `--size-mib`. Para la partición 2 en NTFS, añada `--partition 2 --partition-type ntfs`. Indique los volúmenes en orden con `--span`. Reserve espacio temporal privado y una carpeta de destino de confianza que admita enlaces físicos.

VHD, VHDX y GHO admiten hasta 8 388 608 entradas. El índice temporal admite 4 GiB y cada análisis lee hasta 8 GiB de metadatos. NTFS lee la tabla maestra por páginas y limita la memoria de los registros activos. Las imágenes complejas pueden alcanzar antes estos límites. Se mantienen los límites de selección. Los recursos WIM se verifican con SHA-1. Sin montaje ni escritura.

<a name="xdzip-compound-file-and-msi"></a>

## Compound File y MSI

- Microsoft [MS-CFB] es la principal especificación pública: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . La página publica revisiones en PDF/DOCX y un aviso de propiedad intelectual que permite implementar la tecnología descrita; las licencias de patentes siguen sujetas a los programas aplicables de Microsoft.
- Antes de interpretar contenido específico de MSI, un lector CFB debe gestionar la asignación de sectores y FAT/DIFAT, el recorrido del árbol rojo-negro de directorios, la asignación de mini-streams, los límites de tamaño de los flujos y la detección de ciclos.

Un lector independiente de metadatos CFB es técnicamente viable y ya está implementado en la parte de solo lectura `xdzip-codec-cfb`. Antes de exponer filas de almacenamientos y flujos, valida las cabeceras CFB 3.0/4.0, incluidas las bases de sector de 512 y 4096 bytes, las cadenas FAT/DIFAT, el árbol de directorios, la asignación de mini-streams, los límites de tamaño de los flujos y los ciclos. La copia de flujos sin procesar solo está disponible cuando coincide la instantánea inmutable de metadatos. Las tablas MSI, los archivos cabinet integrados, las acciones personalizadas y las transformaciones quedan fuera del contrato: no se ejecutan instaladores, no se interpretan acciones personalizadas, no se instalan paquetes ni se escriben cambios de vuelta. La extensión `.msi` no concede permiso de ejecución. Las pruebas automatizadas del códec y del entorno de ejecución cubren las muestras y la evidencia de ejecución.

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS y otros SFX

- Fuente de referencia de NSIS: `kichik/nsis`, commit `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- Su archivo `COPYRIGHT` indica zlib/libpng para la mayor parte del código y el compresor zlib, bzip2 para el módulo bzip2 y Common Public License 1.0 para el módulo LZMA.
- Los archivos NSIS son instaladores ejecutables con scripts y contenido integrado. Un analizador debe permanecer fuera del límite de ejecución, acotar los intervalos de cabecera y contenido y separar los métodos de compresión del comportamiento del instalador.
- El código público define el registro fijo `firstheader`: `flags`, `0xDEADBEEF`, las palabras de firma `NullsoftInstallSystem`, `length_of_header` y `length_of_all_following_data`. XDZip valida este registro y analiza los encabezados y registros de archivo compatibles sin ejecutar el código de inicio PE.

XDZip lee los archivos ordinarios de instaladores NSIS 3 Unicode estándar. Admite Store, Deflate, NSIS BZip2 y LZMA, incluidos los archivos sólidos con los tres últimos métodos. Comprueba el intervalo físico y el CRC del instalador cuando está presente. NSIS Deflate admite bloques sin comprimir con o sin `NLEN`. `$INSTDIR` corresponde a la raíz del archivo. `$EXEDIR`, `$TEMP` y `$PLUGINSDIR` se conservan como nombres de carpetas internas y nunca se convierten en rutas del sistema. Las rutas no resueltas reciben nombres numerados bajo `NSIS/entries`. Las instrucciones de archivo repetidas se conservan como entradas independientes. Otras estructuras pueden mostrar una fila de metadatos acotada `NSIS/firstheader`. La extracción estática procesa hasta 64 MiB de entrada y 128 MiB de datos decodificados. El código y los archivos del instalador se tratan como datos. Puedes abrirlos con el selector de archivos o la línea de comandos.

<a name="xdzip-admission-gates"></a>

## Requisitos de admisión

1. Fijar las revisiones del código y los hashes de los textos de licencia antes de usar una herramienta de referencia.
2. Crear muestras completas y redistribuibles para cada contenedor y método de compresión admitido; una muestra que solo contenga la cabecera no es suficiente.
3. Mantener el análisis de CFB/WIM/NSIS independiente de Qt y de las API de instalación, montaje, registro o ejecución de scripts.
4. Añadir entradas al entorno de ejecución, la CLI y el escritorio solo después de superar las pruebas de identidad física exacta, entradas duplicadas, límites de ciclos, límites acumulados de entrada, trabajo y salida, cancelación, modificación del origen y fallo terminal.
5. Mantener los componentes de referencia GPL/LGPL/CPL en build/toolchain, salvo que una decisión independiente sobre dependencias y licencias cambie expresamente la política del producto.
