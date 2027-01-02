# Rapports, formulaires et contrôle du projet

Les rapports en fenêtres, en CSV / Excel ou en pages de rapport dynamiques, les cartouches et les formulaires de rapport (aussi graphiques et dessinés soi-même), et le contrôle du projet avec sa gestion des messages.

## Rapports

Table des matières, liste des appareils, nomenclature (avec articles et prix),
plan de bornes, liste des liaisons, liste d'affectation API, vue d'ensemble des
potentiels, vue d'ensemble des câbles, schéma de câbles – dans une fenêtre,
en export CSV, ou insérés comme pages de rapport dynamiques.

Le filtre du panneau *Rapports* trouve un rapport par son titre, son nom ou les
normes qu'il suit, sans tenir compte de la casse, des espaces et des tirets :
`VDE 0100 600`, `0100-600` ou `IEC 60364-6` trouvent les trois rapports de vérification,
`ISO 13849` les fonctions de sécurité, `60909` le rapport de court-circuit
(`list_reports` avec `search` sur la ligne de commande).

La liste des appareils et la légende de l'armoire montrent le fabricant, le numéro de
type et la référence de commande des articles d'un appareil (colonnes *Fabricant*,
*Numéro de type*, *Référence de commande*, affichées quand un article listé a une
valeur). Un appareil à plusieurs articles a une ligne par article : ses propres valeurs
dans la première ligne, le repère de l'appareil dans chaque ligne, afin que filtres et
tri gardent les articles avec leur appareil ; un formulaire de rapport avec
*Laisser vides les valeurs répétées de la première colonne* ne montre le repère qu'une fois.

**Identifiants de structure, totaux des câbles et des goulottes** : la *Vue d'ensemble
des identifiants de structure* liste chaque identifiant de la gestion des identificateurs
de structure et chaque code des aspects de page (`=POWER`, `+CAB1`, `&EFS` …) avec sa
description et le nombre de pages et d'appareils qui le portent, les niveaux de
l'arborescence des pages d'abord : la légende en tête de la documentation. *Totaux des
câbles par type* additionne les longueurs de câble par article (les câbles sans article
par type, âmes et section) avec une ligne de total ; les câbles sans longueur ajoutent
`+ ?`. Il nomme le câble le plus long et, pour un article avec `Stock length: 70 m` dans ses
données, les tourets à commander : aucun câble n'est fait de deux morceaux, trois câbles de 40 m
demandent donc trois tourets de 70 m. *Totaux des goulottes et rails (barres)* additionne les longueurs de coupe des
goulottes et des rails de montage de toutes les enveloppes par article et donne les
barres à commander : de la longueur dans les données de l'article
`Stock length: 2000 mm`, sinon de la longueur d'un article vendu à la pièce, sinon de la
règle d'implantation *Longueur de stock* ; les morceaux sont coupés dans les barres les
plus longs d'abord, un morceau plus long qu'une barre prend des barres entières. Avec la
règle d'implantation *Systèmes de barres dans les totaux des goulottes et rails*
(`panel_rules --busbars_in_totals true`), les systèmes de barres y figurent aussi. En dessous viennent les chemins
de câbles, échelles et conduits du plan d'installation : 7,3 m d'un chemin avec `Stock length: 3 m`
dans ses données font trois pièces, que la nomenclature compte aussi si l'article est vendu à la pièce. Un support
sans cette donnée n'a pas de nombre de pièces, et la nomenclature donne ses mètres. Les
formulaires de rapport les filtrent selon n'importe quelle colonne, p. ex. un aspect
(`report --kind structure_overview`, `cable_totals`, `ducts_rails_totals` sur la ligne
de commande).

**Plan de bornes par point de raccordement** : *Plan de bornes par point de raccordement* (`terminal_points`) a une ligne
pour chaque paire d'un point externe et d'un point interne d'une borne, donc deux pour une borne à quatre points. Chaque
ligne nomme les deux points, ce qui y est raccordé et le câble avec le conducteur. Un point sans désignation porte son
numéro, un point sans raccordement n'a pas de cible. Un pont n'est pas une cible : son numéro figure sur la première ligne de
la borne. Une borne dessinée en plusieurs parties a les points de toutes ses parties. Un bornier laissé hors du plan de bornes l'est aussi ici.

**Nomenclature et vues d'ensemble des connecteurs, fabricants, symboles, formulaires, cadres
et options** : la *Nomenclature (par appareil)* (`device_parts_list`) a une ligne pour chaque
article auprès de l'appareil qui l'utilise, les composants d'un ensemble en dessous : les
lignes que la nomenclature additionne. La *Vue d'ensemble des connecteurs*
(`plug_overview`) liste les connecteurs avec leurs broches, celles raccordées et inutilisées,
la contrepartie et les articles. *Fabricants et fournisseurs* (`part_companies`) nomme les
sociétés des articles utilisés avec leurs numéros d'article ; les articles sans société
viennent en dernier avec un nom vide. La *Vue d'ensemble des symboles*
(`symbol_overview`), la *Documentation des formulaires* (`forms_overview`), la
*Documentation des cadres* (`frame_overview`) et la *Vue d'ensemble des options du projet*
(`options_overview`) listent ce avec quoi le projet est dessiné et les pages concernées.

**Suivi des connexions** : *Suivi des connexions* (`connection_tracking`) liste les connexions dans l'ordre où on les suit
d'appareil en appareil, à travers les bornes, les connecteurs accouplés, les pôles et les contacts (ouverts ou fermés) :
chemin, étape, les deux points de raccordement, potentiel, numéro de fil, câble, conducteur et page. Chaque connexion est
sur un seul chemin. Là où un chemin se divise, la première branche continue et chacune des autres est un chemin à part ;
une boucle s'arrête là où elle se ferme. Un filtre du formulaire de rapport sur *Chemin de connexion* ou *Potentiel* en montre un.

**Vues d'ensemble des ensembles et des cartes API** : la *Vue d'ensemble des ensembles* (`assembly_overview`) liste les
ensembles utilisés avec leurs composants à toute profondeur : combien en a un ensemble et combien il en faut au projet.
La *Vue d'ensemble des cartes API* (`plc_card_overview`) liste les cartes par station, châssis et emplacement avec leur
article, les entrées et sorties dessinées et les octets qu'elles occupent dans l'image du processus. La *Page de titre* (`title_page`)
liste les données du projet lui-même : ses propriétés qui ont une valeur (nom, client, installation, réseau, nombre de
pages …) et les vôtres, sans les réglages. La page de garde dessinée reste un type de page à part. *Macros placées* (`placed_macros`)
liste les macros de fenêtre des pages avec leur variante et les valeurs de leurs espaces réservés ; la description et le
jeu de valeurs ne sont indiqués que pour les macros que le projet conserve (celles à paramètres), pour les autres, les
deux restent vides.

**Barres de cuivre** : le rapport *Barres de cuivre* (`copper_bars`) liste les barres de
cuivre pliées et percées de l'implantation (`add_copper_bar`) avec leur profil, leur
nombre, leur longueur développée, le nombre de pliages, de trous et de trous oblongs, et
leurs problèmes. Sur une page de rapport, c'est un dessin pour l'atelier, deux barres par
page : pour chaque barre son développé avec le contour, les lignes de pliage, les trous
et trous oblongs avec leurs tailles, cotés depuis le début de la barre et depuis son bord
inférieur, la forme pliée avec la longueur extérieure de chaque segment, et les pliages avec leur angle, leur sens (vers le haut ou le
bas, sur chant vers le bord supérieur ou inférieur), leur rayon et leur position dans
l'ordre où ils sont faits ; un formulaire de rapport sans *graphic* montre la liste à la
place. La page figure dans les exports PDF et DXF comme toute page de rapport. Pour l'atelier
qui coupe et plie les barres, l'export `copper_bar_dxf` écrit le développé d'une barre à
l'échelle 1:1 (`bar` : son nom ou son ID) et `copper_bar_dxf_zip` ceux de toutes les barres ou
d'une armoire (`enclosure`). Le contour, les trous et les trous oblongs sont sur les calques que
`nc_dxf_settings` donne au contour, aux perçages et aux découpes des tôles (`{face}` est `BAR`),
les lignes de pliage sur le calque `BEND` avec leur numéro, leur angle et leur rayon intérieur.

Un câble vendu au mètre a besoin d'une longueur positive pour sa quantité de matériel.
Une longueur manquante est montrée par `?` ; si d'autres câbles de cet article ont des
longueurs, la ligne montre la quantité connue plus `?`. Les prix et la somme du rapport
indiquent aussi la part inconnue. La vérification des câbles nomme chaque câble au mètre
qui a besoin d'une longueur.
Un câble compté à la pièce garde sa quantité d'une pièce quand aucune longueur n'est
fournie.

Les articles de câble peuvent fournir `Outer diameter: 6.3 mm` dans leurs données
techniques. Sélectionner l'article applique cette dimension au cheminement ; un article
sans dimension valide revient à l'estimation d'après ses conducteurs et sa section.
`apply_cable_part` expose la même opération de catalogue par le registre de commandes
partagé.
Le sélecteur de câbles inclut les articles locaux du projet ainsi que le catalogue
configuré ; les métadonnées et les classifications locales priment pour les numéros
d'article répétés.
`list_cable_parts` expose les choix du projet et les choix intégrés aux plugins et à la
CLI/MCP.

**Vue d'ensemble des tableaux de distribution** (rapport *Vue d'ensemble des tableaux
de distribution*, `board_overview`) : tableau par tableau – l'armoire où un appareil
est placé, sinon l'emplacement de son repère (`+UV1`) – chaque appareil de protection
alimenté par le réseau, chaque dispositif différentiel et parafoudre, les interrupteurs
principaux et interrupteurs sur le réseau du tableau, en arbre : chaque appareil sous
celui qui l'alimente dans le même tableau (les disjoncteurs sous leur interrupteur
différentiel), dans l'ordre du schéma, pour voir ce que coupe l'ouverture d'un
dispositif différentiel ; sur la page, dessiné avec des lignes de branche en branche,
les repères juste après les lignes. Un appareil placé dans aucune armoire appartient au tableau des appareils de
même fonction et de même emplacement qui y sont. Chaque ligne donne le type d'appareil (disjoncteur, fusible,
disjoncteur-moteur, disjoncteur différentiel pour un disjoncteur avec fonction
différentielle dans son article ou avec la définition de fonction d'un disjoncteur
différentiel, même sur un symbole personnel, détecteur d'arc électrique (DDA) par les données techniques
`Arc fault detection: yes` de son article (p. ex. `GEN.AFDD-MCB-1PN-B16`, un disjoncteur
avec détection d'arc ; `no` l'emporte sur la description) ou, pour les articles sans
elles, `AFDD` / `arc fault` dans la description ou les données techniques, interrupteur différentiel, parafoudre, interrupteur
principal, interrupteur), le type (`B 16 A`, `40 A RCD 30 mA`, le *Type de
parafoudre*), les phases, le dispositif différentiel qui le protège, le texte de
fonction (*Réserve* lorsque rien n'est raccordé en aval ; sans texte, ce qu'il
alimente : `Prise de courant: -XD1 – -XD5`), les salles de son circuit, les câbles qui
quittent le tableau avec leur type et l'endroit où il est dessiné (un clic dans le
volet *Rapports* y mène). Dans les propriétés de l'appareil (onglet *Données*), *Vue
d'ensemble des tableaux de distribution* ajoute avec *Afficher* tout autre appareil
manœuvré dans un tableau (p. ex. une minuterie d'escalier) et en retire un avec
*Masquer* ; avec *Automatique*, l'article décide : ses données techniques
`Distribution board overview: Show` ou `Hide`, sinon ses fonctions (appareils de
protection, différentiels et parafoudres, interrupteurs sur l'arrivée d'un tableau).

**Pages de rapport** (*Propriétés de la page* d'une page de rapport,
`set_report_page`) : les groupes affichés – tableaux, borniers, câbles … de la première
colonne, cochés un à un ou par un motif (`+UV1`, `-X*`) –, les colonnes affichées (une
case par colonne), les aspects des repères (*Repères affichés* : repère complet,
emplacement et appareil …), l'arbre d'un rapport qui en a un (*En arbre*) et la forme graphique ou le tableau ; ces réglages sont propres à la page, aussi sur les
pages d'un bloc de rapports. *Forme* vient en premier : avec le graphique, seules les
colonnes qu'il peut omettre sont proposées (dans le plan de bornes, le potentiel, le
texte de fonction et l'emplacement), et celles masquées manquent
aussi dans le graphique. Les aspects choisis valent pour chaque repère d'appareil dans les
colonnes du rapport et dans le graphique, aussi avec un point de connexion (`-X1:3` pour
`=A1+CAB1-X1:3`) ; les groupes, les filtres et les liens suivent le repère complet, les textes
de fonction et ceux des étiquettes restent tels quels. Un rapport sans repère d'appareil
refuse `tag_parts`. Les textes trop longs pour leur colonne passent à la ligne
(jusqu'à trois lignes). *Continuer sur les pages suivantes*
(`continue_report_page`) ajoute après la page des pages pour les lignes qui ne tiennent
pas et les retire quand les lignes diminuent (la page devient un bloc de rapports qui
suit le projet) ; *Chaque groupe sur ses propres pages* donne à chaque tableau ou
bornier ses propres pages, à activer et désactiver dans les propriétés de n'importe
laquelle de ses pages (`set_report_page per_group= follow=`). Un tel bloc est mis à jour
après chaque modification, les autres blocs de rapports avec *Suit le projet* aussi. Ses
pages restent là où on les a déplacées (p. ex. la page d'un tableau dans la section de son étage) ; les nouvelles pages suivent la page qui les précède.

*Schéma de rapport* dans les propriétés d'un bornier, d'un connecteur, d'un câble ou d'un autre appareil
(`device.report_scheme`, `cable.report_scheme`) nomme un schéma de rapport propre : dans un bloc avec des pages par
groupe, les pages de cet appareil le prennent à la place du schéma du bloc, avec ses colonnes, ses lignes par page et son
titre. Le schéma du bloc reste quand le rapport n'a pas de schéma de ce nom ou quand celui-ci groupe les lignes selon une
autre colonne.

**Noms, descriptions et structure des pages d'un bloc** : *Numéroter les pages à chaque
génération* continue le compte depuis la dernière page avant le bloc : *Décalage* est la
distance à celle-ci et *Multiple suivant de* arrondit vers le haut (la page 12 avec 5 et 10
donne 20), pour la première page ou, avec *Décalage pour chaque groupe*, pour chaque bornier,
connecteur ou câble ; les autres pages d'un groupe prennent les numéros suivants ou
deviennent des sous-pages (`20.1`). Sans cela, les pages gardent leur nom. La *Description
de la page* prend les paramètres `{report}`, `{group}`, `{from}` et `{to}` (le groupe de la
première et de la dernière ligne de la page), `{page}`, `{pages}` et les colonnes du rapport
par leur en-tête, comme dans la première ligne : `{report} {from} – {to}`. *Pages dans la
structure de leur groupe* place le plan de bornes de `=A1+CAB1-X1` en `=A1+CAB1` ; un repère
sans structure reste à celle du bloc. La commande est `set_report_block` avec
`description`, `own_structure` et `numbering`.

**Blocs valables pour certains projets** : la *Condition* d'un bloc de rapport est un format du
projet (`project.name = "Line 1"`, toute propriété du projet). Un bloc dont la condition
n'est pas vraie n'a pas de pages ; un projet modèle peut ainsi contenir deux pages de garde
ou nomenclatures, et chaque projet génère celle de son client ou de sa norme. Une condition
qui échoue arrête la génération avec sa raison et laisse les pages telles quelles.
`generate_report_blocks kind=terminal_diagram` génère à nouveau tous les blocs d'un rapport.

**Blocs de rapports par niveau de structure** : la fonction (`=`) et l'emplacement (`+`)
qu'un bloc de rapports donne à ses pages le placent dans la structure. `list_report_tree`
liste les blocs en arbre par ces niveaux (d'abord les niveaux de fonction, `=A1` au-dessus
de `=A1.P2`, puis les emplacements, dans l'ordre de la gestion de structure) avec leurs
pages ; les pages fixes sont marquées `frozen`, celles issues d'un autre projet et celles
détachées se placent au niveau de leur propre structure.
`update_report_level` génère à nouveau les pages des blocs d'un niveau et des niveaux
inférieurs (`--function A1` : `=A1` et `=A1.P2`, pas `=A10` ; `--location` le
restreint, aucun des deux : tout le projet) ; les autres blocs gardent leurs pages et
les pages fixes restent telles quelles. `delete_report_level` supprime les blocs d'un
niveau avec les pages qu'ils ont générées (`remove_report_block` retire un bloc et garde
ses pages) ; une page verrouillée ou protégée l'empêche. Chacune est une étape
d'annulation. Le volet *Blocs de rapports* montre le même arbre, un bloc avec le nombre
de ses pages et de ses pages figées, et chaque niveau a des boutons pour générer à
nouveau ses blocs et pour les supprimer.

**Pages d'un bloc de rapports** : un bloc et ses pages sont liés par un identifiant caché ; un
bloc peut donc être renommé, et un autre prendre son ancien nom, sans qu'une page change de bloc.
Les pages figées restent même sans lignes, et un projet garde
sa dernière page. *Lignes minimales d'un groupe* (`group_rows=`) sert à plusieurs groupes sur une
page : un groupe qui commencerait au bas d'une page avec moins de lignes commence sur la
suivante ; un groupe plus long qu'une page continue sur les pages qui suivent.

**Périmé et figé** : un bloc de rapports garde une empreinte du rapport dont ses pages ont
été générées. Quand le rapport a changé depuis, le volet montre le bloc comme *Périmé*, et
`list_report_blocks` et `list_report_tree` comme `out_of_date`, jusqu'à ce qu'il soit généré
à nouveau (`null` : son rapport n'est pas disponible). La génération est une étape
d'annulation : les pages qui conviennent encore gardent leur identité, leur nom et leur
place, d'autres sont ajoutées ou retirées, et un rapport inchangé ne donne aucune étape. Les
pages dessinent les lignes dans leur état actuel même quand le bloc est périmé ; seuls les
sauts de page sont les anciens. *Figé* (`set_report_block name= frozen=true`) garde les pages
d'un bloc telles qu'elles sont maintenant : elles ne changent plus avec le projet et aucune
commande ne les génère à nouveau, jusqu'à ce que le bloc soit libéré. Un bloc qui suit le
projet n'est périmé que si ses pages ne peuvent pas suivre.
`generate_report_blocks out_of_date=true` ne génère que les blocs périmés et nomme ceux qu'il
laisse parce qu'une de leurs pages est verrouillée ou protégée ; en dernière étape d'un lot, il met
les rapports à jour dans l'étape d'annulation du lot. *Détacher les pages*
(`detach_report_pages name=`) fait des pages d'un bloc figé des pages indépendantes qui gardent
leur contenu : le bloc n'en a plus jusqu'à ce qu'il soit libéré et généré.
Le réglage *Générer à nouveau les blocs de rapports périmés après un lot*
(`project.regenerate_report_blocks`, désactivé par défaut) le fait à la fin de chaque lot de
commandes : `batch`, `run_code`, un script enregistré et chaque projet de `run_script`, dans
l'étape d'annulation du lot et dans la langue des pages. Les pages de rapport supprimées dans
le lot reviennent, et un bloc jamais généré reçoit ses pages. Un bloc avec une page
verrouillée ou protégée reste périmé et est nommé, une fois par raison.
Quand un plugin répond au lot par une modification à lui, les blocs sont générés après elle,
dans l'étape d'annulation de sa dernière réponse. Dans l'éditeur, les pages viennent dès que
l'analyse est prête ; après une modification ou une annulation avant cela, les blocs restent périmés.
Avec des pages pour chaque groupe, un
rapport sans lignes n'a pas de page, sauf si le bloc en garde une (*Une page sans lignes tant
qu'aucun groupe n'en a*, `set_report_block name= empty_page=true`) : cette page garde son identité,
son nom et sa place quand le premier groupe arrive et quand le dernier disparaît ; seule sa
description est écrite à nouveau chaque fois.

## Formulaires

**Nouvelle page quand une valeur change** : chaque colonne choisie sous *Nouvelle page* commence une nouvelle page du rapport
là où sa valeur diffère de celle de la ligne au-dessus. Triez les lignes d'après la colonne
pour que les pages d'une valeur se suivent. Dans
`set_report_scheme` et `set_report_form` (formulaire standard) : `new_page`.

Les cartouches sont des listes de lignes, de rectangles, de textes avec des espaces
réservés (`{project}`, `{page}`, `{sheet}`, `{page.previous}` / `{page.next}`,
`{rev.date}`, tableaux de révisions avec `{rev.1.name}`, `{rev.2.name}` …, propriétés
utilisateur `{prop:Name}` …) et d'images, modifiées dans l'éditeur de cartouches et
partagées sous forme de fichiers ; un par projet avec un remplacement par page
(intégrés : Standard, Compact, None). Les textes peuvent être en gras, en italique et
pivotés (par exemple de 90° pour des textes allant vers le haut) et avoir un facteur de
largeur (0,8 : l'écriture étroite des cartouches de CAO) ; une largeur maximale réduit les
valeurs plus longues, mesurées avec les largeurs des lettres telles que les exports PDF et
SVG les dessinent. Un cartouche peut être lu dans un dessin DXF ou DWG
(`title_block_from_dxf` avec le contenu d'un fichier DXF, `title_block_from_file` en
ligne de commande) : les lignes (avec leurs épaisseurs), polylignes et textes
(alignement, hauteur, facteur de largeur) d'un bloc ou du dessin dans un rectangle, les
lignes qui le dépassent coupées à ses bords, les attributs comme les espaces réservés
donnés pour leurs étiquettes (`DRAWINGTITLE1={page.description}`), les blocs imbriqués
décomposés, les calques non tracés omis. Un rectangle moins haut que la zone du
cartouche se place en bas à droite de celle-ci ; un plus haut demande sa hauteur comme
hauteur du cartouche du cadre (`set_frame title_height=…`).
**Cartouches en SVG :** *Exporter… › Le cartouche sélectionné en dessin SVG* écrit le cartouche affiché pour les programmes de dessin, ses images dans le fichier.
*Importer…* le relit avec ses conditions et ses espaces réservés (`{page.description}`) et prend ce qui y a été modifié ou ajouté ;
il n'a pas de repères. `title_block_to_file` et `title_block_from_file` font de même pour les fichiers en `.svg`.
**Cartouches en dessins :** *Formulaires et cadres › Cartouches › Exporter…* écrit le cartouche
affiché en dessin DXF ou DWG à modifier dans un logiciel de CAO, et *Importer…* le relit, même avec
votre propre cartouche placé dedans (`title_block_to_file` et `title_block_from_file` en ligne de
commande). Un espace réservé est un texte tel que `<page.description>`, un code QR un carré avec le
texte `QR: <page.document>` et une image PNG ou JPEG un fichier à côté du dessin ou, dans un dessin
d'un seul fichier, un cadre avec `IMAGE: logo.png`. Ce qu'aucun objet d'un dessin ne contient, comme
les conditions, est gardé dans des champs masqués : les éléments inchangés ou déplacés le
conservent, de même que les lignes, rectangles et zones redimensionnés. Une hachure pleine devient
une **zone remplie**, un élément avec un contour, des trous et une couleur ; les hachures à motif
sont omises et signalées. L'export propose des repères, qui ne sont jamais relus, sur des calques
verrouillés et non tracés : le cadre de la page avec une liste des espaces réservés (`OEC_HELP`) et
les points de la grille (`OEC_GRID`). Si un cartouche du projet est affiché, l'import demande s'il
faut le remplacer ou en ajouter un nouveau.
Un élément image garde
sa propre image (PNG, JPEG, par exemple le logo de l'entreprise, qui voyage avec le
fichier de cartouche) ou montre le logo du projet de *Propriétés du projet › Logo* (par
exemple celui du client, différent dans chaque projet), ajusté dans son rectangle avec
son rapport d'aspect ; la page de garde montre le logo du projet au-dessus du nom du
projet ou à une place propre (*Propriétés du projet › Logo sur la page de garde*,
`set_cover_logo`). Les formulaires de rapport dessinés prennent les mêmes éléments.
Dans les deux éditeurs, un élément sélectionné montre des poignées : les rectangles et les
images se redimensionnent à leurs coins et aux milieux de leurs bords, les codes QR à leurs
coins (ils restent carrés), les lignes à leurs extrémités ; une poignée ronde fait pivoter
lignes et textes par pas de 15° (1° avec Alt enfoncé), et les propriétés prennent la
largeur et la hauteur des rectangles et des images et la longueur des lignes.
Chaque élément peut être limité aux pages de certains types (par exemple un champ
seulement sur les pages de rapport) ou à un espace réservé rempli (par exemple la
deuxième ligne d'un tableau de révisions seulement avec `{rev.2.name}`) ; les lignes, les
rectangles et les textes reçoivent leur propre couleur, les lignes et les rectangles des
pointillés. Les **codes QR** encodent un texte avec des espaces réservés (par exemple un
lien vers le projet dans la gestion documentaire avec `{project}` et `{page}`). Le
cartouche d'une page est le sien, sinon celui de son type de page (*Cartouche par type de
page*), de son cadre (par exemple un plus étroit pour l'A4 portrait), celui par défaut du
projet. Un cartouche d'une norme (*Normes* ci-dessous) est listé avec sa norme et ne peut
pas être modifié : copiez-le pour le modifier. `{rev.status}`,
`{rev.approved_by}` et `{rev.approved_date}` montrent l'état du circuit d'approbation des
révisions et qui a approuvé la dernière révision.
**Cadres de traçage** : ils fixent le papier, la distance du cadre au bord du papier (à
gauche et à droite, en haut et en bas séparément si besoin), les colonnes et les lignes
des renvois et leurs bandes, chacune avec sa taille (`strip`, `row_strip`), aussi répétées à droite de la zone de dessin et en dessous
(*Repères de lignes aussi à droite*, *Repères de colonnes aussi en bas* ; `set_frame` avec
`margin_y`, `right_strip`, `bottom_strip`). Un cadre pris dans une norme du projet
(*Normes* ci-dessous) est listé avec sa norme et ne peut pas être modifié : copiez-le pour
le modifier.
*Numérotation des colonnes* (`set_frame` avec `column_numbering`) recommence les colonnes
à chaque page (*Recommencer à chaque page*), les poursuit sur les pages du projet (*Sur tout le projet*) ou
sur les pages de la même structure (p. ex. *Sur la structure : Fonction* : les pages de
`=A1` se suivent, `=A2` recommence à 1). Les pages sans bandes, comme la page de garde,
n'ajoutent pas de colonnes, et les renvois nomment les colonnes que montrent les bandes.
Textes spéciaux du cadre : `{frame}`, `{frame.paper}`, `{frame.size}`, `{frame.columns}`,
`{frame.rows}`, `{frame.column.first}` et `{frame.column.last}` dans les cartouches ; les
textes d'un dessin de cadre remplissent tous les champs des cartouches et prennent aussi
`{frame.column}` et `{frame.row}`, la colonne et la ligne au niveau du texte.
**Tampon** : un grand texte en travers de chaque page qui suit le circuit d'approbation
des révisions, par exemple BROUILLON pendant qu'une révision est préparée, POUR
APPROBATION en relecture, rien (ou TEL QUE CONSTRUIT) une fois validée (*Formulaires ›
Cartouches › Tampon*, `set_stamp`).
**Bibliothèque de l'entreprise** : les cartouches, schémas de rapport, définitions de rapport et cadres propres
au projet sont publiés sur le serveur d'articles et chargés dans d'autres projets
(*Cartouches › Bibliothèque de l'entreprise*, `parts_company_forms` (`publish`) ; la
publication demande le droit de modifier les catalogues) ; les cadres, cartouches, schémas et définitions
de rapport qu'une norme du projet a sont écartés du chargement et cités. Les formulaires de rapport
choisissent les colonnes, leur ordre (commande `move_report_column` pour les rapports
intégrés), le titre et les lignes par page de rapport,
l'alignement de chaque colonne, les colonnes totalisées dans une ligne de total sous la
dernière ligne (avec l'unité de leurs valeurs) et une ligne sur deux ombrée.
**Les filtres d'un formulaire de rapport** gardent les lignes qui correspondent à tous. *Inversé* retourne un filtre : il
garde les lignes qui ne correspondent pas. La case devant un filtre le désactive sans le supprimer. Dans
`set_report_scheme` : `negated` et `inactive` d'un filtre.

**Titres, sous-totaux et report des sommes** : *Titres* d'un formulaire de rapport nomme les
colonnes dont la valeur figure dans un titre au-dessus de ses lignes, la première colonne à
l'extérieur ; les lignes sont triées d'après elles (la nomenclature par fabricant, la liste
des appareils par emplacement). *Sous-totaux* ajoute les sommes de la ligne de total sous
les lignes de chaque titre. *Reporter les sommes sur la page suivante* écrit les sommes
jusque-là sous la dernière ligne d'une page qui continue (*À reporter*) et au-dessus de la
première ligne de la suivante (*Report*). Une page qui continue dans un titre le répète, et
un titre ne reste pas seul en bas d'une page. Dans `set_report_scheme` ou `set_report_form` (formulaire standard) : `headings`,
`subtotals` et `carry`. Les formulaires graphiques et dessinés, CSV et Excel gardent les
lignes simples.

**Définitions de rapport** (feuille de route 3.20, première étape) : un rapport fait de formats – les objets d'un type (pages, appareils, fonctions, câbles, articles ou les réseaux, canaux API, flexibles, lignes de tubes, boucles CCP, repères, liaisons, bornes, broches de connecteur, points de connexion, âmes de câble, cheminements, faisceaux, câbles de terrain, conducteurs et points d'équipotentialité, borniers, éléments de bornier, sous-systèmes des fonctions de sécurité, contrôles de règles, circuits, sources et éléments de la synthèse du rapport de vérification, charges, charges des alimentations ou ensembles d'appareillage de l'analyse) retenus par un filtre, triés par des formats, avec une colonne par format ; une colonne marquée facultative est omise lorsqu'elle est vide dans chaque ligne. Des formats de groupe réunissent en une ligne tous les objets qui donnent les mêmes valeurs ; une colonne montre alors la valeur du premier d'entre eux ou un agrégat (`count`, `sum`, `min`, `max`, `avg` ou `list` des valeurs différentes), et une ligne de total peut suivre. Un ensemble de chaque objet (`each`, comme `connection_points`, `device_functions` ou `device_parts`, un article par référence d'article de l'appareil, filtré au besoin) donne à la place une ligne par élément (aucune pour un objet dont l'ensemble est vide) ; les noms sont lus d'abord à l'élément, puis à l'objet (sur un article, `quantity` est la quantité de la référence telle que saisie : la nomenclature compte aussi les bornes d'un bornier et les composants d'un ensemble, et omet des articles), le filtre de la définition à l'objet. Une ligne mène à sa page, sa fonction, son appareil (sa fonction principale) ou son câble (sa ligne de définition), celle d'un élément à sa fonction ; une colonne marquée `tags` contient des repères d'appareil, une colonne marquée `device_links` liste des repères qui mènent à leurs appareils sur les pages de rapport. `define_report` enregistre une définition dans le projet (une du même nom est remplacée), `list_report_definitions` les liste et `delete_report` en supprime une qu'aucun bloc de rapport ni aucune page n'utilise ; chaque définition enregistrée est un rapport de son nom dans le volet *Rapports*, `list_reports`, `report --kind`, les pages de rapport et les blocs de rapports. Une définition peut nommer une étape de code d'un plugin (`code`, listée par `list_report_steps`) qui transforme sa table en la table affichée, pour ce que les formats ne peuvent pas exprimer ; sans ce plugin, ou lorsque l'étape échoue, le rapport le dit et ses blocs de rapports gardent leurs pages ; il ne montre jamais la table sans l'étape. Les fonctions des rapports intégrés que les formats ne donnent pas (calculs, schémas) sont aussi des étapes, aux noms des rapports : `{"name": "our_short_circuit", "code": "short_circuit"}` donne la table de ce rapport. Une définition d'une version plus récente (un type d'objet ou un agrégat inconnu) est conservée telle quelle et le dit aussi. Le volet *Concepteur de rapports* (*Données de projet › Rapports*) modifie les mêmes définitions : objets, filtre, lignes par élément, groupes, tris, colonnes et étape de code, avec un aperçu des 50 premières lignes ; *Enregistrer* range la définition comme `define_report`, en une étape d'annulation. L'aperçu est calculé à côté de la fenêtre dès que la saisie s'arrête, avec l'étape de code. Le brouillon d'une fenêtre de projet reste jusqu'à la fermeture du projet ; une modification de la définition enregistrée par une annulation ou un autre utilisateur est affichée, ou signalée si le brouillon a des modifications. Une définition utilisée par des blocs de rapports ou des pages garde son nom. `run_report_definition` exécute une définition donnée en JSON sans l'enregistrer (et sans son étape de code) ; la table des matières est produite par une définition avec les mêmes lignes que le rapport intégré. Un réseau (`"root": "net"`) a les propriétés `name`, `named` (un nom de potentiel), `type`, `kind`, `voltage`, `color`, `cross_section` (de son potentiel ; `type` comme affiché, `kind` comme enregistré : `L`, `N`, `Pe`, `DcPlus`, `DcMinus`, `Signal` ou `Other`), `connection_points`, `pages`, `frequency` (Hz) et `counter_potentials` (une liste), en plus de celles du projet (`project.name`), et mène à son symbole de potentiel ; avec le filtre `named`, il donne les lignes de la vue d'ensemble des potentiels. Un canal API (`"root": "plc_channel"`, lu comme `address` ou `plc.address`) a les propriétés `card`, `address`, `type` (DI, DO, AI, AO ou IO), `function_text`, `connected`, `location`, `symbolic`, `data_type`, `channel`, `terminal`, `station`, `controller`, `rack`, `slot`, `byte` et `bit` (la station de la carte et l'automate dont elle utilise l'espace d'adressage ; `byte` et `bit` sont les nombres de l'adresse), ainsi que celles du projet, et mène à son symbole ; il donne les lignes de la liste d'affectation API. Un flexible (`"root": "hose"`) a les propriétés `number`, `from`, `to`, `medium`, `medium_code`, `size`, `color`, `length` (une longueur en mètres, celle définie ou sinon celle de l'implantation de l'armoire, vide si aucune n'est connue), `page`, `routed` (la longueur est celle de l'implantation), `cut_length`, `type`, `kind`, `part`, `fitting_from`, `fitting_to`, `pressure`, `bends` et `length_text` (la longueur comme la liste l'affiche : `1.20`, `–` sans longueur) et mène au symbole de sa première extrémité ; il donne les lignes de la liste des flexibles, dont le total est la `sum` de `length`. Une ligne de la liste des tubes / tuyauteries (`"root": "tubing"`) a les propriétés `type`, `kind`, `size`, `medium`, `medium_code`, `part`, `pieces`, `length`, `length_text` (la longueur comme la liste l'affiche : `1.20`, `–` sans longueur), `bends` et `fittings`. Pour les deux, `medium_code` (`compressed_air`) et `kind` (`hose`, `tube` ou `pipe`) sont le fluide et le type dans toutes les langues ; `if(length, format(value_of(length), "0.00"), "–")` affiche une longueur comme les listes. Une boucle CCP (`"root": "pct_loop"`, lue comme `name` ou `loop.name`) a les propriétés `name`, `description`, `functions`, `variable`, `range`, `devices`, `status`, `status_code` (`planned`, `in_engineering` ou `engineered`, dans toutes les langues), `variable_code` (la lettre de fonction, `T`), `defined` (planifiée, pas seulement trouvée dans le P&ID) et `missing` (ses appareils qui ne sont pas encore dans le schéma) et mène à son premier instrument ; `functions`, `devices` et `missing` sont des listes (`"-K1" in devices`) ; elle donne les lignes de la liste des boucles CCP. Un repère (`"root": "marker"`, lu comme `text` ou `marker.text`) a les propriétés `material`, `category`, `category_code` (`device`, `terminal`, `wire` ou `cable`, dans toutes les langues), `text`, `count` (un nombre) et `enclosure`, ainsi que `group`, ce à quoi il appartient ; il donne les lignes du rapport de marquage, et la `sum` de `count` groupée par `material` donne les pièces de matériel de repérage. Une liaison (`"root": "connection"`, lue comme `from` ou `connection.from`) a les propriétés `key` (ses deux points de connexion, comme `list_connections` la donne ; des conducteurs ou câbles parallèles entre les mêmes points donnent des lignes avec la même `key`, chacune avec ses propres valeurs), `number`, `potential`, `from` et `to` (les points de connexion), `from_device`, `to_device`, `page` et `to_page` (où ses extrémités source et cible sont dessinées), `color`, `cross_section`, `cable`, `core`, `wire_type`, `feedthroughs` (les transformateurs de courant que son conducteur traverse), `color_name` (le nom de la couleur du fil), `description` (la remarque à son point de définition), `net` et `net_index` (sa place parmi les liaisons du réseau), `kind` (`wire`, `cable`, `jumper`, `saddle_jumper`, `wire_jumper`, `busbar`, `rail`), `administration` (`placed`, `unplaced`, `jumper`, `direct`: ses points de raccordement se touchent), `part`, `length` (saisie à la main), `from_termination` et `to_termination` (comme affiché) avec `from_termination_code` et `to_termination_code` (`bare`, `ferrule`, `ring` …, dans toutes les langues), `from_strip` et `to_strip` (longueurs de dénudage en mm), `from_end_part` et `to_end_part` (l'embout ou la cosse), `pair` (l'indice de paire de son âme), `harness`, `from_torque` et `to_torque` (couples de serrage des bornes en Nm) et `route_traced` (ses fils sont dessinés d'un bout à l'autre ; sinon, dans un réseau de trois points ou plus, la paire peut venir du seul ordre des pages), ainsi que celles du projet, et mène au symbole de son extrémité source ; elle donne les lignes de la liste des liaisons. Une borne (`"root": "terminal"`, lue comme `strip` ou `terminal.strip`) donne une ligne par liaison de son côté externe et de son côté interne, ou une ligne sans cible si rien n'est raccordé ; elle a les propriétés `strip`, `terminal`, `side`, `side_code` (`external` ou `internal`, dans toutes les langues), `target`, `number`, `cable`, `core`, `color`, `cross_section`, `page` (de la cible) et `plc_address` (des points API derrière elle), et mène à son symbole ; elle donne les lignes du plan de raccordement des bornes. Une broche de connecteur (`"root": "plug_pin"`) a `plug` et `pin` à la place de `strip` et `terminal` et le `side_code` `socket` ou `pin`, et un point de connexion d'un appareil (`"root": "connection_point"`) a `device`, `point` et `function` (le nom de son symbole), `symbol` (la clé de celui-ci, dans toutes les langues) et pas de `side` ; ils donnent les lignes des plans de raccordement des broches et des appareils. Une âme (`"root": "cable_core"`, lue comme `core` ou `cable_core.core`) a les propriétés `cable`, `type`, `length` (du câble, une longueur en mètres, vide si elle n'est pas indiquée), `length_text` (telle que le rapport la montre), `source`, `core`, `target`, `number`, `potential`, `cross_section`, `pair` (son indice de paire) et `reserve` (vrai pour une âme sans raccordement, dont le `potential` est `Reserve` dans la langue du rapport), et mène au symbole de sa source ; elle donne les lignes du plan de raccordement des câbles. Un cheminement (`"root": "route"`, un fil, un câble ou un tuyau cheminé en 3D) a les propriétés `kind`, `designation`, `from`, `to`, `class`, `enclosures`, `length`, `cut_length` et `free_air` (des longueurs en mm, vides s'il n'est pas cheminé de bout en bout), `length_text`, `cut_length_text` et `free_air_text` (telles que la liste les montre, `–` s'il n'est pas cheminé), `bundles` (le nombre de faisceaux qu'il suit), `routed` et `status` ; il donne les lignes de la liste de cheminement. Un faisceau (`"root": "bundle"`) a `name` (`B1`), `items`, `diameter` et `length` (en mm) avec `diameter_text` et `length_text`, `classes` et `contents` (des listes), `branches` et `cable_ties` ; il donne les lignes de la liste des faisceaux. Un câble de terrain (`"root": "field_cable"`) a `cable`, `from`, `to`, `class`, `route` (ses tronçons), `network`, `length` et `cut_length` (en mètres, vides s'il n'est pas cheminé) avec `network_text`, `length_text` et `cut_length_text`, `routed` et `status` ; il donne les lignes du cheminement des câbles de terrain. La liaison équipotentielle (`"root": "bonding"`) a une ligne par conducteur d'équipotentialité, puis une par point d'équipotentialité (`point`) ; elle a les propriétés `from`, `to`, `kind`, `cross_section`, `length` (en mètres) et `length_text`, `part`, `point`, `bonded` (le point atteint la borne principale de terre) et `state` (cela dans la langue du rapport) ; `if(point, state, part)` donne la dernière colonne de la liaison équipotentielle. Ces lignes ne mènent nulle part. Un bornier (`"root": "terminal_strip"`, lu comme `strip` ou `terminal_strip.strip`) a les propriétés `strip`, `description`, `enclosure`, `terminals`, `spares`, `connected` et `jumpers` (des nombres), `length` (sur le rail, en mm) et `length_text` (comme la vue d'ensemble l'affiche), `parts` et `pages`, et mène à sa première borne ; il donne les lignes de la vue d'ensemble des borniers. Un élément de bornier (`"root": "strip_element"`) est une borne, une borne de réserve, une butée d'arrêt ou un flasque d'extrémité sur le rail ; il a les propriétés `strip`, `number` (sa position sur le bornier), `element` (tel qu'il est affiché), `kind` (`terminal`, `spare`, `end_bracket` ou `end_plate`, dans toutes les langues), `designation`, `jumper` (le pont à son premier niveau), `part`, `width`, `start` et `end` (en mm, le long du bornier) avec `width_text` et `place` (comme l'alignement des bornes les affiche), et une borne mène à son symbole ; il donne les lignes de l'alignement des bornes. Une ligne des fonctions de sécurité (`"root": "safety"`) est un sous-système ou, après ses sous-systèmes, la fonction de sécurité elle-même ; elle a les propriétés `function`, `subsystem`, `kind` (`subsystem` ou `function`, dans toutes les langues), `category`, `dc` (le DCavg en %), `mttfd` (en années) et `pfh` (par heure) comme nombres pour filtrer et trier, vides sans valeur, `dc_text`, `mttfd_text` et `pfh_text` (comme le rapport les affiche), `pl` et, pour la fonction, `required`, `result` (dans la langue du rapport) et `met` (elle atteint le PL requis) ; elle donne les lignes des fonctions de sécurité. Un contrôle de règle (`"root": "rule_check"`) est une règle d'un jeu de règles actif ; il a les propriétés `set`, `rule`, `checked` et `violations` (combien d'éléments il examine et combien l'enfreignent) et `items` (les huit premiers de ceux-ci), et mène à la première violation qui a un emplacement ; il donne les lignes de la vérification des règles. Un circuit vérifié (`"root": "inspection_circuit"`) a comme propriétés les cellules du rapport de vérification (`circuit`, `description`, `phases`, `cables`, `cross_section`, `protection`, `rcd`, `zs_max_text`, les essais par les clés de `inspection_report` comme `continuity` ou `loop_impedance`, `result`, `tester`, `date`, `instrument`, `remark`), `zs_max` et `rated` comme nombres, `rcd_device` et `verdict` (`not_tested`, `incomplete`, `passed` ou `failed`, dans toutes les langues). Une source de circuits TBTS, TBTP ou séparés (`"inspection_source"`) a `source`, `description`, `voltage` (un nombre) et `voltage_text`, `measure` et `measure_code`, `insulation_voltage`, `insulation`, `result`, `verdict` et `remark` ; un élément de la synthèse (`"inspection_item"`) a `item`, `value`, `note` et `kind` (`supply`, `data`, `insulation`, `check`, `source`, `breaking`, `limit`, `circuits` ou `result`). Une ligne du bilan de puissance (`"load"`) est une charge du réseau, la charge d'un dispositif de protection ou une somme, selon `kind` (`load`, `feeder`, `installed`, `demand`, `phase` ou `unbalance`) ; elle a `device`, `type`, `feeder`, `phases`, `power`, `apparent`, `current` et `rated` comme nombres, `power_text`, `apparent_text` et `current_text` comme le rapport les affiche, et `loads` (combien se trouvent derrière un dispositif de protection). Une ligne du bilan de charge des alimentations (`"power_supply_load"`) est un appareil alimenté ou, après eux, l'alimentation elle-même (`kind` `load`, `unknown` sans données de consommation, ou `total`) ; elle a `supply`, `device`, `current`, `rated` et `utilisation` (en %) comme nombres et avec `_text` tels qu'affichés. Un ensemble d'appareillage (`"assembly"`) a `name`, `voltage`, `frequency`, `rated_current`, `diversity`, `icw`, `ipk`, `icc`, `ik` et `ip` comme nombres et avec `_text` tels qu'affichés, `load` (le courant des circuits de départ), `protection`, `separation`, `incoming` et `outgoing`. Ils donnent les lignes des rapports de ces noms.
**Définitions de vues** (feuille de route 2.41) : un navigateur, une arborescence ou une liste
d'objets sous forme de définition – les appareils (d'autres types d'objets suivront) qu'un filtre garde, groupés
niveau par niveau : selon la structure (`structure`), un appareil figurant aussi sous ses autres désignations, selon
le type (`type`) ou selon la valeur d'un format comme `{"format": "device.location"}`. Sans niveaux, la vue est une
liste. `leaf` donne le titre d'un objet, `sorts` l'ordre et `columns` d'autres textes, tous sous forme de formats ;
chacune des `inputs` est un texte qui garde les objets qui le contiennent. Vingt-quatre vues sont intégrées,
`devices_by_structure`, `devices_by_type`, `pages`, `pages_by_structure`, `page_list`, `connections` (les unités de numérotation des liaisons, racine
`wire_unit`, issues de l'analyse) et les mêmes groupées, `connections_by_device`, `connections_by_potential`, `connections_by_class`, `connections_by_cable`, `connections_by_page`, `cables`, `cables_by_structure`, `cables_by_type`, `cables_by_part`, `messages` (les messages de la vérification, racine `issue`),
`comments` (les commentaires de la revue, racine `comment`), `plc` et `plc_by_type` (les canaux des cartes API, placés et libres,
racine `plc_point`), `terminal_strips` (bornes et bornes de réserve, racine `strip_terminal`), `plugs` (broches et
broches inutilisées, racine `plug_contact`), `plug_sides` (les côtés des broches, racine `plug_side`), `unplaced` (ce qui n'a pas encore de symbole, racine `unplaced`) et `harness_items` (les faisceaux avec leur contenu, racine `harness_item`), et les plugins peuvent en apporter d'autres. `define_view` enregistre
une vue dans le projet (celle du même nom est remplacée, le nom d'une vue intégrée est refusé) et `delete_view` en
supprime une ; le dossier du projet garde chacune dans son propre fichier. `list_views` liste toutes les vues, et
`run_view` affiche un groupe d'une vue, même d'une vue donnée en JSON sans l'enregistrer : les groupes qu'il contient
avec leur nombre d'objets et les objets directement dedans. Le `path` d'un groupe, donné comme `group`, affiche ce
groupe ; `inputs` et `work_area` restreignent la vue. Le volet Pages dessine
les vues intégrées `pages` et `pages_by_structure`, qui regroupent les pages par `section`, `page_tree` et
`panel_layout` ; les volets Liaisons et Câbles dessinent les vues `connections` et `cables`, le volet Messages et la
liste du volet Révision les vues `messages` et `comments`.
*Afficher en liste* au-dessus des pages les dessine en tableau (la vue `page_list` et toute vue de pages avec des
colonnes et sans niveaux). *Colonnes* ordonne et retire ses colonnes, *Ajouter une propriété* ajoute n'importe quelle
propriété d'une page, et un clic sur un en-tête trie. D'autres colonnes sont conservées dans une copie de la vue dans le
projet. Un double clic sur une cellule modifie la valeur sur place, une étape que l'annulation reprend ; pour les valeurs
non modifiables et les pages validées ou verrouillées, il ouvre les propriétés de la page. `run_view` donne la même liste
en ligne de commande.
*Lister seulement ces pages* dans le menu d'une page ou d'un groupe de l'arbre ouvre la liste pour les pages sélectionnées
(Ctrl+clic, Maj+clic) ou celles du groupe ; *Afficher toutes les pages* au-dessus ramène les autres. *Aperçu de ces pages*
au même endroit, ou *Accueil › Navigateurs › Aperçu des pages*, montre les pages sélectionnées en petites images : un clic
sélectionne une page, un double clic l'ouvre, et les images suivent les modifications de leurs pages.
Chaque volet de navigation peut afficher une autre vue de ses objets : *Choisir la vue* dans le menu du panneau (`⋯`)
propose les vues intégrées, celles des plugins et celles du projet, et *Copier dans le projet* y copie dans le projet
celle qui est affichée, en une étape d'annulation, pour la modifier avec `define_view`. Le choix est gardé pour
l'utilisateur, pas dans le projet ; là où la vue n'existe pas, le volet affiche sa vue intégrée. Un volet prend de la
vue le filtre, l'ordre, les groupes et la première entrée (son champ de filtre) ; `leaf` donne le titre des lignes
des volets Appareils et Pages, les lignes des autres et les colonnes du volet Messages restent telles quelles.
**Sections de travail** : une partie nommée du projet sous forme de filtre enregistré. `define_working_section` en
enregistre une avec un nom (`name`, snake_case), un titre (`title`), ce qu'elle sélectionne (`objects` : `page`, `device` ou `cable`) et
un filtre dans le langage des formats (`filter`, `page.location = "+CAB1"` ; vide : tous), et modifie les valeurs indiquées
d'une section existante ; `delete_working_section` en supprime une. Elle ne garde aucune liste d'objets : le filtre est
évalué à chaque utilisation. `list_working_sections` les liste avec le nombre de leurs objets, leurs pages et les
sections qu'elles recoupent. Dans l'éditeur, *Données de projet › Rapports › Sections de travail* les affiche avec le nombre de
leurs objets et leurs recoupements, et en crée, modifie ou supprime une, chaque fois en une seule étape d'annulation :
*Aperçu* liste les objets que le filtre sélectionne, ou indique pourquoi il échoue. Le choix à côté des outils du volet *Pages* limite sa liste à une
section, et *Page précédente* et *Page suivante* ne tournent que vers ses pages ; la page ouverte reste listée. Chaque fenêtre de projet a son propre choix. Un filtre
de pages peut demander les fonctions qui y sont placées : `any(page_functions, definition = "Moteur triphasé")` (les noms dans la
langue de l'interface).
`list_pages --working_section` liste les pages d'une section. Les exports de pages (PDF, HTML, SVG, images, DXF, DWG, Visio) en acceptent une comme
`working_section`, en ligne de commande, par MCP, dans un profil d'export et dans la fenêtre de *Fichier › Export* :
ils écrivent les pages de la section, ou celles où ses appareils ou câbles sont dessinés. Une section choisie
dans cette fenêtre vide la page d'un dessin DXF ou DWG ; une page saisie ensuite n'est écrite que si la section la
contient. L'outil `report` en accepte
une aussi, de même que la fenêtre *Rapports* pour ses fichiers CSV et Excel : le rapport garde les lignes qui portent sur
une page, un appareil ou un câble de la section, sans ses lignes de total ; la liste des liaisons garde celles dont
une extrémité est dans la section, ou celles de ses câbles pour une section de câbles. La nomenclature et les totaux de câbles
n'additionnent que les appareils et câbles de la section, sans le matériel de l'implantation d'armoire, du terrain,
des faisceaux et du marquage. Un rapport dont les lignes ne portent pas chacune sur un seul objet de ce type
(la vue d'ensemble des potentiels, la liste des flexibles) est refusé. Les sections
de travail ne sont pas les sections numérotées des pages.
**Formulaires graphiques** : un formulaire de rapport du plan de bornes, de câbles ou de
connecteurs ou de l'affectation API peut passer à sa forme graphique – le bornier dessiné
avec une case par borne (étages marqués), les butées d'arrêt et les flasques d'extrémité,
les ponts et les cibles externes et internes avec potentiel, texte de fonction et
emplacement lié ; ou chaque câble comme une bande avec ses conducteurs d'un bout à
l'autre (potentiel, numéro de fil, conducteurs de réserve en pointillé) ; le plan des
connecteurs comme un boîtier avec une moitié douille et une moitié broche par broche ;
l'affectation API comme un module par carte avec les entrées arrivant par la gauche et
les sorties partant vers la droite.
**Formulaires dessinés** : tout rapport (aussi ceux des plugins) peut être dessiné avec
un formulaire personnel – des graphiques dessinés une fois par page et un dessin de ligne
répété pour chaque ligne, vers le bas pour les listes ou latéralement (par exemple une
borne à côté de l'autre) ; ses textes prennent les colonnes comme espaces réservés
(`{Device tag}`, `{Part number}` …), `{report}` et les espaces réservés du cartouche.
L'éditeur de formulaires (*Formulaires de rapport › Formulaire dessiné personnalisé*)
part du tableau du rapport et montre la page avec ses lignes réelles pendant que des
lignes, des rectangles et des textes sont ajoutés et glissés.

![La forme graphique du plan de bornes avec les butées d'arrêt, les flasques d'extrémité et les cibles de chaque borne](../../images/terminal-diagram.png)

## Contrôle du projet

Fonctions auxiliaires sans fonction principale, fonctions principales en double,
points de connexion ouverts, points d'interruption non appariés, courts-circuits entre
potentiels, numéros de borne / adresses API en double, appareils sans article, plus de
fils à un point de connexion que sa borne n'en accepte ou fils trop fins ou trop gros
pour lui (vérification *Fils aux points de connexion*, d'après les données de points de
connexion des articles, par exemple issues de fichiers EDZ).
Un **court-circuit** est un réseau dont les symboles de potentiel et les points
d'interruption sont, d'après leurs définitions, des potentiels de tension différente :
deux phases, une phase ou DC + et N, PE ou DC -, deux tensions continues. N, PE et DC -
peuvent partager un réseau (un conducteur PEN, 0V relié à PE), de même que deux noms de
la même phase ou tension continue. Deux symboles de potentiel d'autres noms sont aussi un
court-circuit si les définitions ne disent pas s'ils sont le même, des points
d'interruption n'en sont pas un. Des symboles de potentiel d'un réseau souvent reliés par
erreur donnent un **avertissement** : N avec PE ou avec DC -, deux conducteurs neutres,
deux alimentations continues. Il n'y en a pas pour N et PE si un conducteur PEN est sur le
réseau, ni pour les DC - de plusieurs alimentations reliés à PE. DC - relié à PE donne une
**remarque** : l'alimentation est mise à la terre, une erreur seulement là où elle ne doit
pas l'être.
**Gestion des messages** (dans l'esprit des schémas de vérification d'EPLAN) : chaque
message a un code par type (`wires.3f9a1c`, le même dans chaque langue) et une empreinte
par occurrence. Cliquez avec le bouton droit sur un message dans le panneau Messages pour
l'accepter comme vérifié (masqué et non compté jusqu'à ce qu'il change), pour changer le
niveau de son type (erreur, avertissement, remarque, désactivé) ou pour désactiver sa
vérification ; les réglages (⚙) listent les vérifications, les niveaux modifiés et les
messages acceptés (avec note, utilisateur, date et s'ils sont encore signalés).
*Accepter avec une raison* dans le même menu note pourquoi ; l'infobulle d'un message accepté
indique qui l'a accepté, quand et pourquoi. Un message accepté le reste tant que sa
vérification le trouve pour les mêmes objets, même après un renommage ; avec *Afficher de
nouveau les messages acceptés quand leur texte change* dans les réglages, il redevient ouvert
dès qu'il dit autre chose (un appareil ou une broche renommé, une valeur modifiée), et son
infobulle indique ce qu'il disait. L'onglet
filtre par niveau, page et texte et exporte les messages en CSV.
L'infobulle d'un message dit ce qu'il signifie et comment le corriger. Là où une seule correction est juste, son menu la
propose comme correction rapide, et *Corriger les … de ce type* exécute celles de tous les messages ouverts de ce type
dans le projet en une seule étape d'annulation ; les autres messages disent pourquoi ils n'en ont pas.
Les réglages sont enregistrés avec le projet ; les vérifications désactivées et les
niveaux modifiés s'échangent sous forme de fichier de **schéma de vérification** (JSON)
entre projets. Un schéma de vérification est un élément de bibliothèque du projet : pour chaque
vérification, si elle s'exécute, le niveau de ses messages et sa catégorie, pour chaque type de
message son niveau ; le projet en utilise un, et les réglages modifient celui-ci. Les
vérifications désactivées et les niveaux d'un projet d'une version antérieure deviennent son
schéma `project`, et un fichier de schéma s'importe dans un schéma. Le projet désigne le schéma
qu'il utilise par son ID, de sorte qu'un renommage ne change rien d'autre ; un schéma copié d'une
bibliothèque maître garde son ID et le niveau dont il vient (`company` ou une norme), et une
synchronisation de bibliothèque l'associe par cet ID. Par type de message ou vérification, un schéma fixe aussi le type de
vérification : `offline` (lors d'une vérification, par défaut), `online`, `module`, `none` (le niveau
désactivé) ou `prevent` : une modification qui produit un nouveau message d'un type réglé sur
empêcher est refusée, avec la page, l'appareil et la position (code d'erreur `conflict`) ; les
messages déjà présents ne bloquent aucune autre modification. Un schéma peut ne garder que les vérifications de
certains corps de métier (`electrical`, `fluid`, `process`, `installation`, `mechanical`) : celles des autres ne s'exécutent
pas sous lui, celles sans corps de métier toujours. Commandes :
`list_checks`, `check_settings`, `set_check`, `set_message_level`, `set_message_type`, `accept_message`,
`reopen_changed_messages`, `list_check_schemes`, `define_check_scheme`, `use_check_scheme`, `set_check_scheme_trades`, `delete_check_scheme`,
`set_agent_check_policy`, `suggest_check_change`, `decide_check_suggestion` ;
outils `export_check_scheme`, `import_check_scheme` ; `check` montre les codes et les
empreintes.

**Dans l'éditeur web**, la vérification s'exécute dans un worker à côté de la page, qui reste ainsi
utilisable pendant ce temps ; *Annuler* à côté de *Vérification du projet* dans la barre d'état
l'arrête aussitôt. Les résultats affichés sont alors ceux d'un état antérieur : les compteurs de la
barre d'état et le titre du panneau Messages portent un "?", le panneau ne les exporte pas, et
*Vérifier à nouveau* vérifie le projet dans son état actuel. Après l'ajout ou la suppression de
pages, d'appareils ou de fils, les messages qui désignent un emplacement sont masqués jusqu'à la
prochaine vérification. Sur toutes les plateformes, tant qu'une vérification s'exécute ou après son
annulation, les réglages de vérification n'indiquent pas si un message accepté est encore signalé.

**Vérifications sur une portée** : *Vérifier une partie du projet* dans le panneau *Messages*
vérifie à nouveau tout le projet et, tant que les messages sont d'un état antérieur (la
vérification a été annulée ou tourne encore), aussi cette page, la sélection ou seulement les
messages acceptés : les messages de cette partie sont ceux du projet tel qu'il est maintenant,
les autres restent tels quels jusqu'à la prochaine vérification de tout le projet. L'outil
`check` prend la même portée : `pages`, `structure` (les pages d'un nœud de structure comme
`=A1+L1` ou `==PRD`), `device` (les symboles d'un appareil ou les définitions de câble d'un
câble) ou `ids` (des objets), `entire_project` (tout le projet quelle que soit la portée),
`completed_only` (seulement les messages acceptés : ceux encore trouvés restent, ceux de la
portée qui ne sont plus trouvés sont listés sous `resolved`) et `scheme` (un schéma de vérification
du projet par son nom ou son ID, un fichier de schéma de vérification ou son JSON, pour cette
exécution seulement : deux schémas d'un projet donnent leurs propres messages pour le même projet), ainsi que `fail_on` (`error` ou `warning` : l'outil échoue quand un message de cette gravité ou d'une gravité supérieure est ouvert, avec le résultat en JSON sur la dernière ligne, pour les scripts et la CI). Un contrôle local doté d'une entrée
pour certaines pages (`readability`) n'est calculé que pour les pages de la portée ; tout autre
contrôle s'exécute en entier et garde ses messages sur les pages ou objets de la portée, un
message sans page ne fait donc partie que d'une vérification de tout le projet.

**Numéros de page et points d'interruption.** La vérification *Numéros de page utilisés
plusieurs fois* (`page_numbers`) avertit d'une page dont une page précédente a le nom complet,
sa désignation et son numéro : les renvois ne peuvent pas distinguer les pages. Des pages de
désignations différentes peuvent partager un numéro (`&EFS/1`, `&EMA/1`). La vérification *Sens des points d'interruption* (`interruption_directions`) avertit,
quand les points d'interruption vont de page en page, d'un point défini comme entrant sur la
première page de son nom ou comme sortant sur la dernière, et d'un point dont la page
suivante (ou précédente) du nom n'a aucun point qui y entre (en sort) ; les points de la
première page comptent comme sortants et ceux de la dernière comme entrants, quelles que
soient leurs flèches, sauf si cette page a des points des deux sens : un point qui continue
après la dernière page n'a alors pas encore de correspondant. Les points
d'interruption sans correspondant et les symboles non définis sont signalés par la
vérification *Appareils et points de connexion*.

*Espaces réservés et colonnes des formulaires* (vérification `form_contents`) regarde dans les formulaires eux-mêmes : la
vérification nomme les espaces réservés des cartouches, des cadres, du tampon et des formulaires de rapport dessinés que
rien ne remplit, les colonnes qu'un formulaire ou un schéma nomme et que son rapport n'a pas, et les appareils et câbles
dont aucun rapport n'a le schéma propre. Les formulaires des rapports d'un plugin ne sont pas jugés.

**Normes** (vérification `standards`) : un projet peut chercher ses cadres, cartouches,
formulaires, schémas et définitions de rapport, macros 3D, modèles de page, sa table de styles de tracé, ses tables de
remplacement globales, schémas de repérage, schémas d'importation et profils d'exportation dans une liste ordonnée de normes placées
avant General (volet *Normes* ou `set_standards`) : avec la norme du client en tête, une page qui nomme le
cartouche `Client` est dessinée avec celui du client, aussi dans le PDF, et une nomenclature montre les
colonnes du formulaire du client. Les schémas sont trouvés par rapport et par nom : `Compact` de la liste des
appareils et `Compact` de la nomenclature sont deux schémas. Une définition de rapport que seule une norme a
est un rapport du projet. Les volets *Formulaires* et *Concepteur de rapports* montrent les éléments
d'une norme avec son nom et en lecture seule : créez un nouveau schéma, ou donnez un autre nom à la
définition, pour les modifier. Une modification de la liste
change aussi les pages validées ; la commande les nomme. La vérification avertit quand un cadre, un cartouche, un formulaire, un schéma ou une définition de rapport utilisé par les pages,
une table de remplacement nommée par un format ou le schéma de repérage choisi vient d'une norme plus bas dans la liste que la première qui a
des éléments de son type, afin qu'un élément d'une norme inférieure ne soit pas pris par
erreur ; un élément épinglé à une norme (`pin_library_item`), General compris, est voulu et
n'est pas signalé.

**Lisibilité** (vérification `readability`, *Lisibilité des pages*) : les pages de
schéma, de vue d'ensemble et de graphiques sont dessinées comme elles sont imprimées,
une à la fois, et la vérification avertit là où un texte d'un élément chevauche un texte
d'un autre (deux blocs de repère) ou se trouve sur une liaison, une ligne ou le graphisme
d'un autre symbole. Les textes sont mesurés avec les largeurs de l'export PDF, de la
ligne de base à la hauteur des majuscules. Les textes et les lignes d'un même élément ne
comptent jamais les uns contre les autres : un symbole dessine les désignations de ses
points de connexion à ses connexions et ses textes en lui-même à dessein. Le message
nomme l'élément (son repère ou son texte) et ce qu'il rencontre : un texte, un symbole,
un fil par son numéro ou une ligne par son emplacement ; un clic sélectionne l'élément.

La vérification avertit aussi là où un texte empiète sur le cartouche ou sort de la zone de
dessin : l'intérieur du cadre et des bandes de colonnes et de lignes, au-dessus du
cartouche, jusqu'au cadre sur une page sans cartouche. Sur une page dont le cadre
est masqué, c'est toute la feuille ; dans un cadre avec son propre dessin, tout ce qui est à
l'intérieur des marges. Les textes du cadre et du cartouche ne sont jamais signalés. Un
texte plus petit que la hauteur minimale est signalé aussi, une fois par élément avec son
plus petit texte : sous la hauteur la plus petite comme erreur, sous la hauteur minimale
comme avertissement. Les textes qui font partie du graphisme d'un symbole (qualificatifs
comme `I>` ou les lettres d'un appareil de mesure, CEI 60617) ne doivent respecter que la
hauteur la plus petite. Trois réglages contiennent les limites, pour le projet ou un niveau
supérieur ([niveaux de réglages](../command-line.md)) : `project.min_text_height_floor` (la
hauteur la plus petite en mm, 1 sans valeur), `project.min_text_height` (la hauteur minimale
en mm, 1,8 sans valeur : la plus petite hauteur nominale de l'ISO 3098 ; 0 désactive l'une ou
l'autre ; une hauteur la plus petite au-dessus du minimum l'emporte) et
`project.text_clearance` (l'espace en mm que les textes de deux éléments doivent garder, 0
sans valeur : seuls les chevauchements sont signalés). Ils font partie des propriétés du
projet.

La taille d'un texte est sa hauteur nominale h de l'ISO 3098 : la hauteur de ses majuscules
en mm sur le papier. L'éditeur et les exports SVG, PDF et DXF dessinent chaque police de sorte
que ses majuscules aient cette hauteur (Helvetica et Arial à environ 1,39 fois la taille
comme taille de police, Ubuntu d'egui à environ 1,44 fois). Un projet créé avant que les tailles des textes soient des hauteurs des majuscules
demande une fois à l'ouverture ce que deviennent ses tailles : mises à l'échelle pour que les
textes s'impriment aussi hauts qu'avant (chaque taille fois 0,8975, 1,25 × 0,718), mises à
l'échelle et arrondies à 0,1 mm, ou gardées (les textes s'impriment alors environ 11 % plus
grands). La réponse est une étape de l'historique d'annulation ; la ligne de commande nomme
la commande `upgrade_text_heights` (`mode` `scale`, `scale_round` ou `keep`) au lieu de
demander.
