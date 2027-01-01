# Revisiones, comentarios y gestión de cambios

Revisiones con páginas bloqueadas y cambios marcados, el flujo de aprobación, puntos de control con comparación y fusión, comentarios y marcado en rojo, y solicitudes de cambio.

## Revisiones

Una revisión guarda una instantánea de todas las páginas y puede liberarlas (bloquearlas);
las páginas bloqueadas son de solo lectura. Los cambios desde la última revisión liberada
(símbolos, hilos, textos, gráficos, cotas, imágenes, definiciones de conexión y de cable,
piezas en T, regiones, páginas y sus propiedades añadidos / modificados / eliminados) se enumeran, se marcan en
las páginas con un triángulo de revisión y se recogen en el *Resumen de revisiones*; los
elementos modificados indican las propiedades modificadas con el valor antiguo y el nuevo
(`Device tag: -K1 › -K2; Position`).

El comando `revision_changes` (línea de comandos, MCP, la pestaña Plugins) enumera los
cambios desde cualquier revisión o punto de control, elegido por su nombre, no solo desde la
última revisión liberada: los elementos modificados de cada página y, para una revisión que
guarda todo el proyecto (liberada por esta versión o una posterior) y para un punto de control,
los dispositivos, regletas, conectores, cables, artículos y ajustes modificados, comparados con
ese proyecto.

El panel *Revisiones* elige cómo se marcan los cambios: *Estilo de revisión* elige uno de los
estilos de revisión del proyecto (*Estilo integrado*: solo el triángulo de revisión) y *Marcas
desde* la revisión desde la que se marcan los cambios, de la lista de revisiones (por defecto
*Última revisión liberada*). Las páginas en pantalla, el resumen de revisiones y cada
exportación siguen la elección; el comando `set_revision_marking` ajusta ambos en la línea de
comandos y en MCP. Una exportación puede marcar los cambios de otro modo sin cambiar el proyecto:
las exportaciones PDF, SVG, HTML, DXF y DWG toman un *Estilo de revisión* y unas *Marcas desde*
propios (parámetros `style` y `since`; por defecto *Como en el proyecto*).

Las *Marcas de revisión* del mismo panel fijan el aspecto del triángulo con el índice de
revisión: *Mostrar* lo oculta en todas partes (también donde el estilo de revisión pone uno),
*Color propio* le da un color propio en lugar del de las marcas del estilo y *Tamaño* su altura
(3,8 mm si no se cambia, 1,5 a 20 mm); las páginas, el resumen y las exportaciones lo siguen, y
`set_revision_marking` toma lo mismo como `marker`, `marker_color` y `marker_size`. Cada fila de
la lista de revisiones tiene *Editar fecha, autor y descripción*, que los corrige también en una
revisión liberada (su índice y las páginas que guarda se mantienen), y *Eliminar revisión*, que
quita tanto un borrador como una revisión liberada tras preguntar: las páginas que guardaba una
liberada se pierden, la revisión del proyecto vuelve a la última liberada que queda y los cambios
se marcan desde ella. Los comandos son `edit_revision` y `delete_revision`.

Un cambio que modificaría páginas liberadas (renombrar un dispositivo o un cable, un
identificador de la estructura, una celda de una tabla, un símbolo en una página, los códigos
de letras) no se rechaza sin más: el editor indica qué páginas están liberadas y ofrece iniciar
la revisión siguiente. Sí conserva el aspecto de las páginas liberadas (una página bloqueada
sin revisión recibe antes su instantánea), inicia la revisión siguiente como borrador,
desbloquea solo las páginas indicadas y hace el cambio, todo en un único paso de deshacer;
libere la revisión de nuevo al terminar. Las páginas que retiene un subproyecto están bloqueadas
por otra razón y nunca se desbloquean así. En la línea de comandos y en MCP, cada comando que
cambia el proyecto admite el parámetro `start_revision` para ese sí; sin él, el rechazo nombra
las páginas y el parámetro.

Lo que protege una liberación: la página con todo lo que contiene, los valores de las propiedades de la
página y de sus símbolos, y los datos de sus dispositivos y cables donde la página los muestra (una
propiedad colocada, el núcleo de un hilo). Lo que una página solo toma del resto del proyecto
sigue cambiando con él: el número de páginas, las referencias cruzadas, el cajetín, el marco y el
sello, las bibliotecas y las normas, el diseño del armario y los informes. Para conservar un
estado sin cambios, guarde el PDF exportado en la liberación. Dos comandos ponen un proyecto nuevo en
el lugar del abierto, también de sus páginas liberadas, y se pueden deshacer:
`generate_from_specification` y `generate_meter_cabinet`.

## Programas y agentes de IA

Las liberaciones y las aprobaciones de seguridad corresponden a una persona. Un script, un plugin o un agente de IA las prepara y
se rechaza cuando un paso completaría una, sea cual sea el comando:

- liberar una revisión, cambiar o eliminar una liberada, las aprobaciones y los aprobadores;
- aceptar un mensaje de una comprobación de seguridad (funciones de seguridad, cortocircuito, valores asignados de los
  embarrados y del conjunto);
- el inspector, quien ensaya, las respuestas OK y No conforme, los límites y la firma del informe de inspección, y
  cualquier cambio de un informe firmado;
- quitar una protección, y desbloquear páginas liberadas sin iniciar la revisión siguiente;
- los valores medidos de los que responde un inspector o quien ensaya, y quién aprobó una página o el proyecto en el cajetín;
- incorporar una rama que traiga algo de esto.

Un programa puede iniciar la revisión siguiente como borrador cuando hay una liberada, rellenar los valores medidos y proponer un
cambio de los ajustes de comprobación o la aceptación de un mensaje con `suggest_check_change`. Una persona confirma o descarta la
propuesta en los *Ajustes de comprobación*.

*Ajustes de comprobación › Programas y agentes de IA* fija lo que los programas pueden cambiar en los ajustes de comprobación: todo
(lo predeterminado), solo propuestas para las comprobaciones de seguridad, un nivel de prestaciones requerido más bajo o una función de seguridad eliminada
y los conjuntos de reglas, o solo propuestas. Cuando un programa baja ese nivel, los mensajes aceptados de esa función vuelven a contar. Un programa no
puede cambiar este ajuste. Cada cambio de un programa queda registrado con la fecha, el programa y el valor anterior; el panel
*Revisiones* enumera los hechos desde la última liberación junto al botón que libera y muestra siempre el ajuste vigente. Se guarda en el
proyecto; una versión anterior de OpenECraft que guarda el proyecto lo restablece al valor predeterminado.

Antes de una liberación, una persona ve qué comprobaciones de seguridad están desactivadas o rebajadas en ese momento, con el número
de sus mensajes, sea quien sea quien las cambió y cuando: en el panel *Revisiones*, en la pregunta que inicia la revisión siguiente
y en la pregunta en un terminal. Una comprobación desactivada sigue así después de la liberación y se nombra de nuevo antes de la
siguiente.

El ajuste no abarca los datos con los que trabajan las comprobaciones de seguridad: la alimentación, los canales de una función de
seguridad, los valores asignados declarados de un armario. Un programa siempre puede introducirlos; cada cambio queda registrado y
se enumera con los demás. Los cambios de los datos de artículo (el poder de corte, por ejemplo) no se registran. Cuando el proyecto da más tarde otros veredictos o límites que al firmar un informe de inspección, el
informe muestra la firma como *Desactualizado*.

Antes de fusionar una rama, el panel *Ramas del proyecto* enumera las liberaciones y aprobaciones que trae, con sus nombres y fechas. No puede
saber qué programa las escribió. Por MCP un agente tampoco sobrescribe otro proyecto existente, y repara una carpeta de proyecto solo con archivos tal como se guardaron por última vez: una copia anterior traería de vuelta lo que una persona cambió desde entonces. Un agente de IA con un shell puede ejecutar git o `merge_project_file` por sí mismo; el rechazo solo vale para MCP. Un esquema de comprobación cuyo archivo cambia otro programa se incorpora y queda registrado mientras
el proyecto está abierto; uno cambiado mientras estaba cerrado se nombra en el panel *Revisiones*. Una biblioteca maestra que
el proyecto sigue queda registrada del mismo modo.

Una edición en el editor cuenta como de una persona, salvo que la haga un plugin o un script guardado. La pregunta en
un terminal protege de descuidos y de agentes corrientes, no de alguien con un terminal propio. El programa tampoco puede saber
quién maneja el ratón o cambió un archivo del proyecto fuera de él.

## Flujo de liberación

Con aprobadores definidos (*Datos de proyecto › Revisiones… › Flujo de
aprobación*: nombres de usuario y el número de aprobaciones necesarias) una revisión
nueva empieza como borrador, se envía a revisión, los aprobadores la aprueban o la
rechazan (queda registrado con usuario, fecha y nota) y se libera una vez aprobada. Las
páginas modificadas de cualquier modo después del envío bloquean la liberación hasta que
la revisión se envía de nuevo (las aprobaciones anteriores quedan sin efecto).

## Puntos de control y comparación / fusión

Una revisión liberada guarda el proyecto completo tal como estaba al liberarla (páginas,
dispositivos, artículos, cables, diseño del armario, ajustes). Un punto de control también lo
guarda sin liberar nada: figura con las revisiones, pero no bloquea páginas ni toma un índice de
revisión. *Datos de proyecto › Comparar y puntos de control…* crea y elimina puntos de control y
compara el proyecto con una revisión, con un punto de control o con otro archivo de proyecto:
páginas añadidas / eliminadas / modificadas (con los elementos modificados), dispositivos,
artículos, potenciales, cables, mazos, envolventes, regleteros, conectores, tarjetas de PLC y
secciones de ajustes. Las diferencias seleccionadas se adoptan. Un proyecto de una versión
anterior se convierte al abrirlo: la línea base que guardó una liberación pasa a ser el proyecto
de su revisión, una línea base guardada a mano un punto de control. En la línea de comandos y en
MCP, el comando `checkpoint` crea un punto de control y, con `discard`, lo elimina.

Los comandos `compare_projects` y `verify_incoming` (línea de comandos, MCP, la pestaña
Plugins; el parámetro `revision` nombra una revisión o un punto de control, `baseline` es su
nombre anterior) enumeran los cambios objeto por objeto, por el ID de cada objeto: añadidos,
eliminados, cambiados y movidos, con cada propiedad cambiada y su valor antiguo y nuevo; un
dispositivo renombrado está cambiado, no eliminado y añadido. `verify_incoming` verifica un
proyecto entrante frente a una referencia (una revisión, un punto de control u otro proyecto) sin cambiar
ninguno de los dos: sus cambios, la comprobación de datos, los hallazgos de las
comprobaciones que la referencia no tiene y las reglas de planificación incumplidas.

Dos proyectos sin historia común no tienen ningún ID en común. Con el parámetro `scheme` en
`standard`, ambos comandos emparejan páginas, dispositivos, símbolos, cables y artículos por los
ID que otro sistema dio a ambos y después por nombre, identificador, designación y número. Los
objetos que no se pueden distinguir figuran como ambiguos, no como añadidos o eliminados. Los
hallazgos de las comprobaciones se siguen reconociendo por los ID: entre proyectos así,
`verify_incoming` da casi todos como nuevos.

Un proyecto puede guardar esquemas de comparación propios, elementos de biblioteca que también
puede contener una norma: `set_comparison_scheme` fija para cada tipo de objeto las claves de
emparejamiento (formatos, probados en orden) y las propiedades comparadas, o elimina un esquema;
`list_comparison_schemes` lista los que puede nombrar `scheme`.

Un *conjunto de esquemas* nombra un esquema de cada tipo: un esquema de comprobación, uno de comparación, uno de
importación, uno de marcado, un estilo de revisión y un esquema de numeración del índice de revisión. Usarlo los establece
todos en un solo paso de deshacer, por ejemplo para una entrega a un proveedor; un tipo que no nombra conserva su esquema,
y si falta un esquema no cambia nada. Los conjuntos se crean y se usan en *Datos maestros › Esquemas* o con
`set_workflow_bundle`, `use_workflow_bundle` y `list_workflow_bundles`. Otro proyecto se compara entonces, y una lista de
dispositivos se importa, según el esquema del conjunto, salvo que elija otro. Un conjunto tomado de una biblioteca de
empresa trae los esquemas que nombra.

En la ventana de comparación, *Emparejar objetos por* elige entre el ID y un esquema de comparación. Con un esquema,
la ventana indica también cuántos objetos de cada tipo se emparejaron y lista aquellos cuya clave no es única. Entonces
no se puede adoptar nada, porque eso va por los ID. El esquema se lee del proyecto abierto.
Una revisión o un punto de control se compara por el ID al elegirlo. Si una comparación termina antes de tiempo, la
ventana indica que la lista no está completa.

En un proyecto de una carpeta de proyecto, `list_deletions` (línea de comandos, MCP) nombra, según
el historial de la carpeta, quién eliminó los objetos que una revisión o un punto de control aún
tiene, y cuándo.
La ventana de comparación muestra lo mismo junto a cada objeto eliminado en cuanto se guardan los cambios.
Si una parte del historial está dañada, la ventana indica que los nombres son inciertos.

Al comparar con un archivo de proyecto, la ventana ofrece *Comprobar el proyecto del archivo*: comprueba ese proyecto como
`verify_incoming`, con el proyecto abierto como referencia y sin cambiar ninguno de los dos.
Si los proyectos no tienen ningún ID en común, los avisos de comprobación no se comparan: se listan todos los del archivo.

## Revisión: comentarios y marcado en rojo

Comentarios en una posición de la página con estado (abierto, en
curso, resuelto, rechazado), autor, fecha y respuestas; marcado redline (por modificar) y
greenline (modificado conforme a obra) como línea, rectángulo, nube de revisión o texto.
Se dibujan en una capa propia (se muestra en pantalla, no en las exportaciones), se
enumeran en la pestaña *Comentarios* del navegador y se pueden añadir a páginas liberadas
y a páginas que otro usuario tiene bloqueadas. En el servidor de proyectos se fusionan
registro por registro, sin bloqueos.
Los **comentarios PDF** que un revisor ha hecho en una exportación PDF (Acrobat u otro
visor: notas, cuadros de texto, resaltados, formas, respuestas) se importan en la capa de
comentarios (*Comentarios › Importar comentarios PDF…*, comando `import_pdf_comments`);
los rectángulos y las líneas se convierten además en marcado redline, y los comentarios
importados anteriormente se omiten. Un comentario va a la página en la que se hizo, también si solo se
exportaron algunas páginas, o si desde entonces se movieron páginas.

El nombre de los comentarios, respuestas, marcas, aprobaciones y revisiones nuevas, que
también se compara con los aprobadores, es un nombre que el servidor de proyectos conoce
(el usuario del proyecto compartido abierto, también con la sesión caducada, el
llamante que nombra un servidor detrás de Cloudflare Access, el usuario con la sesión
iniciada, un nombre de usuario escrito para el servidor); sin él, el nombre de *Ajustes ›
General* (también el creador de un proyecto nuevo), si no, el nombre de la cuenta de este
equipo o el creador del proyecto. Un nombre fijado allí cambia el nombre con el que se
comprueban las aprobaciones.

## Solicitudes de cambio

Solicitudes procedentes de dentro o de fuera del proyecto (número, título,
descripción, solicitante, origen, prioridad, estado, páginas y dispositivos afectados,
revisión que la implementa) con comentarios vinculados (*Datos de proyecto › Solicitudes de cambio…*). Intercambio
con otros sistemas como CSV (`Number;Title;Description;Requester;Origin;Date;Priority;
Status;Pages;Devices;Revision`) o JSON; la importación actualiza las solicitudes con un número conocido.

## Ramas del proyecto

*Ramas del proyecto* (junto a *Comparar y puntos de control*) mantiene los cambios aparte de una carpeta de proyecto hasta que se revisan:
*Nueva rama* crea una rama del proyecto tal como está, *Mostrar* la edita mientras el proyecto espera sin cambios,
*Revisar los cambios* muestra la rama y lista en la comparación lo que cambió desde su inicio, y, de vuelta en el
proyecto, *Fusionar* lleva sus cambios al
proyecto como un solo paso de deshacer, con las mismas reglas que el controlador de fusión de git. Donde la rama y el
proyecto cambiaron el mismo valor, la fusión se detiene y lista los archivos: elija para cada uno *Conservar los del
proyecto* o *Tomar los de la rama* y vuelva a fusionar. Una rama conserva su inicio tras la fusión: fusionarla por
segunda vez trae de vuelta lo que el proyecto cambió o eliminó desde entonces, por eso se pregunta antes; para seguir
trabajando, cree una rama nueva. El título y la barra de estado nombran la rama mostrada. Las ramas se guardan en `branches/` de la carpeta, no en git;
la línea de comandos y MCP tienen las mismas funciones (`branch_create` y las demás), y un agente de IA puede
mantenerse en una rama propia (`OPENECRAFT_MCP_BRANCH`).

*Tomar los cambios del proyecto*, en la rama mostrada, lleva a la rama como un solo paso de deshacer de la rama lo que el proyecto
cambió desde entonces. Donde ambos cambiaron el mismo valor, lista los archivos como la fusión; elija un lado para cada uno y luego
*Tomar con estos lados*. La rama parte entonces del proyecto tal como está: *Revisar los cambios* muestra solo sus propios cambios, y
lo decidido no se vuelve a preguntar ni en la siguiente actualización ni en la fusión. El proyecto se toma tal como lo
contiene su carpeta, sin lo que otro programa aún no ha guardado allí. Una rama ya fusionada no toma los cambios del proyecto,
porque deshacer la fusión perdería entonces su trabajo: cree una rama nueva o deshaga primero la fusión.
Deshacerla no basta si el propio proyecto cambió un valor que también cambió la rama: cree entonces una rama nueva.

**Una rama de una sección de trabajo** entrega una parte del proyecto a una persona: elija la sección junto al nombre de la rama
nueva (*Todo el proyecto* no limita nada). La rama solo puede cambiar esa sección, y el proyecto deja la sección como está hasta
que se fusione la rama; ambos rechazan cualquier otro cambio e indican el motivo.

- **Los objetos quedan fijados** al crear la rama: las páginas, dispositivos y cables que la sección contiene entonces, sin las
  páginas de informe. Cambiar o eliminar la sección en el proyecto no cambia nada para la rama. Las páginas, los dispositivos y
  los cables nuevos tiene que seleccionarlos el filtro tal como era, o estar en una página de la rama.
- **En el límite:** en una página de la sección se puede mover y conectar todo lo dibujado, también el contacto de un dispositivo
  de fuera, pero allí no se añade, elimina ni renombra tal dispositivo. Renombrar un dispositivo de la sección llega a sus
  símbolos en las páginas de fuera.
- **Lo que no se puede cambiar se muestra** antes de que se rechace un cambio: una página de fuera de la sección en la rama, o una
  página de la sección retenida en el proyecto, lleva 🔒 en su pestaña y en la lista de páginas y es de solo lectura; la página y
  sus *Propiedades* nombran la sección, en el proyecto también la rama que la retiene. En una página así, los textos de un
  dispositivo que aún puede cambiar siguen editables en *Propiedades*; en una página sin marca, *Propiedades* nombra el
  dispositivo retenido.
- **Las listas junto a las páginas** marcan lo mismo con 🔒 y el motivo: un dispositivo, un cable o una fila de *Editar en tabla* de
  los que algo está retenido, con los comandos y celdas que se rechazarían desactivados, y en una rama o con derechos sobre una
  sección, los artículos del proyecto y el diseño del armario en su conjunto. *Rellenar* y *Reemplazar* en la tabla y un
  reemplazo de símbolos en todo el proyecto omiten lo retenido y dicen antes cuántos y por qué;
  lo mismo un archivo CSV o Excel leído en una tabla, *Copiar en el proyecto y editar las N colocaciones* y una actualización de
  cajas de macro.
- **Regletas de bornes, Conectores, PLC y No colocados** desactivan, con el motivo, lo que se rechazaría: los puentes y ajustes de
  una regleta, un borne o un pin que no se puede mover, una tarjeta, su byte inicial y sus puntos. Los potenciales, el hardware
  PLC y los símbolos del proyecto son de solo lectura en su conjunto en una rama y con derechos sobre una sección.
- **Los cambios del proyecto desde entonces** llegan a la rama con *Tomar los cambios del proyecto*: lo de fuera de la sección se toma
  tal como está, lo de dentro se fusiona. La rama conserva sus objetos y los que creó. Lo que el proyecto añadió entretanto a la
  sección queda de solo lectura en la rama, porque el proyecto no lo retiene, y los objetos nuevos siguen el filtro tal como lo
  tiene ahora el proyecto.
- **Identificadores y números:** los identificadores automáticos siguen a partir del proyecto tal como era al crear la rama. Si el
  proyecto dio entretanto el mismo identificador a un dispositivo propio, la fusión y *Tomar los cambios del proyecto* lo nombran: renombre uno de los dos.
- **Los datos de todo el proyecto** (artículos, formularios, ajustes, disposición del armario, comentarios) se rechazan en la rama:
  añada un artículo nuevo al proyecto y tome después los cambios del proyecto. Las páginas de informe siguen de nuevo tras la fusión.
- **Dos ramas** no pueden retener secciones que compartan un objeto. Una rama de todo el proyecto puede cambiar una sección
  retenida, pero ese cambio solo se fusiona cuando la sección se ha devuelto.
- *Liberar la sección* devuelve la sección sin fusionar. La rama se queda y aún se puede fusionar, con conflictos donde ambos lados
  cambiaron un valor, mientras ninguna otra rama retenga la sección. Descartar la rama también la libera.
- La fusión y la devolución de la sección son un solo paso de deshacer.

## Git

*Git* (junto a *Ramas del proyecto*, solo escritorio) muestra el estado del repositorio git en el que está una carpeta de
proyecto o un proyecto dividido: su rama, cuántos commits va por delante y por detrás de su rama upstream (según el
último fetch), una fusión o un rebase en curso, y los cambios desde el último commit por página y objeto en lugar de
archivos. Un clic en un objeto lleva a él, un clic en sus propiedades cambiadas muestra los valores anteriores y nuevos en
la comparación, y *Comparar con el último commit* los muestra todos allí. El panel vuelve a leer el estado tras cada
escritura de la carpeta, cuando el editor recibe el foco y con *Actualizar*. Leer no cambia nada.

*Imágenes de páginas* en el panel compara dos commits o ramas: elija o escriba las dos revisiones en *Antes* y *Después* y
haga clic en *Comparar*. La lista nombra las páginas que se ven distintas, también por el cambio de un aparato o de un
cajetín, y las nuevas y las eliminadas. Un clic en una la muestra antes y después, lado a lado: la rueda del ratón amplía y
arrastrar mueve las dos imágenes a la vez. Los dos estados se comparan tal como están en los commits, sin los cambios que
no están en ninguno. *Cancelar* termina una comparación larga.

*Historial* en el panel muestra los cambios de una página o de un dispositivo, el más reciente primero, con su hora y su autor, bajo
el commit que los trajo: los del dispositivo seleccionado en el editor o, si no hay ninguno, los de la página que muestra. *Tomar
la selección* pasa a lo que está seleccionado ahora, y *Elegir* ofrece todas las páginas y dispositivos, también los eliminados
desde entonces. Los cambios de un dispositivo son los de sus datos, su nombre y todas sus funciones, en cualquier página y con
cualquier designación que tuvieran. Un clic en un commit abre *Imágenes de páginas* con él y el commit anterior. Un cambio sin
commit aparece bajo *Todavía en ningún commit*. La lista viene de la carpeta `history/` del proyecto: lo que se dibujó antes de que
existiera, o lo que eliminó una limpieza, no está en ella, y un cambio de una tabla del proyecto (cables, regletas de bornes, tarjetas
PLC, diseño del armario) no aparece bajo un dispositivo. En un clon sin todos los commits el panel dice dónde no puede
determinar el commit; no se descarga nada. Sin repositorio git los cambios se muestran sin commits.

*Configurar el repositorio* en el panel (o *Configurar git* junto a *Git*, que lo muestra) crea un repositorio en la carpeta
del proyecto donde no lo hay y registra en él lo que OpenECraft necesita: el controlador de fusión, las rutas largas en
Windows, un hook que comprueba cada fusión (`post-merge`) y otro que escribe los últimos cambios del editor en los archivos
antes de un commit (`pre-commit`). Un hook ya presente se conserva, y el panel muestra la línea que añadirle. Con la
casilla del workflow de GitHub escribe también `.github/workflows/openecraft.yml`, que comprueba el proyecto en cada pull
request. No se hace ningún commit, y ejecutarlo de nuevo no cambia nada.

*Hacer commit* en el panel (o *Commit en git* junto a *Git*) hace un commit de los cambios del proyecto con un mensaje
propuesto a partir de ellos, que puede cambiar. Los archivos que no son del proyecto tienen una casilla en la lista y solo
entran en el commit si está marcada; `.gitattributes`, `.gitignore` y el workflow lo están desde el principio. Lo que se
preparó con git y no está marcado sigue preparado. Primero se escriben en los archivos los últimos cambios del editor, y los
archivos se comprueban como con `check_files`: uno dañado impide el commit. Cuando un hook lo rechaza, se muestra su mensaje y
no se pierde nada. Mientras tanto puede seguir trabajando; lo que cambie entonces queda para el siguiente commit. *Cancelar*
detiene un hook que no termina. Cuando git todavía no conoce un nombre y un correo electrónico, el panel los pide y los guarda
en los ajustes de este repositorio. Durante una fusión o un rebase, y sin rama, el panel no hace ningún commit y dice por
qué. No se envía nada.

*Fetch*, *Pull* y *Push* en el panel (o *Pull y push* junto a *Git*) intercambian los commits de la rama con su remoto. *Fetch*
no cambia ningún archivo: después el panel indica cuánto está por detrás la rama. *Pull* fusiona los commits de la rama upstream
y nunca hace rebase; haga primero el commit de sus cambios, porque un pull con cambios sin commit se rechaza. Cuando ambos lados
tienen commits, el panel los comprueba primero como `merge_check` y muestra lo que cambiaron ambos: siga con *Fusionar de todos
modos* o deje todo como está con *Cancelar*. Cuando dos copias de trabajo usan un mismo número de cliente, *Dar un número nuevo a
esta copia de trabajo* lo arregla; haga el commit y repita el pull. Siga trabajando durante un pull: sus cambios se vuelven a
hacer sobre los archivos recibidos. *Push* nunca reemplaza commits de otros: cuando el remoto tiene alguno que le falta, el panel
ofrece el pull. El primer push de una rama define su rama upstream, y con varios remotos usted elige uno. git inicia sesión como
en el resto de este equipo (asistente de credenciales, agente SSH); nada pregunta en un terminal, y *Cancelar* termina un
servidor que no responde.
Si un repositorio aún no tiene remoto, cree uno vacío en GitHub o en otro servidor, escriba su dirección en el panel y haga clic
en *Añadir el remoto*. *Cambiar la dirección* la corrige mientras no se haya enviado ni obtenido nada; después use
`git remote set-url`.

Una fusión con conflictos sigue en curso: el panel lista los archivos, que conservan por ahora el lado de su rama, y sus cambios
se conservan sin escribirse en los archivos. Para cada valor que cambiaron los dos lados muestra el objeto, la propiedad, el
valor anterior y los de las dos ramas: elija un lado para cada uno y *Terminar la fusión* escribe los archivos, comprueba el proyecto
y hace el commit. Lo que cambió un solo lado se fusiona sin preguntar. Con una página o un objeto que un lado eliminó y el otro cambió,
usted elige si se queda: sus valores de propiedades, los datos de su dispositivo y su estructura vuelven con él. Cuando los dos lados dieron una designación o un número a objetos distintos, el panel muestra primero en qué
se convierte cada uno o por qué se queda. Un archivo que no es del proyecto se deja a git (`git add`) y hay que resolverlo
primero; los lados elegidos se conservan. Un hook que rechaza el commit no cambia nada, y su elección se conserva. *Deshacer la fusión* deja los archivos y la rama
como antes, también después de elegir; o termine la fusión con git, y sus cambios van en el siguiente commit. Un proyecto que abra
durante una fusión también retiene sus cambios, pero uno con marcas de conflicto de git en sus archivos no se abre: deshaga esa fusión
con `git merge --abort`. Una fusión iniciada fuera del panel con el proyecto abierto no retiene nada. Un rebase o un cherry-pick se deja
a git. El pull de un proyecto dividido se hace igual; cuando otro programa tiene abierta la carpeta del proyecto, haga el pull allí.
Un pull que cambia archivos de otro proyecto abierto en el editor se rechaza: cierre primero ese proyecto.

*Ramas del repositorio* en el panel (o *Ramas de git* junto a *Git*) lista las ramas de git. *Crear rama* crea una a partir del
commit actual y se lleva sus cambios. *Cambiar a ella* muestra el proyecto tal como lo tiene la otra rama, con los pasos de
deshacer de esa rama. Haga primero el commit de sus cambios: con cambios sin commit, el cambio de rama se rechaza y ofrece
*Primero hacer commit*. Una rama que solo tiene el remoto se crea en este equipo; una activa en otro árbol de trabajo se queda
allí. Lo que edite mientras git trabaja se vuelve a hacer sobre la nueva rama. El cambio también se rechaza cuando la otra rama no
tiene el proyecto en el mismo lugar, cuando cambia archivos de otro proyecto abierto en el editor, o mientras otro programa trabaja en el proyecto. *Eliminar* solo quita una rama cuyos commits
están fusionados y deja la del remoto.

*Árboles de trabajo para agentes* en el panel da a un agente de IA una rama en una carpeta propia, mientras su proyecto sigue
abierto como está. *Crear árbol de trabajo* crea la rama a partir del commit actual en una carpeta nueva junto al repositorio; los
cambios sin commit se quedan con usted. *Copiar la carpeta* copia la carpeta del proyecto que está allí: désela al servidor MCP del
agente como `OPENECRAFT_MCP_ROOT` ([línea de comandos](../command-line.md)). Cada árbol de trabajo crea sus objetos con un número de
cliente propio, así que nada se numera dos veces cuando se fusiona la rama. *Quitar* borra la carpeta y conserva la rama, y se
rechaza mientras la carpeta tenga cambios sin commit, ediciones no escritas en sus archivos, archivos que git ignora o un programa
que tenga abierto el proyecto. Un proyecto dividido no tiene bloqueo: no se puede saber si otro programa tiene uno abierto
allí; ciérrelo allí primero.

*Clonar repositorio git…* en *Archivo › Abrir proyecto* (solo escritorio) trae el proyecto de un repositorio a este equipo: indique su
dirección, la carpeta a la que va y, si quiere, otro nombre para la carpeta nueva. La dirección empieza por `https://` o `ssh://`, o
es de la forma `user@server:path`; una con contraseña se rechaza, pues git inicia sesión como en el resto del equipo. Nunca se
escribe en una carpeta que ya existe, y un clon que falla o que usted termina con *Cancelar* no deja nada. El proyecto del clon se
abre, también uno en una subcarpeta; con varios, usted elige, y sin ninguno la carpeta se queda como está. No se ejecuta nada de lo
que trae el repositorio, y los submódulos no se obtienen. Después el panel Git ofrece *Configurar el repositorio*, porque el
controlador de fusión y los hooks son propios de cada equipo.

*Pull request en GitHub* en el panel (o *Pull request* junto a *Git*) muestra el pull request abierto de la rama con sus
comprobaciones y la lista de las páginas cambiadas, que escribe el workflow de GitHub del proyecto, con enlaces a GitHub. Si no hay
ninguno, indique un título, un texto y la rama en la que fusionar, y *Crear el pull request* lo crea. Una rama que aún no está en
GitHub, o a la que le faltan commits allí, necesita primero *Hacer push de la rama*: nada se envía por sí solo. Los
commits que solo tiene GitHub necesitan primero un pull. En la rama
predeterminada el panel pide una rama propia, y desde un fork el pull request va al repositorio del que se hizo el fork. Para ello se
usa `gh`, el programa de línea de comandos de GitHub, con su propio inicio de sesión (`gh auth login`). Sin él, el panel hace push de
la rama y abre la página de GitHub para el pull request. Con otro servidor que no sea github.com funciona todo menos el pull request.

El panel usa el git instalado en el equipo y lo dice cuando no hay ninguno. Los ajustes y hooks de un repositorio pueden
nombrar programas, y una carpeta de otra persona puede traerlos. El panel no ejecuta ninguno antes de que usted lo permita:
los lista antes de la configuración y de un commit, y en lugar del estado donde git necesitaría uno para leer los cambios (un filtro).
También se lista un remoto en una carpeta, aunque sea compartida: git ejecuta sus hooks en su equipo.
*Permitir estos programas* se recuerda en este equipo para este repositorio, y se le pregunta de nuevo cuando cambian.
Cuando los hooks están entre los archivos del repositorio y un pull trae otros, el panel pregunta antes de que se ejecute
alguno, y no trae nada hasta que usted los permita.
El mismo estado para scripts y agentes de IA: `git_status`
([línea de comandos](../command-line.md)).
