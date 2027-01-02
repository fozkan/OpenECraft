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
desde la página abierta, **Biblioteca** exporta la biblioteca como JSON e importa macros, también dibujos DXF y DWG,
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

**Objetos de una caja de macro**: con algo seleccionado en la página abierta, *Incluir la selección* en la lista **Cajas de macro (n)**
lo incluye en una caja, y *Sacar la selección* lo libera; nada se mueve en la página. El objeto sale de
cualquier otra caja en la que esté, salvo de una que rodee a esta, y una caja nunca queda vacía. Un objeto sacado de una macro con
parámetros ya no sigue sus valores ni se indica como ausente. Lo que contiene una caja es lo que selecciona *Mostrar*, lo que toma al guardarla en la biblioteca y lo que
sustituye una actualización. El campo sobre la lista la filtra por macro, página o estado. Comandos: `set_macro_box_items`
(`macro_box`, `add`, `release`) y `remove_macro_boxes` (`macro_box`, `name` o `all`), que elimina cajas y deja sus elementos, para un
proyecto que se vaya a entregar sin ellas.

**Árbol de las cajas de macro**: la lista **Cajas de macro (n)** muestra las cajas *Por macro* o *Por página*, cada nivel con el número
de sus cajas. Los botones debajo del filtro muestran solo las de un estado: actual, modificada en la biblioteca o no está en la
biblioteca. Un texto en el filtro abre los niveles que lo contienen.

**Esquemas de actualización**: un esquema guarda qué cajas de macro toma una actualización: los nombres de macros y de páginas, uno por
línea, con `*` para cualquier carácter y `?` para uno solo (mayúsculas y minúsculas son iguales), y *Solo macros con otra versión*, que
toma las cajas cuya macro indica otra versión que la suya. El esquema elegido en la lista **Cajas de macro (n)** decide qué toma la
actualización de las macros modificadas, y *Todas las cajas de macro* actualiza cada caja modificada; el botón junto a una caja actualiza
todas las cajas de su macro, sea cual sea el esquema elegido. Lo que un esquema deja fuera queda como está y conserva su estado, y los
nombres que nada tiene en el proyecto se indican debajo. El proyecto guarda una sola macro con parámetros por nombre: un esquema que toma
solo algunas de sus cajas no actualiza ninguna y lo dice. *Nuevo esquema…* y *Editar esquema…* abren el panel *Esquemas*. Los esquemas
pertenecen al proyecto y pueden venir de una norma. Comandos: `list_macro_update_schemes`, `set_macro_update_scheme` (`name`, `macros`,
`pages`, `new_version`, `remove`) y `scheme` de `update_macro` y `update_macro_boxes`.

**Datos de una macro**: la tarjeta de una macro tiene su **Versión**, su **Proyecto de origen** y su **Origen** (un número de plano, una hoja de
datos). Una caja de macro los contiene con la descripción de su macro, de modo que se conocen también sin la biblioteca; la lista
**Cajas de macro (n)** muestra la versión. Una caja cuya macro tiene otra versión está *modificada en la biblioteca*: la actualización
escribe los datos nuevos y deja los elementos si el contenido es el mismo. Una caja sin versión, como todas las colocadas antes de que la macro
tuviera una, no se indica solo por la versión y la recibe al actualizarla o guardarla de vuelta. *Datos* en la lista cambia los de una
caja: en un proyecto de macros los recibe la macro generada a partir de ella, y guardar la caja de vuelta da a su macro lo introducido. Una
actualización sustituye lo introducido por lo que indica la macro, y lo comunica. Dos cajas de una macro con versiones distintas se rechazan al
generar las macros. Comandos: `set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) y los mismos parámetros de
`define_macro_box`, `make_macro`, `define_macro` y `save_macro`.

**Punto de agarre**: al guardar una selección como macro, *Fijar con un clic* en el diálogo *Guardar como macro* toma el siguiente clic en la
página como el punto por el que la macro cuelga del cursor al insertarla; sin él es la esquina superior izquierda de los elementos. El punto
pertenece a la variante, se conserva al guardar de vuelta una caja de macro y es el que nombran `x` / `y` de `insert_macro`. Comandos:
`handle_x` y `handle_y` (mm en la página) de `make_macro` y `save_macro`. El diálogo toma también la versión, el proyecto de origen
(rellenado con el proyecto abierto) y el origen.

**Macros de varias páginas**: con varias páginas marcadas en la lista de páginas, *Guardar página como macro…* las guarda como una sola
macro, y *➕ Insertar como páginas nuevas* las inserta todas tras la página abierta en un paso de deshacer. Cada página conserva su
estructura, su descripción y si es una página de vista general; un dispositivo, cable, regletero o conector dibujado en varias de ellas
sigue siendo uno y recibe un identificador nuevo donde el proyecto ya tiene el suyo. Una macro así es para páginas de dibujo, no tiene
parámetros ni componentes y no deja caja de macro, por lo que una actualización no llega a sus páginas. Las configuraciones, la
preplanificación y los tipos de representación toman macros de una página y lo indican. Una versión de OpenECraft que no conoce estas
macros rechaza un archivo de biblioteca que contenga una. Comandos: `pages` de `make_macro` y `save_macro`.

**Macro a partir de un dibujo**: *Importar macros…* toma también un archivo DXF o DWG. Un diálogo muestra el tamaño del dibujo y toma la
escala, el ancho o la altura (1:1 si no se cambia); *Siguiente* abre el diálogo *Guardar como macro* con el nombre del archivo como nombre
y como origen, donde el punto de agarre se introduce en mm desde la esquina superior izquierda del dibujo. La macro contiene los gráficos
y textos que lee *Importar DXF / DWG como página…*, en las capas del dibujo, los bloques como gráficos; al insertarla se añaden las capas
que faltan al proyecto. Un archivo es una macro, no una por presentación, y un dibujo con más de 50.000 objetos se rechaza. En la línea de comandos y por MCP:
`macro_from_drawing --macros macros.json --path pump.dwg --name Pump --handle_x 10 --handle_y 5` (también `variant`, `category`,
`description`, `version`, `source_project`, `reference` y `scale`).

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

**Proyectos de macros:** un proyecto con la propiedad de proyecto **Proyecto de
macros** contiene macros para generar. Cada caja de macro de una página de dibujo es una
macro de ventana, cada página con la propiedad de página **Macro: nombre** una macro de
página; las cajas de un mismo nombre son sus variantes y sus tipos de representación
(unifilar desde una caja en una página de vista general o con `representation`).
**Generar macros** (*Insertar › Macros*) las genera todas en la biblioteca de macros;
el comando `generate_macros` las devuelve, la herramienta de línea de comandos
`generate_macro_files` (`folder`) escribe un archivo de macro por macro, y
`define_macro_box` convierte elementos de una página en una caja (`ids`, `name`,
`variant`, `representation`). Una variante o un tipo de representación definido dos
veces se rechaza.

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

**Macros de una norma**: una norma del proyecto puede contener macros de ventana y de página,
que se encuentran por su nombre, p. ej. `motors/direct_on_line/3_kw`. La primera norma de la
lista que tiene el nombre da la macro, tenga lo que tenga la biblioteca de macros; sin ella es
la macro de la biblioteca y luego la copia que conserva el proyecto. El panel Macros, el centro
de inserción, el configurador, la planificación previa y los comandos la insertan todos así, e
`insert_macro` solo con `name` no necesita biblioteca. Tras un cambio de la lista las cajas
figuran como cambiadas en la biblioteca, y la actualización les da la macro de la norma. Una
caja de una macro así no se guarda de vuelta en la biblioteca. `copy_library_item` (`kind`
`component_class`) copia en una norma una macro con parámetros que conserva el proyecto; la
sincronización con la biblioteca maestra de la norma trae las suyas. Se copia la copia del proyecto,
no la macro de la biblioteca de macros: si esta es más reciente, actualice primero las cajas, o
volverán a la anterior. Una macro sin parámetros
solo se conserva en un proyecto para una configuración (abajo); cualquier otra solo entra en
una norma como archivo en `library/<norma>/component_class/`. Las macros que contiene una
configuración se encuentran en el mismo orden, y la de una norma no se copia al lado.

Una caja de macro colocada conserva los valores indicados, y `set_macro_values` los cambia en su
sitio, también la variante: una toma simple pasa a ser triple con USB y conserva su designación,
sus hilos y los textos editados a mano. Una página insertada desde una macro con
parámetros también tiene una caja de macro. Solo se escribe lo que los valores cambian, también
sobre un cambio hecho a mano, que la respuesta nombra. El cambio se rechaza cuando un hilo ajeno
a la macro perdería su punto de conexión, y el mensaje nombra el hilo. Los valores cambian según la
macro con la que se colocó la caja, aunque una norma tenga ya otra con ese nombre; si el proyecto ya
no tiene esa macro, el cambio se rechaza hasta que se actualice la caja. También la actualización puede
rechazarse, por un hilo o un elemento desactivado, y nombra el motivo: resuélvalo primero, luego
actualice y cambie los valores. La actualización funciona
igual cuando la macro cambia; una caja cuyos valores la macro ya no acepta, o cuyos hilos lo
impiden, queda como está y se nombra. Una entrada que la macro da a un símbolo se cambia en la
macro, no en el símbolo. La comprobación *Valores de macros colocadas* (`macro_values`) lista las
macros cuyos valores ya no encajan y aquellas cuyos símbolos se borraron.

Esto vale también para las macros que solo tienen marcadores de posición. El proyecto no conserva una macro así, por lo que sus
valores se cambian con la macro de la biblioteca de macros (`macro` del comando), mientras sea aquella con la que se colocó la
caja; una *cambiada en la biblioteca* se actualiza primero. También se puede elegir un **conjunto de valores** (`preset`): ocupa
el lugar de los parámetros indicados, y un marcador de posición que deja vacío o no nombra se conserva. Solo se ofrecen los conjuntos de
valores que encajan con la variante y las combinaciones, aquí y en *Insertar con*; el puntero sobre *no encajan* nombra los
demás con el motivo.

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
que ya no existe y una página cuya configuración ya no existe.

`generate_configuration` (`instance`) inserta una página por cada componente cuya macro es una
página, en su orden, con sus identificadores de estructura y en la sección de la
configuración. Tras un cambio, otra ejecución hace que las páginas lo sigan, en un solo paso
de deshacer: inserta lo que falta, cambia en su sitio una página cuyos valores, macro o
identificadores de estructura cambiaron, con sus designaciones y los hilos que llevan a otra
parte, y elimina una página cuyo componente ya no existe o está desactivado, con los
dispositivos y cables que solo ella tenía. Lo que usted dibujó en una página se queda cuando
esta cambia. Un símbolo, un texto o la descripción de la página que usted cambió o eliminó se
queda así mientras el resto de la página sigue, y cada ejecución lo lista. Una página se queda
entera como está y se lista con el motivo cuando usted cambió un hilo, un gráfico o el
dispositivo al que pertenece un símbolo, cuando el nuevo dibujo no tiene un símbolo o texto que
usted cambió o lo conectaría de otra manera, cuando está liberada o desactivada por una opción
del proyecto, cuando desaparecería un punto de conexión cableado, o cuando se eliminaría y
contiene algo que usted dibujó o cambió. Con `dry_run` el comando solo lista lo que haría una
ejecución.

Usted decide sobre cada entrada de la lista. `replace` de `generate_configuration` nombra lo que
debe quedar como se generó: los ID de páginas, símbolos y textos, o las entradas tal como se
listan. La ejecución sobrescribe entonces sus cambios y lista en `replaced` lo que había; una
página nombrada entera recupera todo lo que se cambió en ella, también hilos y gráficos, y una
cuyo componente ya no existe se elimina con lo que usted dibujó en ella, salvo que tenga
también comentarios, dibujos de referencia o algo que usted sacó de lo generado. Una página liberada, y
una en la que un hilo dibujado por usted perdería su punto de conexión, se quedan de todos modos
y se listan con el motivo. `detach_generated` (`objects`, nombrados igual) hace lo contrario: un
símbolo, un texto, una descripción o una página es suyo desde entonces, y ninguna ejecución lo
lista, cambia ni dibuja de nuevo. El componente de una página así se fija en `detached`.

La comprobación *Páginas de las configuraciones* encuentra configuraciones con páginas
desactualizadas y reglas con error. Numerar no es un cambio así, y los identificadores de
estructura que usted cambió se quedan mientras el resto sigue. También se quedan los datos de
un dispositivo o cable que usted cambió. Un componente con error se lista y los demás se generan. Una página que usted elimina vuelve
en la siguiente ejecución; fije su componente en `off` para omitirla. `made_by` da la
configuración y la ruta del componente de una página así, de sus elementos y de sus
dispositivos. `delete_config_instance` necesita `pages` cuando hay páginas generadas: `keep`
las convierte en páginas propias, `delete` las elimina salvo las de los componentes fijados en
`detached`.

**En el editor**, la tarjeta *Configuraciones* del configurador (*Datos de proyecto ›
Configurador…*) hace lo mismo. Elija una macro con componentes, de la biblioteca de macros o del
proyecto, y *Nueva configuración*. Sus parámetros son campos, y cada componente tiene un
interruptor que lo fija como activado o desactivado; la flecha a su lado deja que su regla vuelva
a decidir. *Mostrar el plan* lista las páginas que *Generar* insertaría, cambiaría y eliminaría,
y lo que queda con el motivo: *Reemplazar* genera y sobrescribe lo que se cambió allí a mano,
*Hacerlo mío* lo saca de lo generado. Cada una de estas acciones es un paso de deshacer. Las
páginas que otro usuario de un proyecto compartido ha bloqueado quedan como están. El proyecto de
ejemplo *20 · Estación de bombeo a partir de una configuración* (`configured_pump_station`) lo
muestra.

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

`convert_configurator` (`library`, `name`) convierte el configurador en una configuración
(arriba), en un solo paso de deshacer: una opción pasa a ser un parámetro, una regla un
componente con la clave de la regla, su condición el `enable` de ese componente. Las páginas
generadas quedan como están, con todo lo que se dibujó o cambió en ellas, y pertenecen a la
configuración; `generate_configuration` no tiene después nada que hacer, salvo que *Generar
páginas* lo hubiera tenido. Una opción cuyo nombre no es una palabra del lenguaje de formato
recibe uno nuevo (`STARTER` pasa a ser `starter`), que la respuesta lista. Las opciones que lee
la condición de una opción de proyecto quedan junto a los parámetros; ya no cambian las
páginas. No se convierte nada, y se nombran los motivos, cuando falta una macro, cuando
una página generada está liberada o no nombra su regla, o cuando una regla o una opción
significaría otra cosa en una configuración (por ejemplo, un valor con llaves).
El botón *Convertir en configuración* bajo las reglas lo hace con la biblioteca de macros del editor.

## Edición en tablas

Arrastre los bordes para cambiar el ancho de las columnas. Pulse una cabecera para
ordenar de forma ascendente o descendente (números por valor, identificadores en orden
natural); haga doble clic en la cabecera o su borde para ajustar la columna al contenido.
**Ajustar al ancho** reparte el espacio disponible y se aplica automáticamente al abrir
por primera vez sin anchos guardados. Los anchos se recuerdan por tabla en este equipo.
La cabecera permanece visible al desplazarse; solo se dibujan las filas visibles.
La ordenación cambia la vista, no los datos del proyecto.

**Edición en tablas** (*Datos de proyecto › Editar en tabla…*): dispositivos
(identificador, texto de función, descripción, artículo), conexiones (número de hilo,
color, sección, cable, conductor), bornes (regleta, número, texto de función) y el
informe de inspección y ensayo (los resultados, una fila por circuito; sus datos y la
inspección visual, una fila por valor) como
filas; filtrar, editar las celdas en su sitio (con los
editores que los complementos tienen para la propiedad de una columna, véase [Editores de propiedades](../plugins.md#editores-de-propiedades)), rellenar una
columna o buscar y reemplazar en las filas filtradas; exportación / importación CSV para
cambios en una hoja de cálculo (filas por clave, solo se aplican las celdas cambiadas;
las filas añadidas sin clave crean objetos nuevos, véase más abajo; una tabla que no puede
crearlos las nombra y no las aplica);
las filas de páginas liberadas quedan sin cambios. Renombrar un dispositivo se lleva
consigo sus datos de regleta, de conector y de tarjeta de PLC.
Los artículos del proyecto son una tabla propia: textos, números, precio, valores eléctricos, tamaño y peso.
El viaje de ida y vuelta funciona también con archivos **Excel** (`.xlsx`: exportar,
cambiar, importar), y sin el editor: `table_get --table devices --path devices.xlsx`
escribe una tabla, `table_import` aplica el archivo cambiado (CSV o Excel, reconocido por
su contenido). Una **fila nueva** crea un objeto nuevo: una fila sin clave, o una fila copiada
con un identificador, nombre o número nuevo, se convierte en un aparato sin símbolo (queda en
la tabla y se puede colocar más tarde), un cable, una página después de la página de la fila
anterior o un artículo, con los valores de sus celdas; una fila cuyo objeto se borró entre
tanto se notifica y no se aplica. Todo es un solo paso de deshacer.
Las tablas de informe se exportan como libros de Excel desde la
ventana Informes y con `report --format xlsx --path …` (negrita, fila de encabezado
inmovilizada con filtro, los números como números, los códigos como `007` conservados
como texto).
