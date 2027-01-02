# Hilos, cables, potenciales y numeración

Cómo reciben las conexiones su cable, su color, su sección y su número, y cómo se numeran los dispositivos, las páginas y los hilos.

## Definiciones de potencial

**Definiciones de potencial** (*Conexiones › Potenciales…*): tipo (L, N, PE, CC +/−,
señal), tensión, color de hilo (códigos IEC 60757) y sección por potencial; los ajustes
predefinidos IEC 60204-1 (maquinaria, proyectos nuevos) e IEC 60445 (colores de fase).
Los hilos sin color / sección propios los toman de un hilo dibujado unido a ellos (o
continuado por un punto de interrupción), y si no del potencial de su conexión (también
detrás de bornes), y si no del valor predeterminado del proyecto para conexiones sin
potencial definido; los conductores de cable conservan los valores del cable.
Una conexión sin potencial propio toma el anterior a los polos de un aparato (nunca un conductor de protección) cuya
definición de función lo transmite (*El potencial continúa a través de los polos*: por
defecto interruptores automáticos, fusibles, interruptores diferenciales, guardamotores,
relés de sobrecarga, interruptores principales y contactos principales, un contador por
los pares que atraviesa la corriente), de modo que el hilo después de un interruptor
automático sigue siendo L1; los valores puestos a mano allí son los de la derivación y
no se notifican como diferencias.
Un punto de interrupción situado detrás con nombre propio (`3L1`) no termina el potencial,
salvo que ese nombre sea un potencial del proyecto.
La definición de función dice qué puntos de conexión forman un polo (*Corriente pasante*): las
integradas emparejan `1:2 3:4 5:6 7:8 N:N'`, `L1:T1`, `1/L1:2/T1` y similares de su símbolo,
sean cuales sean las designaciones del símbolo colocado; una definición del proyecto para un
símbolo con otros nombres declara sus propios pares. La verificación notifica un aparato de
protección cuya definición no tiene ningún par que corresponda.
Las propiedades del hilo muestran el valor automático y de dónde viene; lo usan las listas
de hilos, el cableado del armario, el llenado de canaletas, las punteras, los mazos y
el marcado. La comprobación notifica GNYE fuera de los conductores de protección y PE
en otros colores, valores manuales que difieren de la definición y potenciales sin
definición. *Ver › Colores de los hilos* (se guarda con el proyecto) dibuja los hilos en
su color en el esquema y en la exportación PDF / SVG; los hilos bicolores como GNYE se
dibujan discontinuos en su segundo color.
Los conductores de los cables se dibujan en el color del conductor. *Color de los conductores de los cables* en *Conexiones ›
Cruces de cables…* (`set_wire_colors --cores potential`) los dibuja en el color de su potencial; un color puesto en el
propio hilo prevalece, y los informes mantienen el color del conductor.
Los *códigos de color del proyecto* (en la misma ventana, o `set_wire_color_code`)
completan los de IEC 60757, cada uno con su nombre y el color con el que se dibuja, por
ejemplo `LBU` azul claro para el neutro y `DBU` azul oscuro para los circuitos de mando
DC; se aceptan allí donde se indica un color de hilo (hilos, potenciales, valor por
defecto, dos colores como `WH/LBU`) y las listas de hilos, las etiquetas de hilos y el
marcado los muestran tal como están escritos. Un código que usan hilos o potenciales no
se puede eliminar. Los formatos de informe leen el nombre del color como `connection.color_name` (`list_connections` también lo da): los de
IEC 60757 los traduce el programa, los del proyecto su diccionario.

En un proyecto nuevo los valores por defecto del proyecto pasan a través de los potenciales: una conexión de un potencial definido toma
del proyecto cada valor (color, sección, tipo de conductor, artículo) que no definen ni su hilo, ni su clase, ni el potencial. Un conductor
de protección no toma ningún color por defecto. Un proyecto anterior sigue mostrando lo mismo hasta que se activa *Transmitir a través de
los potenciales* en el panel Potenciales, que indica antes cuántas conexiones reciben otros valores; el comando `set_wire_defaults` admite
`through_potentials`, y `dry_run` solo cuenta.

Un potencial y un punto de definición de conexión pueden nombrar una **capa** (*Capa* en el panel Potenciales y en las propiedades del
punto, `line_layer` de `set_potential` y de los comandos de los puntos de definición): las conexiones se dibujan con el tipo y el grosor de
línea de la capa, y con su color donde no muestran un color de hilo, en pantalla, al imprimir y en las exportaciones. El punto va antes que el
potencial. Ocultar la capa, o no imprimirla, no oculta las conexiones.

**Seguimiento** (*Conexiones › Potenciales*) resalta la conexión del hilo seleccionado en todas las páginas y sigue activo al pasar
páginas; el mismo comando lo desactiva. *Seguir la red* sigue los hilos por los puntos de interrupción hasta los
siguientes puntos de conexión de dispositivos y bornes, *Seguir la señal* continúa a través de bornes, conectores y
dispositivos de protección (fusibles, interruptores automáticos) hasta los contactos principales que la conmutan y las cargas, *Seguir el potencial*
también a través de los contactos e interruptores principales. El seguimiento termina donde un hilo tiene un nombre de potencial propio (`1L1` tras un interruptor automático). El comando
`track_connection` (`wire`, `extent` net, signal o potential) lista las páginas, hilos y puntos de conexión alcanzados.

La tarjeta *Lugares en el esquema* del panel Potenciales (*Conexiones › Potenciales*) lista cada potencial con un símbolo,
también sin definición: las referencias cruzadas de sus símbolos de potencial y puntos de interrupción (un clic muestra uno), sus páginas y
*Seguir el potencial*, que lo sigue desde allí. El comando `list_potential_places` (`name` opcional) da lo mismo con los hilos.

**Solo el número de hilo** en las propiedades de un punto de definición de conexión (`number_only` de los comandos de los puntos de definición) lo convierte
en un punto para el número y nada más: sus otros valores desaparecen, los comandos rechazan otros nuevos y los hilos conservan los suyos, también el conductor
del cable. Un color introducido para la conexión en el panel Conexiones va a otro de sus puntos, o a uno nuevo.

**Orden de cableado**: en las propiedades de un hilo o de un punto de definición de conexión en una red de tres o más puntos de conexión, *Orden de cableado*
los lista en el orden en que se cablean. Las flechas mueven uno, *Uno tras otro* cablea cada uno con el siguiente, *Todos desde el primero* cablea cada
otro con el primero. El orden se guarda en un punto de definición de conexión de la red y cuenta en la lista de
conexiones, las listas de cableado y la disposición del armario; *Como está dibujada* lo quita. Los destinos dibujados prevalecen: una red con una pieza en T
o en una página que usa sus destinos de hilo dibujados se cablea como está dibujada. Los puntos de conexión que
llegan más tarde siguen al final. Se queda con sus aparatos cuando se renombran, mueven o copian; la comprobación de los puntos de definición
contradictorios notifica el que nombra un punto de conexión que ya no está en la red. Comando: `set_wiring_order`.
*El más corto en la disposición del armario* pone los puntos de conexión en la cadena con los cables más cortos entre los aparatos tal como están colocados,
llevados por las canaletas. `order_wiring` lo hace para cada red (`dry_run`: solo lista lo que ahorraría); una red con un orden de cableado fijado a mano se deja
como está salvo que se nombre uno de sus hilos, y una con destinos dibujados, puentes, cables o aparatos sin colocar siempre. Un orden que
determinó lo determina de nuevo.

**Reglas para el orden de cableado**: *Orden de cableado de las redes* en *Conexiones › Cruces de cables…* (`wiring_rules`) dice cómo se cablea una red sin
destinos dibujados. Cuenta la primera regla para el tipo y el nombre de su potencial: *Uno tras otro* con los hilos más cortos, *Todos desde el primero* o
*Como está dibujada*, que deja la red como está, por ejemplo un circuito de seguridad cuyo orden forma parte del diseño. *Primer aparato* nombra el aparato
del que parte, como la barra de la tierra de protección `-XPE*` (con o sin su estructura); *Por armario* mantiene juntos los aparatos de un armario, para que salgan pocos hilos de
él. *Según las reglas* en *Orden de cableado* las aplica a una red, `order_wiring` a todas. La comprobación *Orden de cableado de las redes* notifica una red
cuyo orden no se puede determinar, por ejemplo porque un aparato no está colocado. Un orden una vez determinado se mantiene cuando se mueven aparatos, hasta
que se determina de nuevo; en una página liberada no cambia.

**Varios puntos en una conexión** se unen con *Unir los puntos de la conexión* en las propiedades de uno de ellos, o en todo el proyecto con
`merge_definition_points` (`dry_run`: solo los lista): el punto que cuenta primero toma los valores que solo dan los demás y sus descripciones, y los demás
desaparecen. La conexión conserva sus valores. Un punto con un conductor de cable de su propio hilo se queda, igual que los puntos de páginas liberadas.

**Liberación**: una revisión liberada conserva el orden de cada red, también de aquellas para las que nadie fijó uno. Mientras las páginas de una red están
liberadas, se cablea en ese orden en los informes, los datos de fabricación y la disposición del armario, aunque un aparato pase a otro armario; en cuanto una
de sus páginas se cambia en la revisión siguiente, el orden vuelve a venir del punto de definición, del dibujo y de la disposición del armario. La comprobación
*Orden de cableado de las redes* nombra una red que tiene otros puntos de conexión que en su liberación.

Un potencial indica su **frecuencia** y sus **contrapotenciales**: aquellos a los que también puede conectarse un consumidor de él (`N`, `L2` y
`L3` para `L1`). La comprobación de las definiciones de potencial notifica un motor, un calefactor, una bobina, una válvula, un freno, una lámpara o un
enchufe entre dos potenciales de los que uno indica sus contrapotenciales y ninguno nombra al otro; un conductor de protección va con todo
potencial. Solo conoce los potenciales que llegan al consumidor por su nombre, a través de fusibles o de contactos principales: una bobina tras un
contacto de mando no se comprueba, y un potencial sin contrapotenciales tampoco. `set_potential` toma `frequency` y `counter_potentials`.

## Clases de conexión

Las **clases de conexión** (*Conexiones › Clases de conexión*) dan a los cables que
están separados eléctricamente pero siguen un mismo estándar – mando 24 V, seguridad,
señales analógicas – un color, una sección y un tipo de conductor comunes, sin unir sus
redes. El panel lista las clases con el número de cables de cada una; una clase se
renombra en su campo (Escape conserva el nombre anterior) y sus cables la siguen. Un
cable, varios cables o un punto de definición de conexión eligen su clase en el campo
*Clase de conexión* de las propiedades; un punto de definición da su clase a los cables
de su conexión. Un cable toma el color o la sección definidos en él o en un cable
dibujado unido a él, si no los de su clase o de la clase de un cable unido a él, si no
los de su potencial y, en último caso, el valor por defecto del proyecto: cambiar una
clase cambia todos sus cables sin valor propio. Eliminar una clase devuelve a sus
cables los valores de su potencial; renombrar o eliminar una clase cuyos cables están
en páginas publicadas pide la siguiente revisión. Las páginas copiadas a otro proyecto
traen las clases que le faltan al destino. La comprobación señala los cables de una
clase que el proyecto no tiene.

El **tipo de conductor** y el **artículo** (referencia) de un hilo tienen valores por defecto en el mismo orden que el
color: una clase de conexión, la definición del potencial y, para conexiones sin potencial definido, el proyecto
(*Conexiones › Potenciales*, comandos `set_connection_class`, `set_potential` y `set_wire_defaults`) pueden nombrarlos. Un
campo vacío de un hilo o de un punto de definición muestra el valor vigente y su procedencia. Los conductores de una manguera no toman
ningún valor por defecto, porque su material es la manguera.

## Cables

Definiciones de cable (identificador, tipo, conductores, sección, longitud, artículo del
grupo de productos *Cables*). Los hilos se asignan a conductores (varios hilos a la vez
reciben los conductores libres en orden, los hilos de una misma conexión comparten un
conductor; *Subir* y *Bajar* del navegador de cables, o `move_cable_core`, cambian el orden
de los conductores, y con él qué conductor libre recibe el hilo siguiente, mientras los hilos
conservan el suyo); los conductores y el identificador del cable se muestran en el esquema, con
un trazo sobre el hilo donde lo cruza una línea de definición de cable del cable (si no,
al 30 % del hilo). La designación del conductor y el identificador del cable de un hilo
seleccionado se pueden arrastrar a su sitio y conservan su desplazamiento desde allí;
*Restablecer* en las propiedades del hilo (o `update_wire` con `core_offset` /
`cable_offset` vacíos) los vuelve a colocar automáticamente. Informes de resumen de
cables y
diagrama de cables, cables en la lista de materiales por longitud, comprobaciones de
cables desconocidos y de conductores usados dos veces o que no están en el cable.

*Unidad de las longitudes de cables* en *Conexiones › Cruces de cables…* (`cable_length_unit --unit ft`) da las
longitudes de la ventana *Cables*, del resumen de cables, del esquema de conexión de cables, de los totales de
cables y del dimensionado de cables en pies en lugar de metros. Los cables conservan sus longitudes, guardadas en
metros; un formulario de informe encuentra la columna de longitudes en ambas unidades. La lista de materiales, las
tablas, las definiciones de informe propias y los comandos siguen en metros.

La *Tensión nominal* de un cable es la de su artículo o la introducida en la ventana *Cables* (`set_cable --voltage "300/500 V"`);
de dos valores cuenta la que hay entre los conductores. Elegir otro artículo que indica una tensión borra la entrada. La comprobación
*Tensión nominal de los cables* y el navegador de cables la comparan con las tensiones de los potenciales que lleva el cable: una
mayor es un error. La falta de datos nunca se da por buena: sin tensión nominal, con una conexión cuyo potencial no indica
ninguna, o con varias fases de 230 V entre las que puede haber 400 V, la respuesta es no verificado.
`list_cable_voltages` lista la comparación.

El campo de filtro del navegador de cables conserva los cables cuyo identificador, tipo, artículo o
descripción contiene el texto. *Elegir vista* en el menú del panel (`⋯`) ofrece *Cables por estructura*,
*Cables por tipo* y *Cables por artículo*; `run_view` muestra las mismas vistas, con el texto como entrada `text`.

En un cable con artículo, el navegador de cables compara los conductores con los que indica el artículo: un conductor
marcado *no está en el artículo* no existe en el artículo, y una línea debajo de los conductores nombra los del artículo
que le faltan al cable. Si el artículo es desconocido o no indica conductores, la línea dice que no se ha verificado nada.
`list_cable_cores` responde lo mismo con `in_part` en cada conductor y `missing`.

Una línea de definición de cable puede dibujar una *pantalla*. Con un nombre en sus propiedades es la pantalla de ese nombre
del cable (`show_shield --page 1 --id 42 --name S1`): una nueva cubre los conductores que cruza la línea, y otra línea
con el mismo nombre, también en otra página, muestra la misma pantalla y añade los conductores que cruza. Otro nombre es otra
pantalla; escrito en la única línea que muestra una pantalla, la renombra. El nombre está antes del comienzo de la línea. Una
línea acortada no quita ningún conductor a la pantalla. La comprobación de los conductores de cable avisa de un nombre del
que el cable no tiene pantalla y de un conductor cruzado que la pantalla no cubre; `show_shield` con el mismo nombre
añade el conductor.
Los conductores de un cable se introducen como designaciones separadas por espacios (`BN BK GY GNYE`) o en
notación abreviada: `4x1.5` da los conductores 1 a 4 de 1,5 mm², `4G1.5` tres conductores y el conductor de
protección GNYE, `2x2x0.5` dos pares trenzados, `3x14 AWG` un tamaño en AWG y `4G` solo los conductores. Los hilos
siguen en los conductores de su lugar. Intro o salir del campo toma los conductores; una notación que no da
un cable (`3x120+70`, `0x1.5`) se rechaza con el motivo. `add_cable` y `set_cable` toman lo mismo en `cores`.

**Pares de conductores** en el menú contextual de un cable del navegador de cables dice qué conductores están trenzados entre sí: por pares o en cuadretes en estrella, en el
orden de los conductores, sin el conductor de protección. Escribir los conductores como `2x2x0.5` también lo hace, igual que un
artículo de cable cuyos datos los nombran (`Core pairs: 1 1 2 2`). La propiedad *Pares de conductores* del cable admite cualquier otra
división. Cada conductor muestra su par en el navegador, y la comprobación `cable_cores` notifica un par de un solo conductor.

*Longitud adicional de los cables de campo* en las propiedades de un aparato se suma a cada cable de campo que termina en él, una vez por
extremo, p. ej. para el recorrido dentro de una máquina desde el último nodo hasta el motor. Se añade a la reserva y a la longitud dentro del armario
que las reglas del *Cableado de campo* dan a cada cable; después se redondea la longitud de corte. `field_plan` muestra ambos
extremos como `extra_m`. Una longitud negativa se señala y no se suma. Los cables tendidos en 3D dentro de un armario no la leen.

**Generar cables…** en *Conexiones › Cables* crea cables para las conexiones que no tienen:
las que unen dispositivos de ubicaciones distintas (`+`) en todo el proyecto o en la página actual,
o todas las conexiones de los dispositivos seleccionados. Cada par de dispositivos recibe un cable
con un conductor por conexión, o cada símbolo de un dispositivo el suyo (el motor y su freno); el
conductor de protección toma el conductor verde-amarillo. El diálogo muestra los cables antes de
cambiar nada, y se dibuja una línea de definición de cable sobre los hilos que van uno junto a otro.
Una sección que ninguna conexión indica queda vacía. Una nueva ejecución, también con otros ajustes,
sustituye los cables generados antes; un cable que aún lleva una conexión conserva su identificador,
artículo y longitud. Los cables creados a mano no se cambian nunca: *Conservar como cables manuales*
convierte en tales los generados, *Eliminar los cables generados* los quita. Los cables que se
muestran en páginas liberadas quedan como están, y las conexiones que terminan en una página
liberada se dejan sin cable; el diálogo indica su número.

**Numerar cables…** en *Conexiones › Numeración* da a los cables nuevos identificadores en el orden
del dibujo, contados por estructura y letras identificativas, primero con una lista de los antiguos
y los nuevos. *Conservar los identificadores de cable existentes* numera solo los cables con un
signo de interrogación en su identificador (`-W?`). Cada cable conserva sus letras mientras
*Conservar las letras identificativas de cada cable* esté activado. Los cables de las páginas liberadas conservan
el suyo y se nombran.

**Elegir artículos de cable…** en *Conexiones › Cables* da a los cables generados (o a todos) un
artículo: el primero de la lista de preselección con conductores suficientes para las conexiones y los
conductores de reserva. Un conductor de protección necesita un conductor verde-amarillo, y ningún otro
se pone en él. Un artículo nunca es más fino que el cable previsto ni para una tensión menor que la de
sus potenciales; de varias tensiones se toma la más baja que basta. Lo que no se puede comparar por
falta de datos aparece como *No verificado*. La lista, los conductores de reserva y la tensión de cada
entrada pertenecen al proyecto; sin lista, todo cable es candidato. *Elegir el artículo solo a mano*
en el navegador de cables excluye un cable de la selección. *Generar cables…* puede numerar los
cables y elegir sus artículos en el mismo paso. Los cables de páginas liberadas conservan su artículo y se
nombran.

**Reasignar conductores** en el menú contextual de un cable del navegador de cables pone sus
conexiones en conductores que sirven: un conductor de protección en un conductor de protección, una
pantalla en una pantalla, y una conexión cuyo hilo o potencial indica una sección, o cuyo hilo indica
un color, solo en un conductor que también lo indica. Un conductor sin sección no responde a una
conexión que pide una. Las conexiones que sirven se quedan; *Reasignar todos los conductores* las
toma de nuevo en el orden del dibujo. Lo que no encaja en ninguno queda donde está y se indica. Los
conductores de reserva quedan libres.

*Par de conductores* en las propiedades de un punto de definición de conexión (`pair` de sus comandos) indica el par al que pertenece su conexión:
Reasignar conductores solo la pone en un conductor de ese par, y `cable_cores` notifica un conductor de otro par. `2`, `2.1` y `2.2` son un solo par: la
parte tras el punto cuenta sus conductores. Si el campo queda vacío, sirve cualquier conductor.

Una línea trazada a mano sin artículo numera los conductores de su cable nuevo. Con un *Cable estándar* en
*Conexiones › Cruces de cables…* (`standard_cable --part GEN.CBL-5G2.5`), las conexiones cruzadas reciben los conductores de ese cable
que les corresponden, con su sección y los pares trenzados; el cable nuevo solo tiene esos conductores y no toma ni el artículo ni su tipo. Una
conexión a la que no corresponde ningún conductor no recibe ninguno, y la comprobación de la línea de definición la
nombra. Trazada sobre hilos de un cable, la línea es de ese cable y da sus conductores libres a las demás conexiones.

**Conductor a través de un transformador de corriente**: con *El conductor pasa a través* en las propiedades de un transformador de corriente
(`function.conductor_passes`), el conductor de su primario lo atraviesa de una pieza, como en un transformador toroidal o de barra. La conexión va entonces
del aparato anterior al posterior, con un número, una longitud y dos extremos de hilo; P1 y P2 solo muestran por dónde pasa. Los potenciales, la corriente
y la protección pasan como antes. `list_connections` y los formatos de informe nombran los transformadores que atraviesa una conexión (`feedthroughs`), para
quien cablea según la lista; donde varias conexiones comparten los hilos de una red, no se nombra ninguno. Sin el ajuste, los hilos terminan en P1 y P2.

**Empalmes y conectores de hilo** (símbolos *Empalme*, *Empalme, cuatro conexiones* y *Conector de hilo* entre los bornes) son aparatos con identificador y
artículos. Cada hilo termina en ellos y es una conexión propia, mientras que el potencial pasa, a diferencia de una pieza en T, que solo dice cómo está
cableada una red. *Conexiones continuas* en las propiedades de un empalme (`function.continuous_points`, p. ej. `1:2`, o `1:2 3:4` con cuatro conexiones)
nombra los puntos de conexión entre los que un conductor pasa sin cortarse, como en una derivación apretada sobre un hilo: es una sola conexión con un número
y una longitud, las listas nombran el empalme entre los que atraviesa (`feedthroughs`), y la derivación sigue terminando en el empalme.
La comprobación *Conexiones continuas de los empalmes* (`continuous_connections`) notifica un par por el que no pasa ningún conductor, por ejemplo uno con un
punto de conexión que el empalme no tiene.

*Longitud conocida* en el menú contextual de un cable del navegador de cables (`set_cable --cable -W1 --length 12 --fixed_length true`)
conserva la longitud introducida, p. ej. la de un cable prefabricado: *Adoptar longitudes de corte* del *Cableado de campo*
(`field_plan --apply true`) y *Escribir longitudes de cable* de la instalación del edificio no la tocan. La comprobación *Cableado de campo* señala una
longitud conocida menor que el recorrido planificado con sus bajadas y reservas, y un cable marcado así sin longitud.

## Definiciones de conexión y de cable

Los textos de los conductores de cable se mantienen automáticamente separados de la
línea de definición y de su hilo. La disposición comprueba las áreas de texto estimadas,
los demás textos de cable, los hilos, los gráficos de símbolos cercanos, los textos de
pines, propiedades e identificadores y los textos libres. Prueba un conjunto acotado de
posiciones cercanas en un orden determinista; no garantiza que todo dibujo abarrotado
tenga un lugar libre. Los conflictos restantes tienen un contorno rojo en el editor.
Los desplazamientos manuales existentes conservan su significado original y nunca se
restablecen en silencio.

Este cambio de representación se aplica también a los textos automáticos de los
proyectos existentes, incluidas las páginas liberadas y las exportaciones PDF/SVG.
Liberar una página protege sus datos frente a ediciones; no congela el motor de dibujo.
Los desplazamientos manuales conservan sus posiciones. Para tener un registro inalterado
de una versión anterior, conserve el PDF exportado en la liberación.
El editor calcula una disposición de página por fotograma y usa las áreas de texto
realmente dibujadas tanto para la selección como para el arrastre. Las exportaciones de
varias páginas reutilizan su índice del proyecto.

Pase el puntero sobre el texto de un conductor o sobre el identificador del cable junto
a un hilo para ver su zona de arrastre. Arrástrelo directamente para mover solo el
texto, sin seleccionar antes el hilo; esto funciona también con una selección múltiple
previa. Los extremos de hilo siguen siendo tiradores de geometría aparte.
Las páginas liberadas y los proyectos abiertos en solo lectura no se pueden cambiar así.

Seleccione una definición de cable y elija **Alinear textos de conductores…** en su
menú contextual, en la cinta Conexiones o en sus propiedades. Elija arriba/izquierda o
abajo/derecha y una distancia mínima. La página muestra una vista previa; nada cambia
hasta **Aplicar**. Los textos de los conductores cruzados de ese cable en esta página se
alinean juntos, con una distancia común que se aumenta cuando hace falta para evitar
obstáculos. Aplicar sustituye deliberadamente sus posiciones manuales en un solo paso de
deshacer. Las posiciones del identificador del cable, la geometría de los hilos, las
asignaciones de cable/conductor y las demás páginas no cambian. Si no se encuentra una
colocación libre, cambie las opciones o coloque los textos uno a uno. Las posiciones
guardadas sobreviven a guardar/reabrir y usan la misma ruta de dibujo para la
exportación SVG/PDF.

Un cable dibujado en varias páginas indica debajo del texto de cada una de sus líneas de definición
dónde están sus líneas en las otras páginas, por ejemplo `/2.4`. Las referencias tienen el formato de
las referencias cruzadas del proyecto (con *Mostrar solo la primera referencia cruzada de cada tipo de representación*: la primera de ellas) y llevan a la otra
línea con Ctrl + clic y como enlaces del PDF. Un cable dibujado en una sola página no muestra ninguna.

Para renombrar un cable, haga clic derecho en su línea de definición o en su texto y
elija **Renombrar cable…**. La misma acción está en el navegador de cables y en las
propiedades que se abren con F2 o un doble clic. El diálogo selecciona el identificador
completo: escriba el identificador nuevo y pulse Enter, o pulse Escape para cancelar.
Las referencias en todas las páginas siguen al cambio de nombre, que se puede deshacer
en un solo paso. Los identificadores duplicados y los cambios en páginas liberadas se
rechazan. Los proyectos compartidos adquieren los bloqueos del proyecto y de las páginas
afectadas antes de aplicar el cambio. Cancelar libera solo los bloqueos recién
solicitados por el diálogo, una vez terminada su solicitud; los bloqueos que protegen
otras ediciones locales permanecen.
La acción está también en *Conexiones › Cables*. La automatización puede usar
`rename_cable` con `cable` (identificador completo actual) y `tag` (identificador
completo nuevo).
Se admiten servidores de proyectos más antiguos: si falta el punto de acceso de
instantánea de sesión, el editor combina la instantánea antigua con el estado de
bloqueos de la sesión en la misma revisión. Una revisión más reciente durante la carga
se reintenta en lugar de mezclar estados.

Al dibujar una definición de cable se previsualizan los hilos cruzados y los conductores
libres. Sus propiedades muestran los recuentos de asignados/sin asignar y el orden de
asignación, que empieza en el primer punto de la línea. Invertir la línea invierte el
orden para los conductores libres; las asignaciones existentes conservan su conductor.
Los conductores ya usados en otro lugar del proyecto no están disponibles. El texto del
cable (por ejemplo `4x1.5`) describe el cable introducido, no el número de cruces.

Una línea de definición de manguera seleccionada tiene un tirador en cada extremo. Con él se
alarga o acorta la línea, por ejemplo sobre un hilo añadido para PE: los hilos que cruza
entonces toman conductores libres del cable como al trazar la línea, en el mismo paso de
deshacer. Los hilos que ya no cruza conservan su cable y su conductor. Los textos de la línea
se arrastran por sí solos mientras está seleccionada, y en el modo de texto; *Restablecer la
posición del texto* los devuelve al extremo de la línea.

Una línea que muestra la pantalla de su cable tiene un tercer tirador, en el centro de la
pantalla: con él se mueve solo la pantalla, por ejemplo a lo largo de los hilos junto a otros
textos. *Restablecer la posición de la pantalla* la devuelve al centro de la línea.

Para conectar una pantalla, por ejemplo al borne `-X1:PE`, coloque el símbolo *Pantalla de
cable* (categoría cajas negras) en cada extremo donde está conectada, elija en sus
propiedades el cable y su pantalla y cablee su punto de conexión. La lista de conexiones
muestra entonces `-W1:SH` hacia `-X1:PE`; la pantalla no ocupa ningún conductor y no es un
dispositivo. Todos los símbolos de una pantalla tienen el mismo potencial. El símbolo sigue
con su pantalla cuando se cambia el nombre del cable; una copia tiene la pantalla del cable
copiado, o ninguna si el cable no se copia con ella. La comprobación informa de un símbolo
sin cable o cuya pantalla ya no existe, y de una pantalla dibujada en otros extremos que los
configurados para el cable.

Las propiedades de la línea siguen el orden datos, artículo y presentación: los datos de su
cable con texto de función y descripción, el artículo del cable, elegido como en
*Conexiones › Cables*, con su fabricante, número de tipo y descripción, y las propiedades del
cable y de su artículo mostradas en la línea. Son la identificación, el tipo y los
conductores con la sección mientras no se elijan otras; una sin valor no ocupa ninguna línea.

Si hay demasiado pocos conductores libres o un hilo cruzado ya tiene una asignación en
conflicto, **no se asigna ninguno de los hilos pendientes**. La línea permanece en el
plano con una advertencia de la comprobación y una indicación de corrección en sus
propiedades. Edite la lista de conductores o seleccione otro cable, y después elija
**Asignar los cables cruzados**. Las asignaciones existentes deben cambiarse
explícitamente en las propiedades del hilo; nunca se sobrescribe otro cable en silencio.
La lista física de cable/conductores nunca se amplía automáticamente para hacer
desaparecer una discrepancia.

Cuando la creación de un cable nuevo queda bloqueada por una asignación en conflicto,
solo se conserva la línea de definición: no se crea ningún cable sin usar. Seleccione un
cable en sus propiedades después de corregir el conflicto. Una designación de conductor
importada sin cable es también un conflicto; bórrela o cámbiela explícitamente en las
propiedades del hilo. El botón **Asignar los cables cruzados** desactivado explica las
carencias y los conflictos al pasar el puntero. Las vistas previas interactivas
reutilizan el índice de asignaciones de la sesión; al aplicar se comprueba siempre de
nuevo el proyecto actual.

La automatización usa `preview_cable_definition` con `page`, dos `points` y un `cable`
opcional para una vista previa de solo lectura. `apply_cable_definition` toma `page` y
el `id` de la definición, y devuelve `changed` además de su `assignment` resultante.
`add_cable_definition` conserva sus campos de respuesta existentes y añade `assignment`,
con los recuentos, los conductores libres, los conflictos y los candidatos ordenados de
hilo/conductor.
`update_cable_definition` toma `page` y el `id` de la definición con nuevos `points`, la
lista `shown` de claves de propiedades, o ambos. `move_text` y `reset_text` con el campo
`cable_definition` mueven los textos de la línea; `apply_cable_part` establece el artículo
del cable, `set_properties` su texto de función (`cable.function_text`).
Con `shield`, `shield_dx` y `shield_dy`, `update_cable_definition` dibuja la pantalla y
establece su distancia al centro de la línea en mm.
`set_shield_point` (`id` del símbolo, `cable`, `shield` opcional) vincula un símbolo *Pantalla de cable*;
`place_symbol` con `cable_shield` y el cable como `tag` lo coloca ya vinculado.

Un punto de definición de conexión sobre un hilo fija
el número, el color y la sección de toda la conexión y el conductor de su hilo; una
línea de definición de cable trazada sobre hilos los convierte en conductores de un
cable (un cable nuevo con conductores numerados, o uno elegido). Un punto se queda en su
tramo del hilo cuando el hilo se mueve, se estira, se curva, se vuelve a trazar, se divide por un
símbolo insertado o se une con un hilo alineado. El número se lee del punto, así que se
mantiene con estos cambios; un número escrito para la conexión pasa también al punto, y los
números automáticos que sustituyen a los puestos a mano los quitan de los puntos. Los
hilos no llevan número: numerar una conexión sin punto coloca uno para su número, dibujado
solo como número de hilo y movido con su hilo, y los números de hilo de un proyecto más
antiguo pasan a esos puntos al abrirlo. Cuando dos puntos de una conexión dan valores
distintos, como tras unir dos hilos, cuenta el punto más cercano al origen de la conexión;
la comprobación *Puntos de definición contradictorios* (`conflicting_definition_points`)
notifica la conexión una vez. Las propiedades del hilo muestran de dónde vienen el número y los valores
de los puntos. La *Descripción* de un punto es una observación sobre su conexión, que los formatos de informe pueden mostrar. Un
punto colocado sin línea con el comando `place_definition_point` planifica una conexión
entre dos puntos de conexión antes de dibujarla; el comando `list_connections` la lista con
los valores del punto. La conexión dibujada entre ellos toma
el punto con sus valores; la comprobación notifica un punto planificado que no pudo tomar, como en una página liberada. La
comprobación notifica las líneas de cables desconocidos; la
comprobación *Puntos de definición sin línea* (`orphan_definition_point`) notifica los
puntos situados junto a los hilos.

Arrastrar la herramienta *Punto de definición de conexión* a través de varios hilos coloca un
punto en cada uno. Los puntos quedan seleccionados: el color, la sección y la clase de conexión
escritos en las propiedades van a todos, y *Alinear* y *Distribuir* deslizan los puntos
por sus hilos. Los comandos `place_definition_points` (una línea de dos `points`) y
`update_definition_points` (`ids` y los valores) hacen lo mismo.

Un punto de definición fija también el **tipo de conductor**, el **artículo** (la referencia del hilo) y la **longitud**
en metros de su conexión. El tipo de conductor pasa a los hilos como el color; el artículo y la longitud se leen del
punto. La longitud vale para una sola conexión: en hilos que comparten varias conexiones no se usa, y las listas
dejan la longitud vacía. Los comandos que colocan o cambian puntos de definición y `update_connections` admiten
`wire_type`, `part` y `length`; `list_connections` y los formatos de informe `connection.wire_type`,
`connection.part` y `connection.length` los dan.

La **agrupación** de una conexión es un texto libre en su punto de definición, p. ej. `Safety`. Un grupo de la numeración
de hilos puede tomar todas las conexiones con un valor (véase la numeración de hilos). Los mismos comandos la admiten
como `group`, y `list_connections` la da.

## Símbolos de conexión: piezas en T, esquinas, cruces y puentes

Tres dispositivos en un mismo potencial se pueden cablear como A–B y A–C o como A–B y
B–C; la lista de redes por sí sola no puede distinguirlos. Una **pieza en T**
(*Insertar › Conexiones › Pieza en T*, colocada donde se encuentran tres hilos) guarda
esta elección con el proyecto, en el espíritu de los símbolos de conexión de EPLAN: sus
tres conexiones son el tronco (la dirección de la pieza: izquierda, derecha, arriba o
abajo) y los dos brazos de la barra que lo cruza. Cuatro variantes por dirección
nombran la conexión de *origen* y el orden de los dos *destinos*:

| Variante | Origen | Primer destino | Segundo destino |
| --- | --- | --- | --- |
| 1 | brazo izquierdo / superior | el otro brazo (en línea recta) | el tronco |
| 2 | brazo derecho / inferior | el otro brazo (en línea recta) | el tronco |
| 3 | tronco | brazo izquierdo / superior | brazo derecho / inferior |
| 4 | tronco | brazo derecho / inferior | brazo izquierdo / superior |

Los dos hilos físicos de la conexión van del dispositivo del origen al dispositivo del
primer destino y al dispositivo del segundo destino. El dispositivo de una conexión de
la pieza es el primer punto de conexión a lo largo de su hilo, también a través de
puntos de interrupción; donde el hilo llega a otra pieza en T, esta transmite sus
destinos (cuando el hilo entra por su origen) o su origen. La lista de conexiones, los
diagramas de conexiones, el cableado del armario, los mazos y cualquier otro consumidor
de las conexiones usan este resultado. Las conexiones sin pieza en T conservan el orden
del esquema como antes, y una pieza que no encaja con sus hilos (no hay tres hilos, no
hay uno en su dirección, hay un punto de conexión en el sitio) se ignora y la notifica
la comprobación *Símbolos de conexión*, al igual que dos símbolos en un mismo punto y
una conexión cuyos símbolos la cablean en bucle (más hilos de los que necesitan sus
dispositivos, p. ej. los orígenes de dos piezas en T enfrentados a través de un hilo).

El símbolo es una diagonal corta del origen al segundo destino (el primer destino está
en línea recta): el hilo hacia el segundo destino se dobla hacia la diagonal en lugar de
empezar en el punto de la pieza en T, en su propio color, de modo que la derivación se
lee de un vistazo; *Representación › Punto* dibuja en su lugar el punto de conexión
habitual y conserva el encaminamiento. El panel de propiedades muestra las cuatro
variantes como vistas previas con los destinos numerados, la dirección y los hilos de la
conexión. Girar o reflejar el dibujo gira la pieza con sus hilos. Los símbolos de
conexión siguen a sus hilos: cuando un dispositivo o una bajada se mueve a lo largo de
la barra, la pieza en T se desliza con la bajada; cuando se mueve la barra, sus bajadas
se estiran y la pieza se queda en ella; cuando se mueve todo el nodo, la pieza se mueve
con él.

Mientras está activa una herramienta de símbolo de conexión, el panel Propiedades (que
la herramienta vuelve a mostrar si estaba cerrado) contiene los encaminamientos del
siguiente símbolo para elegir, Tab los recorre y R (Girar) gira el símbolo. Un símbolo
recién colocado no queda seleccionado, de modo que estas elecciones solo afectan a los
símbolos aún por colocar; uno colocado se cambia seleccionándolo. Una pieza en T o una
esquina gira hacia los hilos que ya están en su punto (sobre un hilo que lo atraviesa,
transversal a él) y, con la *Autoconexión* activada, hacia el mayor número de puntos de
conexión que tiene enfrente; la vista previa muestra los hilos que recibirá. El
encaminamiento elegido se mantiene, y donde varias direcciones sirven igual, vale la
dirección de R.

Una **esquina** (*Insertar › Conexiones › Esquina*) es el segundo símbolo de conexión:
dos hilos que se encuentran en ángulo recto, con cuatro orientaciones (Tab o R elige la
siguiente mientras se coloca).
No cambia ningún encaminamiento; su utilidad es el cableado automático: con
*Autoconexión* activada, colocar una esquina (o una pieza en T) dibuja hilos desde los
puntos de conexión que miran en línea recta a sus brazos libres (también desde una pieza
en T sobre un hilo que pasa por ella), y un símbolo colocado o movido de modo que un
punto de conexión mire a un brazo libre se cablea a él. Así, una esquina en el punto de
encuentro de dos conexiones las cablea ambas. Una esquina que encaja con sus hilos se
dibuja como nada más que el codo; una sin sus dos hilos muestra sus brazos en el color
de error y la notifica la comprobación.

Un **cruce** (*Insertar › Conexiones › Cruce*) conecta los dos hilos que se cruzan en su
punto, que sin él quedan sin conectar. Son dos piezas en T unidas: cada extremo de su
línea recta (vertical u horizontal) se cablea primero en línea recta al otro extremo y
después, en transversal, a un brazo; las dos variantes deciden qué extremo toma el brazo
izquierdo / superior. En el ejemplo de EPLAN, un cruce vertical de la variante 2 lleva
una conexión desde arriba primero hacia abajo y después a la izquierda, y una desde
abajo primero hacia arriba y después a la derecha. Un **puente** (*Insertar ›
Conexiones › Puente*) tiene también cuatro hilos y es una estrella desde el lado por el
que llega la conexión hacia los otros tres: primero el lado opuesto, después el
izquierdo o superior, después el derecho o inferior. Ambos se pueden dibujar como un
punto, conservan entonces su encaminamiento, y giran con el dibujo. Cada símbolo es una
lista de vínculos entre sus brazos; donde un hilo llega a otro símbolo, ese símbolo
transmite los dispositivos de los brazos vinculados con aquel por el que entra el hilo.

Un símbolo de conexión colocado sobre otro **ocupa su lugar**: una pieza en T sobre una esquina conserva los dos hilos, se gira hacia ellos y, con
*Autoconexión*, se une al punto de conexión frente a su nuevo brazo. Se rechaza un símbolo sin brazo para uno de los hilos, y un punto de corte no sustituye nada. Mientras una herramienta de símbolo está activa, *Punto* en el panel Propiedades dibuja los siguientes símbolos como un punto, para todas las
herramientas hasta que se desactive; *Ajustes › Entorno 2D y 3D* dice con qué empiezan las herramientas. Comandos: `replace` de `add_t_junction`, `add_corner`, `add_crossing` y `add_bridge`.

Una **conexión diagonal** (*Insertar › Conexiones › Conexión diagonal*) va recta entre los dos puntos en los que se hace clic, también inclinada: dos de
ellas cambian los lugares de dos fases. Las diagonales que se cruzan no se unen, y en el extremo de una diagonal no va ningún símbolo de conexión.
Comando: `add_wire` con los dos puntos.

Un **punto de corte** (*Insertar › Conexiones › Punto de corte*) mantiene separados dos puntos de conexión
enfrentados: las conexiones automáticas no lo atraviesan. Colocado sobre un hilo, elimina la conexión hasta el siguiente
punto de conexión o derivación a ambos lados. Se dibuja como una pequeña cruz solo en la pantalla, no en impresiones ni
exportaciones, y no une hilos; la comprobación notifica el que atraviesa un hilo. Sin el punto de corte, *Autoconexión*
vuelve a dibujar la conexión. Los puntos de corte de macros y exportaciones de proyecto de EPLAN también se colocan.

Comandos: `add_t_junction` (la dirección se toma de los hilos que hay allí cuando no se
indica), `add_corner` (los brazos, de los hilos que hay allí, p. ej. `down left`),
`add_crossing` (`line` vertical u horizontal, `variant` 1 o 2), `add_bridge`
(`direction` por la que llega la conexión), todos con `autoconnect` para dibujar los
hilos hacia los puntos de conexión enfrentados, `add_break_point`, `update_connection_symbol`,
`list_connection_symbols` (tipo, encaminamiento, vínculos y los hilos de cada uno).
`autoconnect` admite también los identificadores de símbolos de conexión.

## Cortar una sección

*Inicio › Cortar sección* corta la selección conservando sus conexiones: cada hilo que sale de la sección termina en un
punto de interrupción con el siguiente número libre, y la sección se lleva un punto del mismo número en un hilo corto. Pegada en
otra página está conectada como antes, y cada punto remite a su contraparte. El comando `move_circuit_section` hace ambas cosas en
un paso, con un `prefix` para los números.

## Origen y destino

Cada conexión va de un origen a un destino: el *De* y el *A* de la lista de
conexiones, la lista de hilos de fabricación con las terminaciones de ambos extremos y
`list_connections`. Gana la primera regla que decide:

1. **Intercambio:** *Intercambiar origen y destino* en un hilo (su menú contextual o
   *Conexiones › Origen y destino*, `exchange_connection_ends --from -K1:13 --to -X1:3`)
   invierte esa única conexión en un paso de deshacer. Las terminaciones y los demás datos
   de cada extremo se quedan en su punto de conexión y cambian así de columna con él.
2. **Preselección:** un punto de conexión de una función colocada puede fijarse como
   *Origen* o *Destino* (*Origen o destino* en sus propiedades, `set_connection_point_end`);
   dos extremos con la misma preselección dejan la decisión a la regla siguiente.
3. **El dibujo:** las uniones en T orientadas, los destinos de hilos dibujados y los cables
   de una página con un cable por conexión nombran su origen.
4. **Opción del proyecto** (*Conexiones › Cruces de cables…*, *Origen y destino de las
   conexiones*, `wire_settings --source_by`): *Por colocación* (por defecto, el extremo
   colocado primero: página, luego de izquierda a derecha, de arriba abajo) o *Por orden de
   identificación* (el extremo cuya identificación con sus identificadores de estructura va
   primero, después el punto de conexión, de modo que dos funciones den el mismo origen
   dondequiera y cuandoquiera que se dibujen). Los extremos sin identificación conservan la
   colocación.

Un cable tiene su propio origen y su propio destino, que el resumen de cables, el diagrama de cables
y las conexiones de cable muestran en primer y segundo lugar. *Origen y destino de los cables* en
*Conexiones › Cruces de cables…* (`cable_end_rules`) contiene las reglas en su orden; decide la primera
que distingue los dos extremos, según la primera conexión del cable. Un proyecto nuevo tiene estas:

1. el extremo en un borne o un conector es el origen, cuando el otro no está en ninguno;
2. el extremo cuyos identificadores de estructura van primero en la gestión de identificadores de estructura es el origen;
3. un extremo con la letra X es el destino de uno con otras letras;
4. el extremo cuya identificación va primero es el origen, los números por su valor (`-K8` antes que `-K12`).

Las reglas se pueden mover, invertir, añadir y quitar; si ninguna decide, cuenta el origen de la primera
conexión. Un proyecto anterior a estas reglas no tiene ninguna, así que sus informes quedan como estaban;
*Reglas predeterminadas* (`cable_end_rules --default true`) toma las de un proyecto nuevo. La tabla pertenece al proyecto y acompaña a un esquema de ajustes.
*Intercambiar origen y destino* en el menú contextual de un cable en el navegador de cables
(`set_cable --exchange_ends true`) da la vuelta a un solo cable. Las conexiones mismas conservan su origen.

## Números de hilo

Un número por conexión (todos sus segmentos de hilo; los dos lados de un
borne son conexiones distintas). Numeración automática: secuencial, página/columna
(`3.4.1`) o por nombre de potencial (`L1`, `+24V`), con prefijo y valor inicial; los
números fijados a mano se conservan. Se muestran en el esquema, en la lista de
conexiones y en la lista de hilos del armario; comprobaciones de números en conflicto y
duplicados. Un proyecto con números de conexión se escribe en el formato de archivo 2026.12.20,
que la versión 0.1.6 y las anteriores no abren.

Para hilos precortados, el proyecto puede numerar en su lugar cada hilo (*Un número
por hilo* en la numeración de hilos, `set_wire_numbering --per wire`): una conexión se
divide en sus hilos tal como están dibujados entre los puntos de conexión de los
aparatos, de modo que una conexión puenteada de A por B a C recibe dos números, uno
para A–B y otro para B–C. Las esquinas y las piezas en T no dividen un hilo, ni
tampoco los puntos de interrupción (el hilo sigue en otra página). La lista de hilos
toma el número del hilo entre sus dos puntos de conexión, y un número escrito en las
propiedades de un hilo o fijado por un punto de definición de conexión vale solo para
ese hilo.

El botón detrás del campo *Número de hilo* da el siguiente número libre: las últimas cifras del número contadas en adelante más allá de
todos los números en uso, o con el campo vacío el primero libre de la numeración (comando `next_wire_number`). El panel *Conexiones* lista las
conexiones por número; *Elegir vista* en su menú (`⋯`) las agrupa por origen y destino, potencial, clase, cable o página.
Un clic elige una conexión y la muestra, Ctrl añade otras y Mayús un rango; número, color, sección, clase y descripción sobre la
lista son los de las elegidas y se cambian para todas a la vez, en sus puntos de definición; una conexión sin punto
recibe uno. Un campo vaciado quita el valor, de modo que cuentan la clase, el potencial y el proyecto. Comando: `update_connections`.
Después de cambiar ahí un número de hilo, el panel ofrece dar el nuevo a las demás conexiones que aún tienen el antiguo (comando
`carry_over_wire_number`); las conexiones en páginas liberadas y las que el filtro de la numeración de hilos omite conservan el suyo.
Las **conexiones sin colocar** unen dos puntos de conexión sin dibujo: *Nueva conexión sin colocar* en el panel, o
`add_unplaced_connection`. El panel las muestra en cursiva, y las listas y los informes las contienen. La conexión dibujada después entre los dos
puntos toma sus valores, y la que estaba sin colocar desaparece. *Eliminar colocación* en el menú de una conexión dibujada quita sus hilos y
la conserva sin colocar con sus valores (`unplace_connection`); un conductor de cable y una conexión de más de dos
puntos de conexión se rechazan.
*Colocar en un hilo* en el menú de una conexión, o debajo de los valores de las elegidas, lleva sus datos a otro hilo del dibujo: haga clic en el
hilo, o arrastre sobre varios para colocar las conexiones elegidas en orden. Un punto de definición de conexión da allí a la conexión del hilo lo que
está fijado en la colocada. Una conexión sin colocar queda entonces dibujada y ya no está entre las sin colocar; una dibujada conserva su número y su
longitud (`place_connection`).
Al revés, *Datos de una conexión existente* en las propiedades de un hilo o de un punto de definición de conexión lista las conexiones cuyos datos se
pueden tomar: primero las que van entre los mismos puntos de conexión, luego las que tienen uno en común, luego las demás sin colocar. El punto de
definición que hay allí los toma.

## Numeración

**Numeración** (en el espíritu de la numeración offline de EPLAN): *Dispositivos ›
Numeración de dispositivos…* renumera los identificadores de dispositivo por estructura
y letra identificativa en el orden del esquema (página, columna, de arriba abajo) según
un formato: `letter & n` (`-K1`),
`letter & page & "." & n` (`-K3.1`), `letter & page & column` (`-K34`) o el estilo NFPA
`page & column & letter` (`-34K`), con valor inicial, paso, letras y ámbito, y una
vista previa de los identificadores nuevos; todo lo que remite a un identificador lo
sigue (artículos, regletas, conectores, datos de PLC, diseño del armario, mazos); los
identificadores de los dispositivos que no están colocados (lista de dispositivos,
diseño del armario) no se dan a otros. Se cuenta columna por columna o fila por
fila (de izquierda a derecha, luego hacia abajo; `renumber_devices --rows`). *Inicio › Renumerar páginas…* numera las páginas
con inicio y paso, reiniciando por estructura y conservando las subpáginas (`3.a`;
*Inicio › Nueva página › Nueva subpágina* inserta `3.1`, `3.2`, … después de la página
actual). Las secciones de páginas contienen páginas y subsecciones como directorios
(*Inicio › Nueva sección*, arrastre páginas sobre ellas en el navegador *Páginas*); los
nombres de las páginas llevan los números de sección (`2.3.1`), siguen cuando una
sección se renumera o se mueve, y la renumeración cuenta por sección. *Propiedades de la sección* define lo que hay entre la sección y el número de página en los nombres de todas las secciones: `.` (`C.1`, el predeterminado), nada (`C1`) u otro carácter (`C-1`); una página movida a otra sección conserva su número (`C3` pasa a ser `D3`; `set_section_separator`). La numeración de
hilos recibe un esquema de *Formato* con marcadores de posición (`{page}`, `{column}`,
`{row}`, `{potential}`, `{kind}`, `{color}`, `{cross_section}`, el contador `{n}`
contado por cada valor del resto), dígitos y paso del contador, y tipos de potencial que
no reciben número (p. ej. PE). Comandos: `renumber_devices`, `renumber_pages`,
`set_wire_numbering`.

**Los filtros de la numeración de hilos** dicen qué conexiones reciben un número: ninguna de ciertos tipos de
potencial, solo las de ciertos oficios (electrotecnia, técnica de fluidos, ingeniería de procesos), solo las que están
en una función con una de las definiciones de función elegidas, solo las que llevan hilos sueltos, conductores de cable
o hilos de mazos. Una conexión excluida pierde un número automático; uno puesto a mano se conserva. *No mostrar los
números en las páginas* deja los números solo en las listas; las etiquetas colocadas en un hilo los siguen mostrando.
`set_wire_numbering` acepta `skip_kinds`, `trades`, `functions`, `conductors` y `hidden`.

**Los esquemas de numeración de hilos y dispositivos** guardan estos ajustes con un nombre: *Guardar esquema* en la
numeración de hilos y en *Identificadores de los equipos…* guarda según qué numera ahora el proyecto, y la lista de al
lado toma un esquema. El proyecto numera según una copia: un esquema cambiado más tarde no cambia nada hasta que se
toma de nuevo; los números e identificadores existentes se quedan hasta la próxima ejecución. Un esquema contiene la
numeración de hilos, los identificadores de los dispositivos nuevos con sus formatos por letra de código, o ambos. El
panel *Esquemas* edita, copia, exporta e importa esquemas; un esquema importado en otro proyecto numera igual. Son
elementos de biblioteca: una norma del proyecto puede aportarlos. Un esquema también puede contener solo un filtro:
elegido junto a *Numerar hilos* (`renumber_wires --filter Control`), limita esa ejecución, y todas las demás
conexiones conservan sus números. Comandos: `list_designation_schemes`, `set_designation_scheme`, `use_designation_scheme`, `export_designation_scheme`,
`import_designation_scheme`.

**Los grupos de la numeración de hilos** numeran algunas conexiones a su manera. Tienen un orden: el primer grupo que
toma una conexión la numera, ninguno posterior lo hace, y los ajustes de la numeración numeran el resto. Un grupo toma
todas las conexiones, las de puntos de conexión de PLC, las de un dispositivo o las que tienen un valor de la agrupación,
siempre limitadas por el filtro de la numeración y por un filtro propio. Tiene su propia designación, su prefijo y su
contador, y su propio alcance: un número para una conexión, para cada hilo o para un potencial. Un **subcontador** cuenta
detrás de la designación, para que las conexiones con la misma se distingan (`24V.1`, `24V.2`); empieza de nuevo para
cada potencial o cada página, o cuenta en todo el proyecto. Los grupos pertenecen a un esquema: el panel *Esquemas* los
edita, y la numeración de hilos nombra los que se usan.

Un grupo por dispositivo guarda el ID del dispositivo, así que sigue valiendo tras cambiar el identificador. En otro
proyecto el mismo ID puede ser de otro dispositivo: allí el grupo no numera nada hasta que se elige de nuevo su
dispositivo, y el panel, la numeración de hilos y los comandos lo nombran (`groups_without_device`). Los grupos nunca
buscan por el identificador. *Guardar como* y los proyectos nuevos a partir de una plantilla los conservan. En la línea
de comandos, `set_wire_numbering` y `set_designation_scheme` admiten `groups`, con el dispositivo por su identificador:

```json
[{ "name": "Cards", "by": "plc", "prefix": "D" },
 { "name": "Supply", "by": "device", "device": "-T1", "extent": "wire", "scheme": "Potential", "sub": { "scope": "potential" } }]
```

La numeración de dispositivos toma todos los dispositivos, los de la página actual, los seleccionados en la
página o los de una estructura con todo lo que hay debajo (`=A1` toma también los dispositivos de
`=A1.P2`). *Solo identificadores con signo de interrogación* numera los dispositivos que se numeran después
(`-K1?`) y deja todos los demás. *Un solo contador para letras identificativas distintas* cuenta juntos los
dispositivos de una estructura: `-K1`, `-K1?`, `-KT1` y `-KA1` pasan a ser `-K1`, `-K2`, `-KT3` y `-KA4`;
sin él, cada letra cuenta por separado. Un identificador de la lista se puede corregir antes de numerar;
los demás dispositivos se cuentan como sin él, y *Descartar los identificadores corregidos* vuelve a tomar
los números. Un identificador que otro dispositivo tendría también, o que no puede serlo, aparece en rojo
con el motivo, y no se numera nada mientras quede alguno. `renumber_devices` admite `devices`,
`structure`, `only_open`, `group` y `tags`; con `dry_run` lista los identificadores nuevos y los
conflictos.

**Identificadores de los equipos nuevos**: *Dispositivos › Identificadores de los
equipos…* define cómo recibe su designación un dispositivo al colocarlo. Por defecto
recibe sus letras de código y el número siguiente de su estructura (`-K1`, `-K2`). Con
*Designar los nuevos dispositivos según un formato*, la designación sigue un formato
que puede nombrar el lugar del dispositivo: `letter & pad_digits(page, 2) & "." & column & row` da
`-Q09.2B` a un interruptor automático en la página 9, columna 2, fila B (`pad_digits(page, 2)`
escribe al menos dos dígitos; `column` es la columna que muestra la franja, continuada
por el proyecto o la estructura cuando el marco numera así sus columnas). Un formato es una expresión del lenguaje de formato que une
los nombres `letter`, `page`, `column`, `row` y el contador `n` (solo o como `pad(n, 3)`) con `&`; los
formatos de versiones anteriores (`{letter}{n}`) se convierten al leerlos. Se puede fijar un formato por letra de código, un
segundo dispositivo en el mismo lugar recibe `.2`, y con `n` el contador cuenta por
lugar. Los contactos y demás funciones de un dispositivo conservan su designación;
mover un dispositivo nunca la cambia, *Numeración de dispositivos…* parte del mismo
formato y vuelve a ajustar las designaciones a sus lugares. Un número ya asignado no se
vuelve a asignar, salvo que se elija *Rellenar los huecos de dispositivos borrados*;
cada designación asignada automáticamente queda marcada en el historial. Comandos:
`device_tags`, `next_device_tag`.

*Al colocar un símbolo* elige entre un número, un identificador para numerar después (`-K1?`, no se gasta
ningún número) y ningún identificador. Sin identificador, un dispositivo y sus contactos quedan sin nombre;
bornes, empalmes, conectores, tarjetas PLC, cajas de dispositivo y artículos colocados reciben siempre uno, igual que
un símbolo cuyo identificador se ha escrito. *Numeración de dispositivos…* con *También los dispositivos
sin identificador* numera las funciones principales sin identificador de las páginas de esquema; los
contactos sin identificador siguen sin él, pues no se conoce su dispositivo. Hasta entonces, la
comprobación `open_tags` nombra estos dispositivos. Comandos: `device_tags` con `insertion`,
`renumber_devices` con `untagged`.
