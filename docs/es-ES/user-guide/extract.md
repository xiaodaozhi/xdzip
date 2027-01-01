# Extraer todos los archivos o solo los seleccionados

[English](../../user-guide/extract.md) | [简体中文](../../zh-CN/user-guide/extract.md) | [繁體中文](../../zh-TW/user-guide/extract.md) | [日本語](../../ja-JP/user-guide/extract.md) | [한국어](../../ko-KR/user-guide/extract.md) | [Français](../../fr-FR/user-guide/extract.md) | [Deutsch](../../de-DE/user-guide/extract.md) | Español | [Português (Brasil)](../../pt-BR/user-guide/extract.md) | [Русский](../../ru-RU/user-guide/extract.md)

<a name="xdzip-from-the-archive-window"></a>

## Desde la ventana del archivo comprimido

1. Abre el archivo comprimido. El botón principal de la barra extrae los elementos seleccionados o el archivo completo si no hay selección. Pulsa la flecha que hay junto al botón para elegir **Extraer todo** o **Extraer la selección**.
2. Confirma qué quieres extraer y elige un destino con permisos de escritura. Si la opción está disponible, puedes crear una carpeta con el nombre del archivo comprimido.
3. Elige cómo resolver los conflictos. **Preguntar qué hacer** pone la operación en pausa hasta que decidas. **Omitir los archivos existentes** conserva el archivo existente. **Cambiar el nombre y conservar ambas versiones** guarda el archivo nuevo por separado. **Sobrescribir archivos existentes** sustituye el archivo existente después de verificarlo, si la operación es compatible.
4. Inicia la extracción y comprueba el resultado. Si se produce un error o cancelas, los archivos ya extraídos pueden quedarse en el destino. Antes de repetir la operación, consulta el resultado para saber qué queda por extraer. [Verificaciones, tareas y resultados](checks-and-tasks.md)

En la ventana de extracción, usa Administrar para guardar, actualizar o borrar hasta 24 ajustes. Incluye o excluye extensiones y vuelve a consultar la vista previa al cambiar de ajuste. No se guardan rutas, contraseñas ni permisos de capacidad. Abrir la carpeta, localizar el archivo, reproducir un sonido o cerrar la pestaña de origen sin cambios requiere una salida correcta sin archivos omitidos. Las acciones se ejecutan una vez por lote.

Sin selección se muestra todo el archivo. Puede elegir ficheros y carpetas, incluidas las implícitas. El límite tras expandir es de 100 000 entradas. Elija destino y reglas. **Vista previa** muestra rutas, conflictos y entradas omitidas o bloqueadas sin crear archivos ni carpetas.

Puede excluir extensiones, reemplazar solo los archivos existentes o añadir solo los nuevos. Quite niveles iniciales o use una sola carpeta. Se omiten las rutas que quedan vacías. Al agrupar se omiten las carpetas vacías. La estimación incluye reemplazos completos y excluye la sobrecarga del sistema de archivos. Los valores no disponibles se indican como desconocidos. La extracción vuelve a comprobar origen, destino y conflictos. Los cambios y sus decisiones pueden afectar a las rutas finales. Las reglas personalizadas no restauran enlaces. [Comprobación previa y límites de extracción](../engineering/extraction-preflight.md)

En archivos ZIP grandes con índice en disco puedes extraer archivos normales seleccionados dentro de los límites de la tarea. Si el archivo comprimido completo supera el límite de extracción, selecciona un grupo más pequeño. Si cambia el archivo de origen o se sustituye, ábrelo de nuevo y vuelve a seleccionar los elementos. [Límites de los archivos grandes](../engineering/large-index.md)

<a name="xdzip-from-the-file-manager"></a>

En el diálogo de extracción de escritorio, elija **Vista previa** o inicie la extracción. Los ZIP y ZIP64 sin enlaces seleccionados requieren confirmación si superan 8 GiB por archivo o 20 GiB por tarea. Revise el mayor archivo, el total y el espacio libre. Reserve espacio incluso para los archivos que se puedan omitir. Si falta espacio o se desconoce, elija otro destino. Vuelva atrás para cancelar.

La confirmación permite hasta 32 GiB por archivo y 64 GiB por tarea una sola vez. Para reintentar, vuelva a abrir el diálogo. Los demás formatos, la extracción rápida, la CLI, la apertura temporal, la verificación y la conversión conservan los límites habituales.
Elija una carpeta habitual o reciente. Seleccione una reciente para quitarla del historial. El modo privado no lee ni añade destinos recientes. En la vista previa, filtre por resultado, excluya o restaure archivos y ajuste las reglas de escritura y conflictos. La vista por lotes solo muestra totales. En los detalles, busque por causa o ruta, localice archivos guardados o copie errores. Los filtros no cambian el alcance del reintento.

## Desde el gestor de archivos

En Windows 11, abre el menú clásico con **Mostrar más opciones**. La edición de Microsoft Store puede mostrar acciones también en el menú moderno. En Ubuntu se usa la extensión de Nautilus. En macOS, activa la extensión de Finder en los ajustes del sistema o usa el servicio registrado de Finder. Si no aparece el menú, abre el archivo comprimido con xdzip y extráelo desde su ventana.

Desde el menú del gestor puedes extraer en el directorio actual de cada archivo, crear una carpeta separada por archivo, dejar que xdzip calcule el destino o elegir una carpeta. El modo automático solo evita crear una carpeta adicional si el contenido validado ya contiene exactamente una carpeta en el nivel superior. Un lote muestra el resultado de cada archivo comprimido y continúa si uno falla. Al cancelar, se detienen las operaciones posteriores y se pide detener la que está en curso. [Acciones y ajustes del gestor de archivos](../engineering/shell-actions.md)
