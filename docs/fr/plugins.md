# Plugins

OpenECraft s'étend par la crate `openecraft-api`. Un plugin ajoute

| Extension | Ce que c'est | Éditeur | Ligne de commande / MCP |
| --- | --- | --- | --- |
| Commande | fonction sur le projet avec des paramètres typés, renvoie du JSON | volet *Commandes de plugin* (onglet *Plugins* : chaque commande par plugin avec une recherche ; les favoris, dans l'ordre que leur donnent *Monter* / *Descendre* dans le volet, les commandes utilisées récemment et un menu par plugin externe sur l'onglet ; un formulaire pour les paramètres, dont la page affichée et sa sélection remplissent les paramètres obligatoires `page`, `id` et `ids` ; les propriétés d'un symbole montrent son identifiant d'élément) et la recherche de commandes | une commande / un outil à part entière |
| Contrôle | ajoute des messages au contrôle du projet | volet *Messages* | `check` |
| Rapport | tableau généré à partir du projet, ou qui dépend du projet (`reg.report_source(…)`), ou une étape de code de définitions de rapport (`reg.report_step(…)`) | volet *Rapports*, pages de rapport et blocs de rapports | `report --kind <name>` |
| Exportateur | fichier généré à partir du projet | *Fichier › Export* | `export --format <name>` |
| Importateur | fichier de projet d'un autre programme, lu comme nouveau projet | *Fichier › Import › Importer le projet d'un autre programme…* et *Fichier › Ouvrir* | `import_project` |
| Merger | fichier d'un autre système dont les enregistrements sont importés dans le projet ouvert, montrés d'abord comme proposition | *Fichier › Import › Importer dans le projet ouvert* | `import_into` |
| Invite | tâche pour un assistant IA, rédigée à partir du projet et de ses paramètres | `/name` dans le volet *Assistant IA* | `list_prompts`, `get_prompt` ; MCP `prompts/list`, `prompts/get` |
| Bouton du ruban | bouton avec un titre dans un groupe, qui lance une commande du même plugin (`Registry::ribbon_button`) | onglet *Plugins* | listé par `plugins` |

Un importateur lit les octets d'un fichier et répond par un projet à part entière et, en
phrases, par ce que le fichier contient et que le projet ne contient pas
(`Registry::importer`, avec les extensions de fichier qu'il lit) ; les interfaces le
choisissent d'après l'extension du fichier. Les paramètres d'un importateur
(`Registry::importer_with`) sont ce que l'utilisateur peut choisir : l'éditeur les demande
avant l'import, la ligne de commande les prend comme `--options`. Un importateur peut
aussi dire ce qu'il faut savoir d'un fichier avant de l'importer (`Registry::notes`) :
l'éditeur affiche ces phrases au-dessus des paramètres, la ligne de commande avec
`import_project --inspect`. Un importateur qui déclare un paramètre facultatif `manufacturers`
de type `object` y reçoit les fabricants modifiés de la base d'articles utilisée
(`{ "ACME": "Acme Controls", "GE": null }`) ; personne n'est interrogé à ce sujet. Le plugin intégré `project_imports` lit les projets
d'Elektroplanung (`.epr`), les exports de projet d'EPLAN (`.epj`) et les dessins Visio (`.vsdx`,
`.vdx`) ; pour `.epr`, il nomme
aussi les feuilles qui ne tiennent pas sur leur page.

Un merger (`Registry::merger`) lit un fichier d'un autre système en enregistrements (`interchange::Incoming` : le système et, par enregistrement, son ID étrangère, sa clé et ses champs) et n'écrit jamais. L'hôte associe chaque enregistrement à un objet du projet ouvert, d'abord par la clé étrangère du système, puis par sa clé (le repère d'appareil), sinon il est nouveau ; un enregistrement qui correspond de plus d'une façon est listé comme ambigu, jamais deviné. `import_into` montre la proposition (ajouté, modifié avec l'ancienne et la nouvelle valeur, inchangé, ambigu) et, avec `dry_run` false, en fait une seule étape d'annulation qui enregistre aussi les clés étrangères des nouveaux objets. Le plugin intégré `project_imports` a `device_list`, une liste d'appareils en CSV (colonnes `tag`, `id`, `description`, `part`). Seuls les appareils sont associés : un enregistrement d'un autre `kind` est listé comme ambigu. Un merger d'un plugin intégré ou compilé qui importe d'autres objets compare lui-même le fichier (`Registry::own_merger`) : il fait la proposition à partir du projet, de son analyse, du fichier et des paramètres, et applique les lignes qui y sont choisies (`Proposal::ticked` nomme les lignes cochées au départ, `eplan_symbols` de `project_imports` lit ainsi les symboles d'une bibliothèque de symboles EPLAN) ; une valeur marquée comme conflit (modifiée des deux côtés depuis le dernier échange) reste, sauf si `import_into` reçoit `overwrite`. Le plugin `integration` déclare ainsi ses connecteurs (`erp`, `pdm`, `plm`, `ecad`, `mcad`, `procurement`, `wiring_machine`, `kicad`, `freecad`, avec les paramètres `profile` et `date`). Sans `merger`, un fichier est lu par le premier import qui lit des enregistrements, sinon par le seul qui le lit ; si plusieurs connecteurs le lisent, `import_into` les nomme et l'aperçu propose le choix. Un schéma d'importation du projet (`set_import_scheme`, `list_import_schemes`, `remove_import_scheme` ; *Schéma d'importation* dans l'aperçu) lit un fichier dont les colonnes portent d'autres noms : la colonne de la clé, de l'ID étrangère et de chaque champ, chacune avec une conversion, une expression du langage de format sur la `value` de la colonne (`upper(trim(value))`, `"-" & value`, `regex_replace(value, "^=A1", "")` ; une valeur vide reste vide ; les étapes des versions antérieures comme `trim|upper|prefix:-` sont converties en l'expression à la lecture du schéma ; un champ dont la conversion ne peut pas être lue ou échoue est listé avec le statut `invalid` et son `error` et laissé de côté, une colonne de clé ou d'ID avec une telle conversion arrête l'importation), et ce qu'il advient d'un objet ayant une clé du système que le fichier ne nomme plus (`leave` ; `mark` : listé ; `delete` : proposé à la suppression, supprimé seulement s'il est choisi) ; `import_into` le prend comme `scheme`. Un merger garde chaque colonne d'un enregistrement telle que le fichier la nomme dans `source`, que lit un schéma. Les mêmes lignes décrivent deux importations intégrées qui ne sont pas des mergers : `import_integration` (ERP, PDM, PLM) répond avec elles dans `rows` (un enregistrement qui ne correspond à rien est ambigu) et enregistre les numéros de document des pages qu'il modifie comme clés étrangères du connecteur, de sorte qu'une page renommée entre-temps est retrouvée par son numéro ; `import_automationml` avec `dry_run` répond avec une proposition dont `whole` vaut true (elle est appliquée en entier : stations, systèmes de bus, modules) et enregistre l'ID de chaque module comme clé étrangère du système `automationml`, de sorte qu'une carte dont le repère d'appareil a changé est retrouvée. Un projet a un ID propre (`ProjectInfo::id`, donné à chaque nouveau projet ; un projet d'une version antérieure n'en a pas) : le GUID d'un objet dans les fichiers d'échange est dérivé de celui-ci et de l'ID de l'objet (`objectid::guid`, `Project::guid`), il reste donc quand l'objet est renommé, et l'import retrouve l'objet par lui sans enregistrer de clé (`objectid::object_of_guid`), même s'il a été supprimé entre-temps (listé comme ambigu). Un dossier de projet a l'ID de son projet (un dossier d'une version antérieure, dont le projet a un autre ID, laisse au projet le sien, de sorte que les fichiers d'échange écrits auparavant gardent leurs GUID) ; *Enregistrer sous…* dans un autre fichier, *Copier le projet* et *Nouvel ID de projet* donnent au projet un nouvel ID, de sorte que les GUID de la copie ne sont pas ceux de l'original, tandis qu'un clone, une sauvegarde ou une copie de travail les garde. Le système de ces ID est `openecraft` (`interchange::OWN`) : l'exportateur `device_list` écrit la liste des appareils avec eux par défaut (`system` nomme un autre système dont le fichier reçoit les clés, aussi dans un profil d'export), de sorte qu'une liste modifiée ailleurs revient par le merger `device_list` avec le système `openecraft` ; l'export AutomationML donne à chaque module le GUID de son appareil.

Une invite (`Registry::prompt`) est une tâche fréquente pour un assistant IA : son texte,
destiné au modèle et en anglais, est rédigé à partir du projet et des paramètres donnés
par l'utilisateur. Le plugin intégré `assistant_prompts` propose `review_project`,
`fix_errors`, `explain_page`, `draw_circuit` et `suggest_parts`.

Les noms sont en snake_case et uniques parmi tous les plugins ; les commandes ne doivent pas
prendre le nom d'un outil intégré. Les modifications qu'une commande apporte au projet
forment une seule étape d'annulation : chaque interface exécute une commande comme une
transaction du journal des opérations du projet (avec le nom de la commande et l'interface),
une commande qui échoue ne change rien, et les ajustements qui la suivent (appareils qui
suivent les cadres de structure et les régions, presse-étoupes) font partie de la même étape. Le projet
renvoyé par un plugin externe est enregistré comme la différence avec le projet
reçu. Une modification qui ne peut pas devenir une étape d'annulation (elle ne correspond pas au projet tel que validé en dernier) est refusée : la commande échoue et le projet reste tel qu'il était.
Les commandes de tout plugin peuvent s'exécuter en lot (l'outil `batch`, `Plugins::run_batch`) : une
seule étape pour toutes, l'analyse, les pages de rapport qui suivent et l'écriture d'un dossier de
projet une fois à la fin ; si l'une échoue, tout le lot est annulé et l'erreur indique son étape, comptée à partir de 0.
Avec `dry_run` (`output::preview_batch`), les commandes s'exécutent sur une copie avec son propre
historique : le projet et son historique restent tels qu'ils étaient, et la réponse liste les modifications
de chaque objet (`changes`) et les opérations typées de l'étape (`ops`, `output::ops_json`) ; au-delà de
`output::PREVIEW_LIMIT`, elle ne donne que les nombres.

Un plugin Rust peut enregistrer une commande avec `reg.command_ctx(name, help, params, body)`
au lieu de `reg.command(…)` : le corps reçoit un `Ctx` (`project`, `set`, `create`,
`delete`, `edit`) au lieu d'un `&mut Project`, et ce qu'il change est enregistré comme
opérations typées, de sorte qu'annuler et rétablir gardent les ids de ce que la commande
a créé, supprimé et déplacé. `Command` a un nouveau champ public `ctx` (`None` pour les
commandes enregistrées par `reg.command` ; les commandes des plugins externes en ont
un) et est construit par le registre ; le code qui construit un littéral
`Command { … }` doit l'ajouter.
Le type de table `builtin::Spec` et `builtin::add_commands` de `openecraft-api` sont
supprimés : une commande intégrée est une entrée `CtxSpec` (`add_ctx_commands`).
`openecraft-cli plugins` liste les plugins chargés,
*Outils › Gérer les plugins* dans l'éditeur les active et les désactive (l'éditeur s'en
souvient).

Dans *Plugins › Gérer les plugins*, saisissez un dossier de plugin contenant `plugin.json`,
ou un dossier parent dont les sous-dossiers contiennent des plugins, et cliquez sur *Charger
les plugins*. L'éditeur les charge pour la session en cours et mémorise les dossiers
utilisables pour les lancements suivants. Un plugin voisin en échec n'empêche pas de
mémoriser les plugins qui se sont chargés. `OPENECRAFT_PLUGINS` reste disponible pour une
configuration par l'environnement.

## Plugins Rust

Les plugins intégrés se trouvent dans `crates/openecraft-api/src/builtin.rs` et ses
sous-modules et sont compilés dans chaque interface (aussi la version web) : les contrôles,
rapports et exports de projet de `openecraft-core`, les statistiques du projet, les contrôles
de l'implantation d'armoire, la fabrication d'armoires, le cycle de vie des articles, et un
plugin par domaine de commandes de projet (pages, feuilles, dessin, boîtes d'appareil,
appareils, connecteurs, automates, potentiels, génie des procédés, schémas unifilaires,
tableaux, ingénierie, électrotechnique, implantation d'armoire, salles, bâtiments, éclairage, baies
19 pouces, cheminement, câblage de terrain, câblage, faisceaux, intégration, langues,
éléments de bibliothèque, structure, régions, propriétés, configurateur, blocs de rapports, gestion de projets). Un domaine
liste ses commandes dans une table `CTX_COMMANDS` de `CtxSpec` (`builtin/<area>.rs`), des corps qui passent par un `Ctx` ; la ligne de
commande et le serveur MCP les proposent comme outils à côté des outils de session de
`cli/`. Les outils qu'une interface avec un projet ouvert exécute
elle-même, parce qu'ils ont besoin de son historique d'annulation, de son fichier ou de l'ordinateur
(`undo`, `redo`, `project_info`, `set_project_info`, `assign_part`, `add_title_block_image`, `batch`, `run_code`), sont
définis une seule fois dans `openecraft_api::output::HOSTED`, et ce qu'ils changent dans le projet
est partagé ; le serveur MCP et l'assistant IA de l'éditeur les exécutent sur le projet ouvert, chaque modification y
étant une étape d'annulation, et ses `find_tools` et `describe_tool` nomment les outils du serveur
sans interface qu'il laisse de côté, avec la raison. Les contrôles de projet eux-mêmes sont des entrées de registre de
`openecraft_core::checks` (un `Check` par domaine, avec un nom en snake_case), et les types
de registre, les paramètres et les tableaux sont définis dans
`openecraft_core::{ext, params, table}`. Un plugin implémente `Plugin` :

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

`accepts` (après un `exporter_with`) déclare les caractères que la cible de l'exportateur
ajouté en dernier accepte dans les noms (`Charset` : `Charset::iec_identifier()` pour les
variables d'automate, `with_max_len`). L'exportateur convertit ses noms avec
`charset::Names` et les renvoie avec le fichier sous la forme `Exported { content, changed }` ;
l'éditeur affiche les noms modifiés après l'export, `export` de la ligne de commande et de
MCP les liste sous `changed`, et `list_exports` indique l'`accepts` de chaque exportateur.

`own_languages` (après un `exporter_with` avec le paramètre `exporters::LANGUAGES`) déclare que le dernier
exportateur ajouté écrit plusieurs langues dans un fichier, comme l'export PDF. Quand `languages` en nomme,
l'hôte lui remet le projet tel qu'il est écrit au lieu de le traduire dans la langue de l'export ;
`exporters::languages` lit les noms, `translation::with_language` traduit dans chacune.

Un profil d'exportation du projet (`set_export_profile`, `list_export_profiles`,
`remove_export_profile` ; sous *Profils d'exportation du projet* dans Fichier › Exporter)
est une exportation avec ses réglages pour une cible : l'exportateur, la langue, les
valeurs de ses paramètres en texte et les caractères que la cible accepte. `export` le
prend comme `profile` (les autres paramètres donnés l'emportent) ; un exportateur avec
`accepts` reçoit alors ces caractères comme paramètre `charset` (le JSON de `accepts` ;
`interchange::charset_of`) et écrit ses noms avec eux au lieu des siens. Les schémas d'importation
et les profils d'exportation sont des éléments de bibliothèque (`import_scheme`,
`export_profile` ; `library/general/`) : une synchronisation de bibliothèque les reprend de la
bibliothèque maître de l'entreprise (`set_library_master`, `sync_library`), et en ligne de commande
`import_into` et `export` trouvent aussi celui de la bibliothèque maître qui manque au projet (celui du projet du même nom, le sien ou celui d'une de ses normes, l'emporte). Une norme du projet peut aussi les contenir. Un dossier d'une disposition plus ancienne les garde dans son index jusqu'au
prochain enregistrement.
Un `style` ou un `since` vide du profil compte (le style intégré, la dernière révision validée), une `page` vide signifie
toutes les pages, même dans l'éditeur, qui donne sinon la page ouverte ; les autres options sans valeur sont omises.

Les exports de dessins PDF, SVG, HTML, DXF et DWG prennent leur propre marquage de révision :
`style` (un style de révision du projet par son nom ; vide : le style intégré) et `since` (la
révision depuis laquelle les modifications sont marquées ; vide : la dernière diffusée), les
paramètres `openecraft_core::exporters::{REVISION_STYLE, REVISION_SINCE}`. Un exportateur d'un
plugin Rust qui dessine des pages ajoute les deux à ses paramètres et dessine par
`exporters::marked`, qui lui donne une copie du projet avec ce marquage (`revision::set_marking`,
qui refuse un nom que le projet n'a pas) et une analyse avec les modifications de la copie
(`Analysis::with_changes`) ; sans eux, il reçoit le projet et l'analyse tels quels. Le projet et
l'écran ne changent jamais. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangée.

Les `keywords` sont des termes de recherche supplémentaires du rapport ajouté en dernier,
non traduits : les normes qu'il suit et d'autres noms. Le volet *Rapports*, `list_reports`
(`search`) et le site web trouvent un rapport par chaque mot de la recherche dans son titre
tel qu'il est affiché, dans son nom ou dans un mot-clé, sans tenir compte de la casse, des
espaces ni de la ponctuation (`Report::matches`) : ainsi `VDE 0100 600` trouve le rapport
de vérification par `DIN VDE 0100-600`.

Les rapports qui dépendent du projet viennent de `reg.report_source(|prj, _steps| …)` : une fonction qui les donne pour le projet demandé, listés après les rapports fixes par `Plugins::reports_of(&prj)` (et trouvés par `Plugins::report_of`) dans le volet *Rapports*, `list_reports`, `report --kind`, les pages de rapport, les blocs de rapports et le site web. Un nom qu'un rapport fixe porte déjà est omis. Le plugin intégré `project_reports` publie ainsi les définitions de rapport du projet (`forms.report_defs`, feuille de route 3.20) : `define_report` en enregistre une, `list_report_definitions` les liste et `delete_report` en supprime une ; une définition s'exécute sur le projet pour lequel elle est demandée, sa table suit donc chaque changement de la définition. Un plugin externe les offre avec `"report_source": true` dans sa réponse à `describe` : l'hôte demande alors `list_reports`.

Une définition de rapport peut se terminer par une étape de code (`ReportDef::code`) : `reg.report_step(name, title, |prj, an, table| …)` reçoit la table de la définition et donne la table affichée, pour ce que les formats ne peuvent pas exprimer (schémas, calculs). La source de rapports de `project_reports` reçoit les étapes de tous les plugins activés (`reg.report_source(|prj, steps| …)`), si bien que l'étape d'un plugin quelconque sert les définitions de chaque projet ; une définition qui nomme une étape qu'aucun plugin activé n'a, ou dont l'étape échoue, donne une table qui le dit (`Table::failed` : ses blocs de rapports gardent leurs pages), jamais la table sans l'étape. Une ligne avec plus de valeurs que de colonnes est refusée, une ligne plus courte est complétée. `list_report_steps` liste les étapes. Un plugin externe les déclare avec `report_steps` dans sa réponse à `describe` et répond à la requête `report_step`.

Une étape enregistrée avec `reg.report_step` lit tout, si bien que la définition qui la nomme est recalculée à chaque analyse. `reg.report_step_reads(name, title, &[Area::…], |rd, table| …)` déclare ce que l'étape lit : elle reçoit la table et un `Reader` de ces zones (`Layout`, `Parts`, `Pages`, `Rest`, `Netlist`, `Open`, `Connections`, `Index`, `Ends`, `Forms`, `Template`, `Info`, `Printing`, `Routing`, `Field`, `Wiring`, `OpenWires`, `DuctFill`, `Issues`), et la table de la définition est conservée tant que les zones de la définition, celles de l'étape et la définition restent inchangées. Chaque enregistrement d'une étape est un autre pour les requêtes, si bien qu'un plugin rechargé ne sert jamais une table de son étape d'avant. `list_report_steps` donne les zones d'une telle étape dans `reads`. Un plugin externe les déclare avec `reads` d'une étape dans `report_steps` (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`, comme pour les rapports) : la requête `report_step` porte alors le projet avec ces zones seulement ; sans `reads`, ou avec un nom que l'hôte ne connaît pas, l'étape lit tout. Une définition avec une étape et rien d'autre (ni colonnes, ni formats, ni ligne de total) ne liste aucun objet : l'étape fait toute la table, et seuls les domaines de l'étape sont lus. Les rapports intégrés que les formats ne donnent pas fonctionnent ainsi ; leurs fonctions sont des étapes aux noms des rapports (`short_circuit`, `cable_diagram`), que les définitions d'un projet peuvent nommer aussi.

Les tables des rapports sont des requêtes (`openecraft_core::report_queries`) : elles sont conservées tant que le projet et la langue restent inchangés. Un rapport ajouté avec `reg.report(…)` lit tout, sa table est donc recalculée à chaque analyse, comme avant. Un rapport peut déclarer ce qu'il lit : `reg.report(…).reads(&[Area::Pages, Area::Rest, Area::Netlist], stamp, |rd| …)` (ou `Report::reads` et `Report::areas` d'un rapport intégré) donne une fonction d'un `Reader`, dont `view(&[Area::Pages, Area::Rest])` livre le projet avec ces seules zones (le reste est vide) et dont `netlist()`, `open()`, `connections()`, `index()`, `ends()`, `routing()` (le cheminement 3D), `field()` (le plan de terrain), `wiring()` (le câblage virtuel de l'implantation), `open_wires()` (les liaisons qu'il n'a pas pu cheminer), `duct_fill()` (les taux de remplissage des goulottes) et `issues()` (ce que les contrôles ont trouvé) livrent ce que l'analyse a dérivé ; sa table est alors conservée tant que ces zones, la langue et le `stamp` facultatif (un nombre pour ce que le rapport lit en plus, comme les modèles d'appareils de la simulation) ne changent pas. La lecture d'une zone non déclarée est signalée par `Analysis::reports_undeclared` ; les tests des rapports vérifient qu'il n'y en a aucune. Un rapport dont les fonctions sont refaites pour chaque projet (une source de rapports) fixe `Report::key`, un nombre pour ce qu'il calcule : les requêtes le reconnaissent alors à ce nombre au lieu des adresses de ses fonctions, et sa table est conservée d'une analyse à l'autre. Une définition de rapport sans étape de code déclare ainsi ce qu'elle lit : `Area::Pages`, `Area::Rest` et `Area::Info`, plus les zones de l'analyse que prend sa racine (`Area::Netlist` pour les réseaux et les voies d'automate, `Area::Open` pour les flexibles et les tubes, `Area::Index` pour les boucles CCP, `Area::Index` et `Area::Connections` pour les repères et les points de connexion, `Area::Connections` pour les liaisons, les bornes, les broches de connecteur et les âmes de câble, `Area::Routing` pour les cheminements et les faisceaux, `Area::Field` pour les câbles de terrain, `Area::Netlist` et `Area::Open` pour les borniers, aucune pour les éléments de bornier ; la liaison équipotentielle ne lit que le projet) ; sa clé est la définition elle-même, si bien que modifier une autre définition ou un cartouche conserve sa table. Son `stamp` est celui des paramètres de cet ordinateur (`settings::stamp`), qu'un format peut montrer. Une définition avec une étape de code qui déclare ce qu'elle lit y ajoute les zones de l'étape, et son enregistrement à la clé ; avec une autre, elle lit tout. Une table en échec (un plugin sans réponse à temps, une erreur) n'est pas conservée : l'analyse suivante redemande. Les rapports intégrés portés de `project_reports` s'exécutent à partir de définitions de rapport livrées avec le programme (`report_def::shipped` : la liste d'affectation API, la liste des tubes / tuyauteries, la vue d'ensemble des boucles CCP, les plans de raccordement des bornes, des broches, des appareils et des câbles, les listes de cheminement et de faisceaux, la vue d'ensemble des borniers et l'alignement des bornes), déclarent ce qu'ils lisent comme les définitions d'un projet et gardent leurs noms : une définition d'un projet portant l'un d'eux est refusée, sous un autre nom elle peut montrer les mêmes lignes. Les contrôles sont des requêtes de la même façon : `reg.check(…)` lit tout et s'exécute à chaque analyse ; `reg.check(…).check_reads(&[Area::Pages, Area::Rest, Area::Netlist], |rd| …)` (ou `Check::reading` d'un contrôle intégré) trouve les messages par le même `Reader`, et `Check::declared` compare à la place une partie du projet ; leurs messages sont conservés dans les `CheckQueries` de la `QueryDb` de la session tant que ce qu'ils lisent et la langue ne changent pas. `Area::Ends` (les extrémités de fils de l'analyse), `Area::Forms`, `Area::Template`, `Area::Info` (les informations du projet) et `Area::Printing` (les calques et les révisions avec lesquels une page est imprimée, et la révision depuis laquelle les modifications sont marquées) servent aux rapports comme aux contrôles. `Area::Issues` est réservée aux rapports : les messages n'existent qu'après les contrôles, un rapport qui les lit est donc redemandé quand ils changent. La lecture d'une zone qu'un contrôle n'a pas déclarée est signalée par `CheckQueries::undeclared`. Une entrée du registre est l'unité de la requête ; aucune interface ne garde son propre cache à côté. Un rapport d'un plugin externe déclare ce qu'il lit avec `reads` dans son entrée de `describe` : une liste de `layout`, `parts`, `pages` et `rest`, ou de l'analyse `connections` et `nets` ([Connexions et réseaux dans les requêtes](#connexions-et-réseaux-dans-les-requêtes)). La requête `report` porte alors le projet avec ces seules zones, et la table est conservée tant qu'elles ne changent pas ; sans `reads`, ou avec un nom que l'hôte ne connaît pas, le rapport lit tout. Un plugin externe n'a pas de `stamp`. Un contrôle d'un plugin externe déclare ce qu'il lit de la même façon, avec `reads` dans son entrée de `describe` : la requête `check` porte alors le projet avec ces seules zones, et ses messages sont conservés tant qu'elles ne changent pas.

Les textes donnés comme `&'static str` sont des entrées anglaises du catalogue (`tr_const!`,
voir AGENTS.md) et sont affichés traduits. Les messages d'un contrôle portent soit un texte
fini (`Issue::plain`) soit, comme les contrôles intégrés, une entrée du catalogue avec ses
arguments
(`openecraft_core::issue!(Severity::Warning, target, "Cable {} defined {} times", tag, n)`),
que `Issue::message()` rend dans la langue courante ; l'outil `check` donne le modèle
comme `key` à côté du message.

Un **schéma de codes lettres** dit comment s'écrivent les lettres des repères
d'appareil : le code de chaque classe d'objets de
`openecraft_core::letter_codes::CLASSES` (`relay`, `contactor`, `fuse`, `motor`,
`cable`, …), d'autres codes acceptés après `|` :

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

Un projet qui choisit le schéma (*Gestion des identificateurs de structure › Codes
lettres*, `letter_schemes`) l'enregistre avec ses codes, de sorte qu'il reste
lisible sans le plugin : les nouveaux appareils reçoivent le premier code de leur
classe, la vérification *Codes lettres des repères d'appareil* signale les repères dont
les lettres ne correspondent à aucun des codes (un niveau plus grossier ou plus fin
compte, `Q` et `QAA` conviennent à `QA`), et la conversion les renomme. Une classe sans
code garde les lettres du symbole (seulement la première avec `one_letter`). Les
schémas intégrés (IEC 81346-2:2009 à une ou deux lettres, IEC 81346-2:2019, DIN
40719-2) sont des entrées du plugin `structure` ; `letter_schemes` avec `codes`
liste les classes.

Un schéma peut apporter ses propres classes (`classes`, clé → titre) avec leurs codes :
les appareils les reçoivent comme les classes intégrées, par la classe qui leur est
attribuée (propriété `device.letter_class`), par un symbole utilisateur ou par le groupe
de produits de leur article ; la vérification signale un appareil d'une classe que le
projet ne connaît pas.

Un **schéma de numérotation** indique les segments des numéros d'élément des symboles ou
des définitions de fonction du projet (`kind` : `symbol` ou `function_definition`) :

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

`list_numbering_schemes` liste les schémas des plugins sous `offered`, et
`set_numbering_scheme` avec `kind` et `scheme` (le nom) en copie un dans le projet, qui
n'a alors plus besoin du plugin. Le segment `points` est comparé aux points de connexion
de l'élément. Un schéma d'un autre type, sans segments, avec deux segments de même clé ou
avec un pas de 0 fait refuser le plugin.

Une **vue** est un navigateur ou une liste d'objets sous forme de définition : les objets
d'un type (`root`, les appareils pour l'instant) que `filter` garde, groupés niveau par
niveau, avec un texte par colonne. Elle n'est faite que de données ; l'hôte l'évalue :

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

Un niveau groupe selon la structure (`LevelKey::Structure`, en JSON
`{"by": "structure"}`), selon le type (`{"by": "type"}`) ou selon la valeur d'un format
(`{"by": {"format": "…"}}`) ; sans niveaux, la vue est une liste. `leaf` est le titre d'un
objet sous forme de format, `sorts` donnent l'ordre, et chacune des `inputs` est un texte
qui garde les objets dont l'un de ses formats (`of`) le contient. Le plugin intégré
`project_views` apporte `devices_by_structure` et `devices_by_type`, pour les pages
`pages` et `pages_by_structure` (niveaux `section`, `page_tree` et `panel_layout`), le tableau `page_list`, ainsi que `connections` et `cables` (les câbles aussi par `structure` : `cables_by_structure`). La
racine `wire_unit` liste les unités de numérotation des liaisons, issues de l'analyse ; une unité est
l'objet `wire:<id>` de son premier fil et ses formats lisent `wire.number`, `wire.points`,
`wire.name`, `wire.source`, `wire.target` (les appareils de sa première liaison), `wire.potential`, `wire.color`, `wire.cross_section`, `wire.class`, `wire.cable` et `wire.page`. Les vues `messages` (racine `issue` : les messages de la vérification par la catégorie de
leur contrôle, chacun l'objet `issue:<key>` de son constat ; noms `issue.severity`, `issue.check`,
`issue.message`, `issue.code`, `issue.page`, `issue.object`, `issue.category`, `issue.accepted`) et `comments`
(racine `comment` : les commentaires de la revue, `comment:<id>` ; noms `comment.number`, `comment.status`,
`comment.page`, `comment.author`, `comment.date`, `comment.text`, `comment.done`) sont ce que montrent le volet
Messages et la liste du volet Révision. Les vues `plc` (racine `plc_point` : les canaux des cartes API, aussi ceux
sans symbole, par station et châssis, et une ligne pour une carte sans canaux ; noms `channel.card`, `channel.address`, `channel.name`, `channel.terminal`, `channel.kind`,
`channel.text`, `channel.connected`, `channel.location`, `channel.placed`, `channel.symbolic`, `channel.station`, `channel.rack`, `channel.type` ; `plc_by_type` les groupe par type de carte), `terminal_strips` (racine
`strip_terminal` : bornes et bornes de réserve ; `strip.tag`, `strip.terminal`, `strip.spare`) et `plugs` (racine
`plug_contact` : broches et broches inutilisées des articles de connecteur ; `plug.tag`, `plug.pin`,
`plug.connected`, `plug.placed`) sont celles des volets API et Borniers / connecteurs, `plug_sides` (racine `plug_side` : une ligne par côté d'une broche ; `plug.tag`, `plug.pin`, `plug.side`, `plug.housing`, `plug.contacts`, `plug.connected`,
`plug.potential`, `plug.core`, `plug.function_text`, `plug.location`, `plug.counterpart`, `plug.placed`) est la liste de ce volet et donne ses colonnes à la fenêtre des connecteurs, des formules comme un `filter` pouvant lire ces noms d'un objet (`plug.side = "female" and plug.placed`), et `unplaced` (racine
`unplaced` : canaux libres, fonctions des articles et potentiels définis sans symbole ; `unplaced.kind`,
`unplaced.device`, `unplaced.title`, `unplaced.label`, `unplaced.symbol`) celle du volet Non placés et du centre
d'insertion ; `harness_items` (racine `harness_item` : chaque faisceau avec ses connecteurs, fils, protections, fixations et articles ; `harness.tag`, `harness.kind`, `harness.name`, `harness.text`, `harness.part`, `harness.location`, `harness.number`, `harness.color`,
`harness.cross_section`, `harness.length`, `harness.count`) est celle du navigateur de faisceaux, ses lignes sont les objets `place:harness_<kind>:<tag>:<designation>` ; chacune de leurs lignes est
l'objet `place:<kind>:<tag>:<designation>`, le même avant et après son placement. Un projet garde ses
propres vues (`forms.view_defs`), que `define_view` enregistre et que `delete_view`
supprime ; renommer une propriété réécrit leurs formats qui la lisent. `Plugins::views_of(&prj)` liste les vues des plugins, puis celles du projet
(`Plugins::view_of` en trouve une par son nom) ; un nom déjà listé est omis. `list_views`
les liste et `run_view` affiche un groupe d'une vue : les groupes qu'il contient, chacun
avec son `path` et son nombre d'objets, et les objets directement dedans (à partir de
`offset`, au plus `limit`). Un `path` donné comme `group` affiche ce groupe. Un plugin
externe les déclare avec `views` dans sa réponse à `describe`. Une vue marquée
`working_section` est une section de travail du projet (`openecraft_core::working_sections`) :
un exporteur qui prend le paramètre `exporters::WORKING_SECTION` et demande ses pages à
`exporters::selected_pages` peut être limité à une section.

Un **modèle d'appareil** dit à la simulation ce qu'est un symbole placé dans le circuit :
les chemins entre ses points de connexion (contacts, charges, sources) et ce qui actionne
son appareil. C'est une fonction du symbole placé vers sa `Shape`, `None` pour un symbole
qu'il ne connaît pas :

```rust
use openecraft_api::DeviceModel;
use openecraft_core::parts::FnKind;
use openecraft_core::simulation::{Drive, Path, Shape};

reg.device_model(DeviceModel::new("beacons", "Beacons of company X", |_, symbol, _| {
    let lamp = Shape::new(FnKind::Signal, vec![Path::Load { a: 0, b: 1 }], Drive::None);
    (symbol.sym == "x_beacon").then(|| Shape { power: Some(12.0), voltage: Some(24.0), ..lamp })
}));
```

La simulation interroge d'abord le modèle enregistré en dernier, de sorte qu'un plugin
peut remplacer ce qu'un modèle intégré fait d'un symbole (plugin `simulation` :
`contacts`, `switches`, `protective_devices`, `loads`, `sources`, `passing_devices`).
`power` (W) et `voltage` (V) valent là où le projet n'a pas de données de l'appareil. La
commande `simulate`, la vérification *Scénarios de simulation*, les rapports de la
simulation et l'outil `simulation_step` construisent le circuit avec les modèles de tous
les plugins activés.

## Plugins externes

Un plugin externe est un programme dans n'importe quel langage, dans un dossier à lui :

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

`plugin.json` peut aussi indiquer `"graphics": false` : aucune entrée du plugin ne lit les dessins des pages, sauf si elle indique le contraire (`graphics` de `describe`, plus bas).

Les dossiers contenant des dossiers de plugins sont donnés dans la variable d'environnement
`OPENECRAFT_PLUGINS` (séparés comme `PATH`) pour l'éditeur et la ligne de commande, ou avec
`openecraft-cli --plugins <folder>`. Les plugins qui sont des programmes ne sont
pas disponibles dans le navigateur, les [plugins WASM](#plugins-wasm) le sont.

### Installer, mettre à jour et désinstaller

`openecraft-cli plugin install` place un plugin externe dans le dossier des plugins installés, que l'éditeur et la ligne
de commande chargent à chaque démarrage :

```bash
openecraft-cli plugin install https://github.com/owner/repo/my_plugin
openecraft-cli plugin list --check true
openecraft-cli plugin update my_plugin
openecraft-cli plugin uninstall my_plugin
```

- **Source.** Un dépôt Git (`https://`, `ssh://`, `git@host:…` ou un chemin sur cet ordinateur), un dossier ou une
  archive ZIP (`https://….zip` ou un fichier). Un dossier du dépôt suit son nom sur GitHub, ou `.git/` ; sinon,
  indiquez-le avec `--folder`. git doit être installé pour un dépôt.
- **Version.** D'un dépôt, le tag de la version la plus élevée est installé (`v1.2.3` ou `1.2.3`, sans les préversions
  comme `v2.0-beta`), et sans de tels tags la branche par défaut ; `--version <tag>` choisit un tag. `plugin update`
  prend le suivant plus élevé, sans identifiant pour tous les plugins ; `--check true` demande seulement. Un dossier ou
  une archive est plus récent quand la `version` de son `plugin.json` diffère.
- **Sécurité.** L'installation ne lance rien du plugin : ses fichiers sont copiés, sans hooks ni sous-modules, et son
  `plugin.json` est lu. Dès que vous lui faites confiance ([Confiance](#confiance)), il est chargé : un programme
  s'exécute avec les droits de l'utilisateur, un [plugin WASM](#plugins-wasm) dans un bac à sable. Un identifiant qui n'est pas en snake_case, un chemin qui sort de la source, un lien
  symbolique et une adresse avec mot de passe sont refusés. Un agent IA (MCP) peut lister les plugins installés, pas les
  modifier.
- **Fichiers.** Une mise à jour remplace tout le dossier du plugin : il ne doit pas y garder ses propres données. Le
  dossier est `plugins` dans le dossier de données de cet ordinateur (Windows : `%LOCALAPPDATA%\OpenECraft\data`), ou
  celui de la variable d'environnement `OPENECRAFT_INSTALLED_PLUGINS`.

Les outils s'appellent aussi `plugin_install`, `plugin_list`, `plugin_update`, `plugin_uninstall` et `plugin_trust`.

Le volet Plugins de l'éditeur fait de même : saisissez la source et choisissez Installer, Rechercher des mises à jour affiche un bouton pour chaque version plus récente, et Désinstaller retire un plugin. Un plugin qui vient d'être installé démarre avec Charger le plugin ou au prochain démarrage ; la mise à jour d'un plugin chargé charge aussitôt la nouvelle version.

### Confiance

Un plugin externe qui est un programme a tous vos droits : il peut lire, modifier et envoyer tous les fichiers auxquels vous
avez accès. La ligne de commande ne charge donc aucun plugin externe avant que vous ayez dit que vous lui faites confiance. D'ici là, un
message nomme le plugin, et tout le reste fonctionne comme d'habitude :

```bash
openecraft-cli plugin trust my_plugin
openecraft-cli plugin trust my_plugin --digest <digest>
openecraft-cli plugin trust my_plugin --digest <digest> --decline
```

La première ligne montre le plugin sans le lancer : qui il nomme comme auteur, d'où il vient, la ligne de commande qu'il
lance, ce qu'il peut faire, la clé qui l'a signé et son condensat. La deuxième fait confiance à ces fichiers, la troisième les
refuse ; un plugin refusé n'est plus demandé. La réponse se change de la même façon. Un
[plugin WASM](#plugins-wasm) a aussi besoin d'une réponse, mais il ne lance aucun programme : il s'exécute dans un bac à sable
sans fichiers ni réseau, et la question montre quelles `capabilities` il déclare : lire le projet ouvert, le modifier aussi, ou
ni l'un ni l'autre.

- **La réponse vaut pour le condensat**, donc pour les noms et les contenus de tous les fichiers : après une mise à jour ou
  toute autre modification, la ligne de commande demande de nouveau.
- **`--plugins <folder>`** compte comme la réponse pour cette seule commande, ce qui convient à un plugin que vous développez.
  Les dossiers de `OPENECRAFT_PLUGINS` et les plugins installés ont besoin d'une réponse.
- **Où elle est gardée :** dans `trusted-plugins.json` du dossier de données de cet ordinateur, jamais dans un projet.
- **Un agent IA (MCP)** ne peut ni répondre ni nommer un fichier des dossiers des plugins ou le fichier des réponses, quoi que
  dise `OPENECRAFT_MCP_ROOT`. Un agent qui exécute lui-même des commandes sur cet ordinateur n'est pas retenu par cela.

L'éditeur demande dans une fenêtre, à son démarrage ou quand vous chargez un plugin, avec les mêmes indications ; ses boutons
n'acceptent un clic qu'après une seconde. Les réponses sont dans le même fichier : un plugin approuvé dans l'éditeur
fonctionne aussi en ligne de commande. Le volet Plugins liste les plugins non lancés : **Répondre…** rouvre la question, même
après un non, et **Ne plus faire confiance** retire un plugin chargé. L'assistant IA et les autres agents reliés à l'éditeur ne
peuvent ni répondre à la question ni l'ouvrir.

### Versions de l'API

`api` dans `plugin.json` est la version d'API la plus basse avec laquelle le plugin fonctionne, `api_max` (facultatif) la
plus haute qu'il prend en charge : `"api": 1, "api_max": 2`. Un hôte hors de cette plage refuse le plugin à
l'installation, à la mise à jour et au chargement, avec un message qui nomme la plage ; la version installée avant une
mise à jour reste. Sans `api_max`, toute version ultérieure le charge.

| Version d'API | Changements |
| --- | --- |
| 2 | L'ordre, les niveaux et les blocs des bornes et des broches sont sur leurs symboles au lieu de `strips[].order`, `strips[].levels` et `plugs[].order` ; les lignes de `plugs` ont `mate`. Un projet renvoyé par un plugin écrit pour l'API 1 est converti. |
| 1 | La première version |

Les ajouts qui ne changent rien pour un plugin existant n'augmentent pas la version ; ils sont décrits avec les données qu'ils concernent.

### Signatures

`author` dans `plugin.json` nomme l'auteur du plugin ; ce n'est qu'une affirmation. Une signature montre que les fichiers
sont ceux que le propriétaire d'une clé a signés :

```bash
openecraft-cli plugin key company.key
openecraft-cli plugin sign my_plugin --key company.key
```

`plugin key` écrit une nouvelle clé secrète dans le fichier et répond avec la clé publique. Gardez la clé secrète hors du
plugin et de tout dépôt. `plugin sign` écrit `plugin.sig.json` dans le dossier du plugin : une signature Ed25519 sur les
noms et les contenus de tous ses fichiers. Signez en dernier, après chaque modification.
Dans un dépôt Git, c'est le dernier commit qui est signé, car c'est lui qui est installé : validez les modifications,
signez, puis validez `plugin.sig.json` et posez l'étiquette de version. Une copie de travail avec d'autres fins de ligne ou
des fichiers ignorés ne correspond pas elle-même à cette signature.

Un plugin dont les fichiers ne correspondent pas à sa signature n'est pas chargé, et un plugin signé dont les fichiers
changent pendant qu'il est chargé s'arrête jusqu'à son prochain chargement ; il ne doit donc pas écrire dans son propre
dossier. Les liens symboliques ne peuvent pas être signés. Une signature seule ne rend pas un plugin digne de confiance. Un agent IA
(MCP) ne peut ni créer de clés ni signer.

La première entrée de `run`, aussi pour une passerelle d'automate, est le programme. Donné par un chemin relatif
(`bin/tool`), il doit être un fichier du dossier du plugin, sinon le plugin n'est pas chargé ; `..` n'en fait pas sortir. Un
simple nom (`python3`) est cherché dans `PATH`, et un chemin absolu est pris tel quel : tous deux sont hors du plugin, sa
signature n'en dit donc rien. `plugin sign` refuse une ligne de commande avec un chemin relatif qui contient `..`.

### Plugins d'une entreprise

Une entreprise choisit des plugins pour tous ses ordinateurs dans le fichier `plugins.json`, à côté du fichier de réglages que
nomme `OPENECRAFT_COMPANY_SETTINGS`. Ils sont installés et démarrent sans question :

```json
{
  "plugins": [
    { "id": "house_rules", "source": "https://github.com/acme/openecraft-plugins", "folder": "house_rules", "version": "1.4" },
    { "id": "sap_export", "source": "plugins/sap_export", "digest": "<digest>" }
  ],
  "keys": [{ "name": "ACME", "key": "<public key>" }]
}
```

- **`digest`** désigne exactement ces fichiers ; `plugin trust <id>` montre le condensat d'un plugin installé. Sans lui, une entrée
  a besoin de la `version` exacte de son `plugin.json` et de la signature d'une des `keys`. D'un dépôt, c'est l'étiquette de cette
  version (`1.4` ou `v1.4`) qui est installée.
- **`source`** est ce que prend `plugin install`, ou un chemin à partir du dossier du fichier. Sans elle, le plugin peut démarrer,
  mais n'est pas installé de lui-même.
- **L'entreprise décide :** une autre version d'un plugin nommé ici est refusée, même signée, et la réponse de l'utilisateur ne
  compte pas pour lui. Un plugin signé avec une des `keys` démarre sur chaque ordinateur, même s'il n'est pas nommé.
  Il en va de même pour un plugin WASM chargé depuis un fichier ZIP, même conservé d'une session précédente :
  si sa clé est retirée ou si l'entreprise ne le nomme plus, une question est posée au démarrage suivant et il ne s'exécute pas avant votre accord.
- **Quand il est installé :** l'éditeur le fait à côté de la fenêtre après son démarrage, la ligne de commande avant une commande
  qui utilise des plugins. Un plugin impossible à obtenir en une minute donne un message ; ce qui est installé reste.
- **Quand le fichier ne peut pas être lu** (le dossier est absent ou une entrée est fausse), rien n'en compte : un message le dit, et
  une question est posée pour ses plugins comme pour les autres.
- **Qui peut le modifier** dépend des droits sur le dossier : qui peut écrire ce fichier peut lancer des programmes sur chaque
  ordinateur. Les agents IA (MCP) ne peuvent pas le nommer, et un projet ne peut pas contenir de telles entrées.

### Protocole

Pour chaque requête, OpenECraft démarre le programme (`run`, dans le dossier du plugin),
écrit un objet JSON sur son stdin et lit un objet JSON sur son stdout, tous deux en UTF-8
(`LC_MESSAGES` contient la langue de l'éditeur, par exemple `de` ; Python est démarré avec `PYTHONUTF8=1` et `PYTHONIOENCODING=utf-8` ; là où `python3` n'est
pas installé, comme sous Windows, `python` est démarré à la place). Chaque requête
a `"api": 2`, une `method` et `lang`, le code de la langue dans laquelle l'hôte écrit ses textes (`en`, `de`, `fr`, …), pour les textes qu'un plugin écrit dans la langue de l'utilisateur. Une réponse `{"error": "message"}` (ou un code de sortie non
nul, avec le message sur stderr) est une erreur. Une réponse d'erreur peut nommer le type de l'erreur par un `code` facultatif, l'un des codes de la [ligne de commande](command-line.md#codes-derreur-et-fichier-journal) (`{"error": "No pump P9", "code": "not_found"}`) ; l'hôte le transmet à la ligne de commande, au serveur MCP et à l'éditeur, et un code inconnu ou absent vaut `failed`. Un plugin Rust le nomme avec `openecraft_api::coded(ErrorKind::NotFound, message)`, une interface le lit avec `openecraft_api::kind_of` ; `API_VERSION` ne change pas. `project` est le projet tel qu'il est dans
un fichier `.oec`. Un programme qui n'a pas répondu après 5 minutes est arrêté et la requête
échoue. Un programme s'exécute avec les droits de l'utilisateur, un [plugin WASM](#plugins-wasm) dans un bac à sable : ne chargez que des
dossiers de plugins auxquels vous faites confiance.

Les requêtes comprennent aussi `project_features`, un tableau annonçant ce que le modèle de
l'hôte en cours d'exécution prend en charge (`PROJECT_FEATURES` dans `openecraft-api`) ;
chaque entrée y est décrite avec les données qu'elle concerne, par exemple
`directional_pin_contacts`, `explicit_wire_junctions`,
`directed_junction_paths`, `fluid_port_roles`, `wire_hide_labels` et
`scoped_connections` ; avec `simulation_scenarios`, le projet conserve les scénarios de la
simulation (`simulation.scenarios`). Les importateurs peuvent exiger des fonctionnalités avant de renvoyer
un projet modifié ; utiliser une CLI séparée et plus récente ne donne pas ces
fonctionnalités à un éditeur plus ancien.

| Requête | Réponse |
| --- | --- |
| `{"method": "describe"}` | `{"commands": [{"name", "help", "params": [{"name", "kind", "required", "help"}], "effect", "needs_project", "graphics", "right"}], "checks": [{"name", "title", "explanation", "scope", "pages", "reads": ["…"], "graphics", "trade"}], "reports": [{"name", "title", "keywords": ["…"], "reads": ["…"], "graphics"}], "exporters": [{"name", "title", "extension", "params", "accepts", "own_languages", "graphics"}], "importers": [{"name", "title", "extensions": ["…"], "params", "notes"}], "mergers": [{"name", "title", "extensions": ["…"], "params"}], "letter_schemes": [{"name", "title", "description", "codes": {"<class>": "QA\|FC"}, "classes": {"<class>": "<title>"}, "one_letter"}], "numbering_schemes": [{"name", "title", "description", "kind": "symbol", "segments": [{"key", "name", "step"}]}], "views": [{"name", "title", "root": "device", "filter", "levels": [{"by"}], "leaf", "sorts": [{"format", "descending"}], "columns": [{"header", "format", "width"}], "inputs": [{"name", "label", "of": ["…"]}]}], "prompts": [{"name", "title", "help", "params", "graphics"}], "device_models": [{"name", "title", "symbols": ["…"], "kind", "drive", "latching", "paths": [{"type", "a", "b"}], "power", "voltage"}], "ribbon": [{"command", "title", "group"}], "panes": [{"name", "title", "help"}], "symbols": [<user symbol>], "events": ["changed", {"event": "changed", "areas": ["…"], "kinds": ["…"], "objects": ["…"], "interval", "edits", "own"}], "report_source", "report_steps": [{"name", "title", "reads": ["…"]}], "translators": [{"name", "title", "help"}], "gallery": [{"key", "name", "description", "class", "format"}], "record_kinds": [{"name", "title", "version", "fields": {"<name>": {"title", "type", "merge"}}}], "operations": [{"name", "title", "help", "params", "effect", "graphics", "right", "changes": ["…"]}], "property_editors": [{"name", "title", "keys": ["…"], "dialog", "graphics"}], "before_removal": [{"name", "title", "kinds": ["…"], "graphics"}], "plc_gateways": [{"name", "title", "run": ["…"], "params"}]}` (`report_source` : le plugin répond à `list_reports` ; `report_steps` : étapes de code de définitions de rapport, auxquelles répond `report_step` ; un hôte qui ne les connaît pas les ignore) (toutes les listes sont facultatives, les `params` des exportateurs et les `keywords` des rapports et le `scope` des contrôles aussi : `"local"` lorsque les constats ne dépendent que des objets demandés et de leurs voisins, `"global"` (par défaut) lorsqu'ils dépendent de tout le projet, comme les noms en double ; un hôte qui ne connaît pas `scope` l'ignore ; `explanation` d'un contrôle dit ce que signifient ses messages et comment les corriger, affiché avec chaque message dans le volet Messages et donné par les outils `check` et `list_checks` ; `notes` d'un importateur vaut `true` lorsque le plugin répond à `import_notes` ; les schémas de codes lettres et les vues ne sont que des données, aucune requête ne suit; `graphics` d'une commande, d'une vérification, d'un rapport, d'un exportateur ou d'un prompt vaut `false` pour un élément qui ne lit aucun dessin, voir plus bas; une vue que l'hôte ne peut pas évaluer, par exemple avec un format incorrect, fait refuser le plugin) |
| `{"method": "command", "name", "params": {…}, "project": {…}}` | `{"result": <any JSON>, "project": {…}}` – `project` seulement si la commande l'a modifié |
| `{"method": "check", "name", "project"}` | `{"issues": [{"severity": "error" \| "warning" \| "info", "message", "page": <page index>, "item": <item id>, "objects": [<id>, …], "parts": ["<part number>", …], "discriminator", "fix": {"title", "command", "args"}}]}` – `page` / `item` / `objects` / `parts` / `discriminator` / `fix` facultatifs ; `page` seul désigne la page, une page que le projet n'a pas ne désigne rien. `objects` nomme d'autres objets du message et `discriminator` distingue les messages sur les mêmes objets : tous deux forment sa clé, par laquelle un message accepté est retrouvé (sans `discriminator`, le texte les distingue). `parts` donne les numéros des articles du projet concernés : l'arborescence des articles les marque et un clic sur un message sans page ouvre le premier. `fix` propose une correction rapide : la commande `command` des plugins avec ses `args`, proposée sous le nom `title` dans le volet Messages et donnée par l'outil `check`. Un contrôle qui déclare `"pages": true` dans `describe` est local et est interrogé avec `"pages": [<page index>, …]` par une exécution sur certaines pages, en une requête : il répond avec les messages de ces pages (l'hôte ne garde que ceux-là) |
| `{"method": "report", "name", "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page": <page index>, "item": <item id>}]}` – `targets` facultatif, un par ligne (`null` : aucun) : où mène la ligne, un lien sur la page de rapport et dans le PDF ; `item` facultatif, une page que le projet n'a pas ne mène nulle part |
| `{"method": "list_reports", "project"}` | `{"reports": [{"name", "title", "keywords": ["…"], "reads": ["…"]}]}` – demandé seulement à un plugin avec `"report_source": true` : les rapports qu'il offre pour ce projet, chacun exécuté avec `report` comme un rapport fixe ; un nom qu'un rapport fixe porte déjà, ou qui n'est pas en snake_case, est omis, et une erreur n'en liste aucun |
| `{"method": "report_step", "name", "headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths": [1.0], "sum_rows": 1, "not_summed": [<column>], "tag_columns": [<column>], "device_link_columns": [<column>], "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths", "sum_rows", "not_summed", "tag_columns", "device_link_columns"}` – demandé seulement à un plugin avec `report_steps` : la table d'une définition de rapport qui nomme l'étape, en-têtes traduits, `targets` un par ligne (`null` : aucun) ; la réponse est la table affichée, lue comme la réponse à `report` ; `widths` (largeurs relatives des colonnes), `sum_rows` (combien des dernières lignes sont des totaux et non des données), `not_summed` (colonnes dont la valeur n'y est pas une somme), `tag_columns` (colonnes de repères d'appareil) et `device_link_columns` (colonnes dont les repères mènent à leurs appareils) sont facultatifs : absents, ceux de la requête restent valables si les en-têtes sont les mêmes |
| `{"method": "pane", "name", "project"}` | comme `report` : le tableau que le panneau affiche |
| `{"method": "event", "event": "changed", "revision", "pages", "enclosures", "areas", "everything", "steps": [{"seq", "kind", "origin", "command"}], "objects": {"<change>": {"<object>": [<id>, …]}}}` | `{"commands": [{"command", "args"}]}` d'un plugin avec `edits`, sinon toute réponse ; une `error` est affichée, la modification reste |
| `{"method": "events", "event": "changed", "since", "events": [{"revision", "pages", "enclosures", "areas", "everything", "steps", "objects"}]}` | réponse quelconque ; une `error` vient avec l'événement suivant, et les événements sont renvoyés avec la requête suivante |
| `{"method": "before_removal", "name", "removed": {"<object>": [<id>, …]}, "project"}` | `{"refuse": "…"}` si les objets ne doivent pas être supprimés, toute autre réponse s'ils peuvent l'être |
| `{"method": "property_choices", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"choices": [{"value", "title"}]}`: les valeurs au choix ; `title` est affiché à la place de la valeur |
| `{"method": "property_form", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"title", "fields": […]}`: la boîte de dialogue d'un éditeur avec `"dialog": true` ; `fields` comme `params` d'une commande |
| `{"method": "property_value", "name", "objects": ["device:-K1"], "key", "value", "project", "fields": {…}}` | `{"value": "…"}`: la valeur que donnent les `fields` remplis de la boîte de dialogue ; une erreur reste dans la boîte de dialogue |
| `{"method": "apply", "name", "params": {…}, "project"}` | `{"records": [{"id", "kind", "fields": {…}}], "deleted_records": [<id>, …], "project": {…}, "result": <any JSON>}` – modifications d'enregistrements de ses types et, s'il a modifié davantage, le projet ; tout est facultatif |
| `{"method": "export", "name", "params": {…}, "project"}` | `{"content": "file content", "changed": [{"from", "to"}], "left_out": ["…"]}` (texte ; `changed` facultatif : les noms que le plugin a modifiés parce que la cible ne les accepte pas, comme le déclare `accepts` de `describe` (`{"extra": "_", "replacement": "_", "unicode", "max_len", "no_leading_digit", "collapse"}`) ; les interfaces les affichent ; `params` contient ce que l'interface a transmis : par convention `page`, le nom d'une page, et `file`, le nom du fichier ; `charset`, les caractères d'un profil d'exportation, à un exportateur avec `accepts` ; `languages`, à un exportateur avec `own_languages` : il traduit lui-même, donc quand des langues y sont nommées, le projet arrive tel qu'il est écrit et non dans la langue de l'export ; `left_out` (facultatif) dit en phrases ce qui manque au fichier, que les interfaces affichent aussi) |
| `{"method": "import", "name", "params": {…}, "data": "<base64>"}` | `{"project": {…}, "left_out": ["…"]}` – `data` est le contenu du fichier, encodé en base64 ; `left_out` (facultatif) dit en phrases ce que le fichier contient et que le projet ne contient pas ; un élément d'une page (ou une page) illisible est omis et y est aussi nommé, un projet illisible sans ses pages est refusé |
| `{"method": "import_notes", "name", "data": "<base64>"}` | `{"notes": ["…"]}` – demandé seulement à un importateur décrit avec `"notes": true` : ce qu'il faut savoir du fichier avant de l'importer, en phrases ; une phrase peut être suivie de lignes de détails (après `\n`), que l'éditeur liste en dessous |
| `{"method": "merge", "name", "params": {…}, "data": "<base64>"}` | `{"system": "…", "records": [{"kind": "device", "foreign": "…", "key": "…", "fields": {"description": "…", "part": "…"}, "source": {"<column>": "…"}}], "left_out": ["…"]}` – demandé seulement à un merger listé sous `mergers` ; `source` (facultatif) : les colonnes de l'enregistrement telles que le fichier les nomme, lues par un schéma d'importation ; `left_out` (facultatif) comme pour `import` ; un enregistrement dont le `kind` n'est pas `device` est listé comme ambigu et n'est pas importé |
| `{"method": "prompt", "name", "params": {…}, "project"}` | `{"text": "la requête pour le modèle"}` – demandé seulement pour une invite de `describe` |
| `{"method": "translate", "name", "lines": ["…"], "source", "target"}` | `{"translations": ["…", null]}` – demandé seulement pour un traducteur de `describe` : une traduction par ligne, dans l'ordre de `lines` (`null` : aucune) ; la requête contient les lignes et les codes de langue, jamais le projet |

Un bouton du ruban de `ribbon` est une donnée : la `command` du plugin qu'il lance (une
commande que le plugin décrit, sinon le plugin n'est pas chargé), son `title` (par défaut : le
nom de la commande) et son `group` (par défaut : le nom du plugin). L'éditeur montre les
boutons dans l'onglet Plugins du ruban ; `plugins` les liste. Aucune requête ne suit.

Un panneau de `panes` est un tableau du projet ouvert : son `name`, son `title` (par défaut :
le nom) et son `help` (ce qu'il montre). L'éditeur le montre dans Affichage › Panneaux ›
Panneaux de plugin et le redemande après chaque modification du projet (`pane`, répondu comme
`report`) ; `plugin_pane` le lit en ligne de commande et dans MCP. Un plugin intégré en ajoute
un avec `reg.pane(name, title, help, |prj| …)`.

Un symbole de `symbols` est un symbole utilisateur tel qu'un fichier de projet le stocke
(`UserSymbol` : `key`, `name`, `library`, `letter`, `prims`, …) ; sa clé commence par `user:`
et aucun autre plugin ne l'a. Une commande qui le nomme comme `symbol` (`place_symbol`) met la
définition dans la bibliothèque du projet dans la même étape, et Ajouter les symboles des
plugins dans l'onglet Plugins les ajoute tous, de sorte que le projet les dessine sans le
plugin. Le projet garde sa définition : ni une version ultérieure du plugin ni un symbole du
plugin sous une clé que le projet a ne la remplace ; choisissez donc des clés propres
(`user:<plugin>_…`). `plugins` liste leurs clés. Un plugin intégré en ajoute un avec `reg.symbol(…)`.

Un événement de `events` signale au plugin que le projet a changé : `changed` est le seul pour
l'instant (un autre nom empêche de charger le plugin). Il arrive une fois la modification
validée, un pour une étape, un lot ou une annulation, depuis l'éditeur, la ligne de commande et
MCP de la même façon, et un projet ouvert n'est pas une modification. Il nomme ce qui a changé,
jamais les valeurs : les identifiants cachés des `pages` et des `enclosures`, les autres `areas`
(`pages`, `layout` ou un champ du projet), ou `everything`. Il ne porte pas de projet, pour qu'un
événement coûte peu ; le plugin lit le projet avec sa commande suivante. Une erreur que le
plugin répond est affichée et la modification reste. L'éditeur n'attend pas le plugin : ce qui
change pendant qu'il travaille forme un seul événement ensuite. La ligne de commande et MCP
attendent. Un programme qui n'a pas répondu à un événement après 30 secondes est arrêté. Un plugin intégré ajoute un gestionnaire
avec `reg.on_change(name, |prj, event| …)`, qui lit le projet et ne peut pas le modifier.

Une entrée de `events` peut aussi être un objet, `{"event": "changed", "areas": ["layout"]}` :
le plugin n'est alors informé que de ces zones, `pages` (les identifiants des pages et la liste
des pages), `layout` (les identifiants des armoires et l'implantation) ou le nom d'un champ
(`devices`, `parts`, `structures` …), et ne reçoit aucun événement pour une modification sans
elles ; un événement `everything` arrive à chaque plugin. `steps` liste les étapes du journal
qui ont fait la modification, la plus ancienne d'abord : `kind` (`do`, `undo` ou `redo`),
`origin` (`editor`, `cli`, `mcp`, `plugin` ou `import`) et `command` (vide pour une
modification dans l'éditeur). Un plugin intégré s'abonne avec
`reg.on_change_of(name, Subscription::areas(&["layout"]), |prj, event| …)`. Un hôte plus ancien ne connaît pas la
forme objet et refuse tout le `describe` : un plugin qui l'utilise déclare `"api": 2` dans
`plugin.json`, afin qu'un hôte antérieur à l'API 2 indique qu'il faut un OpenECraft plus récent.
Un hôte plus ancien n'envoie pas de `steps` ; `API_VERSION` reste le même.

`objects` contient les identifiants des objets par type de modification, `created`, `changed`,
`moved` (un symbole placé ailleurs sur sa page, ou un objet déplacé vers une autre page) ou
`deleted`, et par type d'objet : `page`, `symbol`, `wire`, `text`, `shape`, `dimension`, `image`,
`ref_drawing`, `conn_def`, `cable_def`, `junction`, `structure_box`, `macro_box`, `region`,
`device` ou `record`. Un lot de 1 000 déplacements est un seul événement avec 1 000 identifiants. Lorsque
les étapes ont modifié des objets qu'elles ne nomment pas (la fusion d'un projet partagé, un
niveau de la structure renommé), l'événement indique `everything`. `kinds` et `objects` d'une
entrée de `events` abonnent à ces types de modification et d'objet (chacun vide pour tous) :
le plugin n'est informé que de leurs identifiants, et des `areas` qu'il nomme à côté ; un nom
mal écrit fait refuser le plugin. Sans `kinds` ni `objects`, l'événement garde tous ses
`objects`. Un plugin intégré s'abonne avec
`reg.on_change_of(name, Subscription::objects(&["moved"], &["symbol"]), |prj, event| …)`. Les objets
d'une page créée ou supprimée sont listés avec elle.

Une entrée de `events` avec `"interval": 2` (secondes, de 1 à 3 600) regroupe les événements : le
plugin reçoit au plus une requête `events` dans ce délai, avec les événements dans l'ordre. Dix
modifications rapides font une requête avec dix événements. Chaque étape a `seq`, son numéro dans
le journal ; `since` est la dernière étape que le plugin a reçue avant. Une requête qui échoue est
renvoyée avec les événements suivants et le même `since`, si bien qu'aucun n'est perdu ; son
erreur est affichée avec l'événement suivant. Plus de 200 événements en attente (les étapes que
le journal garde) deviennent un seul de `everything`. Quand le plugin est déchargé ou que le
programme se termine, ce qu'il a regroupé est envoyé aussitôt. Un hôte antérieur ignore
`interval` et envoie des requêtes `event`.

Une entrée de `events` avec `"edits": true` permet au plugin de répondre à un `event` par des
modifications : `{"commands": [{"command": "set_page", "args": {…}}]}`, les étapes de `batch`, scripts
enregistrés compris. Elles s'exécutent après la modification en une seule étape d'annulation d'origine `plugin`,
sur le projet tel qu'il est alors ; leurs `steps` nomment la cause, `cause` : le `plugin` et le `seq` de l'étape à
laquelle il a répondu (pour une étape d'un script enregistré, le `plugin` est sa commande `script_<name>`, avec le
`seq` 0 quand il a été appelé). Sans `edits`, une réponse n'a aucun effet. Les commandes ne s'exécutent pas quand
l'événement ne contient que des étapes annulées ou rétablies ou les modifications d'un autre utilisateur
ou programme (auxquelles répond son propre plugin), ni quand quelque chose a été annulé entre-temps. L'éditeur attend la
fin d'un glissement. Elles sont soumises aux droits de l'utilisateur et aux limites d'un script enregistré ; si l'une
échoue, toute la réponse est annulée et l'erreur affichée. Le plugin n'est pas informé des étapes qu'il a faites ainsi, sauf si
l'entrée indique `"own": true` ; après huit réponses successives les unes aux autres, les plugins sont
arrêtés avec un message. `edits` et `interval` s'excluent. Un plugin intégré ajoute un tel gestionnaire avec
`reg.on_change_edit(name, Subscription::default(), |prj, event| Ok(vec![…]))`. Un hôte antérieur ignore
`edits` et `own`.

Types de paramètres : `str`, `int`, `num`, `bool`, `ids` (liste d'identifiants d'éléments),
`points` (liste de `[x, y]` en mm), `object` (objet JSON), `list` (tableau JSON ; un hôte
antérieur ne le connaît pas). `required` vaut `true` par défaut. Un paramètre
peut aussi déclarer `values` (l'ensemble fixe qu'un texte peut prendre),
`minimum` et `maximum` (d'un nombre) et un `default` ; l'hôte les vérifie et
les montre dans le JSON Schema de l'outil (`enum`, `minimum`, `maximum`,
`default`). `file` indique si un paramètre `str` nomme un fichier ou un dossier : le
serveur MCP garde un tel fichier dans `OPENECRAFT_MCP_ROOT` et lit un chemin relatif à
partir de là. Sans `file`, il se fie au nom du paramètre (`path`, `output`, `folder`,
`target`, `base`, `template`, …) ; déclarez donc `"file": true` pour un fichier sous un
autre nom et `"file": false` pour un texte qui en porte seulement le nom. Un hôte
antérieur ignore `file`.

Un nombre hors de la plage d'un flottant de 32 bits (environ ±3.4e38) est refusé, à toute profondeur
d'un paramètre : la plupart des champs d'un projet ne pourraient pas le contenir. De même, à toute
profondeur aussi, un nombre absurde sous un nom qui dit ce qu'il mesure : plus de 1 000 000 pour
`count`, `columns` et `rows`, plus de 1 000 000 000 pour `start` et `step`, au-delà de ±10 000 000
pour les tailles et les distances (`width`, `length`, `distance`, …) et au-delà de ±10 000 000 000
pour les positions (`x`, `y`, `z`, `points`, …). Un paramètre numérique qui déclare un `maximum`
n'a que celui-là.

Un modèle d'appareil de `device_models` est fait de données : les `symbols` (clés) qu'il
représente, le `kind` de la fonction comme dans les articles (`Coil`, `Signal`, `No`, …),
le `drive` (`none`, `hand`, `sensor`, `overload`, `protection` ou `coil` : ses charges
sont la bobine qui actionne l'appareil), `latching` pour un appareil actionné à la main
qui reste où il a été mis, et les `paths` entre points de connexion, chacun donné par son
indice ou sa désignation : `{"type": "pole", "a": "13", "b": "14", "closes": true}` (un
contact, fermé tant que l'appareil est activé, avec `"closes": false` tant qu'il est
désactivé), `{"type": "link", "a", "b"}` (toujours conducteur),
`{"type": "load", "a", "b"}`, `{"type": "source", "plus", "minus"}` et
`{"type": "diode", "anode", "cathode"}` (conducteur de l'anode vers la cathode
seulement). `power` (W) et `voltage` (V) valent là où le projet n'a pas de données de
l'appareil. Un symbole dont le
modèle ne trouve pas les points de connexion est laissé aux autres modèles ; aucune
requête ne suit.

Une commande qui répond par une erreur laisse le projet inchangé, dans l'éditeur et le
serveur MCP aussi.

Les identifiants de structure sont sous forme de texte dans `project.structures` (`entries` par aspect, comme dans un fichier modèle de structure), sans les identifiants cachés de leurs niveaux. L'hôte reporte les identifiants sur le projet que renvoie une commande, par aspect et identifiant ; un projet renvoyé avec des lignes `segments` fonctionne aussi. Une entrée peut avoir une `sort_key`, la place manuelle de l'identifiant parmi ceux de son niveau (`move_structure`) : facultative, en caractères base 62 (`0-9A-Za-z`) ne finissant pas par `0`, comparée dans le simple ordre des octets (`"10"` vient avant `"2"`) ; les identifiants avec une clé viennent avant ceux sans clé, qui suivent par texte, et un niveau dont une clé enfreint ces règles reçoit de nouvelles clés à son prochain déplacement. Un plugin qui omet les clés garde l'ordre qu'avait l'hôte. Une entrée peut aussi avoir un `supplement`, le champ supplémentaire à côté de la description ; absent ou vide, il reste celui de l'hôte. Il en va de même des codes d'un aspect de page (`page_aspects[].entries[]`). `API_VERSION` reste inchangé.

Les appareils et les câbles sont nommés par leurs repères dans le projet que reçoit un plugin : un symbole, un fil, une définition de liaison ou de câble, une enveloppe, un élément de montage, une extrémité de faisceau, un accessoire de câble ou une table annexe contient le repère de son appareil ou de son câble (un point de connexion `tag:pin`), et les tables `devices`, `strips`, `plugs` et `plc_cards`, les poses des cheminements et les liaisons fluides sont indexées par repère. La forme par identifiant dans laquelle les fichiers de projet les enregistrent depuis le format 2026.12.27 (`{"id": 17}`, `~17`) n'atteint jamais un plugin ; les identifiants cachés restent dans `device_ids`. L'hôte lie les textes du projet que renvoie une commande aux appareils et câbles de ces repères. `API_VERSION` reste la même.

Le numéro d'une connexion est sur ses points de définition de liaison, `conn_defs[].number` (et `fixed`), la source. Pour les plugins écrits avant, l'hôte le met aussi sur chaque fil de la connexion dans le projet qu'il envoie, `wires[].number` (et `number_fixed: true` là où il est fixé à la main) : un miroir, non enregistré avec le projet. Un numéro de fil qu'une commande renvoie tel qu'elle l'a reçu ne change rien ; un numéro modifié devient celui de sa connexion, quel que soit le fil qui le porte (de plusieurs fils modifiés d'une connexion, le dernier) ; un numéro vide n'en retire aucun. `API_VERSION` reste inchangé.

L'ordre des bornes d'un bornier et des broches d'un connecteur est sur leurs symboles, `pages[].symbols[].sort_key` (feuille de route 2.21) : une clé comme celles de `structures` ; un symbole sans clé se range par sa désignation parmi ceux qui en ont une. `strips[].order` et `plugs[].order` n'existent plus ; un projet par lequel répond un plugin écrit pour l'API 1 les voit changés en clés. `API_VERSION` vaut 2 à partir de ce changement. L'étage d'une borne d'un bloc à plusieurs étages est `pages[].symbols[].level` (2 à 9 ; absent : 1), et `block` l'identifiant caché de la borne sur le bloc de laquelle elle se trouve (absent : aucun) ; `strips[].levels` n'existe plus non plus et est changé de la même façon en étages et en blocs.

Blocs de rapports (feuille de route 2.33) : `report_blocks[].id` est l'identifiant caché d'un bloc et `pages[].report.block_id` le bloc auquel une page appartient ; `pages[].report.block` contient toujours le nom de ce bloc. Un plugin qui ne connaît que les noms continue de fonctionner : dans le projet avec lequel il répond, un `block` qu'il a changé pour le nom d'un autre bloc (ou vidé) l'emporte sur `block_id`, et un bloc écrit sans son `id` est celui de ce nom dans le projet envoyé. `API_VERSION` reste 2.

Les ponts d'un bornier sont des liaisons entre ses bornes, `strips[].links` (feuille de route 2.21) : chacune a les extrémités `a` et `b` (`symbol`, l'id du symbole de la borne, et `point`, l'id de son point de connexion, omis pour la borne entière) et `kind` (`PlugIn`, `Saddle`, `Wire` ou `Busbar`, omis pour `PlugIn`). Les bornes reliées par des liaisons forment un pont ; le numéro que montre `get_strip` est compté 1 … n dans l'ordre du bornier et n'est pas enregistré. `strips[].jumpers` et `strips[].jumper_kinds` (ponts par numéro) sont lus dans les projets plus anciens et dans la réponse d'un plugin et changés en liaisons. `API_VERSION` reste 2.

Une révision garde le projet entier de sa diffusion dans `revisions[].project` (sans révisions ni revue), et un état du projet gardé à la main est une révision dont le `state` est `checkpoint`, qui ne verrouille aucune page et ne prend aucun indice de révision (#1178). `baselines` n'existe plus : un projet par lequel un plugin répond avec `baselines` les voit convertis en révisions. `API_VERSION` reste 2.

Les schémas de numérotation de l'indice de révision sont `revision_marking.index_schemes` (feuille de route F19.4), des éléments de bibliothèque de la sorte `revision_index_scheme` : chacun a un `name` et des `elements`, un séparateur (`{"kind": "separator", "text": "Rev. "}`) ou l'unique compteur (`{"kind": "counter", "characters": "AKS", "width": 2, "filler": "0"}`, numérique sans `characters`). `revision_marking.index_scheme` est l'ID de bibliothèque du schéma qu'utilise le projet ; vide, l'indice compte comme avant (A, B, ... Z, AA). `API_VERSION` reste 2.

L'aspect des marques de révision est `revision_marking.marker` (#1362) : `hidden` (true : pas de triangle avec l'indice de révision, même là où le style de révision en place un), `color` (`[r, g, b]`, absente : la couleur de la marque du style) et `size` (la hauteur en mm ; 0 ou absente : 3,8). `set_revision_marking` les définit avec `marker` (bool), `marker_color` (`#rrggbb`, vide l'efface) et `marker_size` (de 1,5 à 20, 0 par défaut) et les indique sous `marker` (`shown`, `color`, `size`). `edit_revision` (`revision`, `date`, `author`, `description`) corrige une révision ou un point de contrôle dans n'importe quel état ; `delete_revision` (`revision`) en supprime une dans n'importe quel état : une révision diffusée ramène `info.revision` à la dernière diffusée restante, ainsi que `revision_marking.since` s'il la nommait. Une page de garde dont la propriété de page `page.cover_layout` = `own` ne dessine pas d'elle-même le titre, la description et le cadre : `edit_cover_layout` (`page`) les place sur la page sous forme de textes et d'un rectangle et définit la propriété, `copy_page_template` (`name`, `new_name`) copie n'importe quel modèle de page, même intégré, dans le projet (une page de garde à la disposition intégrée reçoit les mêmes éléments). Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

Les valeurs des propriétés sont en SI (#1211) : les nombres intégrés avec une unité (`device.rated_power` en kW, les longueurs en mm, les durées en ms, les températures en °C …) sont des grandeurs, gardées dans `property_rows` dans l'unité SI de leur groupe et non plus dans les `values` de leur objet. `get_properties` donne `value` en SI (`"5500"` pour 5,5 kW) et `unit`, cette unité SI (`"W"` ; `null` pour une propriété qui n'est pas une grandeur) ; `display` reste dans l'unité de la propriété (`"5.5 kW"`). `set_properties`, `set_project_defaults` et les `values` d'une région prennent un nombre en SI ou un nombre avec une unité (`"5.5 kW"`). Une surface accepte et affiche aussi des tailles de fils : `"14 AWG"`, `"2/0 AWG"`, `"250 kcmil"`. Toute autre valeur intégrée enregistrée est aussi une ligne de `property_rows` (#1211, étape a2) et n'est plus une entrée de `values` : les nombres et les valeurs oui / non typés, les autres valeurs et un texte qui ne se lit pas comme son type (`"007"`) comme texte. Seules les valeurs que le modèle lit sans le projet restent dans `values` (`page.explicit_wire_junctions`, `page.use_drawn_wire_targets`, `page.cable_per_connection`, `function.cable`, `function.connection_scope`, `function.unused_pins`, `function.plc_*`). `API_VERSION` reste 2.

Chaque page de `project` a un type `kind` : `"Schematic"`, `"Cover"`, `"Overview"`,
`"Graphic"` ou `"Document"`, et pour une page qui montre quelque chose du projet, ce
qu'elle montre : `{"Report": "terminal_diagram"}` (un rapport par son nom dans
`list_reports`, aussi celui d'un plugin), `{"Mounting": 12}` et `{"Drilling": 12}`
(l'identifiant de l'enveloppe). Un projet qu'OpenECraft ne peut pas lire est refusé avec
l'endroit de l'erreur (`pages[2].kind.Report: invalid type: unit variant, expected newtype variant`).

Une page de rapport d'un rapport de plugin est calculée chaque fois qu'elle est dessinée :
dans l'éditeur et dans chaque export (PDF, SVG, DXF, DWG, le PDF d'une archive) d'un hôte
qui a chargé le plugin. Là où le plugin n'est pas chargé, la page montre sa table figée
(`report.frozen` de la page) si elle en a une, sinon une note indiquant que le rapport
n'est pas disponible. Une table figée garde dans `links` où mènent ses lignes : par ligne
`[<page id>, <item id>]` (élément 0 : la page) ou `null`.

Une commande qui construit une série de pages remplit la page de départ d'un nouveau
projet (sa seule page, une page de schéma sans contenu ;
`openecraft_core::ops::blank_page` en Rust) et garde son nom, au lieu d'ajouter une
page à côté. Les pages qu'elle ajoute prennent des noms que le projet n'a pas encore :
la vérification signale un nom de page utilisé deux fois.

`effect` d'une commande dit ce qu'elle fait : `read` (elle ne fait que lire : le projet
reste tel quel), `add` (elle ne fait qu'ajouter au projet) ou `change` (elle peut modifier,
remplacer ou supprimer ce qui existe ; la valeur par défaut). Le serveur MCP le transmet
comme annotations de l'outil (`readOnlyHint`, `destructiveHint`), d'après lesquelles un
client décide de demander ou non à son utilisateur avant un appel ; un plugin en Rust le
dit avec `.effect(Effect::Read)` après `reg.command(…)` ; `.scope(Scope::Local)` après
`reg.check(…)` dit qu'un contrôle ne lit que ce qui est près de lui, et
`Check::declared(name, title, read, run)` crée un contrôle qui ne se relance que si sa
partie du projet (ce que renvoie `read`) change ; `.check_reads(areas, run)` après `reg.check(…)`
en crée un qui ne se relance que si ces zones changent. Le titre d'un outil est son nom
en mots (`set_spares` : *Set spares*).

`needs_project` d'une commande vaut `false` pour une commande qui ne lit aucun projet, seulement
ses propres données (la bibliothèque livrée, comme `library_items`) : l'éditeur (sans projet ouvert),
la ligne de commande et le serveur MCP l'exécutent avant qu'un projet soit ouvert, sur un projet vide
ensuite abandonné ; la valeur par défaut est `true`. Seule une commande à l'effet `read` peut le
dire : un plugin qui le déclare pour une autre commande est refusé au chargement, afin qu'aucune
modification ne se perde sans un mot. Un plugin en Rust le dit avec `.without_project()` après `reg.command(…)` et `.effect(Effect::Read)`.

`right` d'une commande nomme le droit par fonction dont elle a besoin en plus du droit de modifier ce qu'elle modifie
(feuille de route 4.11) : `edit_library`, `edit_parts`, `generate`, `release` ou `export` ; un plugin en Rust le dit
avec `.right("edit_library")` après `reg.command(…)`. Chaque commande s'exécute avec les droits de l'utilisateur sur le
projet ouvert (`Plugins::set_rights`, un projet partagé : donnés par le serveur de projets) : un droit manquant, ou une
étape qui modifie une page sans `edit_pages` ou les données du projet sans `edit_project`, est refusé avec le type
d'erreur `refused` et le projet reste tel qu'il était, dans l'éditeur, en ligne de commande et dans MCP de la même
façon. Lire ne demande aucun droit par fonction, sauf `export`. Les annotations de revue et les résultats
d'inspection demandent `review` ou un droit de modification, et commencer, diffuser ou supprimer une révision
(aussi avec `start_revision`) demande `release`.

Quels que soient les droits, une étape d'un plugin n'achève aucune diffusion ni validation de sécurité, même quand une personne lance la commande dans
l'éditeur ([programmes et agents IA](features/revisions-and-review.md#programmes-et-agents-ia)) : elle est refusée avec le type d'erreur
`refused`, et ce qu'elle modifie dans les réglages de vérification est enregistré sous l'identifiant du plugin. L'hôte lit les opérations de
l'étape (`openecraft_core::signoff`), un plugin ne déclare rien pour cela. `agents`, `agent_changes` et `suggestions` de
`check_settings` dans le projet sont écrits par l'hôte.

`graphics` d'une commande, d'une vérification, d'un rapport, d'un export ou d'un prompt de `describe` vaut `false`
pour un élément qui ne lit aucun dessin (`document`, `shapes`, `dimensions`, `images` et `ref_drawings` d'une page) :
ses requêtes reçoivent alors `project` sous la forme d'ingénierie, chaque page sans ces cinq champs, y compris les
pages de `revisions` et de leur `project` et celles désactivées de `model_options`, si bien qu'un dossier de projet, qui
ne lit le dessin d'une page que lorsqu'il en a besoin, n'en lit aucun pour lui. `"graphics": false` dans
`plugin.json` est la valeur par défaut de chaque entrée du plugin, aussi de ses volets, étapes de rapport et source de
rapports, qui n'ont pas de `graphics` propre ; sans l'un ni l'autre, une entrée reçoit le projet
entier, comme avant. Une page du projet par lequel une commande répond garde le dessin de la page envoyée avec son
`id` (désactivée ou non) ; une page renvoyée sous un nouvel `id` est une nouvelle page et n'en garde aucun, tandis
que la page de l'ancien `id` est supprimée avec son dessin. Une révision renvoyée tient lieu de celle
envoyée avec son `name` (dans leur ordre là où les noms se répètent), sinon, si elle a été renommée, de la suivante
envoyée qu'aucun nom n'a prise ; ses pages et celles de son `project` ne gardent que les dessins des pages de celle-ci. Les pages d'une révision
que la commande ajoute gardent ceux du projet. Avec `"graphics": false`, la commande renvoie ses
pages sans dessins, et un dessin renvoyé pour une page envoyée sans dessin est une erreur, car il remplacerait un
dessin que le plugin n'a jamais vu : chaque page est envoyée sans dessin, donc une telle commande ne peut ajouter ni
forme, ni cote, ni image à une page existante, même à une page sans rien de dessiné, seulement à une page qu'elle
ajoute ; une commande qui dessine sur des pages existantes indique `"graphics": true` ou omet le champ. Sinon une page
garde le dessin envoyé là où son dessin est celui-ci, comparé par le hash de son fichier graphique, et un dessin
renvoyé pour une page remplace celui envoyé. Une commande qui modifie un champ d'une page d'un dossier de projet écrit
un fichier de page. `API_VERSION` reste le même.

Les listes d'une page (`symbols`, `wires`, …) et `pages` contiennent ce qui est en vigueur. Les éléments d'une option
désactivée de `model_options` se trouvent dans `switched_off` de leur page, chacun avec son `index` dans la liste
complète et l'`item`, et les pages désactivées dans `switched_off_pages` de `model_options`. Un plugin qui ne travaille
pas sur les options renvoie les deux tels qu'il les a reçus.

Chaque commande intégrée d'effet `change` prend le paramètre `start_revision` (`openecraft_api::START_REVISION`, dans la
description de la commande) : lorsque la modification changerait des pages libérées, l'hôte démarre la révision suivante
pour ces pages exactement et relance la commande, dans la même étape d'annulation ; sans lui la commande échoue avec une
erreur qui nomme les pages et le paramètre. Une commande refuse des pages libérées avec `openecraft_core::model::released::Refusal`
(`refuse()` donne le texte de l'erreur) ; un plugin en Rust ou externe n'a le paramètre que s'il le déclare lui-même.
L'hôte refuse l'étape de toute commande, aussi celle d'un plugin, qui modifie une page libérée et la laisse libérée.

Les exécutions de contrôle sur une portée (une page, la sélection, un nœud de structure, un appareil, seulement
les messages acceptés ; outil `check`) n'exécutent un contrôle local doté d'une entrée pour certaines pages que sur les
pages de la portée, en un appel : `Check::on_pages(run)` ou `.check_pages(|prj, analysis, pages| …)` après `reg.check(…)`
donnent cette entrée, `Plugins::check_run(prj, analysis, &CheckRun { … }, previous)` vérifie une portée.
Tout autre contrôle s'exécute en entier, et seuls ses messages sur les pages ou objets de la portée sont
gardés : un message est dans la portée par sa page ou par chacun de ses objets (son élément et `objects`) ;
un message sans page ni objets n'appartient à aucune portée sauf au projet entier.

Un contrôle nomme son corps de métier avec `Check::of_trade("fluid")` ou `.check_trade("fluid")` après `reg.check(…)`,
un plugin externe avec `"trade"` dans `describe` (`electrical`, `fluid`, `process`, `installation`, `mechanical` ; vide,
par défaut : tous les corps de métier). Un schéma de contrôle qui ne garde que certains corps de métier
(`set_check_scheme_trades`) n'exécute pas les contrôles des autres ; un contrôle sans corps de métier s'exécute sous
tout schéma. `list_checks` nomme le corps de métier de chaque contrôle.

`describe` est demandé une fois au chargement du plugin ; les contrôles s'exécutent après
chaque modification du projet dans l'éditeur, ils doivent donc répondre vite. Les paramètres
de contrôle du projet s'appliquent aussi aux messages des plugins : un contrôle peut être
désactivé par son nom, et ses messages en texte simple partagent le nom du contrôle comme
code (les changements de niveau s'appliquent alors à tous) et peuvent être acceptés un par
un.

Les articles peuvent régler `symbol` sur la clé d'une définition de symbole du projet. La
logique commune de placement des articles utilise cette définition dans l'éditeur, la CLI et
MCP. Une clé vide conserve la sélection existante fondée sur les modèles. `source_data` sur
les articles et les définitions de symboles peut conserver en JSON des identifiants
d'importateur et des propriétés du fabricant.
`Project.import_sources` associe des identifiants de source stables à des jeux de données
JSON, y compris des enregistrements qui n'ont pas de surface d'édition native. Ces champs
sont facultatifs pour les fichiers plus anciens.

Les clips de macro natifs portables peuvent porter `symbol_defs`, un tableau de définitions
de symboles du projet. L'insertion d'un clip installe les définitions manquantes et renomme
les clés entrantes en conflit, en préservant les modifications locales et en mettant à jour
les instances entrantes. La table facultative `devices` et le tableau `parts` portent les
affectations d'appareils et les enregistrements de catalogue.
L'insertion renomme les affectations d'appareils avec leurs instances et installe les
articles manquants sans écraser les enregistrements de catalogue locaux. `Part.symbol` suit
les définitions renommées.
Les aperçus de macros résolvent les définitions fournies avant de consulter le projet de
destination.
La
commande `insert_macro` accepte une macro native sous forme de chaîne JSON ainsi que `page`,
`x` et `y`. Une macro avec `autoconnect` (une macro de fenêtre EPLAN, qui ne contient
pas de fils) trace les liaisons automatiques entre ses propres objets, qui appartiennent à
sa boîte de macro ; le résultat les compte dans `wires`. L'éditeur, la CLI et MCP exposent la même commande. Les grands objets de
paramètres de la CLI peuvent être fournis comme `--json @parameters.json` pour éviter les
limites d'arguments du shell.
Une macro peut porter `properties`, les définitions de propriétés utilisateur que ses
valeurs utilisent (facultatif ; les anciennes macros n'en ont pas). À l'insertion d'une
macro, le réglage de projet `accept_properties_from_macros` (`ask`, `always`, `never`)
décide si les définitions manquantes au projet sont fusionnées dans sa base de
propriétés (par ID, puis clé, comme `import_property_library`). `insert_macro` traite
`ask` comme `always` ; seul l'éditeur pose la question. Une définition dont l'ID est déjà
celui d'une autre définition du projet reçoit un nouvel ID.
`set_accept_properties_from_macros` (`value` : `ask`, `always` ou `never` ; sans `value`
elle indique le réglage) modifie le réglage.
Les broches de symboles utilisateur peuvent régler `internal: true` pour des noeuds de
rattachement de cavaliers. Elles participent toujours aux ponts locaux mais n'apparaissent
pas comme extrémités physiques d'appareil. Un fil qui traverse une broche interne s'y
connecte ; les autres broches ont besoin d'une extrémité de fil à cet endroit.
`find_shorts` nomme les fils, symboles et ponts qui relient les potentiels dont la
vérification signale le court-circuit ; `together` indique qu'il faut tous les supprimer
pour séparer les potentiels.
`list_nets` expose l'appartenance native par identifiant de symbole et indice de broche à
partir de zéro ; son tableau `pins` contient les extrémités physiques d'appareil. Le tableau
supplémentaire `connection_points` comprend les points de rattachement de jonctions et de
ponts internes qui appartiennent à un réseau câblé ou physique, sans ajouter d'extrémités
d'appareil ni de réseaux vides. Les importateurs peuvent vérifier les chemins aboutissant à
ces points par la même commande dans l'éditeur, la CLI et MCP.
`bridge_terminals` vaut true par défaut et peut être désactivé pour des tronçons de fil
particuliers.
`list_connections` renvoie les cibles physiques de fil de broche à broche comme objets
`from` et `to` contenant un identifiant de symbole et un indice de broche à partir de zéro,
avec le potentiel, le numéro de conducteur, la couleur, la section, le câble et l'âme. Les
ponts internes d'appareil conservent la continuité électrique sans créer de fils externes à
fabriquer.
Les symboles de jonction utilisateur peuvent régler `directed_junction: true` : leurs
`bridges` décrivent alors aussi des chemins cibles physiques entre des ports espacés.
`set_symbol_junction_paths` accepte une clé de symbole et
`paths: {"links": [[0, 1], [0, 2]], "directed": true}` ;
l'éditeur de symboles expose les mêmes chemins. La propriété de page
`page.use_drawn_wire_targets` préserve les dérivations explicites aux points de raccordement
des appareils et suit les fils à travers les ponts internes des appareils. Sur de telles
pages et sur les pages à jonctions explicites, les broches d'un même symbole à la même
position comptent comme un seul rattachement.
Les symboles utilisateur peuvent fournir `pin_directions`, une table associant des indices
de broche à partir de zéro à des masques de direction locaux (haut 1, droite 2, bas 4,
gauche 8). Les entrées omises autorisent tous les côtés ; zéro désactive les contacts
latéraux automatiques. Les directions suivent la rotation et la mise en miroir de
l'instance. Les extrémités de fil enregistrées se connectent toujours.
`set_pin_connection_directions` accepte `symbol`, `pin` et `directions` (`"up,right"`,
`"all"` ou `"none"`) ; l'éditeur de symboles expose les mêmes directions. Les nouveaux fils
automatiques utilisent ces directions.
Les symboles utilisateur peuvent aussi fournir `pin_label_sides`, une table associant des
indices de broche à partir de zéro au côté (`left`, `right`, `above`, `below`, dans
l'orientation propre du symbole) que le placement automatique essaie en premier pour la
désignation de ce point de connexion ; les autres côtés suivent s'il est occupé.
`set_pin_designation_side` accepte `symbol`, `pin` et `side` (l'un d'eux ou `auto`) ;
l'éditeur de symboles expose les mêmes côtés.
Les symboles utilisateur peuvent déclarer des `inputs`, une liste de paramètres avec `name`, `kind`
(`bool`, `number` ou `text`), `default` et `values` (les valeurs acceptées ; vide : toutes). Un point de
connexion avec `when` et un graphique de la forme `{"When": {"when": "outlets >= 2", "draw": {…}}}` ne
sont présents que tant que cette condition du langage de format est vraie pour les valeurs du symbole
placé, qui font partie de sa clé : `user:socket?outlets=3&usb=true`. Une condition indécidable montre
son élément. `set_symbol_inputs` (`id`, `values` : `{"outlets": 3, "usb": null}`) définit des valeurs
d'un symbole placé, `define_symbol_inputs` (`symbol`, `inputs`, `pins`, `graphics`) les entrées et
conditions d'un symbole utilisateur ; les deux refusent de retirer un point de connexion qui a un fil.
La vérification `symbol_inputs` signale les valeurs manquantes ou fausses et les conditions qui ne
fonctionnent pas.
Un symbole utilisateur avec `retired` (omis lorsqu'il est false) n'est plus proposé : `retire_symbol_definition` (`symbol`,
`retired`, par défaut true) le définit, `list_symbols` l'omet sauf si `query` est exactement sa clé ou son nom et le marque
alors `retired`, et `list_symbol_replacements` l'omet comme les symboles ayant plus de points de connexion que les symboles
placés. Chaque commande accepte toujours sa clé. `same_category` dans `list_symbol_replacements` indique les symboles de la
même catégorie de fonction.
La propriété de page `page.explicit_wire_junctions` rend non conducteurs les croisements
d'une extrémité avec l'intérieur d'un fil, sauf si une jonction les relie, et les ports
d'appareil ne se connectent qu'aux extrémités de fil dessinées. Les rattachements internes
de barre et les ports de jonction conservent les contacts latéraux. Les points de jonction
et les contrôles d'extrémités ouvertes utilisent les mêmes règles.
`device_box_roles` ajoute `SymbolInst.box_role` aux boîtes d'appareil : `extension` ajoute des points de raccordement à
l'appareil du repère de la boîte, `view` montre des points de raccordement qu'il a déjà et les relie d'une
page à l'autre par appareil et désignation ; la valeur par défaut `device` est omise du fichier.
`device_box_outline` ajoute aux boîtes d'appareil `SymbolInst.outline` (coins `{"x", "y"}` relatifs à `pos`,
avant la rotation ; vide pour un rectangle, sinon `size` est l'étendue) et `SymbolInst.scale_texts` (ses textes à
l'échelle de la page, sur les pages de schéma seulement) ; tous deux sont omis du fichier à leur valeur par défaut.
Une instance d'interruption peut stocker `function.connection_scope` dans ses `values`.
Les points ne se relient et ne se renvoient qu'à d'autres de même portée et de même
libellé ; une portée vide conserve le comportement existant à l'échelle du projet. Le
libellé reste le nom affiché. Cette propriété est modifiable par la base de données des
propriétés dans l'éditeur et par les commandes de propriétés communes à la CLI et à MCP.
Les symboles utilisateur peuvent fournir `fluid_ports`, une table associant des indices de
broche à partir de zéro à
`supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`, `suction`, `leakage`,
`measuring` ou `passage`. Une entrée omise conserve la déduction fondée sur la désignation.
Ces rôles survivent aux copies de bibliothèque, aux macros portables et à la sérialisation
du projet ; `list_symbols` les expose et `set_fluid_port_role` modifie ou efface une entrée
(`role: "automatic"`) par le volet Plugins de l'éditeur, la CLI et MCP. L'éditeur de
symboles propose aussi le rôle sur le point de raccordement fluidique sélectionné.
`FieldKind::TagName` affiche le nom de l'appareil sans la structure héritée tout en restant
lié au repère de l'instance. Les cadres peuvent régler `visible: false` lorsque le dessin
importé comprend sa propre bordure et son propre cartouche ; la géométrie du papier reste
disponible. `ZeroBasedNumbers` est pris en charge pour les étiquettes de colonnes des
dessins source.
Les images de dessin PNG, y compris les images à palette et la transparence, sont exportées
en PDF avec un masque de transparence d'image.
`Func::Graphic` garde le dessin décoratif hors de l'identification des appareils et de
l'évaluation de la liste des réseaux, tout en conservant des primitives de symbole
modifiables.

Les définitions de symboles du projet peuvent contenir une primitive de dessin `Image`. Elle
porte un `name` de fichier, des `data` encodées en base64 et quatre `corners` en coordonnées
locales du symbole, dans l'ordre haut gauche, haut droite, bas droite, bas gauche.
L'éditeur et la sortie SVG/PDF appliquent à ces coins la rotation et le miroir du symbole.
Les représentations existantes des primitives de dessin sont prises en charge à côté des
images.

Les symboles utilisateur peuvent indiquer un `domain` `Electrical`, `Fluid` ou `Process`.
Les fichiers de symboles plus anciens prennent `Electrical` par défaut. Les points de
raccordement fluidiques et de procédé participent aux réseaux fluidiques, et leur connexion
à une broche électrique est signalée comme un réseau mixte.

Les primitives `Field` acceptent un `angle` facultatif en degrés, selon la même convention
que le texte de symbole. L'omettre conserve le comportement historique d'étiquette
horizontale. Leur `kind` peut aussi être `{"Pin": 0}` (indice de broche à partir de zéro),
qui suit la désignation de raccordement de l'instance placée. La désignation affichée d'une
borne utilise `Label`.

La fonction `Auxiliary` représente une fonction d'appareil supplémentaire avec des broches
électriques et un renvoi vers sa fonction principale, sans inventer un type de contact.
`Junction` n'a pas de repère d'appareil et ne relie que les chemins listés dans ses ponts.
Ses points de raccordement sont des noeuds de routage locaux et sont exclus des extrémités
d'appareil dans la liste des réseaux.

Les fils peuvent régler `hide_labels: true` lorsque leurs numéros de fil et leurs étiquettes
de câble/d'âme sont déjà dessinés comme annotations séparées. Les propriétés électriques et
les rapports restent disponibles. Le panneau des propriétés du fil et la commande
`update_wire` peuvent rétablir les étiquettes automatiques ; les nouveaux fils affichent
les étiquettes par défaut.

Un exemple complet se trouve dans [`examples/plugins/page_notes`](../../examples/plugins/page_notes). [`examples/plugins/measuring_points`](../../examples/plugins/measuring_points) garde ses propres enregistrements, ajoute une opération et refuse une suppression.

### Plugins WASM

Un plugin peut aussi être un module WebAssembly, exécuté dans un bac à sable : il n'atteint ni fichiers, ni réseau, ni horloge, ni nombres aléatoires, seulement les requêtes qu'il reçoit. C'est un seul fichier pour tous les systèmes d'exploitation. Son `plugin.json` contient `wasm` au lieu de `run` :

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

`wasm` est le nom d'un fichier du dossier du plugin qui se termine par `.wasm` ; une signature du plugin le couvre. Les requêtes et les réponses sont celles du protocole ci-dessus. Le module exporte sa mémoire `memory` et deux fonctions : `oec_alloc(len: i32) -> i32` donne l'adresse où l'hôte écrit une requête de `len` octets, `oec_request(address: i32, len: i32) -> i64` y répond avec l'adresse de la réponse dans les 32 bits supérieurs et sa longueur dans les 32 bits inférieurs. Un module qui importe quoi que ce soit, WASI compris, est refusé avec les noms qu'il demande. Chaque requête reçoit une nouvelle instance : rien ne reste en mémoire de l'une à l'autre.

`capabilities` nomme ce que le plugin peut faire :

| Capacité | Nécessaire pour |
| --- | --- |
| `read_project` | chaque entrée dont la requête contient le projet : contrôles, rapports, étapes de rapport, exportateurs, volets, prompts, opérations, `before_removal`, `property_editors`, `report_source` et commandes sans `"needs_project": false` |
| `edit_project` | les commandes dont l'`effect` n'est pas `read`, les opérations, les `mergers` et les événements avec `edits` |

Un plugin qui décrit une entrée sans la capacité nécessaire n'est pas chargé, pas plus qu'un plugin avec une capacité que l'hôte ne connaît pas. Un fichier à importer est choisi par l'utilisateur et ne demande aucune capacité.

- **`reads` est obligatoire** pour chaque contrôle, rapport et étape de rapport (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`) : le plugin ne reçoit que ces parties du projet et de son analyse, et son résultat est conservé jusqu'à ce que l'une d'elles, la langue ou le plugin change. Dans un dossier de projet, les constats de ses contrôles sont aussi conservés d'une session à l'autre, d'après le contenu du module et de ce qu'il a reçu : un projet rouvert n'interroge le plugin que sur ce qui a changé.
- **Limites :** un module de 16 Mo, 3 Go de mémoire et 250 milliards de pas par requête (comptés, non chronométrés : le résultat est le même sur chaque ordinateur), 30 milliards pour un événement ou un éditeur de propriété et 20 milliards pour `before_removal`. L'exemple lit un projet de 5 000 pages avec tous les dessins en 110 milliards de pas et 2 Go, sans eux en 24 milliards et 0,4 Go. Une requête qui atteint une limite échoue avec un message qui la nomme et n'est pas relancée tant qu'elle reste la même. Les contrôles s'arrêtent quand leur exécution est annulée, `before_removal` après 2 secondes.
- **Non disponibles :** `plc_gateways` et l'`interval` des événements.
- L'éditeur web ne charge que des plugins WASM, depuis un fichier (Gérer les plugins › Charger un plugin WASM…) : une archive ZIP avec `plugin.json` et le module. Il les conserve dans le navigateur, et leurs contrôles s'exécutent dans un worker de la page. L'éditeur de bureau charge aussi un tel fichier. Avant de charger un plugin non signé, ou signé avec une clé que personne n'a confirmée, l'éditeur nomme l'auteur, la signature et ce qu'il peut faire, et demande si vous lui faites confiance ; sa carte les nomme aussi. Un plugin auquel vous avez fait confiance est conservé sans nouvelle question ; pour une autre version, la question est posée de nouveau. Une archive dont la signature ne correspond pas à ses fichiers est refusée. Un plugin conservé qui ne se charge plus reste conservé jusqu'à ce que vous le retiriez.

Un exemple complet avec son code source en Rust se trouve dans [`examples/plugins/wasm_sample`](../../examples/plugins/wasm_sample).

### Coordonnées des dessins CAO

Les outils CLI/MCP `import_dxf` et `import_dwg` renvoient `source_bounds` (points `min` et
`max` en millimètres du dessin décodé, Y vers le haut) et `page_origin` (la position sur la
page de la limite supérieure gauche de la source), à côté de `scale`. Pour un point de page
importé `p`, ses coordonnées source sont `source_bounds.min.x +
(p.x - page_origin.x) / scale` et `source_bounds.max.y -
(p.y - page_origin.y) / scale`. Cela comprend la conversion d'unités du dessin et permet aux
importateurs externes d'appliquer une fenêtre définie par l'auteur. Le placement existant
sur la page et les valeurs par défaut des paramètres restent inchangés.

### Macros de fenêtre EPLAN

Le plugin de dessin accepte le XML de macro de fenêtre PXF avec `import_ema` (paramètre `xml`). Son résultat liste les définitions de symboles natives, les types de fonction, les identifiants de variantes, les macros (`macros` : une par type de représentation, avec ses variantes et jeux de valeurs) et les références non résolues. Une réimportation préserve les définitions modifiées localement. La commande `place_part` accepte une clé de symbole `variant` facultative : une variante importée de l'article, ou tout symbole du projet (dessiné ou importé de KiCad) dont les points de connexion sont ceux d'une fonction de l'article. L'outil de fichiers `import_eplan_symbols` de la CLI et de MCP lit un EMA, un EDZ, un XML d'article d'accompagnement ou un dossier de fabricant avec un numéro d'article sélectionné ; sans numéro d'article, il importe toutes les macros de fenêtre sous le dossier, avec un rapport par fichier. La bibliothèque de symboles ne contient pas de modèles 3D : une macro de fenêtre 3D seule donne son modèle à l'article du projet nommé par `part`, sinon seule sa taille est signalée. Une macro de fenêtre 2D n'utilise pas `part`.

`import_eplan_symbol_definitions` (plugin de dessin) lit les définitions de symboles `user:eplan-lib:LIBRARY:NUMBER:VARIANT` d'un export de projet EPLAN (paramètre `xml`, le texte PXF). `symbols` les nomme (`IEC_symbol/20/0`, `IEC_symbol/20` pour toutes les variantes) ; sans cela, la commande lit les maîtres que les macros des articles du projet n'ont pas pu associer et qui n'ont pas encore de définition, et avec `refresh` aussi les définitions du projet. Son résultat liste les `keys` lues, le nombre `added`, les clés remplacées `replaced` et les symboles introuvables `not_found`. `import_eplan_symbols` lui transmet un fichier d'export de projet.

`product_designation_fields` annonce le type `{"Product":N}` de `Prim::Field`. Il affiche les N derniers niveaux de la désignation de produit du repère de l'instance courante, sans les aspects fonction et emplacement ; zéro se comporte comme un. Le champ se met à jour après un renommage et survit à la sérialisation de la bibliothèque de symboles et du projet. L'éditeur de symboles expose le nombre de niveaux ; les plugins utilisent la même primitive sérialisée par les définitions de symboles. Les hôtes sans cette fonctionnalité ne peuvent pas charger ces variantes de champ.

`function_text_fields` annonce le type `"FunctionText"` de `Prim::Field` et le `default_function_text` facultatif des symboles utilisateur. Le placement commun initialise le texte de fonction natif de l'instance à partir de la valeur par défaut de la bibliothèque. Les champs rendent la valeur courante de l'instance, y compris le texte multiligne transformé ; le bloc de repère automatique omet un texte de fonction en double lorsqu'un champ explicite existe. `list_symbols` renvoie la valeur par défaut de la bibliothèque.

`function_part_selection` annonce des références d'articles affectés propres à une fonction. La propriété `function.part_index` sélectionne une position à partir de un dans les articles de l'appareil et consigne son numéro d'article dans `SymbolInst.values["function.part_number"]`. La suppression d'articles antérieurs ne change pas cette référence. Un article sélectionné supprimé donne une sélection vide, la position zéro et un message de projet ; régler une position existante la répare, tandis qu'effacer la position rétablit la sélection automatique du premier article. Les propriétés `part.*` d'une fonction ne lisent que son article sélectionné ; les propriétés d'appareil conservent leur comportement agrégé. `function.manufacturer` prend en charge une valeur de remplacement explicite et modifiable, avec repli sur l'article sélectionné, et `function.selection_text` conserve le texte de sélection saisi indépendamment des références de type du catalogue. La commande enregistrée `list_function_parts` renvoie l'article sélectionné et les valeurs d'attributs modifiables de chaque fonction pour une inspection par lots.

`part_pictures` énumère les emplacements des images d'articles (`Prim::PartPicture`) : leur `source` (`{"part": n}`, le n-ième article de l'appareil, 1 son article principal, ou `"function"`, l'article de la fonction), leurs `corners` locaux et le nom de fichier de l'image `fallback` dessinée quand l'article n'a pas d'image (null : rien). Le moteur de rendu y ajuste l'image de l'article, droite et sans changer ses proportions.

`property_blocks` annonce `Prim::PropertyBlock` avec des lignes ordonnées `Property(key)`, `Field(FieldKind)` et `Text(value)`, des vecteurs locaux `pos` et `step`, une `size` de police, un `anchor` horizontal, un `angle` de texte, `align` (`Start`, `Middle`, `End`) et une `color` RVB facultative. Le moteur de rendu commun au canevas et aux exports résout les propriétés sur la fonction d'origine au repère complet, saute les valeurs vides et dispose chaque ligne avant d'appliquer les transformations du symbole. Les `default_values` des symboles utilisateur initialisent les propriétés d'instance modifiables lors du placement commun ; `list_symbols` expose les valeurs par défaut et les blocs. L'éditeur de symboles prend en charge la création et la modification des blocs et des propriétés par défaut.

La fonctionnalité de projet `wire_type` préserve la constitution du conducteur dans
`Wire.wire_type`. `update_wire` accepte `wire_type` ; `list_connections` le renvoie pour
chaque connexion physique. Le tableau modifiable des connexions ajoute Type de conducteur
après ses neuf colonnes d'origine ; les rapports de connexions comprennent la même valeur.
Vide signifie non précisé.

Les classes de liaison (`Project.connection_classes` : `name`, `color`, `cross_section`,
`wire_type`, `description`) donnent aux fils des valeurs communes sans relier leurs
réseaux. Un fil se rapporte à une classe par son nom (`Wire.class`), un point de
définition de liaison donne à sa liaison la classe qu'il porte (`ConnDef.class`) ; les deux
sont vides et absents du fichier tant qu'aucune classe n'est utilisée. La couleur et la
section d'un fil viennent de la valeur par défaut du projet, puis du potentiel, puis de la
classe (la sienne, sinon celle d'un fil relié à lui), puis de ce qui est défini sur le
fil, un fil relié à lui ou son point de définition, la plus proche l'emportant ; renommer
ou supprimer une classe dont des fils se trouvent sur des pages publiées est refusé sans
`start_revision` ; `get_page` (`resulting_color`, `resulting_cross_section`), la liste des
fils, les couleurs des fils sur les pages et les repères de couleur et de section des fils les lisent de la même façon, et `list_connections` prend le
`wire_type` de la classe là où le fil n'en a pas. Les conducteurs de câble gardent les
valeurs de leur câble. `list_connection_classes` liste les classes avec leur nombre de
fils, `set_connection_class` en crée ou en modifie une (`new_name` la renomme avec ses
fils), `remove_connection_class` en supprime une : ses fils et points de définition
perdent la classe et reprennent leurs valeurs du potentiel ou de la valeur par défaut
(`wires_released`). `update_wire` et `add_connection_definition` acceptent `class` (vide :
aucune ; un nom inconnu est refusé).

La fonctionnalité `physical_wire_routes` annonce un suivi des conducteurs qui tient compte
des contacts. `list_connections` comprend `route_traced`, `kind`, `administration`, `part`, `length`, `color_name`, `description`, `group` et `wires` (identifiant de page
natif et identifiant de fil). Chaque liaison a aussi une `key`, ses deux points de
connexion triés, écrite `<id de symbole>:<broche>-<id de symbole>:<broche>` (indice de
broche à partir de 0) : échanger les extrémités, renommer ou déplacer la conserve, reconnecter
une extrémité la change. Les points d'un réseau de trois points ou plus sans parcours dessinés
(`route_traced` vaut false) sont chaînés dans leur ordre sur les pages et dans les armoires :
un autre appareil dans le réseau, un autre ordre des pages ou un autre emplacement peut donner
d'autres paires, donc d'autres clés. Des conducteurs de câble parallèles entre les deux mêmes
points sont des liaisons de même clé. L'objet `connection:<key>` désigne la paire de points ;
il n'a de propriétés que dans une définition de rapport avec `"root": "connection"`
(`from`, `connection.from`, …).
Un point de définition de liaison (`ConnDef`) est lié à sa ligne : `line` est
l'identifiant de son fil et `t` la part de la longueur dessinée du fil depuis son extrémité `a` (de
0 à 1) ; `pos` reste à côté pour les versions qui ne connaissent pas ce lien, et un point
sans ligne est lié par sa position à l'ouverture du projet. Déplacer, étirer, courber ou recâbler
le fil, le couper par un symbole inséré et le joindre à un fil aligné gardent le point sur
son morceau de ligne ; un point sur aucune ligne est signalé par la vérification
`orphan_definition_point`. `targets` est conservé dans le
fichier, rien ne l'utilise encore ; `fixed` marque un numéro saisi à la main.
`place_definition_point` place un point par `line` et `t` (refusé hors de 0 à 1 ou pour un
fil qui n'est pas sur la page) ; il prend les valeurs de `add_connection_definition`. Avec
`line` 0, il place un point sur aucune ligne qui préplanifie la liaison entre `from` et
`to`, deux points de raccordement écrits `<id du symbole>:<broche>` (refusé pour un point
inconnu ou deux fois le même) : `list_connections` liste cette liaison avec les valeurs du
point et sans `wires` tant qu'aucune liaison dessinée n'a sa clé, et un point dont le point
de raccordement a disparu est signalé par `orphan_definition_point`. Planifier de nouveau la même liaison
modifie son point ; un point planifié dont la liaison est dessinée est signalé par
`conflicting_definition_points`. La numérotation automatique ne donne pas son numéro à
une autre liaison.
`place_definition_points` (`page`, une ligne de deux `points`, non accrochée à la grille) place un point sur chaque fil
que la ligne croise et répond `ids`, `points` (`id`, `line`, `x`, `y`) et `wires_changed` ; un point
déjà présent est réutilisé. `update_definition_points` (`page`, `ids`) ne modifie que les valeurs données.
Avec `number_only`, un point ne donne que le numéro de sa liaison (`ConnDef.number_only`) : les commandes qui le placent ou le modifient lui retirent
ses autres valeurs et en refusent de nouvelles ; les fils gardent les leurs.
Les conducteurs d'un câble portent des liaisons par leur clé (feuille de route 2.29) :
`assign_core` (`cable`, `core`, `connection` comme la `key` de `list_connections` ; sans elle,
le conducteur est libéré) refuse une liaison qu'un autre conducteur porte, `set_core_spare`
marque un conducteur de réserve, `add_shield` (`extent` `all`, `group` avec les `cores` qu'il
couvre, `external` ou `none` pour un câble sans blindage) et `remove_shield` modifient les
blindages, et `list_cable_cores` liste conducteurs et blindages avec leurs ID et extrémités,
et les lignes de définition du câble (`lines`). `in_part` de chaque conducteur et `missing` comparent les conducteurs à ceux de l'article (`null` : l'article n'en indique aucun).
`show_shield` (`page`, `id` d'une ligne de définition, `name`) dessine le
blindage de ce nom sur la ligne, `shown` false l'en retire. Le
blindage sur tous les conducteurs, ou un d'étendue `none`, dit si le câble est blindé et où son
blindage est raccordé (`set_cable_shield` l'écrit) ; sans lui, le type et le bus du câble le
disent. `add_shield` avec le contraire de ce blindage le change au lieu d'en ajouter un autre. `set_shield_point` (`id`, `cable`, `shield` facultatif) lie un symbole `cable_shield` placé à un blindage, dont il dessine alors le raccordement. `shielded` et `shield_ends` d'un fichier plus ancien deviennent ce blindage. Un câble collé ne porte aucune liaison. La vérification
`cable_cores` signale un conducteur dont la liaison n'est pas dessinée, une liaison portée par
deux conducteurs, et des données ou un blindage de groupe sur un conducteur que le câble n'a
pas. Les fils gardent `cable` et `core` jusqu'à ce que les conducteurs soient lus à leur place.
`set_core_values` donne à un conducteur ses propres `color` et `cross_section`, que lit la liaison
qu'il porte là où ses fils n'en fixent pas (vide : la couleur que nomme sa désignation et la
section du câble). `set_core_pairs` dit quels conducteurs sont torsadés entre eux : `pairs` donne l'indice de paire de chaque
conducteur dans leur ordre (`1 1 2 2`, `-` pour aucun), `size` les groupe (2 pour des paires, 4 pour des quartes étoile ; les
conducteurs de protection et ceux qui restent ne sont dans aucune). `list_cable_cores` et `list_connections` le donnent comme
`pair`, et `cable_cores` signale une paire d'un seul conducteur. Un point de définition de liaison demande une paire avec `pair` (`ConnDef.pair`) : `reassign_cores` donne `pair`
comme `reason` là où aucun conducteur n'en fait partie, et `list_connections` donne ce qui est demandé comme `pair_asked`. `unused_cores` liste les conducteurs d'un câble qui ne portent aucune liaison.
`select_line` choisit l'article d'un câble dans une liste de présélection (`parts`, dans l'ordre ;
sans elle les articles de câble ayant au moins la section du câble, la plus proche puis le moins
de conducteurs d'abord) : le premier ayant assez
de conducteurs pour les conducteurs utilisés et `spares` ; un conducteur dont l'article n'a pas
la désignation en prend une libre. `reassign_cores` place les liaisons d'un câble sur des conducteurs de leur type,
couleur et section (`all`, `dry_run`) et nomme dans `not_fitting` celles auxquelles aucun ne convient.
`standard_cable` (`part` ; vide : aucun) affiche et définit le câble dont `add_cable_definition` donne les conducteurs aux
liaisons croisées, sans son article ni son type.
`generate_lines` crée, pour chaque paire d'appareils dont les
liaisons n'ont pas de câble, un câble avec le prochain repère libre et un conducteur par liaison
(les `connections` données, sinon celles entre appareils d'emplacements différents qui ne sont dans aucun faisceau), avec
`dry_run` ; le conducteur de protection prend le conducteur `GNYE`, et une ligne de définition de câble est dessinée
en travers des fils, sauf si `draw` vaut `false`. `pages` le limite aux liaisons de ces pages, `devices` prend toutes
les liaisons de ces appareils, `per_function` crée un câble par symbole d'un appareil. Une nouvelle exécution remplace
ce que la précédente a créé (`generated` dans `list_cables`) et en garde le repère, l'article et la longueur ;
`delete_generated_cables` le supprime et `keep_generated_cables` en fait un câble manuel, qu'aucune exécution ne
touche. Les câbles montrés sur des pages libérées restent (`released`), et les liaisons qui aboutissent sur l'une
d'elles sont seulement comptées (`connections_on_released_pages`).
`number_cables` donne aux câbles de nouveaux repères dans l'ordre du dessin, par structure et lettres repères
(`start`, `step`, `keep_existing` : seulement les repères avec un point d'interrogation, `keep_letters` : activé sauf `false`,
`manual_first`, `by_ends`, `cables`, `dry_run`) ; les câbles des pages libérées gardent le leur (`released`). `cable_selection` montre et règle la liste de présélection du projet (`list` d'objets avec `part`
et `max_voltage`, `spares`, `spares_from`), que `select_line` prend aussi ; `select_cable_parts` y choisit les articles
des câbles générés (`cables`, `manual` : aussi ceux créés à la main, `dry_run`) et nomme dans `not_verified` ce qui n'a
pas été comparé faute de données. Un câble avec `manual_part` (`set_cable`) reste tel quel. `cable_end_rules` montre et définit les règles qui disent quelle
extrémité d'un câble est sa source (`rules` : objets avec `by`, l'un de `terminal`, `structure`, `letters` et `tag`, `letters` et
`end` ; `default`) ; `set_cable` avec `exchange_ends` retourne un câble, et `list_cables` donne les appareils à `source` et `target`.
`generate_lines` numérote et
choisit dans la même étape avec `number` et `select`. La vérification `core_count_mismatch` signale un câble dont le nombre de conducteurs
diffère des conducteurs que nomme son article.
`cable_length_unit` (`unit` : `m` ou `ft`) affiche et définit l'unité des longueurs dans la fenêtre *Câbles* et les rapports de câbles ; les commandes prennent et donnent des mètres.
`voltage` de `add_cable` et `set_cable` est la tension assignée d'un câble ; `list_cable_voltages` la compare aux potentiels de ses liaisons (`status` : `pass`, `fail`, `not_verified`), comme la vérification `cable_voltage`.
Une ligne regroupe un milieu (`media` de `add_cable` et `set_cable` : `cable`, `conduit`, `pipe`, `hose` ou
`busbar`). Les conducteurs d'une tuyauterie ou d'une ligne de flexibles portent des flexibles, par la `key` de
`list_hoses`, et refusent une liaison électrique, comme un câble refuse un flexible ; un flexible porté par un
conducteur prend le repère de la ligne comme numéro (`-H1`, avec le conducteur, `-H1:2`, quand la ligne en a
plusieurs). `cable_cores` signale un conducteur sur une liaison de l'autre milieu.
Un faisceau possède des lignes (D-AG26) : ses `lines` (ID de lignes) et ses `wires` isolés (clés de liaisons qu'aucune
ligne ne porte) remplacent les `connections` d'un fichier plus ancien, qui y sont déplacées à l'ouverture.
`set_harness_line` (`harness`, `line`, `remove`) fait d'une ligne un membre, de sorte que les liaisons que portent ses
conducteurs sont des fils du faisceau ; `list_harnesses` liste ses `lines`. Une liaison portée par un conducteur entre
dans un faisceau avec toute sa ligne. `create_harness` (`tag`, sinon le prochain repère libre dans `structure`),
`edit_harness` (`tag`, `description`, `part`, `length`) et `delete_harness` créent, modifient et suppriment un faisceau ;
`assign_harness` (`harness`, `connections`) y met des liaisons, chacune par ses deux extrémités (`-S1:13|-K1:A1`) ou par
sa clé, séparées par des points-virgules, et les retire avec un `harness` vide.
`place_harness` (`harness`, `enclosure`) pose un faisceau dans une enveloppe, de sorte que sa topologie enregistrée se
déplace avec elle et que les nœuds de ses connecteurs sont sur leurs appareils, et `release_harness` l'en retire.
Le numéro d'une liaison est sur ses points de définition (les points placés d'abord : sur
une liaison entre deux points de raccordement celui qui est le plus près de sa source le
long des fils, sinon le plus petit ID) ; la vérification `conflicting_definition_points`
signale une liaison dont les points placés donnent des valeurs différentes (elle remplace
la vérification `connection_definitions`). Sur ses fils, il n'y a pas de numéro : placer ou modifier un point met ses autres valeurs
sur les fils (`wires_changed` les compte) mais pas son numéro. `update_wire number=` et la
numérotation des fils écrivent le numéro sur les points de la liaison ; une liaison sans
point reçoit un point placé pour son numéro (`hidden: true`, dessiné seulement comme numéro
de fil). Les numéros de fil d'un fichier plus ancien passent sur de tels points à
l'ouverture.
`get_page`, `trace_wire_routes` et `update_wire` répondent avec le numéro des points.
Lorsque `route_traced` vaut false, la liste des fils est la
portée de propriétés existante à l'échelle du réseau, non un chemin démontré de point à
point. Les pages à jonctions explicites gardent séparés les sommets propres à chaque fil
jusqu'à ce qu'une extrémité valide, une jonction ou un contact directionnel de broche les
réunisse. Ces règles s'appliquent aussi lorsqu'un croisement appartient à un même réseau par
un autre chemin.

`trace_wire_routes` accepte `routes: {"pairs": [{"from": {"symbol": 12, "pin": 0},
"to": {"symbol": 34, "pin": 0}}]}` et renvoie un résultat ordonné pour chaque paire.
Il suit les extrémités dessinées locales exactes, y compris les points d'interruption
virtuels, sans sauter entre des noms de potentiel ou d'interruption égaux. Chaque résultat
a `route_traced` et `wires` avec les identifiants natifs de page/de segment et leurs
propriétés de conducteur. Cela vérifie une dérivation particulière même lorsque la liste de
câblage physique choisit un autre chemin valide à travers un réseau nommé. Une extrémité
invalide ou non connectée n'a pas de chemin suivi.

### Voies complètes de modules d'automate

La fonctionnalité de projet `multi_channel_plc` annonce `UserSymbol.plc_channels`, exposé aussi par `list_symbols`. Chaque définition de voie contient une `key` stable, un `index` directionnel à partir de zéro, une direction `input` facultative, `analog`, `data_type`, `designation`, des `pins` physiques à partir de zéro et une `signal_pin` facultative. Les métadonnées `plc_channel` existantes à une seule voie restent prises en charge. Un point de connexion API seul sans voies (`plc_in`, `plc_out`, `plc_ai`, `plc_ao` et leurs copies) indique sa direction et son signal dans `UserSymbol.plc_point` : `digital_input`, `digital_output`, `analog_input` ou `analog_output`, exposé aussi par `list_symbols`.

Les valeurs d'instance des voies utilisent les clés de propriété à partir de un `function.plc_address[1]`, `function.plc_symbol[1]`, `function.plc_comment[1]` et `function.plc_data_type[1]`. Les définitions de bibliothèque devraient laisser vides les adresses configurées et les noms de signaux. Les blocs de propriétés peuvent référencer ces clés pour afficher la configuration courante. `get_plc_points` renvoie une ligne par voie avec ses indices de broches physiques ; `set_plc_channel` modifie une voie à l'aide d'un identifiant de symbole et d'un indice de voie à partir de zéro. Les clés de ligne des tableaux d'automate utilisent `symbol_id:channel_index` pour les modules complets et conservent les identifiants de symbole numériques pour les anciens points uniques. Les voies vides et sans direction sont exclues des exports de variables d'automate.

### Représentations liées de voies d'automate

La fonctionnalité `linked_plc_channels` ajoute `SymbolInst.plc_bindings`, une table associant des indices de voie à partir de zéro à `{group, primary}`. Un groupe non vide identifie la même voie logique entre les représentations de même repère d'appareil complet. Réglez `primary` sur la représentation électrique dont les broches physiques et l'emplacement doivent servir à la navigation des E/S. Des repères d'appareil complets différents gardent les appareils copiés indépendants.

La vue d'ensemble de l'automate, les décomptes de matériel, les tableaux et les exports de variables utilisent les voies logiques. Les modifications de voie, les modifications de propriétés de voie indexées, le réadressage de cartes et l'import de tables de symboles mettent à jour toutes les vues liées ; une vue diffusée rejette toute la modification de la voie. Les valeurs saisies existantes restent stockées sur chaque vue. Les champs affichés vides peuvent se replier sur une autre vue liée. `get_plc_points` renvoie par défaut les lignes d'E/S logiques ; `representations:true` renvoie toutes les représentations du schéma avec leurs propres valeurs stockées, leurs indices de broches physiques et les métadonnées de liaison, pour une vérification d'import sans perte.

La fonctionnalité `plc_channel_indices` ajoute `ChannelBinding.index` facultatif, le numéro de voie matériel relatif à la carte. Stockez le numéro matériel de la vue d'ensemble du module sur chaque vue liée, même lorsqu'une vue électrique ne contient qu'une seule voie locale. `get_plc_points.hardware_index` expose ce numéro séparément de l'indice `channel` local au symbole qu'utilise `set_plc_channel`. Le réadressage et la désignation de voie logique utilisent le numéro matériel. Les liaisons plus anciennes sans numéro explicite se replient sur la définition de module liée la plus complète, ce qui garde utilisables les projets poursuivis après un réordonnancement des feuilles.

Les articles représentant des modules d'automate complets utilisent un `FunctionTemplate` par voie, avec `PlcInput`, `PlcOutput`, `PlcAnalogInput` ou `PlcAnalogOutput` et les désignations de broches physiques de cette voie. Laissez vides les descriptions de signaux réutilisables. L'utilisation native des fonctions et les calculs de réserve comptent une seule fois les voies de schéma liées et excluent les graphiques d'armoire. `list_device_descriptions` comprend les capacités de fonctions analogiques ; `list_unplaced` reconnaît les voies de module occupées par leur identité matérielle, indépendamment du texte d'adresse configuré.

`set_plc_card` préserve les adresses de voie saisies pour les modifications qui ne touchent que les métadonnées. Fournir `start_byte`, `output_byte`, `readdress:true` ou un `slot` Rockwell reconstruit les adresses à partir de la configuration. Une description de tête importée avec des ports vides et sans bus configuré garde une liste de ports vide ; elle n'acquiert pas d'interface PROFINET déduite.

Les châssis sont des lignes de leur station (`racks` d'une station dans `get_plc_hardware` : numéro, emplacements, article). `set_rack` en crée ou en modifie un, `remove_rack` le supprime et laisse ses cartes sur la station sans châssis. Une carte désigne son châssis par un ID caché ; `set_plc_card` prend le numéro de châssis de la station de la carte et crée le châssis lorsque la station n'en a aucun de ce numéro. `plc_hardware` signale une carte sur un châssis que sa station n'a pas et un emplacement au-delà des emplacements de son châssis.

La structure API (F10.1) : `set_configuration_project` crée, renomme ou supprime un projet de configuration, qui regroupe des stations pour un échange (`configurations` dans `get_plc_hardware`) ; `set_station` le prend comme `configuration`, par son nom, et une station y renvoie par un identifiant caché. `set_plc_card` définit les données de structure d'une carte : `cpu` avec son `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor` et `on_head` (placée sur la station de tête de son châssis ; une station de tête est une carte avec la CPU ou le coupleur de bus), et refuse un repère qui n'est pas un appareil API (une boîte API du schéma, une carte déjà configurée ou un appareil avec un article API). `set_plc_subdevice` modifie jusqu'à 12 sous-appareils d'une carte par leur index (nom, position, octets de début, longueurs de données, adresses de sécurité, désignation de type, index dans le fichier avec son préfixe `D/`, `R/`, `DAP/` ou `M/`). Les cartes d'un châssis sont listées dans l'ordre de son tableau (`cards` d'un châssis) : `move_plc_card` en place une devant une autre, `number_rack` numérote leurs emplacements dans cet ordre à partir de `start` par `step` ; le rapport `plc_racks` liste les cartes de chaque châssis dans cet ordre avec emplacement, désignation de type, nom de la carte (`description` de `set_plc_card`) et rôles. Les noms des projets de configuration et des CPU ne contiennent pas de point. `plc_hardware` signale un projet de configuration sans CPU sur un châssis principal, une CPU sans nom, un nom de CPU utilisé deux fois, une carte sur une station de tête que son châssis n'a pas et des sous-appareils sans nom ni position ou avec un index ou une position utilisés deux fois.

Points API et entraînements (F10.1) : `set_plc_point` définit le groupe de définition de fonction d'un point API (`group` : `io`, `power_supply`, `card_supply` ou `variable`, la propriété `plc.function_group`) et le sous-appareil de sa carte auquel il appartient (`subdevice`, 1 à 12, `plc.subdevice`). Un point d'alimentation (`power_supply`, `card_supply`) n'a pas de sens et ne reçoit pas d'adresse : `get_plc_points` le liste avec le type `PS` ou `CS`, et plusieurs peuvent partager une description. Une carte est adressée à partir de son octet de départ, les points d'un sous-appareil à partir des octets de départ du sous-appareil ; ceux d'un sous-appareil sans octets de départ comptent avec la carte (`readdress`). `set_drive` place une fonction dans un entraînement par un nom (`function.drive[1]` à `function.drive[64]`) ou l'en retire, et définit son type d'appareil (`function.drive_device_type` ; une fonction sans type propre montre celui de son article, `part.drive_device_type`) ; `get_drives` liste les entraînements avec leurs fonctions. `plc_hardware` signale un point qui désigne un sous-appareil que sa carte n'a pas.

Canaux API (F10.2) : `set_plc_point` définit aussi la désignation du canal d'un point (`channel`, la propriété `plc.channel_designation`), son type de signal (`signal_type` : `DI`, `DO`, `AI`, `AO`, `F-DI`, `F-DO`, ou deux d'entre eux comme `DI/DO` pour un point multifonction, `plc.signal_type`), sa plage de signal (`signal_range`, `plc.signal_range`) et son type de données (`data_type`, `plc.data_type`). Un point sans valeur propre montre celle du point que sa carte garde avec sa désignation, puis celle du modèle de fonction de l'article de la carte qu'il remplit : un modèle a les champs facultatifs `channel`, `signal_type`, `signal_range` et `data_type`. `get_plc_points` donne `signal_type`, `signal_range` et `placed` ; un point à deux fonctions a le type des deux (`DI/DO`), sa direction et son adresse restent celles de son symbole. `set_plc_card_point` garde un point sur une carte sans symbole placé (`card`, `designation` unique sur la carte, données de canal, `address`, `symbolic`, `comment` ; `remove`) : `get_plc_points` le liste avec `placed: false` et les fonctions non placées le proposent jusqu'à ce qu'un point de la carte avec sa désignation soit placé. Les fonctions API ouvertes de l'article d'une carte sans description d'appareil y sont aussi proposées, avec leur canal et leur plage de signal. `set_plc_free_address` garde une adresse symbolique libre sur une carte (F10.6) : un état sans canal ni point (`symbolic`, `address` comme `M10.0` ou `MW20`, `data_type`, `comment` ; `new_symbolic`, `remove`). `get_plc_hardware` la liste comme `free_addresses` du module ; les exports table des symboles, IEC 61131-3, TIA Portal, STEP 7 et PLCnext l'écrivent, et l'import d'une table des symboles reprend son nom et son commentaire.

Canaux de sécurité, points d'alimentation et reprise du repère (F10.2) : les points de sécurité d'une carte (type de signal `F-DI` ou `F-DO`, ou la propriété `plc.fail_safe`) qui partagent une désignation de canal forment une paire de canaux de sécurité, dont un point est le point actif (`set_plc_point` `active`, la propriété `plc.active_channel`) ; `get_plc_points` donne `fail_safe` et `active`. `terminal_strips_and_plc` signale une paire sans point actif ou avec plusieurs ; les points d'une paire partagent leur adresse symbolique, qu'aucun autre point ni aucune autre paire ne peut utiliser. Un point d'alimentation (`power_supply`) sans désignation de canal propre affiche le canal du point E/S le plus proche de sa carte au-dessus de lui sur sa page. Un point API seul que l'on place reprend la carte de la boîte d'appareil où il se trouve, puis celle du symbole API dans la direction de recherche de la page (`page.search_direction`, `project.search_direction`), puis la carte placée en dernier.

Adresses symboliques (F10.6) : un point API a trois adresses symboliques. Celle saisie (`symbolic` de `set_plc_point`, la propriété `plc.symbolic`) l'emporte sur celle déterminée ; celle affichée est celle saisie, sinon celle déterminée, et les exports de la table des symboles, les rapports API et le contrôle des adresses symboliques utilisées deux fois prennent celle affichée. Avec le paramètre de projet `project.plc_symbolic_automatic` (`set_setting`), le suivi de cible la détermine : le repère de l'appareil auquel mène la connexion du point à travers les bornes et les connecteurs, sinon la borne ou le connecteur atteint en dernier. Avec `project.plc_symbolic_fallback`, un point dont la recherche ne trouve rien reçoit son adresse. `target_search: false` (la propriété `plc.no_target_search`) saute la recherche, de sorte que l'adresse de repli s'applique. `get_plc_points` donne `symbolic` (celle affichée), `symbolic_entered` et `symbolic_determined`. Une entrée cherche un capteur, un interrupteur ou un contact et passe les actionneurs, une sortie l'inverse, sauf si `project.plc_targets_alike` est activé. Une nouvelle station reçoit le schéma d'adressage de `project.plc_scheme` (`siemens`, `iec` ou `rockwell`) si aucun n'est donné (F10.9). L'éditeur montre ces réglages dans *Paramètres › API*. Une adresse symbolique peut se trouver dans un type de données utilisateur du programme API : `udt_name` et `udt_type` de `set_plc_point` (les propriétés `plc.udt_name` et `plc.udt_type`, sans point). `get_plc_points` donne l'adresse complète dans `symbolic_full` (`Motor1.Start`) ; elle doit être unique dans son espace d'adressage et nomme les variables des exports.

Les plages d'adresses (`areas` d'un module dans `get_plc_hardware`, sous la forme `I0:16` : entrées ou sorties, octet de début, taille en bits) sont dérivées des octets de début et de la description d'une carte. `set_plc_card` prend `areas` pour les enregistrer, ce qui fixe aussi les octets de début ; un nouvel octet de début déplace avec lui les plages enregistrées, et un texte vide revient aux plages dérivées. `plc_hardware` signale deux cartes d'un même espace d'adressage dont les plages partagent un bit. `terminal_strips_and_plc` signale une adresse symbolique utilisée par plus d'un point d'un espace d'adressage, sans tenir compte de la casse.

Un variateur, un îlot de distributeurs ou un convertisseur sur un bus qui n'est pas une station a ses propres ports de bus (`bus_ports` dans `get_plc_hardware` : appareil, port, type, système de bus, adresse). `set_bus_port` en crée ou en modifie un, `remove_bus_port` le supprime avec ses liaisons. `connect_ports` et `disconnect_port` prennent un port sous la forme `station:port` ou `device:port` ; un port sans système de bus rejoint celui de sa liaison. `plc_hardware` contrôle ces appareils comme des stations : une adresse utilisée deux fois, un appareil non relié, un port d'un autre type de bus. Les fichiers AutomationML ne contiennent que des stations.

La conversion du schéma de station comprend les voies numériques des modules complets et leurs représentations liées. Elle conserve chaque décalage d'adresse configuré et chaque nom de signal. Un texte d'adresse personnalisé qui n'est pas une adresse numérique prise en charge reste inchangé.

La fonctionnalité `explicit_panel_mounts` prend en charge `EnclosureKind::Assembly`, un canevas de montage ouvert sans géométrie implicite de coque ou de plaque, et `ItemKind::MountingPlate`, un élément explicite avec une position, une taille et une épaisseur définies par l'auteur. Les éléments de plaque explicites suppriment aussi la plaque par défaut d'une armoire. Les coordonnées restent dans le repère commun de l'enveloppe. `PanelItem.mounted_on` référence un autre élément de la même enveloppe ; `mounting_explicit:true` distingue un élément explicitement libre de l'ancien placement sur rail déduit. `rail_mount_override:true` conserve la référence de l'instance à travers le chargement natif et l'actualisation des articles. `rail_vertical:true` mesure la référence transversale au rail le long de x au lieu de y.

Utilisez `add_enclosure` / `set_enclosure` avec `assembly:true`, `place_mounting_plate`, et `set_panel_item` avec `mounted_on`, les dimensions, `rail_offset`, `clip_on`, `rail_vertical` et `rail_mount_override`. Les déplacements et les changements de profondeur du parent emportent une seule fois les descendants, y compris les supports imbriqués. Les éléments explicitement détachés gardent leur position. Les listes d'éléments exposent les champs de montage. Les copies portables et en motif réaffectent les références de montage internes ; la suppression d'un support détache les enfants qui subsistent. Les rails horizontaux comme verticaux prennent en charge l'accrochage et la disposition. Les données de projet d'origine sans ces champs facultatifs conservent l'ancien comportement.

`list_mounting_points` liste les points de montage d'une armoire avec leur position sur la face : ceux des rails (`line`, `start`, `center`, `end`) et les neuf points (`top_left`, `top`, `top_right`, `left`, `middle`, `right`, `bottom_left`, `bottom`, `bottom_right`) des plaques de montage et, sous l'`id` 0 avec leur `face`, des faces, à l'intérieur de leurs rebords. Il donne aussi les points d'accroche des appareils au clip de rail (`start`, `center`, `end`). Avec un `id`, il donne tous les points d'accroche et de montage de cet élément : les neuf points de son dos et de son avant, et les perçages de son article (`hole1`, `hole2`, …). `mount_panel_item` place un point d'accroche (`handle`) sur un point de montage (`receiver`) de l'élément `support`, ou de la face avec `support` 0. `start`, `center` et `end` accrochent un appareil sur un rail (par défaut le plus proche ; `rail` le désigne aussi), ou sur sa ligne (`line`) à une distance `offset` en mm. Tout autre point d'accroche va sur un point d'une face, d'une plaque de montage, d'un appareil ou d'un accessoire, et le milieu de l'élément doit être sur ce support. L'élément garde la paire (`handle`, `receiver`) quand son support est déplacé et la perd quand il est lui-même écarté du point ; `holds` indique si les deux points coïncident encore.

`set_part_mounting` donne à un article du projet les points de montage de son fabricant : `points` est une liste comme `handle foot 10/95/0; receiver front 0/0/60 45 x 90`, chacun `handle` (point d'accroche) ou `receiver` (point de montage) avec un nom et sa position `x/y/z` en mm depuis l'arête supérieure gauche du dos de l'article (`y` vers le bas, `z` vers l'avant). Un point avec une taille est une surface de placement. La réponse donne les clés : `point:foot` pour un point, `area:front:top_left` et ainsi de suite pour les neuf points d'une surface. Chaque élément de l'article les a à côté des points intégrés, tournés avec lui. Sur un point de son article, un élément peut se trouver là où son milieu n'est pas sur le support. Un point d'accroche devant le dos de l'élément encastre l'élément de cette profondeur dans le support. Les données de l'article ont la liste dans `mounting_data.points`, la colonne CSV est `Mounting points`.

`add_constraint` indique comment des points de deux éléments d'une armoire sont placés l'un par rapport à l'autre : `coincide`, `align`, `distance`, `offset`, `angle`, ou `fix` pour un élément qui reste en place. Un `point` est `origin` (le coin supérieur gauche sur la surface de montage), `start`, `center` ou `end` d'un rail ou d'un clip de rail, ou l'un des neuf points ou un perçage du dos de l'élément ; un `axis` est une direction dans l'armoire. Sans `value`, la valeur actuelle est prise. `list_constraints` donne la valeur mesurée et l'état `state` (`satisfied`, `broken`). Aucun élément ne suit une contrainte : la vérification `layout_constraints` signale une contrainte non respectée, sauf si `driving` vaut false, et une contrainte dont l'élément a été supprimé. `edit_constraint` et `delete_constraint` la modifient et la suppriment.

`add_panel_dimension` dessine une cotation (`kind` : `horizontal`, `vertical` ou `aligned`) sur une face (`face`) d'une armoire. Chaque extrémité est un emplacement en mm (`x1`, `y1` et `x2`, `y2`) ou un point d'un élément (`item`, `point` et `other`, `other_point` ; l'élément 0 est la face), qu'elle suit alors. `offset` est la distance de la ligne au premier point. `list_panel_dimensions` donne la `length` en mm et le `text` dans les unités de l'implantation, que `set_layout_units` choisit : `mm`, `in` ou `fraction`. Toutes les autres commandes restent en mm.

`save_layout_view` conserve une vue de la vue 3D sous le nom `view` : son armoire (`enclosure`), la direction du regard (`yaw` et `pitch` en degrés), la `distance` en mm au point regardé (`x`, `y`, `z`) et les réglages d'affichage activés (`shown`). Sans `distance`, tout ce qui est affiché est ajusté. `section_axis`, `section_at` et `section_flip` l'ouvrent selon un plan. Une vue du même nom est remplacée. `set_layout_view` lui donne un nouveau nom (`new_name`) ou en fait la vue d'accueil (`home`) de son armoire, `delete_layout_view` la supprime et `list_layout_views` les liste toutes. Seul l'éditeur affiche une vue.

Un élément d'un appareil dans l'implantation d'armoire figure deux fois dans `list_placements` (feuille de route 2.26), comme `panel_2d` et comme `layout_3d`, avec le même `id` : c'est un seul élément, et une modification se voit dans les deux. La ligne `layout_3d` a en plus sa pose `pose` dans l'armoire, sa taille `size` le long de ses propres axes, `support` avec l'`id` du rail, de la platine ou de l'appareil sur lequel il est monté et sa pose par rapport à celui-ci, et `room` avec le nom `name` du local où se trouve l'armoire et sa pose dans ce local ; sinon `support` et `room` sont `null`. Une pose est un emplacement `at` en mm et une rotation `rotation` sous forme de quaternion `[x, y, z, w]`, dans les coordonnées de la vue 3D : x vers la droite, y vers le haut depuis le bas de l'armoire, z vers l'avant. Les axes propres partent du coin arrière inférieur gauche ; pour un rail, x suit le rail. Un client qui compte les éléments compte chaque `id` une seule fois.

La fonctionnalité `individual_panel_terminals` ajoute `PanelItem.terminal` : une désignation non vide lie une empreinte et son propre article à une borne d'un bornier. Vide conserve l'implantation du bornier entier. Les points physiques, les maillages, le câblage virtuel et les extrémités de câble 3D résolvent chaque borne séparément ; des placements répétés ambigus ne sélectionnent pas un élément arbitraire. Les articles sélectionnés propres à une fonction pilotent aussi l'implantation des borniers. `place_panel_device` crée un appareil ou une borne aux dimensions explicites ; `set_panel_item` peut modifier sa désignation de borne. `place_panel_device` refuse un appareil entier ou une borne déjà placés ; les empreintes avec `single_part` ou sans repère peuvent se répéter. `get_panel_points` expose les points physiques générés ou exacts par l'API commune.

La fonctionnalité `explicit_panel_geometry` conserve `PanelItem.single_part` : l'empreinte ne représente que son propre article de catalogue, même sans désignation de borne. Des dimensions de catalogue manquantes peuvent générer des points de raccordement non exacts à l'aide de l'empreinte de l'instance, sans réécrire le catalogue. Plusieurs vues physiques ne se résolvent par l'article sélectionné que s'il est unique. `Enclosure.no_implicit_plate` supprime la plaque par défaut, tandis que `mounting_origin: [x,y,z]` donne une référence explicite de face de montage en coordonnées de l'enveloppe. Les ensembles ouverts prennent par défaut la référence zéro et toute l'étendue du canevas ; leurs espaces de cheminement n'ont pas de parois d'armoire. Les commandes d'ajout/de réglage d'enveloppe exposent `implicit_plate`, `mounting_origin` (objet avec x/y/z ; vide réinitialise) `mounting_size` (objet avec width/height pour une plaque qui n'est pas centrée ; vide réinitialise) et `door_hinge` (`left` ou `right`, le bord où la porte est articulée, vue de face), et les commandes de placement/de modification d'appareil exposent `single_part`. Les plaques explicites apportent leur propre article à la nomenclature.

`similar_enclosures` liste les dix armoires du projet les plus semblables à une armoire `enclosure`, chacune avec son `id`, son `percent`, les `pairs` d'éléments qui vont ensemble et le nombre de ses `items`. `take_over_enclosure` donne à une armoire les plans de montage, la surface de la plaque et les réglages d'éléments d'un modèle `template` (le nom ou l'`id` d'une armoire) qui lui manquent. La réponse donne les nouveaux `planes`, si la `plate` a été définie, les `items_changed` et, dans `open`, ce qui reste à faire à la main, chaque fois avec une raison `reason` et les ID de ses `items`.

La fonctionnalité `mounting_planes` conserve `Enclosure.planes`, les plans de montage d'une armoire (`id`, `name`, `kind` `plate`, `partition` ou `swing_frame`, la face `base` à laquelle ils sont parallèles, `x`, `y`, `w`, `h`, `distance`, `thickness`, `part`, `standoff` (vide : l'entretoise du catalogue de la longueur de `distance`), `hinge`), et la valeur de face `{"Plane":[id, side]}` des éléments situés sur le côté 0 ou 1 d'un tel plan ; leurs coordonnées sont mesurées sur la tôle telle que ce côté est vu. Utilisez `add_mounting_plane`, `set_mounting_plane`, `remove_mounting_plane` et `list_mounting_planes`, ainsi que les clés de face `plane1a`, `plane1b`, … partout où une commande prend une `face` ; `mount_in_rack` prend `side` `rear` pour les montants arrière d'une baie 19 pouces. Un hôte sans cette fonctionnalité ne peut pas lire un projet qui utilise des plans de montage.

La fonctionnalité `internal_separation` ajoute le type de plan `barrier` (une protection en matériau isolant qui divise l'armoire comme une `partition`) et `Enclosure.separation`, la forme de séparation interne d'une armoire selon l'IEC 61439-2 (`Form1`, `Form2a`, `Form2b`, `Form3a`, `Form3b`, `Form4a`, `Form4b` ; absente : non déclarée). Utilisez `set_enclosure` avec `separation` (`2b`, vide pour l'effacer) et `list_compartments` ; la vérification `separation` signale ce que la forme n'admet pas. Un hôte sans la fonctionnalité ne peut pas lire un projet avec des barrières.


La fonctionnalité `cached_impossible_routes` ajoute `layout.routing.reuse_failed_searches` (false par défaut), exposé aussi par la commande `routing_rules`. Un projet peut explicitement conserver les résultats de recherches anticipées impossibles après des changements de remplissage des goulottes, au lieu de répéter des recherches exhaustives. Les projets ordinaires gardent le comportement de nouvelle tentative existant. Les chemins réussis mis en cache exigent toujours les contrôles de capacité et de distance.

La fonctionnalité `literal_part_quantities` ajoute `PartRef.total`. Une valeur true fait de
`count` la quantité littérale pour tout l'appareil/le bornier (y compris un zéro explicite),
au lieu de multiplier les articles de borne par les positions du bornier. La valeur false
par défaut préserve l'ancien comptage, y compris l'ancienne valeur par défaut qui prend zéro
pour un. Les références automatiques primaires et les références littérales supplémentaires
peuvent utiliser le même numéro d'article ; leurs quantités s'additionnent, de sorte que les
bornes nouvellement dessinées augmentent toujours le matériel primaire sans multiplier les
réserves. Les appareils littéraux de matériel seul apparaissent aussi dans `list_devices`
et dans la nomenclature.
Les commandes communes `add_device_part` et `set_device_part_quantity` exposent à la fois
le nombre et le mode ; la seconde utilise un indice d'affectation à partir de 1. L'éditeur
des articles d'appareil expose aussi l'indicateur de quantité totale. Les références
littérales à zéro n'apportent ni capacité de fonction, ni pièces, ni poids, ni puissance
dissipée, ni quantité de matériel.

Chaque `PartRef` est une ligne de son appareil avec son propre `id` (feuille de route 2.22),
un `role` (`main`, `further` ou `accessory` ; au plus un `main` par appareil) et, pour un
accessoire, `accessory_of`, l'ID de la ligne qu'il accompagne. Une ligne écrite sans ID en
reçoit un quand le projet synchronise ses ID, avec son rôle tiré des données d'article.
`list_devices` donne `id` et `role` pour chaque ligne. `replace_device_part` donne un autre
article à une ligne et garde son ID ; `remove_device_part` supprime une ligne avec ses
accessoires. Un projet avec des références d'article est écrit dans le format de fichier le
plus récent. Les `required_accessories` d'un article (un sous-ensemble de ses `accessories`)
viennent avec lui : `select_part` ajoute ceux qui manquent à sa ligne principale comme ses
lignes d'accessoire, sauf si le réglage `project.skip_required_accessories` est activé, et
les liste dans `accessories` ; `add_accessories` ajoute ceux qui manquent encore à un
appareil ; la vérification `required_accessories` signale un article sans l'un d'eux.
`replace_part` et `replace_device_part` ajoutent de même ceux du nouvel article.

`select_part` et `assign_part` d'un article de base prennent sa variante dont la `variant_rule` s'applique à
l'appareil (feuille de route 4.4) ; `part` de la réponse de `select_part` est l'article pris. `select_variants` suit à
nouveau les règles pour un `tag` ou tous les appareils et liste `changed` (`tag`, `old`, `part`) et `problems`.
`set_part_data` définit `description` et `note` d'un article du projet par `language`, son `price` et son
`price_unit` par `currency` et sa `variant_rule`. Les données de l'article les ont comme `descriptions`, `notes`
(par code de langue) et `prices` (par devise, chacun `price` et `price_unit`) à côté de `description`, `note` et
`price` ; le réglage `project.part_currency` choisit la devise que montrent les rapports et les exports.

`paste_part_data` reporte des `areas` des données de l'article `from` sur plusieurs `parts` du projet en une étape :
`texts`, `classification`, `purchasing`, `technical`, `documents`, `mounting`, `functions`, `macros`, `accessories`,
`components`, `graphics` et `lifecycle`. Un domaine est repris en entier ; les numéros et le fabricant restent. La
réponse donne `changed` (`part`, `areas`). `compare_parts` donne 2 à 10 `parts` valeur par valeur comme `rows` (`field`,
`area`, `key` d'une valeur technique, `values` dans l'ordre des articles, `differs`), avec `differences` seulement celles qui diffèrent.
`copy_project_part` fait de l'article `part` un nouvel article `to` et copie aussi ses `variants` (ou `all_variants`) :
elles appartiennent à la copie, et la réponse a leurs nouveaux numéros.

`set_part_macro` donne à un article du projet les macros de son fabricant (`native_macro` des données de
l'article) : `macro` est une macro de fenêtre en JSON, `panel_macro` le nom d'une macro 3D du projet avec un
élément de l'article ; sans l'une ni l'autre, l'article n'en a pas. `place_part` sans `variant` ni `tag` dessine
alors la macro de fenêtre, et la réponse a ses `ids`, `macro_box` et le `tag` de l'appareil, ainsi que
`note` quand une norme du projet a une autre macro de ce nom : `update_macro` dessinerait celle-là
à sa place.
`place_cabinet_device` et `place_accessory` apportent les autres éléments de la macro 3D, dans un groupe avec
l'élément placé, et les listent dans `macro_items` ; un appareil placé de nouveau est seulement déplacé,
sur la même face avec ce qui est monté dessus.

`list_part_functions` donne les fonctions d'un article du projet : `function` (son numéro), `kind`, `pins`,
`description`, `symbol`, `default` et `sizes` (des orifices d'un article fluidique ; `set_part_function` les définit aussi). `set_part_function` définit le `symbol` avec lequel la `function` est placée (la
clé d'un symbole intégré, d'un symbole du projet ou d'une variante de symbole de l'article, avec autant de points de
connexion ; vide pour le symbole intégré de son type) et avec `default` la fonction que `place_part` place ; la réponse
est la liste. `open_templates` montre le `symbol` d'un modèle qui en nomme un, et `place_open_template` le place.

`copy_part_symbols` met dans les données de l'article (`symbols`) des copies des symboles de projet qu'il nomme, avec la
`date` donnée ; `list_part_functions` les donne sous `symbols` (`key`, `name`, `from_key`, `from_name`, `date`).
`save_project_part` apporte les copies de son article dans le projet. Quand le projet a un autre dessin sous la clé,
`clash` décide : `rename` (la copie vient sous une nouvelle clé, que l'article nomme alors ; la valeur par défaut, sauf
pour un article que le projet a déjà avec son propre symbole), `keep` ou `replace`. `use_part_symbols` change cette réponse
plus tard. `parts_save` enregistre les données de l'article telles quelles : appelez `copy_part_symbols` avant qu'un
article du projet aille ainsi sur le serveur d'articles.

`list_part_variants` donne les variantes de symbole qu'un import EPLAN a données à un article du projet
(`eplan_variants` des données de l'article) : `key`, `name`, `description`, `function_type`, `plc_channel`, `default`,
`placeable`, `warnings`, `unresolved` et l'`error` d'une macro qui n'a pas pu être lue. `set_part_variant_default` fait
de la `variant` de cette clé celle que `place_part` place sans `variant`, `remove_part_variant` la retire ; les deux
répondent avec la liste. Les données de l'article gardent ces choix dans `eplan_choices` (`default`, `removed`), afin
qu'un nouvel import ne les annule pas. Les types de fonction des variantes restent tels qu'importés.
Quand il manque au symbole importé que `place_part` place des pôles d'un disjoncteur, d'un disjoncteur-moteur ou d'un
interrupteur principal, la réponse les donne dans `missing_poles`, avec une `note` et, dans `built_in_symbol`, la clé qui
place le symbole intégré comme `variant` ; l'éditeur demande à l'utilisateur.

`place_part` et `assign_part` ajoutent les accessoires obligatoires d'un article que l'appareil
n'avait pas, et listent ceux ajoutés dans `accessories` et ceux encore à choisir dans
`offered_accessories` (`select_part` aussi). Une liste d'accessoires partagée est un enregistrement
d'article avec `accessory_list` (`choice` : un de ses accessoires doit être choisi quand la liste est
obligatoire, `complete` : tous viennent avec l'article) : son `number` est la clé à laquelle renvoient
les `accessories` et `required_accessories` des articles, sa `description` le nom, ses `components` les
accessoires avec leurs quantités. `list_accessory_lists` donne les listes, `set_accessory_list` en crée
ou en modifie une, `set_part_accessory` et `remove_part_accessory` modifient les accessoires d'un
article du projet, et `add_accessory` avec la clé d'une liste ajoute tous ses accessoires.

Une fonction garde le modèle de fonctions auquel elle a été associée : `template` de son
symbole, le numéro du modèle parmi les modèles des articles de l'appareil (à partir de 1 ; 0 ou
absent signifie aucun). L'association le prend avant les désignations de points de connexion,
et `select_part` le fixe sur les fonctions qu'il associe. `open_templates` liste les modèles
qu'aucune fonction ne complète, chacun avec son numéro `template` ; `unpaired_functions` liste
les fonctions qu'aucun modèle ne fournit ; `place_open_template` place une fonction à partir
d'un modèle libre (sans `template`, le premier) à `page`, `x` et `y`, avec les désignations du
modèle, et fixe son `template` ; `place_open_functions` place toutes les fonctions libres en une
étape, chacune décalée de `dx` et `dy` par rapport à la précédente. Un projet avec une telle fonction est écrit dans le format de
fichier le plus récent.

`Enclosure.device_tag` lie un corps physique à son affectation d'appareil primaire, comme
le `tag` sur un élément structurel d'armoire. Leur article automatique primaire est compté
par l'implantation physique, les articles littéraux supplémentaires étant comptés à part.
Changer l'article physique par `set_enclosure`, `set_panel_item` ou un remplacement de
profilé met à jour son affectation primaire et les liaisons d'articles de fonction tout en
conservant les réserves littérales. Les commandes d'ajout/de réglage d'enveloppe exposent
`device_tag` ; les modifications d'éléments exposent `part`.

La fonctionnalité `material_ownership` ajoute `owner_device` et `bom_excluded` aux éléments
d'armoire et aux enveloppes, exposés par les commandes d'interrogation et de modification
de l'armoire. La propriété consigne l'appareil qui rend compte d'un article et ne change
jamais `mounted_on`. Une exclusion de placement ne supprime que son entrée de matériel
physique ; les propriétés d'appareil modifiables
`device.material_owner` et `device.exclude_from_bom` conservent les appareils de matériel
seul et peuvent supprimer tout le matériel affecté à un appareil. Les références de
propriétaire suivent le renommage des appareils. Les macros d'armoire réutilisables effacent
les repères de propriétaires externes et conservent l'exclusion de placement explicite. Les
interrogations de l'armoire exposent `mounting_height` au-dessus du support explicite
(null si inconnu) ; les entretoises générées des rails sur un support explicite utilisent
cette hauteur et exigent
`layout.hardware`, au lieu de traiter l'épaisseur du support comme une entretoise.

Les liaisons d'appareils d'armoire participent aussi à `list_devices` et à la nomenclature
lorsqu'aucune fonction de schéma n'est dessinée, indépendamment de tout article
supplémentaire. Une borne placée individuellement et pas encore représentée dans le schéma
apporte son article primaire une fois par désignation de borne. Des vues physiques répétées
et le fait de dessiner ensuite la même borne n'ajoutent pas une autre pièce. Le placement
existant du bornier entier garde son développement des bornes du schéma.

La fonctionnalité `portable_macro_materials` garantit que l'insertion de macros portables
préserve les valeurs de propriétés d'appareil et les références automatiques et littérales
distinctes au même article, y compris zéro. Lors de l'extension d'un
appareil existant, les modes de référence et les propriétés manquants sont complétés tandis
que les quantités et les valeurs de propriétés locales restent inchangées. Les articles que
l'appareil n'utilise pas ne sont ajoutés que s'il n'en a encore aucun ou si une fonction du clip les sélectionne, sauf demande explicite décrite ci-dessous. Les propriétaires de matériel à l'intérieur d'un clip
suivent la structure de la page cible et le renommage en cas de collision ; les
propriétaires externes sont effacés. Les repères d'appareil entrants sont réservés avant
d'attribuer des remplacements, y compris les repères existants de matériel seul. Les vues
auxiliaires conductrices suivent leur repère maître.
Les espaces réservés des propriétés d'appareil se résolvent avec les repères de macro et
les numéros d'article.

La fonctionnalité `explicit_macro_part_additions` ajoute `Clip.device_part_additions` facultatif, une table associant des repères d'appareil à des tableaux de numéros d'article. Elle demande explicitement d'ajouter les références **littérales** d'accessoires manquantes déjà présentes dans les `devices[tag].parts` correspondants du clip. Elle ne peut pas ajouter un article non affecté ou une référence automatique, remplacer un article existant ni écraser une quantité locale. Sans cette table, le collage et l'insertion de macros gardent les règles ci-dessus pour les appareils existants. Les repères et les numéros prennent en charge les paramètres de macro, la structure cible et le renommage en cas de collision. C'est une intention d'insertion, non une instruction de modifier les valeurs par défaut ordinaires de copier/coller du projet.

La fonctionnalité `per_wire_junctions` ajoute `Wire.explicit_junctions` facultatif : omis,
il hérite de `page.explicit_wire_junctions`, true exige des contacts de jonction dessinés,
et false permet des contacts en T implicites. Les liaisons implicites d'un fil avec
l'intérieur d'un autre exigent que les deux conducteurs les permettent ; les jonctions
explicites et les extrémités enregistrées se connectent toujours. Les rattachements du côté
des broches utilisent la règle du conducteur concerné. Un fil explicite
active aussi les cibles physiques dessinées sur son réseau électrique.
Les commandes communes add_wire, connect, route et update_wire acceptent
`junction_policy: inherit|explicit|implicit`. update_wire renvoie cette règle ;
les interrogations de page et les clips portables conservent le champ natif facultatif.
L'éditeur propose les mêmes choix dans les propriétés du fil. L'insertion d'une macro
explicite ne change jamais le réglage de la page ni les autres fils. Le cache d'analyse suit
les modifications de règle, et le nettoyage des fils comme la fusion des fils colinéaires
préservent les règles et les propriétés différentes.

`apply_cable_part` (`cable`, `part`) applique un article du projet ou du catalogue intégré à
un câble existant. Il utilise la même opération que l'éditeur, y compris le type, les noms
d'âmes fournis et la section, et `Outer diameter` des caractéristiques techniques en
millimètres. Des diamètres manquants ou invalides remettent la valeur forcée à zéro, de
sorte que le cheminement utilise son estimation. Il renvoie les champs de câble configurés
et `diameter_mm` (zéro signifie estimé), et rejette les noms de câble ou d'article inconnus
sans changer l'état.

`list_cable_parts` ne prend aucun paramètre et renvoie les articles de câble disponibles
parmi les articles du projet et le catalogue intégré, triés par numéro et sans doublons.
Les définitions du projet ont la priorité, y compris une modification locale du groupe de
produits. Les lignes comprennent le numéro, le type, la description, le fabricant, les âmes
fournies et la section, et un `diameter_mm` déclaré positif ou null. L'éditeur applique la
même priorité avec sa base de données d'articles configurée.

La fonctionnalité `portable_cables` transporte les inventaires de câbles et les articles
locaux qu'ils référencent dans `Clip.cables`. Le copier/coller et l'insertion de macros
attribuent de nouveaux identifiants de câble et des repères sans collision dans la
structure de destination, en réaffectant de façon cohérente les symboles marqueurs, les
fils, les définitions de connexion et les lignes de définition de câble. Les affectations
d'âmes ne sont conservées que pour les câbles appartenant au clip. Les anciens clips sans
définitions de câble continuent d'effacer les références de fil/d'âme. Les champs de texte
de câble prennent aussi en charge les espaces réservés de macro natifs. Ce comportement est
commun à toutes les interfaces.

Une référence d'article de fonction explicite peut résoudre l'article de câble
correspondant lorsque le même repère a aussi un enregistrement ordinaire de matériel
d'appareil. L'article sélectionné doit correspondre à une affectation réelle ; les
références inconnues restent invalides. Le matériel de câble reste dans l'inventaire des
câbles au lieu d'être dupliqué dans la nomenclature ordinaire des appareils.

Les résultats de connexions physiques peuvent contenir plus d'une fois la même paire
d'extrémités lorsque des âmes de câble séparées ont des chemins dessinés simples et
distincts. Chaque connexion conserve ses propres identifiants de fil et ses propriétés de
câble/d'âme pour les rapports et le cheminement. Un tronçon en cul-de-sac n'est pas traité
comme une connexion complète supplémentaire. Les commandes de connexion existantes et le
registre des rapports exposent ce comportement dans chaque interface.

La commande commune `apply_cable_part` met à jour les références explicites de fonctions
placées qui n'appartenaient qu'à l'article de câble précédent. Les références à un article
d'appareil ordinaire sous le même repère, et les références explicites invalides ou sans
rapport, sont préservées. L'éditeur de câbles utilise la même opération de référence d'âme
pour la sélection dans le catalogue et les modifications directes du numéro d'article. La
longueur et les affectations de conducteurs sont conservées lors de l'application des
données de câble du catalogue.

La fonctionnalité d'hôte `macro_definition_parameters` étend les espaces réservés de macro
natifs aux lettres des définitions de symboles portables, aux libellés/textes de
fonction/propriétés par défaut, aux libellés de broches, aux primitives de texte et aux
lignes littérales des blocs d'attributs. Les clés de symbole, les clés de propriété, les
images encodées et les métadonnées source brutes conservent leur identité. La résolution
opère sur une copie du clip avant l'installation et est commune au bureau, à la CLI et à
MCP. Les importateurs qui convertissent des paramètres de modèles source devraient exiger
cette fonctionnalité, afin que des hôtes plus anciens ne laissent pas des graphiques
statiques incohérents avec les instances résolues.

`insert_macro` accepte des `values` facultatives, un objet associant des noms d'espaces
réservés à des chaînes. Il résout ensemble les champs d'instance et de définition portable
avant le collage ; les espaces réservés inconnus restent littéraux. Des valeurs invalides
qui ne sont pas des chaînes échouent avant toute modification. Omettre le paramètre
préserve le texte de modèle non résolu existant. Cette option est disponible par le
registre commun dans chaque interface.

`macro` peut être omis : `insert_macro` et `update_macro` prennent alors la macro `name` du
projet, celle de la première de ses normes qui en contient une, sinon la copie que General
garde (type `component_class`). Une macro de ce nom dans une norme placée avant General, ou
une macro épinglée, passe aussi avant celle donnée dans `macro` ; les réponses des deux
nomment la norme (`standard`) d'où vient la macro, `null` pour celle donnée (`update_macro`
aussi pour la copie d'un projet qui n'a ni norme ni épinglage pour elle).

`macro` peut aussi être une bibliothèque de macros (l'export JSON de l'éditeur) : `name`
choisit la macro, qui peut être omise quand la bibliothèque n'en contient qu'une, et
`variant` l'une de ses variantes (par défaut la première). Elle est collée en `x` / `y` et enregistrée comme boîte de macro (`macro_box` de la réponse),
comme lors de son placement dans l'éditeur ; une macro d'une page entière est insérée comme nouvelle
page après `page` (`page` de la réponse). `make_macro` renvoie la macro d'éléments d'une
page (`ids`) ou de la page entière avec les définitions de symboles, appareils, câbles et
articles qu'elle utilise, sans modifier le projet. `handle_x` et `handle_y` (mm sur cette page, les deux ou aucun) définissent sa poignée
d'insertion, le point placé en `x` / `y` ; la macro la garde dans `clip.anchor`, absent sans poignée. `pages` (noms de pages séparés par des
virgules, pas avec `ids`) fait une macro de `page` et de ces pages : son `kind` est `Pages`, et `pages` contient les suivantes (`clip`,
`page_description`, `representation`), dont les données de projet sont dans le `clip` de la première. `insert_macro` les insère toutes et
les nomme dans `pages`, sans boîte de macro.

Une macro peut contenir plusieurs types de représentation (`representations`) :
multifilaire (ses propres éléments si `representation` ne nomme pas un autre type),
unifilaire, implantation (`panel_2d`) et préplanification. `insert_macro` place celui
de la page : les éléments unifilaires sur une page de vue d'ensemble, les éléments
d'implantation sur une implantation (dans l'armoire qu'elle montre, `items` de la
réponse), les éléments multifilaires sur toute autre page ; avec `segment` au lieu de
`page`, il ajoute les appareils planifiés à ce segment de préplanification (`planned`
de la réponse). Une page dont la macro n'a pas le type reçoit les propres éléments de la
macro ; une implantation ou un segment la refuse. `representation` de la réponse nomme
le type placé. `set_macro_representation` renvoie la macro avec un type ajouté à partir
d'éléments d'une page (`ids`), d'éléments d'une implantation ou des appareils planifiés
d'un `segment`, sans modifier le projet.

Dans un projet de macros (propriété de projet `project.macro_project` à `true`),
`define_macro_box` fait des éléments d'une page de dessin (`ids`) une boîte de macro avec
`name`, `variant` et `representation` (`multi_line` ou `single_line`, par défaut celui de
la page), et `generate_macros` renvoie les macros du projet sans le modifier : chaque
boîte une macro de fenêtre, chaque page avec `page.macro_name` une macro de page, les
boîtes d'un même nom ses variantes et types de représentation (`macros`, `files`,
`library`). L'ordre et le contenu sont les mêmes pour le même projet. L'outil de ligne
de commande `generate_macro_files` écrit les fichiers dans `folder`.

Une macro avec des paramètres les prend aussi dans `values`, sous forme de chaînes, de
nombres ou de booléens, et `preset` nomme l'un de ses jeux de valeurs. Des valeurs
qu'aucune combinaison de la macro n'a échouent avant toute modification, de même que des
noms qu'elle ne connaît pas. `define_macro` donne à une macro ses `parameters`,
`combinations`, `bindings`, `presets` et les clés de ses `children`, les vérifie et renvoie
la macro ; sans aucun d'eux, elle liste ce que la macro a.
Un autre type de représentation d'une macro avec des paramètres prend leurs valeurs dans ses
espaces réservés et dans les entrées de ses symboles ; ses liaisons n'atteignent que ses
propres dessins.

`set_macro_values` (`macro_box` : l'identifiant donné par `insert_macro` ou `list_macro_boxes`,
`values` : `{"outlets": 3, "usb": null}`) modifie sur place les valeurs d'une macro placée,
en une étape ; null retire une valeur, celles qui ne sont pas nommées restent. `preset` nomme un jeu de valeurs de la macro,
sur lequel `values` priment ; l'un des deux est nécessaire. `macro` (la macro ou une bibliothèque, JSON) est nécessaire pour
une macro sans paramètres, que le projet ne garde pas.
Elle renvoie les identifiants `added` et `removed`, `removed_devices`, `overwritten` (valeurs
saisies à la main que la macro a remplacées, avec `id` ou `device`, `property` et l'ancienne
`value`) et `left` (fils et graphiques modifiés à la main qui restent tels quels ;
bornes, broches de connecteur et points d'API qui gardent leur numéro ou adresse là où la macro
en a maintenant un autre).
`set_symbol_inputs` refuse une entrée donnée par une macro.

`set_macro_box_items` (`macro_box`, `add`, `release` : identifiants d'éléments de sa page) prend des éléments dans une boîte de
macro, en les retirant d'une autre où ils se trouvent (sauf si elle entoure la boîte), ou les en libère, et renvoie les `ids` qu'elle a alors et combien ont changé
(`changed`). `remove_macro_boxes` (`macro_box`, `name` ou `all`) supprime des boîtes et laisse leurs éléments ; elle renvoie les
identifiants `removed` et combien restent sur des pages validées ou gardées par une section de travail (`locked`).

`set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) modifie les données d'une boîte de macro ; ce qui
n'est pas indiqué reste, une valeur vide est retirée. `define_macro_box`, `make_macro` et `define_macro` prennent les mêmes,
`list_macro_boxes` les donne. Dans le JSON d'une macro elles sont dans `data` (`version`, `source_project`, `reference`), omises si vides. Une
boîte est obsolète quand sa macro a une autre `version`, si les deux en ont une. `update_macro` indique dans `data_replaced` ce qui avait
été saisi dans les boîtes (`macro_box` avec les valeurs d'avant) et qui est maintenant celui de la macro.

`set_macro_update_scheme` garde un schéma des boîtes de macro qu'une mise à jour prend (`macros`, `pages` : listes de noms avec `*` et `?`,
vides : tout ; `new_version` : seulement les macros qui indiquent une autre version que la boîte), un élément de bibliothèque du type
`macro_update_scheme` ; `list_macro_update_schemes` les liste avec `boxes`, le nombre de boîtes auxquelles leurs noms correspondent, et
`unmatched`, les noms que rien n'a dans le projet. `update_macro` avec `scheme` ne met à jour que celles de ses boîtes que le schéma
prend. Le projet garde une seule macro à paramètres par nom : si le schéma ne prend que certaines de ses boîtes, aucune n'est mise à jour
et `refused` le dit.

`define_macro` prend aussi `components`, les macros qu'une macro contient, dans un tableau
`items` avec `key`, `macro`, `count`, `enable`, `values` et `structure` ; `macro` doit alors
être la bibliothèque avec leurs macros, sauf si le projet les garde. `show_component_tree`
les résout pour les `values` données et renvoie `components`, une liste depuis le haut avec
`path`, `macro`, `values`, `structure`, `page`, `state` (`on`, `off` ou `error`), `error` et
`pin`. Elle ne change rien.

`create_config_instance` (`name`, `macro` : le nom d'une macro, `library` : la bibliothèque de
macros qui la contient avec celles qu'elle contient, facultative quand le projet les garde,
`values`, `structure`, `section`) crée une configuration. `set_config_values` (`instance` : nom ou
identifiant, `values`, `structure`, `section`) la modifie ; null retire une valeur, celles qui ne
sont pas nommées restent. `pin_component` (`instance`, `path`, `pin` : `on`, `off`, `detached` ou
`none`) décide pour un composant. Ces commandes et `list_config_instances` répondent avec `id`,
`name`, `macro`, `values`, `structure`, `section`, `pins`, `components` (combien sont actifs) et
`errors` (`path` et `error`) ; `show_component_tree` avec `instance` à la place de la macro donne
l'arbre entier. `generate_configuration` (`instance`, `replace`, `dry_run`) fait suivre les pages de la configuration et
répond avec `inserted`, `changed` et `deleted` (`path`, `page` et `id`), `conflicts` (de même avec
`reason`, la raison : les pages qui restent telles quelles, et les symboles, textes et
descriptions modifiés à la main sur les pages qui suivent, avec `child`, la clé dans la macro,
`item`, l'ID, et `name`), `replaced` (ce que `replace` a écrasé, voir plus bas), `kept_devices` (les repères des
appareils et câbles de pages supprimées dont les données ont été modifiées à la main et restent)
et `errors`. Avec `dry_run`, la réponse est la même et rien n'est modifié ; `batch` avec `dry_run`
liste les modifications de chaque objet. `made_by` répond pour une telle page
avec `instance`, `configuration` (son nom) et `path` à la place de `rule` et `number`.
`delete_config_instance` (`instance`, `pages` : `keep` ou `delete`, nécessaire quand il y a des
pages générées) supprime la configuration et répond avec leurs noms. Chacune est une étape.

`replace` est une liste de ce qui doit redevenir tel que généré bien que modifié à la main : ID de
pages, de symboles et de textes, ou entrées de `conflicts` telles quelles (`id`, la page, et
`child` ; un `child` vide est la description, aucun la page entière). Chaque entrée de `replaced` a
`path`, `page`, `id`, `kind` (`page` : supprimée avec ce qu'elle contenait ; `child` : un symbole,
un texte ou la description ; `item` : un autre élément ; `data` : les données d'un appareil ou d'un
câble), `child`, `item`, `name` et `was`, les anciennes valeurs des champs et propriétés qui
étaient autres (vide pour ce qui avait été supprimé). Ce qui ne peut pas être remplacé reste dans `conflicts` avec la raison.
`detach_generated` (`objects` : une telle liste) le retire de l'ensemble généré en une étape et
répond avec `detached` : `path`, `page`, `id` et `children`, les clés retirées, ou null pour la
page, dont le composant est alors fixé à `detached`.

`convert_configurator` (`library` : la bibliothèque de macros avec les macros des règles,
facultative quand le projet les conserve, `name`) fait des options et des règles du
configurateur une macro et une configuration et répond avec `instance`, `name`, `renamed`
(`option` et `parameter` : les options qui ont reçu un autre nom), `kept_options` (celles que
lit la condition d'une option de projet), `pages` et `outdated` (`path`, `page` et `id` ; la
prochaine exécution modifie ou supprime ces dernières). Un refus nomme les raisons, une
par ligne.

La fonctionnalité d'hôte `parallel_cable_cores` confirme que les consommateurs de
connexions physiques conservent des chemins d'âmes parallèles distincts tels qu'ils ont été
dessinés. Les importateurs doivent vérifier l'hôte en cours d'exécution ainsi que toute CLI
de vérification séparée avant d'accepter des circuits contenant des âmes de câble
affectées ; un vérificateur plus récent ne peut pas mettre à jour le moteur de rapports
d'un éditeur plus ancien.

La fonctionnalité `page_property_blocks` résout les propriétés de projet/de page dans les
blocs d'attributs de symbole à l'aide de leur contexte de dessin placé. Les autres champs
conservent la sélection de fonction, y compris l'article sélectionné. `page.local_name`, en
lecture seule, renvoie le numéro de page sans son préfixe de section ;
`page.section_pages` compte les pages de la même section (les pages de premier niveau
forment la section zéro). Les deux se mettent à jour après des modifications.

La fonctionnalité `page_template_values` conserve la table `values` d'un modèle de page
lors de son enregistrement, de son échange et de son insertion. Les anciennes tables vides
restent compatibles. La commande commune list_page_templates renvoie ces valeurs par
défaut, et chaque interface les applique par la même opération d'insertion. Les
importateurs devraient vérifier les deux fonctionnalités avant de fournir des cadres source
réutilisables avec des champs de contexte modifiables.

La fonctionnalité `page_frame_fields` ajoute les propriétés calculées
`page.section_last_number`, `page.previous_local_name` et `page.next_local_name`. Le
dernier numéro utilise l'ordre naturel ; les pages adjacentes suivent l'ordre modifiable de
leur section, avec des valeurs vides à chaque extrémité. Pour les feuilles 11 à 23, le
nombre de pages est 13 alors que le dernier numéro est 23. Les insertions, les suppressions
et la renumérotation mettent à jour ces champs. `page.function_designation` et
`page.location_designation` comprennent les signes d'aspect `=` et `+`, y compris les
signes seuls pour un aspect non configuré.
Ces propriétés en lecture seule sont disponibles par le registre de propriétés commun, les
blocs d'attributs de symbole, les espaces réservés de texte libre et les formulaires de
cartouche.


La fonctionnalité d'hôte `function_cable_references` fournit la propriété de fonction
modifiable `function.cable`, qui contient le repère de câble complet pour un marqueur placé.
Renommer le câble par le tableau des câbles ou l'éditeur met à jour ces références, les
repères de marqueurs correspondants, les affectations de fils, les points de raccordement
et les lignes de définition, y compris les options de modèle inactives. Les symboles
d'appareil ordinaires qui partagent un repère restent séparés. Supprimer l'entrée
d'inventaire efface son association explicite de marqueur et ses affectations d'âmes,
retire son chemin et ses définitions d'accessoires propres, et conserve les emplacements
d'extrémité des appareils ordinaires. Le contenu portable de macro/de presse-papiers transporte le câble référencé
et fait correspondre l'association au nouveau repère du câble collé. Utilisez
`set_properties` sur `function:<symbol id>` pour modifier l'association ; les opérations de
registre existantes s'appliquent de la même façon au bureau, à la CLI et à MCP.


Les cellules de repère de câble (`table_set`, tableau `cables`, colonne `Cable`) et le
gestionnaire de câbles utilisent la même opération atomique `ops::rename_project_cable`.
Elle supprime les espaces en trop du repère saisi, valide sa désignation, refuse les
doublons et les modifications de dessins diffusés, et ne met à jour les références qu'après
validation. Le gestionnaire de câbles garde le texte provisoire hors du projet jusqu'à
Enter ou la perte du focus ; Escape annule la saisie provisoire.

Une fonction avec une référence `function.cable` explicite résout son article primaire
sélectionné et affecté par cette entrée de l'inventaire des câbles. Un article de câble
modifié, effacé ou manquant se reflète immédiatement, y compris pour les modifications
directes des propriétés du câble et du tableau. Les sélections d'articles de fonction mises
en cache ne masquent pas cette association. La sélection ordinaire d'articles de fonction
garde ses règles existantes de référence explicite.


La fonctionnalité `cable_property_blocks` résout les lignes de la classe Câble dans les
blocs d'attributs de symbole par rapport à la référence `function.cable` explicite du
symbole. Une cible explicite manquante reste non résolue ; les symboles sans cette
référence conservent l'ancien contexte du câble de même repère. Ce contexte s'applique
aussi aux propriétés de câble placées et est commun au canevas et aux exports. L'éditeur de
symboles propose les propriétés de câble.
Les propriétés placées de la classe Article résolvent l'article de catalogue sélectionné de
la fonction, y compris l'article de câble lié courant et les affectations d'appareil non
primaires.

Les hôtes qui annoncent `placed_wire_labels` conservent `Wire.labels` même lorsque
`hide_labels` supprime les étiquettes automatiques. Chaque disposition contient `kind`
(`Core`, `Cable`, `Number`, `Color` ou `CrossSection`), la fraction de rattachement `along` (0..1 de a à b),
`offset` en mm du dessin, `size`, `anchor`, `angle` et une `color` RVB facultative.
Le texte vient du fil propriétaire courant ; `Color` et `CrossSection` affichent la
valeur résultante, `resulting_color` et `resulting_cross_section` de `get_page` : celle
du fil, sinon celle définie sur un autre fil de son tronçon, sinon pour un conducteur de
câble celle tirée du câble et de la désignation du conducteur, sinon celle du potentiel,
sinon les valeurs par défaut des fils (PE ne prend jamais la couleur par défaut, et un
potentiel défini sans couleur ne se replie pas sur les valeurs par défaut). Les hôtes qui
annoncent `wire_cross_section_labels` connaissent le type `CrossSection` et dessinent
ces valeurs résultantes ; les hôtes sans cette fonction ne peuvent pas charger un projet
avec ce type. Un type inconnu par ailleurs se charge comme `Unknown` sans rien dessiner. `update_wire` accepte
`labels: {"items": [...]}` pour remplacer les dispositions, ou un tableau items vide pour
les retirer. Des dispositions invalides rejettent toute la commande. Les étiquettes suivent
leur fil pendant l'édition et sont redistribuées une fois lorsque le routage crée de
nouveaux segments.

Les marqueurs d'âme non rattachés peuvent conserver un texte modifiable indépendant dans
les propriétés indexées `function.cable_core[1]` à `[64]`. Les importateurs devraient
utiliser les étiquettes de fil placées pour les marqueurs qui référencent un fil physique
réel, afin que les modifications de l'âme du fil changent automatiquement le texte affiché.

`rename_symbol_device` accepte un `id` de symbole placé et `new_tag`. Une référence
`function.cable` explicite correspondant à son repère affiché sélectionne l'inventaire des
câbles ; les appareils ordinaires de même repère restent indépendants. Les cibles de câble
manquantes, les repères de câble en double et les références de dessins diffusés rejettent
l'opération. Le renommage de la fonction sélectionnée dans l'éditeur utilise la même
opération. `rename_device` suit l'inventaire des câbles lorsqu'aucune identité d'appareil
ordinaire ne partage ce repère. Les références de propriétaire de matériel ne suivent les
modifications de câble que tant que l'ancien repère n'a pas d'identité d'appareil ordinaire.
Renommer un appareil ou un câble peut conserver un préfixe importé inchangé contenant des
espaces ; le nouveau nom final de l'appareil suit toujours les règles normales de
validation des repères.

Une modification de repère a deux portées (issue #1132). `update_symbol` avec `tag`
change l'appareil de cette fonction seulement : elle quitte son appareil et rejoint
l'appareil du nouveau repère, créé s'il manque, avec ce qui est défini sur elle
(propriétés, points de connexion, placements supplémentaires et, comme fonction
principale, les articles de l'appareil et son emplacement dans l'implantation). Un
appareil resté sans fonction est supprimé dans la même étape d'annulation ; un appareil
dont la seule fonction passe à un repère libre est renommé et garde son ID. Rejoindre un
appareil existant est une étape d'annulation, et les contrôles signalent ce qui ne
convient pas (deux fonctions principales, fonctions auxiliaires sans fonction
principale). `rename_device` et `rename_symbol_device` renomment l'appareil : chaque
fonction, article, emplacement dans l'implantation et extrémité de câble le suit. `rename_device` avec
`merge` le fusionne avec l'appareil qui porte déjà le nouveau repère : celui-ci garde son id, son
article principal, sa description et ses valeurs, l'autre complète ce qui manque. Deux fonctions
principales sont signalées par les contrôles. Deux borniers, connecteurs, cartes API ou têtes de
station API ne sont pas fusionnés, ni deux appareils qui ont tous deux des résultats dans le
rapport de vérification. Sans `merge`, un repère existant est refusé.

`list_merge_conflicts` (`tag`, `into`) dit d'avance ce qui ne va pas ensemble : `problem` (pourquoi la fusion est impossible)
et `conflicts` des types `value`, `main_part`, `main_functions` et `connection_points`. `take` de `rename_device` nomme les
propriétés dont la valeur vient de l'appareil qui rejoint.

`exchange_device_tags` échange les repères de deux appareils (`tag`, `other`) en une étape : chacun garde son id,
ses fonctions, articles, données, emplacements et liaisons. Les câbles et faisceaux, ainsi que les appareils ayant
des fonctions sur des pages validées, sont refusés.

`create_devices` crée des appareils sans symbole, à placer plus tard : `count` appareils (par défaut 1) à
partir de `tag`, dont le dernier numéro est incrémenté et garde ses zéros de tête, chacun avec
`description` et l'article principal `part`. Sans `tag`, le prochain repère libre est pris, avec les
lettres de l'article et dans `structure`. Si l'un des repères existe déjà, rien n'est créé.
`list_unplaced_devices` liste les appareils qui ont des données, aucun symbole et aucune place dans l'implantation
d'armoire (`tag`, `description`, `parts`).

`delete_device` accepte le repère `tag` d'un appareil et le supprime de tout le projet :
ses fonctions sur toutes les pages, ses emplacements dans l'implantation et ses données
d'appareil. Les pages qui ne peuvent pas être modifiées gardent leurs fonctions (`kept`).
Supprimer entièrement dans l'éditeur (Ctrl+Delete) utilise la même opération ; une borne
sélectionnée y est supprimée seule.

`list_function_texts` liste les fonctions d'un appareil (`tag`) sur les pages avec leurs textes de fonction ;
`set_function_texts` donne à toutes un même `text`, ou à certaines les `texts` (`[{id, text}]`), en une étape. Avec
`text`, les fonctions des pages libérées gardent le leur et figurent dans `released` ; dans `texts`, une telle fonction
est refusée.

### Orientation explicite dans l'armoire

Les hôtes qui annoncent `explicit_panel_rotations` préservent les valeurs numériques
facultatives 0, 90, 180 et 270 de `PanelItem.rotation` (dans le sens horaire dans le plan de
la face). Les multiples négatifs de 90 sont acceptés et normalisés. Les valeurs manquantes
préservent l'ancienne déduction à partir des dimensions ; un zéro explicite supprime cette
déduction. Les `x`, `y`, `w`, `h` enregistrés restent l'empreinte déjà orientée. Les
importateurs ne doivent pas faire pivoter ces dimensions une seconde fois. Les graphiques,
les maillages, les positions et les directions de sortie des points de raccordement, les
accessoires de montage et les plans de perçage exacts suivent l'angle.

`set_panel_item(rotation: ...)` change l'orientation sans déplacer ni redimensionner
l'empreinte. `infer_rotation: true` efface l'angle explicite ; fournir les deux est une
erreur. Les interrogations d'éléments renvoient `rotation` et `effective_rotation`.
`arrange_panel_items(action: "rotate")` fait tourner les éléments sélectionnés de 90 degrés
autour de leur centre et échange largeur et hauteur, comme l'action Pivoter de l'éditeur.
Les actions `pack_left`, `pack_right`, `pack_top`, `pack_bottom` serrent
les éléments à `gap` mm les uns des autres, `fit` (ou une extrémité :
`fit_left`, `fit_right`, `fit_top`, `fit_bottom`) ajuste rails, goulottes et jeux de barres
jusqu'à la goulotte la plus proche ou au bord, et `length` leur donne la longueur `length`.
Pour `fit` et `length`, la réponse contient `refused`, les identifiants des éléments laissés
tels quels. Serrer sans place est une erreur et ne change rien. Les ajouts sont
rétrocompatibles.

Les paramètres booléens facultatifs proposent dans l'éditeur Utiliser la valeur par défaut
du plugin, Activé et Désactivé. Le premier omet l'argument, de sorte que les plugins
externes conservent leurs valeurs par défaut documentées ; un false explicite reste
distinct de l'omission dans chaque interface.

### Révisions des définitions de symboles

`merge_symbol_definitions` accepte `definitions: {"items": [<UserSymbol>, ...]}`.
Le lot complet est désérialisé et validé avant toute modification. Il renvoie
`keys`, une clé résolue par entrée dans l'ordre de la source, et `added`, le nombre de
nouvelles définitions. Les définitions typées identiques réutilisent leur clé existante. Les
conflits essaient `<original>_import_1`, `_import_2`, et ainsi de suite, en réutilisant une
révision existante égale. Les définitions existantes et les instances des pages restent
inchangées. Deux entrées partageant une clé d'origine peuvent renvoyer des clés de révision
différentes ; les importateurs devraient donc faire correspondre les références à
l'intérieur de chaque clip entrant plutôt que de construire une seule table globale des
clés d'origine.

L'éditeur, la CLI, MCP et les plugins externes utilisent tous la même commande enregistrée.
Le typage natif normalise les champs par défaut et la précision numérique avant la
comparaison ; les importateurs devraient utiliser cette opération au lieu de comparer des
objets JSON bruts enregistrés. C'est la même opération de base que celle utilisée pour
coller des définitions de macros portables.

### Cadres dessinés par l'auteur

Les hôtes qui annoncent `plot_frame_artwork` acceptent `forms.frames[].artwork`, un tableau
de primitives de dessin de symbole en millimètres du papier. Un dessin non vide remplace la
bordure et le cartouche générés ; `visible` commande le dessin complet du cadre.
Les blocs de propriétés résolvent les propriétés actuelles du projet et de la page pour
chaque page qui l'utilise.
Le dessin appartient au cadre réutilisable et n'est pas un contenu de circuit sélectionnable. Les primitives qui ont une `color` (chemins, cercles, textes, blocs de propriétés : un logo en couleur) la gardent ; les autres sont dessinées dans la couleur du cadre.
La commande commune `set_frame` accepte un `artwork: {"items": [...]}` JSON facultatif ; un tableau items vide
rétablit le cadre généré. `list_frames` comprend le dessin. Le canevas, l'aperçu du cadre
et les exports utilisent le même moteur de rendu. Les fichiers de projet plus anciens
gardent les cadres générés.
Les textes du dessin remplissent les champs des cartouches et `{frame.column}` /
`{frame.row}` (la colonne et la ligne au niveau du texte). Les hôtes qui annoncent
`plot_frame_numbering` acceptent `forms.frames[].column_numbering` : `"page"` (omis), `"project"` ou `{"structure": "Function"}` (un aspect : les colonnes
se suivent sur les pages qui ont les mêmes identifiants de cet aspect et des aspects
au-dessus) ; `set_frame` et `list_frames` le prennent et le donnent sous la forme `page`,
`project` ou la clé d'un aspect (`function`, `location` …). Le champ est facultatif ;
`API_VERSION` ne change pas.

### Images de cartouche et styles de texte

Les hôtes qui annoncent `title_block_images` acceptent des éléments `Image` dans les
cartouches (`forms.title_blocks[].items`) et dans les formulaires de rapport dessinés
(`layout.header`, `layout.row`) :
`{"type": "Image", "a": {…}, "b": {…}, "picture": {"file": {"name", "data"}, "px": [w, h]}}`
avec un PNG ou un JPEG en base64 ajusté dans le rectangle `a`..`b` en gardant ses
proportions. Sans `picture`, l'élément montre `info.logo` (même forme que `picture`), le
logo du projet que la page de garde montre aussi : au-dessus du nom du projet, ou ajusté
dans `info.cover_logo` (`x`, `y`, `width`, `height` en mm depuis le coin supérieur gauche
de la zone de dessin ; commande `set_cover_logo`). Les éléments `Text` prennent `bold`,
`italic`, `angle` (degrés, dans le sens antihoraire) et `width_factor` (0,1 … 10, omis : 1)
facultatifs. Les espaces réservés
`{page.previous}`, `{page.next}` et
`{rev.N.name|date|author|description}` (N-ième dernière révision diffusée) sont remplis
comme les autres. Les commandes communes `list_title_blocks`, `set_title_block` (éléments
sous la forme `items: {"items": [...]}`), `rename_title_block` (les pages, modèles de page, cadres et types de page qui ont
choisi le cartouche suivent), `delete_title_block` (ils reçoivent celui par
défaut), `set_default_title_block`,
`title_block_from_dxf` (lu dans le `content` d'un dessin DXF) et `set_page`
(`title_block`) les modifient ; la ligne de commande ajoute `add_title_block_image` et
`set_project_info` (`logo`) pour les fichiers d'image, `title_block_from_file` pour un
cartouche lu dans un fichier DXF ou DWG et `title_block_to_file`, qui en écrit un dans un tel fichier.

Un élément de cartouche `Area` est une zone remplie : `pts` (ses sommets), `holes` (listes de sommets,
facultatif) et `color`. Les versions antérieures ne peuvent pas lire un projet qui en contient une.

### Conditions, styles, codes QR et tampons des formulaires

Les hôtes qui annoncent `form_customization` acceptent ces champs supplémentaires de
`forms` (tous facultatifs, les fichiers et plugins plus anciens les omettent) :

- Chaque élément d'un cartouche ou d'un formulaire dessiné prend `show: {"filled": "…",
  "page_types": [...]}` : il n'est dessiné que lorsque `filled` (avec des espaces réservés)
  n'est pas vide et seulement sur les pages des types donnés (`schematic`, `cover`,
  `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`). `Line`, `Rect` et `Text`
  prennent `color: [r, g, b]`, `Line` et `Rect` `dashed`.
  `{"type": "Qr", "a": {…}, "size": mm, "text": "…"}` dessine un code QR (mode octets,
  niveau M) du texte rempli.
- `forms.page_type_title_blocks` associe des types de page à des noms de cartouche et
  `forms.frames[].title_block` nomme le cartouche d'un cadre. Une page utilise son propre
  cartouche, sinon celui de son type, de son cadre, celui par défaut du projet, Standard.
  `forms.frames[].title_height` est la hauteur que le cadre réserve à son cartouche, en
  mm pour un cadre de 400 mm de large (absente ou 0 : 32 mm), p. ex. 16 pour un
  cartouche d'une seule ligne.
  `forms.frames[].margin_y` est la distance du cadre aux bords supérieur et inférieur du
  papier (absente : `margin`, alors la distance de tous les côtés) ; `right_strip` et
  `bottom_strip` répètent les repères de lignes à droite de la zone de dessin et les
  repères de colonnes en dessous (absents : false). `set_frame` n'enregistre pas de
  `margin_y` pour null ou la valeur de `margin`, et `list_frames` donne null pour un cadre
  qui n'en a pas. `strip` est la hauteur de la bande de colonnes et `row_strip` la largeur de
  la bande de lignes en mm (absente : `strip`, alors la taille des deux), enregistrée et
  listée de la même façon.
- `forms.stamp` (`draft`, `review`, `approved`, `released`, `size`, `angle`, `color`)
  est un texte dessiné en travers de chaque page selon l'état du flux de révision ; les
  espaces réservés `{rev.status}`, `{rev.approved_by}`, `{rev.approved_date}` et
  `{rev.N.approved_by|approved_date}` donnent l'état et qui a approuvé une révision.
- Les formulaires de rapport prennent `totals` (colonnes additionnées sous la dernière
  ligne), `hide_sums` (omet les sommes que le rapport calcule lui-même, les prix de la
  nomenclature par devise ; sinon un formulaire les reprend dans sa ligne de total à la
  place des lignes de somme du rapport), `new_page` (colonnes dont la valeur commence une nouvelle page quand elle change), `shade_rows` et `align` (`{column: "Left" | "Center" | "Right"}`) ; les pages de
  rapport figées les gardent dans `totals`, `shade_rows` et `align` de leur tableau.

Commandes : `set_stamp`, `set_default_title_block` (`page_type`), `set_frame`
(`title_block`, `title_height`, `margin_y`, `strip`, `row_strip`, `right_strip`, `bottom_strip`, `ladder`, `first_rung`,
`rungs_after_page` : les lignes d'un cadre en échelle sont des échelons numérotés, une échelle par colonne, selon NFPA 79 ;
`list_frames` donne `ladder` comme null ou `{first_rung, rungs_after_page}`) ; `set_title_block` prend les nouveaux champs d'élément. La bibliothèque de
formulaires (fichier et bibliothèque `forms` du serveur d'articles, `GET` /
`PUT /api/v1/libraries/forms`) porte aussi `frames` ; la ligne de commande la charge et la
publie avec `parts_company_forms` (avec `publish`).

### Champs de renvois de fonction dynamiques

Les hôtes qui annoncent `function_cross_references` résolvent la propriété en lecture seule
`function.cross_references` à partir de l'index natif courant des appareils/interruptions
et des paramètres de renvois. Les lignes de blocs de propriétés conservent le placement et
la disposition définis par l'auteur tandis que leur texte suit les pages et sections
renommées et les cibles d'appareil modifiées.
Leurs liens par ligne vers la page cible survivent à l'export PDF ; le texte du canevas et
du SVG utilise le même résolveur. Un champ explicite remplace
le texte de renvoi automatique ; les symboles ordinaires conservent les annotations
automatiques.
Les aperçus de bibliothèque/fantômes sans contexte de projet laissent vide la ligne de
renvoi.

La commande commune `list_cross_references` renvoie pour chaque fonction `id`, `page`,
`tag`, le `text` multiligne et les `references` (`text`, page cible `page`, null pour les cibles
manquantes, et `id`, le symbole vers lequel il mène, null pour un appareil fluidique lié). Une
fonction dessinée plusieurs fois liste ses placements supplémentaires après les autres fonctions,
par type de représentation (un de chaque avec `first_only`) ; un placement renvoie à sa fonction. Une ligne de définition de câble a aussi une ligne : son `id`, le `tag` de son câble et les lignes du câble sur d'autres pages. Les filtres facultatifs `id` et `page` utilisent les identifiants de symbole
natifs et les noms de page.
La propriété est aussi disponible par `get_properties` et les sélecteurs de propriétés ;
`set_properties` rejette les tentatives de figer sa valeur calculée.

Les hôtes qui annoncent `function_io_points` résolvent aussi `function.io_address[n]`, `function.io_description[n]` et
`function.io_location[n]` (`n` de 1 à 128) à la fonction principale et aux vues d'ensemble d'un appareil : l'adresse,
le texte de fonction et le renvoi de son n-ième point d'E/S par adresse. Elles sont en lecture seule et vides sans un
tel point ; `function.io_location[n]` garde son lien vers le point. Un symbole qui porte toutes les voies d'une carte
montre à la place l'adresse et le commentaire de sa n-ième voie, sans emplacement.


### Chemins de propriétés et requêtes

Un chemin de propriété désigne une propriété d'un objet : `device.rated_power` (nom complet), `rated_power` (nom court dans le genre de l'objet), `device.supplementary[2]` (indice) ou `device.part.manufacturer` (sauts `.part.` et `.device.` vers l'article ou l'appareil associé). Une relation absente n'a pas de valeur ; un nom qu'aucune propriété ne porte est une erreur.

`query_property` renvoie les objets d'un `kind` (par défaut : le premier nom du `path`) dont la propriété a une valeur ou satisfait `compare` : un opérateur (`=`, `!=`, `<`, `<=`, `>`, `>=`, `~` pour contient) et une valeur lue dans le type de la propriété. Une grandeur accepte une unité de son groupe (`> 5 kW` ; sans unité, l'unité de base SI) et est comparée en SI ; une unité d'un autre groupe est une erreur.

```json
{"path": "device.drive_power", "compare": "> 5 kW", "kind": "device"}
```

Chaque résultat a `object` (comme `get_properties` le lit), `title` et `value`. `define_property` accepte aussi `id` (modifier cette propriété), `kinds` (classes d'objet séparées par des virgules), `unit_group` (p. ex. `power`), `bounds` (`min..max`) et `pattern`, ainsi que le type `quantity` ; `list_property_definitions` montre `id`, `kinds` et `unit_group` ; `rename_property` donne une nouvelle clé à une propriété utilisateur et conserve son `id`, ses valeurs et ses placements ; les dispositions de propriétés, les cartouches, les cadres, les modèles de page, les symboles et les définitions de rapport du projet et de chaque norme nomment alors la nouvelle clé. Les ID des propriétés s'écrivent `"client.counter"` (format 2026.12.27) : `list_property_definitions` montre aussi `id_text`, l'ID sous cette forme (`"0.65536"`), et `rename_property` l'accepte comme `property` ; `id` reste le nombre entier de l'ID (une propriété personnalisée du client `c` qui avait le numéro `(c + 1) × 65536 + k` a désormais celui de `"c.(65536 + k)"`, le même nombre pour le client 0). Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas. Ajout ultérieur : `define_property` accepte `overrides` (les niveaux auxquels une valeur peut être définie, séparés par des virgules : `project`, `function`, `object` ; tous par défaut, `library` pour aucun), `set_properties` et `define_function` refusent une valeur à un niveau non autorisé, `set_project_defaults` définit des valeurs pour tout le projet (le niveau entre la pièce et la valeur par défaut de la définition ; `get_properties` indique `origin` `project` et `overridden`), et `reset_property` supprime la valeur d un objet pour que la valeur héritée s affiche de nouveau. Une valeur à un niveau que la définition n'autorise plus reste dans le projet mais ne s'applique plus, jusqu'à ce que le niveau soit de nouveau autorisé ; `get_properties` indique les niveaux autorisés `levels` et la valeur héritée `inherited` (celle affichée sans la valeur propre de l'objet) de chaque propriété, et avec `unapplied` la valeur propre de l'objet conservée à un niveau que la définition n'autorise plus (`reset_property` la supprime). Propriétés de bloc : `define_property` accepte `format` (le texte d'un format qui calcule la valeur, dans le langage de formats ; une nouvelle définition sans `format` garde le format, un texte vide le supprime), `list_property_definitions` l'indique, `get_properties` indique `error` là où un format échoue (la valeur est alors `#ERR`), et la commande `eval_format` (`object`, `text`) donne la valeur comme `text`, son `type`, les `steps` utilisés, les propriétés lues `reads` et les `errors`. La commande `check_format` (`text`, `class` de la propriété, `device` par défaut) vérifie le texte d'un format sans l'évaluer : `ok`, les `errors` (une erreur de syntaxe avec sa position, un nom qu'aucune propriété n'a), les propriétés lues `reads` et son `cost`, les étapes estimées (le chemin le plus long dans le format compilé, un chemin qui traverse un ensemble compte avec la taille que l'ensemble peut avoir dans le projet) ; `expensive` dit que le coût dépasse la `limit` de 2000 étapes, ce que la vérification `expensive_formats` signale pour les formats des définitions de propriétés. Chaque format s'exécute compilé et son programme est gardé selon le texte lié. Une valeur posée à un niveau de remplacement que la définition autorise l'emporte sur le format ; sans un tel niveau (`overrides` `library`), `set_properties` la refuse. Les formats qui se lisent entre eux partagent un budget de 10000 étapes et ne s'imbriquent pas au-delà de 16 niveaux ; un cycle donne une erreur à chaque propriété qui en fait partie. Expressions régulières et tables de remplacement : les formats ont `regex_match`, `regex_find`, `regex_find_all`, `regex_replace`, `regex_split` et `regex_captures` (y compris les motifs avec références arrière et assertions de contexte ; un motif qui revient en arrière au-delà des étapes restantes donne l'erreur d'un format qui dépasse son budget) et `replace(value, table)`. Les commandes `define_replacement_table` (`name`, `entries` comme objet de valeurs et des textes qui les remplacent, `level` `project` ou `global`, `fallback`) et `remove_replacement_table` (`name`, `level`) gèrent les tables : les tables globales sont exportées et importées avec la bibliothèque de propriétés, celles du projet ne le sont pas. Une table qu'un format nomme ne peut pas être supprimée tant qu'elle est la dernière de son nom, et `check_format` signale un format qui nomme une table qu'aucun niveau n'a. Les ajouts sont rétrocompatibles. Ajouts aux formats : les fonctions d'adresse `address_byte`, `address_bit`, `address_add(a, bits[, startbit, bitsize])`, `address_byte_add`, `address_word_add` et `address_next_even_byte` travaillent sur des adresses d'automate écrites `octet.bit` (`2.3`, aussi après un opérande comme `I0.6` ou `%IX1.7`, que le résultat conserve ; un nombre seulement s'il est entier ; le résultat est une adresse sous forme de texte), `error(text)` termine un format par une valeur d'erreur (`#ERR`, le texte comme erreur de la propriété : son info-bulle dans le panneau des propriétés et `error` dans `get_properties` ; `on_error` l'intercepte), et la commande `freeze_property` (`object`, `keys`) écrit la valeur que calcule le format d'une propriété comme valeur propre de l'objet, en une étape d'annulation, là où la définition autorise une valeur propre sur un objet et où aucune valeur de l'objet ou du projet ne l'emporte sur le format (`reset_property` rétablit le format). Les ajouts sont rétrocompatibles. `define_function` prend `through`, les paires de points de connexion que le courant traverse (`1:2 3:4 5:6 N:N'`, séparées par des espaces, des virgules ou des points-virgules ; une paire qui n'est pas faite de deux repères joints par un seul `:` est refusée), et les définitions de fonction que liste `list_function_definitions` et que renvoie `define_function` l'indiquent ; une valeur vide n'en déclare aucune. Une paire qui nomme un point de connexion que n'ont pas les repères de la définition, sinon son symbole, est refusée (un point de connexion sans repère ne peut pas être nommé : la définition a alors besoin de ses propres repères), de même qu'une paire d'un seul point, un point dans deux paires et les paires d'une définition dont le modèle de fonction n'est ni un appareil de mesure ni une fonction générique (les paires qu'elle a déjà restent, inutilisées, jusqu'à ce que son modèle laisse de nouveau passer le courant). Sans `through`, une définition garde les paires de sa base, aussi celles qui ne vont plus ; un appel qui fixe `symbol` ou `pins` abandonne celles-ci (n'en déclare aucune) et refuse les paires données dans `through` qui ne vont pas ; les paires qui sont celles de la définition intégrée du symbole de la base suivent un nouveau symbole qui a ses propres paires intégrées ou de nouveaux points de connexion. `through_inherited` vaut `true` pour une définition d'appareil de mesure ou générique sans paires propres (une définition intégrée autre que les compteurs d'énergie `fn.energy_meter` et `fn.energy_meter_ct`, qui ont leurs propres paires, une copie de celle-ci, ou une définition enregistrée avant qu'elle déclare des paires ; elle continue d'hériter quand son symbole ou ses points de connexion changent) : elle prend celles de la définition intégrée du symbole sur lequel elle est placée, qui nomment les points de connexion par les étiquettes de ce symbole, quels que soient les repères de la définition, et `through` montre celles de son propre symbole. Des paires propres nomment les repères de la définition : quand les repères sont écrits dans un autre ordre, il faut écrire les paires de nouveau. Les compteurs sur transformateurs (`kwh3_ct`) ont leur propre définition intégrée, `fn.energy_meter_ct`. Les ajouts sont rétrocompatibles. Validation : `set_properties` et `set_project_defaults` refusent une valeur hors des `bounds` de sa définition (une grandeur comparée en SI) et une valeur qui ne correspond pas entièrement à son `pattern` ; `define_property` refuse un `pattern` qui n'est pas une expression régulière et prend `protection` (`none`, `read_only` : seuls les imports, scripts et plugins modifient les valeurs, l'éditeur les montre non modifiables ; `locked` : toute modification d'une valeur est refusée ; une redéfinition sans ce paramètre garde la protection), que `list_property_definitions` montre. Les ajouts sont rétrocompatibles. Protection : la commande `set_protection` (`object` : `page:<name>`, `function:<id>` ou `device:<tag>` ; `off` ; `source` `manual` ou `automatic`) protège une page, une fonction ou un appareil, ou retire sa protection ; une commande ou une modification qui modifie ou supprime une page protégée (avec ce qu'elle contient) ou une fonction protégée, modifie les articles d'un appareil protégé ou supprime une de ses fonctions est refusée avec la raison et ne change rien ; seule `set_protection` modifie les protections, et une `automatic` ne retire jamais une protection `manual`. L'ajout est rétrocompatible. `define_function` prend `residual_release` (un disjoncteur avec déclencheur différentiel, un RCBO ; refusé pour une définition qui n'est pas un disjoncteur ; sans cela, comme le prévoit la définition intégrée de son symbole), et les définitions de fonction que `list_function_definitions` liste et que `define_function` renvoie l'affichent. L'ajout est rétrocompatible. La vérification `values_at_disallowed_levels` liste, par propriété et par niveau, les valeurs conservées à un niveau que la définition d'une propriété utilisateur n'autorise plus (feuille de route 2.14) ; sa correction rapide, la commande `remove_disallowed_values`, les supprime en une seule étape d'annulation et renvoie `removed` et `values` (`key`, `level`, `count`). L'ajout est rétrocompatible. Cycle de vie des propriétés utilisateur : `deprecate_property` (`key`, `deprecated`, `true` par défaut) marque une propriété comme n'étant plus proposée pour un nouvel usage ; ses valeurs restent, `get_properties` avec `all` ne la liste qu'aux objets où elle a une valeur, et `define_property` conserve la marque. `find_property_uses` (`key`) donne `count` et `uses`, chacun avec son `kind`, son `name` et, pour un objet, l'`object` que prennent les autres commandes ; un objet compte une fois, quoi qu'il contienne de la propriété, de même qu'un élément de bibliothèque, un paramètre ou une révision qui la nomme. `list_property_definitions` accepte `usage` (`used`, `unused` ou `deprecated`), qui ne liste que ces propriétés utilisateur, chacune avec le nombre de ses `uses`, et montre toujours `deprecated`. `remove_unused_properties` supprime en une seule étape d'annulation les propriétés utilisateur que rien n'utilise (elle les liste seulement, sauf si `dry_run` est `false`), et `remove_property_definition` refuse désormais une propriété utilisée et nomme les premiers endroits. `API_VERSION` est inchangée.

Régions (feuille de route 2.37) : le plugin intégré `regions` a les commandes `add_region` (`page`, `points`, `name`, `kind`, les six aspects, `values`), `update_region`, `delete_region`, `list_regions` et `get_regions_at` (`x` et `y` ou `symbol`). `define_property` prend `inherit_from_region` : un objet sans valeur propre prend la valeur de la région la plus intérieure autour de lui qui en a une. Omis, une redéfinition garde l'indicateur ; demandé, il est refusé pour les classes autres qu'appareil, fonction, borne et point de raccordement d'automate, pour un format et pour une définition qui n'autorise aucune valeur par objet, et une redéfinition qui le garde là où il ne peut plus s'appliquer l'abandonne. `list_property_definitions` affiche `inherit_from_region`, `get_properties` affiche `origin` `region`, et `get_page` liste les `regions` de la page. Une valeur vide dans `values` supprime toujours la valeur ; un tableau ou un objet comme valeur est refusé. `points` peut répéter le premier sommet à la fin (il est omis) ; un sommet à plus de 1000000 mm de l'origine est refusé. `assign_model_option` omet les régions (elles suivent leur page) et répond avec `skipped_regions` et une `note`. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Mots manquants (feuille de route 2.35) : le plugin intégré `languages` a la commande `missing_words` (`language` facultatif) : pour chaque langue cible du projet (ou celle donnée) `language` et `words`, les lignes distinctes des textes du projet sans traduction, chacune avec ses `places` (`kind` : `project`, `page`, `symbol`, `text`, `device`, `cable`, `plc_card`, `harness`, `potential`, `pct_loop` ou `revision` ; `page` ; `object`, son id ou son repère ; `field`). `define_property` prend `translate` : les valeurs d'une propriété texte ou texte multiligne sont des textes dans la langue source, que le dictionnaire traduit dans les sorties d'une autre langue et que `missing_words` liste. Le demander pour un autre type est refusé, une redéfinition sans lui garde l'indicateur, et une définition passée à un autre type le perd. `list_property_definitions` affiche `translate`. Le contrôle `translations` déclare ce qu'il lit. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

Dictionnaire système (feuille de route 3.11) : un dictionnaire partagé par tous les projets d'un ordinateur, au format CSV de l'export du dictionnaire (première colonne la ligne source, une colonne par code de langue, points-virgules ou tabulations), dans le fichier que nomme `OPENECRAFT_DICTIONARY`, sinon `dictionary.csv` dans le dossier de données de l'éditeur ; l'éditeur et la ligne de commande le lisent au démarrage. `OPENECRAFT_DICTIONARY` doit nommer un chemin absolu ; une écriture remplace le fichier en entier par un renommage, de sorte qu'un programme qui le lit au même moment voit l'ancien ou le nouveau dictionnaire. Le code de langue en tête de la première colonne reste avec chaque ligne (`import_system_dictionary` compte des lignes dans `imported`) : une ligne que le dictionnaire a dans une autre langue et pas dans la langue source du projet ne reçoit aucune traduction. Il ne modifie aucun projet de lui-même : `missing_words` donne à chaque ligne la traduction qu'il en a dans `system` (un code avec région, `de-de`, sert `de` et inversement), et la commande `take_system_translations` de `languages` les copie dans le dictionnaire du projet en une seule étape d'annulation (`taken`). Les outils de ligne de commande `import_system_dictionary` (`path` ou `csv`, `file` facultatif) y ajoutent les traductions d'un CSV, les nouvelles l'emportant, et `system_dictionary` (`file` facultatif) affiche son `file`, ses `entries` et ses `languages` ; le serveur MCP de l'éditeur laisse les deux au serveur sans interface. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

Langues d'affichage (feuille de route F22.3) : `set_project_languages` accepte `display`, les langues du projet que les pages affichent ensemble dans cet ordre (vide : la langue source seule), et `separator`, le texte entre elles sur une ligne (vide : l'une sous l'autre) ; toute commande qui répond avec les langues donne les deux. `add_text` et `update_text` acceptent `languages` : `source` (comme dans le projet), `stacked`, `side_by_side`, `neutral`, un code de langue, `dialog` (la langue de l'interface) ou `display1` à `display5` ; les propriétés placées acceptent les mêmes valeurs. `export` sans `language` montre les langues d'affichage, avec elle cette langue seule.

Traduction automatique (feuille de route 4.13) : la commande `fill_translations` de `languages` (`language`, `translations` : un objet de ligne source et traduction) reprend les traductions d'une machine, un agent MCP qui a lu `missing_words` ou un service de traduction, dans le dictionnaire du projet en une seule étape d'annulation (`filled`, `skipped`). Elle ne remplit que les lignes sans traduction dans cette langue : une traduction faite par une personne reste. Les traductions remplies sont marquées comme automatiques jusqu'à ce qu'une personne les définisse à nouveau (`set_translation`, un import CSV, le dictionnaire système ou le volet Langues, qui les montre dans la couleur d'avertissement). `list_dictionary` donne à chaque ligne les langues de ses traductions automatiques dans `machine` et prend `machine` (un code de langue) pour ne lister que ces lignes. Le fichier du projet garde les marques dans `machine` de `data/languages.json`, omis s'il n'y en a pas. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

Traducteurs (feuille de route 4.13) : `reg.translator(name, title, help, |lines, source, target| …)` ajoute une traduction automatique des textes du projet qui répond une traduction par ligne (`None` : aucune) ; un plugin externe la liste sous `translators` de `describe` et répond à la requête `translate`. La commande `machine_translate` de `languages` (`language`, `translator` facultatif : le premier si vide) lui envoie les lignes sans traduction dans cette langue et reprend ses réponses comme `fill_translations`, en une étape d'annulation (`filled`, `skipped`, `translator`). Le volet Langues de l'éditeur a un bouton *Traduction automatique* pour chaque langue cible quand un plugin propose un traducteur, et l'exécute à côté de la fenêtre. Un traducteur ne reçoit que les lignes et les codes de langue et ne s'exécute que sur une telle commande ou un tel clic ; un service qu'il appelle garde son adresse et sa clé dans les paramètres de son plugin, jamais dans le projet. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangé.

Espaces réservés dans le dictionnaire (feuille de route F22.1) : `%0` à `%99` dans une ligne source représentent chacun une suite entière des chiffres 0 à 9, et la traduction les met là où elle les nomme : `Motor %0` traduit « Motor 1 », et « 1.3kw » est `%0.%1kw`. Le même numéro deux fois représente les mêmes chiffres ; `%05`, `%100` et un signe pour cent sans chiffres sont du texte. L'entrée de la ligne elle-même l'emporte, puis celle qui a le moins d'espaces réservés, puis celle qui en a le moins de différents. `set_translation`, `fill_translations`, `import_dictionary`, `import_system_dictionary` et `sync_library` refusent une nouvelle traduction qui nomme un espace réservé que sa ligne n'a pas ; `machine_translate` la compte dans `skipped`. `missing_words` omet les lignes qu'une telle entrée traduit, `collect_texts` celles qui sont traduites dans chaque langue cible, `take_system_translations` copie l'entrée elle-même, et `suggest_translations` la propose pour un texte saisi auquel elle correspond. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

Textes numérotés (feuille de route F22.1) : les lignes des textes du projet qui ne diffèrent que par leurs nombres sont une seule ligne à traduire. `missing_words` donne « Motor 1 » à « Motor 40 » comme un seul mot `Motor %0` avec les endroits de toutes, `collect_texts` en fait une entrée (leurs propres entrées sans aucune traduction disparaissent), un traducteur reçoit cette seule ligne, et `untranslated` de `list_project_languages` et le contrôle `translations` la comptent une fois. Une traduction donnée pour cette ligne, par `set_translation`, `fill_translations`, `machine_translate`, un CSV ou le volet Langues, est l'entrée avec espaces réservés. Au moins deux lignes différentes du projet doivent partager la forme, traduites ou non : une ligne seule reste telle quelle (« 24 V DC »). Un traducteur doit rendre `%0` : `fill_translations` et `machine_translate` comptent dans `skipped` une réponse qui a perdu un espace réservé. `API_VERSION` est inchangée.

Traduire quelques pages (feuille de route F22.5) : `missing_words`, `collect_texts` et la commande `run_translation` de `languages` prennent `pages` (noms et plages) et `working_section` ; ensemble, ils désignent les pages qui sont dans les deux. Les textes d'une telle étendue sont ceux de ses pages et ceux des appareils, cartes API et câbles qui y sont dessinés ; les textes de tout le projet, comme sa description, n'appartiennent à aucune page. `missing_words` ajoute alors `elsewhere` à chaque mot : les endroits hors de l'étendue qui l'utilisent aussi. `run_translation` (`language`, chaque langue cible par défaut) traduit les textes ouverts de l'étendue avec le dictionnaire système et, seulement si `translator` en nomme un, avec un traducteur, dont les réponses sont marquées comme automatiques ; `dry_run` liste les `translations` (`language`, `text`, `translation`, `machine`, `elsewhere`) sans modifier le projet, une exécution sans lui les applique en une étape d'annulation, et `open` compte par langue les textes encore sans traduction. Un script et les agents de l'éditeur ne peuvent pas nommer de traducteur. `remove_project_language` (`language`) retire une langue cible avec toutes ses traductions (`removed` : leur nombre) ; la langue source est refusée.

Les exports `missing_words` (CSV) et `missing_words_xlsx` (Excel) écrivent les textes ouverts d'une étendue pour un traducteur : le texte source, `used_in` et une colonne par langue cible (`target` : une seule). Une cellule CSV qu'un tableur lirait comme une formule commence par une apostrophe, que l'import retire. Le merger `missing_words` relit la liste par `import_into`, donc avec un essai à blanc, `only`, `overwrite` et une étape d'annulation : les textes que le projet n'a pas sont listés et non repris, une cellule vide ne change rien, une traduction qui nomme un mauvais espace réservé ou à laquelle il en manque un et une formule sans texte sont laissées de côté avec la raison, et une traduction faite par une personne reste si elle n'est pas écrasée. Un exporteur dont les textes doivent rester dans la langue source appelle `Registry::source_texts` après son enregistrement. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Quantités de la nomenclature (feuille de route F13.13) : les exports `bill_quantities_csv` et `bill_quantities_xlsx` du plugin intégré `devices` écrivent une ligne par référence d'article d'un appareil avec les colonnes `id`, `device`, `part_number`, `description`, `manufacturer`, `position`, `quantity`, `counted` et `editable`, et une ligne avec `editable` `no` pour ce que le programme compte en plus. Le merger `bill_quantities` relit `id`, `part_number`, `quantity` et, si elle est présente, `position` par `import_into` ; un fichier `.xlsx` a plus d'un merger, nommez-le donc avec `merger`. La commande `import_bill_quantities` (`text` : le CSV, `dry_run` : true par défaut) répond comme `import_into` : `applied`, `changed`, `unchanged`, `ambiguous`, `rows` avec les modifications ou la raison, et `ignored_fields`. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Textes qui ne sont pas traduits (feuille de route F22.1) : les commandes `add_do_not_translate` et `remove_do_not_translate` de `languages` (`text` : une ligne ou plusieurs) mettent une ligne des textes du projet dans la liste du projet des textes qui restent tels quels et l'en retirent, une étape d'annulation chacune (`added`, `removed`) ; `list_do_not_translate` donne la liste. Une entrée peut avoir des espaces réservés (`OEC-%0`). Un texte de la liste reste inchangé dans la sortie de chaque langue, même si le dictionnaire a une entrée pour lui ; `missing_words`, le contrôle `translations`, `collect_texts`, `suggest_translations`, le CSV du dictionnaire et les lignes que reçoit un traducteur l'omettent, et `fill_translations` le compte dans `skipped`. Son entrée du dictionnaire reste et vaut de nouveau dès que le texte n'est plus dans la liste. Le fichier du projet garde la liste comme `keep` dans `data/languages.json`, omise si elle est vide. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Ce qui est traduit (feuille de route F22.4) : `translation_extent` de `languages` liste les genres de textes (`text_kinds` : le `kind` et le `field` des emplacements que donne `missing_words`, comme `symbol.function_text`, `text.text` ou `device.` suivi de la clé d'une propriété marquée à traduire) et les types de page (`page_types`), chacun avec `key`, `title` et `translated`. `set_translation_extent` (`text_kinds`, `page_types` : clés séparées par des virgules ou des espaces ; `translate`) les active ou les désactive en une étape d'annulation. Un texte désactivé reste inchangé dans la sortie de chaque langue et dans les langues d'affichage des pages, et `missing_words`, `collect_texts`, le contrôle `translations` et les lignes envoyées à un traducteur l'omettent. Son entrée reste dans le dictionnaire et traduit toujours les mêmes mots ailleurs. Le fichier du projet garde ce qui est désactivé dans `skip_texts` et `skip_pages` de `data/languages.json`, omis quand tout est traduit. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Suggestions à la saisie (feuille de route 4.13) : la commande `suggest_translations` de `languages` (`text`, `limit` facultatif, 10 par défaut) liste les lignes des dictionnaires du projet et du système qui contiennent le texte, sans tenir compte de la casse, et ont une traduction dans une langue cible : celles qui commencent par lui d'abord. Chacune a `text`, `translations` (code de langue vers traduction, celle du projet avant celle du système) et `system` (vrai pour une ligne que seul le dictionnaire système a). Le texte de fonction, la description de page et les textes libres de l'éditeur les proposent dans une fenêtre contextuelle sous le champ pendant la saisie ; en choisir une définit le texte et copie dans le dictionnaire du projet les traductions qu'il n'a pas, en une étape d'annulation. Seuls les dictionnaires sont lus : rien ne quitte l'ordinateur pendant la saisie. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

Textes de propriétés placés : la commande `remove_placed_property` (`id`, `key`) du plugin intégré `properties` supprime le texte de la clé, chaque copie de celle-ci, et répond avec `removed` et `placed` ; une clé non placée sur le symbole et une clé à laquelle un autre texte du symbole est ancré sont refusées. `get_page` liste les `placed_properties` de chaque symbole : `key`, `dx`, `dy`, `size`, `hidden` et `dock_to`. `place_property` et `remove_placed_property` ignorent les espaces autour de `key`. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Propriétés listes : un `format` de `define_property` qui commence par `each` définit une liste (`each point in connection_points`, puis `name: point.name` et d'autres parties, une par ligne). `list_property_definitions` donne ses `parts` (`null` pour toute autre propriété) et `get_properties` une valeur pour chaque partie de chaque entrée, `user.io[2].address` ; ces clés valent aussi dans `place_property`. La commande `place_list_property` (`id`, `key`, en option `parts` et `distance` en mm, 5 sans indication) place les textes de toutes les entrées à côté d'un symbole, une ligne par entrée et une colonne par partie ; elle répond `added`, les clés des nouveaux textes, et `placed`. Un texte déjà placé reste où il est. `eval_format` donne une liste sous forme de lignes de clé et de valeur. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangé.

Galerie de propriétés : `list_property_gallery` (en option `filter` et `object`) liste les propriétés prêtes à l'emploi fournies avec le programme : `entry`, `name`, `description`, `class`, `format` et `preview` (`object` et `text` : ce qu'elle donne pour l'objet, ou pour le premier du projet où elle donne un texte ; `null` s'il n'y en a pas). Elles ne figurent dans aucune liste du projet et n'y sont jamais calculées tant que `add_gallery_property` (`entry`, en option `key`) n'en ajoute pas une comme propriété définie par l'utilisateur ; la réponse est celle de `define_property`. Un plugin ajoute ses propres entrées avec `reg.gallery_property(Entry { … })`, un plugin externe les liste comme simples données sous `gallery` de `describe` : `key` (snake_case, unique), `name`, `description`, `class` (`device`, `function`, …) et `format` ; un format illisible fait refuser le plugin. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangé.

Texte de fonction automatique : la propriété `function.automatic_text` est le texte de fonction saisi, sinon ce que le format `function.automatic_text_format` donne pour la fonction ; sans format, c'est le texte de fonction de chemin de la colonne. Le format est une valeur ordinaire : `set_project_defaults` le fixe pour le projet, `defaults` de `define_function` pour une définition de fonction, `set_properties` pour une seule fonction ; un texte qui n'est pas un format est refusé. La relation `signal_target` d'un point de connexion mène aux premières fonctions qui interrompent son signal, à travers les bornes, les connecteurs et les points d'interruption et sur d'autres pages. `enter_automatic_function_texts` (en option `ids`) saisit le texte automatique des fonctions qui n'en ont pas en une seule étape d'annulation et répond `changed`, leurs ID ; sans `ids`, les pages validées restent telles quelles, un des `ids` sur une page validée est refusé. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangé.

Modifications locales des schémas de placement : un texte modifié sur un symbole qui utilise un schéma (`place_property`, ou déplacé ou mis en forme dans le mode texte de l'éditeur) est marqué comme défini par l'utilisateur, et placer à nouveau le schéma (`apply_property_scheme` sans `ids`, `edit_property_schemes`) le conserve. `apply_property_scheme` avec `ids` remplace chaque texte. La commande `reset_placed_property` (`id`, `key`) reprend le texte de la clé depuis le schéma ; une clé que le schéma ne place pas est supprimée comme par `remove_placed_property`. Elle répond avec `scheme`, `placed` et `user_defined`. `get_page` donne à chaque symbole d'un schéma son `scheme` et `user_defined`, et à chaque entrée de `placed_properties` son `user_defined`. Un projet contenant un tel texte est écrit au format 2026.12.27. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangé.

Placements supplémentaires : un symbole qui montre une fonction dessinée ailleurs (feuille de route 2.19) a dans `get_page` `placement_of`, l'identifiant du symbole de cette fonction ; ses `label` et `function_text` sont ceux de la fonction. `update_symbol` avec `label` ou `function_text` et les commandes de propriétés modifient la fonction, et sont refusées là où elle est dessinée sur une page validée.

Opérations sur les placements (feuille de route 2.19) : le plugin intégré `drawing` a cinq commandes pour les symboles d'un appareil. `id` est l'identifiant d'un symbole ; `list_placements` donne aussi pour chaque symbole `function`, l'identifiant du symbole qui porte sa fonction, et `main`, qui dit si cette fonction est la fonction principale de l'appareil ou pourrait l'être. `place_function` (`id`, `page`, `symbol`, `x`, `y`, en option `rotation`, `mirror` et `exact`) dessine une fois de plus la fonction de `id`, une fonction ou l'un de ses placements. `x` et `y` sont arrondis à 4 mm ; avec `exact`, ils restent tels quels. Le nouveau symbole est un placement supplémentaire et doit être un symbole unifilaire ou de vue d'ensemble ; sur une page de vue d'ensemble, tout symbole convient sauf un symbole P&ID. Une fonction dessinée seulement en unifilaire prend son symbole multifilaire sur une page de schéma : le nouveau symbole est alors la fonction et l'ancien son placement, et la réponse l'indique dans `function_moved` (`from`, `to`). La commande le refuse lorsqu'un autre symbole porte la fonction principale de l'appareil (une fonction auxiliaire le reste à côté), lorsque la seule fonction principale deviendrait un contact, et pour un symbole P&ID. `move_placement` (`id`, `x`, `y`, en option `page`) déplace un symbole, aussi vers une autre page ; il garde son identifiant, son repère et ses liens, et les fils de la page qu'il quitte y restent. Les deux refusent une page graphique, un type de représentation qui n'est pas actif et un deuxième placement d'un type autre que `overview` ; `move_placement` refuse aussi de mettre la fonction elle-même sur une page de vue d'ensemble, sauf si son symbole est un symbole de vue d'ensemble, ainsi que la seule fonction principale d'un appareil, dessinée en unifilaire. `replace_symbol` (`id`, `symbol`) échange le symbole contre un autre ayant le même nombre de points de connexion et refuse un autre nombre, que `update_symbol` accepte ; avec les deux, un placement supplémentaire le reste. Un échange qui change le type de représentation est contrôlé comme un déplacement et refusé s'il laisse l'appareil sans fonction principale. Ces trois commandes répondent avec le symbole, sa `page` et son type de représentation (`type`), les deux premières aussi avec `wires_cut` quand le symbole a été inséré dans des fils. `remove_placement` (`id`) retire un symbole et répond avec `removed`, `tag` et `function`, le symbole qui porte maintenant la fonction, ou `null` quand la fonction a disparu avec son seul symbole. Elle refuse le seul placement de la fonction principale ; une vue d'ensemble ou un élément de l'implantation d'armoire ne compte pas comme un autre. `set_main_function` (`id`) fait de la fonction la fonction principale de son appareil : les autres symboles d'une fonction principale de celui-ci deviennent des fonctions auxiliaires. Elle répond avec `tag`, `main` et `auxiliary` (leurs identifiants), et refuse une fonction qui n'est dans aucune représentation pouvant porter la fonction principale et, à côté d'autres fonctions, un symbole qui ne dessine pas de fonction principale, comme un contact. Un appareil auquel il ne reste que des fonctions auxiliaires (sa fonction principale supprimée ou dotée d'un autre repère, une copie) reçoit la première comme fonction principale. Les cinq refusent un symbole qui n'appartient à aucun appareil, un rail, une goulotte ou un autre élément de l'implantation d'armoire qui n'est pas un appareil et une modification sur une page validée. Le type de représentation découle de la page et du symbole. Le réglage de projet `project.active_representation_types` liste les types actifs, leurs clés séparées par des virgules (`multi_line`, `single_line`, `overview`, `pid`, `fluid`, … ; vide : tous), et refuse une clé inconnue ; le contrôle `representation_types` avertit des symboles d'appareils dessinés dans un autre type. Quand une fonction passe à un autre symbole, par `remove_placement`, `place_function` ou la suppression de son symbole, ce symbole avec son propre identifiant est désormais la fonction : lisez l'identifiant dans la réponse ou de nouveau dans `list_placements`. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée. `link_placement` (`id`, `function`) fait du symbole `id` un placement supplémentaire de la fonction `function` de son appareil dessinée ailleurs : un symbole unifilaire ou de vue d'ensemble, ou un dessin multifilaire sur une page de schéma avec le même genre de fonction et les mêmes désignations de points de connexion, qui devient sa référence croisée de paire (type `pair_cross_reference`, comme dans EPLAN). Une référence croisée de paire n'a pas de fils : `link_placement` refuse un dessin câblé et nomme ses points de connexion câblés. La fonction câblée et sa référence croisée de paire renvoient l'une à l'autre, et la fonction principale de l'appareil ne liste plus cette fonction. Avec `function` 0, le symbole redevient une fonction à part entière. Il répond avec `id`, `function` et le type de représentation (`type`). La vérification du projet signale les désignations de points de connexion d'un appareil utilisées par deux de ses fonctions dessinées de la même manière et propose `link_placement` comme correction rapide. Une borne dessinée une fois de plus avec `place_function` sur une page de schéma en est une partie : câblée là et reliée à la borne, avec les prochains points de raccordement libres de son article. `distribute_terminal` (`id`, `page`, `x`, `y`, facultatifs `dx`, `dy` et `count`) dessine des parties en rangée jusqu'à ce que tous les points de raccordement de l'article soient dessinés, ou `count` d'entre elles, et répond avec `terminal`, `pieces` et `wires_cut` ; `get_strip` donne les `pieces` de chaque borne. `optimize_terminals` (`strip`, facultatifs `ids`, `part`, `part_n`, `part_pe`, `part_shield`, `points`, `keep_designations`, `keep_point_designations`, `sort_connected`, `sort_pe` et `scheme`) réunit des parties reliées en bornes complètes ; il répond comme `get_strip` avec `optimized` (pour chaque borne `id`, `key`, `was`, `drawings`, `points`, `part` et `changed`), `jumpers_made`, `order_changed` et `left_out` (`id`, `key`, `reason`). Avec `dry_run`, il les énumère seulement et ne change rien.

Placements dans l'implantation d'armoire (feuille de route 2.19) : un élément d'un appareil entier est le placement `panel_2d` de la fonction principale de son appareil. `list_placements` donne aussi `function` et `main` pour lui ; `function` est `null` pour une borne ou un article placés seuls et pour un appareil sans fonction principale. Rien n'est enregistré pour cela : après `set_main_function`, l'élément appartient à la nouvelle fonction principale, et `rename_device` renomme l'élément avec l'appareil. `place_function` avec `enclosure` (`face` en option) au lieu de `page` et `symbol` y place l'appareil de la fonction principale `id` (`id` peut aussi être l'élément d'un appareil entier dans l'implantation d'armoire : il représente sa fonction), avec l'article et la taille tirés de ses articles, et répond avec l'élément, son `enclosure`, son `type` et sa `function`. Elle refuse une fonction qui n'est pas la principale, un appareil déjà présent dans l'implantation d'armoire (aussi avec son groupe d'appareils ou son distributeur), un local, ainsi que `page`, `symbol`, `rotation`, `mirror` ou `exact` à côté de `enclosure`. `remove_placement` retire l'élément `id` d'un appareil de l'implantation d'armoire ; ce qui est monté dessus reste. Sa `function` est la fonction que l'élément montrait et qui reste dans le schéma, ou `null` là où `list_placements` donne `null`. `move_placement`, `set_main_function` et `replace_symbol` refusent un élément de l'implantation d'armoire : `set_panel_item` le déplace. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

Contre-connecteurs (feuille de route 2.21) : une ligne de `project.plugs` peut avoir `mate`, l'id cachée de l'appareil de son contre-connecteur (son repère est la clé de cette id dans `device_ids`) ; les broches d'un connecteur et de son contre-connecteur de même désignation sont accouplées quand les deux lignes se nomment l'une l'autre. Le plugin intégré `plugs` a les commandes `couple_plugs` (`plug`, `counterpart` ; un connecteur couplé auparavant est découplé de son ancien contre-connecteur, un repère qui n'est pas un connecteur est refusé) et `uncouple_plugs` (`plug`), chacune une étape d'annulation pour les deux connecteurs, et `get_plug` montre `counterpart` (`id` et `plug`, `null` sans contre-connecteur). Les lignes des connecteurs ont changé, donc `API_VERSION` vaut 2 ; un plugin écrit pour 1 fonctionne toujours, et un projet par lequel il répond garde `mate` tel qu'il l'a reçu.

Définitions de connecteurs (feuille de route F08.15) : une ligne de `project.plugs` peut avoir `definition` avec `kind` (`plug`, `coupling`, `receptacle`), `side` (`Pair`, `Male`, `Female`), `function_text` et `pins`, les désignations avec le côté de chacune ; le connecteur existe alors sans broche placée. Une ligne des articles d'un appareil peut avoir `pins`, les désignations des broches qui la portent : elle compte une fois pour chacune. Le plugin `plugs` a les commandes `define_plug` (`plug`, en option `kind`, `side`, `function_text`, `part`), `add_plug_pins` (`plug`, en option `pins`, `side` ; sans `pins` celles des boîtiers), `remove_plug_pins` (`plug`, `pins`), `rename_plug_pin` (`plug`, `pin`, `new`) et `set_plug_contacts` (`plug`, `pins`, en option `parts`, en option `side` : `male` ou `female`, dont les contacts sont remplacés tandis que ceux de l'autre côté restent ; `list_devices` le montre comme `side` de l'article). Pour un connecteur défini, `get_plug` montre aussi `definition` et, pour ses broches, `defined`, `not_placed` et `contacts` ; `list_plugs` montre `definition` et `pins_defined`, `list_devices` les `pins` d'un article. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

### Normes ordonnées

Les hôtes qui annoncent `library_standards` conservent `standards` dans le projet : `order` (les normes placées avant General, la première qui a une clé l'emporte), `kinds` (des listes propres à un type), `pins` (par type et clé, la norme à laquelle un élément reste attaché) et `libraries` (par norme, ses `plot_frame`, `macro`, `page_template`, `plot_style_table`, `title_block`, `report_form` (un objet par nom de rapport), `report_scheme`, `report_definition`, `table`, `labeling_scheme`, `import_scheme`, `export_profile`, `numbering_scheme`, `property_scheme`, `check_scheme`, `revision_style`, `revision_index_scheme`, `comparison_scheme`, `workflow_bundle`, `symbol` et `component_class` (macros de fenêtre et de page)). Un cadre, une macro 3D, un modèle de page, un cartouche, un formulaire de rapport (clé : le nom du rapport), un schéma de rapport (clé : `<report>/<name>`), une définition de rapport, une table de remplacement globale (`table`), un schéma de repérage, un schéma d'importation, un profil d'exportation, un schéma de numérotation (clé : le type qu'il numérote), un schéma de comparaison, une macro de fenêtre ou de page ou la table de styles de tracé est cherché par sa clé dans les normes de la liste jusqu'à General, les éléments propres du projet. Un projet dont les normes contenaient des éléments était écrit au format de fichier 9, un projet sans au format 8 ; depuis le format 2026.12.27, chaque projet est écrit dans le format le plus récent. Un plugin qui répond avec un projet conserve `standards` tel qu'il l'a reçu ; les champs et types que l'hôte ne connaît pas sont conservés aussi.

Les dispositions de propriétés, les schémas de vérification, les styles de révision et les schémas de numérotation de l'indice de révision sont désignés par l'ID de bibliothèque d'un élément : `scheme` d'un symbole, `scheme_id` de `check_settings`, `style` et `index_scheme` de `revision_marking`. Une telle référence vaut pour la clé de l'élément qui a cet ID, dans General ou dans une autre norme, et la clé est cherchée dans la liste : un changement de la liste change donc l'élément et laisse la référence telle quelle. Un élément renommé par une synchronisation garde son ID, la référence le suit donc. Quand un changement retire l'élément et qu'une autre norme en a un du même nom, la référence reçoit l'ID de celui-ci ; si des symboles d'une page validée devaient changer pour cela, le changement est refusé en nommant la page. Quand un fichier d'élément est supprimé à la main, rien ne peut le refuser : la vérification `standards` signale alors le choix dont aucune norme n'a plus l'élément. Quand une disposition vient d'une autre norme après `set_standards`, `pin_library_item`, `copy_library_item`, `remove_library_item` ou `sync_library`, ses symboles sont de nouveau placés d'après elle sur les pages modifiables. Un changement après lequel aucune norme n'aurait plus une disposition utilisée par des symboles, ou le schéma de vérification, le style de révision ou le schéma de numérotation de l'indice de révision choisis, est refusé. Tant qu'une norme les masque, les commandes qui modifient ces éléments le refusent, aussi `set_check`, `set_message_level`, `set_message_type` et `import_check_scheme`, qui modifient le schéma de vérification utilisé. `list_property_schemes` et `list_check_schemes` donnent `standard`.

Une norme du projet peut aussi contenir des symboles : sous leur propre clé `user:`, ou sous la clé d'un symbole fourni, à la place duquel ils sont alors dessinés. `copy_library_item` avec `kind` `symbol` copie un symbole du projet dans une norme, avec `as` (`coil`) sous la clé du symbole fourni. Quand un symbole dessiné à la place d'un symbole fourni en diffère par plus que le dessin, les réponses de `set_standards`, `copy_library_item`, `remove_library_item` et `pin_library_item` ont `symbol_differences`, une liste de `key`, `standard` et `differs` (`points`, `function`, `connections` : ponts, points internes, raccords de fluide et directions), et la vérification `standards` le signale : les réseaux des pages peuvent alors différer. Dans les calculs et la simulation, il reste ce qu'est la clé fournie. Les symboles que le projet contient pour une norme sont cherchés avant ceux fournis du même nom : la `nfpa` du projet vient donc avant la `nfpa` fournie. Aucun symbole placé ne change : chaque page qui place la clé dessine le premier symbole trouvé, et les exports font de même. Un changement après lequel un symbole aurait d'autres points de connexion (désignation et position) qu'avant est refusé et les nomme, car des fils s'y terminent ; de même un changement après lequel aucune norme n'aurait plus un symbole placé. Les symboles fournis ne peuvent être ni copiés dans une norme ni retirés d'une norme.

`adopt_us_conventions` (plugin `standards`) adopte les conventions américaines en une étape : la propriété de projet `project.units` devient `in` (longueurs, coordonnées et nouvelles cotes en pouces), `nfpa` passe devant les normes et `Tabloid ladder (NFPA)` devient le cadre par défaut des pages qui n'en choisissent aucun ; la réponse a `units`, `default_frame` et `standards`.

Le plugin intégré `standards` a les commandes `list_standards`, `set_standards` (`order`, `kind`), `copy_library_item`, `remove_library_item`, `pin_library_item` (un `standard` vide retire l'épinglage ; refusé s'il n'y en a pas) et `resolve_library_item` (`kind`, `key`). `set_library_master` (`folder` ; vide la retire) définit la bibliothèque maître de General, un dossier de l'entreprise que `sync_library` prend comme `source` quand aucune n'est nommée et avec lequel l'éditeur compare à l'ouverture du projet (`masters` de `list_standards`). `set_library_follow` (`mode` : `offer` ou `apply` ; `followed` de `list_standards`) définit comment le projet suit cette bibliothèque maître : avec `apply`, l'éditeur reprend sans demander les éléments plus récents dans la bibliothèque maître, en une seule étape d'annulation, à l'ouverture du projet et lors de *Synchroniser la bibliothèque…*, et ne propose que le reste (jamais un élément nouveau, un élément modifié des deux côtés, une copie plus récente du projet ou un élément épinglé) ; refusée sans bibliothèque maître, et retirer la bibliothèque maître retire aussi le mode. `list_standards` nomme les types qu'une norme peut contenir dans `can_hold` et ceux qui restent à General dans `general_only` (`kinds` et `reason`). `set_standards`, `pin_library_item`, `copy_library_item` et `remove_library_item` répondent avec `changed` : les cadres, cartouches, formulaires, schémas et définitions de rapport, les tables de remplacement globales que nomment les formats, le schéma de repérage choisi et les schémas de numérotation des types dont les éléments gardent un numéro qui diffèrent après la modification (`kind`, `key`, `from` et `to` : les normes, null pour un élément intégré), leurs `pages`, celles qui sont validées (`released`) et leurs blocs de rapport (`report_blocks`) ; les pages validées changent aussi. Pour une disposition de propriétés, `pages` sont les pages dont les symboles sont placés selon elle, et les pages validées (`released`) gardent leurs textes. `set_standards` et `remove_library_item` sont refusées, en nommant les pages, quand un cadre, un cartouche, un schéma ou une définition de rapport utilisé par les pages (ou les blocs de rapport) ne serait plus trouvé (un cartouche qui porte le nom d'un cartouche intégré revient à celui-ci ; un rapport sans formulaire propre montre toutes ses colonnes), et quand un format perdrait sa table de remplacement ou le marquage le schéma de repérage choisi. La modification ou la suppression d'un élément masqué par une norme est refusée par `set_frame`, `delete_frame`, `set_title_block`, `title_block_from_dxf`, `add_title_block_image`, `rename_title_block`, `delete_title_block`, `set_report_scheme`, `move_report_column`, `define_report`, `delete_report`, `save_page_template`, `delete_page_template`, `save_panel_macro`, `import_plot_styles`, `define_replacement_table` et `remove_replacement_table` (niveau `global`), `set_marking_scheme` (le choisir n'est pas refusé), `move_marking_column`, `set_import_scheme`, `remove_import_scheme`, `set_export_profile`, `remove_export_profile` et `set_numbering_scheme` ; `list_page_templates` et `list_title_blocks` donnent `standard` (la norme d'où vient un élément, null pour un élément intégré) et ne comptent un élément comme `builtin` que tant qu'aucune norme ne l'a ; `list_report_schemes`, `list_report_definitions`, `marking_schemes`, `list_import_schemes`, `list_export_profiles` et `list_numbering_schemes` donnent aussi `standard` ; une bibliothèque de propriétés chargée laisse de côté les tables de remplacement masquées par une norme ; `parts_company_forms` laisse de côté les cadres, cartouches, schémas et définitions de rapport masqués par une norme et les cite dans `shadowed`. Le contrôle `standards` liste les cadres, cartouches, formulaires, schémas et définitions de rapport des pages, les tables de remplacement des formats, le schéma de repérage choisi et les schémas de numérotation des types dont les éléments gardent un numéro pris dans une norme plus bas dans la liste que la première qui a leur type. Les noms de normes sont mis en minuscules et ne contiennent que des lettres, des chiffres, `_`, `-` et `.` ; les noms d'un fichier de projet sont normalisés de même à la lecture (`general` est General : ses éléments dans `libraries` sont écartés). `copy_library_item` ne copie que dans une norme de la liste du type. Un projet partagé ne passe au format 9 sur le serveur de projets que tant qu'aucune autre session ne l'a ouvert (l'enregistrement est refusé jusqu'à ce qu'elles ferment), car les sessions de versions plus anciennes ne remarqueraient pas le changement. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

### Numéros d'élément du projet

Les symboles et définitions de fonction du projet gardent un numéro d'élément propre (feuille de route 3.7), selon le schéma de numérotation de leur type (`list_numbering_schemes`) : `number` d'un symbole et d'une définition de fonction dans le fichier de projet, omis quand il est vide (un projet qui en contient un est écrit au format 2026.12.27). `set_item_number` (plugin `numbering` ; `kind` `symbol` ou `function_definition`, `key`, `number`, vide le retire) le donne en une étape d'annulation et refuse un numéro qui ne correspond pas au schéma, qu'un autre élément du type possède (pour une définition de fonction aussi un élément livré), ou dont le segment des points de connexion (le cinquième ; `n` pour un nombre quelconque) diffère des points de connexion de l'élément ; `set_numbering_scheme` (`kind`, `segments` : objets avec `key`, `name` et `step`, ou `remove`) donne au projet son propre schéma pour l'un des deux types (`numbering_schemes` dans le fichier de projet, omis quand il est vide ; le type de bibliothèque `numbering_scheme`, qu'une norme peut contenir aussi), ne change aucun numéro et répond avec les éléments dont le numéro ne correspond pas (`misfits`), et c'est le segment `points` d'un tel schéma qui est comparé ; `list_numbering_schemes` donne les schémas qui s'appliquent dans le projet ouvert avec la norme dont ils viennent (`standard` ; `null` : livré) ; `list_item_numbers` (`kind`, facultatif) liste les éléments avec leur `number` (`null` : aucun). `list_function_definitions` et `define_function` affichent `number` (une définition livrée son numéro dérivé) ; une copie sous une autre clé (`from`) ne reprend pas le numéro de sa base. Le contrôle `item_numbers` signale de tels numéros écrits à la main dans les fichiers. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

Les hôtes qui annoncent `item_numbers` dans `project_features` conservent ces numéros, les schémas et l'ordre ci-après dans le projet. L'ordre de l'arborescence des symboles du centre d'insertion (feuille de route 3.7) est `order` du schéma de numérotation du projet pour le type `symbol` : le numéro d'un symbole, ou celui qu'un groupe représente, et sa clé de tri ; omis s'il est vide, et un schéma sans `segments` a ceux fournis. `move_symbol_tree_entry` (plugin `numbering` ; `number`, et `before`, `after` ou `reset`) déplace une entrée parmi celles de son groupe en une étape d'annulation, ne change que des clés de tri et répond avec les numéros du groupe dans leur `order`. Les ajouts sont rétrocompatibles ; `API_VERSION` est inchangée.

La commande `edit_routing_path` (plugin `routing` ; `enclosure`, `id` et, en option, `points`, `height`, `width`, `kind`, `classes`, `reserve`, `name`, `closed`, `length`) modifie un chemin de routage en une étape d'annulation (feuille de route 2.27) ; ce qui n'est pas indiqué reste, des `classes` vides les autorisent toutes. `closed` et `length` sont de nouveaux champs d'un chemin dans le fichier de projet, omis quand ils ne disent rien (ils demandent le format 2026.12.27, dans lequel tout projet est écrit). Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

`preferred` de `edit_routing_path` ainsi que `closed` et `preferred` de `set_panel_item` (goulottes seulement) fixent les voies que le routage évite ou pour lesquelles il fait un détour ; `add_routing_path` et `edit_routing_path` acceptent une `face` (par exemple `door`, `left` ou `plane1a`) sur laquelle `points` et `height` sont donnés, par défaut la plaque de montage. Les trois champs `RoutingPath::preferred`, `PanelItem::closed` et `PanelItem::preferred` sont omis du fichier de projet quand ils sont faux (format 2026.12.27).

Les commandes `add_route_rule` (plugin `routing` ; `wire` sous la forme `from|to`, `through` et `avoid` avec des ID de goulottes, de chemins de routage et de passages de porte, en option `position`), `edit_route_rule` (`id`), `move_route_rule` (`id`, `position`) et `remove_route_rule` (`id`) modifient la liste ordonnée des règles de routage, une étape d'annulation chacune ; `list_route_rules` donne les règles avec leurs étapes et leurs problèmes (feuille de route 2.27). La première règle a la plus haute priorité. Le contrôle `route_rules` signale chaque étape ignorée. `route_rules` est un nouveau champ de l'implantation dans le fichier de projet, omis quand il est vide (il demande le format 2026.12.27, dans lequel tout projet est écrit) : `{"id": 7, "applies_to": {"Route": "-K1:2|-X1:1"}, "steps": [{"take": "Through", "object": 12}]}`. Au lieu de `wire`, une règle générale a `potential` (un nom), `class` (`power`, `control` ou `signal`) ou `all` (`cables` ou `wires`), exactement un d'entre eux ; `list_route_rules` rend la même clé, et le fichier de projet a `{"Potential": "24V"}`, `{"Class": "Signal"}`, `"Cables"` ou `"Wires"` dans `applies_to`. Depuis le format 2026.12.27, la liste contient aussi la façon dont un tracé est posé à la main : une règle avec la cible `{"Route": "<route>"}` (`{"Wire": …}` est toujours lu comme telle), dont les étapes sont `{"point": {…}}` et `{"beside": {"route": …, "from": {…}, "to": {…}}}`. Le champ `controls` de l'implantation ne garde que la couche et les extrémités dénudées d'un tracé ; ses anciens `points`, `slant_end` et `follow` sont lus et deviennent de telles règles. Les commandes des tracés gardent leurs noms, paramètres et réponses ; `list_route_rules` donne ces règles sous la clé `route`, et `edit_route_rule` les refuse. Une telle règle peut avoir plusieurs étapes `beside`, dans leur ordre : le parcours longe chacune entre son `from` et son `to`, et le routage automatique pose le chemin entre deux d'entre elles ; `follow_route` prend `stretch` (à partir de 1) pour une étape supplémentaire et renvoie sous `further` les parcours qu'il suit plus loin. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas. `through` et `avoid` acceptent aussi des segments d'un faisceau dont la topologie est enregistrée, sous la forme `-WH1:S1` (feuille de route 2.42) : l'étape est `{"take": "Through", "segment": 31}` et guide les fils qui passent dans le faisceau ; `closed` de `set_harness_segment` écarte tous les fils d'un segment (format 2026.12.28).

Les commandes `add_door_crossing` (plugin `routing` ; `enclosure`, `y` et, en option, `leaf`, `width`, `length`, `kind`, `classes`, `name`), `edit_door_crossing` (`enclosure`, `id` et ce qui change) et `remove_door_crossing` (`enclosure`, `id`) modifient les passages des vantaux, une étape d'annulation chacune ; `list_door_crossings` les donne avec leurs problèmes, que le contrôle `door_crossings` signale aussi (feuille de route 2.27). Les fils, les câbles et la longueur calculée des tuyaux y passent : d'abord par un passage pour leur genre ou leur classe, puis par le plus proche. `leaf` compte à partir de 1 dans les commandes. `door_crossings` est un nouveau champ d'une armoire dans le fichier de projet, omis quand il est vide (il demande le format 2026.12.27, dans lequel tout projet est écrit), où `leaf` compte à partir de 0 : `{"id": 7, "name": "C1", "leaf": 0, "y": 700, "width": 50, "kind": "Wires"}`. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

La commande `field_edit_segment` (plugin `field` ; `segment` et, en option, `a`, `b`, `kind`, `width`, `height`, `classes`, `divider`, `reserve`, `part`, `length`, `bend_radius`, `closed`, `name`) modifie un tronçon du réseau de cheminement de l'installation en une étape d'annulation (feuille de route 2.27) ; ce qui n'est pas indiqué reste, `classes` vide les autorise toutes. Aucun câble n'est posé dans un tronçon `closed` ; `field_add_segment` accepte aussi `closed`, et `field_plan` l'indique. `closed` est un nouveau champ d'un tronçon dans le fichier de projet, omis quand il n'est pas mis (il demande le format 2026.12.27, dans lequel tout projet est écrit). Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

### Empreintes des éléments de bibliothèque

`list_library_items` (plugin `library`, en lecture seule) liste les éléments de bibliothèque
du projet (articles, symboles, cartouches, cadres, macros, schémas de rapports et les autres
types qu'un dossier de projet écrit comme fichiers de `library/`), chacun avec `standard`
(`general`, ou la norme du projet qui le contient), `kind`, `key`,
`id` et `hash`. `kind` ne liste que les éléments d'un type : `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `report_scheme`, `property_scheme`, `function_definition`, `property`, `table`, `page_template`, `layer`, `report_form`, `rule_set`, `plot_style_table`, `dictionary`, `labeling_scheme`, `page_type`, `report_definition`, `check_scheme`, `view_definition`, `revision_style`, `revision_index_scheme`, `segment_definition`, `script`, `numbering_scheme`, `comparison_scheme`, `component_class`, `workflow_bundle`, `macro_update_scheme`, `member_numbering`, `designation_scheme`, `parts_import_scheme` ; un autre
nom est une erreur qui les énumère.

`pin_library_revision` (`kind`, `key` ; `unpin` le retire) épingle un élément de bibliothèque à
la révision du projet : `sync_library` et la boîte de dialogue *Synchroniser la bibliothèque* le
listent avec le cas `pinned` et ne le remplacent ni ne le suppriment, même si la source est plus
récente, et un `take` de cet élément est refusé. Les épinglages sont gardés dans
`standards.revision_pins` (par type, les ID des éléments, de sorte qu'un épinglage suit un
renommage) ; `list_library_items` les donne comme `revision_pins`. `unpin` accepte aussi un tel ID
comme `key` : l'épinglage d'un élément qui n'existe plus n'est trouvé par aucune clé.

Une synchronisation ne reprend sans demander un élément plus récent dans la source que si les historiques montrent que l'état de la
source est issu de celui du projet. Si le projet est revenu à son état depuis un état à partir duquel la source a continué (une
synchronisation annulée, une modification en arrière), l'élément est `both_changed` et le côté du projet est proposé, même avec une date
plus ancienne. Si l'état du projet n'est pas celui de sa dernière révision, ou si la source l'a dépassé puis y est revenue, il reste
`source_newer` mais n'est pas repris. Les deux lignes ont `uncertain` (date et auteur de l'état du projet), une note le dit, et `take`
avec le nom reprend l'élément. Une modification propre que le projet a annulée ne compte pas, ni un élément sans révisions.
Tant que l'historique du projet n'est pas entièrement lisible, chaque élément n'est repris que par son nom ; les notes disent
ce qui manque. Aucune commande ne répare les lignes endommagées : restaurez les fichiers de `history/` depuis git ou une sauvegarde.

`publish_library` (ligne de commande, MCP et l'assistant de l'éditeur) envoie des éléments dans l'autre sens, à la
bibliothèque maître ou au dossier `target`. Il liste ce qui serait envoyé sauf si `dry_run` est `false`, car l'annulation
n'atteint pas ce dossier. Sont envoyés les éléments plus récents dans le projet (`newer`) ; un élément que la bibliothèque maître
n'a pas (`new`) seulement avec `items` (`<kind>:<key>`, séparés par des virgules : seulement ceux-ci) ou `new`. Un élément marqué `uncertain` (date et auteur de l'état de la
bibliothèque maître) ne part que s'il est nommé : les historiques ne montrent pas que l'état du projet est issu de l'état actuel de la
bibliothèque maître, par exemple après une synchronisation annulée, même suivie d'une modification, ou si celle-ci n'a pas d'historique
de l'élément. L'envoi écrase cet état pour tous, et la réponse en avertit. Les autres sont
listés avec leur cas et jamais écrits, même s'ils sont nommés : `newer_in_master`, `both_changed`, `no_history`,
`removed_in_master` et `removed_in_project`. Pour envoyer un élément modifié des deux côtés, reprenez celui de la bibliothèque
maître avec `sync_library`, puis modifiez l'élément à nouveau, ou annulez cette étape et nommez l'élément : l'élément du projet suit alors celui de la
bibliothèque maître. Les révisions vont dans `history/` de la bibliothèque maître, avec une entrée `publish_library` au
nom de l'expéditeur. L'envoi tient le fichier de verrou `journal/library.lock` dans le dossier maître et compare encore une fois sous
ce verrou : si deux personnes envoient en même temps, la seconde est jugée d'après ce que la première a envoyé. Rien n'est envoyé tant que l'historique ou la bibliothèque n'est pas entièrement lisible, ni si la bibliothèque maître est un projet
d'un autre format de fichier : ouvrez-la et enregistrez-la d'abord avec cette version. Un élément sans place dans la bibliothèque maître est
listé avec la raison et ne retient pas les autres. Un dossier
verrouillé, un dossier impossible à écrire et un fichier modifié entre-temps sont des erreurs, et rien n'est écrit. Dans l'éditeur, un agent
n'envoie qu'à la bibliothèque maître que le projet nomme.

Une norme autre que General a sa propre bibliothèque maître : `set_library_master`, `set_library_follow`,
`sync_library`, `publish_library` et `pin_library_revision` acceptent `standard` (une norme que le projet nomme ; General s'il
manque). Une synchronisation porte sur une norme : elle lit les fichiers de `library/<norme>/` de sa bibliothèque
maître, connaît les mêmes cas que celle de General et ne change ni la liste, ni les épinglages, ni les éléments
d'une autre norme. Ses lignes portent `standard` et s'appellent `<norme>:<type>:<clé>`
(`acme:title_block:Client`), aussi dans `take` ; les noms de General restent tels quels. Un élément nouveau ou
renommé après lequel le projet trouverait un élément utilisé dans une autre norme n'est pas repris par défaut : sa
ligne a `moves` (`from`, `to` : les normes, null pour un élément intégré ; `used_by` : les pages et les blocs de
rapport, vide quand le projet entier l'utilise), et `take` avec son nom le reprend. La réponse a `changed`, comme
celle de `set_standards`, et une reprise après laquelle une page ne trouverait plus son élément est refusée en
nommant les pages.

L'empreinte est le hachage BLAKE3, en 64 chiffres hexadécimaux, du contenu de l'élément sous
une forme normale : l'`item` de son fichier en JSON sans blancs, les clés de chaque objet
triées selon leurs octets UTF-8. Dans les chaînes, seuls `"` et `\` sont échappés (`\"`,
`\\`) ainsi que les caractères de contrôle U+0000 à U+001F, en `\b`, `\f`, `\n`, `\r`,
`\t` ou sinon `\u00xx` avec des chiffres hexadécimaux minuscules ; tout autre caractère reste
en UTF-8. Un entier de 64 bits (un nombre écrit sans `.` ni exposant, de -2^63 à 2^64-1) est
écrit exactement avec ses chiffres, aussi au-delà de 2^53. Un flottant entier de valeur
absolue inférieure à 2^53 est écrit comme un entier (`60.0` comme `60`), sauf -0.0, qui garde
son signe et s'écrit `-0.0`. Tout autre flottant est écrit sous la forme la plus courte qui se
relit comme la même valeur, comme l'écrit serde_json 1.0.154 (avec zmij) : avec un point
décimal quand son premier chiffre est entre 10^-5 et 10^15 (`0.00001`, `123.456`), sinon avec
un exposant qui a son signe et pas de zéros en tête (`1e-7`, `1e+21`, `1.5e+300`).

L'identifiant, la clé et le nom de l'enveloppe ne sont pas hachés. Là où l'élément contient
son nom (`key` d'un symbole, `number` d'un article, `name` d'un cartouche), un renommage
change ce champ et donc l'empreinte ; le formulaire d'un type de rapport (`report_form`) ne
contient pas le rapport auquel il sert, son renommage garde donc l'empreinte. L'identifiant
dit que deux éléments sont le même. L'empreinte est celle de l'élément dans son fichier, et
une sauvegarde qui ne change rien la garde.

Une entrée n'est pas listée quand sa clé est vide, quand une autre entrée de son type a la
même clé ou quand sa clé donne le nom de fichier d'une autre entrée ; chacune de ces entrées
figure sous `skipped` avec `kind`, `key` et `reason` (`empty_key`, `repeated_key`,
`same_file`), une clé répétée donne donc une entrée pour chaque entrée qui la partage. Une clé
répétée ou un nom de fichier partagé garde tout le type dans son fichier de données au lieu
d'un fichier par élément, de même qu'une clé vide pour les types gardés dans un fichier de
données ; les articles et les symboles écrivent une entrée à clé vide dans un fichier propre.
Les autres entrées d'un type gardé dans son fichier de données sont quand même listées, avec
l'empreinte qu'aurait leur propre fichier. L'ajout est rétrocompatible ; `API_VERSION` ne
change pas.

```json
{"items": [{"standard": "general", "kind": "symbol", "key": "user:x", "id": "0193a4c2-…", "hash": "9f2c…"}], "skipped": [{"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}, {"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}]}
```

### Scripts enregistrés

Un projet conserve des scripts : des suites de commandes qui s'exécutent comme une seule modification avec une seule étape d'annulation. `define_script` (`definition`) en enregistre un après l'avoir vérifié, `list_scripts` les liste et `delete_script` (`name`) en supprime un. Chaque script est une commande à part entière, `script_<name>`, avec les paramètres qu'il déclare : la ligne de commande, le serveur MCP et `batch` la proposent comme toute autre commande, et `batch` avec `dry_run` montre ce qu'elle modifierait. L'éditeur les liste avec les commandes des plugins (onglet Plugins, recherche de commandes), sous Scripts enregistrés ; son assistant et les agents IA les appellent comme outils, et autoriser un script autorise les commandes qu'il appelle, pas son nom. Un script modifié depuis qu'il a été choisi ne s'exécute pas : un `batch` ne peut pas redéfinir un script et l'appeler.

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

- Un argument est une valeur fixe ou une expression du langage de format, écrite `{"=": "…"}`. Les expressions lisent les paramètres, l'élément d'un `for_each` (`item`, ou le nom dans `as`) et les réponses conservées par `result` ; les listes se comptent à partir de 1, et un objet d'une liste est nommé par sa position (`pages[1].name`), pas par un filtre. Un champ qu'une réponse n'a pas est vide.
- Un paramètre avec un `default` peut être omis lors d'un appel.
- `for_each` nomme une liste d'un paramètre ou d'une réponse précédente, `if` omet une exécution dont l'expression n'est pas vraie. Une exécution d'un script appelle au plus 10 000 commandes, parcourt au plus 100 000 éléments de ses listes et conserve au plus 32 Mo de réponses.
- Une étape qui échoue annule tout le script. Chaque commande est vérifiée comme si elle était appelée seule : les droits de l'utilisateur, ainsi que le dossier et les outils auxquels un serveur MCP est limité.
- Un script n'appelle que des commandes de plugins : aucun autre script, aucun outil de la session comme `save_project`, ni `machine_translate`, ni `simulate` avec un automate hors de la simulation.
- Avec `on`, un script s'exécute de lui-même après une modification du projet : `"on": {"kinds": ["created"], "objects": ["symbol"]}`, les `areas`, `kinds` et `objects` d'une entrée de `events`, `{}` pour toute modification. Ses paramètres reçoivent selon leur nom ce qui a changé : `created`, `changed`, `moved`, `deleted`, `objects` (les quatre), `pages` et `enclosures` les identifiants, `areas` les noms, `everything` si tout a pu changer ; tout autre a besoin d'une valeur par défaut. Avec un `on` non vide, `pages`, `enclosures` et `areas` ne contiennent que ce que nomment ses `areas` (`pages`, `layout`, …). Il s'exécute comme la modification d'un gestionnaire d'événements : en une étape d'annulation à part, pas après une annulation ni la modification d'un autre utilisateur, pas après sa propre modification, et au plus huit scripts et plugins à la suite.
- Un script vient avec le projet, peut-être de quelqu'un d'autre. Il ne s'exécute de lui-même que là où l'utilisateur l'autorise : la ligne de commande et le serveur MCP prennent les noms dans la variable d'environnement `OPENECRAFT_SCRIPT_TRIGGERS` (séparés par des virgules, `*` pour tous). L'éditeur demande la première fois qu'un script doit s'exécuter et retient sur cet ordinateur le script tel qu'il est : pour un script modifié, il demande à nouveau. Là où il n'est pas autorisé, un message de la ligne de commande dit une fois qu'il ne s'est pas exécuté. Appelé par son nom, il s'exécute comme avant.

### Enregistrements des plugins

Un plugin peut conserver ses propres données dans le projet : des enregistrements d'un type qu'il déclare, en Rust avec `reg.record_kind(name, kind)`, comme plugin externe sous `record_kinds` de `describe` (données seules, aucune requête ne suit). La clé d'un type dans le projet est `<plugin>.<name>`.

```json
{"record_kinds": [{"name": "point", "title": "Measuring point", "version": 1, "fields": {
  "name": {"title": "Name"},
  "limit": {"title": "Limit", "type": "number", "merge": "max"},
  "tags": {"title": "Tags", "type": "list", "merge": "union"},
  "device": {"title": "Device", "type": "object"}}}]}
```

Le `type` d'un champ est `text` (par défaut), `number`, `flag`, `list` (de textes) ou `object` (l'ID d'un objet du projet). `merge` indique ce que retient la fusion de deux branches, ou la relecture de modifications, lorsque les deux côtés ont modifié le champ différemment : `conflict` (par défaut : il est signalé), `ours`, `max`, `min` ou `union` (une liste avec ce que chaque côté a ajouté). Augmentez `version` à chaque modification des champs : un projet conserve la définition de la version la plus élevée qu'il a vue.

`list_record_kinds` liste les types, `list_records` (`kind`) les enregistrements, `set_record` (`id` ou `kind`, `fields`) en crée un ou modifie les champs indiqués, et `delete_record` (`id`) en supprime un. Une commande du plugin peut aussi modifier `records` du projet qu'elle renvoie. Chaque modification est une étape d'annulation, et une annulation ne reprend que les champs qu'elle a définis. La définition est enregistrée dans le projet avec le premier enregistrement : l'annulation, la comparaison et la fusion fonctionnent donc sans le plugin ; seule la modification en a besoin. L'ajout est rétrocompatible ; `API_VERSION` reste inchangé.

### Opérations des plugins

Un plugin peut nommer ce qu'il fait du projet : une opération d'un type qu'il déclare est une commande dont les étapes portent le type (`<plugin>.<name>`) et les paramètres, dans le journal des étapes, dans les lignes du journal et de l'historique (`operation`) et dans les `steps` d'un événement. En Rust c'est `reg.operation_kind(name, (title, help), params, changes, run)`, comme plugin externe une entrée de `operations` dans `describe`, avec la réponse à la requête `apply`. Les interfaces la proposent comme toute commande du plugin.

`changes` énumère ce que l'opération peut modifier : des types d'enregistrement du plugin par leur nom et des parties du projet par le nom de leur champ (`pages`, `layout`, `devices`, …). Une opération qui modifie autre chose échoue et ne modifie rien. Les étapes contiennent ce qui a été modifié : annuler, rétablir, une fusion et la relecture d'un journal ne redemandent donc rien au plugin et fonctionnent sans lui.

Dans la réponse, `records` crée des enregistrements (`kind`, `fields`) ou les modifie (`id`, `fields`), comme `set_record`, et `deleted_records` les supprime par leurs identifiants. Un `kind` sans point est un type du plugin lui-même. Un `project` modifié est repris en premier. L'ajout est rétrocompatible ; `API_VERSION` ne change pas.

### Avant une suppression

Un plugin peut examiner une suppression avant qu'elle ne soit faite et la refuser : en Rust avec `reg.before_removal(name, title, kinds, |prj, removed| …)`, comme plugin externe sous `before_removal` de `describe`, avec la réponse à la requête `before_removal`. `kinds` nomme les types d'objets pour lesquels il est interrogé (comme `objects` d'un événement, vide : tous).

Le contrôle est interrogé une fois par étape, avec les ID de tout ce que l'étape supprime, par type, et le projet d'avant. Une commande, l'éditeur et les outils de la ligne de commande annulent une étape refusée et affichent le message. Un programme externe dispose de 2 secondes, car l'utilisateur attend ; s'il échoue ou dépasse ce délai, il ne refuse rien et son erreur est affichée (`removal_checks_failed` dans la réponse d'une commande). L'annulation, le rétablissement et les fusions n'interrogent pas. L'ajout est rétrocompatible ; `API_VERSION` reste inchangé.

### Éditeurs de propriétés

Un plugin peut aider à remplir une propriété : avec une liste de valeurs au choix, ou avec sa propre boîte de dialogue. En Rust : `reg.property_choices(name, title, &["device.mounting_site"], |ask| …)` répond une liste de `PropertyChoice` (`value`, `title`), et `reg.property_dialog(name, title, keys, form, value)` répond un `PropertyForm` (`title` et `fields`, comme les paramètres d'une commande), puis tire la valeur des champs remplis. `ask` contient le projet, les `objects`, la `key` et la `value` qu'ils ont. Un plugin externe liste ses éditeurs sous `property_editors` de `describe` et répond à `property_choices`, ou avec `"dialog": true` aux requêtes `property_form` et `property_value`. `objects` les nomme comme `set_properties` (`device:-K1`).

Le volet Propriétés, les valeurs de la base de propriétés et les propriétés communes de plusieurs symboles affichent un bouton à côté du champ : une flèche pour une liste, trois points pour une boîte de dialogue. De même les cellules de *Modifier dans un tableau* dont la colonne montre la propriété, sauf sur une page validée ou là où une section de travail les garde. La saisie libre reste possible comme avant. L'éditeur est interrogé une fois, quand l'utilisateur l'ouvre, à côté de la fenêtre ; un programme externe a 30 secondes, et son erreur s'affiche dans la liste ou la boîte de dialogue. Un éditeur n'écrit jamais : la valeur suit le chemin d'une valeur saisie, en une seule étape d'annulation, et est refusée comme elle.

`list_property_editors` (en option `key`) liste les éditeurs : `name`, `title`, `keys` et `dialog`. `get_property_editor` (`editor`, `object`, `key`, en option `fields`) en interroge un et répond `choices`, ou `title` et `fields` de sa boîte de dialogue, ou avec `fields` la `value` ; `set_properties` l'écrit. L'éditeur intégré `used_mounting_sites` propose les lieux de montage que le projet utilise déjà. Les ajouts sont rétrocompatibles ; `API_VERSION` reste inchangé.

### Types de page

Chaque page a un type de page, un élément de bibliothèque (type `page_type`) qui décide du comportement de la page : `list_page_types` liste les types intégrés (un par genre de page : `schematic`, `cover`, `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`, `installation_plan`, `model_view`) et ceux du projet avec `key`, `name`, `base`, `flags` (`analysed`, `autoconnect`, `report`, `graphic`, `planning`, `topology`), `origin` et `document_kind`. `define_page_type` (`key`, `name`, `base`, `flags`, `remove`) ajoute ou modifie un type du projet basé sur un type intégré (un nouveau type commence avec les indicateurs de sa base ; un type portant la clé d'un type intégré prend sa place ; une modification que les pages du type ne pourraient pas prendre est refusée) ; `set_page_type` (`page`, `type`) donne à une page un type basé sur le type intégré de son genre et refuse un type graphique pour une page avec des fonctions. `set_page_template_type` (`name`, `type`) fait de même pour un modèle de page du projet, dont les pages reçoivent alors le type ; `list_page_templates` et `list_pages` donnent le `type`, `list_pages` aussi `analysed` (si la page est analysée). `set_page_tree` accepte `page_type` comme niveau. La liste des réseaux, l'index des appareils, les références croisées et la numérotation ne prennent que les pages d'un type `analysed` ; sur les autres pages de schéma et de vue d'ensemble, seuls les symboles unifilaires et de vue d'ensemble appartiennent à leurs appareils. Les ajouts sont rétrocompatibles ; `API_VERSION` ne change pas.

### Connexions et réseaux dans les requêtes

Les hôtes qui annoncent `analysis_reads` connaissent deux noms de plus dans `reads` : `connections` et `nets`. Les requêtes
`check`, `report` et `report_step` d'une telle entrée portent dans `analysis` les résultats de l'analyse, pour qu'un plugin
n'ait pas à les déduire des pages :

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

`connections` sont les connexions point à point, `nets` les réseaux avec les bornes pontées. Une `page` est l'index de la
page, comme dans les réponses d'un plugin (`list_connections` donne l'ID à la place), et `symbol` sert de leur `item` : une
entrée qui ne lit aucune page peut aussi y renvoyer. `joint` est le code du pont qui relie les extrémités, vide pour un fil.
Un réseau qui n'est pas `named` a un nom généré (`N14`), qui change avec les réseaux qui le précèdent. Les flexibles et les
tuyaux ne sont pas dans `connections` ; `nets` les contient avec `fluid`.

Le résultat est conservé jusqu'à ce que l'une des lignes envoyées change : renommer un appareil ou supprimer un fil
interroge de nouveau le plugin, déplacer un symbole sans changer le câblage non. Une page insérée avant d'autres change les
index et l'interroge de nouveau. `analysis` ne contient que ce que l'entrée nomme et manque sinon. Il manque
aussi quand `reads` contient un autre nom que l'hôte ne connaît pas : l'entrée reçoit alors tout le projet, un `analysis`
manquant ne signifie donc pas qu'il n'y a pas de connexions. Un hôte sans
`analysis_reads` envoie à un tel plugin tout le projet et aucun `analysis`, et refuse un plugin WASM avec ces noms.

### Source et cible des connexions

Les hôtes qui annoncent `connection_source_target` donnent à chaque connexion de
`list_connections` sa source comme `from` et sa cible comme `to`. La première règle qui
décide l'emporte : une permutation des extrémités (`layout.connection_sources`, des paires
`source` et `target` de points de connexion comme `-K1:13`), une présélection sur un point de
connexion d'une fonction placée (`pin_ends` du symbole, index du point vers `Source` ou
`Target` ; deux extrémités avec la même présélection ne décident rien), la source qu'indique
un dessin (jonctions en T orientées, cibles de fils dessinées, câbles d'une page avec un
câble par connexion), puis l'option du projet `wire_settings.source_by` : `Placement` (par
défaut, l'extrémité placée en premier : page, puis de gauche à droite, de haut en bas) ou
`TagOrder` (l'extrémité dont le repère avec ses identifiants de structure vient en premier,
puis le point de connexion ; les extrémités sans repère gardent le placement).
`wire_settings` accepte `source_by` (`placement` ou `tag_order`).
`exchange_connection_ends` (plugin `wiring`, `from`, `to`) permute les extrémités d'une
connexion en une étape ; les terminaisons et les autres données de chaque extrémité sont
enregistrées par point de connexion et changent donc de rôle avec lui.
`set_connection_point_end` (`id`, `pin`, `end` : `source`, `target` ou `none`) définit la
présélection. Les anciens fichiers se chargent sans changement ; les ajouts sont
rétrocompatibles et `API_VERSION` ne change pas.

```json
{"source": "-K2:A1", "target": "-K1:A1"}
```

### Passerelles d'automate

Un plugin peut relier la simulation à un automate hors d'elle : TwinCAT, PLCSIM Advanced, un automate logiciel sur un
autre ordinateur. Il liste des **passerelles d'automate** sous `plc_gateways` de `describe` : `name`, `title`, `run` (le
programme, lancé dans le dossier du plugin comme son `run`) et `params` (ses réglages, comme un AMS Net ID). L'hôte fait
de chacune un backend d'automate à côté du programme intégré (`list_plc_backends` ; un plugin Rust en ajoute un avec
`reg.plc_backend(PlcBackend { … })` et `PlcKind::Link`) et lance son programme une fois par exécution de la simulation,
avec la variable d'environnement `OPENECRAFT_PLC_GATEWAY` égale au nom de la passerelle. Le programme et l'hôte
échangent alors un objet JSON par ligne sur son entrée et sa sortie standard ; les lignes de la sortie qui ne sont pas
un objet JSON sont ignorées, et la fin de ce qu'il écrit sur stderr accompagne l'erreur qui arrête l'exécution.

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

- Valeurs : `BOOL` en `true` / `false`, `INT` en valeur brute (analogique de 0 à 27648), `REAL` en nombre (volts). Les
  noms sont ceux des points ; la passerelle les qualifie comme son automate le demande (`GVL_IO.Start`, comme l'export
  `plc_twincat`). Une sortie que la réponse omet garde sa valeur.
- `program` est le programme d'automate du projet en texte structuré, pour une passerelle qui l'exécute (un automate
  logiciel) ; une passerelle qui relie un automate ayant son propre programme le laisse de côté.
- `mode` : `lockstep` (par défaut) est un cycle de l'automate par `scan` : la passerelle écrit les entrées, fait
  tourner l'automate d'un cycle et lit les sorties (TwinCAT avec TC1701 External Control, PLCSIM Advanced). `free` :
  l'automate tourne sur sa propre horloge, la passerelle écrit les entrées et lit les sorties, et la simulation suit
  l'horloge de l'ordinateur à la vitesse 1. `ready.modes` indique ce que la passerelle sait faire ; l'hôte refuse une
  exécution dans un mode qu'elle ne liste pas.
- `ready.missing` : les noms que l'automate ne connaît pas ; l'exécution démarre sans eux et les liste.
- L'éditeur parle à la passerelle sur un thread à côté de sa fenêtre, si bien qu'un automate qui répond lentement ou
  pas du tout ne la bloque jamais ; la ligne de commande l'attend. `simulate` prend `plc`, `plc_args`, `plc_mode` et
  `all_scenarios` ; le serveur MCP ne lance une passerelle que s'il a été lancé avec `--allow-plc <names>`. La
  vérification du projet joue les scénarios avec le programme intégré. Les passerelles ne sont pas disponibles dans le
  navigateur. L'ajout est rétrocompatible ; `API_VERSION` ne change pas.
