# Mazos de cables

Mazos con topología 3D, protecciones y fijaciones, exportación KBL, la interfaz de mazos
para máquinas y planos de clavos (*Conexiones › Mazos…*). El proyecto de ejemplo
`conveyor` tiene un mazo de puerta.

## Los mazos y sus hilos

Las conexiones individuales punto a punto (`-S1:13 – -K1:A1`) se asignan a mazos
(`-WH1`), con independencia de las demás conexiones del mismo tramo de potencial; las
asignaciones siguen a los dispositivos renombrados, y la comprobación notifica las
conexiones que faltan. El informe *Datos de mazos* enumera sus hilos con la longitud
(tendida en el diseño del armario o la longitud de campo del mazo) y el tratamiento de
los extremos; la ventana de mazos muestra los conectores con su asignación de pines y el
diámetro del haz.

El *Navegador de mazos* (*Conexiones › Navegador de mazos*) enumera los mazos con sus conectores, hilos,
protecciones, fijaciones y artículos. Un clic en una fila la selecciona en su página y en la disposición del armario;
el hilo o el conector seleccionado en la página queda marcado en la lista. *Editar mazo* en el menú contextual de un
mazo abre su ventana. Las filas son las de la vista `harness_items`, que puede copiarse al proyecto y modificarse.

## Geometría 3D del mazo

Nodos y segmentos con curvas de eje derivadas de los recorridos 3D del diseño del armario
(los conectores situados fuera de él se colocan alrededor de un nodo común), o guardadas
en el mazo y editadas (posiciones, radios de curvatura, longitudes en el tablero, puntos
de control); cada hilo se tiende por los segmentos, cada segmento tiene su diámetro de
haz; cinta, tubos, tubos corrugados, fundas y termorretráctil sobre (partes de)
segmentos, clips, bridas, pasacables y soportes en posiciones concretas; la comprobación
notifica las topologías rotas y los radios de curvatura demasiado pequeños; exportación
del haz en 3D (glTF, JT, SolidCraft).

La vista 3D del diseño del armario muestra los haces de los mazos con topología guardada:
sus segmentos con el grosor de su haz, con sus protecciones y fijaciones. Un clic en un
segmento muestra su longitud, su diámetro, lo que lleva encima y sus hilos; un hilo
elegido marca los segmentos por los que pasa. *Mostrar › Ocultar los mazos* omite los
haces.

El segmento elegido muestra tiradores: un nodo o un punto de su curva se arrastra, también
a los puntos de montaje de una placa o de un elemento; un nodo sobre un dispositivo va con
el dispositivo. El menú contextual divide el segmento en el puntero, une dos en un nodo,
dibuja uno nuevo desde un nodo, añade una fijación o una protección, cierra o elimina el
segmento y pasa un hilo por él o lo mantiene fuera (una regla de tendido).

En un mazo colocado en un armario, un cable va en el mazo como un todo: cuenta con su
diámetro exterior, sus conductores tienen una sola longitud y las exportaciones indican su
pantalla.

## Material

El material de un mazo son los terminales, juntas y tapones de cavidad de sus extremos, sus protecciones según la
longitud que cubren (en metros si el artículo se vende por metros), sus fijaciones y sus otros artículos. La lista de
materiales contiene el artículo de un mazo, o el material de un mazo sin artículo; la opción *Mazos en la lista de
materiales* de la ventana de mazos (ajuste `project.harness_material`) hace que sea siempre el material, o ambos. La
puntera de un hilo del mazo se cuenta con el mazo y no otra vez con el cableado del armario. La ventana de mazos y el
comando `harness_material` enumeran el material.

## KBL

VDA 4964, esquema KBL 2.4 SR-1, comprobado frente al esquema en las pruebas: un
contenedor por mazo con hilos generales y cables (conductores), carcasas de conector con
ranuras y cavidades, terminales, juntas y tapones de cavidad, protecciones de hilos,
fijaciones, accesorios, piezas suministradas sueltas, conjuntos y componentes, las
conexiones entre puntos de contacto, conexiones de esquema (potenciales), grupos de
cableado, opciones de proyecto como módulos, revisiones, aprobaciones, unidades,
tolerancias predeterminadas y la topología 3D (exportadores `kbl`, `kbl_zip`).

## Interfaz de mazos

Para máquinas y herramientas ([harness-interface.md](../../harness-interface.md)): los
datos completos del mazo como JSON (`harness_json`, comando `harness_data`) y la lista de
procesado de hilos para máquinas de corte, pelado y engaste (`harness_processing`, CSV en
el orden de procesado con longitudes de corte, longitudes de pelado, terminales y
juntas), también en los formatos de Komax (`wire_komax`, CSV), Schleuniger
(`wire_schleuniger`, XML) y Rittal Wire Terminal (`wire_rittal`, CSV); el plugin *Mazos* edita la topología, las protecciones, las fijaciones, el
tratamiento de los extremos y otros artículos desde la línea de comandos y MCP.

Los hilos sueltos de un armario también llegan a estas cuatro listas: `source` elige
`harness`, `panel` (los hilos enrutados en el diseño del armario que no pertenecen a ningún
mazo ni son conductores de cable) o `all`, `enclosure` un armario. Sin ellos las listas
contienen los mazos, y los hilos del armario en un proyecto sin mazos. Un hilo que continúa
en otro armario está en la lista del armario en el que empieza, así que se corta una sola
vez. Las longitudes son las del enrutado, las longitudes de pelado y las punteras las de los
extremos; de una puntera doble la lista nombra el artículo una vez, en el primero de sus dos
hilos que está en la lista. Las conexiones que el diseño no pudo enrutar no tienen longitud y
no figuran: revise antes los hilos abiertos.

**Solo lo nuevo:** el proyecto puede guardar qué hilos recibió la máquina. *Guardar hilos
nuevos…* en *Espacio de montaje › Mecanizado* guarda los hilos nuevos o modificados desde la
última lista y los registra (parámetro `scope=new` de las cuatro listas, después
`mark_wires_exported`). Un hilo cuenta como modificado cuando difieren su número, color,
sección, longitud de corte, longitudes de pelado, terminales o juntas, no cuando se cambia el
nombre de un aparato. `wire_removals` lista los hilos exportados que ya no sirven: `deleted`
(eliminado), `changed` (el estado fabricado antes) y `not_routed` (sigue conectado, pero ahora
sin camino o sin longitud). Un hilo suelto que pasó a ser conductor de un cable, o un
conductor que pasó a ser hilo suelto, también cuenta como modificado; la lista nombra el cable
y el conductor de entonces. Un hilo sin longitud espera hasta tenerla, y una copia del
proyecto empieza sin este registro. *Retirados* (`forget_exported_wires`) quita los eliminados
y modificados, `wire_export_status` los cuenta todos. La lista de hilos de producción
(`wire_list`) contiene siempre todos los hilos.

**Solo los hilos seleccionados:** *Guardar hilos seleccionados…* en el mismo lugar guarda la
lista de los hilos seleccionados en la página mostrada; el parámetro `wires` los nombra en
las cuatro listas. No se registran como exportados. La lista general indica además el haz de
cada hilo, la dirección en la que sale de sus extremos y las canaletas y las rutas de
tendido por las que pasa, y admite otro separador y otro juego de caracteres (`separator`,
`encoding`).

**Textos en los hilos:** una máquina que imprime en los hilos recibe un texto para el principio, el final y el centro de
cada hilo (`text_from`, `text_to`, `text_middle` de las listas para Komax, Schleuniger y Rittal). `{wire}`, `{from}`,
`{to}`, `{harness}`, `{color}` y `{section}` representan los valores del hilo: `{wire} {to}` imprime su número y su destino.
La lista tiene entonces las columnas `TextFrom`, `TextTo` y `TextMiddle`; un perfil de exportación guarda los textos de una máquina.
Un hilo suelto de un armario no tiene `{harness}`. *Guardar hilos nuevos…* y *Guardar hilos seleccionados…* escriben
la lista sin textos: expórtela en su lugar con `scope=new` o `wires` y los textos, tras `scope=new` después
`mark_wires_exported`.

## Planos de clavos

Tableros de montaje a escala: el haz como ramas desde un nodo común hasta los conectores,
cada una tan larga como exigen las longitudes de los hilos y tan gruesa como su haz, con
clavos, longitudes de rama y la tabla de pines de cada conector, en A3 a la menor escala
normalizada en la que cabe (ventana de mazos › *Plano de clavos (SVG)…*, exportador
`nailboard`, comando `harness_nailboard`).

Un mazo con la topología guardada se dibuja con esa topología: cada segmento con su
longitud ajustada y tan grueso como los hilos que pasan por él, las ramas donde salen del
haz, un clavo en cada nodo, las protecciones y las fijaciones en su sitio y listadas
debajo con sus artículos. Las ramas guardan distancia, así que las direcciones son las del
tablero y no las del armario. Un segmento que cierra un bucle es una línea discontinua,
uno demasiado corto para la escala lleva una marca de corte. Un haz grande recibe una hoja
mayor, hasta A0.
