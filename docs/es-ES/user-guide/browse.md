# Explorar, seleccionar y previsualizar archivos

[English](../../user-guide/browse.md) | [简体中文](../../zh-CN/user-guide/browse.md) | [繁體中文](../../zh-TW/user-guide/browse.md) | [日本語](../../ja-JP/user-guide/browse.md) | [한국어](../../ko-KR/user-guide/browse.md) | [Français](../../fr-FR/user-guide/browse.md) | [Deutsch](../../de-DE/user-guide/browse.md) | Español | [Português (Brasil)](../../pt-BR/user-guide/browse.md) | [Русский](../../ru-RU/user-guide/browse.md)

1. Abre un archivo comprimido. Para entrar en una carpeta, usa el árbol de directorios o haz doble clic en su fila. Usa la ruta de navegación para regresar a una carpeta superior.
2. Escribe parte de un nombre y pulsa Intro. La búsqueda incluye la carpeta actual y sus subcarpetas. Elige vista de lista o de cuadrícula y un orden. Las carpetas se muestran antes que los archivos en ambos sentidos.
3. Selecciona entradas mediante las casillas o las teclas de selección de tu sistema. **Seleccionar todo** se aplica a la consulta actual e incluye las filas fuera de la vista. Antes de extraer, comprueba cuántos elementos has seleccionado.
4. Con las propiedades visibles, selecciona un solo archivo para ver su vista previa. Pasa el puntero sobre la vista previa y pulsa el icono de recarga de la esquina superior derecha. Si seleccionas varios elementos, la tarjeta mostrará un aviso. Los textos compatibles deben usar UTF-8 o UTF-16 con BOM y ocupar hasta 256 KiB. Las imágenes tienen otros límites de tamaño. Solo se admite un subconjunto de SVG estático. HEIC/HEIF está disponible en macOS. Si el archivo no se puede previsualizar, puedes extraerlo si su entrada lo permite. [Formatos y límites de la vista previa](../engineering/content-preview.md)

En Propiedades puedes cambiar el texto de ejemplo y el tamaño de las fuentes TTF y OTF. Los cuadros tachados indican glifos ausentes. «Ver datos multimedia» muestra duración, códecs, resolución, fotogramas por segundo, frecuencia de muestreo y canales disponibles por pista, sin reproducción.

Haz doble clic en un archivo, pulsa Intro o elige **Abrir** en su menú. Los textos, imágenes y PDF compatibles se abren de forma predeterminada con las herramientas integradas. En **Configuración / General**, elige por separado cómo abrir textos, imágenes y PDF. Las tres ventanas ofrecen **Exportar** y **Más acciones / Abrir con la aplicación asociada**. La aplicación asociada recibe una copia temporal de la entrada guardada. **Guardar** en el editor integrado reemplaza la entrada del archivo comprimido. Puedes consultar y exportar el texto de más de 16 MiB o de un archivo comprimido de solo lectura. [Apertura temporal](../engineering/archive-opening.md)

En el editor, Ctrl+G salta a una línea. El pie indica línea, columna, codificación y fin de línea. En **Más** puede ajustar líneas, resaltar sintaxis y formatear JSON. Active `.*` para expresiones regulares. Al reemplazar, `$1` inserta el primer grupo y `$$` un signo de dólar.

En Más, busca `12:34:56` o `2026-03-21 12:34:56` para ir a la primera coincidencia y volver después al punto anterior. Separa hasta ocho palabras de 64 caracteres con punto y coma. Aplica el campo vacío para borrar. La vista hexadecimal busca `50 4B` entre páginas y acepta desplazamientos desde cero como `16` o `0x10`. Selecciona de uno a ocho bytes para ver valores sin signo LE y BE. La copia conserva el orden.

Si el texto se ve mal, vuelva a abrirlo con otra codificación antes de editar. Elija la codificación al guardar y revise los cambios. La vista hexadecimal muestra los bytes guardados. Si se perderían datos, elija UTF-8. Para archivos no compatibles, abra la vista hexadecimal desde el menú contextual.

Haz clic en un número de línea para resaltar toda la línea lógica, incluidas las partes que se ajustan al ancho. Vuelve a hacer clic para quitar el resaltado. Puedes marcar varias líneas, incluso en archivos de solo lectura. El resaltado de líneas se muestra junto con las coincidencias de búsqueda y se elimina al cerrar la ventana del editor.

Para elegir cómo abrir un archivo una sola vez, usa el menú contextual **Abrir con / Abrir con la herramienta integrada** o **Abrir con / Abrir con la aplicación asociada**.

Los archivos comprimidos se abren en pestañas de forma predeterminada. Puedes cambiar el ajuste para abrirlos en ventanas separadas. Un ZIP/ZIP64 normal en un único archivo puede indexar hasta un millón de registros físicos. En los índices grandes, las filas se cargan cuando hacen falta. Puedes verificar un ZIP con índice en disco completo y extraer los archivos normales seleccionados dentro de los límites de la tarea. La modificación sigue deshabilitada. [Límites de los archivos grandes](../engineering/large-index.md)

En el visor, usa Alt+Left o Alt+Right para recorrer los archivos del mismo tipo en el orden de la lista actual. Guarda los cambios antes. En Más puedes activar o desactivar el guardado del cursor, la posición y el ajuste de línea, así como borrar el historial. Está desactivado por defecto y en modo privado. Si el origen cambia, se vuelve al inicio. Los resultados de búsqueda tienen prioridad.

En vistas previas de imágenes, PDF y documentos, usa Ctrl++ y Ctrl+- para el zoom, Ctrl+1 para el tamaño real, Ctrl+2 para ajustar al ancho y Ctrl+0 para restablecer. El texto se redistribuye y se conservan los límites de renderizado de PDF.

Tras editar externamente, solo puedes actualizar un original escribible si únicamente cambió la copia temporal. Si cambió el original, exporta la copia a otra ubicación.

## Vista previa de documentos

En Configuración, General, **Abrir archivos PDF**, elige el visor integrado o la aplicación del sistema. Al actualizar se conserva la opción anterior de los archivos de texto. Después se guardan por separado. La barra inferior permite cambiar de página, ajustar el zoom, girar y actualizar. El menú de la barra de título ofrece página única, lectura continua y texto sin formato. Puedes buscar con distinción de mayúsculas, palabras completas y expresiones regulares. Los PDF son de solo lectura.

El visor integrado permite hojear páginas PDF estáticas, ampliarlas, girarlas y buscar en la capa de texto. Los escaneos sin texto no admiten búsquedas. No se ejecutan acciones ni scripts del PDF. Se exporta el original.

Usa la vista previa del editor para recorrer títulos Markdown, filtrar CSV y TSV, o expandir nodos JSON y XML y copiar rutas. Vuelve al original para editar el borrador. Las imágenes Markdown requieren rutas relativas del mismo archivo comprimido.

## Búsqueda y filtros rápidos

Usa la flecha junto a la lupa para elegir un filtro o **Añadir condición**. Edita el valor seleccionado y pulsa Intro. Puedes guardar localmente hasta 12 filtros aplicados. Para eliminar uno, aplícalo y elige **Eliminar este filtro**.

Busca fragmentos de la ruta en la carpeta actual y sus subcarpetas sin distinguir mayúsculas. `*` representa cualquier secuencia y `?` un carácter. Un patrón con `/` compara la ruta completa. Separa condiciones con espacios, usa comillas para frases y `-` para excluir. `literal:` busca texto literal.

```text
ext:jpg,png size:>=1M -draft
*.txt date:2025-01-01..2025-12-31
type:file encrypted:yes -warning:yes
method:store size:1K..10M
```

Usa bytes enteros o unidades binarias `K`, `M`, `G`. Las fechas se comparan por el día mostrado. Los rangos incluyen ambos límites. Los valores desconocidos no coinciden con el filtro correspondiente. `method:store` selecciona el método efectivo 0.

Haz clic derecho en un resultado y elige **Abrir carpeta principal**. **Volver a resultados** restaura la búsqueda, el orden y el archivo exacto incluso con nombres duplicados. Sin selección, la extracción rápida y **Extraer resultados** solo extraen archivos coincidentes. Una carpeta coincidente no añade sus descendientes.

Haga una pausa al escribir para filtrar nombres o pulse Intro para buscar de inmediato. Abra el menú junto a la lupa. Las condiciones activas aparecen arriba. Pulse una condición para editar el texto o el cierre adyacente para quitarla.

En el menú de búsqueda, **Búsqueda de texto completo** combina texto sensible a mayúsculas y filtros. Elija la carpeta actual, las pestañas abiertas, los archivos comprimidos directamente en una carpeta o la selección y la profundidad. Se distinguen mayúsculas por defecto. Puede buscar palabras completas o expresiones regulares. Durante la búsqueda, despliegue el recuento y haga doble clic en un fragmento. Al volver se conservan los filtros y la posición de la pestaña. Sin texto se consultan solo los atributos. **Exportar lista** repite la búsqueda. Seleccione origen, rutas, tamaño y SHA-256 y guarde en CSV, JSON, TXT o HTML con un nombre nuevo.

## Explorar archivos comprimidos anidados

Elija el modo de apertura en **Configuración / General** o cámbielo una vez con el botón derecho. Por defecto se usa la pestaña actual. **Abrir con xdzip** abre una copia verificada según sus preferencias de pestañas o ventanas. La aplicación asociada depende del sistema y también puede ser xdzip.

Use la ruta de navegación para volver o Alt+Up (Command+Up en macOS) para subir un nivel. Puede buscar, previsualizar y extraer en cada nivel. Para editar en esta pestaña, todos los niveles deben admitir cambios. Cada archivo interior debe ocupar como máximo 64 MiB antes y después de editarlo. Tras verificar cada nivel, XDZip sustituye el archivo exterior y vuelve a la carpeta exterior.

Mantén abierta la pestaña original. Si la aplicación asociada modifica la copia temporal (hasta 64 MiB), puedes actualizar, ignorar o exportar. La actualización requiere confirmación y que el origen siga intacto.

## Ver imágenes y leer cómics CBZ

Abra una imagen en el visor integrado. El orden natural (2 antes de 10) abarca la carpeta o todo el CBZ. Pase páginas con las teclas izquierda y derecha o la rueda y use Ctrl con la rueda para ampliar una página. Inicio/Fin saltan a los extremos. Espacio alterna la presentación de cuatro segundos por página. F11 alterna la pantalla completa y Esc sale. Muestre las miniaturas en la barra inferior. En **Más / Modo de lectura** elija una página, desplazamiento continuo, dos páginas o lectura de derecha a izquierda.

En Más puedes voltear horizontalmente, consultar EXIF de JPEG o comparar imágenes. La izquierda queda fija al navegar por la derecha. El zoom es común y se exporta el original. Activa el progreso CBZ en el modo de lectura. Abrir la primera página restaura página, zoom, diseño y dirección. Desactivar el historial detiene el registro y borrarlo elimina también el progreso.

## Ver el comentario del archivo

Abre un archivo ZIP o RAR y elige **Más / Ver comentario del archivo** en la barra de herramientas. Puedes seleccionar y copiar el texto. En un ZIP, ZIP64 o ZIPX normal con permisos de escritura, edita el texto y elige **Guardar**. Para eliminar el comentario, borra el texto y guarda. El límite es de 65 535 bytes en UTF-8. Los ZIP divididos, autoextraíbles, cifrados o indexados en disco, los paquetes firmados o derivados y los comentarios RAR son de solo lectura.

## Análisis de espacio

Elija **Más / Análisis de espacio**. El mapa agrupa los tamaños originales conocidos por carpeta inmediata o extensión. Seleccione un bloque para localizar el archivo más grande del grupo o una fila para seleccionar un archivo. Puede exportar el informe en JSON. El ahorro es bajo si el tamaño comprimido alcanza el 90 % del original. Una misma longitud no nula y el mismo CRC32 declarado indican posibles duplicados. Se muestran dos ejemplos por grupo. Compare el contenido antes de borrar.

## Comparar archivos

En **Más / Comparar archivos**, elija un archivo comprimido o una carpeta de referencia. El archivo abierto es la versión actual. Las rutas relativas iguales se emparejan por orden de aparición. La comparación rápida detecta cambios de tamaño o de sumas comparables. Una suma igual o un cambio de fecha no verifican el contenido. Use **Comparar contenido** y seleccione un archivo modificado para ver las diferencias de texto disponibles. Elija los nuevos y modificados, el filtro actual o los marcados. Las marcas se conservan al filtrar. Verifique la cantidad antes de extraer, copiar a otra pestaña, actualizar la base, guardar un archivo nuevo o exportar JSON. Solo se escriben archivos nuevos o modificados.

## Panel doble y navegación

Abra un archivo comprimido y active el panel doble junto a Lista y Cuadrícula o pulse Ctrl+Shift+D. El panel único es el predeterminado. A la derecha se abre la ubicación de otra pestaña o la carpeta del archivo. En cada barra de direcciones puede elegir otro archivo, carpeta local o ubicación de pestaña. Explore de forma independiente archivos anidados o dos carpetas del mismo archivo. Arrastre el separador para ajustar la anchura. En una ventana estrecha vuelve temporalmente el panel único. En la raíz del archivo comprimido exterior, pulsa el botón de subir para mostrar en el mismo panel la carpeta local que lo contiene.

Al volver a una carpeta se restauran la posición y la selección válida. En lista o cuadrícula escriba un prefijo o repita una letra para recorrer coincidencias. Pulse el número de elementos seleccionados para revisarlos o haga clic derecho en el espacio vacío para desmarcarlos. Pase el puntero por un nombre abreviado para verlo completo.

Ctrl+L edita la ruta activa, Tab la completa, Intro abre y Esc cancela. Use rutas desde la raíz del archivo o rutas absolutas del sistema. Haga clic derecho para copiar la ruta o una superior. El panel activo queda resaltado y el botón de carpeta lleva al destino de la transferencia.

Fije pestañas con clic derecho en la ventana actual. Cerrar las demás o las de la derecha conserva las fijadas. Ctrl+Shift+A busca pestañas e Intro abre el primer resultado.

En un panel local, haz doble clic en un elemento o pulsa Intro. Las carpetas y los archivos con extensiones de compresión reconocidas se abren en el panel actual. Los demás archivos se abren en la aplicación asociada por el sistema.

Utilice los botones de dirección, arrastre la selección al otro lado o pulse F5. Verifique el destino antes de confirmar. Se conserva el origen. La copia local se detiene si hay nombres en conflicto y mantiene los archivos ya copiados. No se permite la copia directa dentro del mismo archivo comprimido. La comparación incluye las subcarpetas de ambas ubicaciones actuales. Con dos carpetas locales puede filtrar y exportar el informe.

En **Más**, abra la navegación y los marcadores. Alt+Izquierda y Alt+Derecha recorren carpetas y búsquedas. Guarde ubicaciones anidadas y cambie el nombre de los marcadores o elimínelos en el menú. Ctrl+Mayús+T reabre una pestaña. Restaurar pestañas al iniciar requiere el historial y es opcional. No se guardan contraseñas.

Arrastre encabezados o bordes para cambiar orden y ancho. El menú contextual permite ocultar columnas o restablecer el diseño. Haga clic derecho o pulse Intro en una ruta de solo lectura para copiarla completa o abrir la carpeta local disponible.

## Sumas de control y listas

En la pantalla inicial elige Sumas de control para archivos locales. Haz clic derecho en los elementos seleccionados o usa Más para todo el archivo comprimido. Elige un algoritmo, copia una suma o guarda la lista. La verificación parte de la carpeta de la lista o de la raíz del archivo comprimido. Al crear puedes generar una lista SHA-256 con una entrada por volumen.

## Archivos recientes y barra de estado

En la lista de recientes, la estrella añade un favorito y la chincheta fija un archivo al principio. Los elementos fijados preceden a los favoritos. En cada grupo aparecen primero los abiertos más recientemente. Activa **Recordar la última carpeta** en **Configuración / Privacidad**. Si la carpeta ya no existe, se abre la raíz. Los archivos anidados no cambian la carpeta guardada del archivo exterior.

La barra de estado muestra el número y tamaño de los elementos seleccionados, la cantidad de elementos de la lista, el tamaño comprimido como porcentaje del original, el tamaño comprimido y el espacio libre al abrir el archivo en la unidad del archivo exterior. Pasa el puntero por los valores para ver detalles. Si falta un tamaño o el original es cero, el porcentaje es desconocido.
