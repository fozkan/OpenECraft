# Símbolos y bibliotecas

Las bibliotecas de símbolos integradas (IEC, NFPA / JIC, GB, GOST, JIS, CH, técnica de fluidos, P&ID, unifilar) y el editor de símbolos para símbolos propios.

## Biblioteca de símbolos IEC 60617

**Biblioteca de símbolos IEC 60617** (~330 símbolos): bobinas de relé (CA, de
enclavamiento, polarizadas, temporizadores, interruptores horarios, contadores, relés de
sobretensión / subtensión), contactos NA/NC/conmutados (adelantados / retardados, de
paso, con retardo a la conexión / a la desconexión), pulsadores e interruptores de
tirador, de llave, de pedal y selectores con retorno por muelle o con enclavamiento y
diagramas de posiciones, paradas de emergencia con rearme por giro / tirón / llave,
interruptores de leva / de rodillo / de presión / de caudal / de nivel / bimetálicos,
sensores inductivos, capacitivos, magnéticos y fotoeléctricos, fusibles (NH),
interruptores con fusibles y seccionadores con fusibles, seccionadores e
interruptores-seccionadores, interruptores automáticos, diferenciales, guardamotores,
relés de sobrecarga, motores y ventiladores CA / CC / EC, lámparas de señalización,
luminarias (L, N, PE), balizas, sirenas, aparatos de medida indicadores, registradores e
integradores, transformadores de corriente, transformadores monofásicos y trifásicos
(grupos de conexión) y autotransformadores, rectificadores y convertidores, bornes, empalmes y conectores de hilo,
entradas/salidas de PLC, potenciales, puntos de interrupción, y electrónica:
resistencias, condensadores (también polarizados), diodos, diodos Zener y fotodiodos,
LED, transistores NPN / PNP, MOSFET de canal N, tiristor, triac, termistor NTC,
fotorresistencia, optoacoplador y puente rectificador.

## Símbolos de plano de instalación

**Símbolos de plano de instalación** (IEC 60617-11): interruptores unipolares,
conmutadores, interruptores de cruce, dobles y de persiana, regulador de luz, pulsador,
punto de luz, aplique, luminaria empotrada, foco, luminarias fluorescente y de
emergencia, tomas con tierra (simple, doble, triple, con interruptor, protegida contra
salpicaduras, CEE trifásica), caja de derivación, caja de conexión de aparato, tomas de
datos y de antena, elemento calefactor, termostato de ambiente, motor, ventilador,
interfono de puerta, timbre, detector de humo, detector de movimiento, contacto de
ventana o puerta y cuadro de distribución, cada uno con un punto de conexión para el
cable arriba. Las páginas de plano de instalación dibujan un dispositivo con el símbolo de
plano de su artículo (*Símbolo de plano* en los datos de montaje del artículo, comando
`set_plan_symbol`, lista `plan_symbols`) o con el de su tipo.

## Editor de símbolos y bibliotecas

Además de los símbolos IEC hay símbolos NFPA / JIC
(40: bobinas, bobinas de temporizador, contactos, contactos de cierre y de apertura
temporizados, contactos de sobrecarga, contactos principales, pulsadores, parada de
emergencia, selector, interruptores de pedal, de final de carrera, de flotador, de presión,
de temperatura, de caudal y de proximidad como NA y NC, interruptores automáticos,
seccionadores, fusibles, pilotos, bocinas, solenoides, transformadores de mando, motores,
resistencias en zigzag y condensadores con la placa curva), símbolos de técnica de fluidos
(ISO 1219: bombas, compresor, motor hidráulico, cilindros de simple y de doble efecto,
válvulas 3/2, 4/2 y 5/2, válvulas antirretorno, limitadoras, de bola y reguladoras de
caudal, regulador de presión, unidad de mantenimiento, filtro, acumulador, refrigerador,
manómetro, depósito, silenciador), símbolos unifilares / de vista general (referencias
cruzadas al dispositivo, no forman parte de la lista de redes) y cajas negras / cajas de
PLC. Los juegos nacionales para China (GB), Rusia y la CEI (GOST) y Japón (JIS) llevan
las letras de dispositivo de GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) y JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), de modo que los dispositivos colocados se numeran
`-KM1`, `-MCCB1`; se dibujan como los símbolos IEC, que GB/T 4728 y JIS C 0617 adoptan
(las proporciones ESKD de los dibujos GOST no se reproducen). El juego suizo (CH) dibuja
el borne, los bornes PE y N y la borna con cuatro puntos de conexión con un contorno
cuadrado en lugar del círculo; conservan la letra `X` y funcionan como los bornes IEC en
las regletas de bornes, la numeración y los informes. Los símbolos propios se
dibujan en el editor de símbolos (líneas, polilíneas, polígonos, arcos, semicírculos, rectángulos, círculos, textos, campos de
identificador / etiqueta, puntos de conexión en la rejilla de 4 mm, función como función
principal, contacto, borne, punto de PLC), o se copian de un símbolo integrado; se
guardan en el proyecto y se intercambian como archivos de biblioteca.

Un símbolo puede tener **entradas**: parámetros como el número de tomas o USB, cada uno con un
tipo (sí / no, número, texto), un valor predeterminado y los valores que admite. En el editor
de símbolos, los puntos de conexión y los gráficos reciben una condición sobre ellas (`usb`,
`outlets >= 2`): están presentes mientras se cumple, y una vista previa muestra cualquier
combinación. Las propiedades de un símbolo colocado muestran sus entradas como campos (comando
`set_symbol_inputs`). Un cambio conserva el identificador y los hilos; el que quitaría un punto
de conexión con un hilo se rechaza y nombra el hilo. El símbolo de instalación *Toma de
corriente, de 1 a 4 tomas* dibuja así de una a cuatro tomas, con y sin USB e IP44. La
comprobación *Entradas de símbolos* enumera las entradas sin valor.

La lista de normas del proyecto decide cómo se dibujan los símbolos que se entregan
(comando `set_standards`, también solo para los símbolos con `--kind symbol`): con `ch`
delante, cada borne se dibuja cuadrado; con `nfpa`, las bobinas, contactos, pulsadores,
interruptores, interruptores automáticos, fusibles, pilotos, válvulas, resistencias y
condensadores toman sus dibujos NFPA. Los símbolos colocados se quedan como están y sus puntos de conexión no se mueven.
Un símbolo que la lista no dibuja se dibuja como lo dibuja IEC, y la comprobación
*Elementos de normas más abajo en la lista* lo nombra; `pin_library_item --kind symbol`
mantiene un símbolo en otra norma. GB, GOST y JIS dibujan como IEC; sus letras de
dispositivo son los esquemas de códigos de letras GB/T 7159, GOST 2.710 y JIS C 0401. El centro de
inserción ya no ofrece las claves antiguas de los juegos nacionales y de los símbolos NFPA
con gemelo IEC (`gb_coil_km`, `ch_term`, `nfpa_no`): las páginas que los colocan se
dibujan como antes, y `adopt_standard_keys` los reescribe a las claves IEC y pone su
norma delante, siempre que el proyecto use un solo juego y nada se dibuje de otro modo.

Las **convenciones de EE. UU.** están desactivadas en un proyecto nuevo, que es métrico.
*Archivo › Nuevo › Nuevo proyecto desde plantilla* tiene la opción *EE. UU.: pulgadas,
símbolos NFPA y peldaños de escalera* (comando `adopt_us_conventions`): las longitudes,
coordenadas y cotas nuevas se dan en pulgadas (propiedad del proyecto *Unidades de
medida*), el montaje muestra pulgadas, los símbolos NFPA van antes de las demás normas y las páginas sin marco propio
toman el marco *Tabloid escalera (NFPA)* (11 x 17 in). Sus filas son peldaños numerados
según la página, bajando por la escalera izquierda y luego por la derecha: la página 20
tiene los peldaños 2001 a 2030 y 2031 a 2060, y las referencias cruzadas y los números
de dispositivos por posición indican el peldaño. En el editor de marcos, *Peldaños de
escalera* convierte cualquier marco en uno así, con el primer peldaño (0 o 1) y la
opción de que los números empiecen por la página. La banda de columnas y la banda de filas
tienen cada una su tamaño (*Bandas de columnas / filas*; `strip` y `row_strip` de
`set_frame`), de modo que los números de peldaño tienen sitio sin una banda de columnas alta.

**Una escalera en cualquier lugar de una página** se coloca con *Insertar › Texto › Peldaños
de escalera* y no necesita un marco de escalera. Es un texto que figura en cada uno de sus
peldaños, desde el punto en que se hace clic hacia abajo, y se selecciona, mueve, copia y
elimina como un todo. Sus propiedades dan el primer peldaño (un número cualquiera, así que
una segunda escalera puede continuar la primera), el número de peldaños, la distancia entre
ellos y si los números empiezan por la página; `{rung}` en el texto es el número. Las
referencias cruzadas y los números de dispositivos por posición nombran un símbolo por el
peldaño a su izquierda: de las escaleras a su izquierda cuenta la más cercana que tiene un
peldaño a su altura, y cada peldaño llega hasta la mitad de la distancia al siguiente. Al
lado, por encima y por debajo de todas las escaleras el marco da el lugar como antes. Con
escaleras de 10 peldaños separados 20 mm en el borde izquierdo (desde 1) y en el centro
(desde 11) de la página 20, una bobina a la derecha de la escalera central en su tercer
peldaño es `/2013`. Una escalera no es un dispositivo: no tiene identificador ni figura en
ninguna lista de dispositivos. Línea de comandos / MCP: `add_text` y `update_text` con `rungs`
(cuántos; 0 lo convierte en un texto corriente), `rung_distance`, `first_rung` y
`rungs_after_page`.

**Editar símbolo** en el menú contextual de un símbolo colocado o, para el seleccionado,
en *Datos maestros › Símbolos* abre el editor de
símbolos en su definición; un cambio en él vale para cada colocación del símbolo en el
proyecto.
Un símbolo integrado se cambia en una copia: **Copiar el símbolo al proyecto y editarlo** en el menú contextual lo copia en los
símbolos del proyecto, dibuja los símbolos seleccionados con la copia y la abre en el editor de símbolos
(`copy_symbol_to_project`); conservan la definición de función del símbolo integrado, de modo que las comprobaciones, los informes y
la simulación los tratan como antes. Para todas las colocaciones a la vez, el editor de símbolos lista los símbolos integrados
que usan las páginas: **Copiar en el proyecto y editar las N colocaciones** las dibuja todas con una sola copia, en un solo paso
de deshacer (`copy_symbol_for_all`); las colocaciones en páginas liberadas, en páginas que tiene otro usuario y en páginas que retiene una sección de trabajo se quedan como
están; el editor dice antes cuántas retiene una sección.
**Importar… › Dibujo o imagen (DXF, DWG, SVG, PNG, JPEG)…** importa un dibujo (DXF, DWG, SVG) o una imagen (PNG, JPEG): un diálogo pregunta por su
tamaño (escala, ancho o alto; las proporciones se conservan) y si se convierte en un símbolo nuevo, con el nombre del
archivo, o se añade al abierto. Una imagen se convierte en una imagen, de 40 mm de ancho si no se cambia, un dibujo
en sus líneas, formas y textos con el tamaño del archivo (un dibujo SVG según `width`, `height` y `viewBox`,
sin unidad en píxeles de 1/96 de pulgada); la esquina superior
izquierda es el punto de inserción, y los puntos de conexión se colocan después encima.
El comando `create_symbol_from_image` hace lo mismo (salvo para DWG) con un tamaño propio y puntos de
conexión con nombre (`pins` como `VIN:0,8;GND:40,8`, en mm desde la esquina superior
izquierda, y hacia abajo, en la rejilla de 4 mm, cada uno con un nombre y un punto
propios); su respuesta indica lo que aún le falta al símbolo. Las formas de un
dibujo conservan sus colores, anchos y tipos de línea. Un archivo de imagen puede ocupar hasta 4 MiB.
**DXF:** *Exportar… › El símbolo seleccionado como dibujo DXF* escribe el símbolo entero
para otros programas CAD: líneas, contornos, círculos, rellenos y textos con sus colores y anchos
de línea, un texto dinámico y cada fila de un bloque de atributos como un texto del tipo `<LABEL>`,
los puntos de conexión como bloques `OEC_PIN` con campos y los puentes como líneas de la capa
`OEC_BRIDGE`; lo que ningún objeto de un dibujo contiene, como las condiciones, se guarda en campos
ocultos. En un símbolo con imágenes PNG o JPEG, un diálogo pregunta si se escriben como archivos
junto al dibujo o si el dibujo es un solo archivo con marcadores de posición. El diálogo ofrece
también los **puntos de la cuadrícula** alrededor del símbolo, para alinear puntos de conexión en el
programa CAD: están en la capa bloqueada `OEC_GRID` y nunca se vuelven a leer.
*Importar…* vuelve a leer un dibujo así, también tras cambiarlo en un programa CAD, y el
dibujo de cualquier otro programa como gráfico de un símbolo nuevo; si el símbolo abierto
tiene objetos, el editor pregunta si se añade a él. Un dibujo puede tener hasta 20 MB y
50.000 objetos.
**SVG:** *Exportar… › El símbolo seleccionado como dibujo SVG* escribe el símbolo para programas de dibujo
y páginas web, con sus imágenes en el archivo. *Importar… › Dibujo o imagen (DXF, DWG, SVG, PNG, JPEG)…* vuelve a leer ese dibujo como símbolo
entero, con sus puntos de conexión y ajustes, también si otro programa lo ha cambiado. Los textos junto a un punto de
conexión son su designación y sus campos; al cambiarlos cambia el punto de conexión: `DESIGNATION_SIDE` (`auto`,
`left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` o algunos de `up right down left`), `INTERNAL` (`yes`,
`no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`,
`measuring`, `passage`) y `WHEN` (su condición). Un grupo copiado es un punto de conexión nuevo.
Inkscape muestra las capas *Graphics*, *Bridges* y *Connection points*; una línea en *Bridges* de un punto de conexión
a otro es un puente. Con *Puntos de la cuadrícula* la exportación añade la cuadrícula en una capa bloqueada, que no se importa.
De otros dibujos, los degradados llegan
como contornos; la transparencia, los filtros y las máscaras no se leen.
Un elemento seleccionado muestra **tiradores** como las formas de una página: las
esquinas y los puntos medios de los bordes de los rectángulos, las esquinas de las
imágenes (se conserva la relación de aspecto), los extremos y vértices de líneas y
polilíneas, los extremos y el centro de un arco, cuatro puntos de un círculo para su radio. Su **tirador de giro** redondo lo
gira en pasos de 15° (1° manteniendo Alt): los gráficos y las imágenes alrededor de su
centro, los textos, campos y bloques de atributos alrededor de su posición. El ancho y el
alto de rectángulos e imágenes y la longitud de las líneas se escriben en sus
propiedades.
Un rectángulo, un polígono o un círculo tiene un **trazo** y un **relleno**, cada uno con su color; el
trazo tiene un ancho de línea, puede ser discontinuo y, en una forma rellena, omitirse. Mientras hay una
herramienta de dibujo elegida, las propiedades son las de lo que dibuja a continuación; con varios
elementos seleccionados muestran lo que todos tienen, y un cambio se aplica a todos.
El menú contextual de la selección cambia su lugar en el orden de dibujo (**Orden**) y la alinea
(**Alinear**, **Distribuir**); mientras no hay nada seleccionado, el panel muestra las propiedades del propio símbolo.
Una **imagen del artículo** (herramienta *Imagen del artículo*, dos esquinas de su área)
reserva el sitio de la foto de producto de un artículo del equipo, como un campo el de un
texto: la imagen de su artículo principal, del artículo en una posición de su lista de
artículos o del artículo de la función. La imagen llena tanto del área como permite su
relación de aspecto, centrada y derecha, de modo que un solo símbolo muestra cualquier
artículo en una página de vista general, de red o de bus; un artículo sin imagen muestra
la imagen de sustitución elegida, o nada. Se dibuja en la página y en las exportaciones
PDF y SVG (una exportación DXF contiene su marco) y sigue al instante una nueva imagen
del artículo.
Un símbolo colocado de la biblioteca (uno propio o un símbolo de EPLAN importado) se
puede dibujar más grande o más pequeño: **Escala** en sus propiedades (o `update_symbol`
con `scale`, de 0,1 a 10) escala sus gráficos y sus puntos de conexión, mientras que sus
textos conservan su tamaño, para que los símbolos importados encajen en el dibujo; los
hilos de sus puntos de conexión siguen.
Un símbolo colocado se puede **sustituir** por otro símbolo de la biblioteca:
**Reemplazar símbolo…** en el menú contextual de los símbolos seleccionados, o el botón
junto al nombre en sus propiedades, abre un selector con una vista previa de cada símbolo
que encaja, primero los de la misma categoría y, salvo que se desactive, los que tienen
tantos puntos de conexión y son de la misma categoría de función (contactos para un
contacto); los símbolos con más puntos de conexión y los retirados no se ofrecen; una búsqueda con `*` y `?` lo acota, un doble clic o Intro
reemplaza, todos los símbolos seleccionados en un solo paso de deshacer
(`update_symbol` con `symbol`, `list_symbol_replacements` enumera los símbolos que
encajan). Su identificador del equipo, su designación (dirección de PLC, número de borne), su texto
de función, las designaciones de sus puntos de conexión, las propiedades colocadas y los
artículos se mantienen, y los hilos de sus puntos de conexión siguen a los del nuevo
símbolo en su orden. Un símbolo de la biblioteca toma la escala del anterior, salvo que
su clave indique otra (`user:x@0.5`). Los puntos de conexión que el nuevo símbolo no
tiene dejan sus hilos abiertos; una definición de función que no encaja con el nuevo
símbolo se elimina. Los potenciales, puntos de interrupción, nodos de conexión y
gráficos solo se intercambian con símbolos de su propio tipo, ya que su designación
nombra la red; las cajas de dispositivo y los símbolos cuyo propio símbolo de biblioteca
falta no se intercambian.
Un símbolo que ya no se debe usar se **retira**: **Retirado: ya no se ofrece para nuevas colocaciones** en sus propiedades
en el editor de símbolos (comando `retire_symbol_definition`, con `retired` en false para volver a ofrecerlo). El centro de
inserción, sus favoritos y Reemplazar símbolo lo omiten, también cuando se busca su nombre exacto; el editor de símbolos lo
sigue mostrando. Las páginas que lo contienen quedan como están y se copian y pegan; un comando que nombra su clave lo
coloca, igual que los artículos y macros que lo usan. `list_symbols` lo nombra solo al buscar su clave o nombre exacto, con
`retired`. Un símbolo retirado en la biblioteca maestra queda retirado en el proyecto con la siguiente sincronización; una
copia de él (*Duplicar*) no.
**Eliminar** en el editor de símbolos quita un símbolo que no está colocado (comando `delete_symbol_definition`). Si hay
artículos del proyecto que lo nombran, en una función, como símbolo propio o en planos de instalación, el editor los lista
antes y pregunta; el comando los lista en su respuesta (`parts`). Los artículos conservan la clave y lo sustituye el símbolo
integrado del tipo. Un nombre nuevo (`rename_symbol_definition`) no cambia nada en los artículos, que nombran el símbolo por
su clave.
**Reemplazar los N símbolos de este tipo** en ese selector reemplaza todas las
colocaciones de ese tipo de símbolo en el proyecto (se ignora el factor de escala),
cada una conserva su escala, en un solo paso de deshacer (`replace_symbol_for_all`); las colocaciones en páginas
liberadas, en páginas bloqueadas por otros usuarios y en páginas que retiene una sección de trabajo permanecen como estaban; el
selector dice antes cuántas retiene una sección.
Sin seleccionar nada en las páginas, el panel **Reemplazar símbolos en bloque** (cinta
**Datos maestros**, grupo **Símbolos**, o **Ver › Paneles**) enumera cada símbolo colocado
en el proyecto con el número de sus colocaciones (`list_symbol_types`). Al elegir uno se
enumeran sus colocaciones por página con sus identificaciones y textos de función, todas
marcadas: **Ninguno**, **Todos**, **Solo la página actual** y la casilla de una página lo
cambian, **Mostrar** lleva a una colocación. Los símbolos que se ajustan a todas se ofrecen
como en el selector, y **Reemplazar N símbolos** dibuja las colocaciones marcadas con el
elegido en un solo paso de deshacer; las colocaciones en páginas liberadas y generadas y en
páginas bloqueadas por otros usuarios se cuentan y permanecen como estaban.
**Colocar en otra representación** (menú contextual de un símbolo seleccionado de un
equipo, o la cinta junto a **Reemplazar símbolo…**) dibuja su función una vez más: el
siguiente clic en una página coloca el símbolo unifilar de uno multifilar (o al revés), en
una página de vista general el propio símbolo de la función. El nuevo símbolo muestra los
datos de la función (`place_function`); un rechazo (un tipo ya dibujado, una página que no
lo admite) se muestra.
El valor de una fila de un bloque de atributos puede calcularse: una **propiedad de
bloque** del proyecto tiene un formato. **Formato…** (en la fila del bloque de atributos,
en la **Base de propiedades** o en la cinta) lo edita como texto o, en la pestaña
**Elementos**, como lista de sus partes y variables: cada fila tiene su campo, un selector
de propiedad para una propiedad y botones para moverla o eliminarla; **Añadir propiedad**
añade una propiedad como parte nueva, y **Añadir** ofrece textos, funciones,
condiciones, un **Texto separador** (en un join) y variables. Los errores y los pasos
estimados se muestran con cada cambio; un guardado es un solo paso de deshacer.

Un formato también puede definir una **lista**, por ejemplo los puntos de E/S de una tarjeta o los puntos de conexión de
un aparato: empieza por `each point in connection_points`, y cada línea siguiente es una parte de una entrada
(`name: point.name`). Cada entrada tiene entonces sus propios textos (`user.points[2].name`). La cuadrícula de propiedades
muestra la lista en una línea que se abre a sus entradas, y **Colocar todo** en **Colocación de propiedades** pone todos
los textos en filas junto al símbolo. La pestaña **Galería** de la **Base de propiedades** tiene formatos prediseñados,
como una tabla de E/S de PLC, una lista de E/S de PLC o el cableado de un aparato, con una vista previa; uno forma parte
del proyecto solo después de **Añadir al proyecto**.

La pestaña **Definiciones de propiedades** cuenta dónde se usa cada propiedad de usuario y filtra la lista por usadas,
sin usar u obsoletas. **Buscar dónde se usa** lista los objetos con un valor y los formatos, elementos de biblioteca,
ajustes y revisiones que nombran la propiedad; **Mostrar** va a un objeto en su página. **Eliminar los no usados**
elimina exactamente las propiedades que nada usa, en un solo paso de deshacer; una en uso no se puede eliminar. Una
propiedad marcada como **Obsoleta** conserva y muestra sus valores, pero ya no se ofrece para un uso nuevo.

El texto de función contiene solo lo que se ha escrito. **Texto de función automático** muestra ese texto y, donde no se ha
escrito ninguno, lo que da un formato; sin formato es el texto de función de ruta de la columna. **Formato del texto de
función automático** se fija para el proyecto, en una definición de función o para una sola función. Con
`connection_points.signal_target` sigue la señal a través de bornes, conectores y puntos de interrupción, también a otras
páginas, hasta el primer aparato que la interrumpe: una entrada de PLC muestra entonces el texto de su sensor.
`enter_automatic_function_texts` introduce los textos donde no hay ninguno, para que se mantengan cuando cambia el
circuito.

El editor de símbolos muestra también las entradas de una lista: elija una para una fila de un bloque de atributos, y
**Repetir** copia los textos, marcos y líneas seleccionados para las entradas siguientes, como más abajo para los puntos
de E/S. **Posición como referencia cruzada** es la ubicación de una función tan corta como una referencia cruzada en la
página que la muestra (`/4.2`).

El símbolo de una tarjeta de PLC o su vista general puede mostrar los puntos de E/S del dispositivo: **Dirección del
punto de E/S [n]**, **Descripción del punto de E/S [n]** y **Ubicación del punto de E/S [n]** son la dirección, el
texto de función y la referencia cruzada del punto n, ordenados por dirección. Siguen a los puntos, donde se cambian
los valores; un número para el que la tarjeta no tiene punto no muestra nada. Un símbolo con todos los canales de una
tarjeta muestra en su lugar la dirección y el comentario de su canal n, sin ubicación. La ubicación es un enlace al
punto: Ctrl + clic en el editor, un clic en el PDF. **Añadir los textos de un punto de E/S** (menú contextual del
editor de símbolos) coloca los tres textos del punto siguiente. Con ellos seleccionados, **Repetir** en **Puntos de
E/S** copia la selección, también marcos y líneas, para el número de puntos y a la distancia indicados.

## Contribuir un símbolo

Los símbolos incluidos son archivos de biblioteca del código fuente, un archivo JSON por símbolo en la carpeta de su
norma: `crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` o `general`). En ejecución solo se leen;
un proyecto cambia una copia de ellos. Un nuevo símbolo incluido es uno de esos archivos, su número de artículo y las
traducciones de su nombre; no necesita ningún cambio en el código Rust:

1. Dibujar el símbolo en el editor de símbolos de un proyecto y comprobarlo allí (puntos de conexión en la rejilla,
   función, letra de identificación).
2. **Exportar como símbolo incluido…** bajo sus propiedades: elegir la norma, la clave (por defecto: la clave sin
   `user:`), la categoría del centro de inserción y, para un dispositivo, la plantilla de función (por defecto: la del
   símbolo integrado que copia), y luego **Exportar…**. El archivo es el que una carpeta de proyecto escribe para el
   símbolo con esa clave, sin su biblioteca ni su clave de orden.
3. Poner el archivo en la carpeta de su norma. El archivo de orden `symbol.order.json` de al lado puede quedar como
   está: un símbolo que no nombra va después de los nombrados.
4. `cargo run -p openecraft-model --example number_items` da al símbolo su número de artículo fijo, una línea añadida
   a `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Añadir el nombre del símbolo con su traducción alemana, francesa y española a un archivo de catálogo
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) y ejecutar `cargo run -p openecraft-i18n --example tidy`.
6. Abrir una pull request con estos cambios; `cargo test` comprueba el archivo (canónico, nombrado por su clave, en la
   carpeta de su norma), su número y su nombre.

La línea de comandos hace lo mismo:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Una clave que un símbolo incluido tiene en otras normas da otro dibujo de él en la norma elegida, como lo son los
bornes suizos cuadrados de `ch`: conserva los puntos de conexión de la clave (las mismas designaciones en los mismos
lugares), su plantilla de función y su clase, para que un proyecto que cambia de norma conserve sus conexiones, y
conserva el número de artículo de la clave. Se rechazan una clave que la norma elegida ya dibuja, en `general` una
clave que dibuja otra norma (General contiene los símbolos que ninguna otra norma dibuja), una clave antigua de un
conjunto nacional o de NFPA, un símbolo con problemas que muestra el editor, la categoría *Símbolos de usuario* y un
símbolo de dispositivo sin plantilla de función.

Los archivos son la única fuente de los símbolos incluidos: un símbolo incluido se cambia en su archivo, y desde allí
se comprueba su nombre con el catálogo y las fuentes. Las claves antiguas de los conjuntos nacionales y de NFPA
(`gb_coil_km`, `ch_term`, `nfpa_no`) figuran en `symbol.aliases.json`, junto a la carpeta de la norma cuyo dibujo
nombran.
