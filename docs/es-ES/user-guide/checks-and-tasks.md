# Verificar archivos comprimidos y gestionar tareas

[English](../../user-guide/checks-and-tasks.md) | [简体中文](../../zh-CN/user-guide/checks-and-tasks.md) | [繁體中文](../../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../../ko-KR/user-guide/checks-and-tasks.md) | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../../de-DE/user-guide/checks-and-tasks.md) | Español | [Português (Brasil)](../../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

<a name="xdzip-test-an-archive"></a>

## Verificar un archivo comprimido

1. Abre el archivo comprimido y elige **Verificar** en la barra de herramientas.
2. Introduce la contraseña si se te solicita y espera el resultado. La tarea comprueba el contenido compatible sin escribir archivos extraídos.
3. Si hay un fallo, revisa el motivo y la entrada afectada, si aparece. Algunos formatos proporcionan sumas de verificación o autenticación. Otros comprueban la estructura y la legibilidad. Un resultado correcto solo cubre las comprobaciones que admite el formato. [Comprobaciones de integridad](../engineering/archive-checking.md)

Puedes verificar un ZIP con índice en disco completo y extraer los archivos normales seleccionados dentro de los límites de la tarea. La modificación sigue deshabilitada. [límites de los archivos grandes](../engineering/large-index.md) y [formatos compatibles](../../../README.es-ES.md#xdzip-format-support).

Abre el instalador con el selector de archivos o la línea de comandos. Explorar, comprobar y extraer archivos ordinarios de instaladores NSIS 3 Unicode compatibles. XDZip verifica el CRC del instalador si existe, sin ejecutarlo. Si solo aparece [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx), solo se ha reconocido el encabezado y no se pueden extraer archivos.

<a name="xdzip-progress-cancellation-and-results"></a>

## Progreso, cancelación y resultados

Abre el menú de tareas para volver a una operación en curso o consultar sus resultados. Cerrar la pestaña de un archivo comprimido no cancela la tarea en segundo plano. Puede que tengas que responder a una solicitud de contraseña o resolver un conflicto antes de que continúe.

Elige **Cancelar** en la ventana de la tarea para solicitar la detención. Espera a que llegue al estado final. Los archivos que ya se hayan guardado de forma definitiva pueden permanecer en el destino. Amplía los detalles para distinguir elementos completados, omitidos y pendientes. Consulta las cantidades y los motivos antes de decidir qué repetir. Borrar el historial de tareas completadas elimina sus entradas y conserva los archivos en el disco. [Ventana de tareas](../ux/task-windows.md)

Abre una tarea en espera en el menú de tareas para ver su posición y el motivo. Puedes subirla, bajarla o cancelarla antes de que empiece. La pausa se aplica en el siguiente punto seguro. Las demás tareas esperan hasta que reanudes o canceles la actual. El tiempo restante aparece cuando se conoce el total y se ha medido suficiente progreso.

## Reintentar una extracción

Si la extracción falla o se cancela, mantén abierto el archivo comprimido. En el resultado, elige **Reintentar** o primero **Cambiar carpeta**. Solo se procesan los elementos pendientes. Los archivos guardados no se mueven y los omitidos siguen excluidos. En un lote solo se reintentan los archivos comprimidos que fallaron.
