# Macros, configurador y edición en tablas

Reutilización de circuitos como macros con variantes y marcadores de posición, páginas generadas por el configurador y cambios en bloque en tablas y hojas de cálculo.

## Macros

Guarde una selección o una página entera en una
biblioteca de macros (guardada con la aplicación, importación / exportación JSON). La
macro
de una selección se coloca con el ratón (vista previa fantasma, los dispositivos reciben identificadores nuevos), la de una página entera inserta una página.
Las macros copiadas llevan consigo las definiciones de símbolos personalizados, las
asignaciones de dispositivos y los artículos de catálogo referenciados, y para sus
bornes, pines de conector y puntos PLC el orden, los puentes y los niveles de la regleta
de bornes, el orden de los pines y la tarjeta PLC con su estación. Los bornes y pines
insertados toman los siguientes números libres en ese orden, un conector que el
proyecto ya tiene recibe un identificador nuevo, un punto PLC en una tarjeta del
proyecto toma su siguiente dirección libre y una tarjeta que falta en el proyecto se
añade. Las vistas
previas resuelven esas definiciones incluidas antes de la inserción. Insertar en otro
proyecto conserva las entradas de catálogo existentes y las ediciones locales de
símbolos.
Los marcadores de posición como `{MOTOR}` en identificadores, textos, textos de función
y designaciones se rellenan a partir de **conjuntos de valores** al insertar.
**Variantes**: una macro puede contener la misma función en varias versiones (A, B, … –
p. ej. arranque directo y estrella-triángulo); guarde una selección con el nombre de una
macro existente y otra variante, y elija la variante al insertar. **Cajas de macro**:
las macros colocadas recuerdan su macro, su variante, los valores de los
marcadores de posición y sus elementos (marco discontinuo en pantalla, *Ver › Cajas de
macro*); *Macros › Cajas de macro › Actualizar macros modificadas* sustituye el
contenido de las cajas cuya macro cambió en la biblioteca, y una caja editada en la
página se guarda de vuelta en la biblioteca (comando `list_macro_boxes`, herramienta
`update_macro_boxes`). El botón junto a una caja modificada actualiza cada colocación
de esa macro sola; el comando `update_macro` (JSON de macro o de biblioteca, `name`) y
`update_macro_boxes` con `name` hacen lo mismo en un paso de deshacer y responden con
las páginas modificadas (`pages`). Las cajas que retiene una sección de trabajo se quedan como están y se cuentan (`kept_by_working_sections`). Cada colocación conserva sus identificadores y los
valores de sus marcadores de posición.

**El panel Macros** (*Ver › Paneles › Datos maestros › Macros*) contiene la biblioteca
de macros. **Filtro…** busca macros por su nombre; el árbol las agrupa por categoría, una
carpeta por nivel (`Motors / Star-delta`), las macros sin categoría bajo **(sin
categoría)**. **Guardar selección como macro…** y **Guardar página como macro…** guardan
desde la página abierta, **Biblioteca** exporta la biblioteca como JSON e importa macros,
y **Cajas de macro (n)** lista las cajas de macro del proyecto con su estado (actual,
modificada en la biblioteca, no está en la biblioteca) y botones para mostrar,
actualizar, guardar de vuelta o quitar una. La tarjeta de la macro seleccionada edita su
**Categoría**, su descripción y, en una macro de página, su **Descripción de la
página**; **Variante** elige la variante mostrada e insertada (**Eliminar variante**
quita una distinta de la primera). **Conjuntos de valores** nombra conjuntos de valores
de marcadores de posición e **Insertar con** aplica uno. **➕ Insertar (clic en la
página)** coloca una macro de ventana con el ratón, **➕ Insertar como página nueva**
inserta una macro de página después de la página abierta, y **Eliminar macro** quita la
macro de la biblioteca.

**Macros 3D** de la disposición del armario: un conjunto insertado a partir de una macro
3D la recuerda. Guardar de nuevo una macro 3D con su nombre (*Guardar como macro 3D…*) o un *Sincronizar biblioteca* que la cambia
(*Actualizar las macros 3D colocadas*) da a cada uno de sus conjuntos los nuevos
elementos de la macro en el mismo paso de deshacer: cada uno queda en su lugar en su
cara (también movido a mano), y sus elementos conservan sus ID y los equipos colocados.
El comando `update_panel_macro` (`macro`) hace lo mismo y lista las envolventes;
`save_panel_macro` con `update` y `sync_library` con `update_placements` también, y sin
ellos dan las colocaciones por actualizar (`placements`, `panel_macros`).

**Línea de comandos y MCP**: `save_macro` guarda elementos de una página (`ids`) o la
página entera como macro u otra variante (`variant`) de una macro en un archivo de
biblioteca de macros, con los datos de proyecto que usa, como el editor; `list_macros`
y `delete_macro` muestran y eliminan macros y variantes del archivo.
`insert_library_macro` inserta la macro `name` del archivo en su variante (`variant`)
con los valores de los marcadores de posición (`values`): se coloca en `x` / `y`
como caja de macro, o
se convierte en una página nueva tras `page` si contiene una página entera. Sin archivo, `make_macro` devuelve una macro en JSON e
`insert_macro` la toma, o una biblioteca, como texto.

**Tipos de representación:** una macro puede contener elementos multifilares,
unifilares, de distribución de montaje y de preplanificación. Colocada en una página de
vista general dibuja sus elementos unifilares, en una distribución de montaje sus
elementos de la distribución, en un segmento de preplanificación añade sus equipos
planificados (`insert_macro --segment`), en cualquier otra página sus elementos
multifilares. `set_macro_representation` añade un tipo a partir de elementos de una
página, elementos de una distribución de montaje o los equipos planificados de un
segmento.
Una macro de página con un dibujo unifilar se convierte en una página **Vista
general** cuando se inserta después de una página de vista general, o cuando unifilar es
su propio tipo; después de cualquier otra página inserta una página de esquema con sus
elementos multifilares.

En el panel **Macros** la tarjeta de una macro muestra sus **Tipos de representación**.
**Tomar multifilar de la página abierta** (en una página de vista general unifilar, en
una distribución de montaje el diseño del armario) añade el tipo a partir de la
selección, o de toda la página si no hay nada seleccionado; **Tomar la preplanificación
del segmento seleccionado** toma los equipos planificados del segmento seleccionado en el
panel **Preplanificación**. Insertada con una distribución de montaje abierta, la macro
abre el **Espacio de montaje** de su armario y un clic coloca sus elementos. En el panel
**Preplanificación**, **Insertar macro** añade los equipos planificados de una macro al
segmento seleccionado. El dibujo propio de la macro no se toma así: guarde la selección o
la página como macro con el mismo nombre para reemplazarlo en la variante que indique.
En la línea de comandos `insert_library_macro` toma un `segment` en lugar de una `page`, y
`list_macros` indica los tipos de representación de cada macro (`representations`).

**Parámetros**: una macro puede representar toda una familia de componentes. Tiene entonces
parámetros, que se eligen al insertarla, y las combinaciones de sus valores que existen,
cada una con su artículo. Una toma de corriente con una salida, o con tres y USB:

```json
{
  "parameters": [
    {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "3"]},
    {"name": "usb", "kind": "bool", "default": "false"}
  ],
  "combinations": [
    {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
    {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
  ],
  "bindings": [
    {"child": "x1", "property": "function.function_text", "value": "if(usb, \"With USB\", \"\")"}
  ]
}
```

Los valores llegan a la macro de tres maneras. Una entrada de símbolo con el nombre de un
parámetro toma su valor: `outlets` dibuja así las salidas del símbolo. Un enlace escribe una
propiedad de un símbolo o texto (`child`, su clave) con una expresión sobre los parámetros:
`input.<name>`, `part`, `text` o una clave de la lista de propiedades; sin `child`,
`variant` elige el dibujo. El artículo de la combinación va al dispositivo de la macro.

Los valores sin combinación se rechazan con los que hay, y un valor que una sola combinación
deja abierto se deduce: tres salidas traen USB. Un conjunto de valores de la macro es un
preajuste. Los campos bajo *Insertar con* muestran los parámetros antes de los marcadores de
posición, y el configurador pasa sus valores del mismo modo; la planificación previa toma los predeterminados. El
comando `define_macro` (`macro`, con `parameters`, `combinations`, `bindings`, `presets` y
`children`) lo comprueba todo y devuelve la macro en JSON, para abrirla como biblioteca de
macros; una selección guardada sobre una macro así conserva sus parámetros. OpenECraft 0.1.7
y anteriores los pierden al guardar la biblioteca.

Todo esto se edita en el panel de macros, debajo de la vista previa de la macro elegida:
*Añadir parámetro*, *Añadir combinación* y *Añadir enlace*. La vista previa muestra la macro
con los valores bajo *Insertar con*, y el ojo junto a una combinación lleva allí sus valores.
Una celda vacía de una combinación deja libre el parámetro. Lo que no encaja figura bajo
*Parámetros*, y la macro no se inserta así. Un nombre nuevo de un parámetro pasa también a
las combinaciones, conjuntos de valores, enlaces y marcadores de posición.

El proyecto conserva cada macro con parámetros que usa, como elemento del tipo
`component_class` de su biblioteca: en un ordenador sin la biblioteca de macros se pueden
seguir actualizando y guardando las cajas, y `sync_library` toma una más reciente de
otro proyecto. Cuando la biblioteca de macros tiene otra versión de una macro así, la caja
figura como cambiada en la biblioteca; el puntero sobre ese texto muestra las diferencias, igual
que `update_macro` con `dry_run` (`differences`), que no cambia nada. La actualización pone la
versión nueva en el proyecto.
El proyecto conserva también cada macro que una configuración (abajo) puede contener.

Una caja de macro colocada conserva los valores indicados, y `set_macro_values` los cambia en su
sitio, también la variante: una toma simple pasa a ser triple con USB y conserva su designación,
sus hilos y los textos editados a mano. Una página insertada desde una macro con
parámetros también tiene una caja de macro. Solo se escribe lo que los valores cambian, también
sobre un cambio hecho a mano, que la respuesta nombra. El cambio se rechaza cuando un hilo ajeno
a la macro perdería su punto de conexión, y el mensaje nombra el hilo. La actualización funciona
igual cuando la macro cambia; una caja cuyos valores la macro ya no acepta, o cuyos hilos lo
impiden, queda como está y se nombra. Una entrada que la macro da a un símbolo se cambia en la
macro, no en el símbolo. La comprobación *Valores de macros colocadas* (`macro_values`) lista las
macros cuyos valores ya no encajan y aquellas cuyos símbolos se borraron.

*Propiedades* muestra estos valores como campos cuando está seleccionado algo de una macro
colocada, o nada en una página hecha con una macro. Solo se ofrecen los valores que tienen una
combinación. Un valor indicado antes que no encaja con el nuevo cede: tres salidas traen USB,
aunque USB estuviera desactivado. La flecha junto a un campo retira el valor indicado. El *Centro
de inserción* lista los preajustes de una macro debajo de ella y la inserta con sus valores.

**Componentes**: una macro puede contener otras macros. Una estación de bombeo tiene una
alimentación, una página por bomba y quizá una calefacción:

```json
{
  "parameters": [
    {"name": "pumps", "kind": "number", "default": "2", "values": ["1", "2", "3", "4"]},
    {"name": "power", "kind": "number", "default": "4"},
    {"name": "heater", "kind": "bool", "default": "false"}
  ],
  "components": [
    {"key": "supply", "macro": "Supply"},
    {"key": "pump", "macro": "Pump feeder", "count": "pumps",
     "values": {"number": "index", "variant": "if(power > 5.5, \"SD\", \"DOL\")"},
     "structure": {"location": "join(\"\", \"P\", index)"}},
    {"key": "heater", "macro": "Heater", "enable": "heater"}
  ]
}
```

`count`, `enable`, `values` y `structure` (los identificadores de estructura `assignment`,
`function`, `installation`, `location`, `other` y `product`) son expresiones sobre los
parámetros de la macro; `index` es el número del componente, desde 1. Un componente solo
conoce los valores que recibe, y toma de la macro que lo rodea los identificadores de
estructura que no fija. `macro` también puede ser `{name}`, la elección de un parámetro del
tipo `macro`, que lista las macros posibles. Un componente es una macro de una página entera, o una
macro sin dibujo que solo contiene otras.

`define_macro` toma también los `components`. Dele la biblioteca que contiene sus macros;
rechaza macros y parámetros desconocidos, y una macro que se contiene a sí misma, también a
través de otras. `show_component_tree` (`macro`, `name`, `values`) lista lo que contiene la
macro con esos valores: cada componente con su ruta (`pump[2]`), macro, valores,
identificadores de estructura y estado. Uno cuya regla falla es un `error` con el motivo, y
los demás se resuelven igualmente; una macro con más de 1000 componentes se rechaza.
Insertar la macro inserta su propio dibujo sin los componentes.

Una **configuración** es una macro así con sus valores, guardada en el proyecto.
`create_config_instance` (`name`, `macro`, `library`, `values`, `structure`, `section`) crea
una y guarda en el proyecto cada macro que puede contener, también las que elegiría otro
valor, de modo que se resuelve también en un ordenador sin la biblioteca de macros.
`structure` da los identificadores de estructura alrededor de todos sus componentes.
`set_config_values` cambia los valores, los identificadores de estructura y la sección; los
valores se comprueban como al insertar una macro. `pin_component` decide para un componente,
diga lo que diga su regla: `on`, `off` (con todo lo que hay debajo) o `detached` (su página
es suya). `list_config_instances` lista las configuraciones con sus errores,
`show_component_tree` con `instance` muestra una entera, y `delete_config_instance` la
elimina. `update_macro` pone en el proyecto una versión más reciente de una de sus macros.
La comprobación de los datos del proyecto nombra una macro que falta, un componente fijado
que ya no existe y una página cuya configuración ya no existe. Todavía no se generan páginas
a partir de una configuración.

**Macros de EPLAN**: un archivo de macro de ventana (`.ema`, `.ems`) abierto en la biblioteca
de símbolos, o leído con `import_ema`, da una macro por tipo de representación. Sus variantes
A, B, … son los valores de `variant`. Un objeto de marcadores de posición se convierte en un
parámetro que elige su conjunto de valores, y en un parámetro por variable; los conjuntos de
valores son las combinaciones y también los preajustes, y el conjunto guardado es el valor
predeterminado. Lo que asigna se convierte en enlaces: texto de función, lugar de montaje,
características técnicas y primer número de artículo de una función, textos libres y todo
texto que muestre una propiedad asignada. Las demás asignaciones figuran entre los avisos de
la variante y conservan el valor guardado. Los canales de una tarjeta PLC siguen siendo
símbolos, que encuentran su tarjeta al colocarse.

## Configurador

**Configurador** (*Datos de proyecto › Configurador…*): opciones con sus elecciones
(p. ej. `STARTER` = DOL / SD) y reglas que insertan una macro de una página entera en una variante
con valores de marcadores de posición (`NAME=Pump; POWER={POWER}`) cuando se cumple su
condición (`STARTER=DOL & LINE!=2`, `LINE=1|2`). *Generar páginas* conserva una página
generada, con lo que se cambió en ella, mientras su regla dé la misma macro, la misma variante
y los mismos valores y la macro sea la misma en la biblioteca; las demás se sustituyen y las
que ninguna regla pide ya se eliminan (las páginas generadas están marcadas en las
propiedades de la página; desactívelo para conservar una); los valores de las opciones rellenan los marcadores de posición `{OPTION}`; los
problemas (macro, variante u opción desconocidas) lo detienen.

Cada regla tiene una clave (`get_configuration`) que se mantiene cuando se añaden o eliminan
otras reglas. Una página generada y sus elementos nombran su regla: el comando `made_by` da
la regla de una página (`page`), de un elemento (`id`) o de un dispositivo (`device`), o todo
lo que generó una regla (`rule`). La copia de una página así es una página propia.

## Edición en tablas

**Edición en tablas** (*Datos de proyecto › Editar en tabla…*): dispositivos
(identificador, texto de función, descripción, artículo), conexiones (número de hilo,
color, sección, cable, conductor), bornes (regleta, número, texto de función) y el
informe de inspección y ensayo (los resultados, una fila por circuito; sus datos y la
inspección visual, una fila por valor) como
filas; filtrar, editar las celdas en su sitio, rellenar una
columna o buscar y reemplazar en las filas filtradas; exportación / importación CSV para
cambios en una hoja de cálculo (filas por clave, solo se aplican las celdas cambiadas);
las filas de páginas liberadas quedan sin cambios. Renombrar un dispositivo se lleva
consigo sus datos de regleta, de conector y de tarjeta de PLC.
El viaje de ida y vuelta funciona también con archivos **Excel** (`.xlsx`: exportar,
cambiar, importar), y sin el editor: `table_get --table devices --path devices.xlsx`
escribe una tabla, `table_import` aplica el archivo cambiado (CSV o Excel, reconocido por
su contenido); las tablas de informe se exportan como libros de Excel desde la
ventana Informes y con `report --format xlsx --path …` (negrita, fila de encabezado
inmovilizada con filtro, los números como números, los códigos como `007` conservados
como texto).
