# Ligne de commande, serveur MCP et plugins

Les projets et le serveur d'articles sans fenêtre, pour les scripts et les agents IA.

`openecraft-cli` modifie des projets et gère le serveur d'articles sans fenêtre. Les mêmes
commandes sont proposées aux agents IA par le [Model Context Protocol](https://modelcontextprotocol.io)
(`openecraft-cli mcp`, JSON-RPC sur stdin / stdout) : un agent peut ainsi créer des projets,
placer des symboles, tracer des fils entre des points de raccordement, affecter des articles,
lancer le contrôle, générer des rapports et exporter en PDF / SVG / DXF / DWG.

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

- En ligne de commande, chaque modification est aussitôt réécrite dans `--project`. Dans une
  session MCP, le projet reste ouvert en mémoire : `save_project` l'écrit, `undo` / `redo`
  annulent ou rétablissent des appels d'outils isolés (`help mcp`) ; la ligne de commande
  refuse `undo` / `redo`, car elle rouvre le projet pour chaque commande. Un enregistrement qui donne aux appareils
  leurs identifiants cachés est une étape d'annulation à part : `undo` juste après `save_project` n'annule que ces identifiants. Une archive donnée
  comme `--project` reste inchangée : enregistrez le projet comme fichier de projet
  (`save_project --path <file>.oec`) ou convertissez l'archive (`convert_project`).
- **Lots :** `batch` exécute des commandes des plugins, `add_page` et `set_project_info` (sans fichier
  de logo) l'une après l'autre comme une seule modification, données dans un fichier JSON avec
  `--script` ou comme `--steps '[{"command": "set_page", "args": {"page": "1", "description": "Power"}}, …]'` :
  une seule étape d'annulation, et ce qui suit une modification (les pages de rapport qui suivent le
  projet, les fichiers d'un dossier de projet, dans l'éditeur l'analyse et le dessin) suit une fois,
  après la dernière commande. Si une commande échoue, tout le lot est annulé et l'erreur indique
  l'étape, comptée à partir de 0. `--dry_run` ne modifie rien : les commandes s'exécutent sur une
  copie, et la réponse ajoute `changes`, les modifications de chaque objet telles que
  `compare_projects` les liste (ajouté, supprimé, modifié avec la propriété et ses ancienne et
  nouvelle valeurs), et `ops`, les opérations typées de l'étape d'annulation que le lot
  enregistrerait, telles que le journal des opérations les écrit (`op_count` les compte). Au-delà
  de 1 000 modifications ou opérations, une liste est omise et seuls les nombres restent
  (`changes_limited`, `ops_limited`).
- **Programmes :** `run_code` exécute un court programme JavaScript, donné avec `--code`, qui
  appelle les commandes sous la forme `oec.<command>(args)` et lit leurs réponses, pour des boucles
  et des décisions sur de nombreux objets : toutes ses modifications forment une seule étape
  d'annulation, et si une commande échoue ou est refusée, tout le programme est annulé. Le programme
  n'a accès ni aux fichiers, ni au réseau, ni à l'horloge ; chaque appel est vérifié comme un appel
  isolé (`OPENECRAFT_MCP_TOOLS`, `OPENECRAFT_MCP_ROOT`). La valeur de sa dernière expression est la
  réponse, avec ce qu'il a écrit avec `console.log`. `--dry_run` annule les modifications et répond
  avec elles, comme pour `batch`. `describe_tool` montre la signature TypeScript de chaque commande
  (`tsSignature`).
- **Exécutions sans surveillance :** `run_script` exécute les mêmes étapes sur plusieurs projets
  l'un après l'autre : `--files "a.oec;b.oecproj"` ou `--folder <dossier>` (avec ses
  sous-dossiers) les choisit, `--steps '[{"command": "set_project_info", "args": {"company": "ACME"}}, {"command": "check"}]'`
  ou `--script <fichier>.json` (une liste d'étapes, ou un objet avec `steps`) donne les étapes.
  Une étape peut être toute commande ou tout outil de cette liste, `save_project` et `export`
  compris ; `{project}` dans une valeur est le nom du fichier du projet sans son extension
  (`"path": "out/{project}.pdf"`). Chaque projet est ouvert dans une session à lui, les étapes
  s'y exécutent et il est réécrit ; `--dry_run` n'écrit aucun projet (pas non plus un dossier de
  projet), refuse `save_project` et liste dans le résultat de chaque projet ce que les étapes
  modifieraient (`changes`, comme pour `batch`). La réponse a un résultat par projet (`ok`, les réponses des
  étapes et, en cas d'échec, l'erreur, son `code` et le `step`, compté à partir de 0, `write`
  pour la réécriture du projet, ou aucun si le projet ne s'est pas ouvert) et son journal, que
  `--output <dossier>` écrit aussi en `<fichier de projet>.log`, sous son chemin dans
  `--folder`. Après une étape en échec le projet n'est pas réécrit ; ce qu'une étape précédente
  a écrit elle-même, comme `save_project`, reste. Un dossier laisse de côté les archives, les
  dossiers cachés et les originaux conservés des projets mis à niveau (`.bak`). L'exécution s'arrête au premier projet en échec et liste les autres comme `skipped`,
  sauf avec `--on_error continue`. Si un projet a échoué, la ligne de commande se termine avec
  le code de sortie 1 et écrit la réponse, après une ligne qui compte les échecs, sur stderr.
- **Anciens formats de fichier :** un projet d'un ancien format de fichier s'ouvre et se
  lit comme les autres, converti en mémoire ; rien n'est écrit. Il n'est écrasé qu'avec
  accord : `open_project --upgrade`, ou `save_project --upgrade`, qui garde les
  modifications faites depuis l'ouverture. D'ici là, la réponse de `open_project` le dit
  (`not_written`), et une modification non écrite d'un dossier de projet le dit aussi
  (`warning`). La première écriture conserve l'original sous `<file>.format<N>.bak`
  (`<folder>.format<N>.bak`, une copie du dossier entier sans `.git`, pour un dossier de
  projet ou un projet fractionné) puis écrit le format actuel ; les versions antérieures
  d'OpenECraft, y compris celles de vos collègues, ne peuvent pas ouvrir le projet
  converti. Si l'original ne peut pas être conservé (pas d'accès en écriture au dossier, disque
  plein), rien n'est écrit et l'erreur dit pourquoi : écrivez le projet dans un autre dossier
  avec `save_project --path` ou `convert_project --output` ; l'original reste inchangé.
  `--project` le lit mais
  refuse de l'écrire sans `--upgrade` (`run_script` aussi) : passez cette option ou
  convertissez-le avec `convert_project`, qui conserve l'original de
  la même façon et convertit un dossier de projet sur place. `vault_open --path` demande
  `upgrade` quand le projet local à `path` est d'un ancien format, et le conserve de la
  même façon. `batch_project_properties` ne réécrit pas un tel fichier et indique comment
  le convertir (`upgrade` ; une simulation liste ses modifications).
  Le même accord est nécessaire quand un projet des formats de fichier 8 à 10 a besoin du
  format 2026.12.20 (numéros de connexion, connexions planifiées, placements supplémentaires ou fonctions
  auxiliaires d'un appareil, messages acceptés par les objets de leur constat), qu'OpenECraft 0.1.6 et les versions antérieures ne peuvent
  pas ouvrir. Un projet que cette session a enregistré en premier est écrit sans lui.
  Les formats après 11 portent la date de leur version : les réponses donnent un format
  compté par son numéro et un format daté par sa date (`"from": "2026.12.18"`), et son
  original est conservé sous `<file>.format2026.12.18.bak`.
- **Copier des projets** : `copy_project --folder <dossier> --files "a.oec;b.oecproj"`
  copie plusieurs projets (fichiers de projet, dossiers de projet, projets fractionnés ou
  archives) dans un dossier, chacun enregistré comme son original ; sans `--files` il
  copie le projet ouvert sous le nom de fichier de l'original (un projet sans fichier est
  nommé d'après le projet). `--scope` choisit ce que contient la copie : `full` (par
  défaut), `without_reports`, `header` (données d'en-tête uniquement) ou `interactive`
  (données d'en-tête et pages interactives) ; `--name` renomme la copie d'un projet et
  son fichier (une extension de projet comme `.oec` à la fin est omise). La copie d'un
  dossier de projet garde ses fichiers `models/` et `library/`, une copie complète aussi
  `history/`. La copie d'une archive est datée du jour et garde le PDF de l'original ; son
  commentaire dit qu'elle est une copie (de quelle étendue, de l'archive de quel jour),
  suivi du commentaire de l'original. Rien n'est écrasé. Un lien (un lien symbolique, une
  jonction sous Windows) dans `models/`, `library/` ou `history/` n'est repris que s'il
  mène à un fichier que la copie prend de toute façon dans ces dossiers : un lien vers un
  dossier, hors du dossier de projet ou vers rien est laissé de côté, et la réponse le
  nomme dans `left_out`. Il en va de même pour une archive.
- **Archiver et restaurer** : `archive_project --path <fichier>.oecz` accepte un `--scope` comme une copie (`full`, `without_reports`,
  `header`, `interactive`) ; l'archive d'une partie le dit et est un projet à part entière. `archive_info --path <fichier>.oecz
  --folder <dossier>` liste, sans rien écrire, les fichiers que la restauration y remplacerait, supprimerait,
  ajouterait ou laisserait tels quels. `restore_archive --path <fichier>.oecz --folder <dossier>` la restaure comme dossier de projet dans un dossier
  nouveau ou vide ; sur un projet seulement avec `--replace`, qui déplace d'abord ce projet à côté du dossier sous
  `<dossier>.before-restore-<date>.bak`. Un dossier avec d'autres fichiers, un dépôt git ou un projet ouvert est refusé, et un
  agent IA ne remplace aucun projet. La réponse contient chaque message de l'exécution. Dans l'éditeur : *Gestion de projets › Archive et version › Restaurer une archive…*.
- **Secourir un projet** : `rescue_project` enregistre une copie d'un projet qui ne peut
  pas être enregistré ou ouvert parce qu'il contient des nombres qu'aucun fichier ne peut
  contenir (NaN, infini, trop grand pour le champ). `--path <fichier>` désigne un fichier
  de projet, une archive ou un dossier de projet qui ne peut pas être ouvert ; sans lui,
  le projet ouvert est copié. Sans `--output`, il énumère les nombres avec leur champ et
  leur objet et indique lesquels ont besoin d'une valeur (`needs_value`). Avec
  `--output <nouveau fichier>`, il écrit la copie : les positions dessinées reçoivent la
  valeur par défaut de leur champ, un prix manquant n'est pas défini, et toutes
  les autres valeurs viennent de
  `--values '{"electrical.supply.voltage": 400}'` ; sans elles, il refuse et nomme les
  champs, il n'invente jamais de valeur. Là où `may_be_unknown` le permet, `null` dit que
  personne ne connaît la valeur : la copie garde alors un constat qui la nomme jusqu'à sa
  saisie. Qu'une limite ne s'applique pas (`null` aussi), c'est une personne qui le dit,
  dans l'éditeur. Les modifications du journal d'un dossier de projet sont reprises ;
  celles qui ne conviennent pas sont nommées. La propriété de projet `Replaced values` de la
  copie énumère ce qui a été remplacé ou saisi, par qui et quand. L'original est
  seulement lu. Une copie qui changerait une révision diffusée, une approbation ou une
  signature est laissée à une personne, dans l'éditeur ; une valeur saisie pour les
  contrôles de sécurité est enregistrée comme modifiée par un programme.
- **Noms de fichiers tirés d'un nom de projet** : le nom d'un projet (`new_project`,
  `set_project_info`) peut contenir n'importe quel caractère. Un fichier ou un dossier
  nommé d'après un projet (Enregistrer sous, exports, le coffre, nouveaux dossiers de
  projet et copies) reçoit `_` à la place des caractères que les systèmes de fichiers
  refusent et de `;`, qui sépare les fichiers d'une liste (`\ / : * ? " < > | ;` et
  caractères de contrôle), perd les points et espaces au début et à la fin, et un nom que
  les systèmes de fichiers réservent à un périphérique (`CON`, `NUL`, …) reçoit un `_`
  devant. Un point dans un nom n'est pas une extension : `Ligne 4.2` est enregistré sous
  `Ligne 4.2.oecproj`. Seul `copy_project --name` refuse un tel nom, avec la liste des
  caractères.
- **Auteur et date d'un nouveau projet** : `new_project` prend maintenant aussi
  `--creator` et `--date` ; vides, ceux du modèle restent.
- **Fabricants** : `--parts_database <dossier ou fichier>` nomme un dossier d'articles ou une
  base d'articles JSON dont `import_project` et `import_eplan_symbols` utilisent la
  [liste des fabricants](features/parts.md), par exemple `import_project --path plant.epj
  --parts_database D:\parts`. Sans cette option, ils utilisent la liste du serveur d'articles
  nommé avec `--server`, sinon les noms intégrés ; si ce serveur ne répond pas, ils utilisent
  les noms intégrés et le disent dans `manufacturers_error`. `check_parts` utilise la liste du
  dossier ou du fichier contrôlé, `import` et l'export vers EPLAN celle du serveur.
- **Modèles de projet** : `list_project_templates` liste les modèles fournis et ceux du
  dossier des modèles (`--templates <dossier>`, `OPENECRAFT_TEMPLATES`, sinon
  `OpenECraft/data/templates` dans le dossier de données de l'utilisateur, que l'éditeur
  utilise aussi). `new_project --template "Motor starter direct on line" --values
  '{"POWER_KW": 7.5}'` démarre un projet avec les valeurs de ses paramètres,
  `template_values` montre ce que calculent les formules sans en démarrer un,
  `save_project_template` enregistre le projet ouvert dans le dossier et
  `delete_project_template` y supprime un modèle ; un modèle du dossier portant le nom
  d'un modèle fourni prend sa place. `new_project --edit` ouvre un modèle lui-même,
  `get_template`, `set_template_parameter`, `set_template_formula` et `set_page
  --condition` le modifient ([modèles de projet](features/schematic.md#modèles-de-projet)).
- **Spécification de conception** : `generate_from_specification --specification
  '{"name": "Line 3", "loads": [{"tag": "M1", "description": "Conveyor", "starter":
  "direct_on_line", "power_kw": 2.2}]}'` remplace le projet ouvert par le projet issu de
  la spécification : une page de garde, une page d'alimentation avec le réseau et le
  24 V CC, les pages de puissance et de commande de chaque moteur sous sa propre
  fonction (`=M1`), dessinées par les modèles de démarreurs moteur et dimensionnées
  d'après sa puissance (`direct_on_line`, `star_delta`, `reversing`, jusqu'à 15 kW), et
  les pages d'évaluation ; une seule étape à annuler. Le type `kind` d'une charge est
  `motor` (par défaut), `outlet` ou `lighting` (un circuit 230 V avec son disjoncteur,
  les phases à tour de rôle) ou `valve` (24 V CC, commandée par une sortie d'une carte
  API `=PLC-A2`) ; le disjoncteur moteur de chaque moteur signale à une entrée de
  `=PLC-A1`. `--sheet` prend la spécification en CSV à la place : lignes `name`,
  `description`, `company`, `date`, puis l'en-tête `tag;description;kind;starter;power_kw`
  et une charge par ligne ; `generate_from_specification_file --path line3.xlsx` la lit
  dans un fichier JSON, CSV ou Excel.
- **Réglages de l'utilisateur** : `project.identity` est le nom inscrit comme créateur
  d'un nouveau projet, comme auteur d'une nouvelle révision et des commentaires,
  annotations et approbations, et le nom comparé aux approbateurs, tant qu'aucun nom
  n'est connu du serveur de projets : un nom que le serveur connaît (l'utilisateur du projet partagé ouvert, l'appelant qu'un
  serveur derrière Cloudflare Access nomme, l'utilisateur connecté, un nom d'utilisateur
  saisi pour le serveur) signe d'abord, puis `project.identity`, puis le nom du compte ou
  le créateur du projet. Un modèle ouvert pour être modifié n'est signé par personne.
  `project.undo_steps` est le nombre d'étapes d'annulation gardées (200 sans valeur, de
  1 à 10 000, aussi par projet) : une nouvelle limite s'applique à la modification
  suivante et quand le réglage change, annuler et rétablir ne suppriment aucune étape.
  `project.recent_projects` est le nombre d'entrées non épinglées de la liste des projets
  récents (12 sans valeur, de 0 à 100) ; tant qu'un fichier de réglages ne peut pas être
  lu, la liste n'est pas raccourcie. Les valeurs hors de la plage sont refusées quand
  elles sont définies (aussi par `import_settings`) ; dans un fichier de réglages, elles
  sont ramenées dans la plage, avec une remarque, et un nombre entier écrit `50.0` est
  lu comme `50`. Ce sont des réglages des niveaux ci-dessous : `set_setting_level --level
  user --key identity --value "J. Doe"` en garde un pour chaque projet, et *Paramètres ›
  Général* de l'éditeur écrit le même fichier. `project.identity` et
  `project.recent_projects` sont des réglages de cet ordinateur : `set_setting` les
  refuse pour le projet et `set_project_defaults` les nomme sous `skipped` avec la
  raison. `project.identity` n'est lu que dans le fichier de réglages de l'utilisateur :
  un fichier de l'entreprise ou du poste de travail qui le contient reçoit une remarque,
  et `set_setting_level` l'y refuse. L'éditeur affiche au démarrage les remarques de la
  lecture des fichiers de réglages.
- **Environnement de l'utilisateur** : `project.handle_size` est la taille des poignées
  d'un élément sélectionné dans les vues planes et des points de passage de la vue 3D
  (7 px sans valeur, de 3 à 30), `project.key_point_radius` la distance à laquelle le
  pointeur s'accroche à un point clé de l'accrochage aux objets (10 px, de 2 à 50) et
  `project.key_point_time` la durée pendant laquelle son repère reste après le départ du
  pointeur (0 ms, de 0 à 10 000). `project.selection_color`, `project.highlight_color`
  et `project.new_object_color` (écrits `#rrggbb`) colorent ce qui est sélectionné, ce
  qui est mis en évidence et l'aperçu de ce qui est placé dans l'éditeur de pages,
  l'implantation d'armoire et la vue 3D à la place des couleurs du thème ;
  `project.hide_axis_triad` masque le trièdre des axes de la vue 3D et avec
  `project.junctions_as_dots` les outils des symboles de liaison commencent par le point. Ce sont des
  réglages de cet ordinateur, comme `project.recent_projects` : `set_setting_level
  --level user --key handle_size --value 12` en garde un, et *Paramètres ›
  Environnement 2D et 3D* de l'éditeur écrit le même fichier.
- **Chemins, arborescence des catégories et sauvegarde de l'utilisateur** :
  `project.projects_folder`, `project.templates_folder` et `project.libraries_folder` sont
  les dossiers où commencent les dialogues de l'éditeur : projets (ouvrir, enregistrer
  sous, comparer, sous-projets), modèles (modèles de projet, de page et de structure,
  cartouches) et bibliothèques (articles, macros, symboles, jeux de règles, bibliothèques
  de propriétés). `project.part_categories` est l'arborescence des catégories de
  l'explorateur d'articles : groupes principaux, fabricants, fournisseurs, groupes de
  produits ou sous-groupes, un par ligne ou séparés par `;`, que les arbres d'articles
  montrent en premier, dans cet ordre. `project.auto_backup` conserve un fichier de projet
  sous `<file>.bak` avant que l'enregistrement l'écrase (pas les dossiers de projet ni les
  projets fractionnés). Ce sont des réglages de cet ordinateur : `set_setting_level
  --level user --key auto_backup --value true` en garde un, et *Paramètres › Chemins,
  catégories et sauvegarde* de l'éditeur écrit le même fichier.
- **Import de données 3D de l'utilisateur** : `project.import_tessellation` (`coarse`,
  `normal`, `fine`) fixe la finesse avec laquelle les faces courbes des modèles STEP,
  IGES, Parasolid et SolidCraft sont divisées en triangles ; `project.import_unit` (`mm`,
  `cm`, `m`, `in`) est l'unité des fichiers STEP sans unité de longueur et des fichiers
  STL et OBJ ; `project.import_bodies` (`all`, `largest`) garde tous les corps d'un
  modèle ou seulement le plus grand (les parties qui ne le touchent pas sont laissées de
  côté) ; `project.import_up_axis` (`y`, `z`, `x`) nomme l'axe que le fichier oriente
  vers le haut et tourne le modèle pour que sa hauteur suive Y, comme dans les vues 3D ;
  `y`, la valeur par défaut, le laisse tel quel. Ils s'appliquent aux
  modèles 3D des articles et aux modèles STEP des paquets d'armoire (ZIP) lus ensuite ;
  les macros 3D des archives EDZ gardent leur propre géométrie. Ce sont des réglages de cet
  ordinateur : `set_setting_level --level user --key import_up_axis --value z` en garde
  un, et *Paramètres › Import de données 3D* de l'éditeur écrit le même fichier.
- **Niveaux de réglages** : un réglage provient de la valeur par défaut du programme,
  de la société, du poste de travail, de l'utilisateur et du projet ; le niveau le plus
  précis l'emporte. `list_settings` liste les réglages avec leur valeur et le niveau dont
  elle provient (`--level user`), `get_setting --key warn_moved` montre la valeur à chaque
  niveau, `set_setting --key warn_moved --value true` définit la valeur du projet et
  `reset_setting` la supprime, le niveau supérieur compte alors de nouveau.
  `set_setting_level --level user|workstation|company` écrit un fichier de cet ordinateur :
  `settings/user.json` dans le dossier de données de l'utilisateur,
  `settings/workstation.json` dans son dossier de données local, et pour la société le
  fichier que nomme `OPENECRAFT_COMPANY_SETTINGS` ; l'éditeur et la ligne de commande les
  lisent au démarrage, le projet ne les enregistre jamais. Les réglages sont
  `project.warn_moved` (un avertissement par ligne au lieu de reconnecter les appareils
  déplacés), `project.reopen_last_project`, `project.reopen_last_page` et
  `project.reopen_dialogs`, qui font rouvrir à l'éditeur le projet de la dernière session au
  démarrage, sur la dernière page affichée avec les boîtes de dialogue alors ouvertes
  (seuls les niveaux de cet ordinateur comptent pour eux : aucun projet n'est
  encore ouvert, et `set_setting` les refuse), et les réglages de l'utilisateur
  ci-dessus ; d'autres de la boîte de dialogue des paramètres suivront.
  `project.min_text_height_floor`, `project.min_text_height` et `project.text_clearance` sont
  les limites de la vérification `readability` en mm (de 0 à 20) : la hauteur la plus petite
  des majuscules (1 sans valeur, en dessous une erreur), la hauteur minimale (1,8 sans valeur,
  en dessous un avertissement) et l'espace entre les textes de deux éléments (0) ;
  `check_settings` les montre. `project.pin_label_side` (`Left` ou `Right`),
  `project.pin_label_offset_x` et `project.pin_label_offset_y` (mm, de -50 à 50) déplacent les
  désignations de connexion placées automatiquement ; les propriétés de page du même nom l'emportent.
  `upgrade_text_heights` reprend les tailles des textes d'un projet créé avant qu'elles
  soient des hauteurs des majuscules (`open_project` le dit). `project.active_representation_types` liste les types de représentation
  que le projet utilise, leurs clés séparées par des virgules (`multi_line,single_line` ;
  vide : tous) : un symbole d'un autre type ne peut pas être placé avec `place_function` ou
  `move_placement`, et un contrôle signale ceux déjà dessinés. Dans le navigateur,
  seuls la valeur par défaut du programme et le projet comptent.
- **Espaces de travail** : les espaces de travail enregistrés de l'éditeur vont dans un
  fichier avec *Affichage › Espaces de travail › Exporter les espaces de travail…* et
  reviennent sur un autre ordinateur avec *Importer des espaces de travail…* (un nom déjà
  pris reçoit un numéro). La ligne de commande travaille sur un tel fichier sans projet :
  `list_workspaces --path ws.json` les liste avec leur espace de travail intégré et leur
  description, `workspace_save --path ws.json --name PLC --builtin panel --description
  "PLC work"` enregistre un espace de travail dans la disposition d'un espace intégré
  (aussi par-dessus un du fichier, dont la description reste), `copy_workspace`,
  `delete_workspace`, `import_workspaces --workspaces other.json --conflict refuse|rename` et
  `export_workspaces --output out.json --names "PLC, Review"` les copient, retirent,
  fusionnent et choisissent, et `workspace_open --path ws.json --name PLC` en transmet
  un à l'éditeur de cet ordinateur, qui l'ouvre au prochain démarrage et le garde comme
  espace de travail enregistré. Dans l'éditeur, `workspace_open` et `workspace_save` sont
  aussi des commandes de la ligne de commande de la barre d'état.
- **Numéros d'élément** : chaque élément de bibliothèque livré a un numéro selon le
  schéma de numérotation de son type (corps de métier, zone, catégorie, groupe, points de
  connexion, définition, symbole et variante pour un symbole, `1.10.20.10.2.0.1.A` pour le contact
  NO). `list_numbering_schemes` liste les schémas avec leurs segments,
  `library_items --kind symbol --prefix 1.10` les éléments livrés d'un type avec leurs
  numéros, dans l'ordre des numéros ; un symbole nomme aussi son jeu de symboles (`set`),
  car ses copies dans les autres jeux partagent son numéro. Les deux fonctionnent sans
  projet. `list_macros` donne le numéro de chaque macro d'un fichier de bibliothèque de
  macros (les niveaux de sa catégorie, puis son nom).
  `set_macro_number --macros macros.json --name Motor --number 1.10.20`
  donne à une macro un numéro propre à la place de celui-ci, sauf si une autre macro du
  fichier le porte ; un `--number` vide le retire.
  `move_macro_tree_entry --macros macros.json --entry Motors.Motor --before Motors.Fan`
  déplace une macro ou une catégorie parmi les entrées de sa catégorie dans l'arborescence des macros
  (`--after`, `--reset` : à nouveau par nom) ; l'ordre est gardé dans le fichier, et aucun numéro ne change.
  Les numéros des éléments livrés sont
  dérivés. Un symbole ou une définition de fonction du projet garde un numéro propre :
  `set_item_number --kind symbol --key user:relay --number 1.10.10.10.2.10.1.A` le donne
  (un `--number` vide le retire), `list_item_numbers` les liste. Un numéro qui ne
  correspond pas au schéma de son type, qu'un autre élément du type (ou, pour une
  définition de fonction, un élément livré) possède, ou dont le segment des points de
  connexion diffère des points de connexion de l'élément est refusé, et la vérification
  `item_numbers` signale un tel numéro écrit à la main dans les fichiers. Un projet peut
  avoir son propre schéma pour les numéros de ses symboles ou définitions de fonction, de
  même qu'une de ses normes :
  `set_numbering_scheme --kind symbol --segments '[{"key":"plant","name":"Plant"},{"key":"points"},{"key":"symbol"}]'`
  le définit et nomme les éléments dont le numéro ne correspond plus (`misfits`),
  `--remove` revient au schéma livré.
  `move_symbol_tree_entry --number 1.40 --before 1.10` place un symbole fourni ou un groupe de l'arborescence des
  symboles du centre d'insertion ailleurs dans son groupe (`--after` ; `--reset` trie de nouveau le groupe par numéro) ;
  aucun numéro ne change.
- **Normes** : un projet liste ses normes dans un ordre, et les cadres, les cartouches, les
  formulaires, schémas et définitions de rapport, les macros 3D, les modèles de page, la table de styles de tracé, les tables de
  remplacement globales, les schémas de repérage, les schémas d'importation, les profils d'exportation et les schémas de numérotation sont cherchés par leur clé dans
  la première norme qui les a, jusqu'à General. Les articles, les propriétés, les définitions de
  fonction et sept autres types restent à General seule, car ils appartiennent à l'installation
  et non à une façon de la dessiner (`general_only` de `list_standards`) ; les autres suivront. `set_standards --order "acme, nfpa"` définit la liste (`--kind
  plot_frame` une liste propre à un type, `--order general` General seule pour lui),
  `list_standards` l'affiche avec les éléments épinglés et le nombre d'éléments de chaque
  norme, `copy_library_item --kind plot_frame --key "Client A3" --standard acme` copie un
  élément dans une norme (la clé est son nom, `project` pour la table de styles de tracé, le nom du rapport pour son
  formulaire, `device_list/Compact` pour un schéma de rapport) et
  `remove_library_item` l'en retire, `pin_library_item` garde un élément avec une norme de sa
  liste quoi qu'il y ait devant et `resolve_library_item` indique d'où vient une clé. Les
  commandes qui changent les normes répondent avec `changed` : les cadres, cartouches, formulaires, schémas et définitions
  de rapport, les tables de remplacement des formats et le schéma de repérage choisi qui diffèrent, avec leurs pages, celles qui sont validées (elles changent aussi) et leurs blocs de
  rapport. Une modification qui laisserait une page sans son cadre, son cartouche, son schéma de rapport ou sa
  définition de rapport, un format sans sa table de remplacement ou le marquage sans le schéma de repérage choisi est refusée. Un
  élément qu'une norme masque n'est pas modifié dans le projet : la modification est
  refusée. La vérification `standards` liste les cadres, cartouches, formulaires, schémas
  et définitions de rapport des pages, les tables de remplacement des formats et le schéma de repérage choisi pris dans une norme plus
  bas dans la liste que la première qui a leur type. Les noms de normes sont des noms de
  dossier : lettres, chiffres, `_`, `-` et `.`, en minuscules (`ACME` devient `acme`, aussi
  dans un fichier) ; un élément n'est copié que dans une norme de la liste de son type. Un projet
  sans liste n'a que General ; celui dont les normes contiennent des éléments est écrit au
  format de fichier 9, que les versions plus anciennes refusent.
- Un **dossier de projet** `Name.oecproj` conserve le projet sous forme de fichiers lisibles :
  le fichier `Name.oecproj` (nom, format de fichier, ID du projet, normes), `project.json`
  et les dossiers `pages`, `data`, `documents`, `models` et `library` (un fichier par article, symbole, cartouche, cadre, schéma de rapport, macro, disposition de propriétés, définition de fonction, définition de propriété, table de remplacement globale, modèle de page, calque, formulaire de rapport, jeu de règles, schéma de repérage et définition de rapport, et un pour la table de styles de tracé et un pour le dictionnaire, dans `library/general/<kind>/` ; un article dans le dossier de son préfixe de fabricant, nommé d'après sa référence, `library/general/part/SIE/3RT2015-1BB41.json` ; les éléments d'une autre norme du projet, chacun avec son propre ID, dans `library/<norme>/<kind>/` (le fichier `.oecproj` nomme les normes ; le dossier d'une norme qu'il ne nomme pas est conservé, signalé et non lu, et `apply_library_files` le reprend)). Indiquez un
  fichier `.oecproj` comme `--project` ou `path` : chaque commande qui modifie le projet
  écrit aussitôt les fichiers modifiés, il n'y a donc rien à enregistrer.
  `convert_project --format oecproj` en écrit un, `--format oecz` l'emballe avec ses
  fichiers `library`, `--format oec` l'exporte. Un `new_project` avec un chemin sans
  extension crée un dossier de projet. `save_project --path` avec un nouveau `.oecproj` écrit un projet à part entière avec un nouvel ID de projet. Un dossier copié à la main garde l'ID de son original : tant que l'original se trouve encore là où cet ordinateur l'a ouvert la dernière fois, `open_project` et une commande lancée avec `--project` nomment l'original dans `copy_of` avec une note (`copy_note`) ; `new_project_id` donne au dossier son propre ID de projet, `new_project_id --keep` garde l'ID et met fin à la note. Un dossier déplacé continue comme le même projet, et un dossier dans un arbre de travail git n'est jamais signalé, car une copie ne s'y distingue pas d'un clone ; le dossier que cet ordinateur a ouvert en premier compte comme l'original. Un serveur MCP limité à un dossier (`OPENECRAFT_MCP_ROOT`) ne nomme pas un original situé hors de celui-ci. Un enregistrement écrit un `.gitattributes` et un `.gitignore` dans le dossier s'ils n'existent pas : le `.gitignore` laisse de côté `/journal/`, `/branches/`, `/.cache/`, `/.session/`, `/.save/`, `.lock`, `*.tmp`, `/output/` et `/backup.oecz` (`history/` est versionné), et le pilote de fusion s'applique à `project.json`, `pages/`, `data/` et aux fichiers d'articles, au dictionnaire et aux fichiers d'ordre des types dans `library/` ; le premier enregistrement d'un dossier d'une version antérieure ajoute à son `.gitattributes` les lignes des fichiers d'articles, du dictionnaire et des fichiers d'ordre (`library/*/part/**/*.json merge=openecraft`, `library/*/dictionary/*.json merge=openecraft`, `library/*/*.order.json merge=openecraft`) et garde ses autres lignes. Un `.gitignore` déjà présent dans le dossier reçoit celles de `/journal/`, `/branches/` et `/backup.oecz` qui lui manquent et garde ses autres lignes ; `.cache/` contient son propre `.gitignore`, qui laisse de côté tout ce qu'il contient. Une modification qui ajoute, modifie, renomme ou supprime un élément de bibliothèque ajoute une ligne de révision à `history/<client>/<date>-<copy>-<session>.jsonl` (versionné) : l'ID, la clé et le nouveau hash de l'élément, le hash remplacé (`prev` ; pour une suppression le nouveau hash est `null`), l'heure (UTC), l'auteur (le réglage `project.identity`, sinon le nom de connexion ; `--author` pour un appel), l'interface et la commande. `<copy>` est un nom aléatoire de la copie de travail, gardé dans l'enregistrement de cet ordinateur par projet et dossier avec le numéro de sa dernière ligne ; l'éditeur écrit un segment par session, la ligne de commande et MCP un par copie de travail, jour et branche git (`cli-<branch>`, lu à chaque écriture, de sorte qu'un serveur resté ouvert suit un `git switch`), de sorte que les fusions de `history/` n'ont jamais de conflit. Les fichiers des éléments restent tels quels. Un nouveau dossier de `save_project --path` et de `convert_project` commence sans historique. `library_history` affiche chaque élément de bibliothèque avec son hash, sa date de modification (l'heure de sa dernière révision portant son hash actuel) et son nombre de révisions, ou avec `--kind` et `--key` les révisions d'un élément, dans l'ordre de leur chaîne (les hashs précédents, puis le numéro au sein d'une copie de travail, l'heure seulement entre des révisions non liées de deux copies de travail) ; un élément dont le hash n'est celui d'aucune de ses révisions est signalé comme modifié hors de l'historique (par une version plus ancienne, le pilote de fusion ou à la main) jusqu'à ce que sa prochaine modification le relie à nouveau, et `check` d'un dossier de projet avertit de tels éléments et des lignes de `history/` illisibles ou écrites par une version plus récente, qui sont ignorées. `sync_library --source <dossier>` synchronise les éléments de bibliothèque depuis un autre dossier de projet ou un dossier contenant `library/` : un élément apparié par ID, sinon par type et clé, est repris s'il est plus récent dans la source (le hash du projet est dans la chaîne des révisions de la source) ou nouveau ; un élément que le projet a modifié plus tard (`older_in_source`), supprimé (`removed_in_project`) ou qui a changé des deux côtés (`both_changed`, `no_history` sans révisions : les dates des fichiers) est conservé et listé avec les deux dates, et un élément que la source a supprimé (`removed_in_source`) est conservé. `--take <kind>:<key>,…` les reprend (ou les supprime) malgré leur cas, `--dry_run` ne modifie rien. Un élément épinglé par `pin_library_revision` est listé comme `pinned` et n'est jamais remplacé ni supprimé, et un `--take` de cet élément est refusé. L'enregistrement d'une reprise écrit les révisions de l'élément de la source qui manquent à l'historique du projet, puis une révision de la commande `sync_library` ; un élément apparié par clé garde l'ID du projet. Le point de terminaison MCP de l'éditeur propose aussi `library_history` et `sync_library` pour un dossier de projet. Les importations par nom suivent la même règle dans un dossier de projet : `parts_company_forms` et `import_property_library` laissent de côté un cartouche, un schéma de rapport, une définition de rapport, un cadre, une définition de propriété ou de fonction, un schéma de propriétés ou une table de remplacement dont le contenu est une révision antérieure de l'élément du projet et le listent dans `older` ; les importations de bibliothèques de formulaires et de propriétés de l'éditeur font de même. `apply_library_files` lit chaque fichier de bibliothèque du dossier de projet et applique ceux qu'un autre programme a modifiés, ajoutés ou supprimés depuis que le projet les a lus (un éditeur de texte, une copie, un `git checkout`) en une seule étape d'annulation `library_files` : la réponse liste les éléments dans `applied` (`<kind>:<key>`) et dans `invalid` un message pour chaque fichier qui n'est pas un élément de bibliothèque de son dossier ou que le projet ne peut pas lire, et qui reste tel quel dans le dossier. L'éditeur regarde toutes les 2 secondes et a la commande *Vérifier les fichiers de bibliothèque* ; le point de terminaison MCP de l'éditeur propose aussi `apply_library_files`. Les fichiers d'une modification,
  et d'un enregistrement par-dessus un dossier existant, prennent leur place en une seule étape :
  après un plantage ou une coupure de courant, le dossier est comme avant, ou l'accès suivant
  termine l'étape. Seul un nouveau dossier reçoit ses fichiers l'un après l'autre, le fichier `.oecproj` en dernier.
- **Intégrité et sauvegardes d'un dossier de projet :** chaque écriture note les hachages
  des fichiers dans `journal/folded.json` (hors de git, comme `journal/history.lock`, tenu pendant l'écriture d'une ligne de révision ; un verrou de plus de 30 s a été laissé par un programme arrêté et est repris, ce que la réponse indique dans son `warning`). `open_project` vérifie les fichiers
  qui en diffèrent : un fichier que git a fusionné comme texte avec les deux versions, ou un
  fichier qui n'est pas du JSON valide, est nommé et le projet n'est pas ouvert. De même
  pour un élément qu'une fusion avec une branche d'une version antérieure a laissé à deux
  endroits avec un contenu différent : un schéma de repérage dans `project.json`, un jeu de
  règles dans `data/electrical.json` ou un formulaire de rapport ou une définition de rapport dans `data/forms.json`, à
  côté de son fichier dans `library/general/<kind>/`. Le message nomme les deux fichiers ;
  supprimez la copie de l'enregistrement ou rendez-la identique au fichier, puis faites un
  commit. Un projet n'est pas non plus ouvert ni enregistré quand un de ses fichiers (le
  fichier `.oecproj`, `project.json`, un fichier de `pages`, `data` ou `library`) ou un de
  ces dossiers est un lien (un lien symbolique, une jonction sous Windows) qui mène hors du
  dossier de projet : ce qui s'y trouve entrerait dans les archives, les copies et les
  exports. Le message nomme le lien ; mettez le fichier ou le dossier lui-même à sa place.
  Pour garder un projet sur un autre lecteur, déplacez-y son dossier entier et créez un
  lien vers celui-ci. Un lien vers un fichier du dossier de projet est suivi. Il en va de
  même pour un projet divisé (`.oecp`) et pour la source de `sync_library`. Si des
  fichiers ont changé depuis que cette application a écrit le dossier pour la dernière fois
  (une fusion, un pull), la réponse de `open_project`, de `save_project` qui les a relus et
  d'une commande lancée avec `--project` les liste (`changed_files`) et contient la
  vérification des données de `check_project_data` (`data_check` : ID, références, options,
  sous-projets, sans les autres contrôles ; rien n'est écrit) ; ils sont listés à chaque
  ouverture jusqu'à ce que le dossier soit de nouveau écrit. `--repair` renumérote les ID
  utilisés deux fois. Avant la première modification d'un jour, le dossier reçoit une
  sauvegarde de ses fichiers de projet, `backup.oecz`, remplacée à la première modification
  d'un jour suivant ; la sauvegarde prise quand une autre version (une mise à niveau ou un
  retour en arrière) ou la première version avec sauvegardes modifie le projet est gardée
  sept jours. Un dossier de plus de 1 Go n'a pas de sauvegarde. Elle s'ouvre comme toute
  archive (`open_project`). Les versions publiées (compilées avec un ID de build, `OPENECRAFT_BUILD_ID`) gardent aussi le projet lu dans `.cache/` (un fichier par utilisateur) quand elles ouvrent un dossier pour le modifier et quand elles l'écrivent en entier (`save_project` de la ligne de commande, une conversion sur place), pour que l'ouverture suivante d'un dossier resté inchangé depuis soit plus rapide. L'éditeur le garde à côté de sa fenêtre, si bien que ni l'ouverture ni une modification ne l'attendent : après les modifications écrites dans le dossier au plus une fois par minute et à sa fermeture, toujours le projet tel que les fichiers le contiennent, jamais une modification pas encore écrite ; il lit aussi un dossier à côté de sa fenêtre. La première ouverture après un git checkout ou pull, ou après des modifications que l'éditeur n'a pas gardées, ne lit que les fichiers modifiés depuis (tous les fichiers sauf les pages quand l'un des autres fichiers a changé) et les garde de nouveau. L'ouverture d'un format plus ancien et un outil qui ne fait que lire un dossier (la gestion de projets, `show_file`, `find_device`, un projet lu dans un dossier pour une comparaison, un modèle de projet ou un sous-projet, une conversion en un autre fichier) n'en gardent pas ; un export s'exécute sur le projet ouvert, dont l'ouverture en garde un. Les fichiers de cache d'autres utilisateurs non écrits depuis 30 jours sont supprimés. Ce dossier peut être supprimé à tout moment et n'entre jamais dans une archive ni une sauvegarde.
- **Réparer un dossier de projet :** `repair_project --path plant` montre comment réparer un
  dossier qui ne s'ouvre pas : chaque fichier endommagé, manquant ou contenant les deux côtés
  d'un conflit de fusion de git est pris dans `backup.oecz`, et les modifications que
  `history/` contient d'après la sauvegarde sont refaites (`source` : `backup`, `history` ou
  `lost`). `as_saved` indique si le fichier réparé est le dernier qu'OpenECraft a écrit
  (`false` : des modifications ultérieures manquent ; `null` : inconnu), `half_merged` que le fichier
  contenait les deux côtés d'une fusion, dont le fichier réparé n'a que celui de ce dossier
  (la copie a les deux), et `notes` nomme ce
  qui n'a pas pu être récupéré. `--apply` copie les fichiers endommagés à côté du dossier
  (`<folder>.damaged-<date>.bak`) et écrit les fichiers réparés ; tous les autres fichiers
  restent tels quels, même plus récents que la sauvegarde. Seul le dessin d'une page perdue
  rejoint les copies, et l'index ne nomme plus cette page. Sans sauvegarde, avec une
  sauvegarde endommagée ou celle d'un autre projet, la commande refuse.
- **Historique d'un dossier de projet :** `project_history` liste les opérations
  conservées dans `history/` dans l'ordre où elles ont été faites, chaque modification
  avec son heure (UTC), son client, sa session, son interface, son auteur, sa commande et
  ses opérations (une petite opération entière, un objet créé, supprimé ou remplacé par
  son type et les ID qu'elle touche). L'auteur est le réglage `project.identity` de
  l'éditeur, sinon le nom de connexion, ou `--author` d'une exécution ; les modifications
  antérieures à la version qui le conserve n'en ont pas. `--object <id>`, `--client`,
  `--session`, `--author`, `--front_end`, `--command`, `--since` et `--until` (UTC, `2026-12-03` ou
  `2026-12-03T14:05`, la fin incluse) le filtrent ; `--limit` donne les modifications
  correspondantes les plus récentes (200, `0` pour toutes), `matched` combien
  correspondaient. `broken` nomme les segments manquants, modifiés après qu'un autre les
  a suivis ou illisibles, et `check` les signale. Le point d'accès MCP de l'éditeur le
  propose aussi. Une archive (`archive_project`) contient `history/` ; `--no_history`
  l'omet, par exemple pour un client. Les liens laissés de côté sont nommés dans `left_out`, comme pour une copie. `clean_history --before 2026-12-03` liste les
  opérations des jours précédant celui-ci, et `--dry_run false` les supprime : elles ne
  peuvent plus être interrogées ni annulées, `check` accepte toujours l'historique, et
  `project_history` nomme le jour dans `cleaned_before`. Les révisions des éléments de
  bibliothèque restent. Un historique que `check` signale n'est pas nettoyé.
- **Objets supprimés d'un dossier de projet :** `list_deletions` liste les objets qu'une
  révision ou un point de contrôle (`--revision B1`, sinon la dernière révision diffusée) ou une
  copie antérieure du projet (`--other @file`) possède et que le projet n'a plus : chacun avec
  son ID, son nom et sa page, et avec l'heure (UTC), l'auteur, le client, la session,
  l'interface et la commande de sa suppression d'après `history/`. `incomplete` vaut `true` quand une partie de
  l'historique est endommagée ou illisible : une suppression ultérieure peut alors manquer, et celles qui sont nommées sont incertaines. L'heure, l'auteur et les autres indications sont `null`
  quand l'historique ne les nomme pas : la ligne a été nettoyée, l'objet a disparu sans
  suppression propre, par exemple quand une option de modèle est désactivée, ou une étape
  ultérieure a remplacé le projet ou tous les objets du type. Elles sont aussi `null` pour un
  bornier, un connecteur ou une carte API retiré alors que son appareil reste. Une page
  supprimée vaut pour tout ce qu'elle portait : ses éléments ne sont pas listés. `pages_only`
  vaut `true` pour une révision qui ne garde que ses pages (un brouillon, une révision en
  revue ou diffusée par une ancienne version) : les appareils, câbles, faisceaux et
  enveloppes supprimés ne sont alors pas listés. Les articles, les
  potentiels et les classes de liaison n'ont pas d'ID et sont omis. Le point d'accès MCP de
  l'éditeur le propose aussi.
- **Maintenance du projet :** `compress_project` liste ce que le projet n'utilise plus :
  articles que rien ne nomme, identifiants de structure et codes de page que rien
  n'utilise, entrées du dictionnaire de textes disparus, dispositions des propriétés que
  rien n'utilise et valeurs de propriétés qu'aucune définition n'explique (y compris celles d'une version plus récente et de propriétés supprimées) ; `--dry_run
  false` les supprime en une seule étape d'annulation, et `--parts`, `--structure`,
  `--translations`, `--schemes` et `--unknown false` laissent une catégorie de côté. `--planning true` prend aussi les
  données de planification achevées : les appareils planifiés affinés en un appareil qui a leurs valeurs, et les conteneurs et
  segments qui ne contiennent rien d'autre ; les appareils restent, la puissance et la tension planifiées disparaissent aussi.
  `--within =A1+CAB1` (ou `=A*`) limite la commande à ce qui se trouve dans cette structure : identifiants, données de
  planification et valeurs de propriétés des pages, symboles, appareils et câbles. Les articles, traductions, dispositions des
  propriétés et codes de page n'ont pas de place dans la structure et restent alors. Ce que
  montrent les pages d'une révision reste et est listé (`kept_for_revisions`).
  `remove_resolved_state` supprime les messages de contrôle acceptés auxquels plus aucun
  résultat des contrôles intégrés ne correspond (ceux des contrôles désactivés ou des
  plugins restent).
  `remove_unused_library_items` liste les éléments de bibliothèque du projet auxquels rien n'y
  fait référence : symboles, cartouches, cadres, schémas de rapport, définitions de fonctions
  et de propriétés, tables de remplacement, calques, jeux de règles, types de page,
  définitions de segment et schémas de repérage, de contrôle et de révision ; `--dry_run
  false` les supprime en une seule étape d'annulation, et `--kinds layer,symbol` se limite à
  ces types. Tout texte du projet qui mentionne un élément le conserve, de même qu'une
  révision (`kept_for_revisions`). Les éléments utilisés à la main, comme les modèles de page,
  les macros 3D et les scripts, restent et sont nommés (`not_judged`).
  `collect_referenced_files` liste les fichiers que des liens de textes, de propriétés
  et d'articles nomment par un chemin, avec leur taille ; `--dry_run false` reprend ceux du dossier de projet dans le
  projet, afin que les archives, sauvegardes et copies les contiennent, et change les liens en `document:<name>` en une
  seule étape d'annulation. Un fichier hors du dossier de projet, sur un autre ordinateur ou de plus de 20 Mo n'est
  repris que si `--files "<path>;<path>"` le nomme. Les originaux restent. `list_referenced_files` liste ce que contient
  le projet, `export_collected_file --name manual.pdf --path out.pdf` réécrit un fichier sur le disque, et
  `remove_collected_file` supprime un fichier qu'aucun lien ne nomme plus.
  `reorganize_project` garde une copie du dossier de projet à côté
  (`<folder>.reorganized-<date>.bak`), réécrit chaque fichier dans l'organisation et le
  format actuels, supprime les fichiers des pages et enregistrements que le projet n'a plus
  et exécute la vérification des données de `check_project_data`. Elle refuse un dossier dont le journal des opérations
  contient encore des modifications : ouvrez d'abord le projet et enregistrez-le. Dans l'éditeur : Données
  de projet › Maintenance du projet.
- Un **projet fractionné** conserve le projet sous forme de nombreux petits fichiers pour la
  gestion de versions (git) : l'index `<name>.oecp` avec, à côté de lui, un dossier `pages`
  (un fichier par page, et un second, `<id>.graphics.json`, pour les lignes, formes, cotes
  et images et le document d'une page de document, dès que la page en a), `data` (un fichier pour 16 appareils au plus, un par article … et par domaine
  des données communes au projet ; les fichiers d'un même type, sauf les articles, sont répartis sur 16
  dossiers, afin qu'aucun ne devienne trop grand ; les câbles et les faisceaux dans des fichiers par plages de 16 ID,
  `data/cables/0.16-31.json`, qui contiennent peu de câbles tant que chaque type prend ses ID d'un seul compteur, et celui de plus de 64 Ko dans un fichier à lui ; un article dans le dossier de son préfixe de fabricant, nommé d'après sa référence, `data/parts/SIE/3RT2015-1BB41.json` : le fichier contient la référence exacte, le nom est en ASCII : tout caractère autre que les lettres, les chiffres et quelques signes est écrit, octet par octet, `%` suivi de deux chiffres hexadécimaux, et une référence avec des minuscules reçoit un court hachage dans son nom, de sorte que deux références qui ne diffèrent que par la casse ont deux fichiers) et `files` (les documents et images
  intégrés comme fichiers ordinaires). Il contient le même projet que le fichier
  `.oec` : `convert_project --path plant.oec --format oecp` écrit
  `plant/plant.oecp` (un projet ou un fichier qui s'y trouve déjà n'est écrasé que si `--output` le nomme), `--format oec` ou `--format oecz` reconvertissent, et `--project
  plant/plant.oecp` y travaille comme sur un fichier de projet – une modification ne réécrit
  que les fichiers qu'elle concerne. Chaque fichier est du JSON avec une propriété par
  ligne (un point reste sur une ligne) et ne dépend que du contenu du projet, de sorte qu'enregistrer un projet inchangé ne modifie rien. Le premier
  enregistrement ou la première validation après l'ouverture d'un dossier de projet ou
  d'un projet fractionné d'une version antérieure réécrit chaque fichier sous cette
  forme, et les versions antérieures ne peuvent plus ouvrir le résultat : mettez à jour
  toutes les copies en une fois, par exemple dans un seul commit sur la branche
  principale. Un
  projet fractionné a besoin d'un dossier à lui ; les autres fichiers qui s'y trouvent (un
  README, `.gitattributes`) ne sont pas touchés. Un dossier qui n'a pas d'index mais
  contient déjà des fichiers JSON dans `pages`, `data` ou `files` est refusé : ils
  appartiennent à quelqu'un d'autre et seraient remplacés ou supprimés.
- L'enregistrement d'un grand projet fractionné coûte ce qui a changé, non ce que le projet
  contient : seules les pages et les données qui diffèrent du dernier enregistrement sont
  écrites (un projet de 500 pages et 20 000 appareils enregistre une page modifiée en bien
  moins d'une seconde). Un enregistrement est une seule étape : les fichiers modifiés sont
  écrits à côté des anciens, un journal (`.oecp-save`) les nomme, et alors seulement ils
  prennent leur place ; après un plantage, le projet est tel qu'il était avant
  l'enregistrement, ou le prochain accès le termine.
- **Git** a besoin de deux choses pour un projet fractionné. Le `.gitattributes` que
  l'enregistrement écrit dans le dossier (s'il n'y en a pas déjà un) empêche git de
  convertir les fins de ligne, ce qui modifierait chaque fichier et endommagerait les
  fichiers intégrés ; un `.gitignore` écrit avec lui laisse de côté le journal et les
  fichiers temporaires d'un enregistrement en cours. Et le pilote de fusion fusionne
  les fichiers JSON enregistrement par enregistrement, de sorte que des modifications de
  symboles différents d'une page, de champs différents d'un même symbole ou de câbles différents d'un même fichier n'entrent pas
  en conflit ; configurez-le une fois par clone :

  ```bash
  git config merge.openecraft.name "OpenECraft split project"
  git config merge.openecraft.driver "openecraft-cli merge_project_file --base %O --ours %A --theirs %B --name %P"
  ```

  `openecraft-cli setup_git` (dans le dossier de projet, ou `--path <folder>`) règle les deux, ainsi que `core.longpaths`, pour vous.
  Il enregistre aussi un hook git, `post-merge`, qui liste après chaque fusion ce que les deux côtés ont touché
  (`check_merged`, voir plus bas). Un hook `post-merge` déjà présent est conservé, et si `core.hooksPath` désigne un
  dossier hors de `.git`, rien n'y est écrit : `hook` dans la réponse donne alors la ligne à ajouter à ce hook.

  **Pull requests sur GitHub :** `openecraft-cli setup_git --workflow` dans le dossier de projet écrit aussi
  `.github/workflows/openecraft.yml` dans le dépôt ; validez ce fichier. À chaque pull request, le workflow
  vérifie les fichiers fusionnés (`check_files` : un fichier endommagé ou à moitié fusionné le fait échouer) et
  le projet (`check --fail_on error`), et dessine les pages dont l'aspect diffère. Le résumé de l'exécution et un
  commentaire de la pull request listent ces pages et renvoient à leurs images, une page pour le navigateur
  conservée avec l'exécution aussi longtemps que ses artefacts. Le commentaire nomme le commit qu'il montre :
  une exécution qui échoue avant le dessin des pages (un fichier endommagé) laisse le commentaire de la
  précédente. Une pull request d'un fork ou de Dependabot,
  dont le jeton ne fait que lire, reçoit le résumé sans le commentaire. GitHub ne lance aucune exécution tant que
  la pull request est en conflit avec sa base. Le workflow télécharge la version d'OpenECraft qui l'a écrit
  (`VERSION` dans le fichier ; augmentez-la quand vous modifiez le projet avec une plus récente, et indiquez-en
  une qui existe si un programme compilé depuis les sources a écrit le fichier). Il vérifie un seul projet
  (`PROJECT`) : pour un second dans le dépôt, copiez le fichier sous un autre nom de fichier et un autre `name`. Un
  workflow déjà présent n'est jamais remplacé.
  Les pages viennent de `openecraft-cli --project P.oecproj changed_pages --since origin/main`, qui compare chaque
  page telle qu'elle est dessinée, de sorte qu'un appareil ou un cartouche modifié compte aussi, de
  même que le fichier incorporé dans une page de document. Une page impossible à dessiner est listée avec la raison
  à la place de son image ;
  `--output <folder>` écrit `pages.html` avec les images et `changes.md` avec la liste.

  Lorsque les deux côtés ont modifié la même valeur, le fichier garde la valeur de la
  branche courante, la commande nomme les endroits et git marque le fichier comme étant en
  conflit : ouvrez le projet, réglez ce qui est juste et faites `git add` sur le fichier.
  Les premières lignes dessinées sur une même page dans deux branches sont un tel conflit :
  chacune ajoute le `<id>.graphics.json` de la page.
  Sans le pilote, git fusionne les fichiers comme du texte, ligne par ligne : des
  modifications sur des lignes distinctes fusionnent sans avertissement, même quand
  ensemble elles sont fausses (deux objets avec le même identifiant), et des
  modifications sur la même ligne ou des lignes voisines laissent les deux versions
  dans le fichier ; un tel fichier est nommé à l'ouverture du projet : prenez une version
  (`git checkout --ours` ou `--theirs`) et configurez le pilote.
  Deux copies de travail d'un dossier de projet ou d'un projet fractionné qui ont pris le
  même numéro de client avant que l'une d'elles ne pousse entrent en collision : le pilote
  échoue sur leur fichier de client (`data/clients/<n>.json`), nomme les deux ordinateurs
  et `resolve_client_clash`, qu'une copie de l'une des deux branches exécute ; un fichier de client que git a fusionné comme texte (sans le
  pilote) est signalé avec le même conseil à l'ouverture du projet. Exécutez-le avant la
  fusion, après `git fetch` (`git merge --abort` d'abord si elle a commencé ; il refuse
  pendant une fusion, un rebase, un cherry-pick, une fusion squash ou un revert en cours
  ou tant que des fichiers ne sont pas fusionnés) :
  `openecraft-cli --project P.oecproj resolve_client_clash --theirs origin/main`
  (par défaut : la branche amont) donne à cette copie un nouveau numéro de client et
  renumérote ses objets et propriétés personnalisées non poussés, avec toutes les
  références à eux, y compris les identifiants de pages des exports de connecteurs et les
  objets des messages de vérification acceptés ; les textes et les valeurs de propriétés
  restent tels quels, et le résultat liste les identifiants modifiés. Validez les fichiers
  modifiés et fusionnez à nouveau par une fusion, pas un rebase (`git pull --no-rebase`) :
  un rebase rejoue les commits d'avant la renumérotation. Poussé signifie ce que contient
  la base de fusion avec la révision donnée : les objets poussés seulement sur une autre
  branche sont renumérotés aussi ; résolvez donc contre la branche que la copie partage,
  avant que d'autres ne s'appuient dessus. Un sous-projet sorti avec des identifiants à
  renuméroter doit d'abord être réinséré. Le numéro abandonné est noté sur l'ordinateur :
  un éditeur ou une session MCP encore ouverts sur le dossier de projet cessent
  d'enregistrer à leur prochain enregistrement, et les modifications faites après la
  résolution sont perdues : fermez-les avant de résoudre ou rouvrez-y le projet. Les
  projets fractionnés partagent une même clé dans ce registre, leurs sessions ouvertes ne
  sont donc pas arrêtées : fermez-les avant. Limites : tous les programmes de l'ordinateur
  doivent être de cette version (un programme plus ancien écrit le registre sans les
  numéros abandonnés) ; la commande doit s'exécuter avec le registre avec lequel la copie
  a été modifiée (pas depuis WSL ou un autre compte pour un éditeur sous Windows), sinon
  elle nomme les deux ordinateurs au lieu de résoudre ; les autres clones du projet sur
  cet ordinateur prennent leur propre numéro à leur prochaine ouverture (un numéro par
  session ouverte viendra dans une demande de fusion ultérieure de 3.28).
- **Contrôle avant une fusion** : `openecraft-cli merge_check --path plant --theirs origin/main` (aussi par MCP ; par
  défaut : la branche amont) liste ce que les fichiers du dossier, ou la révision de `--ours`, et l'autre révision ont
  tous deux touché depuis leur base de fusion : propriétés et objets modifiés des deux côtés, objets supprimés d'un côté
  et modifiés de l'autre, collisions de numéros de client et formats de fichier différents, ainsi que les repères,
  numéros de fil et numéros de page que la fusion met sur des objets différents, ce que le pilote de fusion ne voit pas.
  Chaque résultat a son fichier, son emplacement, le nom de l'objet et un texte ; `conflict` dit que le pilote de fusion
  y échoue. Un repère compte comme donné automatiquement quand l'historique du dossier de projet (`history/`) le dit
  depuis la base de fusion, sinon comme saisi. La commande ne fait que lire : le dossier, l'index de git et les branches
  restent tels quels. Pendant une fusion en cours dans le dossier, ou après un enregistrement interrompu du projet, elle a
  besoin de `--ours`. Un fichier illisible d'un côté est listé comme `refused`, et aucun numéro n'est alors comparé
  (`numbers_compared`).
- **Contrôle après une fusion** : `openecraft-cli check_merged` (`--path` : un dossier de projet ou un dossier qui en
  contient plusieurs ; aussi par MCP) liste la même chose sous forme de texte pour la fusion qui est le dernier commit,
  entre ses parents, ou pour une fusion squash pas encore validée ; il n'affiche rien si le dernier commit n'est pas
  une fusion. Le hook de `setup_git` l'exécute, aussi après une avance rapide (`git pull`) vers une fusion faite
  ailleurs, et l'éditeur l'exécute quand il ouvre un dossier de projet ou un projet fractionné et montre la liste comme
  message dans la barre d'état jusqu'au prochain commit (il lui faut `openecraft-cli` à côté de lui, comme le placent les
  installateurs). git n'exécute aucun hook pour le commit qui termine une fusion avec conflits, ni après un rebase :
  lancez vous-même la commande après la première, ou ouvrez le projet. Pour l'éditeur, git ne télécharge rien : dans un
  clone partiel, il indique que le projet n'a pas pu être contrôlé quand des objets manquent, et la commande les
  télécharge.
  Quand les deux côtés d'un commit de fusion ont donné automatiquement un repère ou un numéro de fil, la dernière ligne
  nomme `merge_renumber` (plus bas).
- **Redonner les valeurs automatiques après une fusion** : `openecraft-cli merge_renumber --project plant/plant.oecproj`
  (aussi par MCP) trouve les repères et numéros de fil que les deux côtés de la dernière fusion git ont donnés à des
  objets différents, et donne à ceux du côté entrant qui ont été donnés automatiquement la prochaine valeur libre : `-K5`
  des deux branches devient `-K5` et `-K6`. `--dry_run true` liste d'abord les nouvelles valeurs ; la modification est
  une seule étape d'annulation. `changed` contient les nouvelles valeurs, `left` ce qui reste, avec la raison
  (`reason`) : valeurs saisies du côté entrant, numéros de page (rien n'indique si l'un d'eux a été donné
  automatiquement) et ce qui est validé ou protégé. `--merge` nomme un autre commit de fusion que le dernier de la
  branche qui a modifié le projet. Ce qui nomme un tel objet par son texte le suit là où le côté entrant l'a écrit : les
  symboles d'un câble, la source et la cible d'un câble, le propriétaire et l'entraînement d'un appareil. Après des
  fusions dans les deux sens, `note` indique que les côtés ont plusieurs bases de fusion et laquelle a servi. À exécuter avant d'enregistrer d'autres modifications du projet fusionné : deux appareils d'un même repère
  sont lus comme un seul, et après un enregistrement plus rien ne les distingue. Un serveur MCP qui a le projet ouvert
  le rouvre d'abord après la fusion.
- **État du dépôt** : `openecraft-cli git_status --path plant` (aussi par MCP) montre la branche, de combien de commits elle
  est en avance (`ahead`) et en retard (`behind`) sur sa branche amont (selon le dernier `git fetch`), ce qui est en cours
  (`under_way` : `merge`, `squash_merge`, `rebase`, `cherry_pick` ou `revert`) et les modifications non validées
  (`changes`) : pages, appareils et autres objets nommés, avec leurs propriétés modifiées, comme `compare_projects` les
  liste. Au-delà de 1 000 modifications, seuls leurs nombres sont donnés (`changes_limited`). `other_data` nomme les
  données du projet qui diffèrent et n'ont pas de telle liste, par leurs noms dans les fichiers (`review`, `revisions`,
  `clients`, `check_settings`, ...). `files` liste ce que rien d'autre ne nomme : les autres fichiers du dossier, les
  fichiers que git n'a pas fusionnés et, si le projet est illisible ou ne diffère que par la forme de ses fichiers,
  chaque fichier modifié. `notes` dit quand il manque quelque chose à la comparaison : des modifications en attente dans
  le journal des transactions, un projet qui n'est encore dans aucun commit, ou un projet renommé ou déplacé depuis le
  dernier commit. La commande ne fait que lire. Par
  MCP, elle est refusée pour un dépôt dont les propres réglages nomment des filtres (`filter.<name>.clean`), que git
  exécuterait.
- **Outils de fichiers** pour les fichiers modifiés à la main ou par un agent, en ligne de
  commande et par MCP : `fmt` écrit chaque fichier d'un dossier de projet ou d'un projet
  fractionné (`--path` : l'index, `pages/`, `data/` et `library/`), ou les fichiers de
  `--files` (séparés par `;`), sous la forme que leur donne l'éditeur sans changer leur
  contenu : une propriété par ligne et, dans les fichiers que le pilote de fusion lit selon
  leur type (pages, appareils, câbles, ...), les clés dans l'ordre de l'écriture et les
  valeurs par défaut omises ; les autres fichiers gardent l'ordre de leurs clés. Le
  relancer ne change rien ; `--check` n'écrit rien, liste les fichiers qui ne sont pas sous
  cette forme et échoue s'il y en a. Un fichier d'un type qui ne se lit pas comme ce type
  (par exemple une valeur d'une autre sorte) est listé (`not_typed`) et
  laissé tel quel, et `--check` échoue sur lui. `fmt` ne prend que les fichiers d'un
  projet de cette version : ouvrez d'abord un projet d'une version plus ancienne avec
  l'éditeur ou la ligne de commande et enregistrez-le une fois. `show_file` affiche un
  fichier d'un projet avec le nom après chaque ID d'objet (repère d'appareil et de câble,
  nom de page, numéro de fil, identifiant de structure), `find_device` le fichier, la
  ligne et l'enregistrement d'un appareil par son repère complet (`=PLANT+CAB1-K1`) ou de
  tous les appareils d'un nom (`-K1`). `check_files` vérifie les fichiers d'un projet
  (`--path`) et nomme chaque problème avec son fichier et sa ligne
  (`fichier:ligne: message (type)`) : fichiers qui ne sont pas du JSON valide, contiennent les deux côtés d'un
  conflit de fusion, commencent par une marque d'ordre des octets ou n'ont pas la forme
  que le lecteur accepte (un ordre qui n'est pas une liste de textes, par exemple), clé
  écrite deux fois dans un objet, enregistrement d'un projet fractionné interrompu, et
  projet qui ne s'ouvre pas à partir d'eux, nommé à son index (`parse`), ID qui ne sont pas un nombre entier formé
  d'un client et d'un compteur (aussi les ID écrits comme texte de chiffres), pages sans ID et clés
  d'un fichier de groupe qui ne nomment pas leur enregistrement (`malformed_id`), ID utilisés plusieurs fois et clé d'enregistrement écrite deux fois dans
  un fichier de table ou de groupe (`duplicate_id`), références à des sections, enveloppes, éléments d'implantation, niveaux du bâtiment,
  lignes des identifiants de structure, pages et enregistrements que les fichiers n'ont
  pas (`missing_object`), ID d'un numéro de client sans son fichier dans `data/clients/`
  (`client_without_file`), enregistrements dans un autre fichier que celui que nomme
  leur clé ou leur ID (`wrong_file`) et valeurs que le schéma de leur type de fichier
  n'autorise pas, avec leur place dans le fichier en pointeur JSON (`schema`, les schémas
  de `file_schemas` avec les définitions de propriétés propres au projet ; ce qu'ils ont appris des
  projets d'exemple ne compte que pour un projet qui ne s'ouvre pas, car le lecteur accepte
  davantage de formes). Il échoue s'il y en a, avec les problèmes en JSON
  sur la dernière ligne (`file`, `line`, `problem`, `message`), et, comme `fmt`, ne
  prend que les fichiers d'un projet de cette version ; un manifeste ou un index qui
  n'est pas du JSON valide est nommé avant que sa version soit lue. Les articles et
  symboles de la bibliothèque d'un dossier de projet sont seulement analysés. Tant qu'un fichier n'est pas du JSON valide, les ID utilisés plusieurs fois dans des
  fichiers différents ne sont pas vérifiés,
  pas plus que tant qu'un problème nommé empêche d'ouvrir le projet ; tant que le
  manifeste ou l'index n'est pas du JSON valide, ou pour un projet d'une version plus
  ancienne, seuls les fichiers qui ne sont pas du JSON valide sont nommés : relancez-le après les avoir corrigés. Les ID sont vérifiés là où
  sont les objets propres du projet : ni dans les propriétés, ni dans les enregistrements
  que les importations gardent sous la forme de leur source (`data/import_sources/`,
  `source_data`), ni là où un type d'objet a des textes comme ID (vérifications, règles).
  Un problème n'a pas de colonne : dans un fichier écrit sur une ligne, tous les problèmes
  sont à la ligne 1, et le même problème deux fois sur une ligne est nommé une fois. Le hook pre-commit de git appelle
  `fold_journal` (ci-dessous). `file_schemas` écrit
  un schéma JSON (brouillon 2020-12) pour chaque type de fichier dans un dossier (`--path`),
  `<kind>.schema.json` : le cadre du fichier (la clé unique d'un fichier de table, les clés
  d'ID d'un fichier de groupe, l'enveloppe d'un élément de bibliothèque) autour de
  l'enregistrement, appris du projet de démonstration et de chaque projet d'exemple ; un
  éditeur vérifie et complète un fichier avec lui. L'ensemble de compétences pour agents
  les contient dans `skill/schemas/`. Les valeurs des lignes de propriétés sont décrites
  par les définitions de propriétés intégrées : chacune par son ID avec sa clé, son type,
  ses choix et son unité. `--project` au lieu de `--path` écrit les schémas d'un projet,
  avec aussi ses propres définitions de propriétés, dans son `.cache/schemas/`, et un
  `.vscode/settings.json` qui donne son schéma à chaque fichier si le dossier n'en a pas.
  `skill` écrit l'ensemble de compétences pour agents depuis le programme dans un dossier
  (`--path`), pour un agent sans le dépôt : les étapes pour modifier à la main les fichiers
  d'un projet (`SKILL.md`), un fichier de contexte avec un exemple et le schéma de chaque
  type de fichier, et les scripts qui valident un projet. Relancez-le après une mise à jour
  du programme : les fichiers de la compétence qui diffèrent sont remplacés, vos
  modifications comprises, et nommés dans `replaced` ; les autres fichiers restent, ceux des
  dossiers de la compétence sont nommés dans `other`. Un dossier qui contient d'autres
  fichiers portant les noms de la compétence est refusé. `program` dans la réponse est le
  programme que les scripts attendent dans `OPENECRAFT_CLI` quand `openecraft-cli` n'est pas
  dans le chemin, comme avec un bundle MCP.

  ```bash
  openecraft-cli fmt --path plant --check
  openecraft-cli show_file --path plant/pages/12.json
  openecraft-cli find_device --path plant --tag -K1
  openecraft-cli check_files --path plant
  openecraft-cli file_schemas --path schemas
  openecraft-cli file_schemas --project plant
  openecraft-cli skill --path .claude/skills/openecraft-project-files
  ```

- **Une exécution à côté de l'éditeur.** Quand l'éditeur a ouvert un dossier de projet,
  il en est l'hôte : une exécution de la ligne de commande ou du serveur MCP qui ouvre le
  dossier le rejoint au lieu d'écrire les fichiers. L'éditeur écrit d'abord ce que
  contient son journal des transactions dans les fichiers, puis l'exécution les lit ;
  chaque étape de l'exécution va à l'éditeur, qui l'affiche aussitôt, la met dans son
  historique d'annulation et l'écrit dans son journal, de sorte que le dossier a un seul
  journal. Quand l'éditeur refuse une étape (il a modifié la même valeur entre-temps), la
  commande échoue et l'exécution relit le projet depuis l'éditeur. Quand l'éditeur ne
  répond pas, l'exécution lit les fichiers tels qu'ils sont et n'écrit rien.
  Quand l'éditeur se ferme, l'exécution écrit ensuite seule les fichiers ; quand il rouvre
  le dossier, l'exécution le rejoint. Quand l'éditeur s'est arrêté avant d'écrire son
  journal dans les fichiers (un plantage, une coupure de courant), l'exécution rejoue
  d'abord ce que contient le journal. Les commandes qui lisent un autre dossier de projet (`convert_project`, `copy_project`,
  `insert_subproject`, `copy_pages_from_project`, `new_project --template`) prennent aussi ces modifications
  et laissent ce dossier tel quel ; `warning` indique combien elles en ont pris, et ce qui manque : une
  partie du journal qui ne peut pas être lue, des modifications qui ne conviennent plus, ou celles d'un programme
  encore en cours. `convert_project` sur place les écrit dans les fichiers ; elle est refusée tant qu'une partie
  du journal ne peut pas être lue. Quand les fichiers ont changé entre-temps (un git pull) et
  ont une autre valeur d'une propriété que le journal a aussi changée, le projet garde la
  valeur des fichiers : `open_project` compte ces conflits dans `replay_conflicts`, l'outil
  `replay_conflicts` les liste par objet et propriété avec les deux valeurs, et
  `take_replayed --take 0,2` reprend les valeurs du journal de ceux nommés en une étape (sans
  `--take`, tous gardent la valeur des fichiers) ; l'éditeur demande la même chose dans
  *Fichier › Informations sur le projet › Conflits du journal des transactions*. Les conflits attendent
  dans `journal/undecided.json` du dossier jusqu'à ce qu'ils soient tranchés, même après un plantage.
  Une modification refaite sur des fichiers qu'un autre programme a modifiés est jugée d'après leur
  état du moment : une étape qui modifierait une page libérée entre-temps, ou un élément protégé
  entre-temps, est omise en entier. L'étape d'une personne attend parmi les conflits avec la raison ;
  elle peut être reprise une fois la révision suivante commencée, et attend encore quand d'autres sont
  reprises. L'étape d'un agent ou d'un autre programme est refusée et nommée dans un avertissement.
  Un second éditeur qui ouvre le dossier rejoint le
  premier de la même façon et affiche ses modifications ; quand le premier se ferme, le
  second reprend le dossier et son journal.
  `fold_journal` sert au hook pre-commit de git : il demande à l'éditeur d'écrire son
  journal dans les fichiers et échoue tant que des modifications du journal ne sont pas
  dans les fichiers, de sorte que le commit est refusé. Celui d'une fusion ne l'est pas : les modifications
  restent dans le journal pour le prochain commit. *Configurer le dépôt* dans le volet Git
  de l'éditeur installe le hook ; enregistré à la main comme `.git/hooks/pre-commit`, il tient en une ligne :

  ```bash
  #!/bin/sh
  exec openecraft-cli fold_journal --path plant
  ```

- **Un serveur MCP comme hôte.** Un serveur MCP (`openecraft-cli mcp`) qui ouvre un
  dossier de projet qu'aucun autre programme n'a ouvert en est l'hôte, comme l'éditeur :
  chaque étape d'un outil est aussitôt une ligne de son propre journal des transactions,
  sur le disque avant que l'outil ne réponde, et les fichiers suivent après 2 s sans étape, après au plus 10 s d'étapes continues,
  quand un autre programme le demande, à `save_project` et quand le serveur s'arrête.
  Pendant que l'agent réfléchit, le serveur répond aux autres programmes : une exécution
  de la ligne de commande ou un second serveur MCP qui ouvre le dossier le rejoint, un
  éditeur qui l'ouvre le suit et affiche aussitôt les modifications de l'agent, et le
  `fold_journal` du hook pre-commit l'atteint. Une demande qui arrive pendant l'appel d'un
  outil reçoit sa réponse après lui. Quand le serveur s'arrête, il écrit les fichiers, et
  un éditeur qui le suit reprend le dossier ; quand il est tué, l'éditeur ou le programme
  suivant rejoue son journal, de sorte que rien n'est perdu. Une exécution unique de la
  ligne de commande n'est jamais hôte : elle écrit les fichiers avant de se terminer.
  Un `open_project` ou un `save_project` ailleurs qui échoue le laisse hôte du dossier. Un `save_project` sur un dossier de projet qu'un autre programme a ouvert est refusé. Les outils qui lisent ou écrivent les fichiers du dossier dont il est l'hôte (`show_file`,
  `check_files`, `find_device`, `fmt`, `copy_project`, `convert_project`,
  `reorganize_project`, `file_schemas`, `project_history`, `list_deletions`, `library_history`) les écrivent d'abord. Les fichiers qu'un autre programme a modifiés
  entre-temps (une modification à la main, un checkout de git) sont conservés : le serveur
  relit le projet avec eux, y refait ses propres modifications (si les deux ont modifié une
  valeur, le fichier garde la sienne) et le signale dans la réponse de l'outil ou sur stderr. Une
  demande qui attend plus de 60 s la fin de l'appel d'un outil est retirée : l'exécution de
  la ligne de commande qui l'a envoyée n'écrit pas ses modifications et le hook pre-commit
  refuse le commit ; relancez-les après l'appel.
  Tant que ses outils travaillent sur une branche du projet (`branch_switch`), le serveur n'est pas l'hôte : il écrit
  les fichiers avant, et redevient l'hôte du dossier ou le rejoint quand il revient au projet.
  Les programmes du même utilisateur sur cet ordinateur le rejoignent sans question ; un
  programme d'un autre utilisateur (un serveur de terminaux) attend que l'utilisateur de
  l'agent l'admette : le serveur signale chaque demande à l'agent avec son code,
  `share_requests` les liste et `share_deny` en refuse une. `share_approve` en admet une : un
  agent ne le peut que si le réglage `OPENECRAFT_AGENTS_APPROVE_JOINS=true` est défini
  (désactivé par défaut) ; sinon l'utilisateur le fait dans un terminal, avec
  `share_requests --project <folder>` puis
  `share_approve --project <folder> --code "123 456"`. Un éditeur est
  demandé chaque fois qu'un programme rejoint le projet pour le modifier, un lecteur une
  fois par projet ; une exécution qui doit être admise attend jusqu'à deux minutes et indique le
  code sur stderr. Le code est nouveau pour chaque demande. Une exécution qui rejoint un
  hôte qui n'est pas celui rencontré auparavant (une autre clé, un nom qui lui
  ressemble, une clé connue sous un autre nom), ou qui ne peut pas lire la liste des ordinateurs connus, ne lui envoie rien et échoue avec la clé de l'hôte à comparer ; une fois que
  l'utilisateur l'a comparée avec la clé que montre l'hôte (`host_key` de `share_requests`, la
  fenêtre Ordinateurs connus de l'éditeur), `--confirm-host <key>` (ou la
  variable `OPENECRAFT_CONFIRM_HOST`) en ligne de commande la laisse passer. L'outil
  `share_confirm_host` fait de même pour un agent seulement si le réglage
  `OPENECRAFT_AGENTS_CONFIRM_HOST=true` est défini (désactivé par défaut) ; sinon il refuse
  et demande à l'agent d'interroger son utilisateur.

- **Identifiants des nouveaux objets.** Chaque ordinateur qui modifie un projet fractionné
  ou un dossier de projet crée ses objets sous un numéro de client qui lui est propre, de
  sorte que deux personnes qui ajoutent des objets sur leurs branches ne leur donnent pas
  les mêmes identifiants. Le numéro est tiré au hasard parmi ceux de 1 à 63 qui sont
  libres la première fois qu'un ordinateur modifie le projet et inscrit dans
  `data/clients/<n>.json` avec un identifiant formé d'un identifiant aléatoire de
  l'ordinateur et du projet, de sorte qu'un nouveau clone sur le même ordinateur le
  reprend. Le compteur des identifiants d'une copie de travail ne fait pas partie des
  fichiers du projet : chaque ordinateur le tient dans `computer.json` dans son dossier de
  données local (sous Windows `%LOCALAPPDATA%`, qu'un profil itinérant n'emporte pas), que
  l'éditeur et la ligne de commande partagent, de sorte qu'aucun identifiant n'est donné
  deux fois, même après un changement de branche ou une annulation. Là où ce fichier ne
  peut pas être écrit (pas de dossier de données, un navigateur qui ne garde rien), une
  exécution prend un numéro libre pour elle seule et n'en inscrit aucun.
  - Deux ordinateurs qui ont tiré le même numéro avant que l'un d'eux ait poussé (environ
    1 sur 63 pour deux copies) entrent en collision lors d'une fusion : le pilote de
    fusion échoue sur `data/clients/<n>.json` et nomme `resolve_client_clash`, qui
    renumérote la copie locale avant la fusion (voir le pilote de fusion plus haut).
  - Deux copies d'un projet modifiées en même temps sur un même ordinateur (deux clones
    ouverts dans deux éditeurs, ou l'éditeur et une session MCP) partagent son
    numéro et peuvent donner les mêmes identifiants. Un worktree lié de git a un numéro à lui,
    que le prochain nouveau reprend quand il est supprimé. Lancez
    `openecraft-cli -p plant/plant.oecp check_project_data` après les avoir fusionnées : il
    signale les identifiants utilisés plus d'une fois et `--repair` les renumérote.
  - Seule la session qui modifie un projet prend un numéro ; le lire (la comparaison, un
    modèle, la base de données des projets) ne le fait pas. Un projet créé à partir d'un
    modèle continue de compter comme client 0 jusqu'à ce qu'il soit enregistré comme
    dossier de projet ou projet fractionné ; il prend alors le numéro de l'ordinateur comme
    toute copie de travail. Un fichier de projet unique reste client 0.
- **Modifications d'un autre programme pendant que le projet est ouvert** (un `git pull`, un
  second éditeur) : l'enregistrement n'écrit que les fichiers que ce côté a modifiés et
  garde les autres ; l'éditeur et une session MCP relisent ensuite le projet, de sorte
  qu'il montre les deux. Un fichier modifié des deux côtés n'est pas écrasé :
  l'enregistrement échoue et nomme les fichiers. Enregistrez sous un autre nom, ou rouvrez
  le projet et répétez les modifications. L'éditeur garde les étapes d'annulation
  (l'annulation ne reprend pas ce que l'autre programme a modifié) et mémorise les fichiers
  d'une exécution à l'autre : un pull fait pendant qu'il était fermé est donc traité de la
  même façon.
  Dans un dossier de projet, des commandes lancées en même temps écrivent l'une après
  l'autre : celle qui trouve le dossier modifié depuis sa lecture le relit et s'exécute de
  nouveau, comme si elle avait été lancée en dernier. `batch`, `run_script`, les outils qui ont
  besoin de la session ou de fichiers, les commandes de plugins qui lancent un autre programme
  et une session MCP ne s'exécutent pas de nouveau : ils refont leurs modifications sur les
  pages telles qu'elles sont maintenant. Là où les deux ont modifié la même valeur, rien n'est
  écrit : la commande se termine par `changed_elsewhere` et nomme les valeurs. De même si le
  dossier a été renommé ou déplacé entre-temps ; un programme qui ne finit pas d'écrire en 10
  secondes la termine par `locked`.
- **Un fichier de projet (`.oec`) modifié par un autre programme** après son ouverture n'est
  pas écrasé. L'éditeur demande : enregistrer sous un autre nom, écraser ou annuler. Une
  commande se termine par `changed_elsewhere` (code de sortie 18) et dit ce qui n'est pas
  enregistré ; relancez-la, ou avec `--overwrite_changed`. Dans une session MCP, le projet
  reste ouvert avec les modifications ; `save_project --overwrite_changed` écrase le fichier.
  Ce que l'autre programme avait écrit est alors conservé à côté du fichier sous
  `<file>.replaced-<n>` ; l'ouverture suivante nomme la copie. Un agent IA n'écrase
  pas des validations ou des réglages de vérification autres que ceux de son projet.
- Les paramètres s'écrivent `--name value` (aussi `--name=value`, ou tous à la fois avec
  `--json '{…}'`) ; les listes comme `--ids 3,4` et les points comme `--points "0,0 40,0"` ;
  les listes de codes, de repères ou de langues sont séparées par des virgules ou des
  espaces. Les valeurs hors de leur plage sont refusées avec l'indication de la plage
  admise, non ramenées à la limite, et une commande qui échoue laisse le projet inchangé.
  Les nombres des réponses sont arrondis à la précision avec laquelle ils sont stockés.
- Une commande qui modifie le projet accepte le paramètre `start_revision` (`--start_revision true`) :
  quand la modification changerait des pages libérées, la révision suivante est démarrée dans la
  même étape (comme brouillon, elle garde l'état des pages libérées ; seules les pages que le refus
  nomme sont déverrouillées) et la commande s'exécute de nouveau, en une étape d'annulation. Sans
  lui, la commande est refusée avec les noms des pages et le paramètre. Les pages qu'un sous-projet
  détient ne sont jamais déverrouillées.
- Les diffusions et les validations de sécurité reviennent à une personne ([programmes et agents IA](features/revisions-and-review.md#programmes-et-agents-ia)).
  Dans un terminal, la ligne de commande montre ce que la commande achèverait et ne l'exécute qu'après la saisie de `yes` ; une signature et un message accepté portent le nom de vos paramètres, quoi que disent les arguments, tandis qu'un vérificateur ou un testeur reste tel qu'indiqué. Sans
  terminal (un script, un tube, une exécution planifiée) et dans MCP, la commande est refusée avec le type d'erreur `refused`. Cela vaut
  aussi pour `start_revision` dans un projet sans révision diffusée, qui en diffuserait d'abord une.
- Les paramètres renommés depuis des versions antérieures sont encore acceptés sous leurs
  anciens noms : `rename_device` `old` / `new` (désormais `tag` / `new_tag`), `rename` de
  `set_potential`, `set_fluid_group` et `set_pct_loop` (désormais `new_name`),
  `replace_text` `text` / `with` (désormais `find` / `replace`).
- Exiger le chiffrement : les requêtes en `http://` simple ne vont qu'à cet ordinateur
  (`localhost`, `127.0.0.1`, `::1`) ; tout autre serveur est joint par `https://`.
  `OPENECRAFT_REQUIRE_ENCRYPTION=false` autorise `http://` pour les tests et les réseaux
  de laboratoire fermés ([serveur de projets](project-server.md)).
- Certificats : un serveur dont aucune autorité publique n'a signé le certificat
  (auto-signé ou de l'autorité propre d'une entreprise) est refusé à la première connexion
  avec le code de son certificat ; comparez-le avec le code du journal du serveur et
  relancez avec `--trust <code>` (ou `OPENECRAFT_TRUST=<code>`). Le certificat est ensuite
  approuvé pour cette adresse (épinglé, dans `trusted-certificates.json` du dossier de
  données) ; un certificat modifié est refusé avec l'ancien et le nouveau code. Le code ne
  vaut que pour les serveurs nommés avec lui : `--server`, `--project-server` ou leurs
  variables d'environnement, et `OPENECRAFT_VAULT_URL`.
- Serveur d'articles : `--server` / `--token`, les variables d'environnement
  `OPENECRAFT_SERVER` / `OPENECRAFT_TOKEN` ou l'outil `parts_connect` (aussi avec `user` /
  `password`) ; par défaut le serveur d'articles public `https://parts-server.openecraft.org`
  ([serveur d'articles public](parts-server.md#serveur-darticles-public)), en lecture seule :
  les modifications (`parts_import`, `parts_save`, `parts_attach`, …) ne vont qu'à un
  serveur indiqué par `--server`, `OPENECRAFT_SERVER` ou `parts_connect` / `parts_sign_in_access` avec son `url`,
  pour que le fichier d'articles d'une entreprise n'aboutisse jamais par erreur sur le
  serveur public. Les données de connexion (`--token`, `parts_connect` avec `user` ou
  `token`) ne vont aussi que là. `parts_connect` avec `kind: Eplan` lit à la
  place l'EPLAN Data Portal (le jeton est le jeton d'accès personnel ; uniquement la
  recherche, `parts_get`, `parts_file` et `parts_check_updates`). Les outils du portail de
  données recherchent avec des facettes (`parts_search`), gèrent les catalogues, les
  fichiers, les favoris et les utilisateurs (`parts_catalog_save`, `parts_attach`,
  `parts_favorites`, `parts_user_save`, …), comparent les articles du projet avec le
  serveur (`parts_check_updates`) et partagent les formulaires de l'entreprise
  (`parts_company_forms` (`publish`)). Derrière Cloudflare Access,
  `parts_sign_in_access` connecte dans le navigateur web et enregistre la connexion pour
  l'utilisateur de l'ordinateur, que les requêtes suivantes utilisent ; `parts_sign_out_access`
  la supprime.
- L'aide et les messages suivent `--lang` ou la langue du système ; le serveur MCP répond en
  anglais, sauf si `--lang` est donné.

- `OPENECRAFT_MCP_ROOT` est le dossier dans lequel les fichiers des outils MCP doivent se
  trouver (`path`, `output`, `folder`, `database`, `target` et les fichiers de modèles) ;
  par défaut le dossier de travail du serveur, `*` autorise tous les dossiers. Un agent
  induit en erreur par un texte qu'il lit (un projet, un article, une page web) ne peut pas
  lire ou écraser des fichiers ailleurs, tels que d'autres projets ou des dossiers de
  plugins. Les chemins relatifs se situent dans `OPENECRAFT_MCP_ROOT`, même lorsque le
  client démarre le serveur dans un dossier à lui (Claude Desktop) ; les instructions du
  serveur nomment le dossier à l'agent. Cela vaut aussi pour les chemins qu'un outil prend
  dans le projet : `reload_reference_drawings` refuse un par un les fichiers liés situés
  ailleurs (`code` `refused`) et lit les autres, `sync_library`, `import_into` et `export`
  ne lisent aucune bibliothèque maître (`set_library_master`) située ailleurs,
  ni aucune contenant un lien qui mène ailleurs. Les dossiers réglés sur cet ordinateur
  (`OPENECRAFT_TEMPLATES`, les plugins) peuvent se trouver ailleurs.
- `OPENECRAFT_SCRIPT_TRIGGERS` nomme les scripts enregistrés d'un projet qui peuvent s'exécuter
  d'eux-mêmes après les modifications de leur `on`, séparés par des virgules, `*` pour tous ;
  sans elle, aucun ne le fait ([Scripts enregistrés](plugins.md#scripts-enregistrés)).
- `OPENECRAFT_MCP_TOOLS` choisit les outils que le serveur MCP propose. Par défaut, il
  propose les outils de base pour les schémas (`core`, environ 50 : projets, pages,
  symboles, fils, câbles, articles, contrôle, rapports, exports ; environ 30 kB) et atteint
  les autres (tous ensemble se décrivent en 260 kB environ) par trois outils à lui :
  `find_tools` (les noms, ou les outils dont le nom ou la description contient les mots
  d'une requête), `describe_tool` (description et paramètres) et `call_tool` (appelle
  n'importe quel outil par son nom). Des noms séparés par des virgules choisissent d'autres
  outils, `parts_*` tous les outils commençant par `parts_`, `*` tous les outils
  (p. ex. `core,panel*,parts_*`). Nommer des outils limite le serveur à ceux-ci :
  `find_tools`, `describe_tool` et `call_tool` ne trouvent, décrivent et appellent alors
  que les outils nommés. Le serveur parle la révision MCP sans état `2026-07-28`
  (`server/discover`, sans poignée de main) et les révisions à poignée de main
  `2025-11-25`, `2025-06-18`, `2025-03-26` et `2024-11-05`.
- Chaque outil du serveur MCP a un titre (son nom en mots) et des annotations, d'après
  lesquelles un client décide de demander ou non à son utilisateur avant un appel :
  `readOnlyHint` pour un outil qui ne modifie rien du projet (`list_…`, `get_…`, `check`,
  `parts_search` et d'autres), `destructiveHint` pour un outil qui peut modifier,
  remplacer ou supprimer ce qui existe (un outil qui peut écrire un fichier en fait
  partie), `openWorldHint` pour un outil qui atteint le serveur d'articles, Autodesk
  Vault ou le programme d'un plugin externe.
- Sans serveur d'articles, `parts_search` et `parts_get` utilisent les articles du projet et
  le catalogue intégré (`parts_search --local` toujours), et `assign_part` nomme des
  articles semblables pour un numéro qu'il ne connaît pas. Une recherche avec des mots dans
  un dossier de projet passe par le cache de recherche `.cache/parts-index.json`, qu'elle
  crée ou met à jour (avec un `.cache/.gitignore`) : les seuls fichiers qu'elle écrit, qui
  ne font pas partie du projet et sont reconstruits à partir des fichiers d'articles
  lorsqu'ils manquent.
- `check_parts --path` vérifie des articles avec le contrôle qualité du serveur d'articles
  : un dossier d'articles (un fichier par article sous `parts/`, comme un dossier de
  projet écrit ses articles) ou un fichier de catalogue de la forme des catalogues
  fournis. Les erreurs sont les fichiers qui ne contiennent pas d'article (`read`), nommés
  ou écrits autrement qu'un projet les écrit (`file_name`, `canonical`), une image ou un
  modèle 3D dans le fichier d'article au lieu d'à côté (`beside`), un fichier d'article à
  la place d'un modèle 3D (`clash`), une entrée de variante illisible ou un ID en double (`variant`), les fichiers qui n'appartiennent à aucun article
  (`stray`), les articles que le serveur d'articles refuserait (`part`), les numéros
  d'article donnés deux fois ou dans une autre casse (`duplicate`, `number_case`) et
  deux numéros qui auraient le même fichier (`file_clash`) ; il
  échoue s'il y en a, avec les constats en JSON sur la dernière ligne. Les avertissements
  sont des valeurs qui ne vont pas ensemble, un courant très supérieur à la puissance
  divisée par la tension (`current_power`). Sans `--shared true`, un numéro de commande
  ou de type manquant, un préfixe de fabricant qui n'est pas le code connu et un numéro
  d'article qui n'est pas ce préfixe, un point et le numéro de commande sont des
  avertissements, pour que les articles personnels puissent rester incomplets. `--check`
  montre les constats d'un seul contrôle, `--without` omet les contrôles nommés, séparés par
  des virgules. `--library true` indique que le dossier ou le fichier est une bibliothèque
  d'articles entière : les accessoires, composants, remplaçants et articles de base de
  variantes nommés mais absents (`reference`), les numéros ERP et PDM communs à plusieurs
  articles (`system_number`) et les articles arrêtés sans remplaçant encore fabriqué
  (`lifecycle`) sont alors aussi des avertissements. Une licence, un numéro de commande ou un numéro
  de type manquant n'est une erreur qu'avec `--shared true`, pour des articles destinés
  aux articles partagés d'OpenECraft.
- `new_project --path` ne remplace pas un fichier existant, sauf si `overwrite` est donné.
  `search_projects` cherche dans le dossier courant, sauf si une base de données ou un
  dossier est donné.
- **Simulation** : `simulate` joue des étapes (`--steps "press -S3; wait 0.5; expect -M1 forward"`)
  ou un scénario du projet (`--scenario`) sur le circuit au repos et répond avec ce que
  les attentes ont trouvé et l'état des appareils ; `simulation_step` continue là où
  l'appel précédent s'est arrêté ([simulation des circuits](features/simulation.md)).
- **Éclairage** : `set_room_lighting` donne son usage à une salle, `arrange_luminaires`
  le champ de luminaires qui atteint ce que l'usage demande, `calculate_lighting`
  l'éclairement, `add_furniture` et `add_task_area` placent du mobilier et des zones de
  travail dans une salle, `add_observer` un observateur dont l'éblouissement est évalué
  (UGR), `add_escape_route` un chemin d'évacuation, que `calculate_emergency_lighting`
  calcule avec le reste de l'éclairage de secours, `calculate_daylight` le facteur de
  lumière du jour des salles à travers leurs fenêtres, dont `set_glazing` définit le
  vitrage, `calculate_with_daylight` les salles avec leurs luminaires et la lumière du
  jour ensemble pour l'éclairement extérieur que `set_daylight` définit,
  `calculate_daylight_at_moment` les salles sous le soleil et le ciel du moment que
  `set_daylight` définit, avec les stores que `set_blind` donne aux fenêtres,
  `sun_position` indique où se trouve le soleil, et `calculate_daylight_year` donne
  l'autonomie en lumière du jour et les heures de soleil des salles sur l'année
  météorologique que `import_weather` lit dans un fichier météo (EPW) ou que
  `set_weather` compose ;
  `report --kind lighting` liste les salles et
  `export --format lighting_report_pdf` écrit une page par salle avec la carte ;
  `export --format lighting_stf` et `--format lighting_ifc` écrivent les salles et
  leurs luminaires pour DIALux et Relux ([calcul d'éclairage](features/lighting.md)).
- **Dessins comme pages** : `import_dxf --path plant.dxf --symbols true` (`import_dwg` pour
  un DWG) met un dessin sur une nouvelle page, ses blocs comme symboles et leurs attributs
  comme repères et propriétés d'appareil ; `--attributes "BMK=tag,PN=part"` fait
  correspondre les attributs. Avec `--dry_run true`, rien ne change et la réponse donne la
  page, les symboles et les appareils que l'import ajouterait ou modifierait
  ([échange de données](features/data-exchange.md#sorties--échange-de-données)).
- **Dessins de référence** : `add_reference_drawing --path ../architect/ground.dwg --page 3`
  place un DXF ou DWG d'un autre corps de métier sous une page (`--building`, `--level` :
  sous un niveau), lié au fichier et conservé en copie incorporée ;
  `reload_reference_drawings` (`--changed` : seulement ceux dont le fichier a changé)
  relit les fichiers liés, `set_reference_drawing` en déplace, met à l'échelle et tourne
  un et bascule ses calques. `export --format dxf --options "reference=ground"` écrit la
  page dans les coordonnées de ce dessin
  ([dessins de référence](features/data-exchange.md#sorties--échange-de-données)).
- **Marques de révision par export** : `export --format pdf --options "since=A"` marque
  les modifications depuis la révision A dans ce seul fichier, `style=Red` les dessine
  dans ce style de révision du projet ; une valeur vide (`since=`, `style=`) prend la
  dernière révision diffusée ou le style intégré. Les exports PDF, SVG, PNG, JPG, BMP,
  GIF, TIFF, HTML, DXF et DWG
  prennent les deux ; sans eux, un export suit le choix du projet
  (`set_revision_marking`), qui reste tel quel
  ([révisions](features/revisions-and-review.md)).
- **Blocs de rapports par niveau de structure** : `list_report_tree` montre les blocs
  de rapports en arbre par fonction et emplacement avec leurs pages, les pages fixes
  issues d'un autre projet marquées `frozen` ; `update_report_level --function A1`
  génère à nouveau les pages des blocs de `=A1` et des niveaux inférieurs (`=A1.P2`,
  pas `=A10`), `--location CAB1` restreint le niveau, et les autres blocs et les pages
  fixes restent tels quels ; `delete_report_level` supprime les blocs d'un niveau avec
  les pages qu'ils ont générées. Chacune est une étape d'annulation.
  `list_report_blocks` et `list_report_tree` disent quels blocs sont périmés
  (`out_of_date`) ; `set_report_block --frozen true` fige les pages d'un bloc,
  `detach_report_pages --name List` en fait des pages indépendantes, et
  `generate_report_blocks --out_of_date true` ne génère que les blocs périmés, aussi en
  dernière étape d'un lot.
  `--empty_page true` garde une page sans lignes pour un rapport avec des pages par groupe qui n'en a aucune.
  `set_setting --key regenerate_report_blocks --value true` les fait générer à nouveau à la
  fin de chaque lot (`batch`, `run_code`, un script enregistré, un projet de `run_script`),
  dans son étape d'annulation ; ce réglage est désactivé par défaut.

Le serveur MCP est le `openecraft-cli` des paquets : sous Windows le composant d'installation
*Ligne de commande et serveur MCP pour les agents IA* (type d'installation *Installation
complète*, ne fait pas partie de *Éditeur*), dans `%LOCALAPPDATA%\Programs\OpenECraft\`
(ou `C:\Program Files\OpenECraft\` pour tous les utilisateurs) ; sous macOS
`/Applications/OpenECraft.app/Contents/MacOS/openecraft-cli` ; sous Linux
`/usr/bin/openecraft-cli` (deb, rpm), `~/.local/bin` (tar.gz), `<AppImage> cli`,
`flatpak run --command=openecraft-cli io.github.nilres.OpenECraft` ou `openecraft.cli`
(snap). Enregistrez-le auprès d'un agent, p. ex. Claude Code (démarré dans le dossier des
projets) :

```bash
claude mcp add openecraft -- /path/to/openecraft-cli mcp
claude mcp add --scope user -e OPENECRAFT_MCP_ROOT=/home/me/projects openecraft -- openecraft-cli mcp
```

ou dans la configuration `mcpServers` d'autres clients (Claude Desktop :
`claude_desktop_config.json` dans `%APPDATA%\Claude\`, `~/Library/Application Support/Claude/`
ou `~/.config/Claude/` ; Cursor : `~/.cursor/mcp.json` ; VS Code : `.vscode/mcp.json` avec
`servers` au lieu de `mcpServers`) :

```json
{ "mcpServers": { "openecraft": { "command": "openecraft-cli", "args": ["mcp"],
    "env": { "OPENECRAFT_MCP_ROOT": "/home/me/projects" } } } }
```

Sans installation, le serveur existe sous forme de bundle MCP de la version publiée
(`OpenECraft-MCP-<version>-windows-x86_64.mcpb`, `-linux-x86_64.mcpb`,
`-macos-universal.mcpb`) : Claude Desktop et les autres clients qui connaissent le format
l'installent d'un double-clic et demandent le dossier des projets
(`OPENECRAFT_MCP_ROOT`) et les outils (`OPENECRAFT_MCP_TOOLS`). Chaque version inscrit ces
bundles dans le MCP Registry officiel sous `io.github.nilres/openecraft`.

Le serveur propose aussi les invites des plugins (`prompts/list`, `prompts/get` ; en ligne
de commande `list_prompts` et `get_prompt`) : des tâches fréquentes comme `review_project`,
`fix_errors`, `explain_page` et `draw_circuit`, rédigées pour le projet.

Un agent peut aussi travailler sur le projet ouvert dans l'éditeur au lieu d'un fichier :
*Paramètres › Assistant IA › Laisser les agents IA utiliser le projet ouvert* démarre un
point d'accès MCP de l'éditeur sur cet ordinateur (`http://127.0.0.1:8767/mcp`, seulement
pour les requêtes avec son jeton ; les paramètres affichent les lignes ci-dessous avec
l'adresse et le jeton renseignés). Les modifications de l'agent attendent dans le volet
*Assistant IA* que vous les autorisiez, sauf si *Exécuter les modifications des agents
sans demander* est activé ; chacune est une étape d'annulation. L'éditeur propose
les outils du projet, ici et à son *Assistant IA* intégré, aussi `undo` et `redo` des propres étapes
de l'agent dans l'historique de l'éditeur (jamais par-dessus une étape de l'utilisateur ou une
modification encore ouverte), `assign_part` (articles du
projet et du catalogue intégré), `table_get`, `project_info`, `set_project_info` et
`add_title_block_image` et `batch`, une étape d'annulation de l'agent qui attend que ses commandes soient autorisées (avec `dry_run`, il ne modifie rien, ne demande aucune autorisation et répond avec les modifications que les commandes apporteraient), et `run_code`, un programme de l'agent en une seule étape d'annulation, qui attend l'utilisateur à chaque fois, même avec `dry_run`, puis exécute ses commandes sans autre question : la barre d'état de l'éditeur de bureau l'affiche avec *Mettre le programme en pause* et *Arrêter le programme*, et *Annuler* le reprend ; il n'appelle aucune commande d'un plugin externe qui modifie quelque chose, sauf si elle est toujours autorisée ; il ne lit et n'écrit aucun fichier pour l'agent. Il pilote aussi
l'éditeur : `open_page` ouvre une page par nom, par appareil (la page de sa fonction principale)
ou par position, `close_page` ferme l'onglet d'une page (par défaut la page affichée ; `others` ferme
plutôt tous les autres onglets, le dernier onglet reste ouvert), `save_project` enregistre le projet
dans son propre fichier comme *Fichier › Enregistrer* dès que vous l'autorisez (un projet sans fichier,
vous l'enregistrez d'abord avec *Enregistrer sous*), `set_selection` sélectionne des éléments ou les fonctions d'un appareil sur
celle-ci à la place de la sélection (rien : aucun), `get_selection` et `show_items` disent et montrent ce que l'utilisateur regarde, et
`preview` dessine la page en SVG avec les options `black_white`, `centre_view` (autour de la
sélection), `invisible_objects` (calques non imprimés) et `cross_references` (`false` les
omet) ; le serveur sur un fichier de projet offre aussi `preview`, avec `page`. Les outils qu'il laisse
au serveur sur un fichier de projet (`new_project`, `open_project`, les outils
`parts_…` et `vault_…` et ceux qui lisent des fichiers) sont nommés par `find_tools` et
`describe_tool` avec la raison : le projet s'ouvre dans l'éditeur. `mcp --attach` transmet
les messages d'un agent qui lance un programme (Claude Desktop) à l'éditeur ;
`OPENECRAFT_EDITOR_URL` et `OPENECRAFT_EDITOR_TOKEN` peuvent remplacer ses options.

```bash
claude mcp add --transport http openecraft http://127.0.0.1:8767/mcp --header "Authorization: Bearer <token>"
openecraft-cli mcp --attach http://127.0.0.1:8767/mcp --token <token>
```

L'agent peut lire et écrire tout fichier auquel le processus du serveur a accès ; démarrez-le
dans un répertoire de travail (et avec un jeton du serveur d'articles) dont l'utilisation par
l'agent vous convient.
[Laissez un agent IA dessiner votre schéma](../launch/ai/README.md) contient un exemple
détaillé avec sa transcription, des exemples de prompts et la configuration d'autres clients.

Les branches d'un dossier de projet gardent les modifications à part jusqu'à leur revue et leur fusion.
`branch_create --name <name>` en crée une dans `branches/<name>/` (le projet à son début et les opérations de la
branche ; local, hors de git), `branch_switch --name <name>` travaille dessus (un enregistrement y est refusé),
`branch_switch` seul revient au projet, `branch_changes` liste ce que la branche a modifié, objet par objet,
`branch_merge --name <name>` la fusionne en une seule étape d'annulation selon les règles du pilote de fusion
(`--dry_run` liste les conflits, `--take <file>=ours|theirs,…` choisit un côté par fichier en conflit) et
`branch_discard` la supprime. Une branche garde son début après une fusion ; la fusionner une seconde fois ramènerait
donc ce que le projet a modifié ou supprimé depuis : c'est refusé, même après l'annulation de la fusion, sauf si
`--again` le demande (`--dry_run` l'indique dans `merged_before`). Pour continuer après une fusion, créez une nouvelle
branche. Un serveur MCP démarré avec `OPENECRAFT_MCP_BRANCH=<name>` garde l'agent sur cette
branche, créée si elle manque : il ne peut ni changer de branche, ni fusionner, ni supprimer, de sorte que
l'utilisateur fait la revue et la fusion. Les outils qui écrivent des fichiers de projet sur le disque ou configurent git (`run_script`,
`convert_project`, `setup_git` et d'autres) lui sont refusés, et `save_project`, `extract_subproject` et
`archive_project` ne remplacent aucun fichier existant. Les fichiers des exports et des rapports ne sont limités que par
`OPENECRAFT_MCP_ROOT` et `OPENECRAFT_MCP_TOOLS`, pas par la branche. Créer et supprimer une branche demande le droit de modifier le
projet, et une branche qu'un autre programme a modifiée n'est pas écrasée.

`branch_update` reprend dans la branche sur laquelle les outils travaillent ce que le projet a modifié depuis qu'elle a été créée ou
mise à jour, en une seule étape d'annulation de la branche (`--name <name>` depuis le projet, où cela ne peut pas être annulé). La
commande lit le projet tel que son dossier le contient et fusionne selon les mêmes règles, avec `--dry_run` et `--take` comme ci-dessus ;
`updated` vaut false quand il n'y a rien de nouveau. Le projet tel qu'il est devient le début de la branche : `branch_changes` ne liste
donc que les modifications propres à la branche, et ni la mise à jour suivante ni la fusion ne ramènent les mêmes conflits. Après une
fusion de la branche, la commande est refusée tant que la fusion n'est pas annulée, car cette annulation perdrait sinon le travail de la
branche. Un agent
gardé sur une branche peut la mettre à jour, un programme de `run_code` ne le peut pas.

`branch_create --name <name> --section <section>` limite la branche à une
[section de travail](features/reports-and-checks.md) : elle peut modifier les objets que la section contient à ce moment et les
nouveaux que son filtre sélectionne ; tout le reste est en lecture seule. Le projet retient la section entre-temps
(`branch_list` et `list_working_sections` nomment la branche) : une modification de ses objets y est refusée jusqu'à la fusion
de la branche ou jusqu'à ce que `release_working_section --name <section>` la rende. Les règles des deux côtés sont dans
[Branches du projet](features/revisions-and-review.md#branches-du-projet).

## Codes d'erreur et fichier journal

Une commande qui échoue nomme le type de son erreur par un code, pour les scripts et les
agents ; le message reste tel qu'il était et suit la langue, le code n'est pas traduit. La
ligne de commande se termine avec le code de sortie du code (le message sur stderr comme
avant), le serveur MCP donne le code dans le contenu structuré de l'appel d'outil échoué
(`"structuredContent": {"code": "not_found", "message": "…"}`, à côté du texte), et un
plugin le nomme dans sa réponse (`"code"`, voir [plugins](plugins.md#protocole)).

| Code | Code de sortie | Signification |
| --- | --- | --- |
| `failed` | 1 | toute autre erreur |
| `locked` | 10 | pages et objets libérés, protégés ou générés, une page verrouillée par un autre utilisateur, un dossier de projet qu'un autre programme est en train d'écrire |
| `name_conflict` | 11 | le nom est déjà pris |
| `not_found` | 12 | aucun objet, élément, commande ou outil de ce nom ou de cet identifiant, ou un paramètre ou une valeur de paramètre inconnus |
| `refused` | 13 | non autorisé : les droits de l'utilisateur (un serveur a répondu 401 ou 403), un fichier hors du dossier du serveur MCP, une modification en mode *Demander* de l'éditeur, un appel que l'utilisateur de l'éditeur n'a pas autorisé |
| `out_of_range` | 14 | une valeur hors de sa plage |
| `needs_upgrade` | 15 | le fichier ou le plugin a été écrit pour une version plus récente |
| `cancelled` | 16 | arrêté avant d'être terminé : un plugin qui n'a pas répondu à temps, une requête que l'utilisateur de l'éditeur a arrêtée |
| `conflict` | 17 | la modification produit un message d'un type que le schéma de vérification règle sur empêcher les erreurs (`set_message_type`) |
| `changed_elsewhere` | 18 | un autre programme a modifié le fichier, ou les mêmes valeurs d'un dossier de projet, après leur lecture : rien n'a été écrit |

`OPENECRAFT_LOG` nomme un fichier journal de la ligne de commande et du serveur MCP : il
reçoit le nom et le code de chaque commande échouée et les paniques (aussi les debug
asserts échoués), une ligne chacune avec l'heure (UTC), le niveau, le module et le message.
`OPENECRAFT_TRACE` ajoute les traces des modules d'OpenECraft qu'il liste, séparés par des
virgules (`tools` : chaque appel d'outil avec les noms de ses paramètres et le message d'un
échec, `session` : les projets ouverts, `mcp` : les messages ; `*` tous). Les traces
nomment les paramètres, pas leurs valeurs, mais le message d'une erreur peut répéter une
valeur refusée ; les autres crates (comme le client HTTP, qui écrirait les jetons) ne sont
jamais tracées. Un fichier journal de 10 Mo est déplacé vers `<fichier>.old` (remplaçant le
précédent) et recommencé.

```bash
OPENECRAFT_LOG=cli.log OPENECRAFT_TRACE=tools,session openecraft-cli -p pump.oec rename_device --tag -K9 --new_tag -K10
echo $?   # 12: not_found
```

## Plugins

Les plugins ajoutent des commandes, des contrôles, des rapports et des exports à la fois à
l'éditeur (onglet *Plugins* : *Commandes de plugin* liste chaque commande par plugin avec une
recherche, l'étoile en épingle une sur l'onglet ; onglet *Contrôle*), à la ligne de commande
et au serveur MCP. Les plugins intégrés sont du code Rust dans `crates/openecraft-api` ; les
plugins externes sont des programmes dans n'importe quel langage qui répondent à des
requêtes JSON sur stdin / stdout :

```bash
openecraft-cli --plugins examples/plugins -p pump.oec plugins
openecraft-cli --plugins examples/plugins -p pump.oec report --kind page_notes
```

Voir [docs/plugins.md](plugins.md) pour l'API et le protocole.
