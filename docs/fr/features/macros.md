# Macros, configurateur et édition en tableaux

Réutilisation de circuits sous forme de macros avec variantes et espaces réservés, pages générées par le configurateur, et modifications en masse dans des tableaux et des tableurs.

## Macros

Enregistrez une sélection (macro de fenêtre) ou une page entière (macro de page) dans
une bibliothèque de macros (enregistrée avec l'application, import / export JSON). Les
macros de fenêtre se placent à la souris (aperçu fantôme, les appareils reçoivent de
nouveaux repères), les macros de page insèrent une page.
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
variante lors de l'insertion. **Boîtes de macro** : les macros de fenêtre placées
retiennent leur macro, leur variante, les valeurs des espaces réservés et leurs éléments
(cadre en pointillé à l'écran, *Affichage › Boîtes de macro*) ;
*Macros › Boîtes de macro › Mettre à jour les macros modifiées* remplace le contenu des
boîtes dont la macro a changé dans la bibliothèque, une boîte modifiée sur la page est
réenregistrée dans la bibliothèque (commande `list_macro_boxes`, outil
`update_macro_boxes`). Le bouton à côté d'une boîte modifiée met à jour chaque placement
de cette seule macro ; la commande `update_macro` (JSON de macro ou de bibliothèque,
`name`) et `update_macro_boxes` avec `name` font de même en une étape d'annulation et
répondent avec les pages modifiées (`pages`). Chaque placement conserve ses repères et
les valeurs de ses espaces réservés.

**Le volet Macros** (*Affichage › Panneaux › Données de base › Macros*) contient la
bibliothèque de macros. **Filtre…** trouve les macros par leur nom ; l'arborescence les
groupe par catégorie, un dossier par niveau (`Motors / Star-delta`), les macros sans
catégorie sous **(sans catégorie)**. **Enregistrer la sélection comme macro…** et
**Enregistrer la page comme macro…** enregistrent depuis la page ouverte,
**Bibliothèque** exporte la bibliothèque en JSON et importe des macros, et **Boîtes de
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
variante (`variant`) avec les valeurs des espaces réservés (`values`) : une macro de
fenêtre est placée en `x` / `y` comme boîte de macro, une macro de page devient une
nouvelle page après `page`. Sans fichier, `make_macro` renvoie une macro en JSON et
`insert_macro` la prend, ou une bibliothèque, sous forme de texte.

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

## Configurateur

**Configurateur** (*Données de projet › Configurateur…*) : des options avec leurs choix
(par exemple `STARTER` = DOL / SD) et des règles qui insèrent une macro de page dans une
variante avec des valeurs d'espaces réservés (`NAME=Pump; POWER={POWER}`) quand leur
condition est remplie (`STARTER=DOL & LINE!=2`, `LINE=1|2`). *Générer les pages* remplace
les pages générées auparavant (marquées dans les propriétés de la page, à désactiver pour
en garder une) ; les valeurs des options remplissent les espaces réservés `{OPTION}` ;
les problèmes (macro, variante ou option inconnue) l'arrêtent.

## Édition en tableaux

**Édition en tableaux** (*Données de projet › Modifier dans un tableau…*) : appareils
(repère, texte de fonction, description, article), liaisons (numéro de fil, couleur,
section, câble, conducteur), bornes (bornier, numéro, texte de fonction) et le rapport de
vérification (les résultats, une ligne par circuit ; ses données et l'examen visuel, une
ligne par valeur) sous forme de lignes ; filtrer, modifier les cellules sur place,
remplir une colonne ou rechercher et remplacer dans les lignes filtrées ; export / import
CSV pour les modifications dans un tableur (lignes par clé, seules les cellules modifiées
sont appliquées) ; les lignes sur des pages validées restent inchangées. Renommer un
appareil entraîne ses données de bornier, de connecteur et de carte API.
L'aller-retour fonctionne aussi avec des fichiers **Excel** (`.xlsx` : exporter,
modifier, importer), et sans l'éditeur : `table_get --table devices --path devices.xlsx`
écrit un tableau, `table_import` applique le fichier modifié (CSV ou Excel, reconnu à son
contenu) ; les tableaux de rapport s'exportent comme classeurs Excel depuis la
fenêtre Rapports et avec `report --format xlsx --path …` (ligne d'en-tête en gras et
figée avec filtre, nombres comme nombres, codes tels que `007` conservés comme texte).
