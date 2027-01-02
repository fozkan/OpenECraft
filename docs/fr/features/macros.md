# Macros, configurateur et édition en tableaux

Réutilisation de circuits sous forme de macros avec variantes et espaces réservés, pages générées par le configurateur, et modifications en masse dans des tableaux et des tableurs.

## Macros

Enregistrez une sélection ou une page entière dans
une bibliothèque de macros (enregistrée avec l'application, import / export JSON). La
macro
d'une sélection se place à la souris (aperçu fantôme, les appareils reçoivent de nouveaux repères), celle d'une page entière insère une page.
Les macros copiées emportent les définitions de symboles personnalisés, les affectations
d'appareils et les articles de catalogue référencés, et pour leurs bornes, broches de
connecteur et points API l'ordre, les ponts et les niveaux du bornier, l'ordre des
broches et la carte API avec sa station. Les bornes et broches insérées prennent les
prochains numéros libres dans cet ordre, un connecteur que le projet a déjà reçoit un
nouveau repère, un point API sur une carte du projet prend sa prochaine adresse libre,
et une carte absente du projet y est ajoutée. Les aperçus résolvent ces
définitions embarquées avant l'insertion. L'insertion dans un autre projet préserve les
entrées de catalogue existantes et les modifications locales de symboles.
Les espaces réservés tels que `{MOTOR}` dans les repères, les textes, les textes de
fonction et les désignations sont remplis à partir de **jeux de valeurs** lors de
l'insertion. **Variantes** : une macro peut contenir la même fonction en plusieurs
versions (A, B, … – par exemple démarrage direct et étoile-triangle) ; enregistrez une
sélection sous le nom d'une macro existante avec une autre variante, choisissez la
variante lors de l'insertion. **Boîtes de macro** : les macros placées retiennent leur macro, leur variante, les valeurs des espaces réservés et leurs éléments
(cadre en pointillé à l'écran, *Affichage › Boîtes de macro*) ;
*Macros › Boîtes de macro › Mettre à jour les macros modifiées* remplace le contenu des
boîtes dont la macro a changé dans la bibliothèque, une boîte modifiée sur la page est
réenregistrée dans la bibliothèque (commande `list_macro_boxes`, outil
`update_macro_boxes`). Le bouton à côté d'une boîte modifiée met à jour chaque placement
de cette seule macro ; la commande `update_macro` (JSON de macro ou de bibliothèque,
`name`) et `update_macro_boxes` avec `name` font de même en une étape d'annulation et
répondent avec les pages modifiées (`pages`). Les boîtes qu'une section de travail retient restent inchangées et sont comptées (`kept_by_working_sections`). Chaque placement conserve ses repères et
les valeurs de ses espaces réservés.

**Le volet Macros** (*Affichage › Panneaux › Données de base › Macros*) contient la
bibliothèque de macros. **Filtre…** trouve les macros par leur nom ; l'arborescence les
groupe par catégorie, un dossier par niveau (`Motors / Star-delta`), les macros sans
catégorie sous **(sans catégorie)**. **Enregistrer la sélection comme macro…** et
**Enregistrer la page comme macro…** enregistrent depuis la page ouverte,
**Bibliothèque** exporte la bibliothèque en JSON et importe des macros, aussi des dessins DXF et DWG, et **Boîtes de
macro (n)** liste les boîtes de macro du projet avec leur état (à jour, modifiée dans la
bibliothèque, absente de la bibliothèque) et des boutons pour en afficher, mettre à jour,
réenregistrer ou retirer une. La carte de la macro sélectionnée modifie sa
**Catégorie**, sa description et, pour une macro de page, sa **Description de la
page** ; **Variante** choisit la variante affichée et insérée (**Supprimer la variante**
en retire une autre que la première). **Jeux de valeurs** nomme des jeux de valeurs
d'espaces réservés et **Insérer avec** en applique un. **➕ Insérer (cliquer dans la
page)** place une macro de fenêtre à la souris, **➕ Insérer comme nouvelle page** insère
une macro de page après la page ouverte, et **Supprimer la macro** retire la macro de la
bibliothèque.

**Objets d'une boîte de macro** : quand quelque chose est sélectionné sur la page ouverte, *Ajouter la sélection* dans la liste
**Boîtes de macro (n)** le prend dans une boîte, et *Retirer la sélection* l'en libère ; rien ne bouge sur la page. L'objet quitte
toute autre boîte où il se trouve, sauf une qui entoure celle-ci, et une boîte n'est jamais laissée vide. Un objet retiré d'une macro
avec des paramètres ne suit plus ses valeurs et n'est pas signalé comme manquant. Ce qu'une boîte contient est ce que *Afficher* sélectionne, ce que son
enregistrement dans la bibliothèque prend et ce qu'une mise à jour remplace. Le champ au-dessus de la liste la filtre par macro, page
ou état. Commandes : `set_macro_box_items` (`macro_box`, `add`, `release`) et `remove_macro_boxes` (`macro_box`, `name` ou `all`),
qui supprime des boîtes et laisse leurs éléments, pour un projet à remettre sans elles.

**Arborescence des boîtes de macro** : la liste **Boîtes de macro (n)** montre les boîtes *Par macro* ou *Par page*, chaque niveau avec
le nombre de ses boîtes. Les boutons sous le filtre ne montrent que celles d'un état : à jour, modifiée dans la bibliothèque ou absente
de la bibliothèque. Un texte dans le filtre ouvre les niveaux qui le contiennent.

**Schémas de mise à jour** : un schéma retient quelles boîtes de macro une mise à jour prend : les noms de macros et de pages, un par ligne,
avec `*` pour des caractères quelconques et `?` pour un seul (majuscules et minuscules sont équivalentes), et *Seulement les macros d'une
autre version*, qui prend les boîtes dont la macro indique une autre version que la leur. Le schéma choisi dans la liste **Boîtes de macro
(n)** décide de ce que la mise à jour des macros modifiées prend, et *Toutes les boîtes de macro* met à jour chaque boîte modifiée ; le
bouton à côté d'une boîte met à jour toutes les boîtes de sa macro, quel que soit le schéma choisi. Ce qu'un schéma laisse de côté reste
tel quel et garde son état, et les noms que rien n'a dans le projet sont indiqués dessous. Le projet garde une seule macro à paramètres
par nom : un schéma qui ne prend que certaines de ses boîtes n'en met aucune à jour et le dit. *Nouveau schéma…* et *Modifier le schéma…*
ouvrent le volet *Schémas*. Les schémas appartiennent au projet et peuvent venir d'une norme. Commandes : `list_macro_update_schemes`,
`set_macro_update_scheme` (`name`, `macros`, `pages`, `new_version`, `remove`) et `scheme` de `update_macro` et `update_macro_boxes`.

**Données d'une macro** : la carte d'une macro a sa **Version**, son **Projet source** et sa **Source** (un numéro de plan, une fiche technique).
Une boîte de macro les contient avec la description de sa macro, de sorte qu'elles sont connues aussi sans la bibliothèque ; la liste
**Boîtes de macro (n)** montre la version. Une boîte dont la macro a une autre version est *modifiée dans la bibliothèque* : la mise à
jour écrit les nouvelles données et laisse les éléments quand le contenu est le même. Une boîte sans version, comme toutes celles
placées avant que la macro en ait une, n'est pas signalée pour la seule version et la reçoit quand elle est mise à jour ou enregistrée dans la
bibliothèque. *Données* dans la liste modifie celles d'une boîte : dans un projet de macros, la macro générée à partir d'elle les reçoit,
et l'enregistrement de la boîte donne ce qui a été saisi à sa macro. Une mise à jour remplace ce qui a été saisi par ce qu'indique la macro, et le signale. Deux
boîtes d'une macro avec des versions différentes sont refusées à la génération. Commandes : `set_macro_box_data` (`macro_box`, `version`,
`source_project`, `reference`, `description`) et les mêmes paramètres de `define_macro_box`, `make_macro`, `define_macro` et `save_macro`.

**Poignée d'insertion** : à l'enregistrement d'une sélection comme macro, *Définir par un clic* dans le dialogue *Enregistrer comme macro* prend
le prochain clic dans la page comme point par lequel la macro est tenue au curseur lors de l'insertion ; sans lui, c'est le coin supérieur
gauche des éléments. La poignée appartient à la variante, reste quand une boîte de macro est enregistrée en retour et est le point que
désignent `x` / `y` de `insert_macro`. Commandes : `handle_x` et `handle_y` (mm sur la page) de `make_macro` et `save_macro`. Le dialogue
prend aussi la version, le projet source (rempli avec le projet ouvert) et la source.

**Macros de plusieurs pages** : avec plusieurs pages marquées dans la liste des pages, *Enregistrer la page comme macro…* les enregistre
comme une seule macro, et *➕ Insérer comme nouvelles pages* les insère toutes après la page ouverte en une étape d'annulation. Chaque page
garde sa structure, sa description et son type de page de vue d'ensemble ; un appareil, un câble, un bornier ou un connecteur dessiné sur
plusieurs d'entre elles reste un seul et reçoit un nouveau repère là où le projet a déjà le sien. Une telle macro est pour les pages de
dessin, n'a ni paramètres ni composants et ne laisse pas de boîte de macro : une mise à jour n'atteint donc pas ses pages. Les
configurations, la préplanification et les types de représentation prennent des macros d'une page et le signalent. Une version
d'OpenECraft qui ne connaît pas ces macros refuse un fichier de bibliothèque qui en contient une. Commandes : `pages` de `make_macro` et `save_macro`.

**Macro à partir d'un dessin** : *Importer des macros…* prend aussi un fichier DXF ou DWG. Un dialogue montre la taille du dessin et prend
l'échelle, la largeur ou la hauteur (1:1 sans changement) ; *Suivant* ouvre le dialogue *Enregistrer comme macro* avec le nom du fichier
comme nom et comme source, où la poignée d'insertion est saisie en mm depuis le coin supérieur gauche du dessin. La macro contient les
graphiques et les textes que lit *Importer un DXF / DWG comme page…*, sur les calques du dessin, les blocs comme graphiques ; l'insérer
ajoute les calques qui manquent au projet. Un fichier devient une macro, non une par présentation, et un dessin de plus de 50 000 objets est refusé. En ligne de commande et par MCP :
`macro_from_drawing --macros macros.json --path pump.dwg --name Pump --handle_x 10 --handle_y 5` (aussi `variant`, `category`,
`description`, `version`, `source_project`, `reference` et `scale`).

**Macros 3D** de l'implantation : un ensemble inséré à partir d'une macro 3D la retient.
Enregistrer de nouveau une macro 3D sous son nom (*Enregistrer comme macro 3D…*) ou une *Synchroniser la bibliothèque* qui la modifie
(*Mettre à jour les macros 3D placées*) donne à chacun de ses ensembles les nouveaux
éléments de la macro dans la même étape d'annulation : chacun reste à sa place sur sa
face (même déplacé à la main), ses éléments gardent leurs ID et les appareils placés.
La commande `update_panel_macro` (`macro`) fait de même et liste les armoires ;
`save_panel_macro` avec `update` et `sync_library` avec `update_placements` aussi, et
sans eux ils donnent les placements à mettre à jour (`placements`, `panel_macros`).

**Ligne de commande et MCP** : `save_macro` enregistre des éléments d'une page (`ids`)
ou la page entière comme macro ou autre variante (`variant`) d'une macro dans un
fichier de bibliothèque de macros, avec les données de projet qu'elle utilise, comme
l'éditeur ; `list_macros` et `delete_macro` affichent et suppriment les macros et les
variantes du fichier. `insert_library_macro` insère la macro `name` du fichier dans sa
variante (`variant`) avec les valeurs des espaces réservés (`values`) : elle est
placée en
`x` / `y` comme boîte de macro, ou devient une nouvelle page après `page` si elle contient une page entière. Sans fichier, `make_macro` renvoie une macro en JSON et
`insert_macro` la prend, ou une bibliothèque, sous forme de texte.

**Projets de macros :** un projet dont la propriété de projet **Projet de macros**
est activée contient des macros à générer. Chaque boîte de macro d'une page de dessin
est une macro de fenêtre, chaque page avec la propriété de page **Macro : nom** une
macro de page ; les boîtes d'un même nom sont ses variantes et ses types de
représentation (unifilaire depuis une boîte sur une page de vue d'ensemble ou avec
`representation`). **Générer les macros** (*Insertion › Macros*) les génère toutes
dans la bibliothèque de macros ; la commande `generate_macros` les renvoie, l'outil de
ligne de commande `generate_macro_files` (`folder`) écrit un fichier de macro par
macro, et `define_macro_box` fait des éléments d'une page une boîte (`ids`, `name`,
`variant`, `representation`). Une variante ou un type de représentation défini deux
fois est refusé.

**Types de représentation :** une macro peut contenir des éléments multifilaires,
unifilaires, d'implantation et de préplanification. Placée sur une page de vue
d'ensemble, elle dessine ses éléments unifilaires, sur une implantation ses éléments
d'implantation, dans un segment de préplanification elle ajoute ses appareils planifiés
(`insert_macro --segment`), sur toute autre page ses éléments multifilaires.
`set_macro_representation` ajoute un type à partir d'éléments d'une page, d'éléments
d'une implantation ou des appareils planifiés d'un segment.
Une macro de page contenant un dessin unifilaire devient une page **Vue d'ensemble**
quand elle est insérée après une page de vue d'ensemble, ou quand l'unifilaire est son
propre type ; après toute autre page, elle insère une page de schéma avec ses éléments
multifilaires.

Dans le volet **Macros**, la carte d'une macro indique ses **Types de représentation**.
**Reprendre le multifilaire de la page ouverte** (sur une page de vue d'ensemble
l'unifilaire, sur une implantation l'implantation d'armoire) ajoute le type à partir de
la sélection, ou de toute la page si rien n'est sélectionné ; **Reprendre la
préplanification du segment sélectionné** reprend les appareils planifiés du segment
sélectionné dans le volet **Préplanification**. Insérée alors qu'une implantation est
ouverte, la macro ouvre l'**Espace de montage** de son armoire et un clic place ses
éléments. Dans le volet **Préplanification**, **Insérer la macro** ajoute les appareils
planifiés d'une macro au segment sélectionné. Le dessin propre à la macro n'est pas repris ainsi :
enregistrez la sélection ou la page comme macro du même nom pour le remplacer dans la
variante indiquée.
En ligne de commande, `insert_library_macro` prend un `segment` au lieu d'une `page`, et
`list_macros` indique les types de représentation de chaque macro (`representations`).

**Paramètres** : une macro peut représenter toute une famille de composants. Elle a alors
des paramètres, choisis à l'insertion, et les combinaisons de leurs valeurs qui existent,
chacune avec son article. Une prise à un socle, ou à trois avec USB :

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

Les valeurs atteignent la macro de trois façons. Une entrée de symbole du nom d'un
paramètre prend sa valeur : `outlets` dessine donc les socles du symbole. Une liaison écrit
une propriété d'un symbole ou d'un texte (`child`, sa clé) avec une expression sur les
paramètres : `input.<name>`, `part`, `text` ou une clé de la liste des propriétés ; sans
`child`, `variant` choisit le dessin. L'article de la combinaison va à l'appareil de la
macro.

Des valeurs sans combinaison sont refusées avec celles qui existent, et une valeur qu'une
seule combinaison laisse ouverte suit : trois socles amènent l'USB. Un jeu de valeurs de la
macro est un préréglage. Les champs sous *Insérer avec* montrent les paramètres avant les
espaces réservés, et le configurateur passe ses valeurs de la
même façon ; la préplanification prend les valeurs par défaut. La commande `define_macro` (`macro`, avec `parameters`, `combinations`,
`bindings`, `presets` et `children`) vérifie le tout et renvoie la macro en JSON, à ouvrir
comme bibliothèque de macros ; une sélection enregistrée sur une telle macro garde ses
paramètres. OpenECraft 0.1.7 et les versions antérieures les perdent en enregistrant la
bibliothèque.

Tout cela se modifie dans le volet des macros, sous l'aperçu de la macro choisie : *Ajouter
un paramètre*, *Ajouter une combinaison* et *Ajouter une liaison*. L'aperçu montre la macro
avec les valeurs sous *Insérer avec*, et l'œil à côté d'une combinaison y reprend ses valeurs.
Une cellule vide d'une combinaison laisse le paramètre libre. Ce qui ne convient pas est
listé sous *Paramètres*, et la macro n'est pas insérée ainsi. Un nouveau nom d'un paramètre
passe aussi dans les combinaisons, jeux de valeurs, liaisons et espaces réservés.

Le projet garde chaque macro à paramètres qu'il utilise, comme élément du type
`component_class` de sa bibliothèque : sur un ordinateur sans la bibliothèque de macros, la
mise à jour des boîtes et leur enregistrement fonctionnent toujours, et `sync_library`
en reprend une plus récente d'un autre projet. Quand la bibliothèque de macros a une autre
version d'une telle macro, la boîte est signalée comme modifiée dans la bibliothèque ; le
pointeur sur ce texte montre les différences, tout comme `update_macro` avec `dry_run`
(`differences`), qui ne change rien. La mise à jour reprend la nouvelle version dans le projet.
Le projet garde aussi chaque macro qu'une configuration (ci-dessous) peut contenir.

**Macros d'une norme** : une norme du projet peut contenir des macros de fenêtre et de page,
trouvées par leur nom, p. ex. `motors/direct_on_line/3_kw`. La première norme de la liste qui a
ce nom donne la macro, quel que soit le contenu de la bibliothèque de macros ; sans elle, c'est
la macro de la bibliothèque, puis la copie que le projet garde. Le volet Macros, le centre
d'insertion, le configurateur, la préplanification et les commandes l'insèrent tous ainsi, et
`insert_macro` avec `name` seul n'a besoin d'aucune bibliothèque. Après un changement de la
liste, les boîtes sont signalées comme modifiées dans la bibliothèque et la mise à jour leur
donne la macro de la norme. Une boîte d'une telle macro n'est pas réenregistrée dans la
bibliothèque. `copy_library_item` (`kind` `component_class`) copie dans une norme une macro à
paramètres que le projet garde ; la synchronisation avec la bibliothèque maître de la norme
apporte les siennes. C'est la copie du projet qui est copiée, pas la macro de la bibliothèque de
macros : si celle-ci est plus récente, mettez d'abord les boîtes à jour, sinon elles reviennent à
l'ancienne. Une macro sans paramètres n'est gardée dans un projet que pour une
configuration (ci-dessous) ; toute autre n'entre dans une norme que comme fichier dans
`library/<norme>/component_class/`. Les macros qu'une configuration contient sont trouvées dans
le même ordre, et celle d'une norme n'est pas copiée à côté.

Une boîte de macro placée garde les valeurs données, et `set_macro_values` les modifie sur place,
la variante aussi : une prise simple devient triple avec USB et garde son repère d'appareil, ses
fils et les textes modifiés à la main. Une page insérée depuis une macro avec des
paramètres a aussi une boîte de macro. Seul ce que les valeurs changent est écrit, aussi par-dessus
une modification manuelle, que la réponse nomme. La modification est refusée quand un fil qui
n'est pas de la macro perdrait son point de connexion, et le message nomme le fil. Les valeurs
changent selon la macro à partir de laquelle la boîte a été placée, même si une norme en a
entre-temps une autre de ce nom ; si le projet n'a plus cette macro, la modification est refusée
jusqu'à la mise à jour de la boîte. Celle-ci peut aussi être refusée, à cause d'un fil ou d'un élément
désactivé, et nomme la raison : réglez-la d'abord, puis mettez à jour et modifiez les valeurs. La mise à jour
procède de même quand la macro change ; une boîte dont la macro n'accepte plus les valeurs, ou
que ses fils empêchent de changer, reste telle quelle et est nommée. Une entrée que la macro donne
à un symbole se modifie dans la macro, pas dans le symbole. La vérification *Valeurs des macros
placées* (`macro_values`) liste les macros dont les valeurs ne conviennent plus et celles dont des
symboles ont été supprimés.

Cela vaut aussi pour les macros qui n'ont que des espaces réservés. Le projet ne garde pas une telle macro ; ses valeurs se
modifient donc par la macro de la bibliothèque de macros (`macro` de la commande), tant que c'est celle dont la boîte est issue ;
une macro *modifiée dans la bibliothèque* est d'abord mise à jour. On peut aussi choisir un **jeu de valeurs** (`preset`) : il
remplace les paramètres donnés, et un espace réservé qu'il laisse vide ou ne nomme pas reste. Seuls sont proposés les jeux de valeurs qui
conviennent à la variante et aux combinaisons, ici et sous *Insérer avec* ; le pointeur sur *ne conviennent pas* nomme les
autres avec la raison.

*Propriétés* montre ces valeurs comme champs quand un élément d'une macro placée est sélectionné,
ou rien sur une page issue d'une macro. Seules les valeurs qui ont une combinaison sont proposées.
Une valeur donnée auparavant qui ne va pas avec la nouvelle cède : trois socles amènent USB, même
si USB était désactivé. La flèche à côté d'un champ retire la valeur donnée. Le *Centre
d'insertion* liste les préréglages d'une macro sous celle-ci et l'insère avec leurs valeurs.

**Composants** : une macro peut contenir d'autres macros. Une station de pompage a une
alimentation, une page par pompe et peut-être un chauffage :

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

`count`, `enable`, `values` et `structure` (les identifiants de structure `assignment`,
`function`, `installation`, `location`, `other` et `product`) sont des expressions sur les
paramètres de la macro ; `index` est le numéro du composant, à partir de 1. Un composant ne
connaît que les valeurs qu'il reçoit, et prend de la macro qui l'entoure les identifiants de
structure qu'il ne fixe pas. `macro` peut aussi être `{name}`, le choix d'un paramètre du type
`macro`, qui liste les macros possibles. Un composant est une macro d'une page entière, ou une macro
sans dessin qui ne fait qu'en contenir d'autres.

`define_macro` prend aussi les `components`. Donnez-lui la bibliothèque qui contient leurs
macros ; elle refuse les macros et paramètres inconnus, et une macro qui se contient
elle-même, aussi à travers d'autres. `show_component_tree` (`macro`, `name`, `values`) liste
ce que la macro contient avec ces valeurs : chaque composant avec son chemin (`pump[2]`), sa
macro, ses valeurs, ses identifiants de structure et son état. Celui dont une règle échoue est
un `error` avec la raison, et les autres sont tout de même résolus ; une macro de plus de
1 000 composants est refusée. Insérer la macro insère son propre dessin sans les composants.

Une **configuration** est une telle macro avec ses valeurs, gardée dans le projet.
`create_config_instance` (`name`, `macro`, `library`, `values`, `structure`, `section`) en
crée une et enregistre dans le projet chaque macro qu'elle peut contenir, aussi celles
qu'une autre valeur choisirait ; elle est ainsi résolue également sur un ordinateur sans la
bibliothèque de macros. `structure` donne les identifiants de structure autour de tous ses
composants. `set_config_values` modifie les valeurs, les identifiants de structure et la
section ; les valeurs sont vérifiées comme à l'insertion d'une macro. `pin_component` décide
pour un composant, quoi que dise sa règle : `on`, `off` (avec tout ce qui est dessous) ou
`detached` (sa page est à vous). `list_config_instances` liste les configurations avec leurs
erreurs, `show_component_tree` avec `instance` en montre une en entier, et
`delete_config_instance` la supprime. `update_macro` reprend dans le projet une version plus
récente d'une de leurs macros. La vérification des données du projet nomme une macro
manquante, un composant fixé qui n'existe plus et une page dont la configuration n'existe
plus.

`generate_configuration` (`instance`) insère une page pour chaque composant dont la macro est
une page, dans leur ordre, avec leurs identifiants de structure et dans la section de la
configuration. Après une modification, une nouvelle exécution fait suivre les pages, en une
seule étape d'annulation : elle insère ce qui manque, modifie sur place une page dont les
valeurs, la macro ou les identifiants de structure ont changé, avec ses repères et les fils
qui mènent ailleurs, et supprime une page dont le composant n'existe plus ou est désactivé,
avec les appareils et câbles qu'elle seule avait. Ce que vous avez dessiné sur une page reste
quand elle change. Un symbole, un texte ou la description de la page que vous avez modifié ou
supprimé reste ainsi tandis que le reste de la page suit, et chaque exécution le liste. Une page
reste entièrement telle quelle et est listée avec la raison quand vous avez modifié un fil, un
graphique ou l'appareil auquel appartient un symbole, quand le nouveau dessin n'a pas un symbole
ou un texte que vous avez modifié ou le raccorderait autrement, quand elle est validée ou
désactivée par une option de projet, quand un point de connexion câblé disparaîtrait, ou quand
elle serait supprimée et contient quelque chose que vous avez dessiné ou modifié. Avec `dry_run`,
la commande liste seulement ce qu'une exécution ferait.

Vous décidez pour chaque entrée de la liste. `replace` de `generate_configuration` nomme ce qui
doit redevenir tel que généré : les ID de pages, de symboles et de textes, ou les entrées telles
que listées. L'exécution écrase alors vos modifications et liste dans `replaced` ce qu'il y
avait ; une page nommée entière retrouve tout ce qui y a été modifié, fils et graphiques compris,
et une page dont le composant n'existe plus est supprimée avec ce que vous y avez dessiné,
sauf si elle a aussi des commentaires, des dessins de référence ou quelque chose que vous avez
retiré de l'ensemble généré. Une
page validée, et une page où un fil que vous avez dessiné perdrait son point de connexion,
restent quand même et sont listées avec la raison. `detach_generated` (`objects`, nommés de la
même façon) fait l'inverse : un symbole, un texte, une description ou une page est à vous
désormais, et aucune exécution ne le liste, ne le modifie ni ne le redessine. Le composant d'une
telle page est fixé à `detached`.

Le contrôle *Pages des configurations*
trouve les configurations dont les pages sont obsolètes et les règles en erreur. Numéroter n'est pas une telle modification, et
les identifiants de structure que vous avez changés restent tandis que le reste suit. Les
données d'un appareil ou d'un câble que vous avez modifiées restent aussi. Un composant en erreur est listé et les autres sont générés. Une page que vous supprimez
revient à l'exécution suivante ; fixez son composant à `off` pour l'omettre. `made_by` donne
la configuration et le chemin du composant d'une telle page, de ses éléments et de ses
appareils. `delete_config_instance` a besoin de `pages` quand il y a des pages générées :
`keep` en fait des pages à vous, `delete` les supprime sauf celles des composants fixés à
`detached`.

**Dans l'éditeur**, la carte *Configurations* du configurateur (*Données de projet ›
Configurateur…*) fait de même. Choisissez une macro à composants, de la bibliothèque de macros
ou du projet, et *Nouvelle configuration*. Ses paramètres sont des champs, et chaque composant a
un interrupteur qui le fixe à actif ou inactif ; la flèche à côté laisse de nouveau décider sa
règle. *Afficher le plan* liste les pages que *Générer* insérerait, modifierait et supprimerait,
et ce qui reste avec la raison : *Remplacer* génère et écrase ce qui y a été modifié à la main,
*Me l'approprier* le retire de ce qui est généré. Chacune de ces actions est une étape
d'annulation. Les pages verrouillées par un autre utilisateur d'un projet partagé restent telles
quelles. Le projet d'exemple *20 · Station de pompage issue d'une configuration*
(`configured_pump_station`) le montre.

**Macros EPLAN** : un fichier de macro de fenêtre (`.ema`, `.ems`) ouvert dans la
bibliothèque de symboles, ou lu avec `import_ema`, donne une macro par type de
représentation. Ses variantes A, B, … sont les valeurs de `variant`. Un objet à espaces
réservés devient un paramètre qui choisit son jeu de valeurs, et un paramètre par variable ;
les jeux de valeurs sont les combinaisons et aussi les préréglages, et le jeu enregistré est
la valeur par défaut. Ce qu'il affecte devient des liaisons : texte de fonction, lieu de
montage, caractéristiques techniques et premier numéro d'article d'une fonction, textes
libres et tout texte qui montre une propriété affectée. Les autres affectations figurent
parmi les avertissements de la variante et gardent la valeur enregistrée. Les canaux d'une
carte API restent des symboles, qui trouvent leur carte au placement.

## Configurateur

**Configurateur** (*Données de projet › Configurateur…*) : des options avec leurs choix
(par exemple `STARTER` = DOL / SD) et des règles qui insèrent une macro d'une page entière dans une
variante avec des valeurs d'espaces réservés (`NAME=Pump; POWER={POWER}`) quand leur
condition est remplie (`STARTER=DOL & LINE!=2`, `LINE=1|2`). *Générer les pages* garde
une page générée, avec ce qui y a été modifié, tant que sa règle donne la même macro, la même
variante et les mêmes valeurs et que la macro est la même dans la bibliothèque ; les autres
sont remplacées, et celles qu'aucune règle ne demande plus supprimées (les pages générées sont
marquées dans les propriétés de la page, à désactiver pour en garder une) ; les valeurs des options remplissent les espaces réservés `{OPTION}` ;
les problèmes (macro, variante ou option inconnue) l'arrêtent.

Chaque règle a une clé (`get_configuration`) qui reste quand d'autres règles sont ajoutées ou
supprimées. Une page générée et ses éléments nomment leur règle : la commande `made_by` donne
la règle d'une page (`page`), d'un élément (`id`) ou d'un appareil (`device`), ou tout ce
qu'une règle a généré (`rule`). La copie d'une telle page est une page à vous.

`convert_configurator` (`library`, `name`) fait du configurateur une configuration (ci-dessus),
en une seule étape d'annulation : une option devient un paramètre, une règle un composant avec
la clé de la règle, sa condition le `enable` de ce composant. Les pages générées restent telles
quelles, avec tout ce qui y a été dessiné ou modifié, et appartiennent à la configuration ;
`generate_configuration` n'a ensuite rien à faire, sauf si *Générer les pages* avait eu quelque
chose à faire. Une option dont le nom n'est pas un mot du langage de format en reçoit un
nouveau (`STARTER` devient `starter`), que la réponse liste. Les options que lit la condition
d'une option de projet restent à côté des paramètres ; elles ne modifient plus les pages. Rien
n'est converti, et les raisons sont nommées, quand une macro manque, quand une page
générée est validée ou ne nomme pas sa règle, ou quand une règle ou une option signifierait
autre chose dans une configuration (par exemple une valeur avec des accolades).
Le bouton *Convertir en configuration* sous les règles le fait avec la bibliothèque de macros de l'éditeur.

## Édition en tableaux

Faites glisser les séparations pour redimensionner les colonnes. Cliquez sur un en-tête
pour trier dans l'ordre croissant ou décroissant (nombres par valeur, repères dans l'ordre
naturel) ; double-cliquez sur l'en-tête ou sa séparation pour ajuster la colonne au contenu.
**Ajuster à la largeur** répartit la largeur disponible, automatiquement à la première
ouverture sans largeurs enregistrées. Les largeurs sont mémorisées par tableau sur cet
ordinateur. L'en-tête reste visible pendant le défilement ; seuls les rangs visibles
sont dessinés. Le tri modifie la vue, pas les données du projet.

**Édition en tableaux** (*Données de projet › Modifier dans un tableau…*) : appareils
(repère, texte de fonction, description, article), liaisons (numéro de fil, couleur,
section, câble, conducteur), bornes (bornier, numéro, texte de fonction) et le rapport de
vérification (les résultats, une ligne par circuit ; ses données et l'examen visuel, une
ligne par valeur) sous forme de lignes ; filtrer, modifier les cellules sur place
(avec les éditeurs que des plugins ont pour la propriété d'une colonne, voir [Éditeurs de propriétés](../plugins.md#éditeurs-de-propriétés)),
remplir une colonne ou rechercher et remplacer dans les lignes filtrées ; export / import
CSV pour les modifications dans un tableur (lignes par clé, seules les cellules modifiées
sont appliquées ;
les lignes ajoutées sans clé créent de nouveaux objets, voir plus bas ; un tableau qui ne
peut pas en créer les nomme et ne les reprend pas) ; les lignes sur des pages validées restent inchangées. Renommer un
appareil entraîne ses données de bornier, de connecteur et de carte API.
Les articles du projet sont un tableau à part : textes, numéros, prix, valeurs électriques, dimensions et poids.
L'aller-retour fonctionne aussi avec des fichiers **Excel** (`.xlsx` : exporter,
modifier, importer), et sans l'éditeur : `table_get --table devices --path devices.xlsx`
écrit un tableau, `table_import` applique le fichier modifié (CSV ou Excel, reconnu à son
contenu). Une **nouvelle ligne** crée un nouvel objet : une ligne sans clé, ou une ligne copiée
avec un nouveau repère, nom ou numéro, devient un appareil sans symbole (il reste dans le
tableau et peut être placé plus tard), un câble, une page après la page de la ligne
précédente ou un article, avec les valeurs de ses cellules ; une ligne dont l'objet a été
supprimé entre-temps est signalée et non appliquée. Le tout est une seule étape d'annulation.
Les tableaux de rapport s'exportent comme classeurs Excel depuis la
fenêtre Rapports et avec `report --format xlsx --path …` (ligne d'en-tête en gras et
figée avec filtre, nombres comme nombres, codes tels que `007` conservés comme texte).
