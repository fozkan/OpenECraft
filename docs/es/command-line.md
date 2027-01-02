# Línea de comandos, servidor MCP y plugins

Proyectos y el servidor de artículos sin ventana, para scripts y agentes de IA.

`openecraft-cli` edita proyectos y mantiene el servidor de artículos sin ventana. Los mismos
comandos se ofrecen a los agentes de IA mediante el [Model Context Protocol](https://modelcontextprotocol.io)
(`openecraft-cli mcp`, JSON-RPC por stdin / stdout), de modo que un agente puede crear proyectos,
colocar símbolos, trazar hilos entre puntos de conexión, asignar artículos, ejecutar la
comprobación, generar informes y exportar PDF / SVG / DXF / DWG.

```bash
cargo run --release -p openecraft-cli -- help                 # all commands
cargo run --release -p openecraft-cli -- help connect         # parameters of a command
cargo run --release -p openecraft-cli -- --version             # also -V or version
openecraft-cli new_project --name "Pump control" --path pump.oec
openecraft-cli new_project --example star_delta_starter --path star_delta.oec   # see list_examples
openecraft-cli -p pump.oec place_symbol --page 1 --symbol pb_no --x 200 --y 100   # -S1
openecraft-cli -p pump.oec place_symbol --page 1 --symbol coil --x 200 --y 160    # -K1
openecraft-cli -p pump.oec place_part --page 1 --part GEN.LMP-GN-24 --x 240 --y 160   # -P1 with its part
openecraft-cli -p pump.oec connect --page 1 --from -S1:14 --to -K1:A1
openecraft-cli -p pump.oec check
openecraft-cli -p pump.oec check --pages 1 --scheme strict.json   # one page, another check scheme
openecraft-cli -p pump.oec check --scheme Commissioning   # a check scheme of the project by its name or ID
openecraft-cli -p pump.oec export --format pdf --path pump.pdf
openecraft-cli --server http://127.0.0.1:8090 --token <secret> parts_import --path parts.csv
openecraft-cli --server http://127.0.0.1:8090 --token <secret> parts_import --path 6ED1052-1CC08-0BA3.edz
openecraft-cli --project drawing.oec import_eplan_symbols --path drive.edz
openecraft-cli --project drawing.oec import_eplan_symbols --path Beckhoff --part BEC.EK1100
openecraft-cli --project drawing.oec import_eplan_symbols --path Macros
openecraft-cli --project drawing.oec import_eplan_symbols --path relay_3D.ema --part ACME.RELAY
```

- En la línea de comandos cada cambio se escribe de inmediato en `--project`. En una sesión
  MCP el proyecto permanece abierto en memoria: `save_project` lo escribe, `undo` / `redo`
  revierten llamadas individuales a herramientas (`help mcp`); la línea de comandos rechaza
  `undo` / `redo`, ya que abre el proyecto de nuevo para cada comando. Un guardado que da a los dispositivos sus
  identificadores ocultos es un paso para deshacer propio: `undo` justo después de `save_project` solo revierte esos identificadores. Un archivo comprimido
  indicado como `--project` no se modifica: guarde el proyecto como archivo de proyecto
  (`save_project --path <file>.oec`) o convierta el archivo comprimido (`convert_project`).
- **Lotes:** `batch` ejecuta comandos de los plugins, `add_page` y `set_project_info` (sin archivo de
  logotipo) uno tras otro como un solo cambio, dados en un archivo JSON con `--script` o
  como `--steps '[{"command": "set_page", "args": {"page": "1", "description": "Power"}}, …]'`: un solo paso de deshacer,
  y lo que sigue a un cambio (las páginas de informe que siguen al proyecto, los archivos de una
  carpeta de proyecto, en el editor el análisis y el dibujo) sigue una vez, tras el último comando.
  Si un comando falla, se revierte todo el lote y el error indica el paso, contado desde 0.
  `--dry_run` no cambia nada: los comandos se ejecutan en una copia, y la respuesta añade
  `changes`, los cambios de cada objeto tal como los lista `compare_projects` (añadido, eliminado,
  cambiado con la propiedad y sus valores antiguo y nuevo), y `ops`, las operaciones tipadas del
  paso de deshacer que el lote registraría, tal como las escribe el diario de operaciones
  (`op_count` las cuenta). Por encima de 1.000 cambios u operaciones se omite una lista y solo
  quedan los recuentos (`changes_limited`, `ops_limited`).
- **Programas:** `run_code` ejecuta un programa JavaScript corto, dado con `--code`, que llama a
  los comandos como `oec.<command>(args)` y lee sus respuestas, para bucles y decisiones sobre
  muchos objetos: todos sus cambios son un solo paso de deshacer, y si un comando falla o se
  rechaza, se revierte todo el programa. El programa no tiene acceso a archivos, a la red ni al
  reloj; cada llamada se comprueba como una llamada propia (`OPENECRAFT_MCP_TOOLS`,
  `OPENECRAFT_MCP_ROOT`). El valor de su última expresión es la respuesta, con lo que escribió con
  `console.log`. `--dry_run` revierte los cambios y responde con ellos, como en `batch`.
  `describe_tool` muestra la firma TypeScript de cada comando (`tsSignature`).
- **Ejecuciones sin supervisión:** `run_script` ejecuta los mismos pasos en varios proyectos
  uno tras otro: `--files "a.oec;b.oecproj"` o `--folder <carpeta>` (con sus subcarpetas) los
  elige, `--steps '[{"command": "set_project_info", "args": {"company": "ACME"}}, {"command": "check"}]'`
  o `--script <archivo>.json` (una lista de pasos, o un objeto con `steps`) da los pasos. Un
  paso puede ser cualquier comando o herramienta de esta lista, también `save_project` y
  `export`; `{project}` en un valor es el nombre de archivo del proyecto sin su extensión
  (`"path": "out/{project}.pdf"`). Cada proyecto se abre en una sesión propia, los pasos se
  ejecutan en él y se vuelve a escribir; `--dry_run` no escribe ningún proyecto (tampoco una
  carpeta de proyecto), rechaza `save_project` y lista en el resultado de cada proyecto lo que
  cambiarían los pasos (`changes`, como en `batch`). La respuesta tiene un resultado por proyecto
  (`ok`, las respuestas de los pasos y, en caso de fallo, el error, su `code` y el `step`,
  contado desde 0, `write` para la escritura del proyecto, o ninguno si el proyecto no se abrió)
  y su registro, que `--output <carpeta>` también escribe como `<archivo de proyecto>.log`, bajo
  su ruta en `--folder`. Tras un paso que falla el proyecto no se vuelve a escribir; lo que un
  paso anterior escribió por sí mismo, como `save_project`, se queda. Una carpeta omite los
  archivos comprimidos, las carpetas ocultas y los originales conservados de proyectos
  actualizados (`.bak`). La ejecución se detiene en el primer proyecto que falla y lista los
  demás como `skipped`, salvo con `--on_error continue`. Si un proyecto falló, la línea de
  comandos termina con el código de salida 1 y escribe la respuesta, tras una línea que cuenta
  los fallos, en stderr.
- **Formatos de archivo anteriores:** un proyecto de un formato de archivo anterior se
  abre y se lee como cualquier otro, convertido en memoria; no se escribe nada. Solo se
  sobrescribe con consentimiento: `open_project --upgrade`, o `save_project --upgrade`,
  que conserva los cambios hechos desde que se abrió. Hasta entonces lo dice la respuesta
  de `open_project` (`not_written`), y un cambio no escrito de una carpeta de proyecto
  también lo dice (`warning`). La primera escritura conserva el original como
  `<file>.format<N>.bak` (`<folder>.format<N>.bak`, una copia de la carpeta entera sin
  `.git`, en una carpeta de proyecto o un proyecto dividido) y luego escribe el formato
  actual; las versiones anteriores de OpenECraft, también las de sus compañeros, no pueden
  abrir el proyecto convertido. Si el original no se puede conservar (sin acceso de escritura a
  la carpeta, disco lleno), no se escribe nada y el error dice por qué: escriba el proyecto en
  otra carpeta con `save_project --path` o `convert_project --output`; el original no cambia.
  `--project` lo lee pero no lo escribe sin `--upgrade` (`run_script` tampoco):
  pase esa opción o conviértalo con `convert_project`, que
  conserva el original de la misma forma y convierte una carpeta de proyecto en su sitio.
  `vault_open --path` pide `upgrade` cuando el proyecto local en `path` es de un formato
  anterior, y lo conserva de la misma forma. `batch_project_properties` no reescribe un
  archivo así y dice cómo convertirlo (`upgrade`; una prueba en seco lista sus cambios).
  El mismo consentimiento hace falta cuando un proyecto de los formatos de archivo 8 a 10
  necesita el formato 2026.12.20 (números de conexión, conexiones planificadas, colocaciones adicionales
  o funciones auxiliares de un dispositivo, mensajes aceptados por los objetos de su hallazgo),
  que OpenECraft 0.1.6 y anteriores no pueden abrir. Un proyecto que esta sesión guardó primero
  se escribe sin él. Los formatos posteriores al 11 llevan la fecha de su versión: las respuestas
  dan un formato contado como número y uno fechado como su fecha (`"from": "2026.12.18"`), y su
  original se conserva como `<file>.format2026.12.18.bak`.
- **Copiar proyectos**: `copy_project --folder <carpeta> --files "a.oec;b.oecproj"` copia
  varios proyectos (archivos de proyecto, carpetas de proyecto, proyectos divididos o
  archivos comprimidos) en una carpeta, cada uno guardado como su original; sin `--files`
  copia el proyecto abierto con el nombre de archivo del original (un proyecto sin
  archivo se nombra según el proyecto). `--scope` elige lo que contiene la copia: `full`
  (por defecto), `without_reports`, `header` (solo datos de cabecera) o `interactive`
  (datos de cabecera y páginas interactivas); `--name` cambia el nombre de la copia de un
  proyecto y de su archivo (se omite una extensión de proyecto como `.oec` al final). La
  copia de una carpeta de proyecto conserva sus archivos de `models/` y `library/`, una
  copia completa también `history/`. La copia de un archivo comprimido lleva la fecha de
  hoy y conserva el PDF del original; su comentario dice que es una copia (de qué
  alcance, del archivo comprimido de qué día), seguido del comentario del original. No se
  sobrescribe nada. Un enlace (un enlace simbólico, una unión en Windows) en `models/`,
  `library/` o `history/` solo se incluye cuando lleva a un archivo que la copia toma de
  todos modos de estas carpetas: un enlace a una carpeta, fuera de la carpeta de proyecto
  o a nada se omite, y la respuesta lo nombra en `left_out`. Lo mismo vale para un archivo
  comprimido.
- **Archivar y restaurar**: `archive_project --path <archivo>.oecz` admite un `--scope` como una copia (`full`, `without_reports`,
  `header`, `interactive`); el de una parte lo dice y es un proyecto propio. `archive_info --path <archivo>.oecz
  --folder <carpeta>` lista, sin escribir nada, qué archivos sustituiría, eliminaría, añadiría o dejaría como están la
  restauración allí. `restore_archive --path <archivo>.oecz --folder <carpeta>` lo restaura como carpeta de proyecto en una carpeta
  nueva o vacía; sobre un proyecto solo con `--replace`, que primero mueve ese proyecto al lado de la carpeta como
  `<carpeta>.before-restore-<fecha>.bak`. Una carpeta con otros archivos, un repositorio git o un proyecto abierto se rechaza, y un
  agente de IA no sustituye ningún proyecto. La respuesta contiene cada mensaje de la ejecución. En el editor: *Gestión de proyectos › Archivo y versión › Restaurar archivo comprimido…*.
- **Rescatar un proyecto**: `rescue_project` guarda una copia de un proyecto que no se
  puede guardar o abrir porque contiene números que ningún archivo puede contener (NaN,
  infinito, demasiado grande para el campo). `--path <archivo>` indica un archivo de
  proyecto, un archivo comprimido o una carpeta de proyecto que no se puede abrir; sin él
  se copia el proyecto abierto. Sin `--output` enumera los números con su campo y objeto e
  indica cuáles necesitan un valor (`needs_value`). Con `--output <archivo nuevo>` escribe
  la copia: las posiciones dibujadas reciben el valor predeterminado de su campo, un
  precio que falta queda sin definir y todos los demás valores se toman de
  `--values '{"electrical.supply.voltage": 400}'`; sin ellos se niega y nombra los campos,
  nunca inventa un valor. Donde `may_be_unknown` lo permite, `null` dice que nadie conoce
  el valor: la copia conserva entonces un hallazgo que lo nombra hasta que se introduzca.
  Que un límite no se aplica (también `null`) lo dice una persona, en el editor. Los
  cambios del diario de una carpeta de proyecto se incluyen; los que no encajan se nombran. La propiedad de proyecto `Replaced values` de la copia enumera
  lo que se sustituyó o introdujo, quién y cuándo. El original solo se lee. Una
  copia que cambiaría una revisión liberada, una aprobación o una firma queda para una
  persona, en el editor; un valor introducido para las comprobaciones de seguridad se
  registra como cambiado por un programa.
- **Nombres de archivos a partir de un nombre de proyecto**: el nombre de un proyecto
  (`new_project`, `set_project_info`) puede contener cualquier carácter. Un archivo o una
  carpeta nombrados según un proyecto (Guardar como, exportaciones, el almacén, carpetas
  de proyecto nuevas y copias) reciben `_` en lugar de los caracteres que los sistemas de
  archivos rechazan y de `;`, que separa los archivos de una lista (`\ / : * ? " < > | ;`
  y caracteres de control), pierden los puntos y espacios al principio y al final, y un
  nombre que los sistemas de archivos reservan para un dispositivo (`CON`, `NUL`, …)
  recibe un `_` delante. Un punto en un nombre no es una extensión: `Línea 4.2` se guarda
  como `Línea 4.2.oecproj`. Solo `copy_project --name` rechaza un nombre así, con la lista
  de los caracteres.
- **Autor y fecha de un proyecto nuevo**: `new_project` ahora también admite `--creator`
  y `--date`; vacíos, se mantienen los de la plantilla.
- **Fabricantes**: `--parts_database <carpeta o archivo>` nombra una carpeta de artículos o una
  base de datos de artículos JSON cuya [lista de fabricantes](features/parts.md) usan
  `import_project` e `import_eplan_symbols`, por ejemplo `import_project --path plant.epj
  --parts_database D:\parts`. Sin la opción usan la lista del servidor de artículos nombrado
  con `--server` y, si no lo hay, los nombres integrados; si ese servidor no responde, usan los
  nombres integrados y lo indican en `manufacturers_error`. `check_parts` usa la lista de la
  carpeta o del archivo que comprueba, `import` y la exportación a EPLAN la del servidor.
- **Plantillas de proyecto**: `list_project_templates` lista las plantillas incluidas y
  las de la carpeta de plantillas (`--templates <carpeta>`, `OPENECRAFT_TEMPLATES`, si
  no `OpenECraft/data/templates` en la carpeta de datos del usuario, que también usa el
  editor). `new_project --template "Motor starter direct on line" --values
  '{"POWER_KW": 7.5}'` inicia un proyecto con los valores de sus parámetros,
  `template_values` muestra lo que calculan las fórmulas sin iniciar ninguno,
  `save_project_template` guarda el proyecto abierto en la carpeta y
  `delete_project_template` quita una plantilla de ella; una plantilla de la carpeta con
  el nombre de una incluida ocupa su lugar. `new_project --edit` abre una plantilla en
  sí, `get_template`, `set_template_parameter`, `set_template_formula` y `set_page
  --condition` la cambian ([plantillas de proyecto](features/schematic.md#plantillas-de-proyecto)).
- **Especificación de diseño**: `generate_from_specification --specification '{"name":
  "Line 3", "loads": [{"tag": "M1", "description": "Conveyor", "starter":
  "direct_on_line", "power_kw": 2.2}]}'` sustituye el proyecto abierto por el proyecto
  que resulta de la especificación: una portada, una página de alimentación con la red
  y los 24 V CC, las páginas de potencia y de mando de cada motor bajo su propia función
  (`=M1`), dibujadas por las plantillas de arrancadores de motor y dimensionadas según
  su potencia (`direct_on_line`, `star_delta`, `reversing`, hasta 15 kW), y las páginas
  de informes; un solo paso para deshacer. El tipo `kind` de una carga es `motor` (por
  defecto), `outlet` o `lighting` (un circuito de 230 V con su interruptor automático,
  las fases por turno) o `valve` (24 V CC, conmutada por una salida de una tarjeta PLC
  `=PLC-A2`); el guardamotor de cada motor señaliza a una entrada de `=PLC-A1`.
  `--sheet` toma la especificación como CSV: filas `name`, `description`, `company`,
  `date`, después el encabezado `tag;description;kind;starter;power_kw` y una carga por
  fila; `generate_from_specification_file --path line3.xlsx` la lee de un archivo JSON,
  CSV o Excel.
- **Ajustes del usuario**: `project.identity` es el nombre escrito como creador de un
  proyecto nuevo, como autor de una revisión nueva y de los comentarios, marcas y
  aprobaciones, y el nombre que se compara con los aprobadores, mientras no se conozca
  ningún nombre del servidor de proyectos: un nombre que el servidor conoce (el usuario del proyecto compartido abierto, el llamante
  que nombra un servidor detrás de Cloudflare Access, el usuario con la sesión iniciada,
  un nombre de usuario escrito para el servidor) firma primero, luego `project.identity`,
  luego el nombre de la cuenta o el creador del proyecto. Una plantilla abierta para
  editarla no la firma nadie. `project.undo_steps` son los pasos de deshacer que se
  guardan (200 sin valor, de 1 a 10.000, también por proyecto): un límite nuevo se
  aplica en el cambio siguiente y cuando se cambia el ajuste, deshacer y rehacer no
  descartan ningún paso. `project.recent_projects` son las entradas no fijadas de la
  lista de proyectos recientes (12 sin valor, de 0 a 100); mientras un archivo de
  ajustes no se pueda leer, la lista no se acorta. Los valores fuera del rango se
  rechazan al fijarlos (también en `import_settings`); en un archivo de ajustes se
  llevan al rango, con una nota, y un número entero escrito como `50.0` se lee como
  `50`. Son ajustes de los niveles de abajo: `set_setting_level --level user --key
  identity --value "J. Doe"` guarda uno para cada proyecto, y *Ajustes › General* del
  editor escribe el mismo archivo. `project.identity` y `project.recent_projects` son
  ajustes de este equipo: `set_setting` los rechaza para el proyecto y
  `set_project_defaults` los nombra en `skipped` con el motivo. `project.identity` solo
  se lee del archivo de ajustes del usuario: un archivo de la empresa o del puesto de
  trabajo que lo contenga recibe una nota, y `set_setting_level` lo rechaza allí. El
  editor muestra al iniciar las notas de la lectura de los archivos de ajustes.
- **Entorno del usuario**: `project.handle_size` es el tamaño de los tiradores de un
  elemento seleccionado en las vistas planas y de los puntos de paso de la vista 3D
  (7 px sin valor, de 3 a 30), `project.key_point_radius` la distancia a la que el
  puntero se ajusta a un punto clave de la referencia a objetos (10 px, de 2 a 50) y
  `project.key_point_time` el tiempo que su marca sigue después de que el puntero lo deja
  (0 ms, de 0 a 10.000). `project.selection_color`, `project.highlight_color` y
  `project.new_object_color` (escritos `#rrggbb`) pintan lo seleccionado, lo resaltado y
  la vista previa de lo que se coloca en el editor de páginas, el diseño del armario y la
  vista 3D en lugar de los colores del tema; `project.hide_axis_triad` oculta el triedro
  de ejes de la vista 3D y con `project.junctions_as_dots` las herramientas de los símbolos
  de conexión empiezan con el punto. Son ajustes de este equipo, como `project.recent_projects`:
  `set_setting_level --level user --key handle_size --value 12` guarda uno, y *Ajustes ›
  Entorno 2D y 3D* del editor escribe el mismo archivo.
- **Rutas, árbol de categorías y copia de seguridad del usuario**:
  `project.projects_folder`, `project.templates_folder` y `project.libraries_folder` son
  las carpetas en las que empiezan los diálogos del editor: proyectos (abrir, guardar
  como, comparar, subproyectos), plantillas (plantillas de proyecto, de página y de
  estructura, cajetines) y bibliotecas (artículos, macros, símbolos, conjuntos de reglas,
  bibliotecas de propiedades). `project.part_categories` es el árbol de categorías del
  explorador de artículos: grupos principales, fabricantes, proveedores, grupos de
  productos o subgrupos, uno por línea o separados por `;`, que los árboles de artículos
  muestran primero, en este orden. `project.auto_backup` guarda un archivo de proyecto
  como `<file>.bak` antes de que Guardar lo sobrescriba (no las carpetas de proyecto ni
  los proyectos divididos). Son ajustes de este equipo: `set_setting_level --level user
  --key auto_backup --value true` guarda uno, y *Ajustes › Rutas, categorías y copia de
  seguridad* del editor escribe el mismo archivo.
- **Importación de datos 3D del usuario**: `project.import_tessellation` (`coarse`,
  `normal`, `fine`) fija con qué finura se dividen en triángulos las caras curvas de los
  modelos STEP, IGES, Parasolid y SolidCraft; `project.import_unit` (`mm`, `cm`, `m`,
  `in`) es la unidad de los archivos STEP sin unidad de longitud y de los archivos STL y
  OBJ; `project.import_bodies` (`all`, `largest`) conserva todos los cuerpos de un modelo
  o solo el más grande (las partes que no lo tocan se dejan fuera);
  `project.import_up_axis` (`y`, `z`, `x`) nombra el eje que el archivo orienta hacia
  arriba y gira el modelo para que su altura siga Y, como en las vistas 3D; `y`, el
  valor predeterminado, lo deja como está. Se aplican a los modelos 3D de
  artículos y a los modelos STEP de los paquetes de armario (ZIP) leídos después; las
  macros 3D de los archivos EDZ conservan su propia geometría. Son ajustes de este equipo:
  `set_setting_level --level user --key import_up_axis --value z` guarda uno, y *Ajustes ›
  Importación de datos 3D* del editor escribe el mismo archivo.
- **Niveles de ajustes**: un ajuste resulta del valor predeterminado del
  programa, la empresa, el puesto de trabajo, el usuario y el proyecto; prevalece el nivel
  más específico. `list_settings` lista los ajustes con su valor y el nivel del que
  procede (`--level user`), `get_setting --key warn_moved` muestra el valor en cada nivel,
  `set_setting --key warn_moved --value true` establece el valor del proyecto y
  `reset_setting` lo elimina, de modo que vuelve a contar el nivel superior.
  `set_setting_level --level user|workstation|company` escribe un archivo de este equipo:
  `settings/user.json` en la carpeta de datos del usuario, `settings/workstation.json` en su
  carpeta de datos local y, para la empresa, el archivo que indica
  `OPENECRAFT_COMPANY_SETTINGS`; el editor y la línea de comandos los leen al iniciar, el
  proyecto nunca los guarda. Los ajustes son `project.warn_moved` (un aviso
  por línea en lugar de reconectar los dispositivos movidos),
  `project.reopen_last_project`, `project.reopen_last_page` y `project.reopen_dialogs`, que
  hacen que el editor vuelva a abrir al iniciar el proyecto de la última sesión, en la
  última página mostrada con los diálogos abiertos entonces
  (para ellos solo cuentan los niveles de este equipo: aún no hay ningún proyecto
  abierto, y `set_setting` los rechaza), y los ajustes del usuario de arriba; otros del
  cuadro de ajustes seguirán. `project.min_text_height_floor`, `project.min_text_height` y
  `project.text_clearance` son los límites de la comprobación `readability` en mm (de 0 a
  20): la altura más pequeña de las mayúsculas (1 sin valor, por debajo un error), la mínima
  (1,8 sin valor, por debajo un aviso) y el espacio entre los textos de dos elementos (0);
  `check_settings` los muestra. `project.pin_label_side` (`Left` o `Right`),
  `project.pin_label_offset_x` y `project.pin_label_offset_y` (mm, de -50 a 50) mueven las
  designaciones de conexión colocadas automáticamente; las propiedades de página del mismo nombre ganan.
  `upgrade_text_heights` adopta los tamaños de los textos de un proyecto creado antes de que
  fueran alturas de las mayúsculas (`open_project` lo dice). `project.active_representation_types` enumera los tipos de representación que
  usa el proyecto, sus claves separadas por comas (`multi_line,single_line`; vacío: todos):
  un símbolo de otro tipo no se puede colocar con `place_function` ni `move_placement`, y una
  comprobación avisa de los ya dibujados. En el navegador solo cuentan el valor predeterminado del programa y
  el proyecto.
- **Espacios de trabajo**: los espacios de trabajo guardados del editor van a un archivo
  con *Ver › Espacios de trabajo › Exportar espacios de trabajo…* y vuelven en otro
  equipo con *Importar espacios de trabajo…* (un nombre en uso recibe un número). La
  línea de comandos trabaja sobre un archivo así sin proyecto: `list_workspaces --path
  ws.json` los lista con su espacio de trabajo integrado y su descripción,
  `workspace_save --path ws.json --name PLC --builtin panel --description "PLC work"`
  guarda un espacio de trabajo con la disposición de uno integrado (también sobre uno
  del archivo, cuya descripción se conserva), `copy_workspace`, `delete_workspace`,
  `import_workspaces --workspaces other.json --conflict refuse|rename` y `export_workspaces
  --output out.json --names "PLC, Review"` los copian, quitan, combinan y eligen, y
  `workspace_open --path ws.json --name PLC` entrega uno al editor de este equipo, que lo
  abre en su próximo inicio y lo conserva como espacio de trabajo guardado. En el
  editor, `workspace_open` y `workspace_save` también son comandos de la línea de
  comandos de la barra de estado.
- **Números de elemento**: cada elemento de biblioteca suministrado tiene un número según
  el esquema de numeración de su tipo (disciplina, zona, categoría, grupo, puntos de conexión,
  definición, símbolo y variante en un símbolo, `1.10.20.10.2.0.1.A` para el contacto
  NA). `list_numbering_schemes` lista los esquemas con sus segmentos, `library_items
  --kind symbol --prefix 1.10` los elementos suministrados de un tipo con sus números, en
  orden de número; un símbolo nombra también su conjunto de símbolos (`set`), ya que sus
  copias en los otros conjuntos comparten su número. Ambos funcionan sin proyecto.
  `list_macros` da el número de cada macro de un archivo de biblioteca de macros (los
  niveles de su categoría y luego su nombre).
  `set_macro_number --macros macros.json --name Motor --number 1.10.20`
  da a una macro un número propio en lugar de ese, salvo que otra macro del archivo lo
  tenga; un `--number` vacío lo retira.
  `move_macro_tree_entry --macros macros.json --entry Motors.Motor --before Motors.Fan`
  mueve una macro o una categoría entre las entradas de su categoría en el árbol de macros (`--after`,
  `--reset`: de nuevo por nombre); el orden se guarda en el archivo y ningún número cambia.
  Los números de los elementos suministrados
  se derivan. Un símbolo o una definición de función del proyecto guarda un número propio:
  `set_item_number --kind symbol --key user:relay --number 1.10.10.10.2.10.1.A` lo asigna
  (un `--number` vacío lo retira), `list_item_numbers` los lista. Se rechaza un número que
  no se ajusta al esquema de su tipo, que tiene otro elemento del tipo (o, para una
  definición de función, uno suministrado) o cuyo segmento de puntos de conexión difiere
  de los puntos de conexión del elemento, y la comprobación `item_numbers` informa de un
  número así escrito a mano en los archivos. Un proyecto puede tener un esquema propio para
  los números de sus símbolos o definiciones de función, igual que una de sus normas:
  `set_numbering_scheme --kind symbol --segments '[{"key":"plant","name":"Plant"},{"key":"points"},{"key":"symbol"}]'`
  lo define y nombra los elementos cuyo número ya no encaja (`misfits`), `--remove` vuelve
  al suministrado.
  `move_symbol_tree_entry --number 1.40 --before 1.10` coloca un símbolo suministrado o un grupo del árbol de símbolos
  del centro de inserción en otro lugar de su grupo (`--after`; `--reset` vuelve a ordenar el grupo por número);
  ningún número cambia.
- **Normas**: un proyecto lista sus normas en un orden, y los marcos, los cajetines, los
  formularios, esquemas y definiciones de informe, las macros 3D, las plantillas de página, la tabla de estilos de trazado, las tablas de
  sustitución globales, los esquemas de marcado, los esquemas de importación, los perfiles de exportación y los esquemas de numeración se buscan por su clave en la
  primera norma que los tiene, hasta General. Los artículos, las propiedades, las definiciones
  de función y otros siete tipos siguen siendo solo de General, porque pertenecen a la
  instalación y no a una forma de dibujarla (`general_only` de `list_standards`); los demás
  seguirán. `set_standards --order "acme, nfpa"` establece la lista (`--kind plot_frame`
  una lista propia de un tipo, `--order general` solo General para él), `list_standards` la
  muestra con los elementos fijados y cuántos elementos tiene cada norma, `copy_library_item
  --kind plot_frame --key "Client A3" --standard acme` copia un elemento en una norma (la
  clave es su nombre, `project` para la tabla de estilos de trazado, el nombre del informe
  para su formulario, `device_list/Compact` para un esquema de informe) y `remove_library_item`
  lo quita, `pin_library_item` mantiene un elemento con una norma de su lista sea lo que sea
  lo que esté delante y `resolve_library_item` dice de dónde viene una clave. Los comandos que
  cambian las normas responden con `changed`: los marcos, cajetines, formularios, esquemas y
  definiciones de informe, las tablas de sustitución de los formatos y el esquema de marcado elegido que difieren, con sus páginas, cuáles de ellas están liberadas (también cambian) y sus
  bloques de informe. Un cambio que dejaría una página sin su marco, su cajetín, su esquema de informe o su
  definición de informe, un formato sin su tabla de sustitución o el marcado sin el esquema de marcado elegido se rechaza. Un elemento que una norma oculta no se edita en el proyecto: el cambio se rechaza. La comprobación
  `standards` lista los marcos, cajetines, formularios, esquemas y definiciones de informe
  de las páginas, las tablas de sustitución de los formatos y el esquema de marcado elegido tomados de una norma más abajo en la lista que
  la primera que tiene su tipo. Los nombres de normas son nombres de carpeta: letras,
  dígitos, `_`, `-` y `.`, en minúsculas (`ACME` pasa a ser `acme`, también en un archivo);
  un elemento solo se copia en una norma de la lista de su tipo. Un proyecto sin lista
  solo tiene General; uno cuyas normas contienen elementos se escribe en el formato de
  archivo 9, que las versiones anteriores rechazan.
- Una **carpeta de proyecto** `Name.oecproj` guarda el proyecto como archivos legibles: el
  archivo `Name.oecproj` (nombre, formato de archivo, ID del proyecto, normas),
  `project.json` y las carpetas `pages`, `data`, `documents`, `models` y `library` (un archivo por artículo, símbolo, cajetín, marco, esquema de informe, macro, disposición de propiedades, definición de función, definición de propiedad, tabla de sustitución global, plantilla de página, capa, formulario de informe, conjunto de reglas, esquema de marcado y definición de informe, y uno para la tabla de estilos de trazado y otro para el diccionario, en `library/general/<kind>/`; un artículo en la carpeta de su prefijo de fabricante, con el nombre de su número de artículo, `library/general/part/SIE/3RT2015-1BB41.json`; los elementos de otra norma del proyecto, cada uno con su propio ID, en `library/<norma>/<kind>/` (el archivo `.oecproj` nombra las normas; la carpeta de una norma que no nombra se conserva, se notifica y no se lee, y `apply_library_files` la toma)). Indique un
  archivo `.oecproj` como `--project` o `path`: cada comando que cambia el proyecto escribe
  de inmediato los archivos modificados, así que no hay nada que guardar.
  `convert_project --format oecproj` escribe una, `--format oecz` la empaqueta con sus
  archivos `library`, `--format oec` la exporta. Un `new_project` con una ruta sin
  extensión crea una carpeta de proyecto. `save_project --path` con un `.oecproj` nuevo escribe un proyecto propio con un nuevo ID de proyecto. Una carpeta copiada a mano conserva el ID de su original: mientras el original siga donde este ordenador lo abrió por última vez, `open_project` y un comando ejecutado con `--project` nombran el original en `copy_of` con una nota (`copy_note`); `new_project_id` da a la carpeta un ID de proyecto propio, `new_project_id --keep` conserva el ID y termina la nota. Una carpeta movida continúa como el mismo proyecto, y una carpeta dentro de un árbol de trabajo de git nunca se señala, porque allí una copia no se distingue de un clon; la carpeta que este ordenador abrió primero cuenta como el original. Un servidor MCP limitado a una carpeta (`OPENECRAFT_MCP_ROOT`) no nombra un original fuera de ella. Un guardado escribe un `.gitattributes` y un `.gitignore` en la carpeta si no existen: el `.gitignore` deja fuera `/journal/`, `/branches/`, `/.cache/`, `/.session/`, `/.save/`, `.lock`, `*.tmp`, `/output/` y `/backup.oecz` (`history/` se versiona), y el controlador de fusión se aplica a `project.json`, `pages/`, `data/` y a los archivos de artículos, al diccionario y a los archivos de orden de los tipos en `library/`; el primer guardado de una carpeta de una versión anterior añade a su `.gitattributes` las líneas de los archivos de artículos, del diccionario y de los archivos de orden (`library/*/part/**/*.json merge=openecraft`, `library/*/dictionary/*.json merge=openecraft`, `library/*/*.order.json merge=openecraft`) y conserva sus demás líneas. Un `.gitignore` que ya esté en la carpeta recibe las de `/journal/`, `/branches/` y `/backup.oecz` que le falten y conserva sus demás líneas; `.cache/` contiene un `.gitignore` propio que deja fuera todo lo que hay en ella. Un cambio que añade, cambia, renombra o elimina un elemento de biblioteca añade una línea de revisión a `history/<client>/<date>-<copy>-<session>.jsonl` (se versiona): el ID, la clave y el nuevo hash del elemento, el hash que sustituyó (`prev`; al eliminar, el nuevo hash es `null`), la hora (UTC), el autor (el ajuste `project.identity`, si no el nombre de inicio de sesión; `--author` para una llamada), la interfaz y el comando. `<copy>` es un nombre aleatorio de la copia de trabajo, guardado en el registro de este ordenador por proyecto y carpeta con el número de su última línea; el editor escribe un segmento por sesión, la línea de comandos y MCP uno por copia de trabajo, día y rama de git (`cli-<branch>`, leída en cada escritura, de modo que un servidor que sigue abierto sigue un `git switch`), de modo que las fusiones de `history/` nunca tienen conflictos. Los archivos de los elementos quedan como están. Una carpeta nueva de `save_project --path` y de `convert_project` empieza sin historial. `library_history` muestra cada elemento de biblioteca con su hash, su fecha de cambio (la hora de su última revisión con su hash actual) y su número de revisiones, o con `--kind` y `--key` las revisiones de un elemento, en el orden de su cadena (los hashes anteriores, luego el número dentro de una copia de trabajo, la hora solo entre revisiones no enlazadas de dos copias de trabajo); un elemento cuyo hash no es el de ninguna de sus revisiones se indica como cambiado fuera del historial (por una versión anterior, el controlador de fusión o a mano) hasta que su próximo cambio lo vuelve a enlazar, y `check` de una carpeta de proyecto avisa de tales elementos y de las líneas de `history/` que no se pudieron leer o proceden de una versión más reciente, que se omiten. `sync_library --source <carpeta>` sincroniza los elementos de biblioteca desde otra carpeta de proyecto o una carpeta que contenga `library/`: un elemento emparejado por ID, si no por tipo y clave, se toma cuando es más reciente en el origen (el hash del proyecto está en la cadena de revisiones del origen) o nuevo; uno que el proyecto cambió después (`older_in_source`), eliminó (`removed_in_project`) o que cambió en ambos lados (`both_changed`, `no_history` sin revisiones: las fechas de los archivos) se conserva y se lista con ambas fechas, y uno que el origen eliminó (`removed_in_source`) se conserva. `--take <kind>:<key>,…` los toma (o elimina) a pesar de su caso, `--dry_run` no cambia nada. Un elemento fijado con `pin_library_revision` se lista como `pinned` y nunca se sustituye ni se elimina, y un `--take` de él se rechaza. El guardado de una toma escribe las revisiones del elemento del origen que faltan en el historial del proyecto y luego una revisión del comando `sync_library`; un elemento emparejado por clave conserva el ID del proyecto. El punto de conexión MCP del editor también ofrece `library_history` y `sync_library` para una carpeta de proyecto. Las importaciones por nombre siguen la misma regla en una carpeta de proyecto: `parts_company_forms` e `import_property_library` omiten un cajetín, un esquema de informe, una definición de informe, un marco, una definición de propiedad o de función, un esquema de propiedades o una tabla de reemplazo cuyo contenido es una revisión anterior del elemento del proyecto y lo listan en `older`; las importaciones de bibliotecas de formularios y de propiedades del editor hacen lo mismo. `apply_library_files` lee cada archivo de biblioteca de la carpeta del proyecto y aplica los que otro programa cambió, añadió o eliminó desde que el proyecto los leyó (un editor de texto, una copia, un `git checkout`) como un solo paso de deshacer `library_files`: la respuesta lista los elementos en `applied` (`<kind>:<key>`) y en `invalid` un mensaje por cada archivo que no es un elemento de biblioteca de su carpeta o que el proyecto no puede leer, y que queda en la carpeta tal cual. El editor mira cada 2 segundos y tiene el comando *Comprobar archivos de biblioteca*; el punto de conexión MCP del editor también ofrece `apply_library_files`. Los archivos de un cambio,
  y los de un guardado sobre una carpeta existente, ocupan su lugar en un solo paso: tras un
  fallo o un corte de corriente la carpeta está como antes, o el siguiente acceso termina el
  paso. Solo una carpeta nueva recibe sus archivos uno tras otro, el archivo `.oecproj` al final.
- **Integridad y copias de seguridad de una carpeta de proyecto:** cada escritura anota los
  hashes de los archivos en `journal/folded.json` (fuera de git, como `journal/history.lock`, que se mantiene mientras se escribe una línea de revisión; un bloqueo de más de 30 s lo dejó un programa que se detuvo y se toma, lo que la respuesta indica en su `warning`). `open_project` comprueba
  los archivos que difieren de ellos: un archivo que git fusionó como texto con las dos
  versiones, o uno que no es JSON válido, se nombra y el proyecto no se abre. Lo mismo
  ocurre con un elemento que una fusión con una rama de una versión anterior dejó en dos
  lugares con contenido distinto: un esquema de marcado en `project.json`, un conjunto de
  reglas en `data/electrical.json` o un formulario de informe o una definición de informe en `data/forms.json`, junto
  a su archivo en `library/general/<kind>/`. El mensaje nombra ambos archivos; elimine la
  copia del registro o hágala igual al archivo y haga un commit. Un proyecto tampoco
  se abre ni se guarda cuando uno de sus archivos (el archivo `.oecproj`, `project.json`,
  un archivo de `pages`, `data` o `library`) o una de estas carpetas es un enlace (un
  enlace simbólico, una unión en Windows) que lleva fuera de la carpeta del proyecto: lo
  que hay allí entraría en los archivos comprimidos, las copias y las exportaciones. El
  mensaje nombra el enlace; ponga en su lugar el archivo o la carpeta. Para tener un
  proyecto en otra unidad, mueva allí toda su carpeta y cree un enlace a ella. Un enlace a
  un archivo de la carpeta del proyecto se sigue. Lo mismo vale para un proyecto dividido
  (`.oecp`) y para el origen de `sync_library`. Si hay
  archivos cambiados desde que esta aplicación escribió la carpeta por última vez (una
  fusión, un pull), la respuesta de `open_project`, de `save_project` que los ha leído y de
  un comando ejecutado con `--project` los enumera (`changed_files`) y contiene la
  comprobación de datos de `check_project_data` (`data_check`: ID, referencias, opciones,
  subproyectos, sin las demás comprobaciones; no se escribe nada); se enumeran en cada
  apertura hasta que la carpeta se vuelve a escribir. `--repair` renumera los ID usados dos
  veces. Antes del primer cambio de un día la carpeta recibe una copia de seguridad de sus
  archivos de proyecto, `backup.oecz`, sustituida en el primer cambio de un día posterior;
  la copia hecha cuando otra versión (una actualización o una vuelta atrás) o la primera
  versión con copias cambia el proyecto se guarda siete días. Una carpeta de más de 1 GB no
  recibe copia. Se abre como cualquier archivo comprimido (`open_project`). Las versiones publicadas (compiladas con un ID de compilación, `OPENECRAFT_BUILD_ID`) guardan también el proyecto leído en `.cache/` (un archivo por usuario) al abrir una carpeta para editarla y al escribirla entera (`save_project` de la línea de comandos, una conversión en el sitio), para que la siguiente apertura de una carpeta sin cambios desde entonces sea más rápida. El editor lo guarda junto a su ventana, de modo que ni la apertura ni un cambio lo esperan: tras los cambios escritos en la carpeta como mucho una vez por minuto y al cerrarse, siempre el proyecto tal como lo contienen los archivos, nunca un cambio aún no escrito; también lee una carpeta junto a su ventana. La primera apertura tras un git checkout o pull, o tras cambios que el editor no guardó, solo lee los archivos cambiados desde entonces (todos los archivos salvo las páginas cuando cambió uno de los demás) y los guarda de nuevo. La apertura de un formato anterior y una herramienta que solo lee una carpeta (la gestión de proyectos, `show_file`, `find_device`, un proyecto leído de una carpeta para una comparación, una plantilla de proyecto o un subproyecto, una conversión a otro archivo) no guardan nada; una exportación trabaja sobre el proyecto abierto, cuya apertura guarda uno. Los archivos de caché de otros usuarios que no se han escrito en 30 días se eliminan. Esa carpeta se puede borrar en cualquier momento y nunca entra en un archivo comprimido ni en una copia de seguridad.
- **Reparar una carpeta de proyecto:** `repair_project --path plant` muestra cómo reparar una
  carpeta que no se abre: cada archivo dañado, ausente o con los dos lados de un conflicto de
  fusión de git se toma de `backup.oecz`, y se vuelven a hacer los cambios posteriores a la
  copia de seguridad que contiene `history/` (`source`: `backup`, `history` o `lost`).
  `as_saved` indica si el archivo reparado es el último que escribió OpenECraft (`false`:
  faltan cambios posteriores; `null`: no se sabe), `half_merged` que el archivo tenía los
  dos lados de una fusión, de los que el reparado solo tiene el de esta carpeta (la copia tiene ambos), y `notes` nombra lo que no se pudo
  recuperar. `--apply` copia los archivos dañados junto a la carpeta
  (`<folder>.damaged-<date>.bak`) y escribe los reparados; los demás archivos se quedan como
  están, también si son más recientes que la copia. Solo el dibujo de una página perdida pasa a
  las copias, y el índice ya no nombra esa página. Sin copia de seguridad, con una dañada o
  con la de otro proyecto, el comando se niega.
- **Historial de una carpeta de proyecto:** `project_history` lista las operaciones
  guardadas en `history/` en el orden en que se hicieron, cada cambio con su hora (UTC),
  cliente, sesión, interfaz, autor, comando y operaciones (una operación pequeña entera,
  un objeto creado, eliminado o reemplazado por su tipo y los ID que toca). El autor es
  el ajuste `project.identity` del editor, si no el nombre de inicio de sesión, o
  `--author` de una ejecución; los cambios anteriores a la versión que lo guarda no lo
  tienen. `--object <id>`, `--client`, `--session`, `--author`, `--front_end`, `--command`, `--since` y `--until` (UTC,
  `2026-12-03` o `2026-12-03T14:05`, incluido el final) lo filtran; `--limit` da los
  cambios coincidentes más recientes (200, `0` para todos), `matched` cuántos
  coincidieron. `broken` nombra los segmentos que faltan, se cambiaron después de que
  otro los siguiera o no se pueden leer, y `check` avisa de ellos. El punto de acceso MCP
  del editor también lo ofrece. Un archivo comprimido (`archive_project`) contiene
  `history/`; `--no_history` lo omite, por ejemplo para un cliente. Los enlaces omitidos se nombran en `left_out`, como en una copia. `clean_history --before
  2026-12-03` lista las operaciones de los días anteriores a ese, y `--dry_run false` las
  elimina: ya no se pueden consultar ni deshacer, `check` sigue aceptando el historial, y
  `project_history` indica el día en `cleaned_before`. Las revisiones de los elementos de
  biblioteca permanecen. Un historial del que `check` avisa no se limpia.
- **Objetos eliminados de una carpeta de proyecto:** `list_deletions` lista los objetos que una
  revisión o un punto de control (`--revision B1`, si no la última revisión liberada) o una
  copia anterior del proyecto (`--other @file`) tiene y el proyecto ya no: cada uno con su ID,
  nombre y página, y con la hora (UTC), el autor, el cliente, la sesión, la interfaz y el
  comando de su eliminación según `history/`. `incomplete` es `true` cuando una parte del historial está dañada o no
  se puede leer: entonces puede faltar una eliminación posterior y las nombradas son inciertas. La hora, el autor y los demás datos son `null` cuando el historial no los nombra: la
  línea se limpió, el objeto desapareció sin una eliminación propia, por ejemplo al desactivar
  una opción de modelo, o un paso posterior reemplazó el proyecto o todos los objetos del tipo.
  También son `null` en una regleta, un conector o una tarjeta PLC que se quitó mientras su
  dispositivo permanece. Una página eliminada representa todo lo que contenía: sus elementos no
  se listan. `pages_only` es `true` en una revisión que solo guarda sus páginas (un borrador, una
  en revisión o una liberada por una versión antigua): los dispositivos, cables, mazos y envolventes
  eliminados no se listan entonces. Los artículos, los potenciales y las clases de conexión no tienen ID y
  se omiten. El punto de acceso MCP del editor también lo ofrece.
- **Mantenimiento del proyecto:** `compress_project` lista lo que el proyecto ya no usa:
  artículos que nada nombra, identificadores de estructura y códigos de página que
  nada usa, entradas del diccionario de textos que ya no existen, disposiciones de
  propiedades que nada usa y valores de propiedades que ninguna definición explica (también los de una versión más reciente y de propiedades eliminadas);
  `--dry_run false` los elimina en un solo paso de deshacer, y `--parts`, `--structure`,
  `--translations`, `--schemes` y `--unknown false` dejan fuera un tipo. `--planning true` toma también los datos de
  planificación terminados: los dispositivos planificados refinados en un dispositivo que tiene sus valores, y los contenedores
  y segmentos en los que no hay nada más; los dispositivos se quedan, la potencia y la tensión planificadas también se van.
  `--within =A1+CAB1` (o `=A*`) lo limita a lo que está dentro de esa estructura: identificadores, datos de planificación y
  valores de propiedades de páginas, símbolos, dispositivos y cables. Los artículos, traducciones, disposiciones de
  propiedades y códigos de página no tienen lugar en la estructura y entonces se quedan. Lo que muestran las
  páginas de una revisión se queda y se lista (`kept_for_revisions`).
  `remove_resolved_state` elimina los mensajes de comprobación aceptados a los que ya no
  corresponde ningún hallazgo de las comprobaciones integradas (los de comprobaciones
  desactivadas o de plugins se quedan).
  `remove_unused_library_items` lista los elementos de biblioteca del proyecto a los que nada
  en él hace referencia: símbolos, cajetines, marcos, esquemas de informe, definiciones de
  funciones y de propiedades, tablas de sustitución, capas, conjuntos de reglas, tipos de
  página, definiciones de segmento y esquemas de rotulación, de comprobación y de revisión;
  `--dry_run false` los elimina en un solo paso de deshacer, y `--kinds layer,symbol` lo
  limita a estos tipos. Cualquier texto del proyecto que menciona un elemento lo conserva, y
  también una revisión (`kept_for_revisions`). Los elementos que se usan a mano, como las
  plantillas de página, las macros 3D y los scripts, se quedan y se nombran (`not_judged`).
  `collect_referenced_files` lista los archivos que enlaces de textos, propiedades y
  artículos nombran por una ruta, con su tamaño; `--dry_run false` incorpora los de la carpeta del proyecto al proyecto,
  para que los archivos comprimidos, las copias de seguridad y las copias los contengan, y cambia los enlaces a
  `document:<name>` en un solo paso de deshacer. Un archivo fuera de la carpeta del proyecto, en otro ordenador o de más
  de 20 MB solo se incorpora si `--files "<path>;<path>"` lo nombra. Los originales se quedan. `list_referenced_files`
  lista lo que contiene el proyecto, `export_collected_file --name manual.pdf --path out.pdf` vuelve a escribir un
  archivo, y `remove_collected_file` elimina uno que ya ningún enlace nombra.
  `reorganize_project` guarda una copia de la carpeta
  de proyecto a su lado (`<folder>.reorganized-<date>.bak`), reescribe cada archivo con la
  organización y el formato actuales, elimina los archivos de páginas y registros que el
  proyecto ya no tiene y ejecuta la comprobación de datos de `check_project_data`. Rechaza una carpeta cuyo diario de operaciones
  todavía contiene cambios: abra primero el proyecto y guárdelo. En el
  editor: Datos de proyecto › Mantenimiento del proyecto.
- Un **proyecto dividido** guarda el proyecto en muchos archivos pequeños para el control
  de versiones (git): el índice `<name>.oecp` y, junto a él, una carpeta `pages` (un
  archivo por página, y un segundo, `<id>.graphics.json`, para las líneas, formas, cotas e
  imágenes y el documento de una página de documento, en cuanto la página los tenga), `data` (un archivo para hasta 16 dispositivos, uno por artículo … y por área de
  los datos de todo el proyecto; los archivos de una clase, salvo los artículos, se reparten en 16 carpetas, para
  que ninguna crezca demasiado; los cables y los mazos en archivos por rangos de 16 ID,
  `data/cables/0.16-31.json`, que contienen pocos cables mientras cada clase toma sus ID de un solo contador, y uno de más de 64 KB en un archivo propio; un artículo en la carpeta de su prefijo de fabricante, con el nombre de su número de artículo, `data/parts/SIE/3RT2015-1BB41.json`: el archivo contiene el número exacto, el nombre es ASCII: todo carácter que no sea una letra, una cifra o uno de algunos signos se escribe, byte a byte, como `%` y dos dígitos hexadecimales, y un número con minúsculas recibe un hash corto en su nombre, de modo que dos números que solo difieren en mayúsculas y minúsculas tienen dos archivos) y `files` (los documentos e imágenes incrustados como
  archivos normales). Contiene el mismo proyecto que el archivo `.oec`:
  `convert_project --path plant.oec --format oecp` escribe `plant/plant.oecp` (un proyecto o archivo que ya exista allí solo se sobrescribe si `--output` lo indica),
  `--format oec` o `--format oecz` lo convierten de vuelta, y `--project
  plant/plant.oecp` trabaja con él como con un archivo de proyecto: un cambio reescribe
  solo los archivos a los que afecta. Cada archivo es JSON con una propiedad por línea (un
  punto queda en una línea) y depende solo del contenido del proyecto, de modo que guardar un proyecto sin cambios no modifica nada. El primer
  guardado o confirmación tras abrir una carpeta de proyecto o un proyecto dividido de
  una versión anterior vuelve a escribir cada archivo en esta forma, y las versiones
  anteriores no pueden abrir el resultado: actualice todas las copias a la vez, por
  ejemplo en un solo commit en la rama principal. Un
  proyecto dividido necesita una carpeta propia; los demás archivos que haya en ella (un
  README, `.gitattributes`) no se tocan. Una carpeta que no tiene índice pero ya contiene
  archivos JSON en `pages`, `data` o `files` se rechaza: son de otro y se sustituirían o
  eliminarían.
- Guardar un proyecto dividido grande cuesta lo que ha cambiado, no lo que contiene el
  proyecto: solo se escriben las páginas y los datos que difieren del último guardado (un
  proyecto de 500 páginas y 20 000 dispositivos guarda una página modificada en mucho
  menos de un segundo). Un guardado es un solo paso: los archivos modificados se escriben
  junto a los antiguos, un diario (`.oecp-save`) los nombra, y solo entonces ocupan su
  sitio; tras un fallo el proyecto está como antes del guardado, o el siguiente acceso lo
  termina.
- **Git** necesita dos cosas para un proyecto dividido. El `.gitattributes` que el guardado
  escribe en la carpeta (salvo que ya exista uno) impide que git convierta los finales de
  línea, lo que cambiaría todos los archivos y dañaría los incrustados; un `.gitignore`
  escrito con él deja fuera el diario y los archivos temporales de un guardado en curso. Y el controlador de fusión fusiona
  los archivos JSON registro a registro, de modo que los cambios en símbolos distintos de
  una página, en campos distintos de uno o en cables distintos de un archivo no entran en conflicto; configúrelo una vez por
  clon:

  ```bash
  git config merge.openecraft.name "OpenECraft split project"
  git config merge.openecraft.driver "openecraft-cli merge_project_file --base %O --ours %A --theirs %B --name %P"
  ```

  `openecraft-cli setup_git` (en la carpeta del proyecto, o `--path <folder>`) configura ambos, y `core.longpaths`, por usted.
  También registra un hook de git, `post-merge`, que lista después de cada fusión lo que ambos lados tocaron
  (`check_merged`, véase más abajo). Un hook `post-merge` ya presente se conserva, y si `core.hooksPath` indica una
  carpeta fuera de `.git`, allí no se escribe nada: `hook` en la respuesta tiene entonces la línea que añadir a ese hook.

  **Pull requests en GitHub:** `openecraft-cli setup_git --workflow` en la carpeta del proyecto escribe también
  `.github/workflows/openecraft.yml` en el repositorio; confirme ese archivo. En cada pull request, el flujo de
  trabajo comprueba los archivos fusionados (`check_files`: un archivo dañado o fusionado a medias lo hace fallar)
  y el proyecto (`check --fail_on error`), y dibuja las páginas que se ven distintas. El resumen de la ejecución y
  un comentario en la pull request enumeran esas páginas y enlazan a sus imágenes, una página para el navegador que se
  conserva con la ejecución mientras existan sus artefactos. El comentario nombra el commit que muestra: una
  ejecución que falla antes de dibujar las páginas (un archivo dañado) deja el comentario de la anterior. Una pull request de un fork o de Dependabot, cuyo
  token solo lee, recibe el resumen sin el comentario. GitHub no inicia ninguna ejecución mientras la pull request
  esté en conflicto con su base. El flujo de trabajo descarga la versión de OpenECraft que lo escribió (`VERSION`
  en el archivo; auméntela cuando edite el proyecto con una más reciente, e indique una que exista si el archivo lo
  escribió un programa compilado desde el código fuente). Comprueba un solo proyecto (`PROJECT`): para un segundo en el
  repositorio, copie el archivo con otro nombre de archivo y otro `name`. Un flujo de trabajo ya existente nunca se
  reemplaza.
  Las páginas vienen de `openecraft-cli --project P.oecproj changed_pages --since origin/main`, que compara cada
  página tal como se dibuja, de modo que también cuenta un dispositivo o un cajetín modificado, y el
  archivo incrustado en una página de documento. Una página que no se puede dibujar aparece con el motivo en lugar de
  su imagen;
  `--output <folder>` escribe `pages.html` con las imágenes y `changes.md` con la lista.

  Donde ambos lados han cambiado el mismo valor, el archivo conserva el valor de la rama
  actual, el comando nombra los lugares y git marca el archivo como en conflicto: abra el
  proyecto, ponga lo que sea correcto y haga `git add` del archivo. Las primeras líneas
  dibujadas en una misma página en dos ramas son un conflicto así: cada una añade el
  `<id>.graphics.json` de la página. Sin el controlador, git
  fusiona los archivos como texto, línea a línea: los cambios en líneas separadas se
  fusionan sin aviso, también cuando juntos son incorrectos (dos objetos con el mismo
  identificador), y los cambios en la misma línea o en líneas vecinas dejan ambas
  versiones en el archivo; un archivo así se
  nombra al abrir el proyecto: tome una versión (`git checkout --ours` o `--theirs`) y
  configure el controlador.
  Dos copias de trabajo de una carpeta de proyecto o de un proyecto dividido que tomaron
  el mismo número de cliente antes de que una de ellas hiciera push colisionan: el
  controlador falla en su archivo de cliente (`data/clients/<n>.json`), nombra los dos
  equipos y `resolve_client_clash`, que ejecuta una copia de una de las dos ramas; un archivo de cliente que git fusionó como texto (sin el
  controlador) se indica con el mismo consejo al abrir el proyecto. Ejecútelo antes de la
  fusión, después de `git fetch` (antes `git merge --abort` si ya empezó; se niega
  mientras haya una fusión, un rebase, un cherry-pick, una fusión squash o un revert en
  curso o archivos sin fusionar):
  `openecraft-cli --project P.oecproj resolve_client_clash --theirs origin/main`
  (predeterminado: la rama upstream) da a esta copia un número de cliente nuevo y renumera
  sus objetos y propiedades personalizadas no enviados, con todas las referencias a ellos,
  también los identificadores de página de las exportaciones de conectores y los objetos
  de los mensajes de comprobación aceptados; los textos y los valores de propiedades
  quedan como están, y el resultado lista los identificadores que cambiaron. Confirme los
  archivos modificados y fusione de nuevo con una fusión, no con un rebase
  (`git pull --no-rebase`): un rebase vuelve a aplicar los commits de antes de la
  renumeración. Enviado significa lo que tiene la base de la fusión con la revisión
  indicada: los objetos enviados solo a otra rama también se renumeran, así que resuelva
  contra la rama que comparte la copia antes de que otros trabajen sobre ella. Un
  subproyecto extraído con identificadores por renumerar debe insertarse primero. El
  número abandonado se anota en el ordenador: un editor o una sesión MCP que aún tenga
  abierta la carpeta de proyecto deja de guardar en su próximo guardado, y los cambios
  hechos allí después de resolver se pierden: ciérrelo antes de resolver o vuelva a abrir allí el proyecto. Los proyectos
  divididos comparten una misma clave en ese registro, así que sus sesiones abiertas no se
  detienen: ciérrelas antes. Límites: todos los programas del ordenador deben ser de esta
  versión (uno más antiguo escribe el registro sin los números abandonados); el comando
  debe ejecutarse con el registro con el que se editó la copia (no desde WSL ni desde otra
  cuenta para un editor en Windows), si no nombra los dos equipos en lugar de resolver;
  los demás clones del proyecto en este ordenador toman un número propio la próxima vez
  que se abren (un número por sesión abierta llegará en una solicitud de cambios
  posterior de 3.28).
- **Comprobación antes de una fusión**: `openecraft-cli merge_check --path plant --theirs origin/main` (también por MCP;
  predeterminado: la rama upstream) lista lo que los archivos de la carpeta, o la revisión de `--ours`, y la otra
  revisión tocaron ambos desde su base de fusión: propiedades y objetos editados en ambos lados, objetos que un lado
  eliminó y el otro cambió, colisiones de números de cliente y formatos de archivo distintos, y las designaciones,
  números de hilo y números de página que la fusión pone en objetos distintos, lo que el controlador de fusión no ve.
  Cada resultado tiene su archivo, su lugar, el nombre del objeto y un texto; `conflict` dice que el controlador de
  fusión falla ahí. Una designación cuenta como dada automáticamente cuando el historial de la carpeta de proyecto
  (`history/`) lo dice desde la base de fusión, si no como escrita. El comando solo lee: la carpeta, el índice de git y
  las ramas quedan como están. Mientras haya una fusión en curso en la carpeta, o tras un guardado interrumpido del
  proyecto, necesita `--ours`. Un archivo que no se puede leer en un lado aparece como `refused`, y entonces no se
  comparan números (`numbers_compared`).
- **Comprobación después de una fusión**: `openecraft-cli check_merged` (`--path`: una carpeta de proyecto o una carpeta
  con varias; también por MCP) lista lo mismo como texto para la fusión que es el último commit, entre sus padres, o
  para una fusión squash aún sin confirmar; no muestra nada si el último commit no es una fusión. El hook de `setup_git`
  lo ejecuta, también después de un avance rápido (`git pull`) a una fusión hecha en otro lugar, y el editor lo ejecuta
  al abrir una carpeta de proyecto o un proyecto dividido y muestra la lista como mensaje en la barra de estado hasta el
  siguiente commit (necesita `openecraft-cli` a su lado, como lo colocan los instaladores). git no ejecuta ningún hook
  para el commit que termina una fusión con conflictos, ni después de un rebase: ejecute usted mismo el comando tras la
  primera, o abra el proyecto. Para el editor git no descarga nada: en un clon parcial indica que el proyecto no se pudo
  comprobar cuando faltan objetos, y el comando los descarga.
  Cuando ambos lados de un commit de fusión dieron automáticamente una designación o un número de hilo, la última línea
  nombra `merge_renumber` (más abajo).
- **Volver a dar los valores automáticos tras una fusión**: `openecraft-cli merge_renumber --project plant/plant.oecproj`
  (también por MCP) encuentra las designaciones y los números de hilo que ambos lados de la última fusión de git dieron a
  objetos distintos, y da a los del lado entrante que se dieron automáticamente el siguiente valor libre: `-K5` de ambas
  ramas pasa a ser `-K5` y `-K6`. `--dry_run true` lista primero los valores nuevos; el cambio es un solo paso de
  deshacer. `changed` contiene los valores nuevos, `left` lo que se queda, con el motivo (`reason`): valores escritos en
  el lado entrante, números de página (nada indica si uno se dio automáticamente) y lo que está liberado o protegido.
  `--merge` nombra otro commit de fusión que el último de la rama que cambió el proyecto. Lo que nombra un objeto así por
  su texto va con él donde lo escribió el lado entrante: los símbolos de un cable, el origen y el destino de un cable, el
  propietario y el accionamiento de un dispositivo. Tras fusiones en ambos sentidos, `note` indica que los lados tienen
  varias bases de fusión y cuál se usó. Ejecútelo antes de guardar otros cambios del proyecto
  fusionado: dos dispositivos con una misma designación se leen como uno, y tras guardar ya nada los distingue. Un
  servidor MCP que tiene el proyecto abierto lo abre de nuevo tras la fusión.
- **Estado del repositorio**: `openecraft-cli git_status --path plant` (también por MCP) muestra la rama, cuántos commits va
  por delante (`ahead`) y por detrás (`behind`) de su rama upstream (según el último `git fetch`), lo que está en curso
  (`under_way`: `merge`, `squash_merge`, `rebase`, `cherry_pick` o `revert`) y los cambios sin confirmar (`changes`):
  páginas, dispositivos y otros objetos por su nombre, con sus propiedades cambiadas, como los lista `compare_projects`.
  Con más de 1.000 cambios solo se dan sus cantidades (`changes_limited`). `other_data` nombra los datos del
  proyecto que difieren y no tienen esa lista, por sus nombres en los archivos (`review`, `revisions`, `clients`,
  `check_settings`, ...). `files` lista lo que nada más nombra: otros archivos de la carpeta, archivos que git dejó sin
  fusionar y, si el proyecto no se puede leer o solo difiere en la forma de sus archivos, cada archivo cambiado. `notes`
  dice cuándo le falta algo a la comparación: cambios que esperan en el diario de operaciones, un proyecto que aún no
  está en ningún commit, o uno renombrado o movido desde el último commit. El comando solo lee. Por
  MCP se rechaza para un repositorio cuyos propios ajustes nombran filtros (`filter.<name>.clean`), que git ejecutaría.
- **Herramientas de archivos** para archivos editados a mano o por un agente, en la línea
  de comandos y por MCP: `fmt` escribe cada archivo de una carpeta de proyecto o de un
  proyecto dividido (`--path`: el índice, `pages/`, `data/` y `library/`), o los archivos
  de `--files` (separados por `;`), en la forma en que los escribe el editor sin cambiar
  su contenido: una propiedad por línea y, en los archivos que el controlador de fusión lee
  según su tipo (páginas, dispositivos, cables, ...), las claves en el orden del escritor
  y los valores por defecto omitidos; los demás archivos conservan el orden de sus claves.
  Ejecutarlo de nuevo no cambia nada; `--check` no escribe nada, lista los archivos que
  no están en esta forma y falla si hay alguno. Un archivo de un tipo que no se lee como
  ese tipo (por ejemplo, un valor de otra clase) se lista (`not_typed`) y se
  deja como está, y `--check` falla con él. `fmt` solo toma los archivos de un proyecto
  de esta versión: abra antes un proyecto de una versión anterior con el editor o la línea
  de comandos y guárdelo una vez. `show_file` muestra un archivo de un proyecto con el
  nombre detrás de cada ID de objeto (designación de dispositivo y de cable, nombre de
  página, número de hilo, identificador de estructura), `find_device` el archivo, la
  línea y el registro de un dispositivo por su designación completa (`=PLANT+CAB1-K1`) o
  de todos los dispositivos de un nombre (`-K1`). `check_files` comprueba los archivos
  de un proyecto (`--path`) y nombra cada problema con su archivo y su línea
  (`archivo:línea: mensaje (tipo)`): archivos que no son JSON válido, contienen ambos lados de un conflicto de
  fusión, empiezan con una marca de orden de bytes o no tienen la forma que acepta el
  lector (un orden que no es una lista de textos, por ejemplo), una clave escrita dos
  veces en un objeto, un guardado interrumpido de un proyecto dividido y un proyecto que
  no se abre a partir de ellos, nombrado en su índice (`parse`), ID que no son un número entero formado por un
  cliente y un contador (también ID escritos como texto de dígitos), páginas sin ID y claves de un
  archivo de grupo que no nombran su registro (`malformed_id`), ID usados más de una vez y una clave de registro escrita dos veces en un
  archivo de mapa o de grupo (`duplicate_id`), referencias a secciones,
  envolventes, elementos de montaje, niveles del edificio, filas de los identificadores de estructura,
  páginas y registros que los archivos no tienen (`missing_object`), ID de un número de
  cliente sin su archivo en `data/clients/` (`client_without_file`), registros en otro
  archivo que el que nombra su clave o su ID (`wrong_file`) y valores que el esquema de su
  tipo de archivo no permite, con su lugar en el archivo como puntero JSON (`schema`, los
  esquemas de `file_schemas` con las definiciones de propiedades propias del proyecto; lo que
  aprendieron de los proyectos de ejemplo solo cuenta en un proyecto que no se abre, pues el
  lector acepta más formas). Falla si hay alguno, con los problemas como
  JSON en la última línea (`file`, `line`, `problem`, `message`), y, como `fmt`, solo
  toma los archivos de un proyecto de esta versión; un manifiesto o un índice que no es
  JSON válido se nombra antes de leer su versión. Los artículos y símbolos de la
  biblioteca de una carpeta de proyecto solo se analizan. Mientras un archivo no sea JSON válido, no se comprueban los ID usados más de una vez
  en archivos distintos, ni tampoco mientras un
  problema nombrado impida abrir el proyecto; mientras el manifiesto o el índice no sea
  JSON válido, o para un proyecto de una versión anterior, solo se nombran los archivos
  que no son JSON válido: vuelva a ejecutarlo después de corregirlos. Los ID se comprueban donde están
  los objetos propios del proyecto: no en las propiedades, ni en los registros que las
  importaciones guardan en la forma de su origen (`data/import_sources/`, `source_data`),
  ni donde un tipo de objeto tiene textos como ID (comprobaciones, reglas). Un problema no
  tiene columna: en un archivo escrito en una línea todos los problemas están en la línea
  1, y el mismo problema dos veces en una línea se nombra una vez. El hook pre-commit de git llama a `fold_journal` (abajo).
  `file_schemas` escribe un JSON Schema (borrador 2020-12) para cada tipo de archivo en una
  carpeta (`--path`), `<kind>.schema.json`: el marco del archivo (la única clave de un
  archivo de mapa, las claves de ID de un archivo de grupo, el sobre de un elemento de
  biblioteca) alrededor del registro, aprendido del proyecto de demostración y de cada
  proyecto de ejemplo; un editor comprueba y completa un archivo con él. El conjunto de
  habilidades para agentes los guarda en `skill/schemas/`. Los valores de las filas de
  propiedades los describen las definiciones de propiedades integradas: cada una por su ID
  con su clave, tipo, opciones y unidad. `--project` en lugar de `--path` escribe los
  esquemas de un proyecto, también con sus propias definiciones de propiedades, en su
  `.cache/schemas/`, y un `.vscode/settings.json` que da a cada archivo su esquema si la
  carpeta no tiene uno. `skill` escribe el conjunto de habilidades para agentes desde el
  programa en una carpeta (`--path`), para un agente sin el repositorio: los pasos para
  editar a mano los archivos de un proyecto (`SKILL.md`), un archivo de contexto con un
  ejemplo y el esquema de cada tipo de archivo, y los scripts que validan un proyecto.
  Vuelva a ejecutarlo después de una actualización del programa: los archivos de la
  habilidad que difieren se sustituyen, también sus cambios en ellos, y se nombran en
  `replaced`; los demás archivos se quedan, y los de las carpetas de la habilidad se nombran
  en `other`. Se rechaza una carpeta que tiene otros archivos con los nombres de la
  habilidad. `program` en la respuesta es el programa que los scripts necesitan en
  `OPENECRAFT_CLI` cuando `openecraft-cli` no está en la ruta, como con un paquete MCP.

  ```bash
  openecraft-cli fmt --path plant --check
  openecraft-cli show_file --path plant/pages/12.json
  openecraft-cli find_device --path plant --tag -K1
  openecraft-cli check_files --path plant
  openecraft-cli file_schemas --path schemas
  openecraft-cli file_schemas --project plant
  openecraft-cli skill --path .claude/skills/openecraft-project-files
  ```

- **Una ejecución junto al editor.** Cuando el editor tiene abierta una carpeta de
  proyecto, es el anfitrión de la carpeta: una ejecución de la línea de comandos o del
  servidor MCP que abre la carpeta se une a él en lugar de escribir los archivos. El
  editor escribe primero en los archivos lo que contiene su diario de operaciones y
  luego la ejecución los lee; cada paso de la ejecución va al editor, que lo muestra al
  instante, lo pone en su historial de deshacer y lo escribe en su diario, de modo que la
  carpeta tiene un solo diario. Cuando el editor rechaza un paso (cambió el mismo valor
  entretanto), el comando falla y la ejecución vuelve a leer el proyecto del editor.
  Cuando el editor no responde, la ejecución lee los archivos tal como están y no escribe
  nada. Cuando el editor se cierra, la ejecución escribe sola los archivos desde entonces;
  cuando vuelve a abrir la carpeta, la ejecución se une a él de nuevo. Cuando el editor
  terminó antes de escribir su diario en los archivos (un fallo, un corte de corriente),
  la ejecución reproduce primero lo que contiene el diario. Los comandos que leen otra carpeta de proyecto (`convert_project`, `copy_project`,
  `insert_subproject`, `copy_pages_from_project`, `new_project --template`) toman también estos cambios
  y dejan esa carpeta como está; `warning` indica cuántos tomaron y qué falta: una
  parte del diario que no se puede leer, cambios que ya no encajan o los de un programa que
  sigue en marcha. `convert_project` en el mismo lugar los escribe en los archivos; se rechaza mientras una parte
  del diario no se pueda leer. Cuando los archivos cambiaron entretanto (un git pull) y tienen otro valor de una propiedad
  que el diario también cambió, el proyecto conserva el valor de los archivos: `open_project`
  cuenta estos conflictos en `replay_conflicts`, la herramienta `replay_conflicts` los lista
  por objeto y propiedad con ambos valores, y `take_replayed --take 0,2` toma los valores del
  diario de los nombrados como un paso (sin `--take` todos conservan el valor de los
  archivos); el editor pregunta lo mismo en
  *Archivo › Información del proyecto › Conflictos del diario de operaciones*. Los conflictos esperan
  en `journal/undecided.json` de la carpeta hasta que se decidan, también después de un fallo. Un
  cambio que se hace de nuevo sobre archivos que otro programa cambió se juzga por lo que dicen
  entonces: un paso que cambiaría una página liberada entretanto, o algo protegido entretanto, se
  omite entero. El paso de una persona espera entre los conflictos con el motivo; se puede tomar una
  vez iniciada la siguiente revisión, y sigue esperando cuando se toman otros. El paso de un agente
  o de otro programa se rechaza y se nombra en una advertencia. Un segundo editor que abre la
  carpeta se une al primero de la misma manera y muestra sus cambios; cuando el primero se
  cierra, el segundo toma la carpeta y su diario. `fold_journal` es para el hook pre-commit de git: pide al editor que escriba su
  diario en los archivos y falla mientras haya cambios del diario que no estén en los
  archivos, de modo que se rechaza el commit. El de una fusión no se rechaza: los cambios quedan en el
  diario para el siguiente commit. *Configurar el repositorio* en el panel Git del editor
  instala el hook; guardado a mano como `.git/hooks/pre-commit`, es una línea:

  ```bash
  #!/bin/sh
  exec openecraft-cli fold_journal --path plant
  ```

- **Un servidor MCP como host.** Un servidor MCP (`openecraft-cli mcp`) que abre una
  carpeta de proyecto que ningún otro programa tiene abierta es su host, como el editor:
  cada paso de una herramienta es al instante una línea de su propio diario de
  operaciones, en el disco antes de que la herramienta responda, y los archivos siguen tras 2 s sin pasos, tras como mucho 10 s de pasos
  continuos, cuando otro programa lo pide, con `save_project` y cuando el servidor
  termina. Mientras el agente piensa, el servidor responde a los demás programas: una
  ejecución de la línea de comandos o un segundo servidor MCP que abre la carpeta se une a
  él, un editor que la abre lo sigue y muestra al instante los cambios del agente, y el
  `fold_journal` del hook pre-commit lo alcanza. Una petición que llega durante la llamada
  a una herramienta se responde después de ella. Cuando el servidor termina, escribe los
  archivos, y un editor que lo sigue toma la carpeta; cuando se le mata, el editor o el
  programa siguiente reproduce su diario, de modo que no se pierde nada. Una ejecución
  única de la línea de comandos nunca es host: escribe los archivos antes de terminar.
  Un `open_project` o un `save_project` en otro lugar que falla lo deja como host de la carpeta. Un `save_project` sobre una carpeta de proyecto que otro programa tiene abierta se rechaza. Las herramientas que leen o escriben los archivos de la carpeta de la que es host
  (`show_file`, `check_files`, `find_device`, `fmt`, `copy_project`, `convert_project`,
  `reorganize_project`, `file_schemas`, `project_history`, `list_deletions`, `library_history`) los escriben primero. Los archivos que otro programa ha cambiado
  entretanto (una edición a mano, un checkout de git) se conservan: el servidor vuelve a
  leer el proyecto con ellos, hace de nuevo sus propios cambios en él (si ambos cambiaron
  un valor, el archivo conserva el suyo) y lo indica en la respuesta de la herramienta o en stderr. Una
  petición que espera más de 60 s el final de la llamada a una herramienta se retira: la
  ejecución de la línea de comandos que la envió no escribe sus cambios y el hook
  pre-commit rechaza el commit; vuelva a ejecutarlos después de la llamada.
  Mientras sus herramientas trabajan en una rama del proyecto (`branch_switch`), el servidor no es el host: escribe
  los archivos antes y vuelve a ser host de la carpeta, o se une a ella, cuando regresa al proyecto.
  Los programas del mismo usuario en este equipo se unen sin preguntar; un programa de otro
  usuario (un servidor de terminales) espera a que el usuario del agente lo admita: el
  servidor comunica al agente cada solicitud con su código, `share_requests` las enumera y
  `share_deny` rechaza una. `share_approve` admite una: un agente solo puede hacerlo cuando el
  ajuste `OPENECRAFT_AGENTS_APPROVE_JOINS=true` está definido (desactivado por defecto); si no,
  lo hace el usuario en un terminal, con `share_requests --project <folder>` y después
  `share_approve --project <folder> --code "123 456"`. Un editor se pregunta cada
  vez que un programa se une para editar, un lector una vez por proyecto; una ejecución que hay que
  admitir espera hasta dos minutos e indica el código en stderr. El código es nuevo para cada solicitud. Una ejecución que se une a un anfitrión que no es
  el conocido antes (otra clave, un nombre parecido, una clave conocida con otro nombre), o que no puede leer la lista de equipos conocidos, no le envía nada y falla con la
  clave del anfitrión que comparar; cuando el usuario la ha comparado con la clave que muestra el
  anfitrión (`host_key` de `share_requests`, la ventana Equipos conocidos del editor),
  `--confirm-host <key>` (o la variable `OPENECRAFT_CONFIRM_HOST`) en la línea de
  comandos la deja pasar. La herramienta `share_confirm_host` hace lo mismo para un agente
  solo cuando el ajuste `OPENECRAFT_AGENTS_CONFIRM_HOST=true` está definido (desactivado
  por defecto); si no, se niega y pide al agente que pregunte a su usuario.

- **Identificadores de los objetos nuevos.** Cada ordenador que edita un proyecto dividido
  o una carpeta de proyecto crea sus objetos con un número de cliente propio, de modo que
  dos personas que añaden objetos en sus ramas no les dan los mismos identificadores. El
  número se elige al azar entre los libres del 1 al 63 la primera vez que un ordenador
  edita el proyecto y se registra en `data/clients/<n>.json` con un identificador formado
  a partir de un identificador aleatorio del ordenador y del proyecto, de modo que un clon
  nuevo en el mismo ordenador vuelve a tomarlo. El contador de los identificadores de una
  copia de trabajo no forma parte de los archivos del proyecto: cada ordenador lo lleva en
  `computer.json` en su carpeta de datos local (en Windows `%LOCALAPPDATA%`, que un perfil
  móvil no se lleva consigo), que el editor y la línea de comandos comparten, de modo que
  ningún identificador se da dos veces, tampoco tras un cambio de rama o un deshacer.
  Donde ese archivo no se puede escribir (sin carpeta de datos, un navegador que no guarda
  nada), una ejecución toma un número libre solo para sí y no registra ninguno.
  - Dos ordenadores que eligieron el mismo número antes de que ninguno hiciera push (cerca
    de 1 entre 63 para dos copias) colisionan en una fusión: el controlador de fusión falla
    en `data/clients/<n>.json` y nombra `resolve_client_clash`, que renumera la copia local
    antes de la fusión (vea el controlador de fusión más arriba).
  - Dos copias de un proyecto editadas a la vez en un mismo ordenador (dos clones
    abiertos en dos editores, o el editor y una sesión MCP) comparten su número y
    pueden dar los mismos identificadores. Un worktree enlazado de git tiene un número propio,
    que el siguiente nuevo retoma cuando se elimina. Ejecute
    `openecraft-cli -p plant/plant.oecp check_project_data` después de fusionarlas: informa
    de los identificadores usados más de una vez y `--repair` los renumera.
  - Solo la sesión que edita un proyecto toma un número; leerlo (la comparación, una
    plantilla, la base de datos de proyectos) no lo hace. Un proyecto creado a partir de
    una plantilla sigue contando como cliente 0 hasta que se guarda como carpeta de
    proyecto o proyecto dividido; entonces toma el número del ordenador como cualquier
    copia de trabajo. Un archivo de proyecto único sigue siendo cliente 0.
- **Cambios de otro programa mientras el proyecto está abierto** (un `git pull`, un segundo
  editor): el guardado escribe solo los archivos que este lado ha cambiado y conserva los
  demás; el editor y una sesión MCP leen entonces el proyecto de nuevo, de modo que muestra
  ambos. Un archivo cambiado en ambos lados no se sobrescribe: el guardado falla y nombra
  los archivos. Guarde con otro nombre, o abra el proyecto de nuevo y repita los cambios.
  El editor conserva los pasos de deshacer (deshacer no revierte lo que cambió el otro
  programa) y recuerda los archivos entre ejecuciones, de modo que un pull hecho mientras
  estaba cerrado se trata del mismo modo.
  En una carpeta de proyecto, los comandos iniciados a la vez escriben uno tras otro: el que
  encuentra la carpeta cambiada desde que la leyó la lee de nuevo y se ejecuta otra vez, como si
  se hubiera iniciado el último. `batch`, `run_script`, las herramientas que necesitan la sesión
  o archivos, los comandos de plugins que inician otro programa y una sesión MCP no se ejecutan
  otra vez: repiten sus cambios en las páginas como están ahora. Donde ambos cambiaron el mismo
  valor no se escribe nada: el comando termina con `changed_elsewhere` y nombra los valores. Lo
  mismo ocurre si la carpeta se renombró o se movió entretanto; un programa que no termina de
  escribir en 10 segundos lo termina con `locked`.
- **Un archivo de proyecto (`.oec`) que otro programa modificó** después de abrirse no se
  sobrescribe. El editor pregunta: guardar con otro nombre, sobrescribir o cancelar. Un
  comando termina con `changed_elsewhere` (código de salida 18) y dice qué no se guardó;
  ejecútelo de nuevo, o con `--overwrite_changed`. En una sesión MCP el proyecto sigue abierto
  con los cambios; `save_project --overwrite_changed` sobrescribe el archivo. Lo que el otro
  programa había escrito se conserva entonces junto al archivo como `<file>.replaced-<n>`; la
  siguiente apertura nombra la copia. Un agente de IA no sobrescribe aprobaciones ni ajustes de
  comprobación distintos de los de su proyecto.
- Los parámetros son `--name value` (también `--name=value`, o todos a la vez con `--json '{…}'`);
  las listas como `--ids 3,4` y los puntos como `--points "0,0 40,0"`; las listas de
  códigos, identificadores de dispositivo o idiomas se separan con comas o espacios. Los
  valores fuera de su rango se rechazan indicando el rango permitido, no se recortan, y un
  comando que falla deja el proyecto sin cambios. Los números de las respuestas se
  redondean a la precisión con la que se almacenan.
- Un comando que cambia el proyecto admite el parámetro `start_revision` (`--start_revision true`):
  cuando el cambio modificaría páginas liberadas, la revisión siguiente se inicia en el mismo paso
  (como borrador, conserva el aspecto de las páginas liberadas; solo se desbloquean las páginas que
  nombra el rechazo) y el comando se ejecuta de nuevo, en un paso de deshacer. Sin él, el comando se
  rechaza con los nombres de las páginas y el parámetro. Las páginas que retiene un subproyecto no se
  desbloquean nunca.
- Las liberaciones y las aprobaciones de seguridad corresponden a una persona ([programas y agentes de IA](features/revisions-and-review.md#programas-y-agentes-de-ia)).
  En un terminal, la línea de comandos muestra lo que el comando completaría y solo lo ejecuta después de escribir `yes`; una firma y un mensaje aceptado llevan el nombre de sus ajustes, digan lo que digan los parámetros, mientras que un inspector o quien ensaya queda como se indicó. Sin
  terminal (un script, una tubería, una ejecución programada) y en MCP, el comando se rechaza con el tipo de error `refused`. Vale también
  para `start_revision` en un proyecto sin revisión liberada, que antes liberaría una.
- Los parámetros renombrados desde versiones anteriores se siguen aceptando con sus nombres
  antiguos: `rename_device` `old` / `new` (ahora `tag` / `new_tag`), `rename` de
  `set_potential`, `set_fluid_group` y `set_pct_loop` (ahora `new_name`), `replace_text`
  `text` / `with` (ahora `find` / `replace`).
- Exigir cifrado: las solicitudes por `http://` sin cifrar solo van a este equipo
  (`localhost`, `127.0.0.1`, `::1`); cualquier otro servidor se alcanza por `https://`.
  `OPENECRAFT_REQUIRE_ENCRYPTION=false` permite `http://` para pruebas y redes de
  laboratorio cerradas ([servidor de proyectos](project-server.md)).
- Certificados: un servidor cuyo certificado no firmó ninguna autoridad pública
  (autofirmado o de la autoridad propia de una empresa) se rechaza en la primera conexión
  con el código de su certificado; compárelo con el código del registro del servidor y
  vuelva a ejecutar con `--trust <code>` (o `OPENECRAFT_TRUST=<code>`). Después se confía
  en el certificado para esa dirección (fijado, en `trusted-certificates.json` de la
  carpeta de datos); un certificado cambiado se rechaza con el código antiguo y el nuevo.
  El código solo vale para los servidores indicados junto a él: `--server`,
  `--project-server` o sus variables de entorno, y `OPENECRAFT_VAULT_URL`.
- Servidor de artículos: `--server` / `--token`, las variables de entorno
  `OPENECRAFT_SERVER` / `OPENECRAFT_TOKEN` o la herramienta `parts_connect` (también con
  `user` / `password`); por defecto el servidor de artículos público
  `https://parts-server.openecraft.org`
  ([servidor de artículos público](parts-server.md#servidor-de-artículos-público)), solo para
  leer: los cambios (`parts_import`, `parts_save`, `parts_attach`, …) solo van a un
  servidor indicado con `--server`, `OPENECRAFT_SERVER` o `parts_connect` / `parts_sign_in_access` con su `url`,
  para que el archivo de artículos de una empresa nunca acabe por error en el servidor
  público. Los datos de inicio de sesión (`--token`, `parts_connect` con `user` o
  `token`) también van solo allí. `parts_connect` con `kind: Eplan` lee en su lugar el EPLAN
  Data Portal (el token es el token de acceso personal; solo búsqueda, `parts_get`,
  `parts_file` y `parts_check_updates`). Las herramientas del portal de datos buscan con
  facetas (`parts_search`), gestionan catálogos, archivos, favoritos y usuarios
  (`parts_catalog_save`, `parts_attach`, `parts_favorites`, `parts_user_save`, …), comparan
  los artículos del proyecto con el servidor (`parts_check_updates`) y comparten los
  formularios de la empresa (`parts_company_forms` (`publish`)). Detrás de Cloudflare Access,
  `parts_sign_in_access` inicia sesión en el navegador web y guarda el inicio de sesión
  para el usuario del equipo, que usan las solicitudes posteriores;
  `parts_sign_out_access` lo elimina.
- La ayuda y los mensajes siguen `--lang` o el idioma del sistema; el servidor MCP responde
  en inglés salvo que se indique `--lang`.

- `OPENECRAFT_MCP_ROOT` es la carpeta en la que deben estar los archivos de las
  herramientas MCP (`path`, `output`, `folder`, `database`, `target` y los archivos de
  plantilla); por defecto la carpeta de trabajo del servidor, `*` permite todas las
  carpetas. Un agente engañado por un texto que lee (un proyecto, un artículo, una página
  web) no puede leer ni sobrescribir archivos en otro lugar, como otros proyectos o
  carpetas de plugins. Las rutas relativas están en `OPENECRAFT_MCP_ROOT`, también cuando
  el cliente inicia el servidor en una carpeta propia (Claude Desktop); las instrucciones
  del servidor indican la carpeta al agente. También vale para las rutas que una herramienta
  toma del proyecto: `reload_reference_drawings` rechaza uno por uno los archivos vinculados
  fuera de ella (`code` `refused`) y lee los demás, `sync_library`, `import_into` y `export`
  no leen ninguna biblioteca maestra (`set_library_master`) fuera de ella ni
  ninguna con un enlace que lleve fuera. Las carpetas ajustadas en este equipo
  (`OPENECRAFT_TEMPLATES`, los plugins) pueden estar en otro lugar.
- `OPENECRAFT_SCRIPT_TRIGGERS` nombra los scripts guardados de un proyecto que pueden
  ejecutarse solos tras los cambios de su `on`, separados por comas, `*` para todos; sin ella
  ninguno lo hace ([Scripts guardados](plugins.md#scripts-guardados)).
- `OPENECRAFT_MCP_TOOLS` elige las herramientas que ofrece el servidor MCP. Por defecto
  ofrece las herramientas básicas para esquemas (`core`, unas 50: proyectos, páginas,
  símbolos, hilos, cables, artículos, comprobación, informes, exportaciones; unos 30 kB) y
  llega a las demás (todas juntas se describen en unos 260 kB) mediante tres herramientas
  propias: `find_tools` (nombres, o las herramientas cuyo nombre o descripción contiene las
  palabras de una consulta), `describe_tool` (descripción y parámetros) y `call_tool`
  (llama a cualquier herramienta por su nombre). Los nombres separados por comas eligen
  otras herramientas, `parts_*` todas las herramientas que empiezan por `parts_`, `*` todas
  (p. ej. `core,panel*,parts_*`). Nombrar herramientas limita el servidor a ellas:
  `find_tools`, `describe_tool` y `call_tool` entonces solo encuentran, describen y
  llaman a las herramientas nombradas. El servidor habla la revisión MCP sin estado
  `2026-07-28` (`server/discover`, sin saludo inicial) y las revisiones con saludo
  `2025-11-25`, `2025-06-18`, `2025-03-26` y `2024-11-05`.
- Cada herramienta del servidor MCP tiene un título (su nombre en palabras) y anotaciones,
  según las cuales un cliente decide si pregunta a su usuario antes de una llamada:
  `readOnlyHint` para una herramienta que no cambia nada del proyecto (`list_…`, `get_…`, `check`,
  `parts_search` y otras), `destructiveHint` para una que puede cambiar, sustituir o
  quitar lo que hay (una herramienta que puede escribir un archivo es una de ellas),
  `openWorldHint` para una que llega al servidor de artículos, a Autodesk Vault o al programa de
  un plugin externo.
- Sin servidor de artículos, `parts_search` y `parts_get` usan los artículos del proyecto y
  el catálogo integrado (`parts_search --local` siempre), y `assign_part` nombra artículos
  parecidos para un número que no conoce. Una búsqueda con palabras en una carpeta de
  proyecto pasa por la caché de búsqueda `.cache/parts-index.json`, que crea o actualiza
  (con un `.cache/.gitignore`): los únicos archivos que escribe, que no forman parte del
  proyecto y se reconstruyen a partir de los archivos de artículos cuando faltan.
- `check_parts --path` comprueba artículos con el control de calidad del servidor de
  artículos: una carpeta de artículos (un archivo por artículo bajo `parts/`, como una
  carpeta de proyecto escribe sus artículos) o un archivo de catálogo con la forma de los
  catálogos incluidos. Son errores los archivos que no contienen ningún artículo (`read`),
  nombrados o escritos de otra forma que como los escribe un proyecto (`file_name`,
  `canonical`), una imagen o un modelo 3D dentro del archivo de artículo en lugar de al
  lado (`beside`), un archivo de artículo en el lugar de un modelo 3D (`clash`), una entrada de variante que no se puede leer o una ID repetida (`variant`), los
  archivos que no pertenecen a ningún artículo (`stray`), los artículos que el servidor de
  artículos rechazaría (`part`), los números de
  artículo dados dos veces o con otras
  mayúsculas (`duplicate`, `number_case`) y dos números que compartirían un archivo
  (`file_clash`); falla si hay alguno, con los hallazgos en JSON
  en la última línea. Son avisos los valores que no encajan entre sí, una corriente muy
  superior a la potencia dividida por la tensión (`current_power`). Sin `--shared true`,
  un número de pedido o de tipo ausente, un prefijo de fabricante que no es el código
  conocido y un número de artículo que no es ese prefijo, un punto y el número de pedido
  son avisos, para que los artículos propios puedan quedar incompletos. `--check` muestra
  solo los hallazgos de una comprobación, `--without` omite las comprobaciones nombradas,
  separadas por comas. `--library true` indica que la carpeta o el archivo es una biblioteca
  de artículos completa: entonces también son avisos los accesorios, componentes, sustitutos
  y artículos base de variantes nombrados pero ausentes (`reference`), los números ERP y PDM
  que comparten varios artículos (`system_number`) y los artículos descatalogados sin un
  sustituto que aún se fabrique (`lifecycle`). Una licencia, un número de pedido o un número
  de tipo ausente solo es un error con `--shared true`, para artículos destinados a los
  artículos compartidos de OpenECraft.
- `new_project --path` no sustituye un archivo existente salvo que se indique `overwrite`.
  `search_projects` busca en la carpeta actual salvo que se indique una base de datos o una
  carpeta.
- **Simulación**: `simulate` reproduce pasos (`--steps "press -S3; wait 0.5; expect -M1 forward"`)
  o un escenario del proyecto (`--scenario`) sobre el circuito en reposo y responde con lo
  que encontraron las expectativas y el estado de los aparatos; `simulation_step` continúa
  donde terminó la llamada anterior ([simulación de circuitos](features/simulation.md)).
- **Iluminación**: `set_room_lighting` da a una sala su uso, `arrange_luminaires` el campo
  de luminarias que alcanza lo que pide el uso, `calculate_lighting` la iluminancia,
  `add_furniture` y `add_task_area` colocan mobiliario y áreas de tarea en una sala,
  `add_observer` un observador cuyo deslumbramiento se evalúa (UGR), `add_escape_route`
  una ruta de evacuación, que `calculate_emergency_lighting` calcula con el resto del
  alumbrado de emergencia, `calculate_daylight` el factor de luz diurna de las salas a
  través de sus ventanas, cuyo vidrio define `set_glazing`, `calculate_with_daylight` las salas
  con sus luminarias y la luz diurna juntas con la iluminancia exterior que define
  `set_daylight`, `calculate_daylight_at_moment` las salas bajo el sol y el cielo del
  momento que define `set_daylight`, con las persianas que `set_blind` da a las
  ventanas, `sun_position` dice dónde está el sol, y `calculate_daylight_year` da la
  autonomía de luz diurna y las horas de sol de las salas a lo largo del año
  meteorológico que `import_weather` lee de un archivo meteorológico (EPW) o que
  `set_weather` compone;
  `report --kind lighting` lista las salas y `export --format lighting_report_pdf`
  escribe una página por sala con el mapa; `export --format lighting_stf` y
  `--format lighting_ifc` escriben las salas y sus luminarias para DIALux y Relux
  ([cálculo de iluminación](features/lighting.md)).
- **Dibujos como páginas**: `import_dxf --path plant.dxf --symbols true` (`import_dwg` para
  un DWG) pone un dibujo en una página nueva, sus bloques como símbolos y sus atributos como
  designaciones y propiedades de dispositivo; `--attributes "BMK=tag,PN=part"` asigna los
  atributos. Con `--dry_run true` no cambia nada y responde con la página, los símbolos y los
  dispositivos que la importación añadiría o cambiaría
  ([intercambio de datos](features/data-exchange.md#salida--intercambio-de-datos)).
- **Dibujos de referencia**: `add_reference_drawing --path ../architect/ground.dwg --page 3`
  coloca un DXF o DWG de otro oficio bajo una página (`--building`, `--level`: bajo un
  nivel), vinculado al archivo y guardado como copia incrustada;
  `reload_reference_drawings` (`--changed`: solo aquellos cuyo archivo cambió) vuelve a
  leer los archivos vinculados, `set_reference_drawing` mueve, escala y gira uno y cambia
  sus capas. `export --format dxf --options "reference=ground"` escribe la página en las
  coordenadas de ese dibujo
  ([dibujos de referencia](features/data-exchange.md#salida--intercambio-de-datos)).
- **Marcas de revisión por exportación**: `export --format pdf --options "since=A"`
  marca los cambios desde la revisión A solo en este archivo, `style=Red` los dibuja con
  ese estilo de revisión del proyecto; un valor vacío (`since=`, `style=`) toma la última
  revisión liberada o el estilo integrado. Las exportaciones PDF, SVG, PNG, JPG, BMP,
  GIF, TIFF, HTML, DXF y DWG
  admiten ambos; sin ellos, una exportación sigue la elección del proyecto
  (`set_revision_marking`), que queda como está
  ([revisiones](features/revisions-and-review.md)).
- **Bloques de informes por nivel de estructura**: `list_report_tree` muestra los
  bloques de informes como árbol por función y ubicación con sus páginas, las páginas
  fijas de otro proyecto marcadas `frozen`; `update_report_level --function A1` genera
  de nuevo las páginas de los bloques de `=A1` y de los niveles inferiores (`=A1.P2`,
  no `=A10`), `--location CAB1` acota el nivel, y los demás bloques y las páginas
  fijas se quedan como están; `delete_report_level` elimina los bloques de un nivel con
  las páginas que generaron. Cada uno es un paso de deshacer.
  `list_report_blocks` y `list_report_tree` dicen qué bloques están desactualizados
  (`out_of_date`); `set_report_block --frozen true` congela las páginas de un bloque,
  `detach_report_pages --name List` las convierte en páginas propias, y
  `generate_report_blocks --out_of_date true` genera solo los bloques desactualizados,
  también como último paso de un lote.
  `--empty_page true` conserva una página sin filas para un informe con páginas por grupo que no tiene ninguna.
  `set_setting --key regenerate_report_blocks --value true` hace que se generen de nuevo al
  final de cada lote (`batch`, `run_code`, un script guardado, un proyecto de `run_script`),
  en su paso de deshacer; este ajuste está desactivado de forma predeterminada.

El servidor MCP es el `openecraft-cli` de los paquetes: en Windows el componente del
instalador *Línea de comandos y servidor MCP para agentes de IA* (tipo de instalación
*Instalación completa*, no forma parte de *Editor*), en
`%LOCALAPPDATA%\Programs\OpenECraft\` (o `C:\Program Files\OpenECraft\` para todos los
usuarios); en macOS `/Applications/OpenECraft.app/Contents/MacOS/openecraft-cli`; en Linux
`/usr/bin/openecraft-cli` (deb, rpm), `~/.local/bin` (tar.gz), `<AppImage> cli`,
`flatpak run --command=openecraft-cli io.github.nilres.OpenECraft` u `openecraft.cli`
(snap). Regístrelo en un agente, p. ej. Claude Code (iniciado en la carpeta de los
proyectos):

```bash
claude mcp add openecraft -- /path/to/openecraft-cli mcp
claude mcp add --scope user -e OPENECRAFT_MCP_ROOT=/home/me/projects openecraft -- openecraft-cli mcp
```

o en la configuración `mcpServers` de otros clientes (Claude Desktop:
`claude_desktop_config.json` en `%APPDATA%\Claude\`, `~/Library/Application Support/Claude/`
o `~/.config/Claude/`; Cursor: `~/.cursor/mcp.json`; VS Code: `.vscode/mcp.json` con
`servers` en lugar de `mcpServers`):

```json
{ "mcpServers": { "openecraft": { "command": "openecraft-cli", "args": ["mcp"],
    "env": { "OPENECRAFT_MCP_ROOT": "/home/me/projects" } } } }
```

Sin instalación, el servidor existe como paquete MCP de la versión publicada
(`OpenECraft-MCP-<version>-windows-x86_64.mcpb`, `-linux-x86_64.mcpb`,
`-macos-universal.mcpb`): Claude Desktop y otros clientes que conocen el formato lo
instalan con un doble clic y preguntan por la carpeta de proyectos
(`OPENECRAFT_MCP_ROOT`) y las herramientas (`OPENECRAFT_MCP_TOOLS`). Cada versión inscribe
estos paquetes en el MCP Registry oficial como `io.github.nilres/openecraft`.

El servidor también ofrece las instrucciones de los plugins (`prompts/list`, `prompts/get`;
en la línea de comandos `list_prompts` y `get_prompt`): tareas frecuentes como
`review_project`, `fix_errors`, `explain_page` y `draw_circuit`, escritas para el proyecto.

Un agente también puede trabajar en el proyecto abierto en el editor en lugar de un
archivo: *Ajustes › Asistente de IA › Permitir que los agentes de IA usen el proyecto
abierto* inicia un punto de acceso MCP del editor en este equipo
(`http://127.0.0.1:8767/mcp`, solo para solicitudes con su token; los ajustes muestran las
líneas de abajo con la dirección y el token ya puestos). Los cambios del agente esperan
en el panel *Asistente de IA* hasta que usted los permita, salvo que *Ejecutar los cambios
de los agentes sin preguntar* esté activado; cada uno es un paso de deshacer. El editor ofrece las
herramientas del proyecto, aquí y a su *Asistente de IA* integrado, también `undo` y `redo` de los
propios pasos del agente en el historial del editor (nunca por encima de un paso del usuario o de una
edición aún abierta), `assign_part` (artículos
del proyecto y del catálogo integrado), `table_get`, `project_info`, `set_project_info` y
`add_title_block_image` y `batch`, un paso de deshacer del agente que espera hasta que se permitan los comandos que contiene (con `dry_run` no cambia nada, no necesita aprobación y responde con los cambios que harían los comandos), y `run_code`, un programa del agente como un solo paso de deshacer, que espera al usuario cada vez, también con `dry_run`, y luego ejecuta sus comandos sin más preguntas: la barra de estado del editor de escritorio lo muestra con *Pausar el programa* y *Detener el programa*, y *Deshacer* lo revierte; no llama a ningún comando de un complemento externo que cambie algo salvo que esté siempre permitido; no lee ni escribe archivos para el agente. También dirige el editor:
`open_page` abre una página por nombre, por equipo (la página de su función principal) o por
posición, `close_page` cierra la pestaña de una página (por defecto la página mostrada; `others` cierra
en su lugar todas las demás pestañas, la última pestaña queda abierta), `save_project` guarda el
proyecto en su propio archivo como *Archivo › Guardar* en cuanto usted lo permite (un proyecto sin
archivo lo guarda usted primero con *Guardar como*), `set_selection` selecciona elementos o las funciones de un equipo en ella en lugar de la selección (nada: ninguno),
`get_selection` y `show_items` dicen y muestran lo que mira el usuario, y `preview` dibuja la
página como SVG con las opciones `black_white`, `centre_view` (alrededor de la selección),
`invisible_objects` (capas que no se imprimen) y `cross_references` (`false` las omite); el
servidor sobre un archivo de proyecto también ofrece `preview`, con `page`. Las herramientas que deja al
servidor sobre un archivo de proyecto (`new_project`, `open_project`, las
herramientas `parts_…` y `vault_…` y las que leen archivos) las nombran `find_tools` y
`describe_tool` con el motivo: el proyecto se abre en el editor.
`mcp --attach` pasa los mensajes de un agente que inicia un programa (Claude Desktop) al
editor; `OPENECRAFT_EDITOR_URL` y `OPENECRAFT_EDITOR_TOKEN` pueden sustituir sus opciones.

```bash
claude mcp add --transport http openecraft http://127.0.0.1:8767/mcp --header "Authorization: Bearer <token>"
openecraft-cli mcp --attach http://127.0.0.1:8767/mcp --token <token>
```

El agente puede leer y escribir cualquier archivo al que tenga acceso el proceso del
servidor; inícielo en un directorio de trabajo (y con un token del servidor de artículos)
que le parezca bien que use el agente.
[Deje que un agente de IA dibuje su esquema](../launch/ai/README.md) contiene un ejemplo
desarrollado con su transcripción, peticiones de ejemplo y la configuración de más clientes.

Las ramas de una carpeta de proyecto mantienen los cambios aparte hasta que se revisan y se fusionan.
`branch_create --name <name>` crea una en `branches/<name>/` (el proyecto al empezar y las operaciones de la rama;
local, fuera de git), `branch_switch --name <name>` trabaja en ella (allí se rechaza guardar), `branch_switch` solo
vuelve al proyecto, `branch_changes` lista lo que la rama cambió, objeto por objeto, `branch_merge --name <name>` la
fusiona como un solo paso de deshacer con las reglas del controlador de fusión (`--dry_run` lista los conflictos,
`--take <file>=ours|theirs,…` elige un lado por archivo con conflictos) y `branch_discard` la elimina. Una rama conserva su inicio tras la
fusión, así que fusionarla por segunda vez traería de vuelta lo que el proyecto cambió o eliminó desde entonces: se
rechaza, también tras deshacer la fusión, salvo que `--again` lo pida (`--dry_run` lo indica en `merged_before`). Para
seguir trabajando tras una fusión, cree una rama nueva. Un servidor MCP
iniciado con `OPENECRAFT_MCP_BRANCH=<name>` mantiene al agente en esa rama, creada si falta: no puede cambiar de rama,
fusionar ni descartar, así que el usuario revisa y fusiona. Las
herramientas que escriben archivos de proyecto en el disco o configuran git (`run_script`, `convert_project`, `setup_git` y otras) se le
deniegan, y `save_project`, `extract_subproject` y `archive_project` no reemplazan ningún archivo existente. Los archivos
de exportaciones e informes solo los limitan `OPENECRAFT_MCP_ROOT` y `OPENECRAFT_MCP_TOOLS`, no la rama. Crear y descartar una rama requiere el derecho de editar el proyecto, y una rama que otro programa cambió no
se sobrescribe.

`branch_update` lleva a la rama en la que trabajan las herramientas lo que el proyecto cambió desde que se creó o se actualizó por
última vez, como un solo paso de deshacer de la rama (`--name <name>` desde el proyecto, donde no se puede deshacer). Lee el proyecto
tal como lo contiene su carpeta y fusiona con las mismas reglas, con `--dry_run` y `--take` como arriba; `updated` es false cuando no
hay nada nuevo. El proyecto tal como está pasa a ser el inicio de la rama: por eso `branch_changes` lista solo los cambios propios de la
rama, y ni la siguiente actualización ni la fusión traen de nuevo los mismos conflictos. Tras una fusión de la rama se
rechaza hasta que se deshaga la fusión, porque deshacerla perdería entonces el trabajo de la rama. Un agente mantenido en una rama puede
actualizarla, un programa de `run_code` no.

`branch_create --name <name> --section <section>` limita la rama a una
[sección de trabajo](features/reports-and-checks.md): puede cambiar los objetos que la sección contiene en ese momento y los
nuevos que selecciona su filtro; todo lo demás es de solo lectura. El proyecto retiene la sección mientras tanto
(`branch_list` y `list_working_sections` nombran la rama): allí se rechaza un cambio de sus objetos hasta que se fusione la
rama o `release_working_section --name <section>` la devuelva. Las reglas de ambos lados están en
[Ramas del proyecto](features/revisions-and-review.md#ramas-del-proyecto).

## Códigos de error y archivo de registro

Un comando que falla nombra el tipo de su error con un código, para scripts y agentes; el
mensaje queda como estaba y sigue el idioma, el código no se traduce. La línea de comandos
termina con el estado de salida del código (el mensaje en stderr como antes), el servidor
MCP da el código en el contenido estructurado de la llamada de herramienta fallida
(`"structuredContent": {"code": "not_found", "message": "…"}`, junto al texto), y un plugin
lo nombra en su respuesta (`"code"`, véase [plugins](plugins.md#protocolo)).

| Código | Estado de salida | Significado |
| --- | --- | --- |
| `failed` | 1 | cualquier otro error |
| `locked` | 10 | páginas y objetos liberados, protegidos o generados, una página bloqueada por otro usuario, una carpeta de proyecto que otro programa está escribiendo |
| `name_conflict` | 11 | el nombre ya está en uso |
| `not_found` | 12 | ningún objeto, elemento, comando o herramienta con ese nombre o id, o un parámetro o valor de parámetro desconocido |
| `refused` | 13 | no permitido: los derechos del usuario (un servidor respondió 401 o 403), un archivo fuera de la carpeta del servidor MCP, un cambio en el modo *Preguntar* del editor, una llamada que el usuario del editor no permitió |
| `out_of_range` | 14 | un valor fuera de su rango |
| `needs_upgrade` | 15 | el archivo o el plugin se escribió para una versión más reciente |
| `cancelled` | 16 | detenido antes de terminar: un plugin que no respondió a tiempo, una petición que el usuario del editor detuvo |
| `conflict` | 17 | el cambio produce un mensaje de un tipo que el esquema de comprobación fija en impedir errores (`set_message_type`) |
| `changed_elsewhere` | 18 | otro programa modificó el archivo, o los mismos valores de una carpeta de proyecto, después de leerlos: no se escribió nada |

`OPENECRAFT_LOG` nombra un archivo de registro de la línea de comandos y del servidor MCP:
recibe el nombre y el código de cada comando fallido y los pánicos (también los debug
asserts fallidos), una línea cada uno con la hora (UTC), el nivel, el módulo y el mensaje.
`OPENECRAFT_TRACE` añade las trazas de los módulos de OpenECraft que enumera, separados por
comas (`tools`: cada llamada de herramienta con los nombres de sus parámetros y el mensaje
de un fallo, `session`: los proyectos abiertos, `mcp`: los mensajes; `*` todos). Las
trazas nombran los parámetros, no sus valores, pero el mensaje de un error puede repetir
un valor rechazado; otros crates (como el cliente HTTP, que escribiría los tokens) nunca
se trazan. Un archivo de registro de 10 MB se mueve a `<archivo>.old` (sustituyendo al
anterior) y se empieza de nuevo.

```bash
OPENECRAFT_LOG=cli.log OPENECRAFT_TRACE=tools,session openecraft-cli -p pump.oec rename_device --tag -K9 --new_tag -K10
echo $?   # 12: not_found
```

## Plugins

Los plugins añaden comandos, comprobaciones, informes y exportaciones al editor (pestaña
*Plugins*: *Comandos de plugin* lista cada comando por plugin con una búsqueda, la estrella
fija uno en la pestaña; pestaña *Revisión*), a la línea de comandos y al servidor MCP al
mismo tiempo. Los plugins integrados son código Rust en `crates/openecraft-api`; los
plugins externos son programas en cualquier lenguaje que responden a peticiones JSON por
stdin / stdout:

```bash
openecraft-cli --plugins examples/plugins -p pump.oec plugins
openecraft-cli --plugins examples/plugins -p pump.oec report --kind page_notes
```

Véase [docs/plugins.md](plugins.md) para la API y el protocolo.
