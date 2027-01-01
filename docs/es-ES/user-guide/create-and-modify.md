# Crear y modificar archivos comprimidos

[English](../../user-guide/create-and-modify.md) | [简体中文](../../zh-CN/user-guide/create-and-modify.md) | [繁體中文](../../zh-TW/user-guide/create-and-modify.md) | [日本語](../../ja-JP/user-guide/create-and-modify.md) | [한국어](../../ko-KR/user-guide/create-and-modify.md) | [Français](../../fr-FR/user-guide/create-and-modify.md) | [Deutsch](../../de-DE/user-guide/create-and-modify.md) | Español | [Português (Brasil)](../../pt-BR/user-guide/create-and-modify.md) | [Русский](../../ru-RU/user-guide/create-and-modify.md)

<a name="xdzip-create-an-archive"></a>

## Copiar archivos y carpetas entre archivos comprimidos

Abre ambos archivos en la misma instancia de XDZip. Copia la selección, cambia de pestaña o ventana y pega en la carpeta de destino. También puedes arrastrarla a otra pestaña o a la lista, carpeta o árbol de otra ventana. Revisa el destino y los conflictos y pulsa **Copiar**. Las carpetas con el mismo nombre se combinan. Para los archivos puedes preguntar, omitir, renombrar o sobrescribir. Se conserva el origen. Introduce su contraseña cuando se solicite.

## Crear un archivo comprimido

1. Abre la ventana de creación desde la página de bienvenida o con **Nuevo**. Añade archivos o carpetas y revisa la lista de orígenes.
2. Indica el nombre y el destino. Elige un formato y una de sus opciones de compresión. ZIP es habitual para compartir. Consulta la [tabla de formatos](../../../README.es-ES.md#xdzip-format-support) para ver las opciones de creación. Un flujo de archivo único como GZIP solo admite un archivo normal.
3. ZIP y 7z permiten usar cifrado y volúmenes divididos cuando las opciones seleccionadas lo admiten. Elige ISO para una imagen de disco de datos o el perfil SFX de Windows x64 para un ZIP autoextraíble. Inicia la operación y consulta el resultado para saber qué archivos se guardaron. [Contraseñas y volúmenes](passwords-and-volumes.md)
4. Si tienes que cancelar o repetir la operación, revisa primero el resultado. El archivo comprimido se prepara en un área temporal antes de publicar el resultado terminado.

<a name="xdzip-add-replace-or-move-files"></a>

## Convertir o guardar una selección

En **Más**, elige **Convertir archivo** o convierte todos los archivos comprimidos de la ventana. Para una parte, selecciona los archivos o carpetas y elige **Guardar la selección como archivo** en el menú contextual. Define destino, formato, compresión y, si procede, una nueva contraseña y el tamaño de los volúmenes. Se conservan los originales y las carpetas vacías. Pueden perderse comentarios, permisos y precisión de las fechas.

## Ajustes y exclusiones

En las opciones de compresión, elige **Gestionar**, escribe un nombre y guarda. Tras reiniciar puedes elegir el ajuste, actualizarlo con el mismo nombre o borrarlo. Incluye formato, nivel, tamaño de volumen, opciones de cifrado, compresión sólida, nombre automático y exclusiones. Elige un nombre manual o el del primer elemento con o sin fecha. Introduce la contraseña cada vez. No se guardan contraseñas, rutas de entrada, destinos ni nombres de salida concretos.

Separa las reglas con punto y coma, por ejemplo `*.tmp; cache/; **/build/*.o`. Comprueba el contenido en el archivo creado.

La **vista previa** muestra los elementos incluidos, las exclusiones, las reglas y los nombres potencialmente sensibles. Solo se comprueban los nombres localmente. Excluya un elemento para repetir el análisis o restáurelo en la lista de exclusiones. Revise los cambios. Además de las reglas manuales, puede activar archivos `.gitignore` anidados o indicar un archivo de reglas en cada raíz.

La compresión separada produce un archivo por origen. `{name}`, `{dir}`, `{date}`, `{time}` y `{n:03}` representan nombre, carpeta superior, fecha, hora y número de tres cifras. Guarde la plantilla como ajuste y añada números para evitar duplicados. La cancelación conserva los resultados terminados y el reintento los omite. En ZIP y 7z se estima según el tamaño sin comprimir. Para volver a dividir se usa el flujo existente.

Comprueba los archivos, el destino, el formato y el nivel. Abre las opciones avanzadas para configurar volúmenes, nombres, exclusiones y cifrado. Selecciona un ajuste e introduce un nombre nuevo para cambiarle el nombre o copiarlo. Puedes ordenar los ajustes y elegir uno predeterminado. Al borrarlo se restaura el ajuste integrado.

Busca rutas o abre una carpeta en la vista previa. Marca varios elementos para excluirlos o restaurarlos desde las exclusiones manuales. Para las exclusiones por regla, modifica la regla. Distingue los orígenes por el nombre de salida al comprimir por separado. El resultado muestra ambos tamaños, la diferencia, la proporción y el tiempo.

## Añadir, sustituir o mover archivos

Abre un archivo ZIP/ZIPX, 7z, LHA/LZH, TAR o TAR comprimido compatible y ve a la carpeta de destino dentro de él. Arrastra archivos o carpetas locales a la lista o cuadrícula, revisa la selección y confirma la adición. Una ruta idéntica detiene la adición y conserva el archivo original. Para mover una entrada existente, arrástrala a otra carpeta del mismo archivo comprimido y confirma. Si la arrastras fuera de la ventana, exportas una copia. [Arrastrar y soltar según la plataforma](../engineering/archive-transfers.md)

Antes de añadir, revisa las rutas de origen en la lista de conflictos de nombres. Se muestran los nombres ya usados en el destino, los repetidos en la selección y las rutas ocupadas por carpetas. Quita los elementos en conflicto o cámbiales el nombre en el disco y vuelve a seleccionarlos. Si recuperas un origen, pulsa «Volver a comprobar». El formato puede admitir nombres que solo difieren en mayúsculas o en la representación Unicode.

Al crear y añadir se omiten los archivos `.DS_Store` y los directorios `__MACOSX` y `_MACOSX`. Las posibilidades de modificación dependen del formato, contenido y origen. Los archivos comprimidos cifrados, divididos o con índice en disco no se pueden modificar por esta vía. Si no se puede editar, extrae el contenido en una carpeta nueva y crea otro archivo comprimido. [Reglas de modificación y arrastre](../engineering/archive-transfers.md)

Abra un conjunto numerado completo ZIP o 7z y elija **Gestionar volúmenes** en **Más**. Añada archivos a la raíz y, si lo desea, sustituya los del mismo nombre. Para eliminar elementos, selecciónelos antes de abrir el diálogo. Revise la acción y el nombre nuevo y elija **Guardar copia**. Los conjuntos numerados compatibles se pueden editar en una copia nueva sin modificar los originales.

<a name="xdzip-rename-or-delete-entries"></a>

## Cambiar el nombre de las entradas o eliminarlas

En una carpeta normal de un archivo comprimido editable, haz clic con el botón derecho en un archivo o carpeta de la lista o cuadrícula. Si el elemento ya estaba seleccionado, se conserva la selección. Si no lo estaba, solo se selecciona ese elemento.

- Haz clic derecho en un espacio vacío para crear una carpeta o un archivo de texto vacío. Selecciona varios elementos para previsualizar sustituciones literales o con expresiones regulares, prefijos y sufijos, numeración en el orden visible o cambios de mayúsculas y minúsculas. Renombrar una carpeta actualiza todas las rutas que contiene.
- **Eliminar** admite uno o más elementos seleccionados. Antes de confirmar, comprueba el nombre o el número de elementos. Al eliminar una carpeta, también se elimina todo su contenido. Si eliminas todos los elementos de la raíz, el archivo comprimido sigue disponible como archivo vacío. Si el archivo vacío se abriría como un flujo comprimido independiente, usa una extensión TAR compuesta como `.tar.xz`.

Puedes renombrar, eliminar, copiar o guardar como otro archivo los resultados seleccionados. [Reglas de modificación de archivos comprimidos](../engineering/archive-transfers.md)

## Gestionar archivos

En **Más**, abra **Gestionar archivos**. Invierta la selección o use `*.txt`, `type:dir` o `ext:jpg,png` en la lista o los resultados. Deshaga y rehaga con Ctrl+Z y Ctrl+Y (Command+Z y Shift+Command+Z en macOS).

Compruebe los duplicados por contenido y conserve una copia por grupo según la ruta o la fecha. La sincronización desde la carpeta local conserva los archivos exclusivos del comprimido. Confirme por separado el borrado en espejo. Los cambios requieren reconstruir el archivo completo.

Se guardan hasta 10 pasos en memoria por pestaña. No se pueden deshacer cambios si ambas versiones superan 128 MiB en total, tras cambios externos o al borrar el historial. Una nueva edición elimina la opción de rehacer. Solo se limpia la caché verificada e inactiva de más de 7 días.

Antes de eliminar, elija **Guardar copia** para guardar la selección en un archivo nuevo sin modificar el original. También puede exportar una copia antes de guardar texto o aplicar cambios externos. Consulte las condiciones para deshacer en la confirmación. El espejo indica las cantidades de eliminaciones, sustituciones y adiciones. Compruebe las cantidades de tareas y registros antes de borrar. Cierre el menú para cancelar.

La barra de estado de la pestaña muestra brevemente el resultado y permite deshacer si hay un registro válido. Tras un cambio externo, resuelva las ediciones pendientes antes de recargar o posponga la recarga. Si falla la creación, extracción o cambio de nombre y la selección sigue vigente, elija **Revisar ajustes**. Vuelva a introducir la contraseña y compruebe el destino. Si la extracción fue parcial, reintente solo los elementos pendientes desde los resultados.
