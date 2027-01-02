# Plugins

OpenECraft se amplía mediante el crate `openecraft-api`. Un plugin añade

| Extensión | Qué es | Editor | Línea de comandos / MCP |
| --- | --- | --- | --- |
| Comando | función sobre el proyecto con parámetros tipados, devuelve JSON | panel *Comandos de plugin* (pestaña *Plugins*: cada comando por plugin con una búsqueda; favoritos, en el orden que les dan *Subir* / *Bajar* en el panel, comandos usados recientemente y un menú por plugin externo en la pestaña; un formulario para los parámetros, cuyos parámetros obligatorios `page`, `id` e `ids` rellenan la página mostrada y su selección; las propiedades de un símbolo muestran su id de elemento) y la búsqueda de comandos | un comando / una herramienta propios |
| Comprobación | añade incidencias a la comprobación del proyecto | panel *Mensajes* | `check` |
| Informe | tabla generada a partir del proyecto, o una que depende del proyecto (`reg.report_source(…)`), o un paso de código de definiciones de informe (`reg.report_step(…)`) | panel *Informes*, páginas de informe y bloques de informes | `report --kind <name>` |
| Exportador | archivo generado a partir del proyecto | *Archivo › Exportación* | `export --format <name>` |
| Importador | archivo de proyecto de otro programa, leído como proyecto nuevo | *Archivo › Importación › Importar proyecto de otro programa…* y *Archivo › Abrir* | `import_project` |
| Merger | archivo de otro sistema cuyos registros se importan en el proyecto abierto, mostrados primero como propuesta | *Archivo › Importación › Importar en el proyecto abierto* | `import_into` |
| Instrucción | tarea para un asistente de IA, escrita a partir del proyecto y sus parámetros | `/name` en el panel *Asistente de IA* | `list_prompts`, `get_prompt`; MCP `prompts/list`, `prompts/get` |
| Botón de la cinta de opciones | botón con un título en un grupo que inicia un comando del mismo plugin (`Registry::ribbon_button`) | pestaña *Plugins* | listado por `plugins` |

Un importador lee los bytes de un archivo y responde con un proyecto propio y, en
frases, con lo que el archivo contiene y el proyecto no (`Registry::importer`, con las
extensiones de archivo que lee); las interfaces lo eligen por la extensión del archivo.
Los parámetros de un importador (`Registry::importer_with`) son lo que el usuario puede
elegir: el editor los pide antes de la importación, la línea de comandos los toma como
`--options`. Un importador puede decir además lo que hay que saber de un archivo antes
de importarlo (`Registry::notes`): el editor muestra estas frases sobre los parámetros,
la línea de comandos con `import_project --inspect`. Un importador que declara un parámetro opcional `manufacturers` de
tipo `object` recibe en él los fabricantes modificados de la base de datos de artículos en uso
(`{ "ACME": "Acme Controls", "GE": null }`); a nadie se le pregunta por él. El plugin integrado
`project_imports` lee los proyectos de Elektroplanung (`.epr`), las exportaciones de proyecto de EPLAN
(`.epj`) y los dibujos de Visio (`.vsdx`, `.vdx`); con `.epr` nombra también las hojas que no caben en su página.

Un merger (`Registry::merger`) lee un archivo de otro sistema en registros (`interchange::Incoming`: el sistema y, por registro, su ID externo, su clave y sus campos) y nunca escribe. El host asigna cada registro a un objeto del proyecto abierto, primero por la clave externa del sistema, luego por su clave (la designación de dispositivo), si no es nuevo; un registro que coincide de más de una manera se lista como ambiguo, nunca se adivina. `import_into` muestra la propuesta (añadido, cambiado con el valor antiguo y el nuevo, sin cambios, ambiguo) y con `dry_run` false la hace un solo paso de deshacer que también guarda las claves externas de los objetos nuevos. El plugin integrado `project_imports` tiene `device_list`, una lista de dispositivos en CSV (columnas `tag`, `id`, `description`, `part`). Solo se asignan dispositivos: un registro de otro `kind` se lista como ambiguo. Un merger de un plugin integrado o compilado que importa otros objetos compara él mismo el archivo (`Registry::own_merger`): hace la propuesta a partir del proyecto, su análisis, el archivo y los parámetros, y aplica las filas elegidas de ella (`Proposal::ticked` nombra las filas marcadas al principio, `eplan_symbols` de `project_imports` lee así los símbolos de una biblioteca de símbolos de EPLAN); un valor marcado como conflicto (cambiado en ambos lados desde el último intercambio) se mantiene salvo que `import_into` reciba `overwrite`. Así registra el plugin `integration` sus conectores (`erp`, `pdm`, `plm`, `ecad`, `mcad`, `procurement`, `wiring_machine`, `kicad`, `freecad`, con los parámetros `profile` y `date`). Sin `merger`, lee un archivo la primera importación que lee registros, si no la única que lo lee; si son varios conectores, `import_into` los nombra y la vista previa ofrece la elección. Un esquema de importación del proyecto (`set_import_scheme`, `list_import_schemes`, `remove_import_scheme`; *Esquema de importación* en la vista previa) lee un archivo cuyas columnas tienen otros nombres: la columna de la clave, del ID externo y de cada campo, cada una con una conversión, una expresión del lenguaje de formato sobre el `value` de la columna (`upper(trim(value))`, `"-" & value`, `regex_replace(value, "^=A1", "")`; un valor vacío queda vacío; los pasos de versiones anteriores como `trim|upper|prefix:-` se convierten en la expresión al leer el esquema; un campo cuya conversión no se puede leer o falla se lista con el estado `invalid` y su `error` y se omite, una columna de clave o de ID con una conversión así detiene la importación), y qué ocurre con un objeto con una clave del sistema que el archivo ya no nombra (`leave`; `mark`: listado; `delete`: propuesto para eliminar, eliminado solo si se elige); `import_into` lo toma como `scheme`. Un merger guarda cada columna de un registro tal como la nombra el archivo en `source`, que lee un esquema. Las mismas filas describen dos importaciones integradas que no son mergers: `import_integration` (ERP, PDM, PLM) responde con ellas en `rows` (un registro que no coincide con nada es ambiguo) y guarda los números de documento de las páginas que cambia como claves externas del conector, de modo que una página renombrada entretanto se encuentra por su número; `import_automationml` con `dry_run` responde con una propuesta cuyo `whole` es true (se aplica completa: estaciones, sistemas de bus, módulos) y guarda el ID de cada módulo como clave externa del sistema `automationml`, de modo que se vuelve a encontrar una tarjeta cuya designación de dispositivo cambió. Un proyecto tiene un ID propio (`ProjectInfo::id`, que recibe cada proyecto nuevo; un proyecto de una versión anterior no lo tiene): el GUID de un objeto en los archivos de intercambio se deriva de él y del ID del objeto (`objectid::guid`, `Project::guid`), por lo que se mantiene cuando el objeto se renombra, y la importación encuentra el objeto por él sin guardar una clave (`objectid::object_of_guid`), también si se ha borrado entretanto (listado como ambiguo). Una carpeta de proyecto tiene el ID de su proyecto (una carpeta de una versión anterior, cuyo proyecto tiene otro ID, deja al proyecto el suyo, de modo que los archivos de intercambio escritos antes conservan sus GUID); *Guardar como…* en otro archivo, *Copiar proyecto* y *Nuevo ID de proyecto* dan al proyecto un nuevo ID, de modo que los GUID de la copia no son los del original, mientras que un clon, una copia de seguridad o una copia de trabajo los conserva. El sistema de estos ID es `openecraft` (`interchange::OWN`): el exportador `device_list` escribe la lista de equipos con ellos por defecto (`system` nombra otro sistema cuyas claves recibe el archivo, también en un perfil de exportación), de modo que una lista editada en otro lugar vuelve por el merger `device_list` con el sistema `openecraft`; la exportación AutomationML da a cada módulo el GUID de su equipo.

Una instrucción (`Registry::prompt`) es una tarea frecuente para un asistente de IA: su
texto, para el modelo y en inglés, se escribe a partir del proyecto y de los parámetros
que da el usuario. El plugin integrado `assistant_prompts` tiene `review_project`,
`fix_errors`, `explain_page`, `draw_circuit` y `suggest_parts`.

Los nombres van en snake_case y son únicos entre todos los plugins; los comandos no deben
tomar el nombre de una herramienta integrada. Los cambios que un comando hace en el
proyecto son un solo paso de deshacer: cada interfaz ejecuta un comando como una
transacción del registro de operaciones del proyecto (con el nombre del comando y la
interfaz), un comando que falla no cambia nada, y los ajustes que lo siguen (aparatos que
siguen los marcos de estructura y las regiones, prensaestopas) forman parte del mismo paso. El proyecto
que devuelve un plugin externo se registra como la diferencia con el proyecto recibido.
Un cambio que no puede ser un paso de deshacer (no encaja con el proyecto tal como se
confirmó por última vez) se rechaza: el comando falla y el proyecto queda como estaba.
Los comandos de cualquier plugin pueden ejecutarse en lote (la herramienta `batch`, `Plugins::run_batch`):
un solo paso para todos, con el análisis, las páginas de informe que siguen y la escritura de una
carpeta de proyecto una vez al final; si uno falla, se revierte todo el lote y el error indica su paso, contado desde 0.
Con `dry_run` (`output::preview_batch`) los comandos se ejecutan en una copia con un historial propio: el
proyecto y su historial quedan como estaban, y la respuesta lista los cambios de cada objeto (`changes`)
y las operaciones tipadas del paso (`ops`, `output::ops_json`); por encima de `output::PREVIEW_LIMIT` da solo los recuentos.

Un plugin de Rust puede registrar un comando con `reg.command_ctx(name, help, params, body)`
en lugar de `reg.command(…)`: el cuerpo recibe un `Ctx` (`project`, `set`, `create`,
`delete`, `edit`) en lugar de un `&mut Project`, y lo que cambia se registra como
operaciones tipadas, de modo que deshacer y rehacer conservan los ids de lo que el comando
creó, borró y movió. `Command` tiene un nuevo campo público `ctx` (`None` en los comandos
que registra `reg.command`; los comandos de plugins externos tienen uno) y lo construye el registro; el código que construye un literal `Command { … }`
debe añadirlo.
El tipo de tabla `builtin::Spec` y `builtin::add_commands` de `openecraft-api` se han
eliminado: un comando integrado es una entrada `CtxSpec` (`add_ctx_commands`).
`openecraft-cli plugins` lista los plugins cargados, *Herramientas › Gestionar plugins* en
el editor los activa y desactiva (el editor lo recuerda).

En *Plugins › Gestionar plugins*, introduzca una carpeta de plugin que contenga
`plugin.json`, o una carpeta superior cuyas subcarpetas contengan plugins, y haga clic en
*Cargar plugins*. El editor los carga para la sesión actual y recuerda las carpetas
utilizables para los inicios posteriores. Un plugin vecino que falla no impide recordar los
plugins que se cargaron.
`OPENECRAFT_PLUGINS` sigue disponible para la configuración basada en el entorno.

## Plugins de Rust

Los plugins integrados están en `crates/openecraft-api/src/builtin.rs` y sus submódulos y
se compilan en todas las interfaces (también en la versión web): las comprobaciones,
informes y exportaciones de proyecto de `openecraft-core`, estadísticas del proyecto,
comprobaciones del diseño del armario, fabricación del armario, ciclo de vida de los
artículos, y un plugin por área de comandos de proyecto (páginas, hojas, dibujo, cajas de
dispositivo, dispositivos, conectores, PLC, potenciales, ingeniería de procesos, esquemas
unifilares, tablas, ingeniería, electrotecnia, diseño del armario, salas, edificios, iluminación, bastidores de 19 pulgadas, tendido, cableado
de campo, cableado, mazos, integración, idiomas, elementos de biblioteca, estructura, regiones, propiedades, configurador,
bloques de informes, gestión del proyecto). Un área lista sus comandos en una tabla
`CTX_COMMANDS` de `CtxSpec` (`builtin/<area>.rs`), cuerpos que pasan por un `Ctx`; la línea de comandos y el servidor MCP los
ofrecen como herramientas junto a las herramientas de sesión de `cli/`. Las herramientas que una interfaz con
un proyecto abierto ejecuta ella misma, porque necesitan su historial de deshacer, su archivo o el
equipo (`undo`, `redo`, `project_info`, `set_project_info`, `assign_part`,
`add_title_block_image`, `batch`, `run_code`), se definen una sola vez en `openecraft_api::output::HOSTED`, y lo que
cambian en el proyecto es compartido; el servidor MCP y el asistente de IA del editor las ejecutan en el proyecto
abierto, cada cambio un paso de deshacer allí, y sus `find_tools` y `describe_tool` nombran las
herramientas del servidor sin interfaz que deja fuera, con el motivo. Las propias
comprobaciones del proyecto son entradas del registro de `openecraft_core::checks` (un
`Check` por área, con un nombre en snake_case), y las clases del registro, los parámetros y
las tablas se definen en
`openecraft_core::{ext, params, table}`. Un plugin implementa `Plugin`:

```rust
use openecraft_api::{param, Info, Kind, Plugin, Registry, Table, Text};
use openecraft_core::issue::{Issue, Severity};
use openecraft_i18n::tr_const;

pub struct Spares;

impl Plugin for Spares {
    fn info(&self) -> Info {
        Info { id: "spares".into(), name: Text::Borrowed(tr_const!("Spare parts")), version: "1.0".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("set_spares", tr_const!("Sets the spare quantity of a part"), vec![param("number", Kind::Str, tr_const!("Part number"))], |prj, args| {
            // change `prj`, return JSON
            Ok(serde_json::json!({ "part": args.req("number") }))
        })
        .check("spares_missing", tr_const!("Spare parts"), |prj, analysis| Ok(vec![Issue::plain(Severity::Info, "nothing missing", None)]))
        .report("spares", tr_const!("Spare parts"), |prj, analysis| Ok(Table::new([tr_const!("Part")])))
        .keywords(["IEC 60300-3-4", "Spares"])
        .exporter("spares_csv", tr_const!("Spare parts (CSV)"), "csv", |prj| Ok(String::new()));
        Ok(())
    }
}
```

`accepts` (tras un `exporter_with`) declara los caracteres que el destino del exportador
añadido en último lugar acepta en los nombres (`Charset`: `Charset::iec_identifier()` para
las variables de PLC, `with_max_len`). El exportador convierte sus nombres con
`charset::Names` y los devuelve con el archivo como `Exported { content, changed }`; el
editor muestra los nombres cambiados tras la exportación, `export` de la línea de comandos y
de MCP los lista en `changed`, y `list_exports` indica el `accepts` de cada exportador.

`own_languages` (tras un `exporter_with` con el parámetro `exporters::LANGUAGES`) declara que el último exportador
añadido escribe varios idiomas en un archivo, como la exportación a PDF. Cuando `languages` nombra alguno,
el anfitrión le entrega el proyecto tal como está escrito en lugar de traducirlo al idioma de la exportación;
`exporters::languages` lee los nombres y `translation::with_language` traduce a cada uno.

Un perfil de exportación del proyecto (`set_export_profile`, `list_export_profiles`,
`remove_export_profile`; en *Perfiles de exportación del proyecto* en Archivo › Exportar) es
una exportación con sus ajustes para un destino: el exportador, el idioma, los valores de
sus parámetros como texto y los caracteres que acepta el destino. `export` lo toma como
`profile` (los demás parámetros indicados tienen prioridad); un exportador con `accepts`
recibe entonces esos caracteres como parámetro `charset` (el JSON de `accepts`;
`interchange::charset_of`) y escribe sus nombres con ellos en lugar de los suyos. Los esquemas de
importación y los perfiles de exportación son elementos de biblioteca (`import_scheme`,
`export_profile`; `library/general/`): una sincronización de biblioteca los toma de la biblioteca
maestra de la empresa (`set_library_master`, `sync_library`), y en la línea de comandos `import_into` y
`export` también encuentran uno de la biblioteca maestra que le falta al proyecto (el del proyecto con el mismo nombre, el propio o el de una de sus normas, tiene prioridad). Una norma del proyecto también puede contenerlos. Una carpeta de un diseño anterior los guarda en su índice hasta el
siguiente guardado.
Un `style` o un `since` vacío del perfil cuenta (el estilo integrado, la última revisión liberada), una `page` vacía
significa todas las páginas también en el editor, que de lo contrario da la página abierta; las demás opciones sin valor
se omiten.

Las exportaciones de dibujos PDF, SVG, HTML, DXF y DWG admiten un marcado de revisión propio:
`style` (un estilo de revisión del proyecto por su nombre; vacío: el integrado) y `since` (la
revisión desde la que se marcan los cambios; vacío: la última liberada), los parámetros
`openecraft_core::exporters::{REVISION_STYLE, REVISION_SINCE}`. Un exportador de un plugin de
Rust que dibuja páginas añade ambos a sus parámetros y dibuja mediante `exporters::marked`, que
le da una copia del proyecto con ese marcado (`revision::set_marking`, que rechaza un nombre que
el proyecto no tiene) y un análisis con los cambios de la copia (`Analysis::with_changes`); sin
ellos recibe el proyecto y el análisis tal como son. El proyecto y la pantalla nunca cambian.
Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

`keywords` son términos de búsqueda adicionales del informe añadido en último lugar, sin
traducir: las normas que sigue y otros nombres. El panel *Informes*, `list_reports`
(`search`) y el sitio web encuentran un informe por cada palabra de la búsqueda en su
título tal como se muestra, en su nombre o en una palabra clave, sin distinguir mayúsculas,
espacios ni puntuación (`Report::matches`), de modo que `VDE 0100 600` encuentra el informe
de inspección y ensayo por `DIN VDE 0100-600`.

Los informes que dependen del proyecto vienen de `reg.report_source(|prj, _steps| …)`: una función que los da para el proyecto solicitado, listados tras los informes fijos por `Plugins::reports_of(&prj)` (y encontrados por `Plugins::report_of`) en el panel *Informes*, `list_reports`, `report --kind`, las páginas de informe, los bloques de informes y el sitio web. Un nombre que ya tiene un informe fijo se omite. El plugin integrado `project_reports` publica así las definiciones de informe del proyecto (`forms.report_defs`, hoja de ruta 3.20): `define_report` guarda una, `list_report_definitions` las lista y `delete_report` elimina una; una definición se ejecuta sobre el proyecto para el que se solicita, por lo que su tabla sigue cada cambio de la definición. Un plugin externo los ofrece con `"report_source": true` en su respuesta a `describe`: el host solicita entonces `list_reports`.

Una definición de informe puede terminar en un paso de código (`ReportDef::code`): `reg.report_step(name, title, |prj, an, table| …)` recibe la tabla de la definición y entrega la tabla mostrada, para lo que los formatos no pueden expresar (diagramas, cálculos). La fuente de informes de `project_reports` recibe los pasos de todos los plugins activados (`reg.report_source(|prj, steps| …)`), de modo que un paso de cualquier plugin sirve a las definiciones de todos los proyectos; una definición que nombra un paso que ningún plugin activado tiene, o cuyo paso falla, da una tabla que lo dice (`Table::failed`: sus bloques de informes conservan sus páginas), nunca la tabla sin el paso. Una fila con más valores que columnas se rechaza, una más corta se completa. `list_report_steps` lista los pasos. Un plugin externo los declara con `report_steps` en su respuesta a `describe` y responde a la solicitud `report_step`.

Un paso registrado con `reg.report_step` lee todo, de modo que la definición que lo nombra se calcula de nuevo en cada análisis. `reg.report_step_reads(name, title, &[Area::…], |rd, table| …)` declara lo que lee el paso: recibe la tabla y un `Reader` de esas áreas (`Layout`, `Parts`, `Pages`, `Rest`, `Netlist`, `Open`, `Connections`, `Index`, `Ends`, `Forms`, `Template`, `Info`, `Printing`, `Routing`, `Field`, `Wiring`, `OpenWires`, `DuctFill`, `Issues`), y la tabla de la definición se conserva mientras las áreas de la definición, las del paso y la definición sigan igual. Cada registro de un paso es otro para las consultas, de modo que un plugin cargado de nuevo nunca sirve una tabla de su paso anterior. `list_report_steps` da las áreas de un paso así como `reads`. Un plugin externo las declara con `reads` de un paso en `report_steps` (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`, como en los informes): la solicitud `report_step` lleva entonces el proyecto solo con esas áreas; sin `reads`, o con un nombre que el host no conoce, el paso lee todo. Una definición con un paso y nada más (sin columnas, formatos ni fila de total) no lista ningún objeto: el paso hace toda la tabla, y solo se leen las áreas del paso. Los informes integrados que los formatos no dan funcionan así; sus funciones son pasos con los nombres de los informes (`short_circuit`, `cable_diagram`), que también pueden nombrar las definiciones de un proyecto.

Las tablas de los informes son consultas (`openecraft_core::report_queries`): se conservan mientras el proyecto y el idioma no cambien. Un informe añadido con `reg.report(…)` lee todo, por lo que su tabla se recalcula con cada análisis, como antes. Un informe puede declarar lo que lee: `reg.report(…).reads(&[Area::Pages, Area::Rest, Area::Netlist], stamp, |rd| …)` (o `Report::reads` y `Report::areas` de uno integrado) da una función de un `Reader`, cuyo `view(&[Area::Pages, Area::Rest])` entrega el proyecto con solo esas áreas (el resto está vacío) y cuyos `netlist()`, `open()`, `connections()`, `index()`, `ends()`, `routing()` (el tendido 3D), `field()` (el plan de campo), `wiring()` (el cableado virtual del montaje), `open_wires()` (las conexiones que no pudo tender), `duct_fill()` (los niveles de llenado de las canaletas) e `issues()` (lo que encontraron las comprobaciones) entregan lo que el análisis derivó; su tabla se conserva entonces mientras esas áreas, el idioma y el `stamp` opcional (un número para lo que el informe lee además, como los modelos de dispositivos de la simulación) no cambien. La lectura de un área no declarada la nombra `Analysis::reports_undeclared`; las pruebas de los informes comprueban que no hay ninguna. Un informe cuyas funciones se crean de nuevo para cada proyecto (una fuente de informes) fija `Report::key`, un número para lo que calcula: las consultas lo reconocen entonces por ese número en lugar de por las direcciones de sus funciones, y su tabla se conserva de un análisis a otro. Una definición de informe sin paso de código declara así lo que lee: `Area::Pages`, `Area::Rest` y `Area::Info`, más las áreas del análisis que toma su raíz (`Area::Netlist` para redes y canales de PLC, `Area::Open` para mangueras y tubos, `Area::Index` para lazos PCT, `Area::Index` y `Area::Connections` para marcadores y puntos de conexión, `Area::Connections` para conexiones, bornes, pines de conector y núcleos de cable, `Area::Routing` para rutas y haces, `Area::Field` para cables de campo, `Area::Netlist` y `Area::Open` para regletas de bornes, ninguna para elementos de regleta; la conexión equipotencial solo lee el proyecto); su clave es la propia definición, de modo que editar otra definición o un cajetín conserva su tabla. Su `stamp` es el de los ajustes de este equipo (`settings::stamp`), que un formato puede mostrar. Una definición con un paso de código que declara lo que lee añade las áreas del paso, y su registro a la clave; con otro lo lee todo. Una tabla fallida (un plugin sin respuesta a tiempo, un error) no se conserva: el siguiente análisis pregunta de nuevo. Los informes integrados portados de `project_reports` se ejecutan a partir de definiciones de informe incluidas con el programa (`report_def::shipped`: la lista de asignación PLC, la lista de tubos / tuberías, el resumen de lazos PCT, los esquemas de conexión de bornes, pines, equipos y cables, las listas de tendido y de haces, la vista general de regletas y la disposición de bornes), declaran lo que leen como las definiciones de un proyecto y mantienen sus nombres: una definición de un proyecto con uno de ellos se rechaza, con otro nombre puede mostrar las mismas filas. Las comprobaciones son consultas de la misma manera: `reg.check(…)` lee todo y se ejecuta con cada análisis; `reg.check(…).check_reads(&[Area::Pages, Area::Rest, Area::Netlist], |rd| …)` (o `Check::reading` de una integrada) encuentra las incidencias mediante el mismo `Reader`, y `Check::declared` compara en su lugar una parte del proyecto; sus incidencias se conservan en las `CheckQueries` de la `QueryDb` de la sesión mientras lo que leen y el idioma no cambien. `Area::Ends` (los extremos de hilos del análisis), `Area::Forms`, `Area::Template`, `Area::Info` (la información del proyecto) y `Area::Printing` (las capas y las revisiones con las que se imprime una página, y desde qué revisión se marcan los cambios) sirven a informes y comprobaciones por igual. `Area::Issues` es solo para informes: los mensajes existen después de las comprobaciones, así que un informe que los lee se vuelve a pedir cuando cambian. La lectura de un área que una comprobación no declaró la nombra `CheckQueries::undeclared`. Una entrada del registro es la unidad de la consulta; ningún front end guarda su propia caché al lado. Un informe de un plugin externo declara lo que lee con `reads` en su entrada de `describe`: una lista de `layout`, `parts`, `pages` y `rest`, o del análisis `connections` y `nets` ([Conexiones y redes en las solicitudes](#conexiones-y-redes-en-las-solicitudes)). La solicitud `report` lleva entonces el proyecto con solo esas áreas, y la tabla se conserva mientras no cambien; sin `reads`, o con un nombre que el host no conoce, el informe lo lee todo. Un plugin externo no tiene `stamp`. Una comprobación de un plugin externo declara lo que lee de la misma manera, con `reads` en su entrada de `describe`: la solicitud `check` lleva entonces el proyecto con solo esas áreas, y sus incidencias se conservan mientras no cambien.

Los textos dados como `&'static str` son entradas del catálogo en inglés (`tr_const!`,
véase AGENTS.md) y se muestran traducidos. Las incidencias de una comprobación llevan o
bien un texto terminado (`Issue::plain`) o bien, como las comprobaciones integradas, una
entrada del catálogo con sus argumentos
(`openecraft_core::issue!(Severity::Warning, target, "Cable {} defined {} times", tag, n)`),
que `Issue::message()` representa en el idioma actual; la herramienta `check` informa de la
plantilla como `key` junto al mensaje.

Un **esquema de códigos de letras** dice cómo se escriben las letras de los
identificadores de dispositivo: el código de cada clase de objetos de
`openecraft_core::letter_codes::CLASSES` (`relay`, `contactor`, `fuse`, `motor`,
`cable`, …), otros códigos aceptados tras `|`:

```rust
use openecraft_api::LetterScheme;

reg.letter_scheme(LetterScheme {
    name: "company_x".into(),
    title: "Company X".into(),
    description: "Two letters, contactors as KM".into(),
    codes: [("contactor".to_string(), "KM|QA".to_string()), ("relay".to_string(), "KA".to_string()), ("winch".to_string(), "MW".to_string())].into(),
    classes: [("winch".to_string(), "Winch".to_string())].into(),
    one_letter: false,
});
```

Un proyecto que elige el esquema (*Gestión de identificadores de estructura ›
Códigos de letras*, `letter_schemes`) lo guarda con sus códigos, de modo que sigue
siendo legible sin el plugin: los dispositivos nuevos reciben el primer código de su
clase, la comprobación *Códigos de letras de los identificadores de dispositivo*
notifica los identificadores cuyas letras no encajan con ninguno de los códigos (cuenta
un nivel más grueso o más fino, `Q` y `QAA` encajan con `QA`), y la conversión los
renombra. Una clase sin código conserva las letras del símbolo (con `one_letter` solo
la primera). Los esquemas integrados (IEC 81346-2:2009 con una o dos letras, IEC
81346-2:2019, DIN 40719-2) son entradas del plugin `structure`; `letter_schemes`
con `codes` lista las clases.

Un esquema puede aportar clases propias (`classes`, clave → título) con sus códigos:
los dispositivos las reciben como las integradas, por la clase asignada a ellos
(propiedad `device.letter_class`), por un símbolo de usuario o por el grupo de
productos de su pieza; la comprobación notifica un dispositivo de una clase que el
proyecto no conoce.

Un **esquema de numeración** indica los segmentos de los números de elemento de los
símbolos o de las definiciones de función del proyecto (`kind`: `symbol` o
`function_definition`):

```rust
reg.numbering_scheme(NumberingScheme {
    name: "company_x_symbols".into(),
    title: "Company X symbols".into(),
    description: "Plant, connection points, count".into(),
    scheme: ItemScheme {
        kind: "symbol".into(),
        segments: vec![
            Segment { key: "plant".into(), name: "Plant".into(), step: 10 },
            Segment { key: "points".into(), ..Default::default() },
            Segment { key: "count".into(), ..Default::default() },
        ],
    },
});
```

`list_numbering_schemes` lista los esquemas de los plugins en `offered`, y
`set_numbering_scheme` con `kind` y `scheme` (el nombre) copia uno en el proyecto, que ya
no necesita el plugin. El segmento `points` se compara con los puntos de conexión del
elemento. Un esquema de otro tipo, sin segmentos, con dos segmentos de la misma clave o
con el paso 0 hace que se rechace el plugin.

Una **vista** es un navegador o una lista de objetos como definición: los objetos de un
tipo (`root`, por ahora dispositivos) que `filter` conserva, agrupados nivel por nivel, con
un texto por columna. Solo contiene datos; el host la evalúa:

```rust
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef, ViewLevel};

reg.view(ViewDef {
    name: "devices_by_location".into(),
    title: "Devices by location".into(),
    root: ReportRoot::Device,
    levels: vec![ViewLevel { by: LevelKey::Format("device.location".into()) }],
    ..Default::default()
});
```

Un nivel agrupa por la estructura (`LevelKey::Structure`, como JSON
`{"by": "structure"}`), por el tipo (`{"by": "type"}`) o por el valor de un formato
(`{"by": {"format": "…"}}`); sin niveles, la vista es una lista. `leaf` es el título de un
objeto como formato, `sorts` dan el orden, y cada una de las `inputs` es un texto que
conserva los objetos en los que uno de sus formatos (`of`) lo contiene. El plugin integrado
`project_views` aporta `devices_by_structure` y `devices_by_type`, para las páginas
`pages` y `pages_by_structure` (niveles `section`, `page_tree` y `panel_layout`), la tabla `page_list`, y `connections` y `cables` (los cables también por `structure`: `cables_by_structure`). La raíz
`wire_unit` lista las unidades de numeración de las conexiones, a partir del análisis; una unidad es
el objeto `wire:<id>` de su primer hilo y sus formatos leen `wire.number`, `wire.points`,
`wire.name`, `wire.source`, `wire.target` (los dispositivos de su primera conexión), `wire.potential`, `wire.color`, `wire.cross_section`, `wire.class`, `wire.cable` y `wire.page`. Las vistas `messages` (raíz `issue`: los mensajes de la comprobación por la categoría de su
comprobación, cada uno el objeto `issue:<key>` de su hallazgo; nombres `issue.severity`, `issue.check`,
`issue.message`, `issue.code`, `issue.page`, `issue.object`, `issue.category`, `issue.accepted`) y `comments`
(raíz `comment`: los comentarios de la revisión, `comment:<id>`; nombres `comment.number`, `comment.status`,
`comment.page`, `comment.author`, `comment.date`, `comment.text`, `comment.done`) son lo que muestran el panel
Mensajes y la lista del panel Comentarios. Las vistas `plc` (raíz `plc_point`: los canales de las tarjetas PLC,
también los que no tienen símbolo, por estación y bastidor, y una fila para una tarjeta sin canales; nombres `channel.card`, `channel.address`, `channel.name`, `channel.terminal`,
`channel.kind`, `channel.text`, `channel.connected`, `channel.location`, `channel.placed`, `channel.symbolic`, `channel.station`, `channel.rack`, `channel.type`; `plc_by_type` las agrupa por el tipo de tarjeta), `terminal_strips` (raíz
`strip_terminal`: bornes y bornes de reserva; `strip.tag`, `strip.terminal`, `strip.spare`) y `plugs` (raíz
`plug_contact`: pines y pines sin usar de los artículos de conector; `plug.tag`, `plug.pin`, `plug.connected`,
`plug.placed`) son las de los paneles PLC y Regletas / conectores, `plug_sides` (raíz `plug_side`: una fila por cada lado de un pin; `plug.tag`, `plug.pin`, `plug.side`, `plug.housing`, `plug.contacts`, `plug.connected`,
`plug.potential`, `plug.core`, `plug.function_text`, `plug.location`, `plug.counterpart`, `plug.placed`) es la lista de ese panel y da sus columnas a la ventana de conectores, y fórmulas como un `filter` pueden leer estos nombres de un objeto (`plug.side = "female" and plug.placed`), y `unplaced` (raíz `unplaced`:
canales libres, funciones de los artículos y potenciales definidos sin símbolo; `unplaced.kind`, `unplaced.device`,
`unplaced.title`, `unplaced.label`, `unplaced.symbol`) la del panel No colocados y del centro de inserción; `harness_items` (raíz `harness_item`: cada mazo con sus conectores, hilos, protecciones, fijaciones y artículos; `harness.tag`, `harness.kind`, `harness.name`, `harness.text`, `harness.part`, `harness.location`, `harness.number`, `harness.color`,
`harness.cross_section`, `harness.length`, `harness.count`) es la del navegador de mazos, sus filas son los objetos `place:harness_<kind>:<tag>:<designation>`; cada una de sus filas es el objeto
`place:<kind>:<tag>:<designation>`, el mismo antes y después de colocarlo. Un proyecto guarda vistas
propias (`forms.view_defs`), que `define_view` guarda y `delete_view` elimina;
renombrar una propiedad reescribe sus formatos que la leen.
`Plugins::views_of(&prj)` lista las vistas de los plugins y después las del proyecto
(`Plugins::view_of` encuentra una por su nombre); un nombre ya listado se omite.
`list_views` las lista y `run_view` muestra un grupo de una vista: los grupos que contiene,
cada uno con su `path` y su número de objetos, y los objetos directamente en él (desde
`offset`, como máximo `limit`). Un `path` indicado como `group` muestra ese grupo. Un plugin
externo las declara con `views` en su respuesta a `describe`. Una vista marcada con
`working_section` es una sección de trabajo del proyecto (`openecraft_core::working_sections`):
un exportador que toma el parámetro `exporters::WORKING_SECTION` y obtiene sus páginas de
`exporters::selected_pages` se puede limitar a una.

Un **modelo de dispositivo** dice a la simulación qué es un símbolo colocado en el
circuito: las rutas entre sus puntos de conexión (contactos, cargas, fuentes) y qué mueve
su dispositivo. Es una función del símbolo colocado a su `Shape`, `None` para un símbolo
que no conoce:

```rust
use openecraft_api::DeviceModel;
use openecraft_core::parts::FnKind;
use openecraft_core::simulation::{Drive, Path, Shape};

reg.device_model(DeviceModel::new("beacons", "Beacons of company X", |_, symbol, _| {
    let lamp = Shape::new(FnKind::Signal, vec![Path::Load { a: 0, b: 1 }], Drive::None);
    (symbol.sym == "x_beacon").then(|| Shape { power: Some(12.0), voltage: Some(24.0), ..lamp })
}));
```

La simulación pregunta primero al modelo registrado en último lugar, de modo que un
plugin puede sustituir lo que un modelo integrado hace de un símbolo (plugin
`simulation`: `contacts`, `switches`, `protective_devices`, `loads`, `sources`,
`passing_devices`). `power` (W) y `voltage` (V) valen donde el proyecto no tiene datos
del dispositivo. El comando `simulate`, la comprobación *Escenarios de simulación*, los
informes de la simulación y la herramienta `simulation_step` construyen el circuito con
los modelos de todos los plugins activados.

## Plugins externos

Un plugin externo es un programa en cualquier lenguaje en una carpeta propia:

```
my_plugin/
  plugin.json
  main.py
```

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "description": "What it does",
  "api": 1,
  "run": ["python3", "main.py"]
}
```

`plugin.json` también puede decir `"graphics": false`: ninguna entrada del plugin lee los dibujos de las páginas, salvo que ella diga lo contrario (`graphics` de `describe`, más abajo).

Las carpetas que contienen carpetas de plugins se indican en la variable de entorno
`OPENECRAFT_PLUGINS` (separadas como `PATH`) para el editor y la línea de comandos, o con
`openecraft-cli --plugins <folder>`. Los plugins que son programas no están
disponibles en el navegador, los [plugins WASM](#plugins-wasm) sí.

### Instalar, actualizar y desinstalar

`openecraft-cli plugin install` pone un plugin externo en la carpeta de los plugins instalados, que el editor y la línea
de comandos cargan en cada inicio:

```bash
openecraft-cli plugin install https://github.com/owner/repo/my_plugin
openecraft-cli plugin list --check true
openecraft-cli plugin update my_plugin
openecraft-cli plugin uninstall my_plugin
```

- **Origen.** Un repositorio Git (`https://`, `ssh://`, `git@host:…` o una ruta en este equipo), una carpeta o un archivo
  ZIP (`https://….zip` o un fichero). Una carpeta del repositorio sigue a su nombre en GitHub, o a `.git/`; si no,
  indíquela con `--folder`. Para un repositorio, git debe estar instalado.
- **Versión.** De un repositorio se instala la etiqueta de la versión más alta (`v1.2.3` o `1.2.3`, sin versiones
  preliminares como `v2.0-beta`), y sin tales etiquetas la rama predeterminada; `--version <tag>` elige una etiqueta.
  `plugin update` toma la siguiente más alta, sin id para todos los plugins; `--check true` solo pregunta. Una carpeta o
  un archivo es más reciente cuando la `version` de su `plugin.json` es distinta.
- **Seguridad.** La instalación no inicia nada del plugin: sus archivos se copian, sin hooks ni submódulos, y se lee su
  `plugin.json`. Cuando usted confía en él ([Confianza](#confianza)), se carga: un programa se ejecuta con los derechos
  del usuario, un [plugin WASM](#plugins-wasm) en un entorno aislado.
  Se rechazan un id que no está en snake_case, una ruta que sale del origen, un enlace simbólico y una dirección con
  contraseña. Un agente de IA (MCP) puede enumerar los plugins instalados, no cambiarlos.
- **Archivos.** Una actualización sustituye toda la carpeta del plugin: no debe guardar allí datos propios. La carpeta es
  `plugins` en la carpeta de datos de este equipo (Windows: `%LOCALAPPDATA%\OpenECraft\data`), o la de la variable de
  entorno `OPENECRAFT_INSTALLED_PLUGINS`.

Las herramientas también se llaman `plugin_install`, `plugin_list`, `plugin_update`, `plugin_uninstall` y `plugin_trust`.

El panel Plugins del editor hace lo mismo: escriba el origen y elija Instalar, Buscar actualizaciones muestra un botón para cada versión más reciente, y Desinstalar quita un plugin. Un plugin recién instalado se inicia con Cargar plugin o en el próximo inicio; la actualización de un plugin cargado carga enseguida la nueva versión.

### Confianza

Un plugin externo que es un programa tiene todos sus derechos: puede leer, modificar y enviar todos los archivos a los que usted
tiene acceso. Por eso la línea de comandos no carga ningún plugin externo antes de que usted diga que confía en él. Hasta entonces un
aviso nombra el plugin, y todo lo demás funciona como siempre:

```bash
openecraft-cli plugin trust my_plugin
openecraft-cli plugin trust my_plugin --digest <digest>
openecraft-cli plugin trust my_plugin --digest <digest> --decline
```

La primera línea muestra el plugin sin iniciarlo: a quién nombra como autor, de dónde vino, la línea de comandos que inicia,
lo que puede hacer, la clave que lo firmó y su resumen. La segunda confía en estos archivos, la tercera los rechaza; por un
plugin rechazado no se pregunta de nuevo. La respuesta se cambia de la misma manera. Un
[plugin WASM](#plugins-wasm) también necesita una respuesta, pero no inicia ningún programa: se ejecuta en un entorno aislado
sin archivos ni red, y la pregunta muestra qué `capabilities` declara: leer el proyecto abierto, también modificarlo, o ninguna
de las dos cosas.

- **La respuesta vale para el resumen**, es decir, para los nombres y contenidos de todos los archivos: tras una actualización
  o cualquier otro cambio la línea de comandos pregunta de nuevo.
- **`--plugins <folder>`** cuenta como la respuesta para ese único comando, lo que conviene a un plugin que usted desarrolla.
  Las carpetas de `OPENECRAFT_PLUGINS` y los plugins instalados necesitan una respuesta.
- **Dónde se guarda:** en `trusted-plugins.json` de la carpeta de datos de este equipo, nunca en un proyecto.
- **Un agente de IA (MCP)** no puede responder ni nombrar un archivo de las carpetas de los plugins o el archivo de las
  respuestas, diga lo que diga `OPENECRAFT_MCP_ROOT`. A un agente que ejecuta comandos por sí mismo en este equipo no lo detiene.

El editor pregunta en una ventana al iniciarse o cuando usted carga un plugin, con los mismos datos; sus botones aceptan un
clic solo después de un segundo. Las respuestas están en el mismo archivo: un plugin en el que confía en el editor funciona
también en la línea de comandos. El panel Plugins muestra los plugins no iniciados: **Responder…** abre la pregunta de nuevo,
también después de un no, y **Dejar de confiar** retira un plugin cargado. El asistente de IA y otros agentes conectados al
editor no pueden responder a la pregunta ni abrirla.

### Versiones de la API

`api` en `plugin.json` es la versión de la API más baja con la que funciona el plugin, `api_max` (opcional) la más alta
que admite: `"api": 1, "api_max": 2`. Un host fuera de ese intervalo rechaza el plugin al instalarlo, actualizarlo o
cargarlo, con un mensaje que nombra el intervalo; la versión instalada antes de una actualización se conserva. Sin
`api_max`, toda versión posterior lo carga.

| Versión de la API | Cambios |
| --- | --- |
| 2 | El orden, los niveles y los bloques de los bornes y pines están en sus símbolos en lugar de `strips[].order`, `strips[].levels` y `plugs[].order`; las filas de `plugs` tienen `mate`. Un proyecto con el que responde un plugin escrito para la API 1 se convierte. |
| 1 | La primera versión |

Las adiciones que no cambian nada para un plugin existente no suben la versión; se describen con los datos a los que afectan.

### Firmas

`author` en `plugin.json` nombra a quien hizo el plugin; es solo una afirmación. Una firma muestra que los archivos son
los que firmó el propietario de una clave:

```bash
openecraft-cli plugin key company.key
openecraft-cli plugin sign my_plugin --key company.key
```

`plugin key` escribe una nueva clave secreta en el archivo y responde con la clave pública. Mantenga la clave secreta fuera
del plugin y de todo repositorio. `plugin sign` escribe `plugin.sig.json` en la carpeta del plugin: una firma Ed25519
sobre los nombres y contenidos de todos sus archivos. Firme al final, después de cada cambio. En un
repositorio Git se firma el último commit, porque es lo que se instala: confirme los cambios, firme, y después confirme
`plugin.sig.json` y ponga la etiqueta de versión. Una copia de trabajo con otros finales de línea o con archivos ignorados
no coincide ella misma con esa firma.

Un plugin cuyos archivos no coinciden con su firma no se carga, y un plugin firmado cuyos archivos cambian mientras está
cargado se detiene hasta que se carga de nuevo; por eso no debe escribir en su propia carpeta. Los enlaces simbólicos no se
pueden firmar. Una firma por sí sola no hace fiable un plugin. Un agente de IA (MCP) no puede crear claves ni firmar.

La primera entrada de `run`, también en una pasarela de PLC, es el programa. Dado por una ruta relativa (`bin/tool`) debe ser
un archivo de la carpeta del plugin, o el plugin no se carga; `..` no lleva fuera de ella. Un nombre solo (`python3`) se busca
en `PATH`, y una ruta absoluta se toma como está: ambos quedan fuera del plugin, así que su firma no dice nada de ellos.
`plugin sign` rechaza una línea de comandos con una ruta relativa que contenga `..`.

### Plugins de una empresa

Una empresa elige plugins para todos sus equipos en el archivo `plugins.json`, junto al archivo de ajustes que nombra
`OPENECRAFT_COMPANY_SETTINGS`. Se instalan y se inician sin pregunta:

```json
{
  "plugins": [
    { "id": "house_rules", "source": "https://github.com/acme/openecraft-plugins", "folder": "house_rules", "version": "1.4" },
    { "id": "sap_export", "source": "plugins/sap_export", "digest": "<digest>" }
  ],
  "keys": [{ "name": "ACME", "key": "<public key>" }]
}
```

- **`digest`** designa exactamente estos archivos; `plugin trust <id>` muestra el resumen de un plugin instalado. Sin él una
  entrada necesita la `version` exacta de su `plugin.json` y la firma con una de las `keys`. De un repositorio se instala la
  etiqueta de esa versión (`1.4` o `v1.4`).
- **`source`** es lo que acepta `plugin install`, o una ruta desde la carpeta del archivo. Sin él el plugin puede iniciarse, pero no
  se instala por sí solo.
- **La empresa decide:** otra versión de un plugin nombrado aquí se rechaza, también una firmada, y la respuesta del usuario no
  cuenta para él. Un plugin firmado con una de las `keys` se inicia en todos los equipos, aunque no esté nombrado.
  Lo mismo vale para un plugin WASM cargado desde un archivo ZIP, también para uno conservado de una sesión anterior:
  si se retira su clave o la empresa ya no lo nombra, se pregunta en el siguiente inicio y no se ejecuta antes de que usted lo acepte.
- **Cuándo se instala:** el editor lo hace junto a la ventana después de iniciarse, la línea de comandos antes de un comando que usa
  plugins. Un plugin que no se puede obtener en un minuto da un aviso; lo instalado se queda.
- **Cuando el archivo no se puede leer** (falta la carpeta o una entrada es errónea), nada de él cuenta: un aviso lo dice, y por sus
  plugins se pregunta como por los demás.
- **Quién puede cambiarlo** lo deciden los derechos sobre la carpeta: quien puede escribir el archivo puede iniciar programas en
  todos los equipos. Los agentes de IA (MCP) no pueden nombrarlo, y un proyecto no puede contener tales entradas.

### Protocolo

Para cada petición OpenECraft inicia el programa (`run`, en la carpeta del plugin), escribe
un objeto JSON en su stdin y lee un objeto JSON de su stdout, ambos en UTF-8
(`LC_MESSAGES` contiene el idioma del editor, por ejemplo `de`; Python se inicia con `PYTHONUTF8=1` y `PYTHONIOENCODING=utf-8`; donde `python3` no está
instalado, como en Windows, se inicia `python` en su lugar). Cada petición
tiene `"api": 2`, un `method` y `lang`, el código del idioma en el que el host escribe sus textos (`en`, `de`, `fr`, …), para los textos que un plugin escribe en el idioma del usuario. Una respuesta `{"error": "message"}` (o un código de salida
distinto de cero, con el mensaje en stderr) es un error. Una respuesta de error puede nombrar el tipo del error con un `code` opcional, uno de los códigos de la [línea de comandos](command-line.md#códigos-de-error-y-archivo-de-registro) (`{"error": "No pump P9", "code": "not_found"}`); el host lo pasa a la línea de comandos, al servidor MCP y al editor, y un código desconocido o ausente es `failed`. Un plugin en Rust lo nombra con `openecraft_api::coded(ErrorKind::NotFound, message)`, una interfaz lo lee con `openecraft_api::kind_of`; `API_VERSION` no cambia. `project` es el proyecto como en
un archivo `.oec`. Un programa que no ha respondido al cabo de 5 minutos se detiene y la
petición falla. Un programa se ejecuta con los derechos del usuario, un [plugin WASM](#plugins-wasm) en un entorno aislado: cargue solo carpetas
de plugins en las que confíe.

Las peticiones incluyen además `project_features`, una matriz que anuncia lo que admite el
modelo del anfitrión en ejecución (`PROJECT_FEATURES` en `openecraft-api`); cada
característica se describe con los datos a los que afecta, por ejemplo
`directional_pin_contacts`, `explicit_wire_junctions`,
`directed_junction_paths`, `fluid_port_roles`, `wire_hide_labels` y
`scoped_connections`; con `simulation_scenarios`, el proyecto guarda los escenarios de la
simulación (`simulation.scenarios`). Los importadores pueden exigir características antes de devolver un
proyecto modificado; usar una CLI actualizada aparte no da estas características a un
editor más antiguo.

| Petición | Respuesta |
| --- | --- |
| `{"method": "describe"}` | `{"commands": [{"name", "help", "params": [{"name", "kind", "required", "help"}], "effect", "needs_project", "graphics", "right"}], "checks": [{"name", "title", "explanation", "scope", "pages", "reads": ["…"], "graphics", "trade"}], "reports": [{"name", "title", "keywords": ["…"], "reads": ["…"], "graphics"}], "exporters": [{"name", "title", "extension", "params", "accepts", "own_languages", "graphics"}], "importers": [{"name", "title", "extensions": ["…"], "params", "notes"}], "mergers": [{"name", "title", "extensions": ["…"], "params"}], "letter_schemes": [{"name", "title", "description", "codes": {"<class>": "QA\|FC"}, "classes": {"<class>": "<title>"}, "one_letter"}], "numbering_schemes": [{"name", "title", "description", "kind": "symbol", "segments": [{"key", "name", "step"}]}], "views": [{"name", "title", "root": "device", "filter", "levels": [{"by"}], "leaf", "sorts": [{"format", "descending"}], "columns": [{"header", "format", "width"}], "inputs": [{"name", "label", "of": ["…"]}]}], "prompts": [{"name", "title", "help", "params", "graphics"}], "device_models": [{"name", "title", "symbols": ["…"], "kind", "drive", "latching", "paths": [{"type", "a", "b"}], "power", "voltage"}], "ribbon": [{"command", "title", "group"}], "panes": [{"name", "title", "help"}], "symbols": [<user symbol>], "events": ["changed", {"event": "changed", "areas": ["…"], "kinds": ["…"], "objects": ["…"], "interval", "edits", "own"}], "report_source", "report_steps": [{"name", "title", "reads": ["…"]}], "translators": [{"name", "title", "help"}], "gallery": [{"key", "name", "description", "class", "format"}], "record_kinds": [{"name", "title", "version", "fields": {"<name>": {"title", "type", "merge"}}}], "operations": [{"name", "title", "help", "params", "effect", "graphics", "right", "changes": ["…"]}], "property_editors": [{"name", "title", "keys": ["…"], "dialog", "graphics"}], "before_removal": [{"name", "title", "kinds": ["…"], "graphics"}], "plc_gateways": [{"name", "title", "run": ["…"], "params"}]}` (`report_source`: el plugin responde a `list_reports`; `report_steps`: pasos de código de definiciones de informe, a los que responde `report_step`; un host que no los conoce los ignora) (todas las listas son opcionales, también `params` de los exportadores, `keywords` de los informes y `scope` de las comprobaciones: `"local"` cuando los hallazgos dependen solo de los objetos consultados y sus vecinos, `"global"` (por defecto) cuando dependen de todo el proyecto, como los nombres duplicados; un host que no conoce `scope` lo ignora; `explanation` de una comprobación dice qué significan sus mensajes y cómo corregirlos, mostrado con cada mensaje en el panel Mensajes y dado por las herramientas `check` y `list_checks`; `notes` de un importador es `true` cuando el plugin responde a `import_notes`; los esquemas de códigos de letras y las vistas son solo datos, no sigue ninguna petición; `graphics` de un comando, una comprobación, un informe, un exportador o un prompt es `false` para uno que no lee ningún dibujo, ver más abajo; una vista que el host no puede evaluar, por ejemplo con un formato incorrecto, hace que se rechace el plugin) |
| `{"method": "command", "name", "params": {…}, "project": {…}}` | `{"result": <any JSON>, "project": {…}}` – `project` solo si el comando lo modificó |
| `{"method": "check", "name", "project"}` | `{"issues": [{"severity": "error" \| "warning" \| "info", "message", "page": <page index>, "item": <item id>, "objects": [<id>, …], "parts": ["<part number>", …], "discriminator", "fix": {"title", "command", "args"}}]}` – `page` / `item` / `objects` / `parts` / `discriminator` / `fix` opcionales; `page` sola señala la página, una página que el proyecto no tiene no señala nada. `objects` nombra otros objetos del mensaje y `discriminator` distingue los mensajes sobre los mismos objetos: ambos forman su clave, por la que se reconoce un mensaje aceptado (sin `discriminator`, el texto los distingue). `parts` da los números de los artículos del proyecto de los que trata: el árbol de artículos los marca y un clic en un mensaje sin página abre el primero. `fix` ofrece una corrección rápida: el comando `command` de los plugins con sus `args`, ofrecido como `title` en el panel Mensajes y dado por la herramienta `check`. Una comprobación que declara `"pages": true` en `describe` es local y una ejecución sobre algunas páginas la consulta en una petición con `"pages": [<page index>, …]`: responde con los mensajes de esas páginas (el host solo guarda esos) |
| `{"method": "report", "name", "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page": <page index>, "item": <item id>}]}` – `targets` opcional, uno por fila (`null`: ninguno): adónde lleva la fila, un enlace en la página de informe y en el PDF; `item` opcional, una página que el proyecto no tiene no lleva a ninguna parte |
| `{"method": "list_reports", "project"}` | `{"reports": [{"name", "title", "keywords": ["…"], "reads": ["…"]}]}` – solo se solicita a un plugin con `"report_source": true`: los informes que ofrece para este proyecto, cada uno ejecutado con `report` como uno fijo; un nombre que ya tiene un informe fijo, o uno que no está en snake_case, se omite, y un error no lista ninguno |
| `{"method": "report_step", "name", "headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths": [1.0], "sum_rows": 1, "not_summed": [<column>], "tag_columns": [<column>], "device_link_columns": [<column>], "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths", "sum_rows", "not_summed", "tag_columns", "device_link_columns"}` – solo se solicita a un plugin con `report_steps`: la tabla de una definición de informe que nombra el paso, encabezados traducidos, `targets` uno por fila (`null`: ninguno); la respuesta es la tabla mostrada, leída como la respuesta a `report`; `widths` (anchos relativos de las columnas), `sum_rows` (cuántas de las últimas filas son totales y no datos), `not_summed` (columnas cuyo valor allí no es una suma), `tag_columns` (columnas de identificadores de dispositivo) y `device_link_columns` (columnas cuyos identificadores llevan a sus dispositivos) son opcionales: si faltan, siguen valiendo los de la petición cuando los encabezados son los mismos |
| `{"method": "pane", "name", "project"}` | como `report`: la tabla que muestra el panel |
| `{"method": "event", "event": "changed", "revision", "pages", "enclosures", "areas", "everything", "steps": [{"seq", "kind", "origin", "command"}], "objects": {"<change>": {"<object>": [<id>, …]}}}` | `{"commands": [{"command", "args"}]}` de un plugin con `edits`, si no cualquier respuesta; un `error` se muestra, el cambio se queda |
| `{"method": "events", "event": "changed", "since", "events": [{"revision", "pages", "enclosures", "areas", "everything", "steps", "objects"}]}` | cualquier respuesta; un `error` llega con el evento siguiente, y los eventos se envían de nuevo con la petición siguiente |
| `{"method": "before_removal", "name", "removed": {"<object>": [<id>, …]}, "project"}` | `{"refuse": "…"}` si los objetos no deben eliminarse, cualquier otra respuesta si pueden |
| `{"method": "property_choices", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"choices": [{"value", "title"}]}`: los valores para elegir; `title` se muestra en lugar del valor |
| `{"method": "property_form", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"title", "fields": […]}`: el diálogo de un editor con `"dialog": true`; `fields` como `params` de un comando |
| `{"method": "property_value", "name", "objects": ["device:-K1"], "key", "value", "project", "fields": {…}}` | `{"value": "…"}`: el valor que dan los `fields` rellenados del diálogo; un error se queda en el diálogo |
| `{"method": "apply", "name", "params": {…}, "project"}` | `{"records": [{"id", "kind", "fields": {…}}], "deleted_records": [<id>, …], "project": {…}, "result": <any JSON>}` – cambios en registros de sus tipos y, si cambió más, el proyecto; todo es opcional |
| `{"method": "export", "name", "params": {…}, "project"}` | `{"content": "file content", "changed": [{"from", "to"}], "left_out": ["…"]}` (texto; `changed` opcional: los nombres que el plugin cambió porque el destino no los acepta, según declara `accepts` de `describe` (`{"extra": "_", "replacement": "_", "unicode", "max_len", "no_leading_digit", "collapse"}`); las interfaces los muestran; `params` contiene lo que pasó la interfaz: por convención `page`, el nombre de una página, y `file`, el nombre del archivo; `charset`, los caracteres de un perfil de exportación, a un exportador con `accepts`; `languages`, a un exportador con `own_languages`: traduce por sí mismo, así que cuando aquí se nombran idiomas el proyecto llega tal como está escrito y no en el idioma de la exportación; `left_out` (opcional) dice en frases lo que le falta al archivo, que las interfaces también muestran) |
| `{"method": "import", "name", "params": {…}, "data": "<base64>"}` | `{"project": {…}, "left_out": ["…"]}` – `data` es el contenido del archivo, codificado en base64; `left_out` (opcional) dice en frases lo que el archivo contiene y el proyecto no; un elemento de una página (o una página) que no se puede leer se omite y también se nombra allí, un proyecto que no se puede leer sin sus páginas se rechaza |
| `{"method": "import_notes", "name", "data": "<base64>"}` | `{"notes": ["…"]}` – solo se pide a un importador descrito con `"notes": true`: lo que hay que saber del archivo antes de importarlo, en frases; a una frase pueden seguirle líneas de detalles (tras `\n`), que el editor enumera debajo |
| `{"method": "merge", "name", "params": {…}, "data": "<base64>"}` | `{"system": "…", "records": [{"kind": "device", "foreign": "…", "key": "…", "fields": {"description": "…", "part": "…"}, "source": {"<column>": "…"}}], "left_out": ["…"]}` – solo se pide a un merger listado en `mergers`; `source` (opcional): las columnas del registro tal como las nombra el archivo, leídas por un esquema de importación; `left_out` (opcional) como en `import`; un registro cuyo `kind` no es `device` se lista como ambiguo y no se importa |
| `{"method": "prompt", "name", "params": {…}, "project"}` | `{"text": "la solicitud para el modelo"}` – solo se pide para una instrucción de `describe` |
| `{"method": "translate", "name", "lines": ["…"], "source", "target"}` | `{"translations": ["…", null]}` – solo se pide para un traductor de `describe`: una traducción por línea, en el orden de `lines` (`null`: ninguna); la solicitud contiene las líneas y los códigos de idioma, nunca el proyecto |

Un botón de la cinta de opciones de `ribbon` es un dato: el `command` del plugin que inicia (uno
que el plugin describe; si no, el plugin no se carga), su `title` (por defecto: el nombre del
comando) y su `group` (por defecto: el nombre del plugin). El editor muestra los botones en la
pestaña Plugins de la cinta de opciones; `plugins` los lista. No sigue ninguna solicitud.

Un panel de `panes` es una tabla del proyecto abierto: su `name`, su `title` (por defecto: el
nombre) y su `help` (lo que muestra). El editor lo muestra en Ver › Paneles › Paneles de
plugin y lo vuelve a pedir tras cada cambio del proyecto (`pane`, respondido como `report`);
`plugin_pane` lo lee en la línea de comandos y en MCP. Un plugin integrado añade uno con
`reg.pane(name, title, help, |prj| …)`.

Un símbolo de `symbols` es un símbolo de usuario tal como lo guarda un archivo de proyecto
(`UserSymbol`: `key`, `name`, `library`, `letter`, `prims`, …); su clave empieza por `user:` y
ningún otro plugin la tiene. Un comando que lo nombra como `symbol` (`place_symbol`) pone la
definición en la biblioteca del proyecto en el mismo paso, y Añadir símbolos de plugins en la
pestaña Plugins los añade todos, de modo que el proyecto los dibuja sin el plugin. El
proyecto conserva su definición: ni una versión posterior del plugin ni un símbolo del plugin
con una clave que el proyecto tiene la sustituye; conviene usar claves propias
(`user:<plugin>_…`). `plugins` lista sus claves. Un plugin integrado añade uno con `reg.symbol(…)`.

Un evento de `events` avisa al plugin de que el proyecto ha cambiado: `changed` es el único por
ahora (otro nombre impide cargar el plugin). Llega después de confirmar el cambio, uno por paso,
lote o deshacer, desde el editor, la línea de comandos y MCP por igual, y un proyecto abierto no
es un cambio. Nombra lo que cambió, nunca los valores: los identificadores ocultos de las
`pages` y los `enclosures`, las demás `areas` (`pages`, `layout` o un campo del proyecto), o
`everything`. No lleva el proyecto, para que un evento cueste poco; el plugin lee el proyecto
con su siguiente comando. Un error que el plugin responde se muestra y el cambio se queda. El
editor no espera al plugin: lo que cambia mientras trabaja es un solo evento después. La línea
de comandos y MCP esperan. Un programa que no ha respondido a un evento tras 30 segundos se
detiene. Un
plugin integrado añade un manejador con `reg.on_change(name, |prj, event| …)`, que lee el
proyecto y no puede cambiarlo.

Una entrada de `events` también puede ser un objeto, `{"event": "changed", "areas": ["layout"]}`:
el plugin solo recibe entonces esas áreas, `pages` (los identificadores de las páginas y la
lista de páginas), `layout` (los identificadores de los armarios y la disposición) o el nombre
de un campo (`devices`, `parts`, `structures` …), y no recibe ningún evento de un cambio sin
ellas; un evento de `everything` llega a todos los plugins. `steps` lista los pasos del registro
que hicieron el cambio, el más antiguo primero: `kind` (`do`, `undo` o `redo`), `origin`
(`editor`, `cli`, `mcp`, `plugin` o `import`) y `command` (vacío para una edición en el
editor). Un plugin integrado se suscribe con `reg.on_change_of(name, Subscription::areas(&["layout"]), |prj, event| …)`.
Un host anterior no conoce la forma de objeto y rechaza todo el `describe`: un plugin que la usa
declara `"api": 2` en `plugin.json`, para que un host anterior a la API 2 indique que necesita un
OpenECraft más reciente. Un host anterior no envía `steps`; `API_VERSION` sigue igual.

`objects` contiene los identificadores de los objetos por tipo de cambio, `created`, `changed`,
`moved` (un símbolo colocado en otro lugar de su página, o un objeto movido a otra página) o
`deleted`, y por tipo de objeto: `page`, `symbol`, `wire`, `text`, `shape`, `dimension`, `image`,
`ref_drawing`, `conn_def`, `cable_def`, `junction`, `structure_box`, `macro_box`, `region`,
`device` o `record`. Un lote de 1.000 movimientos es un solo evento con 1.000 identificadores. Cuando los
pasos cambiaron objetos que no nombran (la fusión de un proyecto compartido, un nivel de la
estructura renombrado), el evento indica `everything`. `kinds` y `objects` de una entrada de
`events` suscriben a esos tipos de cambio y de objeto (cada uno vacío para todos): el plugin solo
recibe sus identificadores, y las `areas` que nombra al lado; un nombre mal escrito hace que se
rechace el plugin. Sin `kinds` ni `objects`, el evento conserva todos sus `objects`. Un plugin
integrado se suscribe con
`reg.on_change_of(name, Subscription::objects(&["moved"], &["symbol"]), |prj, event| …)`. Los objetos
de una página creada o eliminada se listan con ella.

Una entrada de `events` con `"interval": 2` (segundos, de 1 a 3.600) agrupa los eventos: el
plugin recibe como mucho una petición `events` en ese tiempo, con los eventos en orden. Diez
cambios rápidos son una petición con diez eventos. Cada paso tiene `seq`, su número en el
registro; `since` es el último paso que el plugin recibió antes. Una petición que falla se envía
de nuevo con los eventos siguientes y el mismo `since`, de modo que ninguno se pierde; su error
se muestra con el evento siguiente. Más de 200 eventos en espera (los pasos que guarda el
registro) se convierten en uno de `everything`. Cuando el plugin se descarga o el programa
termina, lo agrupado se envía enseguida. Un anfitrión anterior ignora `interval` y envía
peticiones `event`.

Una entrada de `events` con `"edits": true` permite al plugin responder a un `event` con cambios:
`{"commands": [{"command": "set_page", "args": {…}}]}`, los pasos de `batch`, incluidos los scripts
guardados. Se ejecutan después del cambio como un solo paso de deshacer con el origen `plugin`, sobre el proyecto tal
como está entonces; sus `steps` nombran la causa, `cause`: el `plugin` y el `seq` del paso al que respondió
(en un paso de un script guardado, el `plugin` es su comando `script_<name>`, con el `seq` 0 cuando fue llamado).
Sin `edits`, una respuesta no tiene efecto. Los comandos no se ejecutan cuando el evento solo tiene pasos
deshechos o rehechos o los cambios de otro usuario o programa (a los que responde su propio plugin), ni cuando algo se
deshizo entretanto. El editor espera a que termine un arrastre. Se rigen por los derechos del usuario y los
límites de un script guardado; si uno falla, se retira toda la respuesta y se muestra el error. El plugin no se entera de los
pasos que hizo así, salvo que la entrada indique `"own": true`; tras ocho respuestas encadenadas, los
plugins se detienen con un mensaje. `edits` e `interval` se excluyen. Un plugin integrado añade un
controlador así con `reg.on_change_edit(name, Subscription::default(), |prj, event| Ok(vec![…]))`. Un
anfitrión anterior ignora `edits` y `own`.

Clases de parámetros: `str`, `int`, `num`, `bool`, `ids` (lista de identificadores de
elemento), `points` (lista de `[x, y]` en mm), `object` (objeto JSON), `list` (arreglo JSON;
un anfitrión anterior no lo conoce). `required` es `true`
por defecto. Un parámetro también puede declarar `values` (el conjunto fijo
que puede tomar un texto), `minimum` y `maximum` (de un número) y un
`default`; el anfitrión los comprueba y los muestra en el JSON Schema de la
herramienta (`enum`, `minimum`, `maximum`, `default`). `file` indica si un parámetro
`str` nombra un archivo o una carpeta: el servidor MCP mantiene ese archivo dentro de
`OPENECRAFT_MCP_ROOT` y lee una ruta relativa desde allí. Sin `file` se guía por el
nombre del parámetro (`path`, `output`, `folder`, `target`, `base`, `template`, …);
declare por tanto `"file": true` para un archivo con otro nombre y `"file": false` para
un texto que solo se llama así. Un anfitrión anterior ignora `file`.

Un número fuera del rango de un número de coma flotante de 32 bits (unos ±3.4e38) se rechaza, a cualquier
profundidad de un parámetro: la mayoría de los campos de un proyecto no podrían contenerlo. También,
a cualquier profundidad, un número absurdo bajo un nombre que dice lo que mide: más de 1.000.000 en
`count`, `columns` y `rows`, más de 1.000.000.000 en `start` y `step`, más allá de ±10.000.000 en
tamaños y distancias (`width`, `length`, `distance`, …) y más allá de ±10.000.000.000 en posiciones
(`x`, `y`, `z`, `points`, …). Un parámetro numérico que declara un `maximum` solo tiene ese.

Un modelo de dispositivo de `device_models` son datos: los `symbols` (claves) que
representa, el `kind` de la función como en las piezas (`Coil`, `Signal`, `No`, …), el
`drive` (`none`, `hand`, `sensor`, `overload`, `protection` o `coil`: sus cargas son la
bobina que mueve el dispositivo), `latching` para un dispositivo accionado a mano que se
queda donde se puso, y las `paths` entre puntos de conexión, cada uno dado por su índice
o su designación: `{"type": "pole", "a": "13", "b": "14", "closes": true}` (un contacto,
cerrado mientras el dispositivo está activado, con `"closes": false` mientras está
desactivado), `{"type": "link", "a", "b"}` (siempre conductor),
`{"type": "load", "a", "b"}`, `{"type": "source", "plus", "minus"}` y
`{"type": "diode", "anode", "cathode"}` (conductor solo del ánodo al cátodo). `power`
(W) y `voltage` (V) valen donde el proyecto no tiene datos del dispositivo. Un símbolo cuyos
puntos de conexión el modelo no encuentra se deja a los demás modelos; no sigue ninguna
petición.

Un comando que responde con un error deja el proyecto sin cambios, también en el editor y
en el servidor MCP.

Los identificadores de estructura están en forma de texto en `project.structures` (`entries` por aspecto, como en un archivo de plantilla de estructura), sin los ids ocultos de sus niveles. El host traslada los ids al proyecto con el que responde un comando, por aspecto e identificador; un proyecto devuelto con filas `segments` también funciona. Una entrada puede tener una `sort_key`, el lugar manual del identificador entre los de su nivel (`move_structure`): opcional, caracteres en base 62 (`0-9A-Za-z`) que no terminan en `0`, comparados en simple orden de bytes (`"10"` va antes que `"2"`); los identificadores con clave van antes que los que no la tienen, que siguen por texto, y un nivel con una clave que rompe estas reglas recibe claves nuevas en su siguiente movimiento. Un plugin que omite las claves conserva el orden que tenía el host. Una entrada también puede tener un `supplement`, el campo adicional junto a la descripción; si falta o está vacío, queda como lo tiene el host. Lo mismo vale para los códigos de un aspecto de página (`page_aspects[].entries[]`). `API_VERSION` no cambia.

Los dispositivos y los cables se nombran por sus designaciones en el proyecto que recibe un plugin: un símbolo, un hilo, una definición de conexión o de cable, una envolvente, un elemento de montaje, un extremo de mazo, un accesorio de cable o una tabla auxiliar contiene la designación de su dispositivo o cable (un punto de conexión `tag:pin`), y las tablas `devices`, `strips`, `plugs` y `plc_cards`, los tendidos de las rutas y los enlaces de fluidos tienen como clave la designación. La forma por id en la que los archivos de proyecto los guardan desde el formato 2026.12.27 (`{"id": 17}`, `~17`) nunca llega a un plugin; los ids ocultos siguen en `device_ids`. El host vincula los textos del proyecto con el que responde un comando a los dispositivos y cables de esas designaciones. `API_VERSION` sigue igual.

El número de una conexión está en sus puntos de definición de conexión, `conn_defs[].number` (y `fixed`), la fuente. Para los plugins escritos antes, el host también lo pone en cada hilo de la conexión en el proyecto que envía, `wires[].number` (y `number_fixed: true` donde está fijado a mano): un espejo, no guardado con el proyecto. Un número de hilo que un comando devuelve tal como lo recibió no cambia nada; uno cambiado pasa a ser el número de su conexión, sea cual sea el hilo que lo lleva (de varios hilos cambiados de una conexión, el último); uno vacío no quita ningún número. `API_VERSION` no cambia.

El orden de los bornes de una regleta y de los pines de un conector está en sus símbolos, `pages[].symbols[].sort_key` (hoja de ruta 2.21): una clave como las de `structures`; un símbolo sin clave se ordena por su designación entre los que tienen una. `strips[].order` y `plugs[].order` ya no existen; un proyecto con el que responde un plugin escrito para la API 1 los ve convertidos en claves. `API_VERSION` es 2 a partir de este cambio. El nivel de un borne de un bloque de varios niveles es `pages[].symbols[].level` (2 a 9; si falta: 1), y `block` el id oculto del borne sobre cuyo bloque está (si falta: ninguno); `strips[].levels` tampoco existe ya y se convierte del mismo modo en niveles y bloques.

Bloques de informes (hoja de ruta 2.33): `report_blocks[].id` es el identificador oculto de un bloque y `pages[].report.block_id` el bloque al que pertenece una página; `pages[].report.block` sigue teniendo el nombre de ese bloque. Un plugin que solo conoce los nombres sigue funcionando: en el proyecto con el que responde, un `block` que ha cambiado al nombre de otro bloque (o vaciado) prevalece sobre `block_id`, y un bloque escrito sin su `id` es el de ese nombre en el proyecto enviado. `API_VERSION` sigue siendo 2.

Los puentes de una regleta son enlaces entre sus bornes, `strips[].links` (hoja de ruta 2.21): cada uno tiene los extremos `a` y `b` (`symbol`, el id del símbolo del borne, y `point`, el id de su punto de conexión, omitido para el borne entero) y `kind` (`PlugIn`, `Saddle`, `Wire` o `Busbar`, omitido para `PlugIn`). Los bornes unidos por enlaces son un puente; el número que muestra `get_strip` se cuenta 1 … n en el orden de la regleta y no se guarda. `strips[].jumpers` y `strips[].jumper_kinds` (puentes por número) se leen de proyectos anteriores y de la respuesta de un plugin y se convierten en enlaces. `API_VERSION` sigue siendo 2.

Una revisión guarda el proyecto completo de su liberación en `revisions[].project` (sin revisiones ni comentarios), y un estado del proyecto guardado a mano es una revisión con el `state` `checkpoint`, que no bloquea páginas ni toma un índice de revisión (#1178). `baselines` ya no existe: un proyecto con el que un plugin responde con `baselines` los ve convertidos en revisiones. `API_VERSION` sigue siendo 2.

Los esquemas de numeración del índice de revisión son `revision_marking.index_schemes` (hoja de ruta F19.4), elementos de biblioteca del tipo `revision_index_scheme`: cada uno tiene un `name` y `elements`, un separador (`{"kind": "separator", "text": "Rev. "}`) o el único contador (`{"kind": "counter", "characters": "AKS", "width": 2, "filler": "0"}`, numérico sin `characters`). `revision_marking.index_scheme` es el ID de biblioteca del esquema que usa el proyecto; vacío, el índice cuenta como antes (A, B, ... Z, AA). `API_VERSION` sigue siendo 2.

El aspecto de las marcas de revisión es `revision_marking.marker` (#1362): `hidden` (true: ningún triángulo con el índice de revisión, tampoco donde el estilo de revisión pone uno), `color` (`[r, g, b]`, ausente: el color de la marca del estilo) y `size` (la altura en mm; 0 o ausente: 3,8). `set_revision_marking` los establece con `marker` (bool), `marker_color` (`#rrggbb`, vacío lo borra) y `marker_size` (de 1,5 a 20, 0 el valor por defecto) y los indica como `marker` (`shown`, `color`, `size`). `edit_revision` (`revision`, `date`, `author`, `description`) corrige una revisión o un punto de control en cualquier estado; `delete_revision` (`revision`) borra una en cualquier estado: una liberada devuelve `info.revision` a la última liberada que queda, y también `revision_marking.since` si la nombraba. Una portada con la propiedad de página `page.cover_layout` = `own` no dibuja por sí misma el título, la descripción y el recuadro: `edit_cover_layout` (`page`) los pone en la página como textos y un rectángulo y establece la propiedad, `copy_page_template` (`name`, `new_name`) copia cualquier plantilla de página, también una integrada, en el proyecto (una portada con la disposición integrada recibe los mismos elementos). Los añadidos son retrocompatibles; `API_VERSION` no cambia.

Los valores de las propiedades están en SI (#1211): los números integrados con unidad (`device.rated_power` en kW, longitudes en mm, tiempos en ms, temperaturas en °C …) son magnitudes, guardadas en `property_rows` en la unidad SI de su grupo y ya no en los `values` de su objeto. `get_properties` da `value` en SI (`"5500"` para 5,5 kW) y `unit`, esa unidad SI (`"W"`; `null` para una propiedad que no es una magnitud); `display` queda en la unidad de la propiedad (`"5.5 kW"`). `set_properties`, `set_project_defaults` y los `values` de una región toman un número en SI o un número con unidad (`"5.5 kW"`). Una superficie acepta y muestra también calibres de cable: `"14 AWG"`, `"2/0 AWG"`, `"250 kcmil"`. Todo otro valor integrado guardado es también una fila de `property_rows` (#1211, paso a2) y ya no una entrada de `values`: los números y los valores sí / no con su tipo, los demás valores y un texto que no se lee como su tipo (`"007"`) como texto. Solo los valores que el modelo lee sin el proyecto quedan en `values` (`page.explicit_wire_junctions`, `page.use_drawn_wire_targets`, `page.cable_per_connection`, `function.cable`, `function.connection_scope`, `function.unused_pins`, `function.plc_*`). `API_VERSION` sigue siendo 2.

Cada página de `project` tiene un tipo `kind`: `"Schematic"`, `"Cover"`, `"Overview"`,
`"Graphic"` o `"Document"`, y para una página que muestra algo del proyecto, lo que
muestra: `{"Report": "terminal_diagram"}` (un informe por su nombre en `list_reports`,
también el de un plugin), `{"Mounting": 12}` y `{"Drilling": 12}` (el identificador de
la envolvente). Un proyecto que OpenECraft no puede leer se rechaza con el lugar del
error (`pages[2].kind.Report: invalid type: unit variant, expected newtype variant`).

Una página de informe de un informe de plugin se calcula cada vez que se dibuja: en el
editor y en cada exportación (PDF, SVG, DXF, DWG, el PDF de un archivo) de un host que
ha cargado el plugin. Donde el plugin no está cargado, la página muestra su tabla
congelada (`report.frozen` de la página) si tiene una, si no una nota de que el informe
no está disponible. Una tabla congelada guarda en `links` adónde llevan sus filas: por
fila `[<page id>, <item id>]` (elemento 0: la página) o `null`.

Un comando que construye una serie de páginas rellena la página de inicio de un proyecto
nuevo (su única página, una página de esquema sin contenido;
`openecraft_core::ops::blank_page` en Rust) y mantiene su nombre, en lugar de añadir una
página al lado. Las páginas que añade toman nombres que el proyecto aún no tiene: la
comprobación avisa de un nombre de página usado dos veces.

`effect` de un comando dice lo que hace: `read` (solo lee: el proyecto queda como está),
`add` (solo añade al proyecto) o `change` (puede cambiar, sustituir o quitar lo que hay;
el valor por defecto). El servidor MCP lo pasa como anotaciones de la herramienta
(`readOnlyHint`, `destructiveHint`), según las cuales un cliente decide si pregunta a su
usuario antes de una llamada; un plugin en Rust lo dice con `.effect(Effect::Read)`
después de `reg.command(…)`; `.scope(Scope::Local)` después de `reg.check(…)` dice que una
comprobación solo lee lo que tiene cerca, y `Check::declared(name, title, read, run)`
crea una comprobación que solo se ejecuta de nuevo cuando cambia su parte del proyecto
(lo que devuelve `read`); `.check_reads(areas, run)` tras `reg.check(…)` crea una que solo se
ejecuta de nuevo cuando cambian esas áreas. El título de una herramienta es su nombre en palabras
(`set_spares`: *Set spares*).

`needs_project` de un comando es `false` para uno que no lee ningún proyecto, solo datos propios
(la biblioteca suministrada, como `library_items`): el editor (sin proyecto abierto), la línea de comandos y
el servidor MCP lo ejecutan antes de que haya un proyecto abierto, sobre un proyecto vacío que luego
se descarta; el valor por defecto es `true`. Solo un comando con el efecto `read` puede decirlo: un
plugin que lo declara para otro comando se rechaza al cargarlo, para que ningún cambio se pierda sin
aviso. Un plugin en Rust lo dice con `.without_project()` después de `reg.command(…)` y `.effect(Effect::Read)`.

`right` de un comando nombra el derecho por función que necesita además del derecho a cambiar lo que cambia (hoja de
ruta 4.11): `edit_library`, `edit_parts`, `generate`, `release` o `export`; un plugin en Rust lo dice con
`.right("edit_library")` después de `reg.command(…)`. Cada comando se ejecuta con los derechos del usuario sobre el
proyecto abierto (`Plugins::set_rights`, un proyecto compartido: dados por el servidor de proyectos): un derecho que
falta, o un paso que cambia una página sin `edit_pages` o datos del proyecto sin `edit_project`, se rechaza con el
tipo de error `refused` y el proyecto queda como estaba, en el editor, en la línea de comandos y en MCP por igual.
Leer no necesita ningún derecho por función, salvo `export`. Los registros de revisión y los resultados de inspección
necesitan `review` o un derecho de edición, y empezar, liberar o
eliminar una revisión (también con `start_revision`) necesita `release`.

Sean cuales sean los derechos, un paso de un plugin no completa ninguna liberación ni aprobación de seguridad, tampoco cuando una persona inicia el comando en
el editor ([programas y agentes de IA](features/revisions-and-review.md#programas-y-agentes-de-ia)): se rechaza con el tipo de error
`refused`, y lo que cambia en los ajustes de comprobación queda registrado con el id del plugin. El host lee las operaciones
del paso (`openecraft_core::signoff`), un plugin no declara nada para ello. `agents`, `agent_changes` y `suggestions` de
`check_settings` en el proyecto los escribe el host.

`graphics` de un comando, una comprobación, un informe, una exportación o un prompt de `describe` es `false` para uno
que no lee ningún dibujo (`document`, `shapes`, `dimensions`, `images` y `ref_drawings` de una página): sus
peticiones reciben entonces `project` en la forma de ingeniería, cada página sin estos cinco campos, también las
páginas de `revisions` y de su `project` y las desactivadas de `model_options`, de modo que una carpeta de proyecto, que lee
el dibujo de una página solo cuando hace falta, no lee ninguno para él. `"graphics": false` en `plugin.json` es el
valor por defecto de cada entrada del plugin, también de sus paneles, pasos de informe y fuente de informes,
que no tienen `graphics` propio; sin ninguno de los dos, una entrada recibe el proyecto entero, como
antes. Una página del proyecto con el que responde un comando conserva el dibujo de la página enviada con su `id`
(desactivada o no); una página respondida con un `id` nuevo es una página nueva y no conserva ninguno, mientras que la
página del `id` anterior se borra con su dibujo. Una revisión respondida representa a la enviada con su
`name` (en su orden donde los nombres se repiten), si no, cuando se renombró, a la siguiente enviada que ningún nombre
tomó; sus páginas y las de su `project` conservan solo los dibujos de las páginas de esa. Las páginas de una revisión que el
comando añade conservan los del proyecto. Con `"graphics": false` el comando responde sus páginas sin dibujos, y un
dibujo respondido para una página enviada sin dibujo es un error, pues sustituiría un dibujo que el plugin nunca vio:
cada página se envía sin dibujo, así que un comando así no puede añadir una forma, una cota ni una imagen a una página
existente, ni siquiera a una sin nada dibujado, solo a una página que añade; un comando que dibuja en páginas
existentes dice `"graphics": true` u omite el campo. Si no, una página conserva el dibujo enviado donde su dibujo es
ese, comparado por el hash de su archivo gráfico, y un dibujo respondido para una página sustituye al enviado. Un
comando que cambia un campo de una página de una carpeta de proyecto escribe un archivo de página. `API_VERSION` sigue
igual.

Las listas de una página (`symbols`, `wires`, …) y `pages` contienen lo que está vigente. Los elementos de una opción
desactivada de `model_options` están en `switched_off` de su página, cada uno con su `index` en la lista completa y el
`item`, y las páginas desactivadas en `switched_off_pages` de `model_options`. Un plugin que no trabaja con opciones
devuelve ambos tal como los recibió.

Cada comando integrado con el efecto `change` toma el parámetro `start_revision` (`openecraft_api::START_REVISION`, en la
descripción del comando): cuando el cambio editaría páginas liberadas, el host inicia la revisión siguiente justo para
esas páginas y ejecuta el comando otra vez, en el mismo paso de deshacer; sin él el comando falla con un error que nombra
las páginas y el parámetro. Un comando rechaza páginas liberadas con `openecraft_core::model::released::Refusal`
(`refuse()` es el texto del error); un plugin en Rust o externo solo tiene el parámetro si lo declara él mismo.
El host rechaza el paso de cualquier comando, también de un plugin, que cambia una página liberada y la deja liberada.

Las ejecuciones de comprobación con alcance (una página, la selección, un nodo de estructura, un dispositivo,
solo los mensajes aceptados; herramienta `check`) ejecutan una comprobación local con una entrada para algunas páginas
solo en las páginas del alcance, en una llamada: `Check::on_pages(run)` o `.check_pages(|prj, analysis, pages| …)` después de
`reg.check(…)` dan esa entrada, `Plugins::check_run(prj, analysis, &CheckRun { … }, previous)` comprueba un alcance.
Cualquier otra comprobación se ejecuta entera, y solo se guardan sus mensajes en las páginas u objetos del
alcance: un mensaje está en el alcance por su página o por cualquiera de sus objetos (su elemento y `objects`);
un mensaje sin página ni objetos no pertenece a ningún alcance salvo al proyecto entero.

Una comprobación nombra su oficio con `Check::of_trade("fluid")` o `.check_trade("fluid")` después de `reg.check(…)`,
un plugin externo con `"trade"` en `describe` (`electrical`, `fluid`, `process`, `installation`, `mechanical`; vacío,
por defecto: todos los oficios). Un esquema de comprobación que solo conserva algunos oficios
(`set_check_scheme_trades`) no ejecuta las comprobaciones de los demás; una comprobación sin oficio se ejecuta con
cualquier esquema. `list_checks` nombra el oficio de cada comprobación.

`describe` se pide una vez cuando se carga el plugin; las comprobaciones se ejecutan tras
cada cambio del proyecto en el editor, por lo que deben responder con rapidez. Los ajustes
de comprobación del proyecto se aplican también a las incidencias de los plugins: una
comprobación se puede desactivar por su nombre, y sus mensajes sin plantilla comparten el
nombre de la comprobación como código (los cambios de nivel se aplican entonces a todos
ellos) y se pueden aceptar uno a uno.

Los artículos pueden fijar `symbol` a la clave de una definición de símbolo del proyecto.
La lógica compartida de colocación de artículos usa esa definición en el editor, la CLI y
MCP. Una clave vacía mantiene la selección existente basada en plantillas. `source_data` en
los artículos y en las definiciones de símbolo puede conservar identificadores del
importador y propiedades del proveedor como JSON.
`Project.import_sources` asigna identificadores de origen estables a conjuntos de datos
JSON, incluidos los registros que no tienen una superficie de edición nativa. Estos campos
son opcionales para los archivos más antiguos.

Los clips de macro nativos portables pueden llevar `symbol_defs`, una matriz de
definiciones de símbolo del proyecto. Insertar un clip instala las definiciones que faltan
y renombra las claves entrantes en conflicto, conservando las ediciones locales y
actualizando las instancias entrantes. El mapa opcional `devices` y la matriz `parts`
llevan las asignaciones de dispositivos y los registros de catálogo.
La inserción renombra las asignaciones de dispositivos junto con sus instancias e instala
los artículos que faltan sin sobrescribir los registros de catálogo locales. `Part.symbol`
sigue a las definiciones renombradas.
Las vistas previas de macro resuelven las definiciones incluidas antes de consultar el
proyecto de destino.
El
comando `insert_macro` acepta una macro nativa como cadena JSON más `page`, `x`
e `y`. Una macro con `autoconnect` (una macro de ventana de EPLAN, que no contiene
cables) traza las conexiones automáticas entre sus propios objetos, que pertenecen a su
caja de macro; el resultado las cuenta en `wires`. El editor, la CLI y MCP exponen el mismo comando. Los objetos de parámetros grandes
de la CLI se pueden suministrar como `--json @parameters.json` para evitar los límites de
argumentos del intérprete de comandos.
Una macro puede llevar `properties`, las definiciones de propiedades de usuario que usan
sus valores (opcional; las macros antiguas no tienen). Al insertar una macro, el ajuste
de proyecto `accept_properties_from_macros` (`ask`, `always`, `never`) decide si las
definiciones que faltan en el proyecto se fusionan en su base de propiedades (por ID y
luego por clave, como `import_property_library`). `insert_macro` trata `ask` como
`always`; solo el editor pregunta. Una definición cuyo ID ya tiene otra definición del
proyecto recibe un ID nuevo. `set_accept_properties_from_macros` (`value`: `ask`,
`always` o `never`; sin `value` informa del ajuste) cambia el ajuste.
Los pines de los símbolos de usuario pueden fijar `internal: true` para los nodos de
fijación de puentes. Siguen participando en los puentes locales pero no aparecen como
extremos físicos de dispositivo. Un hilo que pasa por un pin interno se conecta a él; los
demás pines necesitan allí un extremo de hilo.
`find_shorts` nombra los hilos, símbolos y puentes que unen los potenciales cuyo
cortocircuito comunica la verificación; `together` indica que hay que quitarlos todos para
separar los potenciales.
`list_nets` expone la pertenencia nativa por identificador de símbolo e índice de pin
basado en cero; su matriz `pins` contiene los extremos físicos de dispositivo. La matriz
adicional `connection_points` incluye los puntos de fijación de nodos de conexión y de
puentes internos que pertenecen a una red cableada o física, sin añadir extremos de
dispositivo ni redes vacías. Los importadores pueden verificar los caminos que terminan en
estos puntos mediante el mismo comando en el editor, la CLI y MCP.
`bridge_terminals` es verdadero por defecto y se puede desactivar para tramos de hilo
individuales.
`list_connections` devuelve los destinos físicos de hilo de pin a pin como objetos `from` y
`to` que contienen un identificador de símbolo y un índice de pin basado en cero, junto con
el potencial, el número de conductor, el color, la sección, el cable y el núcleo. Los
puentes internos de dispositivo conservan la continuidad eléctrica sin crear hilos externos
de fabricación.
Los símbolos de nodo de conexión de usuario pueden fijar `directed_junction: true`: sus
`bridges` describen entonces también los caminos físicos de destino entre puertos
separados. `set_symbol_junction_paths`
acepta una clave de símbolo y `paths: {"links": [[0, 1], [0, 2]], "directed": true}`;
el editor de símbolos expone los mismos caminos. La propiedad de página
`page.use_drawn_wire_targets` conserva las derivaciones explícitas en los puntos de
conexión de los dispositivos y sigue los hilos a través de los puentes internos de los
dispositivos. En esas páginas y en las páginas con nodos de conexión explícitos, los pines
de un símbolo en la misma posición cuentan como una sola fijación.
Los símbolos de usuario pueden suministrar `pin_directions`, un mapa de índices de pin
basados en cero a máscaras de dirección locales (arriba 1, derecha 2, abajo 4,
izquierda 8). Las entradas omitidas permiten todos los lados; cero desactiva los contactos laterales
automáticos. Las direcciones siguen el giro y la simetría de la instancia. Los extremos de
hilo guardados siempre conectan. `set_pin_connection_directions`
acepta `symbol`, `pin` y `directions` (`"up,right"`, `"all"` o `"none"`); el
editor de símbolos expone las mismas direcciones. Los hilos automáticos nuevos usan estas
direcciones.
Los símbolos de usuario también pueden suministrar `pin_label_sides`, un mapa de índices de
pin basados en cero al lado (`left`, `right`, `above`, `below`, en la orientación propia
del símbolo) que la colocación automática prueba primero para la designación de ese punto
de conexión; si está ocupado, siguen los demás lados. `set_pin_designation_side` acepta
`symbol`, `pin` y `side` (uno de ellos o `auto`); el editor de símbolos expone los mismos
lados.
Los símbolos de usuario pueden declarar `inputs`, una lista de parámetros con `name`, `kind` (`bool`,
`number` o `text`), `default` y `values` (los valores que admiten; vacío: todos). Un punto de conexión
con `when` y un gráfico de la forma `{"When": {"when": "outlets >= 2", "draw": {…}}}` solo están
presentes mientras esta condición del lenguaje de formato se cumple para los valores del símbolo
colocado, que forman parte de su clave: `user:socket?outlets=3&usb=true`. Una condición que no se puede
decidir muestra su elemento. `set_symbol_inputs` (`id`, `values`: `{"outlets": 3, "usb": null}`) define
valores de un símbolo colocado, `define_symbol_inputs` (`symbol`, `inputs`, `pins`, `graphics`) las
entradas y condiciones de un símbolo de usuario; ambos rechazan quitar un punto de conexión que tiene un
hilo. La comprobación `symbol_inputs` notifica valores ausentes o erróneos y condiciones que no
funcionan.
Un símbolo de usuario con `retired` (omitido cuando es false) ya no se ofrece: `retire_symbol_definition` (`symbol`,
`retired`, por defecto true) lo establece, `list_symbols` lo omite salvo que `query` sea exactamente su clave o nombre y
entonces lo marca `retired`, y `list_symbol_replacements` lo omite igual que los símbolos con más puntos de conexión que los
colocados. Todos los comandos siguen aceptando su clave. `same_category` en `list_symbol_replacements` indica los símbolos
de la misma categoría de función.
La propiedad de página `page.explicit_wire_junctions` hace que los cruces de un extremo con
el interior de un hilo no conduzcan salvo que un nodo de conexión los una, y los puertos de
dispositivo conectan solo con extremos de hilo dibujados. Las fijaciones internas de
carril y los puertos de nodo de conexión conservan los contactos laterales. Los puntos de
conexión dibujados y las comprobaciones de extremos abiertos usan las mismas reglas.
`device_box_roles` añade `SymbolInst.box_role` a las cajas de dispositivo: `extension` añade puntos de conexión al
dispositivo del identificador de la caja, `view` muestra puntos de conexión que ya tiene y los conecta entre
páginas por dispositivo y designación; el valor por defecto `device` se omite en el archivo.
`device_box_outline` añade a las cajas de dispositivo `SymbolInst.outline` (esquinas `{"x", "y"}` relativas a
`pos`, antes del giro; vacío para un rectángulo, si no `size` es la extensión) y `SymbolInst.scale_texts` (sus
textos a la escala de la página, solo en páginas de esquema); ambos se omiten en el archivo con su valor por defecto.
Una instancia de interrupción puede almacenar `function.connection_scope` en sus `values`.
Los puntos se conectan y se referencian de forma cruzada solo con otros del mismo ámbito y
la misma etiqueta; un ámbito vacío mantiene el comportamiento existente en todo el
proyecto. La etiqueta sigue siendo el nombre mostrado. Esta propiedad se puede editar
mediante la base de datos de propiedades en el editor y los comandos de propiedades
compartidos de CLI/MCP.
Los símbolos de usuario pueden suministrar `fluid_ports`, un mapa de índices de pin basados
en cero a
`supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`,
`measuring` o `passage`. Una entrada omitida mantiene la inferencia basada en la
designación.
Estos roles sobreviven a las copias de biblioteca, a las macros portables y a la
serialización del proyecto;
`list_symbols` los expone y `set_fluid_port_role` edita o borra una entrada
(`role: "automatic"`) mediante el panel Plugins del editor, la CLI y MCP. El editor de
símbolos ofrece también el rol en el punto de conexión de fluido seleccionado.
`FieldKind::TagName` muestra el nombre del dispositivo sin la estructura heredada mientras
sigue vinculado al identificador de la instancia. Los marcos pueden fijar `visible: false`
cuando el dibujo importado incluye su propio borde y cajetín; la geometría del papel sigue
disponible. `ZeroBasedNumbers` se admite para las etiquetas de columna de los planos de
origen.
Las imágenes de dibujo PNG, incluidas las imágenes con paleta y la transparencia, se
exportan a PDF con una máscara suave de imagen.
`Func::Graphic` mantiene los dibujos decorativos fuera de la identificación de dispositivos
y de la evaluación de la lista de redes, conservando primitivas de símbolo editables.

Las definiciones de símbolo del proyecto pueden contener una primitiva de dibujo `Image`.
Lleva un `name` de archivo, `data` codificados en base64 y cuatro `corners` en
coordenadas locales del símbolo, ordenadas arriba a la izquierda, arriba a la derecha,
abajo a la derecha, abajo a la izquierda.
El editor y la salida SVG/PDF aplican a estas esquinas el giro y la simetría del símbolo.
Las representaciones existentes de primitivas de dibujo se admiten junto con las imágenes.

Los símbolos de usuario pueden especificar un `domain` de `Electrical`, `Fluid` o `Process`.
Los archivos de símbolos más antiguos toman `Electrical` por defecto. Los puntos de conexión
de fluido y de proceso participan en las redes de fluido, y conectarlos a un pin eléctrico
se notifica como una red mixta.

Las primitivas `Field` aceptan un `angle` opcional en grados con la misma convención que el
texto de los símbolos. Omitirlo mantiene el comportamiento histórico de etiqueta
horizontal. Su `kind` puede ser también `{"Pin": 0}` (índice de pin basado en cero), que
sigue la designación de conexión de la instancia colocada. La designación mostrada de un
borne usa `Label`.

La función `Auxiliary` representa una función de dispositivo adicional con pines eléctricos
y una referencia cruzada a su función principal, sin inventar un tipo de contacto.
`Junction` no tiene identificador de dispositivo y conecta solo los caminos listados en sus
puentes. Sus puntos de conexión son nodos locales de tendido y se excluyen de los extremos
de dispositivo de la lista de redes.

Los hilos pueden fijar `hide_labels: true` cuando sus números de hilo y sus etiquetas de
cable/núcleo ya están dibujados como anotaciones separadas. Las propiedades eléctricas y
los informes siguen disponibles. El panel de propiedades del hilo y el comando
`update_wire` pueden restaurar las etiquetas automáticas; los hilos nuevos muestran las
etiquetas por defecto.

Hay un ejemplo completo en [`examples/plugins/page_notes`](../../examples/plugins/page_notes). [`examples/plugins/measuring_points`](../../examples/plugins/measuring_points) guarda registros propios, añade una operación y rechaza una eliminación.

### Plugins WASM

Un plugin también puede ser un módulo WebAssembly, que se ejecuta en un entorno aislado: no alcanza archivos, red, reloj ni números aleatorios, solo las solicitudes que recibe. Es un único archivo para todos los sistemas operativos. Su `plugin.json` tiene `wasm` en lugar de `run`:

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "api": 2,
  "wasm": "my_plugin.wasm",
  "capabilities": ["read_project"]
}
```

`wasm` es el nombre de un archivo de la carpeta del plugin que termina en `.wasm`; una firma del plugin lo cubre. Las solicitudes y respuestas son las del protocolo anterior. El módulo exporta su memoria `memory` y dos funciones: `oec_alloc(len: i32) -> i32` da la dirección en la que el host escribe una solicitud de `len` bytes, `oec_request(address: i32, len: i32) -> i64` la responde con la dirección de la respuesta en los 32 bits superiores y su longitud en los 32 bits inferiores. Un módulo que importa algo, WASI incluido, se rechaza con los nombres que pide. Cada solicitud recibe una instancia nueva, así que nada queda en memoria de una a otra.

`capabilities` nombra lo que puede hacer el plugin:

| Capacidad | Necesaria para |
| --- | --- |
| `read_project` | cada entrada cuya solicitud lleva el proyecto: comprobaciones, informes, pasos de informe, exportadores, paneles, prompts, operaciones, `before_removal`, `property_editors`, `report_source` y comandos sin `"needs_project": false` |
| `edit_project` | comandos con un `effect` distinto de `read`, operaciones, `mergers` y eventos con `edits` |

Un plugin que describe una entrada sin la capacidad necesaria no se carga, y tampoco uno con una capacidad que el host no conoce. Un archivo para importar lo ha elegido el usuario y no necesita ninguna capacidad.

- **`reads` es obligatorio** para cada comprobación, informe y paso de informe (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`): el plugin recibe solo esas partes del proyecto y de su análisis, y su resultado se conserva hasta que cambia una de ellas, el idioma o el plugin. En una carpeta de proyecto, los hallazgos de sus comprobaciones se conservan también de una sesión a la siguiente, según el contenido del módulo y de lo que recibió: un proyecto abierto de nuevo solo pregunta al plugin por lo que ha cambiado.
- **Límites:** un módulo de 16 MB, 3 GB de memoria y 250 mil millones de pasos por solicitud (contados, no cronometrados: el resultado es el mismo en cada ordenador), 30 mil millones para un evento o un editor de propiedades y 20 mil millones para `before_removal`. El ejemplo lee un proyecto de 5.000 páginas con todos los dibujos en 110 mil millones de pasos y 2 GB, sin ellos en 24 mil millones y 0,4 GB. Una solicitud que alcanza un límite falla con un mensaje que lo nombra y no se repite mientras siga siendo la misma. Las comprobaciones terminan cuando se cancela su ejecución, `before_removal` a los 2 segundos.
- **No disponibles:** `plc_gateways` y el `interval` de los eventos.
- El editor web solo carga plugins WASM, desde un archivo (Gestionar plugins › Cargar plugin WASM…): un archivo ZIP con `plugin.json` y el módulo. Los conserva en el navegador, y sus comprobaciones se ejecutan en un worker de la página. El editor de escritorio también carga un archivo así. Antes de cargar un plugin sin firma, o firmado con una clave que nadie ha confirmado, el editor nombra al autor, la firma y lo que puede hacer, y pregunta si confía en él; su tarjeta también los nombra. Un plugin en el que usted confió se conserva y no se vuelve a preguntar por él; por otra versión, sí. Un archivo ZIP cuya firma no coincide con sus archivos se rechaza. Un plugin conservado que ya no se carga sigue conservado hasta que usted lo quite.

Hay un ejemplo completo con su código fuente en Rust en [`examples/plugins/wasm_sample`](../../examples/plugins/wasm_sample).

### Coordenadas de los dibujos CAD

Las herramientas `import_dxf` e `import_dwg` de CLI/MCP devuelven `source_bounds` (los
puntos `min` y `max` en milímetros del dibujo decodificado, Y hacia arriba) y `page_origin`
(la posición en la página del límite superior izquierdo del origen), junto con `scale`.
Para un punto de página importado `p`, sus coordenadas de origen son `source_bounds.min.x +
(p.x - page_origin.x) / scale` y `source_bounds.max.y -
(p.y - page_origin.y) / scale`. Esto incluye la conversión de unidades del dibujo y permite
a los importadores externos aplicar una ventana gráfica definida en el origen. La
colocación existente en la página y los valores por defecto de los parámetros no cambian.

### Macros de ventana de EPLAN

El plugin de dibujo acepta XML de macros de ventana PXF con `import_ema` (parámetro `xml`). Su resultado lista las definiciones de símbolo nativas, los tipos de función, los identificadores de variante, las macros (`macros`: una por tipo de representación, con sus variantes y conjuntos de valores) y las referencias sin resolver. Una reimportación conserva las definiciones editadas localmente. El comando `place_part` acepta una clave de símbolo `variant` opcional: una variante importada del artículo, o cualquier símbolo del proyecto (dibujado o importado de KiCad) cuyos puntos de conexión son los de una función del artículo. La herramienta de archivos `import_eplan_symbols` de CLI y MCP lee un EMA, un EDZ, un XML de artículo acompañante o una carpeta de proveedor con un número de artículo seleccionado; sin número de artículo importa todas las macros de ventana bajo la carpeta, con un informe por archivo. La biblioteca de símbolos no contiene modelos 3D: una macro de ventana 3D sola da su modelo al artículo del proyecto indicado con `part`; si no, solo se informa de su tamaño. Una macro de ventana 2D no usa `part`.

`import_eplan_symbol_definitions` (plugin de dibujo) lee las definiciones de símbolos `user:eplan-lib:LIBRARY:NUMBER:VARIANT` de una exportación de proyecto de EPLAN (parámetro `xml`, el texto PXF). `symbols` las indica (`IEC_symbol/20/0`, `IEC_symbol/20` para todas las variantes); sin ello, el comando lee los maestros que las macros de los artículos del proyecto no pudieron asignar y que aún no tienen definición, y con `refresh` también las definiciones del proyecto. Su resultado lista las `keys` leídas, el número `added`, las claves sustituidas `replaced` y los símbolos no encontrados `not_found`. `import_eplan_symbols` le pasa un archivo de exportación de proyecto.

`product_designation_fields` anuncia la clase `{"Product":N}` de `Prim::Field`. Muestra los N últimos niveles de la designación de producto del identificador de la instancia actual, excluidos los aspectos de función y de ubicación; cero se comporta como uno. El campo se actualiza tras un renombrado y sobrevive a la serialización de la biblioteca de símbolos y del proyecto. El editor de símbolos expone el número de niveles; los plugins usan la misma primitiva serializada mediante las definiciones de símbolo. Los anfitriones sin esta característica no pueden cargar estas variantes de campo.

`function_text_fields` anuncia la clase `"FunctionText"` de `Prim::Field` y el `default_function_text` opcional de los símbolos de usuario. La colocación compartida inicializa el texto de función nativo de la instancia a partir del valor por defecto de la biblioteca. Los campos representan el valor actual de la instancia, incluido el texto de varias líneas transformado; el bloque automático de identificador omite un texto de función duplicado cuando existe un campo explícito. `list_symbols` devuelve el valor por defecto de la biblioteca.

`function_part_selection` anuncia las referencias a artículos asignados específicas de cada función. La propiedad `function.part_index` selecciona una posición basada en uno entre los artículos del dispositivo y registra su número de artículo en `SymbolInst.values["function.part_number"]`. Quitar artículos anteriores no cambia esta referencia. Un artículo seleccionado que se quita da una selección vacía, la posición cero y una incidencia del proyecto; fijar una posición existente la repara, mientras que borrar la posición restablece la selección automática del primer artículo. Las propiedades `part.*` de una función leen solo su artículo seleccionado; las propiedades de dispositivo conservan su comportamiento agregado. `function.manufacturer` admite un valor explícito editable que tiene prioridad, con el artículo seleccionado como alternativa, y `function.selection_text` conserva el texto de selección introducido con independencia de los números de tipo del catálogo. El comando registrado `list_function_parts` devuelve el artículo seleccionado de cada función y los valores de atributo editables para una inspección por lotes.

`part_pictures` enumera los marcadores de posición de imágenes de artículos (`Prim::PartPicture`): su `source` (`{"part": n}`, el artículo número n del dispositivo, 1 su artículo principal, o `"function"`, el artículo de la función), sus `corners` locales y el nombre de archivo de la imagen `fallback` que se dibuja cuando el artículo no tiene imagen (null: nada). El renderizador ajusta en ellos la imagen del artículo, derecha y sin cambiar sus proporciones.

`property_blocks` anuncia `Prim::PropertyBlock` con filas ordenadas `Property(key)`, `Field(FieldKind)` y `Text(value)`, los vectores locales `pos` y `step`, el `size` de la fuente, el `anchor` horizontal, el `angle` del texto, `align` (`Start`, `Middle`, `End`) y un `color` RGB opcional. El representador compartido del lienzo y de las exportaciones resuelve las propiedades sobre la función original con su identificador completo, omite los valores vacíos y distribuye todas las líneas antes de aplicar las transformaciones del símbolo. Los `default_values` de los símbolos de usuario inicializan las propiedades editables de la instancia durante la colocación compartida; `list_symbols` expone los valores por defecto y los bloques. El editor de símbolos admite la creación y la edición de bloques y de propiedades por defecto.

La característica de proyecto `wire_type` conserva la construcción del conductor en `Wire.wire_type`.
`update_wire` acepta `wire_type`; `list_connections` lo devuelve para cada conexión
física. La tabla de conexiones editable añade Tipo de conductor después de sus nueve
columnas originales; los informes de conexiones incluyen el mismo valor. Vacío significa
sin especificar.

Las clases de conexión (`Project.connection_classes`: `name`, `color`, `cross_section`,
`wire_type`, `description`) dan a los cables valores comunes sin unir sus redes. Un cable
se refiere a una clase por su nombre (`Wire.class`), un punto de definición de conexión
da a su conexión la clase que lleva (`ConnDef.class`); ambos están vacíos y no aparecen en
el archivo mientras no se use ninguna clase. El color y la sección de un cable vienen del
valor por defecto del proyecto, luego del potencial, luego de la clase (la suya, si no la
de un cable unido a él) y luego de lo definido en el cable, en un cable unido a él o en
su punto de definición, ganando el más cercano; renombrar o eliminar una clase cuyos
cables están en páginas publicadas se rechaza sin `start_revision`; `get_page`
(`resulting_color`, `resulting_cross_section`), la lista de cables y las etiquetas de color y
sección de los cables los leen igual, y `list_connections` toma el `wire_type` de la clase donde el cable
no tiene ninguno. Los conductores de un cable mantienen los valores de su cable.
`list_connection_classes` lista las clases con su número de cables, `set_connection_class`
crea o cambia una (`new_name` la renombra junto con sus cables), `remove_connection_class`
elimina una: sus cables y puntos de definición pierden la clase y vuelven a tomar sus
valores del potencial o del valor por defecto (`wires_released`). `update_wire` y
`add_connection_definition` aceptan `class` (vacío: ninguna; un nombre desconocido se
rechaza).

La característica `physical_wire_routes` anuncia el seguimiento de conductores con
conocimiento de los contactos.
`list_connections` incluye `route_traced`, `kind`, `administration`, `part`, `length`, `color_name`, `description`, `group` y `wires` (identificador nativo de página e
identificador de hilo).
Cada conexión tiene además una `key`, sus dos puntos de conexión ordenados, escrita
`<id de símbolo>:<pin>-<id de símbolo>:<pin>` (índice del pin desde 0): intercambiar los
extremos, renombrar o mover la conserva, reconectar un extremo la cambia. Los puntos de una red
de tres o más puntos sin recorridos dibujados (`route_traced` es falso) se encadenan en su
orden en las páginas y en los armarios: otro aparato en la red, otro orden de las páginas u
otro lugar puede dar otros pares y, por tanto, otras claves. Los conductores de cable paralelos
entre los mismos dos puntos son conexiones con la misma clave. El objeto `connection:<key>`
nombra el par de puntos; solo tiene propiedades en una definición de informe con
`"root": "connection"` (`from`, `connection.from`, …).
Un punto de definición de conexión (`ConnDef`) está ligado a su línea: `line` es el
identificador de su hilo y `t` la fracción de la longitud dibujada del hilo desde su extremo `a`
(de 0 a 1); `pos` se mantiene al lado para las versiones que no conocen este vínculo, y un
punto sin línea se liga por su posición al abrir el proyecto. Mover, estirar, curvar o volver a
trazar el hilo, cortarlo con un símbolo insertado y unirlo con un hilo alineado mantienen
el punto en su tramo de la línea; un punto sin línea lo informa la comprobación
`orphan_definition_point`. `targets` se conserva en el archivo,
todavía nada lo usa; `fixed` marca un número puesto a mano.
`place_definition_point` coloca un punto por `line` y `t` (se rechaza fuera de 0 a 1 o
para un hilo que no está en la página); toma los valores de `add_connection_definition`.
Con `line` 0 coloca un punto sin línea que planifica de antemano la conexión entre `from` y
`to`, dos puntos de conexión escritos `<id del símbolo>:<pin>` (se rechaza uno desconocido o
dos veces el mismo): `list_connections` lista esa conexión con los valores del punto y sin
`wires` mientras ninguna conexión dibujada tenga su clave, y un punto cuyo punto de conexión
ya no existe lo informa `orphan_definition_point`. Planificar de nuevo la misma conexión cambia
su punto; un punto planificado cuya conexión está dibujada lo informa
`conflicting_definition_points`. La numeración automática no da su número a
otra conexión.
`place_definition_points` (`page`, una línea de dos `points`, sin ajustar a la cuadrícula) coloca un punto en cada hilo
que cruza la línea y responde `ids`, `points` (`id`, `line`, `x`, `y`) y `wires_changed`; un punto
que ya está allí se reutiliza. `update_definition_points` (`page`, `ids`) cambia solo los valores indicados.
Con `number_only`, un punto da solo el número de su conexión (`ConnDef.number_only`): los comandos que lo colocan o lo cambian le quitan
sus otros valores y rechazan otros nuevos; los hilos conservan los suyos.
Los conductores de un cable llevan conexiones por su clave (hoja de ruta 2.29): `assign_core`
(`cable`, `core`, `connection` como la `key` de `list_connections`; sin ella, el conductor
queda libre) rechaza una conexión que lleva otro conductor, `set_core_spare` marca un
conductor de reserva, `add_shield` (`extent` `all`, `group` con los `cores` que cubre,
`external` o `none` para un cable sin pantalla) y `remove_shield` editan las pantallas, y
`list_cable_cores` lista conductores y pantallas con sus ID y extremos, y las líneas de definición del cable (`lines`). `in_part` de cada conductor y `missing` comparan los conductores con los del artículo (`null`: el artículo no indica ninguno).
`show_shield` (`page`, `id` de una
línea de definición, `name`) dibuja la pantalla de ese nombre en la línea, `shown` false la quita. La pantalla sobre todos
los conductores, o una de extensión `none`, indica si el cable está apantallado y dónde se
conecta su pantalla (`set_cable_shield` la escribe); sin ella lo indican el tipo y el bus del
cable. `add_shield` con lo contrario de esa pantalla la cambia en lugar de añadir otra. `set_shield_point` (`id`, `cable`, `shield` opcional) vincula un símbolo `cable_shield` colocado a una pantalla, cuya conexión dibuja entonces. `shielded` y `shield_ends` de un archivo anterior pasan a ser esa pantalla. Un cable pegado no lleva ninguna conexión. La comprobación `cable_cores`
informa de un conductor cuya conexión no está dibujada, una conexión que llevan dos
conductores, y datos o una pantalla de grupo en un conductor que el cable no tiene. Los hilos
conservan `cable` y `core` hasta que se lean los conductores en su lugar.
`set_core_values` da a un conductor su propio `color` y `cross_section`, que lee la conexión que
lleva donde sus hilos no fijan ninguno (vacío: el color que nombra su designación y la sección del
cable). `set_core_pairs` dice qué conductores están trenzados entre sí: `pairs` da el índice de par de cada conductor en su
orden (`1 1 2 2`, `-` para ninguno), `size` los agrupa (2 para pares, 4 para cuadretes en estrella; los conductores de
protección y los sobrantes no están en ninguno). `list_cable_cores` y `list_connections` lo dan como `pair`, y `cable_cores`
notifica un par de un solo conductor. Un punto de definición de conexión pide un par con `pair` (`ConnDef.pair`): `reassign_cores` da `pair` como
`reason` donde no hay ningún conductor de él, y `list_connections` da lo pedido como `pair_asked`. `unused_cores` lista los conductores de un cable que no llevan ninguna conexión.
`select_line` elige el artículo de un cable de una lista de preselección (`parts`, en orden; sin
ella los artículos de cable con al menos la sección del cable, primero la más cercana y luego
menos conductores): el primero con suficientes
conductores para los conductores en uso y `spares`; un conductor cuya designación no tiene el
artículo toma una libre. `reassign_cores` pone las conexiones de un cable en conductores de su tipo, color y
sección (`all`, `dry_run`) e indica en `not_fitting` aquellas para las que no sirve ninguno. `standard_cable` (`part`; vacío: ninguno) muestra y define el cable cuyos conductores da `add_cable_definition` a las
conexiones cruzadas, sin su artículo ni su tipo.
`generate_lines` crea,
para cada par de dispositivos cuyas conexiones no
tienen cable, un cable con la siguiente identificación libre y un conductor por conexión (las
`connections` dadas, si no las que unen dispositivos de ubicaciones distintas y no están en ningún mazo), con `dry_run`; el
conductor de protección toma el conductor `GNYE`, y se dibuja una línea de definición de cable sobre los hilos, salvo
que `draw` sea `false`. `pages` lo limita a las conexiones de estas páginas, `devices` toma todas las conexiones de
estos dispositivos, `per_function` crea un cable por símbolo de un dispositivo. Una nueva ejecución sustituye lo que
creó la anterior (`generated` en `list_cables`) y conserva su identificación, artículo y longitud;
`delete_generated_cables` lo elimina y `keep_generated_cables` lo convierte en un cable manual, que ninguna ejecución
toca. Los cables que se muestran en páginas liberadas se quedan (`released`), y las conexiones que terminan en una de
ellas solo se cuentan (`connections_on_released_pages`).
`number_cables` da a los cables nuevas identificaciones en el orden del dibujo, por estructura y letras
identificativas (`start`, `step`, `keep_existing`: solo las que tienen un signo de interrogación, `keep_letters`: activado salvo `false`,
`manual_first`, `by_ends`, `cables`, `dry_run`); los cables de páginas liberadas conservan la suya (`released`). `cable_selection` muestra y fija la lista de preselección del proyecto (`list` de objetos con
`part` y `max_voltage`, `spares`, `spares_from`), que `select_line` también toma; `select_cable_parts` elige de ella los
artículos de los cables generados (`cables`, `manual`: también los creados a mano, `dry_run`) e indica en
`not_verified` lo que no se comparó por falta de datos. Un cable con `manual_part` (`set_cable`) no se toca.
`cable_end_rules` muestra y establece las reglas que dicen qué extremo de un cable es su origen (`rules`: objetos con
`by`, uno de `terminal`, `structure`, `letters` y `tag`, `letters` y `end`; `default`); `set_cable` con
`exchange_ends` da la vuelta a un cable, y `list_cables` indica los aparatos en su `source` y `target`.
`generate_lines` numera y elige en el mismo paso con `number` y `select`. La comprobación `core_count_mismatch` informa de un cable cuyo número de conductores difiere de los
que nombra su artículo.
`cable_length_unit` (`unit`: `m` o `ft`) muestra y establece la unidad en que la ventana *Cables* y los informes de cables muestran las longitudes; los comandos toman y dan metros.
`voltage` de `add_cable` y `set_cable` es la tensión nominal de un cable; `list_cable_voltages` la compara con los potenciales de sus conexiones (`status`: `pass`, `fail`, `not_verified`), igual que la comprobación `cable_voltage`.
Una línea agrupa un medio (`media` de `add_cable` y `set_cable`: `cable`, `conduit`, `pipe`, `hose` o
`busbar`). Los conductores de una tubería o línea de mangueras llevan mangueras, por la `key` de `list_hoses`,
y rechazan una conexión eléctrica, como un cable rechaza una manguera; una manguera en un conductor toma la
identificación de la línea como número (`-H1`, con el conductor, `-H1:2`, donde la línea tiene varios).
`cable_cores` informa de un conductor en una conexión del otro medio.
Un mazo posee líneas (D-AG26): sus `lines` (ID de líneas) y sus `wires` sueltos (claves de conexiones que ninguna línea
lleva) sustituyen las `connections` de un archivo más antiguo, que se trasladan a ellos al abrirlo. `set_harness_line`
(`harness`, `line`, `remove`) hace de una línea un miembro, de modo que las conexiones que llevan sus conductores son
hilos del mazo; `list_harnesses` lista sus `lines`. Una conexión que lleva un conductor entra en un mazo con toda su
línea. `create_harness` (`tag`, o el siguiente identificador libre en `structure`), `edit_harness` (`tag`, `description`,
`part`, `length`) y `delete_harness` crean, cambian y eliminan un mazo; `assign_harness` (`harness`, `connections`) pone
conexiones en él, cada una por sus dos extremos (`-S1:13|-K1:A1`) o por su clave, separadas por punto y coma, y las saca
con un `harness` vacío.
`place_harness` (`harness`, `enclosure`) tiende un mazo en una envolvente, de modo que su topología guardada se mueve con
ella y los nodos de sus conectores están en sus aparatos, y `release_harness` lo saca de nuevo.
El número de una conexión está en sus puntos de definición (los puntos colocados primero:
en una conexión entre dos puntos de conexión el más cercano a su origen a lo largo de los
hilos, si no el ID más bajo); la comprobación `conflicting_definition_points` informa de
una conexión cuyos puntos colocados dan valores distintos (sustituye a la comprobación
`connection_definitions`). En sus hilos no hay número: colocar o cambiar un punto pone sus otros
valores en los hilos (`wires_changed` los cuenta) pero no su número. `update_wire number=`
y la numeración de hilos escriben el número en los puntos de la conexión; una conexión sin
punto recibe un punto colocado para su número (`hidden: true`, dibujado solo como número de
hilo). Los números de hilo de un archivo más antiguo pasan a esos puntos al abrirlo.
`get_page`, `trace_wire_routes` y `update_wire` responden con el número de los puntos.
Cuando `route_traced` es falso, la lista de hilos es el ámbito de propiedades existente de
toda la red, no un camino demostrado de punto a punto. Las páginas con nodos de conexión
explícitos mantienen separados los vértices locales de cada hilo hasta que un extremo, un
nodo de conexión o un contacto direccional de pin válidos los unen. Estas reglas se aplican
también cuando un cruce pertenece a una misma red por otro camino.

`trace_wire_routes` acepta `routes: {"pairs": [{"from": {"symbol": 12, "pin": 0},
"to": {"symbol": 34, "pin": 0}}]}` y devuelve un resultado ordenado para cada par.
Sigue los extremos dibujados locales exactos, incluidos los puntos de interrupción
virtuales, sin saltar entre nombres iguales de potencial o de interrupción. Cada resultado
tiene `route_traced` y `wires` con los identificadores nativos de página/segmento y sus
propiedades de conductor.
Esto verifica una derivación concreta aunque la lista de cableado físico elija otro camino
válido a través de una red con nombre. Un extremo no válido o desconectado no tiene camino
seguido.

### Canales completos de los módulos de PLC

La característica de proyecto `multi_channel_plc` anuncia `UserSymbol.plc_channels`, expuesto también por `list_symbols`. Cada definición de canal contiene una `key` estable, un `index` direccional basado en cero, una dirección `input` opcional, `analog`, `data_type`, `designation`, los `pins` físicos basados en cero y un `signal_pin` opcional. Los metadatos existentes `plc_channel` de un solo canal siguen admitiéndose. Un punto de conexión PLC suelto sin canales (`plc_in`, `plc_out`, `plc_ai`, `plc_ao` y sus copias) indica su dirección y su señal en `UserSymbol.plc_point`: `digital_input`, `digital_output`, `analog_input` o `analog_output`, expuesto también por `list_symbols`.

Los valores de instancia de los canales usan las claves de propiedad basadas en uno `function.plc_address[1]`, `function.plc_symbol[1]`, `function.plc_comment[1]` y `function.plc_data_type[1]`. Las definiciones de biblioteca deben dejar vacíos las direcciones configuradas y los nombres de señal. Los bloques de propiedades pueden referirse a estas claves para mostrar la configuración actual. `get_plc_points` devuelve una fila por canal con sus índices de pin físicos; `set_plc_channel` edita un canal mediante un identificador de símbolo y un índice de canal basado en cero. Las claves de fila de la tabla de PLC usan `symbol_id:channel_index` para los módulos completos y conservan los identificadores numéricos de símbolo para los puntos individuales heredados. Los canales en blanco y sin dirección se excluyen de las exportaciones de variables de PLC.

### Representaciones vinculadas de canales de PLC

La característica `linked_plc_channels` añade `SymbolInst.plc_bindings`, un mapa de índices de canal basados en cero a `{group, primary}`. Un grupo no vacío identifica el mismo canal lógico en las representaciones con el mismo identificador completo de dispositivo. Fije `primary` en la representación eléctrica cuyos pines físicos y cuya ubicación deben usarse para la navegación de E/S. Los identificadores completos de dispositivo distintos mantienen independientes los dispositivos copiados.

El resumen PLC, los recuentos de hardware, las tablas y las exportaciones de variables usan canales lógicos. Las ediciones de canal, las ediciones de propiedades de canal indexadas, el redireccionamiento de tarjetas y la importación de tablas de símbolos actualizan todas las vistas vinculadas; una vista liberada rechaza toda la edición del canal. Los valores introducidos existentes siguen almacenados en cada vista. Los campos mostrados vacíos pueden recurrir a otra vista vinculada. `get_plc_points` devuelve por defecto filas de E/S lógicas; `representations:true` devuelve todas las representaciones del esquema con sus propios valores almacenados, índices de pin físicos y metadatos de vinculación para verificar una importación sin pérdidas.

La característica `plc_channel_indices` añade el `ChannelBinding.index` opcional, el número de canal de hardware relativo a la tarjeta. Almacene el número de hardware del resumen del módulo en cada vista vinculada, incluso cuando una vista eléctrica contiene un solo canal local. `get_plc_points.hardware_index` expone este número por separado del índice `channel` local del símbolo que usa `set_plc_channel`. El redireccionamiento y la designación lógica del canal usan el número de hardware. Las vinculaciones más antiguas sin un número explícito recurren a la definición de módulo vinculada más completa, lo que mantiene utilizables los proyectos continuados tras reordenar las hojas.

Los artículos que representan módulos de PLC completos usan una `FunctionTemplate` por canal, con `PlcInput`, `PlcOutput`, `PlcAnalogInput` o `PlcAnalogOutput` y las designaciones de los pines físicos de ese canal. Deje vacías las descripciones de señal reutilizables. El uso de funciones nativo y los cálculos de reserva cuentan una vez los canales de esquema vinculados y excluyen los gráficos de armario. `list_device_descriptions` incluye las capacidades de función analógicas; `list_unplaced` reconoce los canales de módulo ocupados por la identidad de hardware, con independencia del texto de dirección configurado.

`set_plc_card` conserva las direcciones de canal introducidas para los cambios que solo afectan a los metadatos. Suministrar `start_byte`, `output_byte`, `readdress:true` o un `slot` de Rockwell reconstruye las direcciones a partir de la configuración. Una descripción de cabecera importada con puertos vacíos y sin bus configurado mantiene una lista de puertos vacía; no adquiere una interfaz PROFINET inferida.

Los bastidores son filas de su estación (`racks` de una estación en `get_plc_hardware`: número, ranuras, artículo). `set_rack` crea o modifica uno, `remove_rack` lo elimina y deja sus tarjetas en la estación sin bastidor. Una tarjeta se refiere a su bastidor por un ID oculto; `set_plc_card` toma el número de bastidor de la estación de la tarjeta y crea el bastidor cuando la estación no tiene ninguno con ese número. `plc_hardware` informa de una tarjeta en un bastidor que su estación no tiene y de una ranura más allá de las ranuras de su bastidor.

La estructura PLC (F10.1): `set_configuration_project` crea, renombra o elimina un proyecto de configuración, que agrupa estaciones para un intercambio (`configurations` en `get_plc_hardware`); `set_station` lo toma como `configuration`, por su nombre, y una estación se refiere a él por un ID oculto. `set_plc_card` fija los datos de estructura de una tarjeta: `cpu` con su `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor` y `on_head` (colocada sobre la estación de cabecera de su bastidor; una estación de cabecera es una tarjeta con la CPU o el acoplador de bus), y rechaza una identificación que no es un dispositivo PLC (una caja PLC del esquema, una tarjeta ya configurada o un dispositivo con un artículo PLC). `set_plc_subdevice` edita hasta 12 subdispositivos de una tarjeta por su índice (nombre, posición, bytes de inicio, longitudes de datos, direcciones de seguridad, designación de tipo, índice en el archivo con su prefijo `D/`, `R/`, `DAP/` o `M/`). Las tarjetas de un bastidor se listan en el orden de su tabla (`cards` de un bastidor): `move_plc_card` pone una delante de otra, `number_rack` numera sus ranuras en ese orden desde `start` con `step`; el informe `plc_racks` lista las tarjetas de cada bastidor en ese orden con ranura, designación de tipo, nombre de la tarjeta (`description` de `set_plc_card`) y funciones. Los nombres de proyectos de configuración y de CPU no contienen punto. `plc_hardware` informa de un proyecto de configuración sin CPU en un bastidor principal, una CPU sin nombre, un nombre de CPU usado dos veces, una tarjeta sobre una estación de cabecera que su bastidor no tiene y subdispositivos sin nombre o posición o con un índice o una posición usados dos veces.

Puntos PLC y accionamientos (F10.1): `set_plc_point` establece el grupo de definición de función de un punto PLC (`group`: `io`, `power_supply`, `card_supply` o `variable`, la propiedad `plc.function_group`) y el subdispositivo de su tarjeta al que pertenece (`subdevice`, de 1 a 12, `plc.subdevice`). Un punto de alimentación (`power_supply`, `card_supply`) no tiene dirección de señal y no recibe dirección: `get_plc_points` lo lista con el tipo `PS` o `CS`, y varios pueden compartir una descripción. Una tarjeta se direcciona desde su byte inicial, los puntos de un subdispositivo desde los bytes iniciales del subdispositivo; los de un subdispositivo sin bytes iniciales cuentan con la tarjeta (`readdress`). `set_drive` pone una función en un accionamiento por un nombre (`function.drive[1]` a `function.drive[64]`) o la saca de uno, y establece su tipo de dispositivo (`function.drive_device_type`; una función sin tipo propio muestra el de su artículo, `part.drive_device_type`); `get_drives` lista los accionamientos con sus funciones. `plc_hardware` informa de un punto que nombra un subdispositivo que su tarjeta no tiene.

Canales PLC (F10.2): `set_plc_point` también establece la designación del canal de un punto (`channel`, la propiedad `plc.channel_designation`), su tipo de señal (`signal_type`: `DI`, `DO`, `AI`, `AO`, `F-DI`, `F-DO`, o dos de ellos como `DI/DO` para un punto multifunción, `plc.signal_type`), su rango de señal (`signal_range`, `plc.signal_range`) y su tipo de datos (`data_type`, `plc.data_type`). Un punto sin valor propio muestra el del punto que su tarjeta conserva con su designación y, después, el de la plantilla de función del artículo de la tarjeta que rellena: una plantilla tiene los campos opcionales `channel`, `signal_type`, `signal_range` y `data_type`. `get_plc_points` da `signal_type`, `signal_range` y `placed`; un punto de dos funciones tiene el tipo de ambas (`DI/DO`), y su dirección y su dirección PLC siguen siendo las de su símbolo. `set_plc_card_point` conserva un punto en una tarjeta sin símbolo colocado (`card`, `designation` única en la tarjeta, datos de canal, `address`, `symbolic`, `comment`; `remove`): `get_plc_points` lo lista con `placed: false` y las funciones no colocadas lo ofrecen hasta que se coloca un punto de la tarjeta con su designación. Las funciones PLC abiertas del artículo de una tarjeta sin descripción de dispositivo también se ofrecen allí, con su canal y su rango de señal. `set_plc_free_address` conserva una dirección simbólica libre en una tarjeta (F10.6): un estado sin canal ni punto (`symbolic`, `address` como `M10.0` o `MW20`, `data_type`, `comment`; `new_symbolic`, `remove`). `get_plc_hardware` la lista como `free_addresses` del módulo; las exportaciones tabla de símbolos, IEC 61131-3, TIA Portal, STEP 7 y PLCnext la escriben, y la importación de una tabla de símbolos toma su nombre y su comentario.

Canales de seguridad, puntos de alimentación y adopción del identificador (F10.2): los puntos de seguridad de una tarjeta (tipo de señal `F-DI` o `F-DO`, o la propiedad `plc.fail_safe`) que comparten una designación de canal son un par de canales de seguridad, del que un punto es el activo (`set_plc_point` `active`, la propiedad `plc.active_channel`); `get_plc_points` da `fail_safe` y `active`. `terminal_strips_and_plc` informa de un par sin punto activo o con varios; los puntos de un par comparten su dirección simbólica, que ningún otro punto ni otro par puede usar. Un punto de alimentación (`power_supply`) sin designación de canal propia muestra el canal del punto de E/S más cercano de su tarjeta por encima de él en su página. Un punto PLC suelto que se coloca toma la tarjeta de la caja de dispositivo en la que está, luego la del símbolo PLC en la dirección de búsqueda de la página (`page.search_direction`, `project.search_direction`) y luego la tarjeta colocada en último lugar.

Direcciones simbólicas (F10.6): un punto PLC tiene tres direcciones simbólicas. La introducida (`symbolic` de `set_plc_point`, la propiedad `plc.symbolic`) prevalece sobre la determinada; la mostrada es la introducida, si no la determinada, y las exportaciones de la tabla de símbolos, los informes PLC y la comprobación de direcciones simbólicas usadas dos veces toman la mostrada. Con el ajuste de proyecto `project.plc_symbolic_automatic` (`set_setting`) el seguimiento de destino la determina: la identificación del dispositivo al que lleva la conexión del punto a través de bornes y conectores, si no el borne o conector alcanzado en último lugar. Con `project.plc_symbolic_fallback` un punto cuya búsqueda no encuentra nada recibe su dirección. `target_search: false` (la propiedad `plc.no_target_search`) omite la búsqueda, de modo que se aplica la alternativa. `get_plc_points` da `symbolic` (la mostrada), `symbolic_entered` y `symbolic_determined`. Una entrada busca un sensor, interruptor o contacto y pasa por alto los actuadores, una salida al revés, salvo que `project.plc_targets_alike` esté activado. Una estación nueva recibe el esquema de direcciones de `project.plc_scheme` (`siemens`, `iec` o `rockwell`) si no se indica ninguno (F10.9). El editor muestra estos ajustes en *Ajustes › PLC*. Una dirección simbólica puede estar en un tipo de datos definido por el usuario del programa PLC: `udt_name` y `udt_type` de `set_plc_point` (las propiedades `plc.udt_name` y `plc.udt_type`, sin punto). `get_plc_points` da la dirección completa en `symbolic_full` (`Motor1.Start`); debe ser única en su espacio de direcciones y da nombre a las variables de las exportaciones.

Las áreas de direcciones (`areas` de un módulo en `get_plc_hardware`, como `I0:16`: entradas o salidas, byte inicial, tamaño en bits) se derivan de los bytes iniciales y de la descripción de una tarjeta. `set_plc_card` toma `areas` para guardarlas, lo que también fija los bytes iniciales; un nuevo byte inicial desplaza consigo las áreas guardadas, y un texto vacío vuelve a las derivadas. `plc_hardware` informa de dos tarjetas de un mismo espacio de direcciones cuyas áreas comparten un bit. `terminal_strips_and_plc` informa de una dirección simbólica usada por más de un punto de un espacio de direcciones, sin distinguir mayúsculas y minúsculas.

Un accionamiento, una isla de válvulas o un convertidor en un bus que no es una estación tiene puertos de bus propios (`bus_ports` en `get_plc_hardware`: dispositivo, puerto, tipo, sistema de bus, dirección). `set_bus_port` crea o modifica uno, `remove_bus_port` lo elimina con sus conexiones. `connect_ports` y `disconnect_port` toman un puerto como `station:port` o `device:port`; un puerto sin sistema de bus se une al de su conexión. `plc_hardware` comprueba estos dispositivos como estaciones: una dirección usada dos veces, un dispositivo sin conectar, un puerto de otro tipo de bus. Los archivos AutomationML solo contienen estaciones.

La conversión del esquema de estación incluye los canales digitales de los módulos completos y sus representaciones vinculadas. Conserva cada desplazamiento de dirección configurado y cada nombre de señal. El texto de dirección personalizado que no es una dirección digital admitida no cambia.

La característica `explicit_panel_mounts` admite `EnclosureKind::Assembly`, un lienzo de montaje abierto sin geometría implícita de carcasa ni de placa, e `ItemKind::MountingPlate`, un elemento explícito con posición, tamaño y grosor definidos. Los elementos de placa explícitos suprimen además la placa por defecto de un armario. Las coordenadas siguen en el sistema de referencia común de la envolvente. `PanelItem.mounted_on` hace referencia a otro elemento de la misma envolvente; `mounting_explicit:true` distingue un elemento explícitamente libre de la colocación en carril inferida heredada. `rail_mount_override:true` conserva la referencia de la instancia durante la carga nativa y la actualización de artículos. `rail_vertical:true` mide la referencia transversal al carril a lo largo de x en lugar de y.

Use `add_enclosure` / `set_enclosure` con `assembly:true`, `place_mounting_plate` y `set_panel_item` con `mounted_on`, las dimensiones, `rail_offset`, `clip_on`, `rail_vertical` y `rail_mount_override`. Los desplazamientos y los cambios de profundidad del elemento padre arrastran a los descendientes una vez, incluidos los soportes anidados. Los elementos separados explícitamente mantienen su posición. Las listas de elementos exponen los campos de montaje. Las copias portables y las copias en patrón reasignan las referencias de montaje internas; eliminar un soporte separa a los hijos que quedan. Tanto los carriles horizontales como los verticales admiten el ajuste y la disposición. Los datos de proyecto originales sin estos campos opcionales conservan el comportamiento heredado.

`list_mounting_points` lista los puntos de montaje de un armario con su lugar en la cara: los de los carriles (`line`, `start`, `center`, `end`) y los nueve puntos (`top_left`, `top`, `top_right`, `left`, `middle`, `right`, `bottom_left`, `bottom`, `bottom_right`) de las placas de montaje y, como `id` 0 con su `face`, de las caras, dentro de sus rebordes. También da los puntos de agarre de los dispositivos en el clip de carril (`start`, `center`, `end`). Con un `id` da todos los puntos de agarre y de montaje de ese elemento: los nueve puntos de su dorso y de su frente, y los taladros de su artículo (`hole1`, `hole2`, …). `mount_panel_item` pone un punto de agarre (`handle`) sobre un punto de montaje (`receiver`) del elemento `support`, o de la cara con `support` 0. `start`, `center` y `end` enganchan un dispositivo en un carril (por defecto el más cercano; `rail` también lo nombra) o en su línea (`line`) a una distancia `offset` en mm. Cualquier otro punto de agarre va sobre un punto de una cara, una placa de montaje, un dispositivo o un accesorio, y el centro del elemento tiene que quedar sobre ese soporte. El elemento conserva el par (`handle`, `receiver`) cuando se mueve su soporte y lo pierde cuando se le aparta del punto; `holds` indica si los dos puntos siguen coincidiendo.

`set_part_mounting` da a un artículo del proyecto los puntos de montaje de su fabricante: `points` es una lista como `handle foot 10/95/0; receiver front 0/0/60 45 x 90`, cada uno `handle` (punto de agarre) o `receiver` (punto de montaje) con un nombre y su lugar `x/y/z` en mm desde la arista superior izquierda del dorso del artículo (`y` hacia abajo, `z` hacia delante). Uno con tamaño es una superficie de colocación. La respuesta tiene las claves: `point:foot` para un punto, `area:front:top_left`, etc. para los nueve puntos de una superficie. Cada elemento del artículo los tiene junto a los puntos integrados, girados con él. Sobre un punto de su artículo un elemento puede estar donde su centro no queda sobre el soporte. Un punto de agarre delante del dorso del elemento hunde el elemento esa profundidad en el soporte. Los datos del artículo tienen la lista como `mounting_data.points`, la columna CSV es `Mounting points`.

`add_constraint` indica cómo están situados entre sí puntos de dos elementos de un armario: `coincide`, `align`, `distance`, `offset`, `angle`, o `fix` para un elemento que se queda donde está. Un `point` es `origin` (la esquina superior izquierda en la superficie de montaje), `start`, `center` o `end` de un carril o de un clip de carril, o uno de los nueve puntos o un taladro del dorso del elemento; un `axis` es una dirección en el armario. Sin `value` se toma el valor actual. `list_constraints` da el valor medido y el estado `state` (`satisfied`, `broken`). Ningún elemento sigue una restricción: la comprobación `layout_constraints` avisa de una que no se cumple, salvo que `driving` sea false, y de una cuyo elemento se eliminó. `edit_constraint` y `delete_constraint` la cambian y la eliminan.

`add_panel_dimension` dibuja una cota (`kind`: `horizontal`, `vertical` o `aligned`) en una cara (`face`) de un armario. Cada extremo es un lugar en mm (`x1`, `y1` y `x2`, `y2`) o un punto de un elemento (`item`, `point` y `other`, `other_point`; el elemento 0 es la cara), al que entonces sigue. `offset` es la distancia de la línea al primer punto. `list_panel_dimensions` da la `length` en mm y el `text` en las unidades del montaje, que elige `set_layout_units`: `mm`, `in` o `fraction`. Todos los demás comandos siguen en mm.

`save_layout_view` conserva una vista de la vista 3D con el nombre `view`: su armario (`enclosure`), la dirección desde la que se mira (`yaw` y `pitch` en grados), la `distance` en mm al punto mirado (`x`, `y`, `z`) y los ajustes de vista activados (`shown`). Sin `distance` se ajusta todo lo mostrado. `section_axis`, `section_at` y `section_flip` la abren por un plano. Una vista del mismo nombre se reemplaza. `set_layout_view` le da un nombre nuevo (`new_name`) o la convierte en la de inicio (`home`) de su armario, `delete_layout_view` la elimina y `list_layout_views` las lista todas. Solo el editor muestra una vista.

Un elemento de un dispositivo en el diseño del armario aparece dos veces en `list_placements` (hoja de ruta 2.26), como `panel_2d` y como `layout_3d`, ambos con el mismo `id`: es un solo elemento, y un cambio se ve en los dos. La fila `layout_3d` tiene además su posición `pose` en el armario, su tamaño `size` a lo largo de sus propios ejes, `support` con el `id` del carril, la placa o el dispositivo sobre el que está montado y su posición respecto a él, y `room` con el nombre `name` de la sala donde está el armario y su posición en ella; si no, `support` y `room` son `null`. Una posición es un lugar `at` en mm y un giro `rotation` como cuaternión `[x, y, z, w]`, en las coordenadas de la vista 3D: x hacia la derecha, y hacia arriba desde el fondo del armario, z hacia el frente. Los ejes propios parten de la esquina trasera inferior izquierda; en un carril, x va a lo largo de él. Un cliente que cuenta elementos cuenta cada `id` una vez.

La característica `individual_panel_terminals` añade `PanelItem.terminal`: una designación no vacía liga una huella y su propio artículo a un borne de una regleta. Vacío conserva la disposición de la regleta completa. Los puntos físicos, las mallas, el cableado virtual y los extremos de cable 3D resuelven cada borne por separado; las colocaciones repetidas ambiguas no seleccionan un elemento arbitrario. Los artículos seleccionados específicos de cada función dirigen también la disposición de las regletas de bornes. `place_panel_device` crea un dispositivo o un borne con dimensiones explícitas; `set_panel_item` puede editar su designación de borne. `place_panel_device` rechaza un dispositivo entero o un borne ya colocados; las huellas con `single_part` o sin identificador pueden repetirse. `get_panel_points` expone los puntos físicos generados o exactos mediante la API compartida.

La característica `explicit_panel_geometry` conserva `PanelItem.single_part`: la huella representa solo su propio artículo de catálogo incluso sin designación de borne. Las dimensiones de catálogo que faltan pueden generar puntos de conexión no exactos usando la huella de la instancia, sin reescribir el catálogo. Varias vistas físicas se resuelven por el artículo seleccionado solo cuando es único. `Enclosure.no_implicit_plate` suprime la placa por defecto, mientras que `mounting_origin: [x,y,z]` da una referencia explícita de la cara de montaje en coordenadas de la envolvente. Los montajes abiertos toman por defecto la referencia cero y toda la extensión del lienzo; sus espacios de tendido no tienen paredes de armario. Los comandos de añadir y fijar envolventes exponen `implicit_plate`, `mounting_origin` (objeto con x/y/z; vacío lo restablece), `mounting_size` (objeto con width/height para una placa que no está centrada; vacío lo restablece) y `door_hinge` (`left` o `right`, el borde en el que está abisagrada la puerta vista desde el frente), y los comandos de colocación y edición de dispositivos exponen `single_part`. Las placas explícitas aportan su propio artículo a la lista de materiales.

`similar_enclosures` enumera los diez armarios del proyecto más parecidos a un armario `enclosure`, cada uno con su `id`, su `percent`, los `pairs` de elementos que se corresponden y el número de sus `items`. `take_over_enclosure` da a un armario los planos de montaje, el área de la placa y los ajustes de elementos de una plantilla `template` (el nombre o el `id` de un armario) que le faltan. La respuesta da los `planes` nuevos, si se fijó la `plate`, los `items_changed` y en `open` lo que queda por hacer a mano, cada cosa con un motivo `reason` y los ID de sus `items`.

La característica `mounting_planes` conserva `Enclosure.planes`, los planos de montaje de un armario (`id`, `name`, `kind` `plate`, `partition` o `swing_frame`, la cara `base` a la que son paralelos, `x`, `y`, `w`, `h`, `distance`, `thickness`, `part`, `standoff` (vacío: el separador del catálogo con la longitud de `distance`), `hinge`), y el valor de cara `{"Plane":[id, side]}` de los elementos del lado 0 o 1 de un plano así; sus coordenadas se miden sobre la chapa tal como se ve ese lado. Use `add_mounting_plane`, `set_mounting_plane`, `remove_mounting_plane` y `list_mounting_planes`, y las claves de cara `plane1a`, `plane1b`, … allí donde un comando admite una `face`; `mount_in_rack` admite `side` `rear` para los perfiles traseros de un rack de 19 pulgadas. Un host sin esta característica no puede leer un proyecto que use planos de montaje.

La característica `internal_separation` añade el tipo de plano `barrier` (una cubierta de material aislante que divide el armario como una `partition`) y `Enclosure.separation`, la forma de separación interna de un armario según IEC 61439-2 (`Form1`, `Form2a`, `Form2b`, `Form3a`, `Form3b`, `Form4a`, `Form4b`; ausente: no declarada). Use `set_enclosure` con `separation` (`2b`, vacío para borrarla) y `list_compartments`; la comprobación `separation` informa de lo que la forma no admite. Un host sin la característica no puede leer un proyecto con barreras.


La característica `cached_impossible_routes` añade `layout.routing.reuse_failed_searches` (falso por defecto), expuesto también por el comando `routing_rules`. Un proyecto puede conservar explícitamente los resultados imposibles de la búsqueda anticipada tras los cambios de llenado de las canaletas en lugar de repetir búsquedas exhaustivas. Los proyectos ordinarios mantienen el comportamiento de reintento existente. Los caminos correctos en caché siguen requiriendo las comprobaciones de capacidad y de distancia.

La característica `literal_part_quantities` añade `PartRef.total`. Un valor verdadero hace
de `count` la cantidad literal para todo el dispositivo o la regleta (incluido un cero
explícito), en lugar de multiplicar los artículos de borne por las posiciones de la
regleta. El valor falso por defecto conserva el recuento heredado, incluido el valor
heredado de cero como uno. Las referencias automáticas primarias y las literales
adicionales pueden usar el mismo número de artículo; sus cantidades se suman, de modo que
los bornes recién dibujados siguen aumentando el material primario sin multiplicar las
reservas. Los dispositivos literales solo de material aparecen también en `list_devices` y
en la lista de materiales.
Los comandos compartidos `add_device_part` y `set_device_part_quantity` exponen tanto la
cantidad como el modo; el segundo usa un índice de asignación basado en 1. El editor de
artículos del dispositivo expone también el indicador de cantidad total. Las referencias
literales de cero no aportan capacidad de función, piezas, peso, pérdidas de calor ni
cantidad de material.

Cada `PartRef` es una fila de su dispositivo con un `id` propio (hoja de ruta 2.22), un
`role` (`main`, `further` o `accessory`; como mucho un `main` por dispositivo) y, en un
accesorio, `accessory_of`, el ID de la fila a la que acompaña. Una fila escrita sin ID
recibe uno cuando el proyecto sincroniza sus ID, con su rol tomado de los datos del
artículo. `list_devices` da `id` y `role` de cada fila. `replace_device_part` da otro
artículo a una fila y conserva su ID; `remove_device_part` elimina una fila con sus
accesorios. Un proyecto con referencias de artículo se escribe en el formato de archivo más
reciente. Los `required_accessories` de un artículo (un subconjunto de sus `accessories`)
vienen con él: `select_part` añade los que le faltan a su fila principal como filas de
accesorio de ella, salvo que el ajuste `project.skip_required_accessories` esté activado, y
los lista en `accessories`; `add_accessories` añade los que aún le faltan a un dispositivo;
la comprobación `required_accessories` informa de un artículo sin alguno de ellos.
`replace_part` y `replace_device_part` añaden del mismo modo los del nuevo artículo.

`select_part` y `assign_part` de un artículo base toman su variante cuya `variant_rule` se cumple en el
dispositivo (hoja de ruta 4.4); `part` de la respuesta de `select_part` es el artículo tomado. `select_variants` vuelve
a seguir las reglas para un `tag` o todos los dispositivos y lista `changed` (`tag`, `old`, `part`) y `problems`.
`set_part_data` define `description` y `note` de un artículo del proyecto por `language`, su `price` y
`price_unit` por `currency` y su `variant_rule`. Los datos del artículo los tienen como `descriptions`, `notes` (por
código de idioma) y `prices` (por moneda, cada uno `price` y `price_unit`) junto a `description`, `note` y `price`;
el ajuste `project.part_currency` elige la moneda que muestran los informes y las exportaciones.

`paste_part_data` pasa `areas` de los datos del artículo `from` a varios `parts` del proyecto en un solo paso:
`texts`, `classification`, `purchasing`, `technical`, `documents`, `mounting`, `functions`, `macros`, `accessories`,
`components`, `graphics` y `lifecycle`. Un área se toma completa; los números y el fabricante se conservan. La
respuesta da `changed` (`part`, `areas`). `compare_parts` da de 2 a 10 `parts` valor por valor como `rows` (`field`,
`area`, `key` de un valor técnico, `values` en el orden de los artículos, `differs`), con `differences` solo los que difieren.
`copy_project_part` hace del artículo `part` un artículo nuevo `to` y copia también sus `variants` (o `all_variants`):
pertenecen a la copia, y la respuesta tiene sus números nuevos.

`set_part_macro` da a un artículo del proyecto las macros de su fabricante (`native_macro` de los datos del
artículo): `macro` es una macro de ventana en JSON, `panel_macro` el nombre de una macro 3D del proyecto con un
elemento del artículo; sin ninguna de las dos, el artículo no tiene. `place_part` sin `variant` ni `tag` dibuja
entonces la macro de ventana, y la respuesta tiene sus `ids`, `macro_box` y el `tag` del dispositivo, y
`note` cuando una norma del proyecto tiene otra macro con ese nombre: `update_macro` dibujaría esa
en su lugar.
`place_cabinet_device` y `place_accessory` traen los demás elementos de la macro 3D, en un grupo con el elemento
colocado, y los listan en `macro_items`; un dispositivo colocado de nuevo solo se mueve,
en la misma cara con lo que está montado en él.

`list_part_functions` da las funciones de un artículo del proyecto: `function` (su número), `kind`, `pins`,
`description`, `symbol`, `default` y `sizes` (de las conexiones de un artículo de fluidos; `set_part_function` también los establece). `set_part_function` establece el `symbol` con el que se coloca la `function` (la
clave de un símbolo integrado, de uno del proyecto o de una variante de símbolo del artículo, con tantos puntos de
conexión; vacío para el integrado de su tipo) y con `default` la función que coloca `place_part`; responde con la lista.
`open_templates` muestra el `symbol` de una plantilla que nombra uno, y `place_open_template` lo coloca.

`copy_part_symbols` pone en los datos del artículo (`symbols`) copias de los símbolos de proyecto que nombra, con la `date`
dada; `list_part_functions` las da como `symbols` (`key`, `name`, `from_key`, `from_name`, `date`). `save_project_part`
trae al proyecto las copias de su artículo. Cuando el proyecto tiene otro dibujo bajo la clave, decide `clash`: `rename`
(la copia entra con una clave nueva, que el artículo nombra entonces; es lo predeterminado, salvo para un artículo que el
proyecto ya tiene con su propio símbolo), `keep` o `replace`. `use_part_symbols` cambia esa respuesta más tarde.
`parts_save` guarda los datos del artículo tal como están: llame a `copy_part_symbols` antes de que un artículo del
proyecto vaya así al servidor de artículos.

`list_part_variants` da las variantes de símbolo que una importación de EPLAN dio a un artículo del proyecto
(`eplan_variants` de los datos del artículo): `key`, `name`, `description`, `function_type`, `plc_channel`, `default`,
`placeable`, `warnings`, `unresolved` y el `error` de una macro que no se pudo leer. `set_part_variant_default`
convierte la `variant` de esa clave en la que `place_part` coloca sin `variant`, `remove_part_variant` la retira; ambos
responden con la lista. Los datos del artículo guardan estas elecciones en `eplan_choices` (`default`, `removed`), para
que otra importación no las deshaga. Los tipos de función de las variantes quedan como se importaron.
Cuando al símbolo importado que coloca `place_part` le faltan polos de un interruptor automático, un guardamotor o un
interruptor principal, la respuesta los da en `missing_poles`, con una `note` y, en `built_in_symbol`, la clave que como
`variant` coloca el símbolo integrado; el editor pregunta al usuario.

`place_part` y `assign_part` añaden los accesorios obligatorios de un artículo que el dispositivo no
tenía, y listan los añadidos en `accessories` y los que aún se pueden elegir en `offered_accessories`
(también `select_part`). Una lista de accesorios compartida es un registro de artículo con
`accessory_list` (`choice`: hay que elegir uno de sus accesorios cuando la lista es obligatoria,
`complete`: todos vienen con el artículo): su `number` es la clave a la que remiten los `accessories` y
`required_accessories` de los artículos, su `description` el nombre, sus `components` los accesorios con
sus cantidades. `list_accessory_lists` da las listas, `set_accessory_list` crea o cambia una,
`set_part_accessory` y `remove_part_accessory` editan los accesorios de un artículo del proyecto, y
`add_accessory` con la clave de una lista añade todos sus accesorios.

Una función conserva la plantilla de funciones con la que se emparejó: `template` de su
símbolo, el número de la plantilla entre las plantillas de los artículos del dispositivo (desde
1; 0 o ausente es ninguna). El emparejamiento la toma antes que las designaciones de puntos de
conexión, y `select_part` la fija en las funciones que empareja. `open_templates` lista las
plantillas que ninguna función completa, cada una con su número `template`;
`unpaired_functions` lista las funciones que ninguna plantilla proporciona;
`place_open_template` coloca una función a partir de una plantilla libre (sin `template`, la
primera) en `page`, `x` e `y`, con las designaciones de la plantilla, y fija su `template`; `place_open_functions`
coloca todas las libres en un paso, cada una `dx` y `dy` más allá de la anterior. Un
proyecto con una función así se escribe en el formato de archivo más reciente.

`Enclosure.device_tag` liga un cuerpo físico a su asignación de dispositivo primaria, como
el `tag` de un elemento estructural del armario. Su artículo automático primario lo cuenta
el diseño físico, y los artículos literales adicionales se cuentan por separado. Cambiar el
artículo físico mediante `set_enclosure`, `set_panel_item` o la sustitución de perfiles
actualiza su asignación primaria y las vinculaciones de artículos de función conservando
las reservas literales. Los comandos de añadir y fijar envolventes exponen `device_tag`;
las ediciones de elementos exponen `part`.

La característica `material_ownership` añade `owner_device` y `bom_excluded` a los
elementos del armario y a las envolventes, expuestos por los comandos de consulta y de
edición del armario. La propiedad registra el dispositivo que da cuenta de un artículo y
nunca cambia `mounted_on`. Una exclusión de colocación suprime solo su entrada de material
físico; las propiedades de dispositivo editables
`device.material_owner` y `device.exclude_from_bom` conservan los dispositivos solo de
material y pueden suprimir todo el material asignado a un dispositivo. Las referencias de
propiedad siguen el renombrado de los dispositivos. Las macros de armario reutilizables
borran los identificadores de propietarios externos y conservan la exclusión de colocación
explícita. Las consultas del armario exponen `mounting_height` sobre el soporte explícito
(null si se desconoce); los separadores generados de los carriles sobre un soporte
explícito usan esa altura y requieren
`layout.hardware`, en lugar de tratar el grosor del soporte como un separador.

Las vinculaciones de dispositivos del armario participan también en `list_devices` y en la
lista de materiales cuando no hay ninguna función de esquema dibujada, con independencia de
cualquier artículo adicional.
Un borne colocado individualmente que aún no está representado en el esquema aporta su
artículo primario una vez por designación de borne. Las vistas físicas repetidas y dibujar
de nuevo el mismo borne no añaden otra pieza. La colocación existente de la regleta
completa mantiene su expansión de bornes del esquema.

La característica `portable_macro_materials` garantiza que la inserción de macros portables
conserva los valores de las propiedades de dispositivo y las referencias automáticas
y literales distintas al mismo artículo, incluido el cero. Al ampliar un dispositivo
existente, se completan los modos de referencia y las propiedades que faltan, mientras que
las cantidades y los valores de propiedad locales no cambian. Los artículos que el
dispositivo no usa se
añaden solo cuando aún no tiene ninguno o cuando una función del clip los selecciona, salvo que se haya aceptado explícitamente como se indica más abajo. Los propietarios de material dentro de un clip
siguen la estructura de la página de destino y el renombrado por colisión; los propietarios
externos se borran.
Los identificadores de dispositivo entrantes se reservan antes de asignar sustitutos,
incluidos los identificadores existentes solo de material. Las vistas auxiliares
conductoras siguen el identificador de su principal.
Los marcadores de posición de las propiedades de dispositivo se resuelven junto con los
identificadores y los números de artículo de la macro.

La característica `explicit_macro_part_additions` añade el `Clip.device_part_additions` opcional, un mapa de identificadores de dispositivo a matrices de números de artículo. Solicita explícitamente añadir las referencias de accesorios **literales** que faltan y que ya están presentes en los `devices[tag].parts` correspondientes del clip. No puede añadir un artículo no asignado ni una referencia automática, sustituir un artículo existente ni sobrescribir una cantidad local. Sin este mapa, el pegado y la inserción de macros mantienen las reglas para dispositivos existentes indicadas arriba. Los identificadores y los números admiten los parámetros de macro, la estructura de destino y el renombrado por colisión. Es una intención de inserción, no una instrucción de cambiar los valores por defecto ordinarios de copiar y pegar del proyecto.

La característica `per_wire_junctions` añade el `Wire.explicit_junctions` opcional: omitido
hereda `page.explicit_wire_junctions`, verdadero requiere contactos de nodo de conexión
dibujados, y falso permite los contactos en T implícitos. Las uniones implícitas de un hilo
con el interior de otro requieren que ambos conductores las permitan; los nodos de conexión
explícitos y los extremos guardados siguen conectando. Las fijaciones del lado del pin usan
la política del conductor individual. Un hilo explícito
activa también los destinos físicos dibujados en su red eléctrica.
Los comandos compartidos add_wire, connect, route y update_wire aceptan
`junction_policy: inherit|explicit|implicit`. update_wire devuelve esa política;
las consultas de página y los clips portables conservan el campo nativo opcional. El editor
ofrece las mismas opciones en las propiedades del hilo. Insertar una macro explícita nunca
cambia el ajuste de la página ni los demás hilos. La caché de exploración sigue las
ediciones de política, y la limpieza de hilos y la fusión de tramos colineales conservan
las políticas y propiedades distintas.

`apply_cable_part` (`cable`, `part`) aplica un artículo del proyecto o del catálogo
integrado a un cable existente. Usa la misma operación que el editor, incluidos el tipo,
los nombres de núcleo suministrados y la sección, y `Outer diameter` de los datos técnicos
en milímetros. Los diámetros que faltan o no son válidos restablecen a cero el valor
forzado, de modo que el tendido usa su estimación. Devuelve los campos de cable
configurados y `diameter_mm` (cero significa estimado), y rechaza los nombres de cable o de
artículo desconocidos sin cambiar el estado.

`list_cable_parts` no tiene parámetros y devuelve los artículos de cable disponibles
de los artículos del proyecto y del catálogo integrado, ordenados por número y sin
duplicados. Las definiciones del proyecto tienen prioridad, incluido un cambio local del
grupo de productos. Las filas incluyen el número, el tipo, la descripción, el fabricante,
los núcleos suministrados y la sección, y un `diameter_mm` declarado positivo o null. El
editor usa la misma prioridad con su base de datos de artículos configurada.

La característica `portable_cables` lleva los inventarios de cables y sus artículos locales
referenciados en `Clip.cables`. Copiar y pegar y la inserción de macros asignan
identificadores de cable nuevos e identificadores sin colisiones en la estructura de
destino, reasignando de forma coherente los símbolos marcadores, los hilos, las
definiciones de conexión y las líneas de definición de cable. Las asignaciones de núcleos
se conservan solo para los cables que pertenecen al clip. Los clips heredados sin
definiciones de cable siguen borrando las referencias de hilo/núcleo. Los campos de texto
de cable admiten también los marcadores de posición nativos de macro. Este comportamiento
lo comparten todas las interfaces.

Una referencia explícita de artículo de función puede resolver el artículo de cable
correspondiente cuando el mismo identificador tiene además un registro ordinario de
material de dispositivo. El artículo seleccionado debe coincidir con una asignación real;
las referencias desconocidas siguen sin ser válidas.
El material de cable permanece en el inventario de cables en lugar de duplicarse en
la lista de materiales ordinaria de dispositivos.

Los resultados de conexión física pueden contener el mismo par de extremos más de una vez
cuando núcleos de cable separados tienen caminos dibujados simples distintos. Cada conexión
conserva sus propios identificadores de hilo y sus propiedades de cable/núcleo para los
informes y el tendido. Un ramal suelto no se trata como una conexión completa adicional.
Los comandos de conexión existentes y el registro de informes exponen este comportamiento
en todas las interfaces.

El comando compartido `apply_cable_part` actualiza las referencias explícitas de funciones
colocadas que pertenecían solo al artículo de cable anterior. Las referencias a un artículo
ordinario de dispositivo bajo el mismo identificador, y las referencias explícitas no
válidas o no relacionadas, se conservan. El editor de cables usa la misma operación de
referencia de núcleos para la selección de catálogo y para las ediciones directas del
número de artículo. La longitud y las asignaciones de conductores se conservan al aplicar
los datos de cable del catálogo.

La característica de anfitrión `macro_definition_parameters` extiende los marcadores de
posición nativos de macro a las letras de las definiciones de símbolo portables, a las
etiquetas, textos de función y propiedades por defecto, a las etiquetas de pin, a las
primitivas de texto y a las filas literales de los bloques de atributos. Las claves de
símbolo, las claves de propiedad, las imágenes codificadas y los metadatos de origen sin
procesar conservan su identidad. La resolución opera sobre una copia del clip antes de la
instalación y la comparten el escritorio, la CLI y MCP.
Los importadores que convierten parámetros de plantilla de origen deben exigir esta
característica para que los anfitriones más antiguos no dejen gráficos estáticos
incoherentes con las instancias resueltas.

`insert_macro` acepta `values` opcionales, un objeto que asigna nombres de marcador de
posición a cadenas. Resuelve juntos los campos de instancia y los de las definiciones
portables antes de pegar; los marcadores de posición desconocidos quedan literales. Los
valores no válidos que no son cadenas fallan antes de cualquier edición.
Omitir el parámetro conserva el texto de plantilla sin resolver existente. Esta opción está
disponible mediante el registro compartido en todas las interfaces.

`macro` puede omitirse: `insert_macro` y `update_macro` toman entonces la macro `name` del
proyecto, la de la primera de sus normas que tenga una, y si no la copia que guarda General
(tipo `component_class`). Una macro con ese nombre en una norma situada delante de General, o
una fijada, también va antes que la indicada en `macro`; las respuestas de ambos
nombran la norma (`standard`) de la que vino la macro, `null` para la indicada (`update_macro`
también para la copia de un proyecto que no tiene norma ni fijación para ella).

`macro` también puede ser una biblioteca de macros (la exportación JSON del editor):
`name` elige la macro, que puede omitirse cuando la biblioteca solo contiene una, y
`variant` una de sus variantes (por defecto la primera). Se pega en
`x` / `y` y se registra como caja de macro (`macro_box` de la respuesta), como al
colocarla en el editor; una macro de una página entera se inserta como página nueva tras `page`
(`page` de la respuesta). `make_macro` devuelve la macro de elementos de una página
(`ids`) o de la página entera con las definiciones de símbolos, dispositivos, cables y
artículos que usa, sin cambiar el proyecto. `handle_x` y `handle_y` (mm en esa página, ambos o ninguno) fijan su punto de agarre, el que
queda en `x` / `y`; la macro lo guarda en `clip.anchor`, que falta si no hay ninguno. `pages` (nombres de página
separados por comas, no con `ids`) hace una macro de `page` y esas páginas: su `kind` es `Pages`, y `pages` contiene las siguientes (`clip`,
`page_description`, `representation`), cuyos datos de proyecto están en el `clip` de la primera. `insert_macro` las inserta todas y las
nombra en `pages`, sin caja de macro.

Una macro puede contener varios tipos de representación (`representations`):
multifilar (sus propios elementos si `representation` no nombra otro tipo), unifilar,
distribución de montaje (`panel_2d`) y preplanificación. `insert_macro` coloca el de la
página: los elementos unifilares en una página de vista general, los elementos de la
distribución en una distribución de montaje (en el armario que muestra, `items` de la
respuesta), los elementos multifilares en cualquier otra página; con `segment` en lugar
de `page` añade los equipos planificados a ese segmento de preplanificación (`planned`
de la respuesta). Una página cuyo tipo no tiene la macro recibe los elementos propios de
la macro; una distribución de montaje o un segmento la rechaza. `representation` de la
respuesta nombra el tipo colocado. `set_macro_representation` devuelve la macro con un
tipo añadido a partir de elementos de una página (`ids`), elementos de una distribución
de montaje o los equipos planificados de un `segment`, sin cambiar el proyecto.

En un proyecto de macros (propiedad de proyecto `project.macro_project` a `true`),
`define_macro_box` convierte elementos de una página de dibujo (`ids`) en una caja de
macro con `name`, `variant` y `representation` (`multi_line` o `single_line`, por
defecto el de la página), y `generate_macros` devuelve las macros del proyecto sin
cambiarlo: cada caja una macro de ventana, cada página con `page.macro_name` una macro
de página, las cajas de un mismo nombre sus variantes y tipos de representación
(`macros`, `files`, `library`). El orden y el contenido son los mismos para el mismo
proyecto. La herramienta de línea de comandos `generate_macro_files` escribe los
archivos en `folder`.

Una macro con parámetros los toma también en `values`, como cadenas, números o booleanos, y
`preset` nombra uno de sus conjuntos de valores. Los valores que ninguna combinación de la
macro tiene fallan antes de cualquier edición, igual que los nombres que no conoce.
`define_macro` da a una macro sus `parameters`, `combinations`, `bindings`, `presets` y las
claves de sus `children`, los comprueba y devuelve la macro; sin ninguno de ellos lista lo
que la macro tiene.
Otro tipo de representación de una macro con parámetros toma sus valores en sus marcadores
de posición y en las entradas de sus símbolos; sus enlaces solo llegan a sus propios
dibujos.

`set_macro_values` (`macro_box`: el identificador de `insert_macro` o `list_macro_boxes`,
`values`: `{"outlets": 3, "usb": null}`) cambia en su sitio los valores de una macro colocada,
en un paso; null retira un valor, los no nombrados se conservan. `preset` nombra un conjunto de valores de la macro, sobre el
que `values` tiene prioridad; hace falta uno de los dos. `macro` (la macro o una biblioteca, JSON) hace falta para una macro
sin parámetros, que el proyecto no conserva. Devuelve los
identificadores `added` y `removed`, `removed_devices`, `overwritten` (valores puestos a mano que
la macro sobrescribió, con `id` o `device`, `property` y el `value` anterior) y `left` (hilos y
gráficos cambiados a mano que quedan como están; bornes, pines de conector y puntos de PLC que
conservan su número o dirección donde la macro tiene ahora otro). `set_symbol_inputs` rechaza una entrada que da
una macro.

`set_macro_box_items` (`macro_box`, `add`, `release`: identificadores de elementos de su página) incluye elementos en una caja de
macro, sacándolos de otra en la que estén (salvo que rodee a la caja), o los libera, y devuelve los `ids` que tiene entonces y cuántos cambiaron (`changed`).
`remove_macro_boxes` (`macro_box`, `name` o `all`) elimina cajas y deja sus elementos; devuelve los identificadores `removed` y
cuántas se conservan en páginas liberadas o retenidas por una sección de trabajo (`locked`).

`set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) cambia los datos de una caja de macro; lo que no se
indica se conserva, un valor vacío se quita. `define_macro_box`, `make_macro` y `define_macro` toman los mismos, `list_macro_boxes` los
da. En el JSON de una macro están en `data` (`version`, `source_project`, `reference`), omitidos si están vacíos. Una caja está anticuada
cuando su macro tiene otra `version`, si ambas tienen una. `update_macro` indica en `data_replaced` lo que se había introducido en las cajas
(`macro_box` con los valores que tenía) y ahora es lo de la macro.

`set_macro_update_scheme` guarda un esquema de las cajas de macro que toma una actualización (`macros`, `pages`: listas de nombres con `*` y
`?`, vacías: todo; `new_version`: solo las macros que indican otra versión que la caja), un elemento de biblioteca del tipo
`macro_update_scheme`; `list_macro_update_schemes` los lista con `boxes`, el número de cajas con las que coinciden sus nombres, y
`unmatched`, los nombres que nada tiene en el proyecto. `update_macro` con `scheme` actualiza solo las de sus cajas que toma el esquema.
El proyecto guarda una sola macro con parámetros por nombre: si el esquema toma solo algunas de sus cajas, no se actualiza ninguna y
`refused` lo dice.

`define_macro` toma también `components`, las macros que contiene una macro, en una matriz
`items` con `key`, `macro`, `count`, `enable`, `values` y `structure`; `macro` tiene que ser
entonces la biblioteca con sus macros, salvo que el proyecto las conserve.
`show_component_tree` los resuelve para los `values` indicados y devuelve `components`, una
lista desde arriba con `path`, `macro`, `values`, `structure`, `page`, `state` (`on`, `off` o
`error`), `error` y `pin`. No cambia nada.

`create_config_instance` (`name`, `macro`: el nombre de una macro, `library`: la biblioteca de
macros que la tiene con las que contiene, opcional cuando el proyecto las conserva, `values`,
`structure`, `section`) crea una configuración. `set_config_values` (`instance`: nombre o
identificador, `values`, `structure`, `section`) la cambia; null retira un valor, los no nombrados
se conservan. `pin_component` (`instance`, `path`, `pin`: `on`, `off`, `detached` o `none`) decide
para un componente. Estos comandos y `list_config_instances` responden con `id`, `name`, `macro`,
`values`, `structure`, `section`, `pins`, `components` (cuántos están activos) y `errors` (`path` y
`error`); `show_component_tree` con `instance` en lugar de la macro da el árbol entero.
`generate_configuration` (`instance`, `replace`, `dry_run`) hace que las páginas sigan la configuración y responde con
`inserted`, `changed` y `deleted` (`path`, `page` e `id`), `conflicts` (lo mismo con `reason`, el
motivo: las páginas que se quedan como están, y los símbolos, textos y descripciones cambiados a
mano en páginas que siguen, con `child`, la clave en la macro, `item`, el ID, y `name`), `replaced` (lo que `replace` sobrescribió, véase abajo), `kept_devices` (las designaciones de dispositivos y
cables de páginas eliminadas cuyos datos se cambiaron a mano y se quedan) y `errors`. Con `dry_run` la respuesta es
la misma y no se cambia nada; `batch` con `dry_run` lista los cambios de cada objeto. `made_by` responde para una página así con
`instance`, `configuration` (su nombre) y `path` en lugar de `rule` y `number`.
`delete_config_instance` (`instance`, `pages`: `keep` o `delete`, necesario cuando hay páginas
generadas) elimina la configuración y responde con sus nombres. Cada uno es un paso.

`replace` es una lista de lo que debe quedar como se generó aunque se cambió a mano: ID de páginas,
símbolos y textos, o entradas de `conflicts` tal cual (`id`, la página, y `child`; un `child` vacío
es la descripción, ninguno la página entera). Cada entrada de `replaced` tiene `path`, `page`, `id`,
`kind` (`page`: eliminada con lo que contenía; `child`: un símbolo, un texto o la descripción;
`item`: otro elemento; `data`: los datos de un dispositivo o cable), `child`, `item`, `name` y
`was`, los valores anteriores de los campos y propiedades que eran otros (vacío para lo que se había eliminado). Lo que no se puede
reemplazar sigue en `conflicts` con el motivo. `detach_generated` (`objects`: una lista así) lo saca
de lo generado en un paso y responde con `detached`: `path`, `page`, `id` y `children`, las claves
sacadas, o null para la página, cuyo componente queda entonces fijado en `detached`.

`convert_configurator` (`library`: la biblioteca de macros con las macros de las reglas,
opcional cuando el proyecto las conserva, `name`) hace de las opciones y reglas del
configurador una macro y una configuración y responde con `instance`, `name`, `renamed`
(`option` y `parameter`: opciones que recibieron otro nombre), `kept_options` (las que lee la
condición de una opción de proyecto), `pages` y `outdated` (`path`, `page` e `id`; la próxima
ejecución cambia o elimina estas últimas). Un rechazo nombra los motivos, uno por línea.

La característica de anfitrión `parallel_cable_cores` confirma que los consumidores de
conexiones físicas conservan los caminos distintos de núcleos paralelos dibujados. Los
importadores deben comprobar el anfitrión en ejecución además de cualquier CLI de
verificación aparte antes de aceptar circuitos que contienen núcleos de cable asignados; un
verificador más reciente no puede actualizar el motor de informes de un editor más antiguo.

La característica `page_property_blocks` resuelve las propiedades de proyecto y de página
en los bloques de atributos de símbolo usando su contexto de dibujo colocado. Los demás
campos conservan la selección de función, incluido el artículo seleccionado. La propiedad
de solo lectura `page.local_name` devuelve el número de página sin su prefijo de sección;
`page.section_pages` cuenta las páginas de la misma sección (las páginas de nivel superior
forman la sección cero). Ambas se actualizan tras las ediciones.

La característica `page_template_values` conserva el mapa `values` de una plantilla de
página al guardarla, intercambiarla e insertarla. Los mapas heredados vacíos siguen siendo
compatibles. El comando compartido list_page_templates devuelve estos valores por defecto,
y todas las interfaces los aplican mediante la misma operación de inserción. Los
importadores deben comprobar ambas características antes de suministrar marcos de origen
reutilizables con campos de contexto editables.

La característica `page_frame_fields` añade las propiedades calculadas
`page.section_last_number`, `page.previous_local_name` y `page.next_local_name`. El último
número usa la ordenación natural; las páginas adyacentes siguen el orden editable de su
sección, con valores vacíos en ambos extremos. Para las hojas 11 a 23, el número de páginas
es 13 mientras que el último número es 23. Las inserciones, las eliminaciones y la
renumeración actualizan estos campos. `page.function_designation` y
`page.location_designation` incluyen los signos de aspecto `=` y `+`, incluidos los signos
solos para un aspecto sin configurar.
Estas propiedades de solo lectura están disponibles mediante el registro compartido de
propiedades, los bloques de atributos de símbolo, los marcadores de posición de texto libre
y los formularios de cajetín.


La característica de anfitrión `function_cable_references` proporciona la propiedad
editable de Función `function.cable`, que contiene el identificador completo del cable para
un marcador colocado.
Renombrar el cable mediante la tabla de cables o el editor actualiza estas referencias,
los identificadores de marcador coincidentes, las asignaciones de hilos, los puntos de
conexión y las líneas de definición, incluidas las opciones de modelo inactivas. Los
símbolos de dispositivo ordinarios que comparten un identificador siguen separados.
Eliminar la entrada del inventario borra su asociación explícita de marcador y las
asignaciones de núcleos, quita las definiciones de camino y de accesorios que le pertenecen
y conserva los lugares ordinarios de extremo de dispositivo. El contenido portable de macro
o del portapapeles lleva el cable referenciado
y asigna la asociación al nuevo identificador del cable pegado. Use `set_properties` sobre
`function:<symbol id>` para editar la asociación; las operaciones de registro existentes se
aplican por igual al escritorio, la CLI y MCP.


Las celdas de identificador de cable (`table_set`, tabla `cables`, columna `Cable`) y el
gestor de cables usan la misma operación atómica `ops::rename_project_cable`. Recorta el
identificador introducido, valida su designación, rechaza los duplicados y los cambios en
planos liberados, y actualiza las referencias solo después de la validación. El gestor de
cables mantiene el texto del borrador fuera del proyecto hasta Intro o la pérdida del foco;
Escape cancela el borrador.

Una función con una referencia explícita `function.cable` resuelve su artículo primario
seleccionado y asignado mediante esa entrada del inventario de cables. Un artículo de cable
cambiado, borrado o ausente se refleja de inmediato, también en las ediciones directas de
las propiedades del cable y de la tabla. Las selecciones de artículo de función en caché no
ocultan esta asociación.
La selección ordinaria de artículo de función mantiene sus reglas existentes de referencia
explícita.


La característica `cable_property_blocks` resuelve las filas de la clase Cable en los
bloques de atributos de símbolo con respecto a la referencia explícita `function.cable` del
símbolo. Un destino explícito ausente queda sin resolver; los símbolos sin esa referencia
conservan el contexto heredado de cable con el mismo identificador. Este contexto se aplica
también a las propiedades de cable colocadas y lo comparten el lienzo y las exportaciones.
El editor de símbolos ofrece las propiedades de Cable.
Las propiedades colocadas de la clase Artículo resuelven el artículo de catálogo
seleccionado de la función, incluido el artículo de cable vinculado actual y las
asignaciones de dispositivo no primarias.

Los anfitriones que anuncian `placed_wire_labels` conservan `Wire.labels` incluso cuando
`hide_labels` suprime las etiquetas automáticas. Cada disposición contiene `kind` (`Core`,
`Cable`, `Number`, `Color` o `CrossSection`), la fracción de fijación `along` (0..1 de a a b),
`offset` en mm de dibujo, `size`, `anchor`, `angle` y un `color` RGB opcional.
El texto procede del hilo propietario actual; `Color` y `CrossSection` muestran el
valor resultante, `resulting_color` y `resulting_cross_section` de `get_page`: el del
hilo, si no el fijado en otro hilo de su tramo, si no para un conductor de cable el que
dan el cable y la designación del conductor, si no el del potencial, si no los valores
por defecto de los hilos (PE nunca toma el color por defecto, y un potencial definido
sin color no recurre a los valores por defecto). Los anfitriones que anuncian
`wire_cross_section_labels` conocen el tipo `CrossSection` y dibujan estos valores
resultantes; los anfitriones sin esta función no pueden cargar un proyecto con ese tipo.
Un tipo desconocido por lo demás se carga como `Unknown` y no dibuja nada. `update_wire` acepta
`labels: {"items": [...]}` para sustituir las disposiciones, o una matriz items vacía para
quitarlas. Las disposiciones no válidas rechazan todo el comando. Las etiquetas siguen a su
hilo durante la edición y se redistribuyen una vez cuando el tendido crea tramos nuevos.

Los marcadores de núcleo no fijados pueden conservar texto editable independiente en las
propiedades indexadas `function.cable_core[1]` a `[64]`. Los importadores deben usar las
etiquetas de hilo colocadas para los marcadores que hacen referencia a un hilo físico real,
de modo que las ediciones del núcleo del hilo cambien automáticamente el texto mostrado.

`rename_symbol_device` acepta el `id` de un símbolo colocado y `new_tag`. Una referencia
explícita `function.cable` que coincide con su identificador mostrado selecciona el
inventario de cables; los dispositivos ordinarios con identificador compartido siguen
siendo independientes. Los destinos de cable ausentes, los identificadores de cable
duplicados y las referencias en planos liberados rechazan la operación. El renombrado de la
función seleccionada en el editor usa la misma operación. `rename_device` sigue al
inventario de cables cuando ninguna identidad de dispositivo ordinario comparte ese
identificador. Las referencias de propietario de material siguen las ediciones de cable
solo mientras el identificador antiguo no tiene identidad de dispositivo ordinario.
Renombrar un dispositivo o un cable puede conservar un prefijo importado sin cambios que
contiene espacios; el nuevo nombre final del dispositivo sigue las reglas normales de
validación de identificadores.

Un cambio de identificador tiene dos alcances (issue #1132). `update_symbol` con `tag`
cambia el dispositivo de esa función solamente: deja su dispositivo y se une al
dispositivo del nuevo identificador, que se crea si falta, con lo que tiene definido
(propiedades, puntos de conexión, colocaciones adicionales y, como función principal, los
artículos del dispositivo y su lugar en el montaje). Un dispositivo que queda sin
funciones se elimina en el mismo paso de deshacer; un dispositivo cuya única función pasa
a un identificador libre se renombra y conserva su ID. Unirse a un dispositivo existente
es un paso de deshacer, y las comprobaciones indican lo que no encaja (dos funciones
principales, funciones auxiliares sin función principal). `rename_device` y
`rename_symbol_device` renombran el dispositivo: cada función, artículo, lugar en el
montaje y extremo de cable lo sigue. `rename_device` con `merge` lo une al dispositivo que ya
tiene el nuevo identificador: este conserva su id, artículo principal, descripción y valores, el
otro completa lo que falta. Las comprobaciones señalan dos funciones principales. No se unen dos
regleteros, conectores, tarjetas PLC o cabezas de estación PLC, ni dos equipos que tengan ambos
resultados en el informe de inspección y ensayo. Sin `merge` se rechaza un identificador
existente.

`list_merge_conflicts` (`tag`, `into`) dice de antemano lo que no encaja: `problem` (por qué no se pueden combinar) y
`conflicts` de los tipos `value`, `main_part`, `main_functions` y `connection_points`. `take` de `rename_device` nombra las
propiedades cuyo valor viene del dispositivo que se une.

`exchange_device_tags` intercambia los identificadores de dos dispositivos (`tag`, `other`) en un paso: cada uno
conserva su id, funciones, artículos, datos, lugares y conexiones. Se rechazan los cables y mazos, y los
dispositivos con funciones en páginas liberadas.

`create_devices` crea dispositivos sin símbolo para colocarlos más tarde: `count` dispositivos (predeterminado
1) a partir de `tag`, cuyo último número se sigue contando y conserva sus ceros iniciales, cada uno con
`description` y el artículo principal `part`. Sin `tag` se toma el siguiente identificador libre, con las
letras del artículo y en `structure`. Si uno de los identificadores ya existe, no se crea nada.
`list_unplaced_devices` lista los dispositivos con datos, sin símbolo y sin lugar en el diseño del armario
(`tag`, `description`, `parts`).

`delete_device` acepta el identificador `tag` de un dispositivo y lo elimina de todo el
proyecto: sus funciones en todas las páginas, sus posiciones en la disposición del armario
y sus datos de dispositivo. Las páginas que no se pueden editar conservan sus funciones
(`kept`). Eliminar por completo en el editor (Ctrl+Delete) usa la misma operación; un borne
seleccionado allí se elimina solo.

`list_function_texts` muestra las funciones de un dispositivo (`tag`) en las páginas con sus textos de función;
`set_function_texts` da a todas un mismo `text`, o a algunas los `texts` (`[{id, text}]`), en un paso. Con `text`, las
funciones de páginas liberadas conservan el suyo y figuran en `released`; en `texts` se rechaza una función así.

### Orientación explícita en el armario

Los anfitriones que anuncian `explicit_panel_rotations` conservan los valores numéricos
opcionales de `PanelItem.rotation` 0, 90, 180 y 270 (en sentido horario en el plano de la
cara).
Los múltiplos negativos de 90 se aceptan y se normalizan. Los valores ausentes conservan la
inferencia heredada a partir de las dimensiones; un cero explícito suprime esa inferencia.
Los `x`, `y`, `w`, `h` guardados siguen siendo la huella ya orientada. Los importadores no
deben girar esas dimensiones una segunda vez. Los gráficos, las mallas, las posiciones y
las direcciones de salida de los puntos de conexión, los accesorios de montaje y los
patrones de taladrado exactos siguen el ángulo.

`set_panel_item(rotation: ...)` cambia la orientación sin mover ni redimensionar la
huella. `infer_rotation: true` borra el ángulo explícito; suministrar ambos es un
error. Las consultas de elementos devuelven `rotation` y `effective_rotation`.
`arrange_panel_items(action: "rotate")` gira los elementos seleccionados 90 grados
alrededor de sus centros e intercambia la anchura y la altura, como la acción Girar del
editor.
Las acciones `pack_left`, `pack_right`, `pack_top`, `pack_bottom` juntan
elementos con una separación de `gap` mm, `fit` (o un extremo:
`fit_left`, `fit_right`, `fit_top`, `fit_bottom`) encaja carriles, canaletas y barras hasta
la canaleta más cercana o el borde, y `length` les da la longitud `length`. Para `fit` y
`length` la respuesta contiene `refused`, los identificadores de los elementos que quedan
como están. Juntar sin sitio es un error y no cambia nada. Las adiciones son compatibles con
versiones anteriores.

Los parámetros booleanos opcionales ofrecen en el editor Usar el valor predeterminado del
plugin, Activado y Desactivado. El primero omite el argumento, de modo que los plugins
externos conservan sus valores por defecto documentados; un falso explícito sigue siendo
distinto de la omisión en todas las interfaces.

### Revisiones de las definiciones de símbolo

`merge_symbol_definitions` acepta `definitions: {"items": [<UserSymbol>, ...]}`.
El lote completo se deserializa y se valida antes de cualquier cambio. Devuelve
`keys`, una clave resuelta por entrada en el orden de origen, y `added`, el número de
definiciones nuevas. Las definiciones tipadas idénticas reutilizan su clave existente. Los
conflictos prueban `<original>_import_1`, `_import_2`, y así sucesivamente, reutilizando
una revisión existente igual.
Las definiciones existentes y las instancias de página no cambian. Dos entradas que
comparten una clave original pueden devolver claves de revisión distintas, por lo que los
importadores deben asignar las referencias dentro de cada clip entrante en lugar de
construir un único mapa global de claves originales.

El editor, la CLI, MCP y los plugins externos usan todos el mismo comando registrado.
El tipado nativo normaliza los campos por defecto y la precisión numérica antes de la
comparación; los importadores deben usar esta operación en lugar de comparar objetos JSON
guardados sin procesar.
Es la misma operación del núcleo que se usa al pegar definiciones de macros portables.

### Marcos definidos por el autor

Los anfitriones que anuncian `plot_frame_artwork` aceptan `forms.frames[].artwork`, una
matriz de primitivas de dibujo de símbolo en milímetros de papel. Un dibujo no vacío
sustituye el borde y el cajetín generados; `visible` controla el dibujo completo del marco.
Los bloques de propiedades resuelven las propiedades vivas de proyecto y de página para
cada página que lo usa.
El dibujo pertenece al marco reutilizable y no es contenido de circuito seleccionable. Las primitivas con un `color` (trazados, círculos, textos, bloques de propiedades: un logotipo en color) lo conservan; las demás se dibujan en el color del marco.
El comando compartido `set_frame` acepta el JSON opcional `artwork: {"items": [...]}`; una matriz items vacía
restaura el marco generado. `list_frames` incluye el dibujo. El lienzo, la vista previa del
marco y las exportaciones usan el mismo representador. Los archivos de proyecto más
antiguos mantienen los marcos generados.
Los textos del dibujo rellenan los marcadores de los cajetines y `{frame.column}` /
`{frame.row}` (la columna y la fila en el texto). Los anfitriones que anuncian
`plot_frame_numbering` aceptan `forms.frames[].column_numbering`:
`"page"` (omitido), `"project"` o `{"structure": "Function"}` (un aspecto: las columnas
siguen contando por las páginas con los mismos identificadores de ese aspecto y de los
aspectos superiores); `set_frame` y `list_frames` lo admiten y lo dan como `page`, `project`
o la clave de un aspecto (`function`, `location` …). El campo es opcional; `API_VERSION` no
cambia.

### Imágenes y estilos de texto de los cajetines

Los anfitriones que anuncian `title_block_images` aceptan elementos `Image` en los
cajetines (`forms.title_blocks[].items`) y en los formularios de informe dibujados
(`layout.header`, `layout.row`):
`{"type": "Image", "a": {…}, "b": {…}, "picture": {"file": {"name", "data"}, "px": [w, h]}}`
con un PNG o JPEG en base64 ajustado al rectángulo `a`..`b` manteniendo su relación de
aspecto.
Sin `picture` el elemento muestra `info.logo` (la misma forma que `picture`), el logotipo
del proyecto que también muestra la portada: encima del nombre del proyecto, o ajustado a
`info.cover_logo` (`x`, `y`, `width`, `height` en mm desde la esquina superior izquierda
del área de dibujo; comando `set_cover_logo`). Los elementos `Text` admiten `bold`,
`italic`, `angle` (grados, en sentido antihorario) y `width_factor` (0,1 … 10, omitido: 1)
opcionales. Los marcadores de posición
`{page.previous}`, `{page.next}` y
`{rev.N.name|date|author|description}` (la N-ésima última revisión liberada) se rellenan
como los demás. Los comandos compartidos `list_title_blocks`, `set_title_block` (elementos
como `items: {"items": [...]}`), `rename_title_block` (las páginas, plantillas de página, marcos y tipos de página
que eligieron el cajetín lo siguen), `delete_title_block` (reciben el
predeterminado), `set_default_title_block`,
`title_block_from_dxf` (leído del `content` de un dibujo DXF) y `set_page`
(`title_block`) los editan; la línea de comandos añade `add_title_block_image` y
`set_project_info` (`logo`) para los archivos de imagen, `title_block_from_file` para
un cajetín leído de un archivo DXF o DWG y `title_block_to_file`, que escribe uno en un archivo así.

Un elemento de cajetín `Area` es un área rellena: `pts` (sus esquinas), `holes` (listas de esquinas,
opcional) y `color`. Las versiones anteriores no pueden leer un proyecto que tenga una.

### Condiciones, estilos, códigos QR y sellos de los formularios

Los anfitriones que anuncian `form_customization` aceptan estos campos adicionales de
`forms` (todos opcionales, los archivos y plugins más antiguos los omiten):

- Cada elemento de un cajetín o de un formulario dibujado admite `show: {"filled": "…",
  "page_types": [...]}`: se dibuja solo cuando `filled` (con marcadores de posición) no
  está vacío y solo en las páginas de los tipos indicados (`schematic`, `cover`, `report`,
  `mounting`, `drilling`, `overview`, `graphic`, `document`). `Line`, `Rect` y `Text` admiten
  `color: [r, g, b]`, `Line` y `Rect` `dashed`. `{"type": "Qr", "a": {…}, "size": mm, "text": "…"}`
  dibuja un código QR (modo byte, nivel M) del texto rellenado.
- `forms.page_type_title_blocks` asigna tipos de página a nombres de cajetín y
  `forms.frames[].title_block` nombra el cajetín de un marco. Una página usa su propio
  cajetín; si no, el de su tipo, el de su marco, el predeterminado del proyecto, Standard.
  `forms.frames[].title_height` es la altura que el marco reserva para su cajetín, en mm
  para un marco de 400 mm de ancho (ausente o 0: 32 mm), p. ej. 16 para un cajetín de
  una sola fila.
  `forms.frames[].margin_y` es la distancia del marco a los bordes superior e inferior
  del papel (ausente: `margin`, que es entonces la distancia en todos los lados);
  `right_strip` y `bottom_strip` repiten los rótulos de filas a la derecha del área de
  dibujo y los rótulos de columnas debajo de ella (ausentes: false). `set_frame` no guarda
  `margin_y` con null o el valor de `margin`, y `list_frames` da null para un marco sin él.
  `strip` es la altura de la banda de columnas y `row_strip` la anchura de la banda de filas en
  mm (ausente: `strip`, que es entonces el tamaño de ambas), guardada y listada igual.
- `forms.stamp` (`draft`, `review`, `approved`, `released`, `size`, `angle`, `color`)
  es un texto dibujado sobre cada página según el estado del flujo de revisión; los
  marcadores de posición `{rev.status}`, `{rev.approved_by}`, `{rev.approved_date}` y
  `{rev.N.approved_by|approved_date}` dan el estado y quién aprobó una revisión.
- Los formularios de informe admiten `totals` (columnas sumadas debajo de la última fila),
  `hide_sums` (omite las sumas que el informe calcula por sí mismo, los precios de la
  lista de materiales por moneda; si no, un formulario las incluye en su fila de total en
  lugar de las filas de suma propias del informe), `new_page` (columnas cuyo valor empieza una página nueva cuando cambia), `shade_rows` y `align` (`{column: "Left" | "Center" | "Right"}`); las páginas de informe
  congeladas los mantienen en `totals`, `shade_rows` y `align` de su tabla.

Comandos: `set_stamp`, `set_default_title_block` (`page_type`), `set_frame`
(`title_block`, `title_height`, `margin_y`, `strip`, `row_strip`, `right_strip`, `bottom_strip`, `ladder`, `first_rung`,
`rungs_after_page`: las filas de un marco en escalera son peldaños numerados, una escalera por columna, según NFPA 79;
`list_frames` da `ladder` como null o `{first_rung, rungs_after_page}`); `set_title_block` admite los nuevos campos de elemento. La biblioteca de
formularios (el archivo y la biblioteca `forms` del servidor de artículos, `GET` /
`PUT /api/v1/libraries/forms`) lleva también `frames`; la línea de comandos la carga y la
publica con `parts_company_forms` (con `publish`).

### Campos vivos de referencia de función

Los anfitriones que anuncian `function_cross_references` resuelven la propiedad de solo
lectura `function.cross_references` a partir del índice nativo actual de dispositivos e
interrupciones y de los ajustes de referencia. Las filas de los bloques de propiedades
conservan la colocación y la distribución definidas mientras su texto sigue las páginas y
secciones renombradas y los destinos de dispositivo cambiados.
Sus enlaces a la página de destino por línea sobreviven a la exportación a PDF; el texto
del lienzo y del SVG usa el mismo resolutor. Un campo explícito sustituye
el texto de referencia automático; los símbolos ordinarios conservan las anotaciones
automáticas.
Las vistas previas de biblioteca y las fantasma sin contexto de proyecto dejan vacía la
fila de referencia.

El comando compartido `list_cross_references` devuelve de cada función su `id`, `page`,
`tag`, el `text` de varias líneas y las `references` (`text`, página de destino `page`, null para
los destinos ausentes, e `id`, el símbolo al que lleva, null para un dispositivo de fluidos
vinculado). Una función dibujada varias veces lista sus colocaciones adicionales después de las
otras funciones, por tipo de representación (una de cada uno con `first_only`); una colocación remite a su función. Una línea de definición de cable tiene también una fila: su `id`, el `tag` de su cable y las líneas del cable en otras páginas. Los filtros opcionales `id` y `page` usan identificadores nativos
de símbolo y nombres de página.
La propiedad está disponible también mediante `get_properties` y los selectores de
propiedades; `set_properties` rechaza los intentos de congelar su valor calculado.

Los anfitriones que anuncian `function_io_points` resuelven también `function.io_address[n]`,
`function.io_description[n]` y `function.io_location[n]` (`n` de 1 a 128) en la función principal y las vistas
generales de un dispositivo: la dirección, el texto de función y la referencia cruzada de su punto de E/S n por
dirección. Son de solo lectura y vacías sin tal punto; `function.io_location[n]` conserva su enlace al punto. Un
símbolo con todos los canales de una tarjeta muestra en su lugar la dirección y el comentario de su canal n, sin
ubicación.

### Rutas de propiedades y consultas

Una ruta de propiedad nombra una propiedad de un objeto: `device.rated_power` (nombre completo), `rated_power` (nombre corto dentro del tipo del objeto), `device.supplementary[2]` (índice) o `device.part.manufacturer` (saltos `.part.` y `.device.` al artículo o aparato relacionado). Una relación ausente no tiene valor; un nombre que ninguna propiedad tiene es un error.

`query_property` devuelve los objetos de un `kind` (predeterminado: el primer nombre del `path`) cuya propiedad tiene un valor o cumple `compare`: un operador (`=`, `!=`, `<`, `<=`, `>`, `>=`, `~` para contiene) y un valor leído en el tipo de la propiedad. Una magnitud admite una unidad de su grupo (`> 5 kW`; sin unidad, la unidad base SI) y se compara en SI; una unidad de otro grupo es un error.

```json
{"path": "device.drive_power", "compare": "> 5 kW", "kind": "device"}
```

Cada resultado tiene `object` (como lo lee `get_properties`), `title` y `value`. `define_property` admite también `id` (cambiar esa propiedad), `kinds` (clases de objeto separadas por comas), `unit_group` (p. ej. `power`), `bounds` (`min..max`) y `pattern`, y el tipo `quantity`; `list_property_definitions` muestra `id`, `kinds` y `unit_group`; `rename_property` da una nueva clave a una propiedad de usuario y conserva su `id`, valores y ubicaciones; las disposiciones de propiedades, los cajetines, los marcos, las plantillas de página, los símbolos y las definiciones de informe del proyecto y de cada norma nombran entonces la nueva clave. Los ID de las propiedades se escriben `"client.counter"` (formato 2026.12.27): `list_property_definitions` muestra también `id_text`, el ID en esa forma (`"0.65536"`), y `rename_property` lo acepta como `property`; `id` sigue siendo el número entero del ID (una propiedad propia del cliente `c` que tenía el número `(c + 1) × 65536 + k` tiene ahora el de `"c.(65536 + k)"`, el mismo número para el cliente 0). Las adiciones son compatibles hacia atrás; `API_VERSION` no cambia. Ampliación posterior: `define_property` acepta `overrides` (los niveles en los que se puede fijar un valor, separados por comas: `project`, `function`, `object`; todos por defecto, `library` para ninguno), `set_properties` y `define_function` rechazan un valor en un nivel no permitido, `set_project_defaults` fija valores para todo el proyecto (el nivel entre la pieza y el valor por defecto de la definición; `get_properties` muestra `origin` `project` y `overridden`), y `reset_property` elimina el valor de un objeto para que se muestre de nuevo el heredado. Un valor en un nivel que la definición ya no permite se queda en el proyecto pero deja de aplicarse, hasta que el nivel vuelva a estar permitido; `get_properties` muestra los niveles permitidos `levels` y el valor heredado `inherited` (el que se mostraría sin el valor propio del objeto) de cada propiedad, y con `unapplied` el valor propio del objeto guardado en un nivel que la definición ya no permite (`reset_property` lo elimina). Propiedades de bloque: `define_property` acepta `format` (el texto de un formato que calcula el valor, en el lenguaje de formatos; una nueva definición sin `format` conserva el formato, un texto vacío lo elimina), `list_property_definitions` lo muestra, `get_properties` muestra `error` donde un formato falla (el valor es entonces `#ERR`), y el comando `eval_format` (`object`, `text`) devuelve el valor como `text`, su `type`, los `steps` dados, las propiedades leídas `reads` y los `errors`. El comando `check_format` (`text`, `class` de la propiedad, `device` por defecto) comprueba el texto de un formato sin evaluarlo: `ok`, los `errors` (un error de sintaxis con su posición, un nombre que ninguna propiedad tiene), las propiedades leídas `reads` y su `cost`, los pasos estimados (el camino más largo por el formato compilado; una ruta que pasa por un conjunto cuenta con el tamaño que el conjunto puede tener en el proyecto); `expensive` dice que el coste supera el `limit` de 2000 pasos, lo que la comprobación `expensive_formats` señala para los formatos de las definiciones de propiedades. Cada formato se ejecuta compilado y su programa se guarda según el texto enlazado. Un valor puesto en un nivel de sustitución que la definición permite prevalece sobre el formato; sin uno (`overrides` `library`), `set_properties` lo rechaza. Los formatos que se leen entre sí comparten un presupuesto de 10000 pasos y se anidan como máximo 16 niveles; un ciclo da un error a cada propiedad que lo forma. Expresiones regulares y tablas de sustitución: los formatos tienen `regex_match`, `regex_find`, `regex_find_all`, `regex_replace`, `regex_split` y `regex_captures` (también patrones con referencias inversas y aserciones de contexto; un patrón que retrocede más allá de los pasos restantes da el error de un formato que supera su presupuesto) y `replace(value, table)`. Los comandos `define_replacement_table` (`name`, `entries` como objeto de valores y los textos que los sustituyen, `level` `project` o `global`, `fallback`) y `remove_replacement_table` (`name`, `level`) gestionan las tablas: las globales se exportan e importan con la biblioteca de propiedades, las del proyecto no. Una tabla que nombra un formato no se puede eliminar mientras sea la última de su nombre, y `check_format` señala un formato que nombre una tabla que ningún nivel tiene. Las adiciones son retrocompatibles. Ampliaciones de los formatos: las funciones de dirección `address_byte`, `address_bit`, `address_add(a, bits[, startbit, bitsize])`, `address_byte_add`, `address_word_add` y `address_next_even_byte` trabajan con direcciones de PLC escritas `byte.bit` (`2.3`, también tras un operando como `I0.6` o `%IX1.7`, que el resultado conserva; un número solo si es entero; el resultado es una dirección como texto), `error(text)` termina un formato con un valor de error (`#ERR`, el texto como error de la propiedad: su información sobre herramientas en el panel de propiedades y `error` en `get_properties`; `on_error` lo captura), y el comando `freeze_property` (`object`, `keys`) escribe el valor que calcula el formato de una propiedad como valor propio del objeto, en un solo paso de deshacer, donde la definición permite un valor propio en un objeto y ningún valor del objeto o del proyecto prevalece sobre el formato (`reset_property` vuelve a aplicar el formato). Las ampliaciones son retrocompatibles. `define_function` admite `through`, los pares de puntos de conexión que atraviesa la corriente (`1:2 3:4 5:6 N:N'`, separados por espacios, comas o puntos y comas; se rechaza un par que no sean dos designaciones unidas por un solo `:`), y las definiciones de función que lista `list_function_definitions` y que devuelve `define_function` lo muestran; un valor vacío no declara ninguno. Se rechaza un par que nombra un punto de conexión que no tienen las designaciones de la definición o, sin ellas, su símbolo (un punto de conexión sin designación no se puede nombrar: la definición necesita entonces designaciones propias), y también un par de un solo punto, un punto en dos pares y los pares de una definición cuya plantilla de función no es un instrumento de medida ni una función genérica (los pares que ya tiene se mantienen, sin uso, hasta que su plantilla vuelva a dejar pasar la corriente). Sin `through` una definición conserva los pares de su base, también los que ya no encajan; una llamada que fija `symbol` o `pins` los descarta (no declara ninguno) y rechaza los pares dados en `through` que no encajan; los pares que son los integrados del símbolo de la base siguen a un nuevo símbolo con pares integrados propios o a nuevos puntos de conexión. `through_inherited` es `true` para una definición de medidor o genérica sin pares propios (una integrada distinta de los contadores de energía `fn.energy_meter` y `fn.energy_meter_ct`, que tienen pares propios, una copia de ella, o una guardada antes de que declarara pares; sigue heredando cuando cambian su símbolo o sus puntos de conexión): toma los de la definición integrada del símbolo en el que está colocada, que nombran los puntos de conexión por las etiquetas de ese símbolo, sean cuales sean las designaciones de la definición, y `through` muestra los de su propio símbolo. Los pares propios nombran las designaciones de la definición: cuando las designaciones se escriben en otro orden, hay que volver a escribir los pares. Los contadores por transformadores (`kwh3_ct`) tienen una definición integrada propia, `fn.energy_meter_ct`. Las adiciones son compatibles con versiones anteriores. Validación: `set_properties` y `set_project_defaults` rechazan un valor fuera de los `bounds` de su definición (una magnitud comparada en SI) y uno que no coincide entero con su `pattern`; `define_property` rechaza un `pattern` que no es una expresión regular y toma `protection` (`none`, `read_only`: solo las importaciones, los scripts y los plugins cambian los valores, el editor los muestra como no editables; `locked`: se rechaza todo cambio de un valor; una redefinición sin este parámetro conserva la protección), que `list_property_definitions` muestra. Las ampliaciones son retrocompatibles. Protección: el comando `set_protection` (`object`: `page:<name>`, `function:<id>` o `device:<tag>`; `off`; `source` `manual` o `automatic`) protege una página, una función o un equipo, o quita su protección; un comando o una edición que cambia o borra una página protegida (con lo que contiene) o una función protegida, cambia los artículos de un equipo protegido o borra una de sus funciones se rechaza con el motivo y no cambia nada; solo `set_protection` cambia las protecciones, y una `automatic` nunca quita una protección `manual`. La adición es compatible con versiones anteriores. `define_function` toma `residual_release` (un interruptor automático con disparador diferencial, un RCBO; se rechaza para una definición que no es un interruptor automático; sin indicarlo, según la definición integrada de su símbolo), y las definiciones de función que `list_function_definitions` lista y `define_function` devuelve lo muestran. La adición es compatible con versiones anteriores. La comprobación `values_at_disallowed_levels` enumera, por propiedad y nivel, los valores guardados en un nivel que la definición de una propiedad de usuario ya no permite (hoja de ruta 2.14); su corrección rápida, el comando `remove_disallowed_values`, los elimina en un solo paso de deshacer y devuelve `removed` y `values` (`key`, `level`, `count`). La adición es compatible con versiones anteriores. Ciclo de vida de las propiedades de usuario: `deprecate_property` (`key`, `deprecated`, `true` por defecto) marca una propiedad para no ofrecerla más para un uso nuevo; sus valores se conservan, `get_properties` con `all` la lista solo en los objetos donde tiene un valor, y `define_property` conserva la marca. `find_property_uses` (`key`) da `count` y `uses`, cada uno con su `kind`, su `name` y, para un objeto, el `object` que aceptan otros comandos; un objeto cuenta una vez, contenga lo que contenga de la propiedad, igual que un elemento de biblioteca, un ajuste o una revisión que la nombra. `list_property_definitions` admite `usage` (`used`, `unused` o `deprecated`), que lista solo esas propiedades de usuario, cada una con el número de sus `uses`, y siempre muestra `deprecated`. `remove_unused_properties` elimina en un solo paso de deshacer las propiedades de usuario que nada usa (solo las lista, salvo que `dry_run` sea `false`), y `remove_property_definition` rechaza ahora una propiedad en uso y nombra los primeros lugares. `API_VERSION` no cambia.

Regiones (hoja de ruta 2.37): el plugin integrado `regions` tiene los comandos `add_region` (`page`, `points`, `name`, `kind`, los seis aspectos, `values`), `update_region`, `delete_region`, `list_regions` y `get_regions_at` (`x` e `y` o `symbol`). `define_property` admite `inherit_from_region`: un objeto sin valor propio toma el valor de la región más interior a su alrededor que tenga uno. Si se omite, una redefinición conserva el indicador; si se pide, se rechaza para clases distintas de dispositivo, función, borne y punto de conexión de PLC, para un formato y para una definición que no permite un valor por objeto, y una redefinición que lo conserva donde ya no puede aplicarse lo descarta. `list_property_definitions` muestra `inherit_from_region`, `get_properties` muestra `origin` `region` y `get_page` enumera las `regions` de la página. Un valor vacío en `values` siempre elimina el valor; se rechaza una matriz o un objeto como valor. `points` puede repetir la primera esquina al final (se omite); se rechaza una esquina a más de 1000000 mm del origen. `assign_model_option` omite las regiones (siguen a su página) y responde con `skipped_regions` y una `note`. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Palabras que faltan (hoja de ruta 2.35): el plugin integrado `languages` tiene el comando `missing_words` (`language` opcional): para cada idioma de destino del proyecto (o el indicado) `language` y `words`, las líneas distintas de los textos del proyecto sin traducción, cada una con sus `places` (`kind`: `project`, `page`, `symbol`, `text`, `device`, `cable`, `plc_card`, `harness`, `potential`, `pct_loop` o `revision`; `page`; `object`, su id o su identificador; `field`). `define_property` admite `translate`: los valores de una propiedad de texto o de texto multilínea son textos en el idioma de origen, que el diccionario traduce en las salidas de otro idioma y que `missing_words` lista. Pedirlo para otro tipo se rechaza, una redefinición sin él conserva la marca y una definición que pasa a otro tipo la pierde. `list_property_definitions` muestra `translate`. La comprobación `translations` declara lo que lee. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Diccionario del sistema (hoja de ruta 3.11): un diccionario que comparten todos los proyectos de un equipo, en el CSV de la exportación del diccionario (primera columna la línea de origen, una columna por código de idioma, punto y coma o tabulaciones), en el archivo que nombra `OPENECRAFT_DICTIONARY` o, si no, `dictionary.csv` en la carpeta de datos del editor; el editor y la línea de comandos lo leen al iniciar. `OPENECRAFT_DICTIONARY` debe nombrar una ruta absoluta; una escritura reemplaza el archivo entero con un cambio de nombre, de modo que un programa que lo lee a la vez ve el diccionario anterior o el nuevo. El código de idioma que encabeza la primera columna se queda con cada línea (`import_system_dictionary` cuenta líneas en `imported`): una línea que el diccionario tiene en otro idioma y no en el idioma de origen del proyecto no recibe traducción. No cambia ningún proyecto por sí mismo: `missing_words` da a cada línea la traducción que tiene en `system` (un código con región, `de-de`, sirve a `de` y al revés), y el comando `take_system_translations` de `languages` las copia al diccionario del proyecto en un solo paso de deshacer (`taken`). Las herramientas de línea de comandos `import_system_dictionary` (`path` o `csv`, `file` opcional) le añaden las traducciones de un CSV, ganando las nuevas, y `system_dictionary` (`file` opcional) muestra su `file`, sus `entries` y sus `languages`; el servidor MCP del editor deja ambas al servidor sin interfaz. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Idiomas de visualización (hoja de ruta F22.3): `set_project_languages` acepta `display`, los idiomas del proyecto que las páginas muestran juntos en este orden (vacío: solo el idioma de origen), y `separator`, el texto entre ellos en una línea (vacío: uno debajo del otro); todo comando que responde con los idiomas da ambos. `add_text` y `update_text` aceptan `languages`: `source` (como en el proyecto), `stacked`, `side_by_side`, `neutral`, un código de idioma, `dialog` (el idioma de la interfaz) o `display1` a `display5`; las propiedades colocadas aceptan los mismos valores. `export` sin `language` muestra los idiomas de visualización, con él solo ese idioma.

Traducción automática (hoja de ruta 4.13): el comando `fill_translations` de `languages` (`language`, `translations`: un objeto de línea de origen y traducción) toma las traducciones de una máquina, un agente MCP que leyó `missing_words` o un servicio de traducción, en el diccionario del proyecto en un solo paso de deshacer (`filled`, `skipped`). Solo rellena las líneas sin traducción a ese idioma: una traducción hecha por una persona se queda. Las traducciones rellenadas quedan marcadas como automáticas hasta que una persona las establezca de nuevo (`set_translation`, una importación CSV, el diccionario del sistema o el panel Idiomas, que las muestra en el color de advertencia). `list_dictionary` da a cada línea los idiomas de sus traducciones automáticas en `machine` y toma `machine` (un código de idioma) para listar solo esas líneas. El archivo del proyecto guarda las marcas en `machine` de `data/languages.json`, omitido si no hay ninguna. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Traductores (hoja de ruta 4.13): `reg.translator(name, title, help, |lines, source, target| …)` añade una traducción automática de los textos del proyecto que responde una traducción por línea (`None`: ninguna); un plugin externo la lista en `translators` de `describe` y responde a la solicitud `translate`. El comando `machine_translate` de `languages` (`language`, `translator` opcional: el primero si está vacío) le envía las líneas sin traducción a ese idioma y rellena sus respuestas como `fill_translations`, en un paso de deshacer (`filled`, `skipped`, `translator`). El panel Idiomas del editor tiene un botón *Traducción automática* para cada idioma de destino cuando un plugin ofrece un traductor, y lo ejecuta junto a la ventana. Un traductor recibe solo las líneas y los códigos de idioma y solo se ejecuta con tal comando o clic; un servicio al que llama guarda su dirección y su clave en los ajustes de su plugin, nunca en el proyecto. Las adiciones son retrocompatibles; `API_VERSION` no cambia.

Marcadores en el diccionario (hoja de ruta F22.1): `%0` a `%99` en una línea de origen representan cada uno una serie completa de los dígitos 0 a 9, y la traducción los pone donde los nombra: `Motor %0` traduce «Motor 1», y «1.3kw» es `%0.%1kw`. El mismo número dos veces representa los mismos dígitos; `%05`, `%100` y un signo de porcentaje sin dígitos son texto. La entrada de la propia línea gana, después la que tiene menos marcadores, después la que tiene menos distintos. `set_translation`, `fill_translations`, `import_dictionary`, `import_system_dictionary` y `sync_library` rechazan una traducción nueva que nombra un marcador que su línea no tiene; `machine_translate` la cuenta en `skipped`. `missing_words` omite las líneas que traduce una entrada así, `collect_texts` las que están traducidas a todos los idiomas de destino, `take_system_translations` copia la propia entrada, y `suggest_translations` la ofrece para un texto escrito al que corresponde. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Textos numerados (hoja de ruta F22.1): las líneas de los textos del proyecto que solo se diferencian en sus números son una sola línea por traducir. `missing_words` da «Motor 1» a «Motor 40» como una palabra `Motor %0` con los lugares de todas, `collect_texts` hace de ellas una entrada (sus propias entradas sin ninguna traducción desaparecen), un traductor recibe esa única línea, y `untranslated` de `list_project_languages` y la comprobación `translations` la cuentan una vez. Una traducción dada para esa línea, con `set_translation`, `fill_translations`, `machine_translate`, un CSV o el panel Idiomas, es la entrada con marcadores. Al menos dos líneas distintas del proyecto deben compartir la forma, traducidas o no: una línea sola queda tal cual («24 V DC»). Un traductor tiene que devolver `%0`: `fill_translations` y `machine_translate` cuentan en `skipped` una respuesta que perdió un marcador. `API_VERSION` no cambia.

Traducir algunas páginas (hoja de ruta F22.5): `missing_words`, `collect_texts` y el comando `run_translation` de `languages` toman `pages` (nombres e intervalos) y `working_section`; juntos significan las páginas que están en ambos. Los textos de ese alcance son los de sus páginas y los de los dispositivos, tarjetas PLC y cables dibujados en ellas; los textos de todo el proyecto, como su descripción, no pertenecen a ninguna página. `missing_words` añade entonces `elsewhere` a cada palabra: los lugares fuera del alcance que también la usan. `run_translation` (`language`, todos los idiomas de destino si no se da) traduce los textos pendientes del alcance con el diccionario del sistema y, solo si `translator` nombra uno, con un traductor, cuyas respuestas se marcan como automáticas; `dry_run` lista las `translations` (`language`, `text`, `translation`, `machine`, `elsewhere`) sin cambiar el proyecto, una ejecución sin él las aplica como un paso de deshacer, y `open` cuenta por idioma los textos que siguen sin traducción. Un script y los agentes del editor no pueden nombrar un traductor. `remove_project_language` (`language`) quita un idioma de destino con todas sus traducciones (`removed`: su número); el idioma de origen se rechaza.

Las exportaciones `missing_words` (CSV) y `missing_words_xlsx` (Excel) escriben los textos pendientes de un alcance para un traductor: el texto de origen, `used_in` y una columna por idioma de destino (`target`: solo una). Una celda CSV que una hoja de cálculo leería como fórmula empieza con un apóstrofo, que la importación vuelve a quitar. El merger `missing_words` lee la lista de vuelta mediante `import_into`, es decir, con ejecución de prueba, `only`, `overwrite` y un paso de deshacer: los textos que el proyecto no tiene se listan y no se toman, una celda vacía no cambia nada, una traducción que nombra un marcador equivocado o a la que le falta uno y una fórmula sin texto se dejan fuera con el motivo, y una traducción hecha por una persona se queda si no se sobrescribe. Un exportador cuyos textos deben quedar en el idioma de origen llama a `Registry::source_texts` después de registrarse. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Cantidades de la lista de materiales (hoja de ruta F13.13): las exportaciones `bill_quantities_csv` y `bill_quantities_xlsx` del plugin integrado `devices` escriben una fila por cada referencia de artículo de un dispositivo con las columnas `id`, `device`, `part_number`, `description`, `manufacturer`, `position`, `quantity`, `counted` y `editable`, y una fila con `editable` `no` para lo que el programa cuenta aparte. El merger `bill_quantities` lee de vuelta `id`, `part_number`, `quantity` y, si está, `position` mediante `import_into`; un archivo `.xlsx` tiene más de un merger, así que indíquelo con `merger`. El comando `import_bill_quantities` (`text`: el CSV, `dry_run`: true si no se da) responde como `import_into`: `applied`, `changed`, `unchanged`, `ambiguous`, `rows` con los cambios o el motivo, e `ignored_fields`. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Textos que no se traducen (hoja de ruta F22.1): los comandos `add_do_not_translate` y `remove_do_not_translate` de `languages` (`text`: una línea o varias) ponen una línea de los textos del proyecto en la lista del proyecto con los textos que quedan tal cual y la quitan de ella, un paso de deshacer cada uno (`added`, `removed`); `list_do_not_translate` da la lista. Una entrada puede tener marcadores (`OEC-%0`). Un texto de la lista queda sin cambios en la salida de todos los idiomas, aunque el diccionario tenga una entrada para él; `missing_words`, la comprobación `translations`, `collect_texts`, `suggest_translations`, el CSV del diccionario y las líneas que recibe un traductor lo omiten, y `fill_translations` lo cuenta en `skipped`. Su entrada del diccionario se conserva y vuelve a valer en cuanto el texto sale de la lista. El archivo del proyecto guarda la lista como `keep` en `data/languages.json`, omitida si está vacía. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Qué se traduce (hoja de ruta F22.4): `translation_extent` de `languages` lista las clases de textos (`text_kinds`: el `kind` y el `field` de los lugares que da `missing_words`, como `symbol.function_text`, `text.text` o `device.` con la clave de una propiedad marcada para traducir) y los tipos de página (`page_types`), cada uno con `key`, `title` y `translated`. `set_translation_extent` (`text_kinds`, `page_types`: claves separadas por comas o espacios; `translate`) los activa o desactiva en un paso de deshacer. Un texto desactivado queda sin cambios en la salida de todos los idiomas y en los idiomas de visualización de las páginas, y `missing_words`, `collect_texts`, la comprobación `translations` y las líneas que recibe un traductor lo omiten. Su entrada sigue en el diccionario y traduce las mismas palabras en otros lugares. El archivo del proyecto guarda lo desactivado como `skip_texts` y `skip_pages` en `data/languages.json`, omitidos cuando se traduce todo. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Sugerencias al escribir (hoja de ruta 4.13): el comando `suggest_translations` de `languages` (`text`, `limit` opcional, 10 si no se da) lista las líneas de los diccionarios del proyecto y del sistema que contienen el texto, sin distinguir mayúsculas, y tienen una traducción a un idioma de destino: primero las que empiezan por él. Cada una tiene `text`, `translations` (código de idioma a traducción, la del proyecto antes que la del sistema) y `system` (verdadero para una línea que solo tiene el diccionario del sistema). El texto de función, la descripción de página y los textos libres del editor las ofrecen en una ventana emergente bajo el campo mientras se escribe; elegir una establece el texto y copia en el diccionario del proyecto las traducciones que no tiene, en un paso de deshacer. Solo se leen los diccionarios: nada sale del ordenador al escribir. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Textos de propiedades colocados: el comando `remove_placed_property` (`id`, `key`) del plugin integrado `properties` elimina el texto de la clave, cada copia de ella, y responde con `removed` y `placed`; se rechazan una clave no colocada en el símbolo y una clave a la que está acoplado otro texto del símbolo. `get_page` enumera las `placed_properties` de cada símbolo: `key`, `dx`, `dy`, `size`, `hidden` y `dock_to`. `place_property` y `remove_placed_property` ignoran los espacios alrededor de `key`. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Propiedades de lista: un `format` de `define_property` que empieza por `each` define una lista (`each point in connection_points`, después `name: point.name` y otras partes, una por línea). `list_property_definitions` da sus `parts` (`null` en cualquier otra propiedad) y `get_properties` un valor para cada parte de cada entrada, `user.io[2].address`; esas claves valen también en `place_property`. El comando `place_list_property` (`id`, `key`, opcionales `parts` y `distance` en mm, 5 si no se indica) coloca los textos de todas las entradas junto a un símbolo, una fila por entrada y una columna por parte; responde `added`, las claves de los textos nuevos, y `placed`. Un texto ya colocado se queda donde está. `eval_format` da una lista como líneas de clave y valor. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Galería de propiedades: `list_property_gallery` (opcionales `filter` y `object`) enumera las propiedades prediseñadas que trae el programa: `entry`, `name`, `description`, `class`, `format` y `preview` (`object` y `text`: lo que da en el objeto, o en el primero del proyecto en el que da un texto; `null` si no hay ninguno). No están en ninguna lista del proyecto ni se calculan allí hasta que `add_gallery_property` (`entry`, opcional `key`) añade una como propiedad definida por el usuario; la respuesta es la de `define_property`. Un plugin añade entradas propias con `reg.gallery_property(Entry { … })`, uno externo las enumera como simples datos en `gallery` de `describe`: `key` (snake_case, única), `name`, `description`, `class` (`device`, `function`, …) y `format`; un formato que no se puede leer hace rechazar el plugin. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Texto de función automático: la propiedad `function.automatic_text` es el texto de función introducido o, si no hay, lo que da el formato `function.automatic_text_format` en la función; sin formato es el texto de función de ruta de la columna. El formato es un valor corriente: `set_project_defaults` lo fija para el proyecto, `defaults` de `define_function` para una definición de función, `set_properties` para una sola función; se rechaza un texto que no es un formato. La relación `signal_target` de un punto de conexión lleva a las primeras funciones que interrumpen su señal, a través de bornes, conectores y puntos de interrupción y en otras páginas. `enter_automatic_function_texts` (opcional `ids`) introduce el texto automático de las funciones que no tienen uno propio como un solo paso de deshacer y responde `changed`, sus ID; sin `ids`, las páginas liberadas quedan como están, y se rechaza uno de los `ids` en una página liberada. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Cambios locales de los esquemas de colocación: un texto cambiado en un símbolo que usa un esquema (`place_property`, o movido o formateado en el modo de texto del editor) se marca como definido por el usuario, y volver a colocar el esquema (`apply_property_scheme` sin `ids`, `edit_property_schemes`) lo conserva. `apply_property_scheme` con `ids` reemplaza cada texto. El comando `reset_placed_property` (`id`, `key`) vuelve a tomar el texto de la clave del esquema; una clave que el esquema no coloca se elimina como con `remove_placed_property`. Responde con `scheme`, `placed` y `user_defined`. `get_page` da a cada símbolo de un esquema su `scheme` y `user_defined`, y a cada entrada de `placed_properties` su `user_defined`. Un proyecto con un texto así se escribe en el formato 2026.12.27. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Colocaciones adicionales: un símbolo que muestra una función dibujada en otro lugar (hoja de ruta 2.19) tiene en `get_page` `placement_of`, el identificador del símbolo de esa función; su `label` y su `function_text` son los de la función. `update_symbol` con `label` o `function_text` y los comandos de propiedades cambian la función, y se rechazan donde está dibujada en una página liberada.

Operaciones de colocaciones (hoja de ruta 2.19): el plugin integrado `drawing` tiene cinco comandos para los símbolos de un dispositivo. `id` es el identificador de un símbolo; `list_placements` indica además para cada símbolo `function`, el identificador del símbolo que lleva su función, y `main`, si esa función es la función principal del dispositivo o podría serlo. `place_function` (`id`, `page`, `symbol`, `x`, `y`, opcionales `rotation`, `mirror` y `exact`) dibuja una vez más la función de `id`, una función o una de sus colocaciones. `x` e `y` se redondean a 4 mm; con `exact` quedan como se indican. El símbolo nuevo es una colocación adicional y tiene que ser un símbolo unifilar o de vista general; en una página de vista general vale cualquier símbolo salvo uno P&ID. Una función dibujada solo en unifilar toma su símbolo multifilar en una página de esquema: entonces el símbolo nuevo es la función y el antiguo su colocación, y la respuesta lo indica en `function_moved` (`from`, `to`). El comando lo rechaza cuando otro símbolo tiene la función principal del dispositivo (una función auxiliar lo sigue siendo a su lado), cuando la única función principal pasaría a ser un contacto y con un símbolo P&ID. `move_placement` (`id`, `x`, `y`, opcional `page`) mueve un símbolo, también a otra página; conserva su identificador, su designación y sus enlaces, y los cables de la página que deja se quedan allí. Ambos rechazan una página gráfica, un tipo de representación que no está activo y una segunda colocación de un tipo distinto de `overview`; `move_placement` tampoco lleva la función misma a una página de vista general, salvo que su símbolo sea un símbolo de vista general, ni la única función principal de un dispositivo, dibujada en unifilar. `replace_symbol` (`id`, `symbol`) cambia el símbolo por uno con el mismo número de puntos de conexión y rechaza otro número, que `update_symbol` admite; con ambos, una colocación adicional lo sigue siendo. Un cambio de símbolo que cambia el tipo de representación se comprueba como un movimiento y se rechaza si deja el dispositivo sin función principal. Estos tres responden con el símbolo, su `page` y su tipo de representación (`type`), los dos primeros también con `wires_cut` cuando el símbolo se insertó en cables. `remove_placement` (`id`) quita un símbolo y responde con `removed`, `tag` y `function`, el símbolo que lleva ahora la función, o `null` cuando la función ha desaparecido con su único símbolo. Rechaza la única colocación de la función principal; una vista general o un elemento del diseño del armario no cuenta como otra. `set_main_function` (`id`) convierte la función en la función principal de su dispositivo: los demás símbolos de una función principal de este pasan a ser funciones auxiliares. Responde con `tag`, `main` y `auxiliary` (sus identificadores), y rechaza una función que no está en ninguna representación que pueda llevar la función principal y, junto a otras funciones, un símbolo que no dibuja una función principal, como un contacto. Un dispositivo al que solo le quedan funciones auxiliares (su función principal eliminada o con otra designación, una copia) recibe la primera como función principal. Los cinco rechazan un símbolo que no pertenece a ningún dispositivo, un carril, una canaleta u otro elemento del diseño del armario que no sea un dispositivo y un cambio en una página liberada. El tipo de representación resulta de la página y del símbolo. El ajuste del proyecto `project.active_representation_types` enumera los tipos activos, sus claves separadas por comas (`multi_line`, `single_line`, `overview`, `pid`, `fluid`, …; vacío: todos), y rechaza una clave desconocida; la comprobación `representation_types` avisa de los símbolos de dispositivos dibujados en otro tipo. Cuando una función pasa a otro símbolo, por `remove_placement`, `place_function` o el borrado de su símbolo, ese símbolo con su propio identificador es la función desde entonces: lea el identificador en la respuesta o de nuevo en `list_placements`. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia. `link_placement` (`id`, `function`) convierte el símbolo `id` en otra colocación de la función `function` de su dispositivo dibujada en otro lugar: un símbolo unifilar o de vista general, o un dibujo multifilar en una página de esquema con el mismo tipo de función y las mismas designaciones de puntos de conexión, que pasa a ser su referencia cruzada de pareja (tipo `pair_cross_reference`, como en EPLAN). Una referencia cruzada de pareja no tiene cables: `link_placement` rechaza un dibujo cableado y nombra sus puntos de conexión cableados. La función cableada y su referencia cruzada de pareja se refieren la una a la otra, y la función principal del dispositivo ya no enumera esa función. Con `function` 0 el símbolo vuelve a ser una función propia. Responde con `id`, `function` y el tipo de representación (`type`). La comprobación del proyecto informa de las designaciones de puntos de conexión de un dispositivo usadas por dos de sus funciones dibujadas del mismo modo y ofrece `link_placement` como corrección rápida. Un borne dibujado una vez más con `place_function` en una página de esquema es una parte suya: cableado allí y unido al borne, con los siguientes puntos de conexión libres de su artículo. `distribute_terminal` (`id`, `page`, `x`, `y`, opcionales `dx`, `dy` y `count`) dibuja partes en fila hasta que estén dibujados todos los puntos de conexión del artículo, o `count` de ellas, y responde con `terminal`, `pieces` y `wires_cut`; `get_strip` nombra las `pieces` de cada borne. `optimize_terminals` (`strip`, opcionales `ids`, `part`, `part_n`, `part_pe`, `part_shield`, `points`, `keep_designations`, `keep_point_designations`, `sort_connected`, `sort_pe` y `scheme`) reúne partes conectadas en bornes completos; responde como `get_strip` con `optimized` (de cada borne `id`, `key`, `was`, `drawings`, `points`, `part` y `changed`), `jumpers_made`, `order_changed` y `left_out` (`id`, `key`, `reason`). Con `dry_run` solo los enumera y no cambia nada.

Colocaciones en el diseño del armario (hoja de ruta 2.19): un elemento de un dispositivo entero es la colocación `panel_2d` de la función principal de su dispositivo. `list_placements` da también `function` y `main` para él; `function` es `null` para un borne o un artículo colocados por separado y para un dispositivo sin función principal. No se guarda nada para ello: después de `set_main_function` el elemento pertenece a la nueva función principal, y `rename_device` cambia el nombre del elemento junto con el dispositivo. `place_function` con `enclosure` (`face` opcional) en lugar de `page` y `symbol` coloca allí el dispositivo de la función principal `id` (`id` también puede ser el elemento de un dispositivo entero en el diseño del armario: representa su función), con el artículo y el tamaño de sus artículos, y responde con el elemento, su `enclosure`, `type` y `function`. Rechaza una función que no es la principal, un dispositivo que ya está en el diseño del armario (también con su grupo de dispositivos o su válvula), una sala, y `page`, `symbol`, `rotation`, `mirror` o `exact` junto a `enclosure`. `remove_placement` quita el elemento `id` de un dispositivo del diseño del armario; lo que está montado encima se queda. Su `function` es la función que mostraba el elemento y que permanece en el esquema, o `null` donde `list_placements` da `null`. `move_placement`, `set_main_function` y `replace_symbol` rechazan un elemento del diseño del armario: `set_panel_item` lo mueve. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Conectores complementarios (hoja de ruta 2.21): una fila de `project.plugs` puede tener `mate`, el id oculto del dispositivo de su conector complementario (su identificación es la clave de ese id en `device_ids`); los pines de un conector y de su complementario con la misma designación se acoplan cuando ambas filas se nombran mutuamente. El plugin integrado `plugs` tiene los comandos `couple_plugs` (`plug`, `counterpart`; un conector acoplado antes se desacopla de su complementario anterior, una identificación que no es un conector se rechaza) y `uncouple_plugs` (`plug`), cada uno un paso de deshacer para ambos conectores, y `get_plug` muestra `counterpart` (`id` y `plug`, `null` sin complementario). Las filas de los conectores cambiaron, así que `API_VERSION` es 2; un plugin escrito para 1 sigue funcionando, y un proyecto con el que responde conserva `mate` tal como lo recibió.

Definiciones de conectores (hoja de ruta F08.15): una fila de `project.plugs` puede tener `definition` con `kind` (`plug`, `coupling`, `receptacle`), `side` (`Pair`, `Male`, `Female`), `function_text` y `pins`, las designaciones con el lado de cada una; el conector existe entonces sin un pin colocado. Una fila de los artículos de un dispositivo puede tener `pins`, las designaciones de los pines que la llevan: cuenta una vez por cada uno. El plugin `plugs` tiene los comandos `define_plug` (`plug`, opcionales `kind`, `side`, `function_text`, `part`), `add_plug_pins` (`plug`, opcionales `pins`, `side`; sin `pins`, los de las carcasas), `remove_plug_pins` (`plug`, `pins`), `rename_plug_pin` (`plug`, `pin`, `new`) y `set_plug_contacts` (`plug`, `pins`, opcional `parts`, opcional `side`: `male` o `female`, cuyos contactos se sustituyen mientras los del otro lado se conservan; `list_devices` lo muestra como `side` del artículo). De un conector definido `get_plug` muestra también `definition` y, en sus pines, `defined`, `not_placed` y `contacts`; `list_plugs` muestra `definition` y `pins_defined`, `list_devices` los `pins` de un artículo. Las adiciones son compatibles hacia atrás; `API_VERSION` no cambia.

### Normas ordenadas

Los anfitriones que anuncian `library_standards` guardan `standards` en el proyecto: `order` (las normas delante de General, gana la primera que tiene una clave), `kinds` (listas de tipos sueltos), `pins` (por tipo y clave, la norma con la que se queda un elemento) y `libraries` (por norma, sus `plot_frame`, `macro`, `page_template`, `plot_style_table`, `title_block`, `report_form` (un objeto por nombre de informe), `report_scheme`, `report_definition`, `table`, `labeling_scheme`, `import_scheme`, `export_profile`, `numbering_scheme`, `property_scheme`, `check_scheme`, `revision_style`, `revision_index_scheme`, `comparison_scheme`, `workflow_bundle`, `symbol` y `component_class` (macros de ventana y de página)). Un marco, una macro 3D, una plantilla de página, un cajetín, un formulario de informe (clave: el nombre del informe), un esquema de informe (clave: `<report>/<name>`), una definición de informe, una tabla de sustitución global (`table`), un esquema de marcado, un esquema de importación, un perfil de exportación, un esquema de numeración (clave: el tipo que numera), un esquema de comparación, una macro de ventana o de página o la tabla de estilos de trazado se busca por su clave en las normas de la lista hasta General, los elementos propios del proyecto. Un proyecto cuyas normas contenían elementos se escribía en el formato de archivo 9, uno sin ellos en el formato 8; desde el formato 2026.12.27, cada proyecto se escribe en el formato más reciente. Un plugin que responde con un proyecto conserva `standards` tal como lo recibió; los campos y tipos que el anfitrión no conoce también se conservan.

Las disposiciones de propiedades, los esquemas de comprobación, los estilos de revisión y los esquemas de numeración del índice de revisión se nombran por el ID de biblioteca de un elemento: `scheme` de un símbolo, `scheme_id` de `check_settings`, `style` e `index_scheme` de `revision_marking`. Tal referencia vale por la clave del elemento que tiene ese ID, en General o en otra norma, y la clave se busca en la lista: un cambio de la lista cambia, pues, el elemento y deja la referencia como está. Un elemento renombrado por una sincronización conserva su ID, de modo que la referencia lo sigue. Cuando un cambio quita el elemento y otra norma tiene uno con su nombre, la referencia recibe el ID de este; si para ello tuvieran que cambiar símbolos de una página liberada, el cambio se rechaza nombrando la página. Cuando se borra a mano el archivo de un elemento, nada puede rechazarlo: la comprobación `standards` avisa entonces de la elección cuyo elemento ya no tiene ninguna norma. Cuando una disposición viene de otra norma tras `set_standards`, `pin_library_item`, `copy_library_item`, `remove_library_item` o `sync_library`, sus símbolos se colocan de nuevo según ella en las páginas modificables. Se rechaza un cambio tras el cual ninguna norma tendría una disposición que usan símbolos, o el esquema de comprobación, el estilo de revisión o el esquema de numeración del índice de revisión elegidos. Mientras una norma los oculta, los comandos que cambian estos elementos lo rechazan, también `set_check`, `set_message_level`, `set_message_type` e `import_check_scheme`, que cambian el esquema de comprobación en uso. `list_property_schemes` y `list_check_schemes` dan `standard`.

Una norma del proyecto también puede contener símbolos: con su propia clave `user:`, o con la clave de un símbolo incluido, en cuyo lugar se dibujan entonces. `copy_library_item` con `kind` `symbol` copia un símbolo del proyecto en una norma, con `as` (`coil`) bajo la clave del símbolo incluido. Cuando un símbolo dibujado en lugar de uno incluido difiere de él en algo más que el dibujo, las respuestas de `set_standards`, `copy_library_item`, `remove_library_item` y `pin_library_item` tienen `symbol_differences`, una lista de `key`, `standard` y `differs` (`points`, `function`, `connections`: puentes, puntos internos, conexiones de fluido y direcciones), y la comprobación `standards` lo indica: las redes de las páginas pueden ser entonces otras. En los cálculos y la simulación sigue siendo lo que es la clave incluida. Los símbolos que el proyecto contiene para una norma se buscan antes que los incluidos del mismo nombre: la `nfpa` del proyecto va, pues, antes que la `nfpa` incluida. Ningún símbolo colocado cambia: cada página que coloca la clave dibuja el primer símbolo encontrado, y las exportaciones hacen lo mismo. Se rechaza un cambio tras el cual un símbolo tendría otros puntos de conexión (designación y posición) que antes, y se nombran, porque allí terminan hilos; también uno tras el cual ninguna norma tendría un símbolo colocado. Los símbolos incluidos no se pueden copiar en una norma ni quitar de ella.

`adopt_us_conventions` (plugin `standards`) adopta las convenciones de EE. UU. en un paso: la propiedad de proyecto `project.units` pasa a ser `in` (longitudes, coordenadas y cotas nuevas en pulgadas), `nfpa` se pone delante de las normas y `Tabloid ladder (NFPA)` pasa a ser el marco por defecto de las páginas que no eligen ninguno; responde con `units`, `default_frame` y `standards`.

El plugin integrado `standards` tiene los comandos `list_standards`, `set_standards` (`order`, `kind`), `copy_library_item`, `remove_library_item`, `pin_library_item` (un `standard` vacío retira la fijación; se rechaza si no hay ninguna) y `resolve_library_item` (`kind`, `key`). `set_library_master` (`folder`; vacío la quita) establece la biblioteca maestra de General, una carpeta de la empresa que `sync_library` toma como `source` cuando no se nombra ninguna y con la que el editor compara al abrir el proyecto (`masters` de `list_standards`). `set_library_follow` (`mode`: `offer` o `apply`; `followed` de `list_standards`) define cómo sigue el proyecto esa biblioteca maestra: con `apply`, el editor toma sin preguntar los elementos más recientes en la biblioteca maestra, como un solo paso de deshacer, al abrir el proyecto y en *Sincronizar biblioteca…*, y solo ofrece el resto (nunca un elemento nuevo, uno cambiado en ambos lados, una copia más reciente del proyecto o un elemento fijado); se rechaza sin biblioteca maestra, y quitar la biblioteca maestra quita también el modo. `list_standards` nombra los tipos que una norma puede contener en `can_hold` y los que siguen siendo de General en `general_only` (`kinds` y `reason`). `set_standards`, `pin_library_item`, `copy_library_item` y `remove_library_item` responden con `changed`: los marcos, cajetines, formularios, esquemas y definiciones de informe, las tablas de sustitución globales que nombran los formatos, el esquema de marcado elegido y los esquemas de numeración de los tipos cuyos elementos guardan un número que difieren tras el cambio (`kind`, `key`, `from` y `to`: las normas, null para un elemento integrado), sus páginas (`pages`), cuáles de ellas están liberadas (`released`) y sus bloques de informe (`report_blocks`); las páginas liberadas también cambian. En una disposición de propiedades, `pages` son las páginas cuyos símbolos se colocan según ella, y las liberadas (`released`) conservan sus textos. `set_standards` y `remove_library_item` se rechazan, nombrando las páginas, cuando un marco, un cajetín, un esquema o una definición de informe que usan las páginas (o los bloques de informe) dejaría de encontrarse (un cajetín con el nombre de uno integrado vuelve a este; un informe sin formulario propio muestra todas sus columnas), y cuando un formato perdería su tabla de sustitución o el marcado el esquema de marcado elegido. Editar o borrar un elemento que oculta una norma lo rechazan `set_frame`, `delete_frame`, `set_title_block`, `title_block_from_dxf`, `add_title_block_image`, `rename_title_block`, `delete_title_block`, `set_report_scheme`, `move_report_column`, `define_report`, `delete_report`, `save_page_template`, `delete_page_template`, `save_panel_macro`, `import_plot_styles`, `define_replacement_table` y `remove_replacement_table` (nivel `global`), `set_marking_scheme` (elegirlo no se rechaza), `move_marking_column`, `set_import_scheme`, `remove_import_scheme`, `set_export_profile`, `remove_export_profile` y `set_numbering_scheme`; `list_page_templates` y `list_title_blocks` dan `standard` (la norma de la que viene un elemento, null para uno integrado) y cuentan un elemento como `builtin` solo mientras ninguna norma lo tiene; `list_report_schemes`, `list_report_definitions`, `marking_schemes`, `list_import_schemes`, `list_export_profiles` y `list_numbering_schemes` también dan `standard`; una biblioteca de propiedades que se carga deja fuera las tablas de sustitución que oculta una norma; `parts_company_forms` deja fuera los marcos, cajetines, esquemas y definiciones de informe que oculta una norma y los nombra en `shadowed`. La comprobación `standards` lista los marcos, cajetines, formularios, esquemas y definiciones de informe de las páginas, las tablas de sustitución de los formatos, el esquema de marcado elegido y los esquemas de numeración de los tipos cuyos elementos guardan un número tomados de una norma más abajo en la lista que la primera que tiene su tipo. Los nombres de normas se escriben en minúsculas y solo contienen letras, dígitos, `_`, `-` y `.`; los nombres de un archivo de proyecto se normalizan igual al leerlo (`general` es General: sus elementos en `libraries` se descartan). `copy_library_item` solo copia en una norma de la lista del tipo. Un proyecto compartido solo pasa al formato 9 en el servidor de proyectos mientras ninguna otra sesión lo tiene abierto (el guardado se rechaza hasta que cierren), porque las sesiones de versiones anteriores no notarían el cambio. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

### Números de elemento del proyecto

Los símbolos y definiciones de función del proyecto guardan un número de elemento propio (hoja de ruta 3.7), según el esquema de numeración de su tipo (`list_numbering_schemes`): `number` de un símbolo y de una definición de función en el archivo de proyecto, omitido cuando está vacío (un proyecto que contiene uno se escribe en el formato 2026.12.27). `set_item_number` (plugin `numbering`; `kind` `symbol` o `function_definition`, `key`, `number`, vacío lo retira) lo asigna en un paso de deshacer y rechaza un número que no se ajusta al esquema, que tiene otro elemento del tipo (para una definición de función también uno suministrado) o cuyo segmento de puntos de conexión (el quinto; `n` para cualquier cantidad) difiere de los puntos de conexión del elemento; `set_numbering_scheme` (`kind`, `segments`: objetos con `key`, `name` y `step`, o `remove`) da al proyecto un esquema propio para uno de los dos tipos (`numbering_schemes` en el archivo de proyecto, omitido cuando está vacío; el tipo de biblioteca `numbering_scheme`, que también puede tener una norma), no cambia ningún número y responde con los elementos cuyo número no encaja (`misfits`), y se compara el segmento `points` de ese esquema; `list_numbering_schemes` da los esquemas que se aplican en el proyecto abierto con la norma de la que vienen (`standard`; `null`: suministrado); `list_item_numbers` (`kind`, opcional) lista los elementos con su `number` (`null`: ninguno). `list_function_definitions` y `define_function` muestran `number` (una definición suministrada su número derivado); una copia bajo otra clave (`from`) no toma el número de su base. La comprobación `item_numbers` informa de esos números escritos a mano en los archivos. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

Los anfitriones que anuncian `item_numbers` en `project_features` conservan estos números, los esquemas y el orden siguiente en el proyecto. El orden del árbol de símbolos del centro de inserción (hoja de ruta 3.7) es `order` del esquema de numeración del proyecto para el tipo `symbol`: el número de un símbolo, o el que representa un grupo, y su clave de orden; se omite si está vacío, y un esquema sin `segments` tiene los suministrados. `move_symbol_tree_entry` (plugin `numbering`; `number`, y `before`, `after` o `reset`) mueve una entrada entre las de su grupo en un paso de deshacer, solo cambia claves de orden y responde con los números del grupo en su `order`. Los añadidos son compatibles con versiones anteriores; `API_VERSION` no cambia.

El comando `edit_routing_path` (plugin `routing`; `enclosure`, `id` y, opcionalmente, `points`, `height`, `width`, `kind`, `classes`, `reserve`, `name`, `closed`, `length`) cambia una ruta de tendido en un solo paso de deshacer (hoja de ruta 2.27); lo que no se indica se queda, unas `classes` vacías las permiten todas. `closed` y `length` son campos nuevos de una ruta en el archivo del proyecto, omitidos cuando no dicen nada (necesitan el formato 2026.12.27, en el que se escribe todo proyecto). Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

`preferred` de `edit_routing_path`, y `closed` y `preferred` de `set_panel_item` (solo canaletas), fijan las vías que el tendido evita o por las que da un rodeo; `add_routing_path` y `edit_routing_path` admiten una `face` (por ejemplo `door`, `left` o `plane1a`) en la que se indican `points` y `height`, por defecto la placa de montaje. Los tres campos `RoutingPath::preferred`, `PanelItem::closed` y `PanelItem::preferred` se omiten en el archivo del proyecto cuando son falsos (formato 2026.12.27).

Los comandos `add_route_rule` (plugin `routing`; `wire` como `from|to`, `through` y `avoid` con ID de canaletas, rutas de tendido y pasos de puerta, opcionalmente `position`), `edit_route_rule` (`id`), `move_route_rule` (`id`, `position`) y `remove_route_rule` (`id`) cambian la lista ordenada de reglas de tendido, un paso de deshacer cada uno; `list_route_rules` da las reglas con sus pasos y problemas (hoja de ruta 2.27). La primera regla tiene la prioridad más alta. La comprobación `route_rules` notifica cada paso omitido. `route_rules` es un campo nuevo de la disposición en el archivo del proyecto, omitido cuando está vacío (necesita el formato 2026.12.27, en el que se escribe todo proyecto): `{"id": 7, "applies_to": {"Route": "-K1:2|-X1:1"}, "steps": [{"take": "Through", "object": 12}]}`. En lugar de `wire`, una regla general tiene `potential` (un nombre), `class` (`power`, `control` o `signal`) o `all` (`cables` o `wires`), exactamente uno de ellos; `list_route_rules` devuelve la misma clave, y el archivo del proyecto tiene `{"Potential": "24V"}`, `{"Class": "Signal"}`, `"Cables"` o `"Wires"` en `applies_to`. Desde el formato 2026.12.27 la lista contiene también cómo se tiende un recorrido a mano: una regla con el destino `{"Route": "<route>"}` (`{"Wire": …}` se sigue leyendo como tal), cuyos pasos son `{"point": {…}}` y `{"beside": {"route": …, "from": {…}, "to": {…}}}`. El campo `controls` de la disposición conserva solo la capa y los extremos pelados de un recorrido; sus antiguos `points`, `slant_end` y `follow` se leen y se convierten en tales reglas. Los comandos de recorridos conservan sus nombres, parámetros y respuestas; `list_route_rules` da estas reglas con la clave `route`, y `edit_route_rule` las rechaza. Una regla así puede tener varios pasos `beside`, en su orden: el recorrido va junto a cada uno entre su `from` y su `to`, y el tendido automático tiende el camino entre dos de ellos; `follow_route` toma `stretch` (desde 1) para uno más y devuelve en `further` los recorridos que sigue más adelante. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia. `through` y `avoid` también admiten segmentos de un mazo con topología guardada, como `-WH1:S1` (hoja de ruta 2.42): el paso es `{"take": "Through", "segment": 31}` y guía los hilos que van por el mazo; `closed` de `set_harness_segment` deja todos los hilos fuera de un segmento (formato 2026.12.28).

Los comandos `add_door_crossing` (plugin `routing`; `enclosure`, `y` y, opcionalmente, `leaf`, `width`, `length`, `kind`, `classes`, `name`), `edit_door_crossing` (`enclosure`, `id` y lo que cambia) y `remove_door_crossing` (`enclosure`, `id`) cambian los pasos de las hojas de puerta, un paso de deshacer cada uno; `list_door_crossings` los da con sus problemas, que también notifica la comprobación `door_crossings` (hoja de ruta 2.27). Los hilos, los cables y la longitud calculada de los tubos pasan por ellos: primero por uno para su tipo o clase, luego por el más cercano. `leaf` cuenta desde 1 en los comandos. `door_crossings` es un campo nuevo de un armario en el archivo del proyecto, omitido cuando está vacío (necesita el formato 2026.12.27, en el que se escribe todo proyecto), donde `leaf` cuenta desde 0: `{"id": 7, "name": "C1", "leaf": 0, "y": 700, "width": 50, "kind": "Wires"}`. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

El comando `field_edit_segment` (plugin `field`; `segment` y, opcionalmente, `a`, `b`, `kind`, `width`, `height`, `classes`, `divider`, `reserve`, `part`, `length`, `bend_radius`, `closed`, `name`) cambia un tramo de la red de recorridos de la planta en un paso de deshacer (hoja de ruta 2.27); lo que no se indica se conserva, `classes` vacío las permite todas. En un tramo con `closed` no se tiende ningún cable; `field_add_segment` también acepta `closed`, y `field_plan` lo muestra. `closed` es un campo nuevo de un tramo en el archivo del proyecto, omitido cuando no está puesto (necesita el formato 2026.12.27, en el que se escribe todo proyecto). Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

### Hashes de los elementos de biblioteca

`list_library_items` (plugin `library`, solo lectura) lista los elementos de biblioteca del
proyecto (artículos, símbolos, cajetines, marcos, macros, esquemas de informes y los demás
tipos que una carpeta de proyecto escribe como archivos de `library/`), cada uno con
`standard` (`general`, o la norma del proyecto que lo contiene), `kind`,
`key`, `id` y `hash`. `kind` lista solo los elementos de un tipo: `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `report_scheme`, `property_scheme`, `function_definition`, `property`, `table`, `page_template`, `layer`, `report_form`, `rule_set`, `plot_style_table`, `dictionary`, `labeling_scheme`, `page_type`, `report_definition`, `check_scheme`, `view_definition`, `revision_style`, `revision_index_scheme`, `segment_definition`, `script`, `numbering_scheme`, `comparison_scheme`, `component_class`, `workflow_bundle`, `macro_update_scheme`, `member_numbering`, `designation_scheme`, `parts_import_scheme`; otro
nombre es un error que los enumera.

`pin_library_revision` (`kind`, `key`; `unpin` lo quita) fija un elemento de biblioteca en la
revisión del proyecto: `sync_library` y el diálogo *Sincronizar biblioteca* lo listan con el caso
`pinned` y no lo sustituyen ni lo eliminan, aunque el origen sea más reciente, y un `take` de él
se rechaza. Las fijaciones se guardan en `standards.revision_pins` (por tipo, los ID de los
elementos, de modo que una fijación sigue a un cambio de nombre); `list_library_items` las da como
`revision_pins`. `unpin` también acepta un ID así como `key`: la fijación de un elemento que ya no
existe no la encuentra ninguna clave.

Una sincronización toma sin preguntar un elemento más reciente en el origen solo si los historiales muestran que el estado del origen
procede del estado del proyecto. Si el proyecto volvió a su estado desde uno a partir del cual el origen siguió (una sincronización deshecha, un
cambio hacia atrás), el elemento es `both_changed` y se propone el lado del proyecto, también con una fecha más antigua. Si el estado del
proyecto no es el de su última revisión, o el origen pasó de él y volvió, sigue siendo `source_newer` pero no se toma. Ambas filas tienen
`uncertain` (fecha y autor del estado del proyecto), una nota lo dice, y `take` con el nombre toma el elemento. Un cambio propio que el
proyecto deshizo no cuenta, ni un elemento sin revisiones. Mientras el historial del proyecto no se pueda leer por completo, cada
elemento se toma solo por su nombre; las notas dicen qué falla. Ningún comando repara las líneas dañadas: restaure los archivos de
`history/` desde git o una copia de seguridad.

`publish_library` (línea de comandos, MCP y el asistente del editor) envía elementos en el otro sentido, a la biblioteca
maestra o a la carpeta `target`. Lista lo que se enviaría salvo que `dry_run` sea `false`, pues deshacer no llega a esa carpeta.
Se envían los elementos más recientes en el proyecto (`newer`); uno que la biblioteca maestra no tiene (`new`) solo con `items`
(`<kind>:<key>`, separados por comas: solo estos) o `new`. Uno marcado `uncertain` (fecha y autor del estado de la
biblioteca maestra) solo va si se nombra: los historiales no muestran que el estado del proyecto proceda del actual de la biblioteca
maestra, por ejemplo tras deshacer una sincronización, también con un cambio posterior, o si esta no tiene historial del elemento.
El envío sobrescribe ese estado para todos, y la respuesta avisa de ello. Los demás se listan con su caso y nunca se escriben, tampoco si se
nombran: `newer_in_master`, `both_changed`, `no_history`, `removed_in_master` y `removed_in_project`. Para enviar un elemento
cambiado en ambos lados, tome el de la biblioteca maestra con `sync_library` y luego cambie el elemento de nuevo, o deshaga ese paso y nombre el elemento: el
elemento del proyecto sigue entonces al de la biblioteca maestra. Las revisiones van a `history/` de la biblioteca maestra, con una
entrada `publish_library` a nombre del remitente. El envío mantiene el archivo de bloqueo `journal/library.lock` en la carpeta
maestra y compara otra vez bajo él: si dos personas envían a la vez, la segunda se juzga por lo que envió la primera. No se envía nada mientras el historial o la biblioteca no se puedan leer por completo, ni si la biblioteca maestra es un
proyecto de otro formato de archivo: ábrala y guárdela primero con esta versión. Un elemento sin sitio en ella se lista con el motivo
y no retiene a los demás. Una carpeta
bloqueada, una que no se puede escribir y un archivo cambiado mientras tanto son errores, y no se escribe nada. En el editor, un agente
solo envía a la biblioteca maestra que nombra el proyecto.

Una norma distinta de General tiene su propia biblioteca maestra: `set_library_master`, `set_library_follow`,
`sync_library`, `publish_library` y `pin_library_revision` aceptan `standard` (una norma que el proyecto nombra; General si falta).
Una sincronización es de una sola norma: lee los archivos de `library/<norma>/` de su biblioteca maestra, conoce
los mismos casos que la de General y no cambia ni la lista, ni las fijaciones, ni los elementos de otra norma. Sus
filas llevan `standard` y se llaman `<norma>:<tipo>:<clave>` (`acme:title_block:Client`), también en `take`; los
nombres de General quedan como están. Un elemento nuevo o renombrado tras el cual el proyecto encontraría un
elemento que usa en otra norma no se toma por defecto: su fila tiene `moves` (`from`, `to`: las normas, null para
un elemento integrado; `used_by`: las páginas y los bloques de informe, vacío cuando lo usa el proyecto entero), y
`take` con su nombre lo toma. La respuesta tiene `changed`, como la de `set_standards`, y una toma tras la cual
una página ya no encontraría su elemento se rechaza nombrando las páginas.

El hash es el hash BLAKE3, en 64 dígitos hexadecimales, del contenido del elemento en una
forma normal: el `item` de su archivo como JSON sin espacios, las claves de cada objeto
ordenadas por sus bytes UTF-8. En las cadenas solo se escapan `"` y `\` (`\"`, `\\`) y los
caracteres de control U+0000 a U+001F, como `\b`, `\f`, `\n`, `\r`, `\t` o si no `\u00xx`
con dígitos hexadecimales en minúscula; cualquier otro carácter queda en UTF-8. Un entero de
64 bits (un número escrito sin `.` ni exponente, de -2^63 a 2^64-1) se escribe exactamente con
sus dígitos, también por encima de 2^53. Un número de coma flotante entero dentro de 2^53 se
escribe como entero (`60.0` como `60`), salvo -0.0, que conserva su signo y se escribe
`-0.0`. Cualquier otro número de coma flotante se escribe en la forma más corta que se vuelve
a leer como el mismo valor, como la escribe serde_json 1.0.154 (con zmij): con punto decimal
cuando su primer dígito está entre 10^-5 y 10^15 (`0.00001`, `123.456`), si no con un
exponente con su signo y sin ceros a la izquierda (`1e-7`, `1e+21`, `1.5e+300`).

El ID, la clave y el nombre del sobre no se incluyen en el hash. Donde el elemento contiene su
nombre (`key` de un símbolo, `number` de un artículo, `name` de un cajetín), un cambio de
nombre cambia ese campo y con ello el hash; el formulario de un tipo de informe
(`report_form`) no contiene el informe al que sirve, así que al renombrarlo conserva el hash.
El ID indica que dos elementos son el mismo. El hash es el del elemento en su archivo, y un
guardado que no cambia nada lo conserva.

Una entrada no se lista cuando su clave está vacía, cuando otra entrada de su tipo tiene la
misma clave o cuando su clave da el nombre de archivo de otra entrada; cada una de esas
entradas figura bajo `skipped` con `kind`, `key` y `reason` (`empty_key`, `repeated_key`,
`same_file`), así que una clave repetida da una entrada por cada entrada que la comparte. Una
clave repetida o un nombre de archivo compartido guarda todo el tipo en su archivo de datos en
lugar de un archivo por elemento, igual que una clave vacía en los tipos guardados en un
archivo de datos; los artículos y los símbolos escriben una entrada con clave vacía en un
archivo propio. Las demás entradas de un tipo guardado en su archivo de datos se listan
igualmente, con el hash que tendría su propio archivo. La ampliación es compatible con
versiones anteriores; `API_VERSION` no cambia.

```json
{"items": [{"standard": "general", "kind": "symbol", "key": "user:x", "id": "0193a4c2-…", "hash": "9f2c…"}], "skipped": [{"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}, {"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}]}
```

### Scripts guardados

Un proyecto guarda scripts: secuencias de comandos que se ejecutan como un solo cambio con un solo paso de deshacer. `define_script` (`definition`) guarda uno después de comprobarlo, `list_scripts` los lista y `delete_script` (`name`) elimina uno. Cada script es un comando propio, `script_<name>`, con los parámetros que declara: la línea de comandos, el servidor MCP y `batch` lo ofrecen como cualquier otro comando, y `batch` con `dry_run` muestra lo que cambiaría. El editor los lista con los comandos de los plugins (pestaña Plugins, búsqueda de comandos), en Scripts guardados; su asistente y los agentes de IA los llaman como herramientas, y permitir un script permite los comandos que llama, no su nombre. Un script que cambió desde que se eligió no se ejecuta: un `batch` no puede volver a definir un script y llamarlo.

```json
{
  "name": "describe_pages",
  "help": "Describes the pages of a list",
  "params": [{ "name": "prefix", "kind": "str", "help": "Text before the page name" }],
  "steps": [
    { "command": "list_pages", "result": "pages" },
    {
      "command": "set_page",
      "for_each": "pages",
      "as": "page",
      "if": "page.symbols > 0",
      "args": { "page": { "=": "page.name" }, "description": { "=": "prefix & \" \" & page.name" } }
    }
  ]
}
```

- Un argumento es un valor fijo o una expresión del lenguaje de formatos, escrita como `{"=": "…"}`. Las expresiones leen los parámetros, el elemento de un `for_each` (`item`, o el nombre en `as`) y las respuestas guardadas con `result`; las listas cuentan desde 1, y un objeto de una lista se nombra por su posición (`pages[1].name`), no con un filtro. Un campo que una respuesta no tiene está vacío.
- Un parámetro con un `default` puede omitirse en una llamada.
- `for_each` nombra una lista de un parámetro o de una respuesta anterior, `if` omite una ejecución cuya expresión no es verdadera. Una ejecución de un script llama como máximo a 10.000 comandos, recorre como máximo 100.000 elementos de sus listas y guarda como máximo 32 MB de respuestas.
- Un paso que falla deshace todo el script. Cada comando se comprueba como si se llamara solo: los derechos del usuario, y la carpeta y las herramientas a las que está limitado un servidor MCP.
- Un script solo llama a comandos de plugins: ningún otro script, ninguna herramienta de la sesión como `save_project`, ni `machine_translate`, ni `simulate` con un PLC fuera de la simulación.
- Con `on`, un script se ejecuta solo tras un cambio del proyecto: `"on": {"kinds": ["created"], "objects": ["symbol"]}`, las `areas`, `kinds` y `objects` de una entrada de `events`, `{}` para todo cambio. Sus parámetros reciben según su nombre lo que cambió: `created`, `changed`, `moved`, `deleted`, `objects` (los cuatro), `pages` y `enclosures` los identificadores, `areas` los nombres, `everything` si pudo cambiar todo; cualquier otro necesita un valor predeterminado. Con un `on` no vacío, `pages`, `enclosures` y `areas` solo contienen lo que nombran sus `areas` (`pages`, `layout`, …). Se ejecuta como el cambio de un controlador de eventos: como un paso de deshacer propio, no tras deshacer ni tras el cambio de otro usuario, no tras su propio cambio, y como mucho ocho scripts y plugins seguidos.
- Un script viene con el proyecto, quizá de otra persona. Solo se ejecuta por sí mismo donde el usuario lo permite: la línea de comandos y el servidor MCP toman los nombres de la variable de entorno `OPENECRAFT_SCRIPT_TRIGGERS` (separados por comas, `*` para todos). El editor pregunta la primera vez que un script va a ejecutarse y recuerda en este ordenador el script tal como es: por uno modificado vuelve a preguntar. Donde no está permitido, un mensaje de la línea de comandos dice una vez que no se ejecutó. Llamado por su nombre se ejecuta como antes.

### Registros de complementos

Un complemento puede guardar datos propios en el proyecto: registros de un tipo que declara, en Rust con `reg.record_kind(name, kind)`, como complemento externo en `record_kinds` de `describe` (solo datos, no sigue ninguna petición). La clave de un tipo en el proyecto es `<plugin>.<name>`.

```json
{"record_kinds": [{"name": "point", "title": "Measuring point", "version": 1, "fields": {
  "name": {"title": "Name"},
  "limit": {"title": "Limit", "type": "number", "merge": "max"},
  "tags": {"title": "Tags", "type": "list", "merge": "union"},
  "device": {"title": "Device", "type": "object"}}}]}
```

El `type` de un campo es `text` (predeterminado), `number`, `flag`, `list` (de textos) u `object` (el ID de un objeto del proyecto). `merge` indica qué toma la fusión de dos ramas, o la repetición de cambios, cuando ambos lados cambiaron el campo de forma distinta: `conflict` (predeterminado: se notifica), `ours`, `max`, `min` o `union` (una lista con lo que añadió cada lado). Aumente `version` con cada cambio de los campos: un proyecto conserva la definición de la versión más alta que ha visto.

`list_record_kinds` enumera los tipos, `list_records` (`kind`) los registros, `set_record` (`id` o `kind`, `fields`) crea uno o cambia los campos indicados, y `delete_record` (`id`) elimina uno. Una orden del complemento también puede cambiar `records` del proyecto que devuelve. Cada cambio es un paso de deshacer, y deshacer solo revierte los campos que fijó. La definición se guarda en el proyecto con el primer registro, por lo que deshacer, comparar y fusionar funcionan sin el complemento; solo la edición lo necesita. La adición es compatible con versiones anteriores; `API_VERSION` no cambia.

### Operaciones de los complementos

Un complemento puede nombrar lo que hace con el proyecto: una operación de un tipo que declara es un comando cuyos pasos llevan el tipo (`<plugin>.<name>`) y los parámetros, en el registro de pasos, en las líneas del diario y del historial (`operation`) y en los `steps` de un evento. En Rust es `reg.operation_kind(name, (title, help), params, changes, run)`, como complemento externo una entrada de `operations` en `describe`, con la respuesta a la petición `apply`. Las interfaces la ofrecen como cualquier comando del complemento.

`changes` enumera lo que la operación puede cambiar: tipos de registro del complemento por su nombre y partes del proyecto por el nombre de su campo (`pages`, `layout`, `devices`, …). Una operación que cambia otra cosa falla y no cambia nada. Los pasos contienen lo que se cambió, así que deshacer, rehacer, una fusión y la repetición de un diario no vuelven a preguntar al complemento y funcionan sin él.

En la respuesta, `records` crea registros (`kind`, `fields`) o los cambia (`id`, `fields`), como `set_record`, y `deleted_records` los elimina por sus ID. Un `kind` sin punto es un tipo del propio complemento. Un `project` cambiado se toma primero. La adición es compatible con versiones anteriores; `API_VERSION` no cambia.

### Antes de una eliminación

Un complemento puede ver una eliminación antes de que se haga y rechazarla: en Rust con `reg.before_removal(name, title, kinds, |prj, removed| …)`, como complemento externo en `before_removal` de `describe`, con la respuesta a la petición `before_removal`. `kinds` nombra los tipos de objeto sobre los que se le pregunta (como en `objects` de un evento, vacío: todos).

La comprobación se consulta una vez por paso, con los ID de todo lo que el paso elimina, por tipo, y el proyecto anterior. Una orden, el editor y las herramientas de la línea de órdenes deshacen un paso rechazado y muestran el mensaje. Un programa externo dispone de 2 segundos, porque el usuario espera; uno que falla o tarda más no rechaza nada, y su error se muestra (`removal_checks_failed` en la respuesta de una orden). Deshacer, rehacer y fusionar no consultan. La adición es compatible con versiones anteriores; `API_VERSION` no cambia.

### Editores de propiedades

Un complemento puede ayudar a rellenar una propiedad: con una lista de valores para elegir o con un diálogo propio. En Rust: `reg.property_choices(name, title, &["device.mounting_site"], |ask| …)` responde una lista de `PropertyChoice` (`value`, `title`), y `reg.property_dialog(name, title, keys, form, value)` responde un `PropertyForm` (`title` y `fields`, como los parámetros de un comando) y después saca el valor de los campos rellenados. `ask` contiene el proyecto, los `objects`, la `key` y el `value` que tienen. Un complemento externo enumera sus editores en `property_editors` de `describe` y responde a `property_choices`, o con `"dialog": true` a las peticiones `property_form` y `property_value`. `objects` los nombra como `set_properties` (`device:-K1`).

El panel Propiedades, los valores de la base de datos de propiedades y las propiedades comunes de varios símbolos muestran un botón junto al campo: una flecha para una lista, tres puntos para un diálogo. También las celdas de *Editar en tabla* cuya columna muestra la propiedad, salvo en una página liberada o donde una sección de trabajo las reserva. Se puede seguir escribiendo libremente. Al editor se le pregunta una vez, cuando el usuario lo abre, al lado de la ventana; un programa externo tiene 30 segundos, y su error se muestra en la lista o en el diálogo. Un editor nunca escribe: el valor sigue el camino de uno escrito a mano, como un solo paso de deshacer, y se rechaza como él.

`list_property_editors` (opcional `key`) enumera los editores: `name`, `title`, `keys` y `dialog`. `get_property_editor` (`editor`, `object`, `key`, opcional `fields`) pregunta a uno y responde `choices`, o `title` y `fields` de su diálogo, o con `fields` el `value`; `set_properties` lo escribe. El editor integrado `used_mounting_sites` ofrece los lugares de montaje que el proyecto ya usa. Las adiciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

### Tipos de página

Cada página tiene un tipo de página, un elemento de biblioteca (tipo `page_type`) que decide cómo se comporta la página: `list_page_types` lista los tipos integrados (uno por clase de página: `schematic`, `cover`, `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`, `installation_plan`, `model_view`) y los del proyecto con `key`, `name`, `base`, `flags` (`analysed`, `autoconnect`, `report`, `graphic`, `planning`, `topology`), `origin` y `document_kind`. `define_page_type` (`key`, `name`, `base`, `flags`, `remove`) añade o cambia un tipo del proyecto basado en uno integrado (un tipo nuevo empieza con los indicadores de su base; un tipo con la clave de uno integrado ocupa su lugar; se rechaza un cambio que las páginas del tipo no podrían tomar); `set_page_type` (`page`, `type`) da a una página un tipo basado en el tipo integrado de su clase y rechaza un tipo gráfico para una página con funciones. `set_page_template_type` (`name`, `type`) hace lo mismo con una plantilla de página del proyecto, cuyas páginas reciben entonces el tipo; `list_page_templates` y `list_pages` dan el `type`, `list_pages` también `analysed` (si la página se analiza). `set_page_tree` acepta `page_type` como nivel. La lista de redes, el índice de dispositivos, las referencias cruzadas y la numeración solo toman las páginas de un tipo `analysed`; en las demás páginas de esquema y de vista general, solo los símbolos unifilares y de vista general pertenecen a sus dispositivos. Las ampliaciones son compatibles con versiones anteriores; `API_VERSION` no cambia.

### Conexiones y redes en las solicitudes

Los anfitriones que anuncian `analysis_reads` conocen dos nombres más en `reads`: `connections` y `nets`. Las solicitudes
`check`, `report` y `report_step` de una entrada así llevan en `analysis` los resultados del análisis, para que un plugin no
tenga que deducirlos de las páginas:

```json
{ "method": "check", "name": "loose_ends", "project": { },
  "analysis": {
    "connections": [{
      "key": "12:0-34:1",
      "from": { "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" },
      "to": { "page": 0, "symbol": 34, "pin": 1, "device": "-X1", "designation": "-X1:3" },
      "net": "L1", "potential": "L1", "number": "17", "color": "BK", "cross_section": "1.5", "wire_type": "", "part": "", "length": 0.0, "description": "",
      "cable": "", "core": "", "harness": "", "joint": "", "route_traced": true,
      "wires": [{ "page": 0, "id": 56 }] }],
    "nets": [{
      "name": "L1", "named": true, "fluid": false, "mixed": false,
      "points": [{ "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" }],
      "wires": [{ "page": 0, "id": 56 }] }] } }
```

`connections` son las conexiones punto a punto, `nets` las redes con los bornes puenteados. Una `page` es el índice de la
página, como en las respuestas de un plugin (`list_connections` da en su lugar el ID), y `symbol` sirve como su `item`: una
entrada que no lee páginas también puede señalar allí. `joint` es el código del puente que une los extremos, vacío en un
hilo. Una red que no es `named` tiene un nombre generado (`N14`), que cambia con las redes anteriores. Las mangueras y los
tubos no están en `connections`; `nets` los contiene con `fluid`.

El resultado se conserva hasta que cambia una de las filas enviadas: cambiar el nombre de un dispositivo o eliminar un hilo
pregunta de nuevo al plugin, mover un símbolo sin cambiar el cableado no. Una página insertada delante de otras cambia los
índices y pregunta de nuevo. `analysis` contiene solo lo que nombra la entrada y falta en otro caso. También
falta cuando `reads` tiene otro nombre que el anfitrión no conoce: la entrada recibe entonces todo el proyecto, así que un
`analysis` ausente no significa que no haya conexiones. Un anfitrión sin
`analysis_reads` envía a un plugin así todo el proyecto y ningún `analysis`, y rechaza un plugin WASM con estos nombres.

### Origen y destino de las conexiones

Los anfitriones que anuncian `connection_source_target` dan a cada conexión de
`list_connections` su origen como `from` y su destino como `to`. Gana la primera regla que
decide: un intercambio de los extremos (`layout.connection_sources`, pares de `source` y
`target` como puntos de conexión del tipo `-K1:13`), una preselección en un punto de conexión
de una función colocada (`pin_ends` del símbolo, índice del punto a `Source` o `Target`; dos
extremos con la misma preselección no deciden nada), el origen que indica un dibujo
(uniones en T orientadas, destinos de hilos dibujados, los cables de una página con un cable
por conexión) y después la opción del proyecto `wire_settings.source_by`: `Placement` (por
defecto, el extremo colocado primero: página, luego de izquierda a derecha, de arriba abajo)
o `TagOrder` (el extremo cuya identificación con sus identificadores de estructura va
primero, después el punto de conexión; los extremos sin identificación conservan la
colocación). `wire_settings` acepta `source_by` (`placement` o `tag_order`).
`exchange_connection_ends` (plugin `wiring`, `from`, `to`) intercambia los extremos de una
conexión en un solo paso; las terminaciones y los demás datos de cada extremo se guardan por
punto de conexión, así que cambian de papel con él. `set_connection_point_end` (`id`, `pin`,
`end`: `source`, `target` o `none`) fija la preselección. Los archivos antiguos se cargan sin
cambios; las ampliaciones son compatibles con versiones anteriores y `API_VERSION` no cambia.

```json
{"source": "-K2:A1", "target": "-K1:A1"}
```

### Pasarelas de PLC

Un plugin puede conectar la simulación a un PLC fuera de ella: TwinCAT, PLCSIM Advanced, un PLC de software en otro
ordenador. Enumera **pasarelas de PLC** en `plc_gateways` de `describe`: `name`, `title`, `run` (el programa, iniciado
en la carpeta del plugin como su `run`) y `params` (su configuración, como un AMS Net ID). El host convierte cada una en
un backend de PLC junto al programa integrado (`list_plc_backends`; un plugin de Rust añade uno con
`reg.plc_backend(PlcBackend { … })` y `PlcKind::Link`) e inicia su programa una vez por ejecución de la simulación, con
la variable de entorno `OPENECRAFT_PLC_GATEWAY` igual al nombre de la pasarela. El programa y el host intercambian
entonces un objeto JSON por línea en su entrada y salida estándar; las líneas de la salida que no son un objeto JSON se
omiten, y el final de lo que escribe en stderr acompaña al error que detiene la ejecución.

```jsonc
// host -> gateway, once
{"hello": {"api": 1, "cycle": 0.01, "mode": "lockstep", "args": {"ams_net_id": "5.1.2.3.1.1"},
           "points": [{"name": "Start", "address": "%I0.0", "type": "BOOL", "input": true},
                      {"name": "Valve", "address": "%Q0.0", "type": "BOOL", "input": false}],
           "program": "Valve := Start;"}}
// gateway -> host, within 10 s
{"ready": {"modes": ["lockstep", "free"], "missing": []}}
// each cycle of the PLC, answered within 2 s
{"scan": {"time": 1.23, "inputs": {"Start": true}}}
{"outputs": {"Valve": true}}
// at the end; a program still running shortly after is stopped
{"stop": {}}
// instead of an answer: stops the run with the message
{"error": "ADS error 1861"}
```

- Valores: `BOOL` como `true` / `false`, `INT` como valor bruto (analógico de 0 a 27648), `REAL` como número
  (voltios). Los nombres son los de los puntos; la pasarela los cualifica como su PLC necesita (`GVL_IO.Start`, como la
  exportación `plc_twincat`). Una salida que la respuesta omite conserva su valor.
- `program` es el programa de PLC del proyecto en texto estructurado, para una pasarela que lo ejecuta (un PLC de
  software); una que conecta un PLC con programa propio lo deja de lado.
- `mode`: `lockstep` (el valor por defecto) es un ciclo del PLC por `scan`: la pasarela escribe las entradas, hace que
  el PLC ejecute un ciclo y lee las salidas (TwinCAT con TC1701 External Control, PLCSIM Advanced). `free`: el PLC
  funciona con su propio reloj, la pasarela escribe las entradas y lee las salidas, y la simulación sigue el reloj del
  ordenador a velocidad 1. `ready.modes` dice lo que la pasarela sabe hacer; el host rechaza una ejecución en un modo
  que no enumera.
- `ready.missing`: los nombres que el PLC no conoce; la ejecución empieza sin ellos y los enumera.
- El editor habla con la pasarela en un hilo junto a su ventana, de modo que un PLC que responde despacio o no responde
  nunca la bloquea; la línea de comandos lo espera. `simulate` admite `plc`, `plc_args`, `plc_mode` y `all_scenarios`;
  el servidor MCP solo inicia una pasarela si se inició con `--allow-plc <names>`. La comprobación del proyecto
  reproduce los escenarios con el programa integrado. Las pasarelas no están disponibles en el navegador. La adición es
  compatible con versiones anteriores; `API_VERSION` no cambia.
