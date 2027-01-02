# Gestión de artículos

La base de datos de artículos compartida por todos los proyectos (estilo EPLAN): datos
comerciales, técnicos y de montaje, plantillas de función, puntos de conexión, gráficos
2D / 3D y la importación de datos de fabricantes. Los artículos se comparten entre
instalaciones a través del [servidor de artículos](../parts-server.md).

## Base de datos de artículos

Una **base de datos de artículos** global compartida por todos los proyectos (árbol de
grupo principal de productos / grupo / subgrupo, filtro), con datos generales,
comerciales (precio, unidad de precio, embalaje, unidad de cantidad), técnicos y de
montaje (dimensiones, peso), accesorios y una **plantilla de función** por artículo
(p. ej. bobina A1/A2, contactos principales, 13/14 NA). La base de datos se guarda en una
**carpeta de artículos**: un archivo por artículo, con su imagen y su modelo 3D al lado
(la carpeta `parts/default/` de los datos de la aplicación en el escritorio, una carpeta
del sistema de archivos privado en el navegador). Un número de artículo se conserva
exactamente como se indica, incluido un `/` que los números de fabricante suelen tener
(`TB.LNPG/M63`, `WAGO.750-306/000-005`, `PXC.0825670`, `PXC.0825670:/`,
`FES.5111184`, `HAR.09140060313`, `RIT.3584000`, `SLZ.10.01.29.00396`,
`PXC.SAC-4P-M12MS-M8FS SH BK/.../.`). El archivo del artículo escribe `/`, `\` y un
punto al principio o al final como `%2F`, `%5C` y `%2E`
(`parts/TB/LNPG%2FM63.json`); el número se lee del archivo, nunca de su nombre.
Un número no debe estar vacío o constar solo de puntos, ni contener un carácter de control, ni empezar o
terminar con espacios. Cuando el fabricante tiene un código conocido
(`PXC` para Phoenix Contact, `WAGO`, `SE` para Schneider Electric), el número empieza por
ese código. El número de pedido y el número de tipo son ambos obligatorios: el número es ese
prefijo, un punto y el número de pedido. Cada fabricante tiene un número de pedido único,
el código de pedido, así que el número de artículo es siempre ese prefijo, un punto y el
número de pedido. Algunos fabricantes, como Phoenix Contact, WAGO y Balluff, también
proporcionan un número de tipo aparte, la designación descriptiva del producto, que suele
codificar características del producto y puede llegar a ser muy largo, aunque no siempre.
Cuando un fabricante solo tiene un identificador, el número de tipo duplica el número de
pedido. Las etiquetas, los totales de la lista de materiales, el análisis de serie y
curva de disparo, y las exportaciones IFC y EPLAN pueden usar el número de pedido, el
número de tipo o ambos, así que es más seguro duplicar el valor en ambos campos en
lugar de dejar `type_number` vacío. Dejar `type_number` vacío también puede parecer un
dato faltante o desconocido, mientras que duplicar `order_number` deja claro que el
fabricante no tiene un número de tipo aparte. El control de calidad de los catálogos
compartidos rechaza un artículo que no sigue esto. Los
artículos propios pueden quedar incompletos; el control avisa entonces y el artículo aún
puede introducirse y guardarse. El gestor de artículos de OpenECraft muestra esos avisos
mientras se edita el artículo. *Ajustes › Base de datos de artículos*
lista las carpetas de artículos: una está activa, otra (un checkout de git, un recurso
compartido) se puede añadir y activar. *Restablecer la base de datos de artículos…*
empieza una carpeta nueva y vacía y conserva la anterior. El primer arranque de una
versión con carpetas de artículos traslada allí la base que guardaba una versión anterior.
Los artículos que la carpeta no puede guardar tal como eran se nombran, y sus datos
originales quedan en su archivo `not-moved.json`.
Una carpeta de artículos se abre desde su índice de búsqueda (`.cache/parts-index.json`,
reconstruido a partir de los archivos de artículos si falta): un archivo de artículo se
lee cuando el artículo se muestra, se edita o se usa, así que una base grande se abre
rápido.

- **Accesorios** que solo funcionan con otros artículos (contactos auxiliares y de
  señalización, bloques de contactos, pestaña *Accesorios*): un artículo lista sus
  accesorios, y un accesorio puede nombrar los artículos a los que se adapta
  (*Compatible con estos artículos*) – cualquiera de los dos lados forma la pareja, de
  modo que un accesorio sirve para muchos artículos y los datos de un fabricante pueden
  añadir uno sin cambiar sus artículos principales (el contacto de señalización Hager
  CZ001 nombra el interruptor diferencial CCA216D, el CDA440D nombra el CZ001). Un
  accesorio se marca como tal y dice dónde se monta: en el frente (apilado en
  profundidad), en el lado izquierdo o derecho (junto al artículo en el carril), bajo el
  artículo como la base sobre la que se apoya (el módulo de componentes univers N bajo
  el interruptor-seccionador con fusibles NH1 Hager LT153: el dispositivo toma la huella
  del módulo y el artículo queda centrado delante de él), integrado en el artículo (la
  bobina de mínima tensión y el interruptor auxiliar en las ranuras del interruptor
  automático h3+ HNT161GR: sin espacio propio, sus bornes están en el interruptor, y sus
  bobinas dibujadas junto al interruptor son funciones del accesorio, no una segunda
  función principal) o en ningún sitio.
  Varios de un mismo artículo base quedan uno junto a otro a lo largo del lado más largo
  del artículo (los transformadores de corriente Hager LVZW150 encajados detrás de los
  tres polos de una regleta seccionadora con fusibles NH LVSG), y artículos base
  distintos, unos sobre otros. En un proyecto, la pestaña *Artículos* del dispositivo
  ofrece los accesorios que se adaptan a sus artículos (*Añadir accesorio*) y muestra el
  artículo sobre el que se asienta cada uno; sus funciones se suman a los contactos del
  dispositivo; la comprobación `accessories` notifica un accesorio en un dispositivo sin
  un artículo al que se adapte; el diseño del armario y la vista 3D lo dibujan en su
  lugar con sus propios bornes, y el dispositivo se hace más ancho o más profundo. Un
  accesorio sin el que el artículo no funciona se marca como *Requerido*: elegir el
  artículo para un dispositivo lo añade, salvo que el ajuste
  `project.skip_required_accessories` esté activado, y la comprobación
  `required_accessories` informa de un dispositivo al que le falta. Colocar el
  artículo como dispositivo nuevo también lo añade, en el mismo paso de deshacer, e indica cuántos
  accesorios opcionales se pueden elegir; la selección de artículo muestra ambos junto al artículo. Una
  **lista de accesorios** (*Nueva lista de accesorios*) es un registro con nombre en el árbol de
  artículos que contiene accesorios con sus cantidades y al que remiten varios artículos, de modo que
  se edita una sola vez. Una lista requerida con *Insertar la lista completa* trae todos sus
  accesorios, cualquier otra lista requerida pide uno de ellos, y elegir la lista los añade todos. Los
  accesorios obligatorios se añaden para la cantidad que tiene el artículo al colocarlo o elegirlo; un
  cambio posterior de la cantidad no los modifica. Un
  accesorio y una lista de accesorios no pueden tener accesorios propios. Línea
  de comandos / MCP: `list_accessories`, `add_accessory`, `add_accessories`, `list_accessory_lists`,
  `set_accessory_list`, `set_part_accessory`, `remove_part_accessory`; servidor de artículos:
  `GET /parts/{number}/accessories`; columnas CSV `Accessory`, `Accessory mounting`,
  `Fits`, `Required accessories`, `Accessory list` (números de artículo separados por `,`, por ` | ` cuando
  uno contiene una coma); referencias BMEcat de los tipos `accessories` y
  `base_product`; XML de EPLAN y EDZ `P_ARTICLE_ISACCESSORY` y `<accessoryposition>`
  (`necessary`: obligatorio; una lista de accesorios da sus artículos, obligatorios cuando
  se inserta completa).
- **Enlaces** a las páginas y archivos del fabricante (pestaña *Enlaces*): la hoja de
  datos y una lista de enlaces, cada uno con su tipo (página del producto, hoja de
  datos, manual, certificado, dibujo, modelo 3D, datos EPLAN (EDZ), descripción del
  dispositivo (GSD, ESI), página de descargas) y un nombre opcional. Un enlace puede
  guardar además una copia archivada de su dirección (`archive_url`, una captura http
  o https como una página de Wayback Machine) por si la dirección del fabricante deja
  de funcionar más adelante. Los archivos permanecen en el sitio del fabricante, así
  que siempre están actualizados; los detalles del artículo, el portal de datos y la
  página web del servidor de artículos los abren en el navegador, y junto a ellos la
  copia archivada cuando se indica una. Un catálogo del servidor de artículos tiene
  sus propios enlaces (las páginas de descarga del fabricante). Los catálogos
  incluidos dan a sus artículos la página del producto del fabricante. Columna CSV
  `Links` (`Tipo dirección [nombre]`, ` | ` entre ellos) y columna CSV `Archive links`
  (`dirección archivo`, ` | ` entre ellos, solo los enlaces que tienen una copia archivada);
  los documentos BMEcat con
  dirección web y los documentos externos de EPLAN (`P_ARTICLE_EXTERNAL_DOCUMENT_1` …)
  se leen y escriben como enlaces.
- **Discrepancias de fuentes**: fabricantes y distribuidores publican a veces
  especificaciones contradictorias del mismo artículo. El artículo conserva el valor
  canónico en su campo habitual (`description`, `tech_data`,
  `mounting_data.hole_thread`, …) y puede listar además `discrepancies`: cada una
  nombra el campo, por qué se conserva ese valor (`reason`) y lo que dice cada
  fuente (`sources`: `value`, `source`, `url`, `archive_url` opcional, `retrieved`
  como `YYYY-MM-DD`). Los detalles del artículo, el portal de datos y la página web
  del servidor de artículos las muestran bajo los enlaces. Los archivos de artículo
  JSON las llevan; la columna CSV `Discrepancies` las guarda como un arreglo JSON.
  Los archivos de catálogo antiguos y los CSV sin `discrepancies` siguen siendo
  legibles.
- **Conjuntos**: un artículo puede constar de artículos componentes con cantidades
  (pestaña *Accesorios*, columna CSV `Components`: `NUM:2|NUM2`); la lista de materiales
  los lista bajo el conjunto (los conjuntos anidados se resuelven a cualquier profundidad,
  con el precio como incluido). Toma los artículos de los equipos de la relación de
  artículos, una fila por referencia de artículo con su equipo por su ID y, debajo, los
  componentes de un conjunto; la comprobación `assembly_cycle` informa de un artículo que se
  contiene a sí mismo a través de sus conjuntos. Los archivos XML de EPLAN y EDZ dan los
  componentes a partir de `<assemblyposition>` y `<moduleposition>` (`count`); la
  exportación XML de EPLAN los escribe como `<assemblyposition>`.
- **Variantes**: un artículo puede ser una variante de otro (*Variante de* en la pestaña
  *Portal de datos*, `variant_of` en los datos del artículo, con la *ID de variante*
  `variant`). El archivo del artículo base contiene todas sus variantes, cada una con su ID,
  su número de artículo y solo los campos que difieren; entre ellos, un campo que una
  variante tiene vacío o a cero donde su artículo base tiene un valor. En el árbol, en la
  búsqueda y en el servidor de artículos, cada variante es un artículo completo con su propio
  número. Cuando cambia el artículo base, lo siguen los campos que eran iguales en la
  variante. Una variante cuyo artículo base está en otra carpeta de artículos, o eliminado,
  tiene un archivo de artículo completo propio. Un artículo que nombra un artículo base sin
  ID de variante (archivos antiguos, un archivo CSV sin la columna `Variant`) toma de su
  artículo base los campos que deja vacíos; en la base de datos de artículos se convierte en
  una variante completa al abrirse, y su próximo cambio lo lleva al archivo del artículo
  base. La comprobación `variant_cycle` informa de un artículo así que es una variante de sí
  mismo. Columnas CSV `Variant of` y `Variant`. En los archivos XML de EPLAN y EDZ, la
  variante 1 de un artículo (`<variant>`; la primera, si ninguna es 1) conserva el número de
  artículo y es el artículo base, las demás pasan a ser sus variantes: una sin número propio
  se numera `<número de artículo>-V<P_ARTICLE_VARIANT>` (`-V2`, `-V3`, …) y una con su propio
  `P_ARTICLE_PARTNR` lo conserva. Los artículos importados con una versión anterior se agrupan
  cuando se importan de nuevo.
  La exportación XML de EPLAN escribe un artículo y sus variantes como un solo `<part>` con
  sus `<variant>`, con sus posiciones de accesorios, de modo que los artículos importados se
  vuelven a leer tal como eran; una variante cuyo artículo base no está en la exportación es
  un `<part>` propio.
- **Variantes elegidas por regla**: la *Regla de variante* de una variante (pestaña *Portal de
  datos*) dice cuándo se toma, como expresión del lenguaje de formato leída en el dispositivo
  (`device.location = "A1"`). Al elegir o asignar el artículo base a un dispositivo se toma la
  variante cuya regla se cumple, o el artículo base si no se cumple ninguna; cuando se cumplen las
  reglas de varias, la selección se rechaza y las nombra. `select_variants` (línea de comandos /
  MCP) vuelve a seguir las reglas tras un cambio del proyecto; una variante sin regla se eligió a
  mano y se queda. El artículo base y sus variantes con regla entran juntos en el proyecto. Columna
  CSV `Variant rule`.
- **Textos por idioma**: la descripción y la nota pueden tener un texto para cada idioma (pestaña
  *General*, *Otros idiomas*). Los informes, la lista de materiales y las exportaciones muestran el
  del idioma de origen del proyecto, una salida en otro idioma el de su idioma; si no lo hay, valen
  la descripción y la nota del artículo. Las páginas con idiomas de visualización muestran el texto
  de cada uno; el que el artículo no tiene se toma del diccionario de traducción. Los archivos XML de EPLAN y EDZ traen y conservan todos sus
  idiomas. Columnas CSV `Descriptions` y `Notes` (un objeto JSON por código de idioma).
- **Precios en varias monedas**: además de su precio, un artículo puede tener uno para cada otra
  moneda, cada uno con su propia unidad de precio (pestaña *Precios / otros*, *Otros precios*). El ajuste
  del proyecto `project.part_currency` (*Moneda de los precios de los artículos* en los ajustes)
  elige el que muestran los informes, la lista de materiales y las exportaciones; sin él, cada
  artículo muestra el suyo. Los precios nunca se convierten: un artículo sin precio en la moneda
  elegida muestra `?`, igual que las sumas de las que forma parte. Columna CSV `Prices` (un objeto
  JSON por moneda). En la línea de comandos / MCP, `set_part_data` define los textos, los precios y
  la regla de variante de un artículo del proyecto, `paste_part_data` pasa áreas elegidas de un artículo a
  muchos otros y `compare_parts` pone artículos uno al lado del otro. En la gestión de artículos, *Pasar datos…* y
  *Comparar artículos* hacen lo mismo con los artículos marcados en el árbol. *Copiar* pregunta qué variantes
  del artículo se copian también (`copy_project_part`).
- **Datos de montaje tipificados** por artículo (pestaña *Montaje*): distancias (arriba,
  abajo, izquierda, derecha, frente, CEM, espacio de servicio), taladros de montaje con
  rosca, recortes de puerta, frontales y de cara (varios por artículo, cada uno redondo o
  rectangular con su centro desde el medio de la vista frontal, un giro y un radio de
  esquina: tabla y vista previa en la pestaña, forma de texto
  `197 x 141 @ 0/-6.5 R3 15°; Ø16 @ 80/60`), potencia disipada, cuánto sobresale un
  accesorio, fijación, caras, clase de colisión y tipo de borne. Gobiernan las
  comprobaciones del armario, el taladrado, los recortes y el cálculo de climatización;
  el CSV tiene una columna por valor (`Power loss`, `Mounting holes`, …). Los artículos
  más antiguos con estos valores como líneas `Key: value` en los datos técnicos siguen
  funcionando; las importaciones y el catálogo integrado pasan tales líneas a los campos
  tipificados, y el editor de artículos lo ofrece para los artículos existentes. Las distancias
  que contienen y la `Stock length` de canales, carriles y barras colectoras pueden darse en mm, cm, m, km, in o ft
  (`Stock length: 2 m`); un número sin unidad está en mm.
  La potencia disipada se lee en W, kW o mW, `Plate load` y `Door load` de una envolvente en kg, g, t, lb, N o kN, y
  `Max temperature` y `Operating temperature` de un aparato en °C, °F o K (sin unidad: W, kg y °C). Un valor en otra
  unidad cuenta como ausente; las comprobaciones del montaje indican una carga que no pueden leer.
- **Puntos de montaje y superficies de colocación** del fabricante (pestaña *Montaje*, *Puntos de montaje*;
  columna CSV `Mounting points`): `handle foot 10/95/0; receiver front 0/0/60 45 x 90`. Un `handle` es un punto de
  agarre por el que se sujeta el artículo, un `receiver` un punto de montaje que recibe el punto de agarre de otro
  artículo, cada uno con un nombre y su lugar desde la arista superior izquierda del dorso del artículo (x a la
  derecha, y hacia abajo, z hacia delante, mm); uno con tamaño es una superficie de colocación con sus esquinas, los
  centros de sus bordes y su centro. El diseño del armario los ofrece junto a los puntos integrados (comando
  `set_part_mounting`).
- **Macro del fabricante** (pestaña *Gráficos*, *Macro*): un archivo de macro con una macro de ventana. Al
  colocar el artículo en una página se dibuja la macro, como dispositivo nuevo con el artículo y sus accesorios
  obligatorios. Si la macro tiene una disposición de armario, sus elementos son la macro 3D del artículo: colocado en un
  armario, el artículo trae los demás en un grupo (comando `set_part_macro`).
- **Símbolo de una función** (pestaña *Funciones*, columnas *Predeterminado* y *Símbolo*): cada función de un artículo
  puede nombrar el símbolo con el que se coloca: uno integrado, uno del proyecto o una variante de símbolo del artículo,
  con tantos puntos de conexión como la función; *(según su tipo)* es el símbolo integrado de su tipo.
  *Predeterminado* marca la función con la que se coloca el artículo; sin marca se coloca la variante de símbolo
  predeterminada o, si no la hay, la primera función. **Establecer como predeterminada** en una variante de símbolo quita
  la marca, y una macro del fabricante va antes que todas. Las funciones abiertas de un dispositivo también se colocan
  con sus símbolos; una variante de símbolo solo cuando el artículo ya se colocó en el proyecto. Un símbolo que no
  tienen ni el proyecto ni el artículo, o uno con otro número de puntos de conexión, no se coloca: lo sustituye el integrado, y la
  comprobación `part_symbols` avisa del artículo y la función. Antes de eliminar un símbolo que nombran artículos, el
  editor de símbolos lista esos artículos. Los símbolos y la marca se mantienen al importar de nuevo
  el artículo o al actualizarlo desde el servidor de artículos. Columna CSV `Function symbols` (una matriz JSON de las
  claves, `*` antes de la de la función predeterminada). Comandos: `list_part_functions`, `set_part_function`.
- **Símbolos que viajan con el artículo** (pestaña *Funciones*, *Símbolos en el artículo*): un artículo lleva una copia de
  los símbolos de proyecto que nombra cuando se transfiere a la base de datos de artículos, se sube al servidor de
  artículos o se exporta como JSON (*Extras* › *Símbolos en la exportación JSON*, activado al principio), y de ahí a las
  carpetas de artículos y sus archivos ZIP. **Copiar los símbolos al artículo** lo hace en el momento. La pestaña muestra
  de qué símbolo y en qué día se hizo cada copia; editar el símbolo del proyecto no cambia la copia, el artículo recibe
  una nueva cuando vuelve a salir del proyecto. Un proyecto sin el símbolo recibe la copia con el artículo. Si tiene otro
  dibujo bajo la misma clave, su símbolo se queda y la copia entra al lado con una clave nueva; **Colocar el artículo
  con** toma entonces el símbolo del proyecto, o pone la copia en su lugar, mientras ningún símbolo colocado reciba otros
  puntos de conexión. El CSV, el XML de EPLAN y las páginas copiadas no llevan los dibujos. Una copia que no se puede leer
  o que es mayor que cualquier símbolo hecho aquí se omite. Comandos: `copy_part_symbols`, `use_part_symbols`.
- **Variantes de símbolo** (pestaña *Gráficos*): los símbolos que una importación de EPLAN (EDZ, XML de artículos) dio
  al artículo, cada uno con su dibujo, clave, tipo de función, canal de PLC, avisos y colocaciones sin resolver.
  **Establecer como predeterminada** convierte una en la función principal, que se coloca cuando no se elige ninguna
  variante (una macro del fabricante va antes). Sin una predeterminada, cuando al símbolo importado le faltan los polos
  de un interruptor automático, un guardamotor o un interruptor principal, el editor pregunta si se coloca el símbolo
  integrado o el importado. **Quitar** retira una; los símbolos ya colocados conservan su dibujo.
  **Editar símbolo** abre el símbolo en el editor de símbolos en cuanto el proyecto lo tiene, es decir, después de
  colocar la variante; el cambio se ve en cada colocación del proyecto, el propio artículo conserva el dibujo
  importado. La predeterminada y las retiradas se mantienen al importar de nuevo el artículo o al actualizarlo desde el
  servidor de artículos. Para recuperar una variante retirada, eliminar el artículo de la base de datos de artículos e
  importarlo de nuevo, y después comparar los artículos del proyecto con la base de datos (menú *Extras*) y adoptar lo
  que difiera en este artículo. Comandos: `list_part_variants`,
  `set_part_variant_default`, `remove_part_variant`.
- **Puntos de conexión** por artículo (designación, posición en la vista frontal, la
  dirección por la que sale el hilo); los artículos que no tienen propios los reciben de
  las plantillas de función según la convención IEC (designaciones impares arriba, pares
  abajo, los dispositivos de puerta por detrás, los módulos de PLC abajo, los
  descargadores de sobretensiones con la tierra y el contacto de señalización remota
  abajo). Los dispositivos de los catálogos incluidos que no se cablean así (Victron,
  Pylontech, Beckhoff, fuentes de alimentación Phoenix Contact) y los dispositivos de
  19 pulgadas (entrada de alimentación por detrás) tienen los suyos; los modelos
  generados dibujan sus bornes en los puntos de conexión. Se editan en el editor de
  artículos (pestaña *Puntos de conexión*: tabla, clic en la vista frontal para colocar
  uno); el diseño del armario cablea hasta ellos; columna CSV `Connection points`:
  `A1:22.5/0/55/up|A2:…`.
  En una borna en ángulo, *Girado* da el ángulo respecto a su dirección en la vista frontal
  e *Inclinado* el ángulo hacia delante, en grados; así sale el hilo de ella en la vista 3D, también en
  la puerta. *Abertura* es la profundidad a la que entra el conductor: la longitud de las
  punteras la sigue. En la columna CSV están detrás de los límites de los hilos:
  `L:44/23/33/up/0.75/2.5/2/9/-30/0`.
  La *Longitud de pelado* es la del conductor para el borne: un extremo desnudo se pela así, y donde
  no se conoce la abertura una puntera es como mucho igual de larga. El *Par de apriete* mínimo y máximo de su
  tornillo, en Nm, se muestra en el asistente de cableado. En la columna CSV
  están al final: `1:5/0/40/up/0/0/0/0/0/0/9/0.5/0.6`.

## Gráficos y modelos 3D

Pestaña *Gráficos* de un artículo. **Imagen del producto**: un archivo PNG o JPEG, guardado como JPEG
pequeño de 192 px como máximo, igual que la imagen de un archivo EDZ.

**Vista frontal 2D** (SVG o DXF): un dibujo DXF en su unidad (`$INSUNITS`), con sus líneas, arcos,
círculos, polilíneas, splines, referencias a bloques, rellenos sólidos y textos; lo que está en una
capa oculta se omite. Si el archivo contiene varias vistas (el dibujo, sus presentaciones, sus
bloques), *Vista del dibujo* elige una tras la importación. *Girar 90°* gira la vista frontal. Un
dibujo de otro tamaño que los datos de montaje se estira hasta ellos; *Escalar al ancho del artículo*
sirve para un dibujo en otra unidad. Para un artículo con modelo 3D y sin vista frontal propia,
*Crear a partir del modelo 3D* dibuja la vista frontal: las aristas, contornos y límites de color del
modelo visibles desde el frente, sin las líneas entre las facetas de una superficie redonda. Un modelo
3D girado después necesita una nueva: quitar la vista frontal y crearla otra vez.

**Modelo 3D**:

- **STL**, **OBJ**;
- **STEP**: sólidos y modelos de superficies de archivos AP203 / AP214 / AP242,
  incluidas las aristas elípticas y las polilíneas, con los colores de sus superficies,
  colocados según su estructura de ensamblaje (también cuando los cuerpos de una pieza
  dependen de otra representación, como en los modelos CAD de CADENAS, p. ej. los de
  Rittal), teselados y convertidos a mm;
- **IGES 5.3**: sólidos y superficies recortadas;
- **Parasolid** (`.x_t` / `.x_b`): cuerpos de archivos de transmisión V13 y posteriores,
  planos, cilindros, conos, esferas, toros y superficies B teselados con exactitud,
  redondeos y otras caras procedurales rellenados desde su contorno;
- **IFC**: cuerpos teselados, facetados y extruidos de todos los productos, colocados y
  convertidos a mm;
- **JT**: las mallas de tiras de triángulos de los archivos JT 8;
- **SolidCraft** (`.sc`): los cuerpos del modelo que SolidCraft guarda con un diseño,
  colocados por sus componentes; planos y la forma NURBS de las caras curvas teselados
  exactamente, cuerpos de malla tal cual. Un diseño guardado sin la caché del modelo solo
  se lee si contiene únicamente cuerpos de malla.

El modelo de la placa de montaje de una envolvente, un archivo aparte como el archivo
`CAD_MPL_…` de los modelos CAD de Rittal, se lee con *Importar su modelo…* en *Placa de
montaje*: su ancho y su alto pasan a ser los datos de artículo `Mounting size: 699 x 1896`,
y una envolvente del artículo recibe una placa de ese tamaño, centrada salvo que el
artículo indique su `Mounting origin`.

Los artículos con dimensiones pero sin modelo reciben uno generado según lo que son:
dispositivos de carril DIN con sus bornes, palanca o pantalla, bornes en sus colores (PE
verde, N azul), módulos de PLC, interruptores-seccionadores con fusibles, electrónica de
montaje mural con pantalla, prensaestopas (cuerpo hexagonal, cuello y cúpula, en latón
niquelado o poliamida según su material y color), dispositivos de 19 pulgadas y baterías
de rack, módulos fotovoltaicos, bombas, motores, depósitos, bombas de calor,
compresores, secadores frigoríficos, válvulas con palanca o actuador, accesorios de
tubería, colectores y unidades de tratamiento de aire. Los dispositivos de los catálogos
incluidos se dibujan según sus fotos de producto: los inversores Victron con sus
cantoneras negras y su banda naranja, el Cerbo GX y el SmartShunt, el distribuidor Lynx,
las baterías de rack Pylontech con asas y bornes, los interruptores-seccionadores con
fusibles, contadores y aparatos modulares Hager, los descargadores DEHN con sus módulos
enchufables, los terminales EtherCAT de Beckhoff, las fuentes de alimentación Phoenix
Contact, los guardamotores y contactores Siemens. Los modelos generados están pintados
(un color por triángulo, `colors` de la malla), igual que los modelos STEP con colores
de superficie; los demás importados toman el color que la vista 3D da al dispositivo. Los artículos de pie se apoyan en vertical sobre el suelo de
una sala.

## Artículos en el proyecto

- **Artículos del proyecto**: los artículos se copian al proyecto cuando se asignan;
  *Extras › Comparar los artículos del proyecto con la base de datos…* lista las diferencias
  campo por campo y adopta los campos marcados (comandos `list_project_part_differences`,
  `sync_project_parts`); transferir proyecto → base de datos, quitar los
  artículos del proyecto no usados.
- Diálogo de **Selección de artículo** con *selección de dispositivo* (solo artículos
  que proporcionan la función principal del dispositivo); varios artículos por
  dispositivo con cantidad (contactor + bloque auxiliar). *Comparar artículos* pone uno al lado
  del otro los artículos marcados en su árbol; el que se elige allí pasa al dispositivo.
- **Reemplazar un artículo:** *Selección de artículo…* en el menú contextual de un
  dispositivo reemplaza su artículo principal, *Reemplazar artículo…* junto a un artículo
  en la pestaña Artículos de las propiedades ese artículo; una lista en el diálogo cambia
  entre reemplazar y añadir. El nuevo artículo conserva el lugar, la cantidad y las
  funciones vinculadas al anterior; las designaciones de los puntos de conexión se
  mantienen («Aplicar designaciones» toma las del nuevo artículo). En la línea de
  comandos / MCP: `replace_part`.
- Las plantillas de función gobiernan los **contactos de reserva** en la imagen de
  contactos, «Aplicar designaciones» (números de los puntos de conexión tomados del
  artículo) y la comprobación del proyecto (más funciones colocadas de las que
  proporcionan los artículos, artículos que faltan en el proyecto).
  Un símbolo del proyecto cuenta como el integrado del que es copia, un contacto dibujado por uno mismo como un contacto de su tipo.
- **Selección de dispositivo en la línea de comandos / MCP:** `select_part` hace de un
  artículo el artículo principal de un dispositivo y asigna sus plantillas de función a
  las funciones colocadas: una función conserva la plantilla de sus designaciones de
  puntos de conexión, las demás toman la siguiente plantilla de su tipo y sus
  designaciones. Lista las plantillas que quedan libres (funciones de reserva por
  colocar) y las funciones que ninguna plantilla proporciona. Los accesorios de un
  artículo y los artículos de un conjunto llegan con él al proyecto. Las funciones cuyas
  designaciones propias reemplaza aparecen con las designaciones que tenían. Una función
  conserva la plantilla con la que se emparejó; `open_templates`, `unpaired_functions` y
  `place_open_template` listan las plantillas libres y las funciones sin ninguna y colocan una
  función a partir de una plantilla libre.
- **Dispositivos con canales (actuadores KNX y similares):** una plantilla de función puede
  nombrar el canal que representa (su descripción, `Channel A`); una función colocada a partir
  de ella, con `place_open_template` o con *Aplicar designaciones*, recibe ese nombre como texto
  de función, y la lista de funciones sin colocar lo muestra. Así un actuador es un solo
  dispositivo: su vista general con la conexión al bus en una página, cada canal en la página de
  su circuito con una referencia cruzada a la vista general y de vuelta, una línea en la lista
  de materiales. Los artículos genéricos `GEN.KNX-…` (fuentes de alimentación, acoplador de
  línea, router e interfaz IP, interfaz USB, actuadores de conmutación de 4 a 24 canales,
  reguladores, actuadores de persianas, calefacción y RGBW, entradas binarias) y los
  dispositivos KNX de los catálogos incluidos (ABB, Gira, Hager, Jung, MDT, Schneider Electric,
  Siemens, Theben) llevan tales plantillas.
- **Bus KNX:** un dispositivo es un dispositivo KNX cuando uno de sus artículos tiene
  `Bus: KNX` en sus datos técnicos (o su bus de campo es KNX). Su dirección física es la
  propiedad de dispositivo *Dirección de bus* (`1.1.5`; una fuente de alimentación recibe su
  línea, `1.1`). La comprobación `knx` informa de direcciones que no lo son o están asignadas dos
  veces, líneas sin fuente de alimentación KNX, líneas cuyos dispositivos consumen más corriente
  de bus de la que dan sus fuentes (`Bus current: 10 mA` en los datos técnicos, 10 mA cuando
  falta) y líneas de más de 64 dispositivos; el informe *Dispositivos KNX* los lista por línea.
  En la línea de comandos / MCP: `list_knx_devices`, y `number_knx_addresses` numera una línea
  en el orden del esquema.
- **Números de artículo que solo difieren en mayúsculas y minúsculas** (`SIE.3RT2015` y
  `Sie.3rt2015`): la comprobación `part_number_case` avisa de ellos.
- **Comprobaciones de los artículos:** la comprobación del proyecto examina cada artículo del proyecto, usado o no: un
  número de artículo asignado dos veces (`part_number_twice`), una propiedad que falta o es errónea, como una medida
  negativa o una tensión sin unidad (`part_properties`), un *Número ERP* o *Número PDM* en varios artículos
  (`part_system_numbers`; también cuenta el número que una importación ERP dio al artículo), una función cuyo símbolo
  no se puede colocar (`part_symbols`) y los artículos
  descatalogados con su sucesor (`part_lifecycle`). El esquema de comprobación dice cuáles se ejecutan y con qué
  nivel, y un mensaje aceptado como comprobado sigue aceptado en la siguiente ejecución. El árbol de artículos del
  proyecto marca los que tienen mensajes abiertos, y un clic en el mensaje del panel Mensajes abre el artículo.

El panel *Lista de materiales* lista cada artículo con su cantidad tal como la cuenta el
informe, sin agrupar o por fabricante, grupo de productos, estructura o ubicación de los
dispositivos. Un clic en el título de una columna la ordena. Un clic en un número de artículo
muestra sus dispositivos debajo de la lista: allí se cambia la cantidad, se reemplaza el
artículo y un clic en el identificador lleva al dispositivo en su página o en la disposición
del armario. Las envolventes, los planos de montaje, los accesorios, los carriles, las canaletas
y los embarrados de la disposición del armario y los cables que necesitan el artículo también
tienen filas allí: un clic lleva al lugar y el artículo se reemplaza allí. Su cantidad se deriva
del proyecto y no se edita; al señalarla se ve de qué. Los artículos que se derivan del sistema y
del tamaño de una envolvente, como los paneles laterales, se cambian en la envolvente. Los mazos y
el material de cableado y de marcado solo se nombran; un cable por metros sin longitud cuenta como
`?`. Los números de artículo que solo difieren en mayúsculas o espacios se nombran entre sí.
Comandos: `list_bill_of_materials` y, para los lugares, `set_panel_item`, `set_enclosure`,
`set_mounting_plane` y `apply_cable_part`.

*Agrupar por* en ese panel convierte la lista en un árbol: elija fabricante, grupo de productos,
estructura o ubicación, añada niveles con *Luego por…* (ubicación, luego fabricante) o tome con
*➕ Propiedad* cualquier propiedad del artículo o del dispositivo, también las suyas. Cada grupo
muestra el número de sus filas y se pliega con un clic. Un artículo que necesitan varios grupos
está en cada uno con la cantidad usada allí; juntas dan el total. *Sin valor* contiene lo que no
tiene ninguno, como los cables y el material de cableado cuando el valor lo dan los dispositivos.
La agrupación se conserva para usted, no en el proyecto. En el comando, `group_by` nombra los
niveles: `location,manufacturer` o `part.supplier`.

*Números de posición* en ese panel da a cada artículo un número que se mantiene cuando se añaden
o quitan artículos: con inicio, paso, orden y una cuenta que se reinicia por fabricante o grupo
de productos. Mientras haya números, *Conservar los números asignados* está marcado y solo los
artículos sin número reciben el siguiente; el número de un artículo que ya no se usa no se asigna
otra vez. Un número suelto se escribe en su artículo, debajo de la tabla, y allí se indica si otro
artículo ya lo tiene. El informe muestra los números como posición. Un artículo sin número no
tiene posición allí, y la comprobación `bill_numbers` lo nombra, igual que un número asignado a
varios artículos. Comandos: `number_bill_of_materials`, `set_bill_position`,
`remove_bill_positions`.

*Exportar CSV…* y *Exportar a Excel…* en ese panel escriben las cantidades como tabla para editar:
una fila por cada artículo de cada dispositivo, con un ID que lo vuelve a encontrar. *Importar CSV /
Excel…* lee la tabla editada y muestra primero lo que cambiaría; las filas que no se pueden tomar se
listan con el motivo. Lo que se aplica es un solo paso de deshacer. Se vuelven a leer las columnas
`quantity` y `position`, y el número de posición vale para el artículo en todas sus filas. Se pueden
mover o añadir columnas; una fila que falta y una posición vacía no cambian nada. Las filas con `no`
en `editable` las cuenta el programa, como cables, armarios y cableado. Exportaciones:
`bill_quantities_csv`, `bill_quantities_xlsx`; comando: `import_bill_quantities`.

*Artículos sin dispositivo* en ese panel muestra, en lugar de la lista de materiales, los
artículos del proyecto que no usa ningún dispositivo, cable, mazo ni dispositivo planificado ni
nada en la disposición del armario. Arrastrado por su número a una página de esquema, un artículo
se convierte allí en un dispositivo. El menú de un artículo (clic derecho) lo muestra en la gestión
de artículos o lo quita del proyecto. Comandos: `list_parts_without_device`, `place_part`,
`delete_project_part`.

**Artículos supervisados** (pestaña *Dispositivos*, un panel): los artículos que el proyecto debe usar, introducidos antes
o durante el dibujo del esquema, cada uno con la cantidad permitida, la parte de la instalación y una descripción. Un
artículo puede tener varias entradas; sus cantidades se suman. El panel muestra cuántos se usan y cuántos quedan, contados
como en la lista de materiales, y muestra los artículos usados que no están en la lista. La comprobación
`monitored_parts` avisa de un artículo usado más veces de lo permitido y señala lo que queda por usar. La lista no cambia
ni los dispositivos ni la lista de materiales.
*Colocar dispositivo* en una entrada cuelga el artículo del puntero: el siguiente clic en una página coloca un dispositivo
con él. Un artículo usado que no está en la lista también se puede arrastrar a una página. *Importar CSV / Excel* lee
entradas de un archivo CSV o un libro de Excel con las columnas `Part`, `Allowed`, `Section` y `Description`, añadidas a la
lista o en su lugar; la exportación las escribe con las cantidades usadas y restantes. Una fila que no se puede leer hace
rechazar el archivo.
*Por grupo de productos* muestra los artículos, también los usados que no están en la lista, por grupo principal y grupo de
productos en el orden de sus números; sin ello están en el orden de entrada.
Comandos: `list_monitored_parts`, `set_monitored_part`, `remove_monitored_part`; de la línea de comandos
`import_monitored_parts`; exportaciones `monitored_parts_csv` y `monitored_parts_xlsx`.

## Importación y exportación

- **CSV** (separado por `;`, nombres de encabezado) y **JSON**, importación y
  exportación.
- Catálogos **BMEcat** (1.2 / 2005, tal como los publican fabricantes y mayoristas,
  p. ej. del EPLAN Data Portal o de los fondos de datos ETIM / eCl@ss): identificación,
  descripción, precio, hoja de datos, la clase ETIM / eCl@ss y cada característica como
  dato técnico; las dimensiones, el peso, la corriente / tensión asignada y la potencia
  disipada van a sus campos (por el nombre de la característica, o por los códigos ETIM
  de anchura, altura y profundidad).
- **XML de artículos de EPLAN**: la exportación de la gestión de artículos de EPLAN
  (`<part>` con atributos `P_ARTICLE_*` y variantes, textos en varios idiomas, grupos de
  productos por sus números de intercambio) se importa como los demás formatos, y los
  artículos se exportan como XML de artículos de EPLAN para el camino de vuelta (gestión
  de artículos, `parts_export --format eplan_xml`). Las plantillas de función se
  convierten en plantillas de función (las entradas y salidas de PLC, en funciones de
  PLC), las definiciones de puntos de conexión en puntos de conexión (los puntos de
  conexión en conectores como `X10.1`) con los hilos que admiten sus bornas (sección
  mínima y máxima en mm², convertida desde AWG donde solo se da esta, y el mayor número
  de hilos), los patrones de taladrado en taladros de montaje: taladros pasantes
  (`Ø3.3`) o roscados (`M4`), mientras que una posición rectangular o un taladro mayor
  que un tornillo es un recorte del artículo, con su lugar y su giro (el `197 x 141` de
  un panel HMI, 6,5 mm por encima del medio de su frente); los registros de taladrado se
  conservan con el artículo tal como son (su subtipo y su tercera dimensión aún no se
  interpretan). De los demás patrones de taladrado que enumera un artículo (cada uno con
  su propio desplazamiento), el primero solo de recortes es el **recorte frontal** del
  artículo, la abertura en la puerta delante de él en la placa de montaje (el frente de
  un interruptor automático); los demás (conexión trasera, girado 90°, otros recortes) se
  conservan en sus datos de montaje como sus otros patrones de taladrado, con los que se
  puede montar un dispositivo colocado.
  Los datos de carril de EPLAN (altura de encaje, desplazamiento del
  centro) o un texto que nombre el carril (*DIN rail*, *Hutschiene*, *TS 35*, *TS 15*,
  *35 x 15*, *G 32*) hacen del artículo uno para un carril de montaje de ese tamaño
  (*Carril de montaje 35 mm*).
- **EDZ** (archivos del EPLAN Data Portal, 7-Zip o ZIP como los publica ABB): el XML de artículos que contiene se
  lee como arriba, junto con las distancias, la potencia disipada y el enlace a la hoja
  de datos. Las macros de ventana 2D incrustadas se convierten en símbolos del proyecto.
  Una macro se reconoce por su contenido, sea cual sea su extensión (`.ema`, o `.ems`
  como EPLAN 2025 guarda las del Data Portal); un archivo de macro del artículo que no
  es una macro de ventana que esta versión lee se indica como tal.
  La imagen del producto se conserva con el artículo como un JPEG pequeño (192 px como
  máximo) y se muestra en los detalles del artículo con sus datos de montaje (montaje,
  taladros, recorte, distancias) y los hilos que admiten sus puntos de conexión.
  Una macro 3D del artículo (EPLAN Pro Panel, `…_3D.ema`, `P_ARTICLE_MACRO`) le da su
  modelo 3D cuando no tiene ninguno, también para el XML de artículos de un archivo EDZ
  desempaquetado o de una carpeta de proveedor; una macro cuyos cuerpos están en una
  forma que esta versión no lee, o una que no se encuentra, se notifica en los
  diagnósticos de EPLAN del artículo.
  Parts Manager y `parts_import` guardan también los archivos originales como adjuntos.
  Los registros de artículo del proyecto y del servidor llevan las definiciones
  convertidas y los diagnósticos.
  El XML de artículo de un archivo EDZ desempaquetado (`items/partxml/…part.xml`) se lee
  del mismo modo: con los archivos de puntos de conexión y de patrones de taladrado
  junto a él y las macros y las imágenes bajo `items/`.
- **Paquetes de armario** (archivos ZIP de configuradores de armarios como el
  configurador de Rittal): la lista de materiales (`bill-of-material.csv`) da los
  artículos; el primero es el armario configurado (prefijo de fabricante y nombre
  tomados de la macro de EPLAN, p. ej. `RIT.1360000`, tamaño de
  *WHD: 600x600x350 mm*, GTIN, identificador de configuración y sistema de armario
  compacto en sus datos técnicos) con las demás líneas como sus componentes. La vista
  previa de la macro de EPLAN Pro Panel se convierte en su imagen. Los cuerpos de la
  macro (carcasa, puerta, placa de montaje, placa de entrada de cables, bisagras y
  cierre) se convierten en su modelo 3D, puesto en vertical con el frente hacia +z; una
  macro sin cuerpos lo deja al modelo STEP, sin sus zonas restringidas de recorte y de
  colocación (Parts Manager y el editor; `parts_import` solo adjunta el archivo STEP).
  El frente de la placa de montaje (o, si no, la mayor superficie orientada al frente en
  la mitad trasera de la carcasa) da los datos de artículo
  `Mounting origin: 25/12.5/20` y `Mounting size: 550 x 575`, el lado de los bloques de
  bisagra junto a la puerta
  `Door hinge: right`, de modo
  que un armario del artículo recibe esa placa (véase
  [diseño del armario](panel-layout.md)).
  Las zonas restringidas de la macro se convierten en las *Zonas restringidas* del
  artículo (datos de montaje, `placing plate 0/0 550 x 20; cutout left 10/20 30 x 40`:
  tipo, cara, lugar y tamaño en las coordenadas de la cara), cada una en la cara en cuyo
  plano se encuentra; las del marco que rodea la puerta se omiten. El diseño del armario
  las dibuja y las comprueba (véase
  [diseño del armario](panel-layout.md#zonas-restringidas)). La macro, el proyecto de
  EPLAN (`.zw1`), el archivo STEP y los documentos PDF se guardan como adjuntos.
- **Archivos ZIP** como los ofrecen los fabricantes para descargar: sin lista de
  materiales, un archivo se lee según los ficheros que contiene. Todos sus ficheros EDZ, XML
  de artículos de EPLAN (con las macros, imágenes y hojas de datos que lo acompañan),
  BMEcat, CSV y JSON se importan de una vez, sus artículos se combinan con los conocidos
  como se indica abajo; de un artículo que está en varios ficheros se toma el primero, en
  este orden. Un archivo que solo tiene macros de EPLAN no es un artículo: el mensaje las
  nombra. Puede tener 10.000 ficheros y ocupar 1 GB descomprimido, incluidos los ficheros
  EDZ; los archivos ZIP que contiene solo se abren en los paquetes CAD.
- **Gemelos administrativos (AAS)** (`.aasx`, IEC 63278; metamodelos 2.0 y 3.0, XML y
  JSON): la placa de características da el fabricante, la referencia, el tipo y la
  designación, cada valor restante pasa a ser una línea de los datos técnicos
  (`Input/Voltage: 18 … 30`) y las piezas nombradas, accesorios. Los documentos, dibujos
  y modelos del paquete se guardan como adjuntos, las direcciones web como enlaces; un
  dibujo DXF da la vista frontal y el único modelo STEP, el modelo 3D.
- **Paquetes DXF del EPLAN Data Portal** (ZIP con `commercialdata.csv` y las macros como
  dibujos): los datos comerciales dan los artículos; un dibujo multifilar se convierte,
  por cada caja negra, en un símbolo con sus puntos de conexión, y en la plantilla de
  funciones del artículo; los dibujos unifilares y de vista general se convierten en
  símbolos sin puntos de conexión en la lista de redes, el diseño del armario en la
  vista frontal y las medidas.
- **Paquetes de WSCAD Universe** (`.wspak`, también varios en un archivo ZIP): el
  artículo con sus datos y puntos de conexión, y su símbolo, que se puede colocar en
  cualquier proyecto. Lo que un paquete contiene sin equivalente en el artículo se
  notifica.
- **Paquetes CAD** (ZIP de fabricantes y portales CAD con `<número>_front.dxf`,
  `<número>_left.dxf`, …, un modelo STEP o un archivo EDZ, también en archivos ZIP
  propios): las vistas dan las medidas y la vista frontal, las de un armario con
  `CAD_MPL_…_front.dxf` también `Mounting size`. Una medida distinta de la que indica el
  dibujo queda abierta. Lo que un paquete deja sin aclarar se notifica, no se adivina.
- **Un artículo ya conocido:** un archivo EDZ, un XML de artículos de EPLAN o un
  paquete de envolvente cuyo artículo ya está en la base de artículos, en el servidor
  de artículos o en un catálogo incluido en OpenECraft se combina con ese artículo en
  lugar de reemplazarlo (el editor, Parts Manager y `parts_import`). El artículo
  conocido es el del mismo número, si no el de la misma referencia de pedido del mismo
  fabricante (o el único artículo con esa referencia; una variante solo se reconoce por su número); conserva su número, y los
  archivos y referencias de la importación lo siguen. Los valores de la importación
  ganan; lo que le falta se mantiene, como los datos de artículo `Fields`, `Rows` y
  `Module spaces` de los armarios y campos de Striebel & John. El grupo y el subgrupo
  se mantienen, los datos técnicos se combinan línea por línea (el `Clave: valor` de la
  importación para la misma clave), los accesorios se unen. Los archivos CSV, JSON y
  BMEcat siguen reemplazando los artículos de sus números. Parts Manager y
  `parts_import` suben un archivo grande en varias solicitudes; un archivo que contiene
  más grande de lo que acepta el servidor de artículos (32 MB, como algunas macros 3D
  de ABB) no se guarda y se nombra, el artículo conserva el modelo leído de él.

### Clases y esquemas de importación

Un artículo tiene una **clase** de un sistema de clasificación (código, nombre y sistema; *General* en el editor de artículos, las
propiedades `part.class` y `part.class_name`, columnas CSV `Class system`, `Class` y `Class name`). Un catálogo BMEcat da a cada
producto su clase. El programa no trae clases, porque los datos de esos sistemas tienen licencia: el diálogo *Clase de los artículos*
(*Elegir clase…* en el editor de artículos y en el diálogo *Importación de artículos*) muestra el árbol del último catálogo BMEcat que
tenía un sistema de clasificación, o el de un archivo que abra allí:

- un catálogo BMEcat con un sistema de clasificación,
- una lista CSV con encabezado: las columnas `code` y `name`, y `parent` (el código de la clase superior) o `level` (1 arriba del todo); `system` nombra el sistema.

Se rechaza un archivo con más de 200 000 clases o 32 niveles, con un código repetido o con una clase por encima de sí misma. El árbol
se mantiene hasta que se cierra el programa; el artículo conserva su clase.

Un **esquema de importación de artículos** dice cómo se leen los catálogos de un proveedor. Es un elemento de biblioteca del proyecto,
se edita en el panel *Esquemas* en *Esquemas de importación de artículos* y puede venir de un estándar:

- *Proveedores*: un catálogo cuyo proveedor coincide con uno de los nombres (`*` y `?`) toma el esquema por sí solo, así que el siguiente se lee como el anterior. Un esquema sin proveedores vale para todos los demás catálogos.
- *Sistema de clasificación* y *Clase*: el sistema del que se toma la clase, y la clase de los productos que no tienen ninguna.
- *Prefijo* y *Número de artículo*: la primera parte de los números de artículo y su patrón con `{prefix}`, `{type}`, `{order}` y `{class}`.
- *Características de un producto*: una característica por su código o descripción, la propiedad a la que va (`part.width`, `part.voltage`) o la línea de los datos técnicos, y el texto con `{value}`, `{unit}` y `{feature}`. Un valor que no encaja en la propiedad va a los datos técnicos; las características sin fila se leen como sin esquema.
- *Grupos de productos de las clases*: el grupo y el subgrupo de productos de una clase y de las que están debajo, también al elegir una clase en el diálogo.

Comandos: `list_parts_import_schemes`, `set_parts_import_scheme`, `import_catalog_parts` (con `class`, `classes`, `parts` y
`dry_run`), `list_part_classes`, `set_part_class`; en la línea de comandos `parts_import` con `scheme`. Los catálogos dentro de archivos
ZIP y los importados en Parts Manager o en la página del servidor de artículos se leen sin esquema.

### Colocar un símbolo de EPLAN

Abra **Importar artículos** y seleccione el EDZ o el XML de artículo del proveedor; un diálogo indica el resultado: para cada artículo, lo que ha recibido (plantillas de función, puntos de conexión, patrón de taladrado, imagen, vista frontal 2D, modelo 3D, las representaciones de su macro EPLAN) y lo que no se pudo leer (de una conexión de la macro que falta en sus símbolos: el dispositivo, las designaciones, el símbolo de biblioteca y el motivo), y **Mostrar en la gestión de artículos** abre el artículo allí. Si la importación falla, el diálogo indica el motivo; **Informar de un error…** abre entonces el informe de error, rellenado con lo que la importación sabe del archivo (también cuando la importación ha dejado algo fuera). En el escritorio, el XML de artículo puede cargar un EMA asociado del mismo directorio. En **Centro de inserción › Dispositivos**, busque el artículo, selecciónelo y después seleccione la variante antes de colocarlo. Cada fila tiene una vista previa y lista las propiedades o las referencias de biblioteca sin resolver. Un EMA suelto también se puede abrir con **Importar biblioteca de símbolos**. Las ventanas de varios dispositivos etiquetadas explícitamente se pueden colocar como macros nativas.

El decodificador lee macros de ventana PXF, bloques de dibujo incrustados, transformaciones afines, gráficos vectoriales básicos, texto, imágenes incrustadas (hasta 1 MB cada una) y campos de propiedades seleccionados. Sus asignaciones SPECIAL integradas cubren los contactos de PLC y de dispositivo 13, 17 y 20, las formas de contacto de conector y de bus 34, 35 y 37, la forma 22 de dos lados con una designación común y la forma de vista general 40; el punto de conexión de dispositivo de dos lados 393 recibe dos conexiones como la forma 22. Estas formas usan los dibujos de contactos de la vista general de símbolos IEC de EPLAN de 2007, págs. 1–2. Los puntos de conexión de dispositivo 391 y 392 de macros más recientes (Festo, EPLAN 2025), que esa vista general no incluye, son conexiones simples dibujadas como la forma 17. Un punto de conexión de PLC o de dispositivo de la biblioteca de símbolos IEC con una sola conexión (los puntos L+, M y SH de las macros ET 200SP de Siemens) es una conexión en su punto de inserción, y una función sin ningún punto de conexión (la función principal de una caja de PLC, SPECIAL 14) no tiene nada que conectar, ni tampoco una caja negra cuyos puntos de conexión quedan abiertos (`n`, los sensores de las válvulas de Festo), que solo dibuja su marco. Un contacto de conector de dos lados de esa biblioteca (los zócalos y clavijas de los servoaccionamientos de Festo, designados `2:1` por fuera y `2:1i` por dentro) recibe una conexión para su lado exterior en el punto de inserción; su lado interior, que la macro no cablea, no recibe ninguna. Una caja de PLC dibujada con sus puntos de canal se convierte en un módulo de PLC completo: cada punto con un tipo de datos y una dirección es un canal de la tarjeta, numerado por dirección y señal en el orden de su designación de canal, de modo que el módulo aparece en el navegador de PLC. Los puntos de conexión físicos XYZ siguen perteneciendo al modelo del armario.

Los símbolos de conexión de una macro de ventana se convierten en objetos nativos: los nodos en T (SPECIAL 64, 66, 67 y 72), los ángulos (70) y las derivaciones dobles (69) se convierten en uniones en T, esquinas y cruces, los puntos de interrupción (8) en el símbolo de punto de interrupción con su nombre, girado hacia el punto de conexión alineado con él, los puntos de definición de conexión sin gráfica (45) en puntos de definición de conexión, y los recuadros de estructura (2) en recuadros de estructura con su rectángulo y sus aspectos. Los brazos de un símbolo de conexión son las direcciones de los puntos de conexión de su definición `user:eplan-lib:SPECIAL:NUMBER:VARIANT` (de una exportación de proyecto), giradas con la colocación; su orden da la fuente y los dos destinos de una unión en T. Un ángulo sin esa definición se conecta como lo dibujan las macros de Festo (variantes A a D: derecha y abajo, derecha y arriba, arriba e izquierda, izquierda y abajo); cualquier otro símbolo de conexión sin ella sigue siendo una colocación sin resolver. Una macro con tales objetos es una macro de ventana, también con un solo dispositivo, y al insertarla se trazan las conexiones automáticas entre sus objetos, de modo que aparecen sus cables; pertenecen a su caja de macro, de modo que actualizar la caja los vuelve a trazar y guardarla en la biblioteca los conserva. Con *Autoconexión*, el editor también conecta los puntos de conexión aún libres con el resto de la página.

El importador lee las referencias locales de ranura de pin y las referencias entrecomilladas de transferencia de potencial de conector/designación. Las referencias recíprocas e inequívocas entre contactos estáticos asignados del mismo dispositivo crean puentes nativos. Las reglas unidireccionales, los destinos que faltan, las identidades de dispositivo inciertas y el comportamiento de dispositivo no compatible quedan como diagnósticos. El importador mantiene las interrupciones de autoconexión, los metadatos de cable/pantalla y los puntos de definición de conexión separados de los segmentos de hilo. El XML de origen no contiene necesariamente una lista de hilos tendidos de origen a destino. [Lógica de puntos de conexión de EPLAN](https://www.eplan.help/en-us/Infoportal/Content/Plattform/2022/Content/htm/xfctdefbrowsergui_d_anschlusslogik.htm)

Despliegue **Colocaciones sin resolver** en una variante de artículo para ver el maestro, el objeto de origen y las designaciones de conector y de borne. Para un archivo o una carpeta de proveedor entera, `cargo run -p openecraft-edz --example inspect -- PATH --references` emite líneas JSON con los pines nativos, las referencias pendientes, los controles de conexión y el estado de transferencia por representación. Las coordenadas de las colocaciones sin resolver son puntos de inserción. Una definición nativa verificada con la clave `user:eplan-lib:LIBRARY:NUMBER:VARIANT` proporciona anclajes de pin explícitos. Una colocación unifilar con una designación por polo en cada punto de la definición (`1;2;3;4;5;6` para tres polos en dos puntos) recibe un pin por polo en cada punto, en el orden de sus designaciones: `1` en el primer punto, `2` en el segundo, `3` de nuevo en el primero; las designaciones de un mismo punto se escriben como `1/3/5`. Un símbolo así es la representación unifilar de su dispositivo: una conexión unifilar entre dos de estos puntos representa un conductor por polo, de la primera designación de un punto a la primera del otro (`2`–`1`, `4`–`3`, `6`–`5`), y la comprobación **Unifilar / multifilar** señala un conductor que el esquema no conecta. El material gráfico PDF no registrado se puede conservar bajo `user:pdf-review:LIBRARY:NUMBER` para comparar y no participa en la asignación.

Las variantes parciales se pueden inspeccionar y colocar. Se notifican los símbolos maestros que faltan, las propiedades no compatibles, los estados de marcador de posición y otros objetos no tratados. Los ajustes de capa incrustados, los grosores de pluma explícitos y los colores predefinidos se trasladan. Las paletas personalizadas, los patrones de trazos exactos y los rellenos pueden diferir de EPLAN. La reconstrucción automática del cableado de un proyecto EPLAN completo y la conversión de modelos 3D quedan fuera del decodificador 2D. La reimportación actualiza los gráficos no editados con extremos compatibles. Las ediciones locales y las geometrías de pin existentes tienen prioridad sobre una revisión en conflicto. La variante predeterminada y las retiradas de un artículo quedan como se eligieron (*Variantes de símbolo* en el editor de artículos).

Las definiciones `user:eplan-lib:LIBRARY:NUMBER:VARIANT` no tienen que dibujarse a mano: `import_eplan_symbols --path <export.epj>` las lee de una exportación de proyecto (PXF) de EPLAN (reconocida por su contenido, sea cual sea la extensión del archivo), que contiene las bibliotecas de símbolos de los datos maestros del proyecto: los puntos de conexión (con sus direcciones) y la gráfica de cada variante. También lee la exportación de una sola biblioteca de símbolos (`.esl`, *Datos maestros › Símbolos › Exportar* en EPLAN), nombrada por su raíz; una exportación de proyecto guardada sin sus datos maestros enumera las bibliotecas sin sus símbolos. `--symbols` indica los símbolos que se leerán (`IEC_symbol/20/0`, o `IEC_symbol/20` para todas las variantes); sin ello, la herramienta lee los maestros que las macros de sus artículos no pudieron asignar y de los que el proyecto no tiene definición, de modo que las definiciones dibujadas o corregidas a mano se conservan; `--refresh` vuelve a leer también las definiciones del proyecto. Una definición con la misma clave se sustituye, de modo que un símbolo de biblioteca modificado se actualiza, y el resultado lista las claves sustituidas. La misma importación es el comando `import_eplan_symbol_definitions` del plugin de dibujo, que toma el texto de la exportación (`xml`). Solo se analizan los símbolos pedidos, por lo que una exportación grande se lee en segundos. Las macros de ventana y los artículos importados antes conservan sus colocaciones sin resolver: impórtelos de nuevo para asignarlos con las nuevas definiciones.

En el editor, *Importar biblioteca de símbolos…* y un archivo `.esl` soltado muestran los símbolos de la exportación en la vista previa de importación, una fila por símbolo con todas sus variantes. Marque los símbolos que necesita el proyecto (una biblioteca contiene miles) y aplique: se añaden en un solo paso de deshacer. Cuando hay artículos del proyecto que esperan símbolos del archivo, al principio solo están marcados estos. Una definición que el proyecto ya tiene se queda como está, y la vista previa cuenta las que están dibujadas de otra forma en el archivo. `import_into --path <library.esl> --dry_run false` añade todos los símbolos de la exportación en la línea de comandos.

En el escritorio, el editor toma estas definiciones por sí mismo de una carpeta con tales exportaciones de bibliotecas de símbolos: *Ajustes › General › Bibliotecas de símbolos de EPLAN › Elegir carpeta…* (o la misma fila en el diálogo *Importación de artículos*). Una importación de un archivo EDZ, un archivo de artículos o una macro de ventana añade entonces al proyecto, desde esa carpeta, las definiciones que faltan a sus macros. OpenECraft no incluye bibliotecas de símbolos de EPLAN; la carpeta contiene las exportaciones de su propio EPLAN, y `parts_import --master_data <carpeta>` hace lo mismo en la línea de comandos.

## Prefijos de fabricante

Un número de artículo se escribe `<prefix>.<rest>`: el prefijo del fabricante, un punto y
el resto del número (`SIE.3RT2015-1BB41`, `WAGO.221-412`, `PXC.2904600`). El prefijo es
el texto anterior al primer `.`. Un número sin `.` no tiene prefijo, y su archivo está en
la carpeta `_`. El archivo del artículo es `<prefix>/<rest>.json` bajo la carpeta de
artículos (`crates/openecraft-parts/src/part_file.rs`). La carpeta del prefijo se escribe
en mayúsculas y admite como máximo 16 caracteres ASCII, de modo que `sie.x` y `SIE.y`
comparten la carpeta `SIE`. El número se lee del archivo, nunca de su nombre.

Los archivos de EPLAN dan el fabricante y el proveedor de un artículo como código (`SIE`).
La importación escribe el nombre de un código conocido (`Siemens`), tal como lo tienen los
catálogos incluidos; uno desconocido queda como está. La exportación a EPLAN vuelve a
escribir el código. Los artículos guardados con un código por una versión anterior lo
conservan: los filtros, la ordenación y el servidor de artículos tratan el código y el
nombre como un solo fabricante y muestran el nombre, y la búsqueda encuentra un artículo
por ambos. `MANUFACTURERS` y `ALIASES` en `crates/openecraft-parts/src/tidy.rs` guardan los
códigos integrados, los nombres y otras grafías que reconoce una importación (`Moeller` y
`Eaton` son `MOE`).

*Fabricantes* en la gestión de artículos abre la lista de los nombres cortos (`SIE`) y
largos (`Siemens`), que sirve también para el proveedor. Empieza con los códigos
integrados; las entradas se pueden añadir, modificar y eliminar, y *Restaurar las entradas
integradas* descarta estos cambios. Un nombre corto pertenece a una sola entrada, sin
distinguir mayúsculas y minúsculas. La importación de archivos de artículos, la exportación
a EPLAN, los filtros, la búsqueda y los árboles de artículos del editor siguen la lista;
los artículos quedan como están guardados. Un nombre integrado que solo se escribió de otra
forma (`Siemens AG`) sigue abarcando los artículos guardados como `Siemens`. La lista
pertenece a la base de datos de artículos: la carpeta de artículos guarda los cambios en
`manufacturers.json` (`{ "ACME": "Acme Controls", "GE": null }`, `null` para una entrada
eliminada), de modo que los códigos integrados más adelante se añaden a ella. Un servidor
de artículos tiene una lista propia, que *Fabricantes* en Parts Manager muestra y
modifica; *Descargar a la base de datos* toma sus entradas con los artículos. La
importación de proyectos de EPLAN usa la lista de la base de datos de artículos, la línea de
comandos la de `--parts_database` o la del servidor de artículos elegido. Los permisos en un
servidor de artículos siguen los códigos integrados.

Una importación BMEcat construye un número nuevo a partir de la primera palabra
del nombre del fabricante o del proveedor, solo letras y dígitos ASCII, en mayúsculas
(`Phoenix Contact GmbH` da `PHOENIX.2904600`). Un catálogo aportado al repositorio usa el
prefijo reclamado del fabricante.

### Códigos en uso

| Código | Fabricante |
| --- | --- |
| `A-B` | Allen-Bradley |
| `ABB` | ABB |
| `AVE` | AVENTICS |
| `BAL` | Balluff |
| `BEL` | Belden |
| `BEN` | Bender |
| `CDF` | Cardiff Cable |
| `CG` | Carlo Gavazzi |
| `CHT` | Chint |
| `DAN` | Danfoss |
| `DOLD` | E. Dold & Söhne |
| `EKF` | EKF Elektrotechnica |
| `FBK` | Faber Kabel |
| `FES` | Festo |
| `FIN` | Finder |
| `GCC` | General Cable |
| `GE` | General Electric |
| `HELU` | Helukabel |
| `ISK` | Iskra |
| `JAN` | Janitza |
| `JFC` | Jinfeng Cable |
| `KLM` | Klemsan |
| `LAPP` | Lapp Kabel |
| `LOV` | Lovato Electric |
| `LSIS` | LS Industrial Systems |
| `MIT` | Mitsubishi Electric |
| `MOE` | Eaton (Moeller) |
| `MOL` | Molex |
| `NEX` | Nexans |
| `OEZ` | OEZ |
| `OMR` | Omron |
| `P+F` | Pepperl+Fuchs |
| `PILZ` | Pilz |
| `PXC` | Phoenix Contact |
| `RIT` | Rittal |
| `RXT` | Roxtec |
| `SAN` | Sassin |
| `SBA` | SBA-TrafoTech |
| `SCHM` | Schmersal |
| `SCHR` | Schrack Technik |
| `SE` | Schneider Electric |
| `SEW` | SEW-Eurodrive |
| `SICK` | SICK |
| `SIE` | Siemens |
| `SIG` | Sigmatek |
| `SIN` | Sinomags |
| `SKF` | SKF |
| `SMC` | SMC Corporation |
| `SNK` | Schunk |
| `STA` | R. Stahl |
| `TE` | TE Connectivity |
| `VAC` | Vacon |
| `VEGA` | VEGA |
| `VSY` | Vishay ESTA |
| `WAGO` | WAGO |
| `WEI` | Weidmüller |
| `WIE` | Wieland Electric |
| `ZIE` | Ziehl industrie-elektronik |

| Grafía | Código |
| --- | --- |
| Schneider | `SE` |
| Weidmueller | `WEI` |
| Moeller | `MOE` |
| Eaton | `MOE` |
| Pepperl Fuchs | `P+F` |
| Dold | `DOLD` |
| Stahl | `STA` |
| Lapp | `LAPP` |
| Iskra MIS | `ISK` |
| Janitza electronics | `JAN` |

Los catálogos incluidos (`crates/openecraft-parts/catalogs/`) usan estos prefijos en sus
números de artículo: `ABB`, `BECK`, `COSMO`, `DEH`, `GIRA`, `HAG`, `JAN`, `JINKO`,
`JUNG`, `LDV`, `LONGI`, `LOX`, `MDT`, `MEN`, `MER`, `PXC`, `PYL`, `SCH`, `SIE`, `SIG`,
`SJ`, `SPE`, `THEB`, `VIC`, `WAGO`, `WEI`. Los artículos de ejemplo genéricos usan
`GEN`. Un prefijo ya usado allí está tomado, aunque `MANUFACTURERS` no lo liste.
Schneider Electric es `SE` en `MANUFACTURERS`; los números del catálogo incluido usan
`SCH`. El catálogo Signify incluido usa `SIG`; `MANUFACTURERS` lista `SIG` como
Sigmatek. Esos números publicados se quedan como están.

### Elegir un prefijo

Un fabricante que aún no está listado recibe un prefijo en la misma pull request que
añade sus primeros artículos:

1. Elegir un código ASCII corto, inequívoco y en mayúsculas que `tidy.rs`, los
   catálogos incluidos, `GEN` y `_` dejen libre. Un código debe identificar una marca.
2. Un código de fabricante establecido del portal de datos de EPLAN, si existe uno
   (`SIE`, `PXC`, `WAGO`), puede ser una referencia útil para la interoperabilidad. En
   principio, OpenECraft puede traducir entre los códigos de fabricante de los archivos
   `.edz` de EPLAN y sus propios códigos. Los apaños de EPLAN como `A-B_N` quedan sin
   usar.
3. Añadir el código y el nombre del fabricante a `MANUFACTURERS`. Nombrar una marca
   adquirida o una submarca como `<Brand> by <Parent>`, también en una cadena de varios
   niveles (`Allen-Bradley by Rockwell Automation`, `SolaHD by Appleton by Emerson`).
   Añadir otras grafías del mismo fabricante a `ALIASES` cuando los artículos importados
   las lleven, también el nombre de la marca solo (`SolaHD`): de `MANUFACTURERS` solo se
   reconoce el nombre completo.
4. Usar ese prefijo en cada número de artículo nuevo del fabricante (`HAG.HTG911H`).

La carpeta del prefijo admite como máximo 16 caracteres ASCII. Preferir letras y dígitos.
Conservar un guion o un más cuando el código elegido lo tenga (`A-B`, `P+F`).

### Adquisiciones, fusiones y submarcas

Cuando un fabricante adquiere a otro, se conservan los prefijos de los números de
artículo ya publicados. Cambiar `MOE.…` a un prefijo nuevo de Eaton dejaría atrás cada
proyecto y cada archivo EDZ, CSV y JSON que ya nombra el número antiguo.

Nombrar una marca adquirida o una submarca como `<Brand> by <Parent>`, también en una
cadena de varios niveles: `Allen-Bradley by Rockwell Automation`, `Moeller by Eaton`,
`Tripp-Lite by Eaton`, `SolaHD by Appleton by Emerson`, `Red Dot by ABB`,
`Thomas & Betts by ABB`, `Pass & Seymour by Legrand`.

Un código de fabricante debe identificar una marca, de modo que una submarca siga
siendo distinta de su conglomerado matriz. Eaton también vende artículos con su propio
nombre (por ejemplo `ETN.2050A11G25`). Las entradas actuales de `tidy.rs`
(`Allen-Bradley`, `Eaton (Moeller)` y la asignación de `Moeller` y `Eaton` a `MOE`)
son las entradas heredadas de hoy; los códigos nuevos siguen la convención de arriba.

- Las otras grafías del mismo fabricante van en `ALIASES`. Los artículos Moeller ya
  publicados llevan `MOE`, de modo que las grafías heredadas `Moeller` y `Eaton` siguen
  asignándose a `MOE`.
- Una marca que se sigue vendiendo de forma activa con su propio nombre recibe un
  prefijo distinto. Los artículos Merten del catálogo incluido son `MER.…`; los
  artículos Schneider Electric de ese catálogo son `SCH.…`. Lo mismo vale para Red Dot
  by ABB, Thomas & Betts by ABB, Pass & Seymour by Legrand, Tripp-Lite by Eaton y
  SolaHD by Appleton by Emerson.
- Solo los artículos publicados de verdad únicamente con el nombre de la matriz usan el
  prefijo de la matriz.
- Las grafías históricas del nombre adquirido siguen asignándose mediante `ALIASES` al
  código que usan los artículos.

### Códigos legibles

OpenECraft conserva códigos de fabricante legibles como `WAGO`, `SIE` y `PXC` en el
número de artículo. Quien lee una lista de materiales, un archivo CSV o una carpeta de
artículos ve el fabricante de un vistazo, y quien contribuye puede comprobar un prefijo
sin buscar un identificador. Unos GUID opacos abaratarían un cambio posterior de un
código, y harían más difícil de leer cada archivo de artículo. Si un código llega a
cambiar, los forks antiguos y los archivos EDZ, CSV y JSON conservan su prefijo
histórico. Mantener los archivos legibles y simples es el equilibrio adecuado por ahora.
