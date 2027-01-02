# Symboles et bibliothèques

Les bibliothèques de symboles intégrées (IEC, NFPA / JIC, GB, GOST, JIS, CH, fluidique, P&ID, unifilaire) et l'éditeur de symboles pour les symboles personnels.

## Bibliothèque de symboles IEC 60617

**Bibliothèque de symboles IEC 60617** (~330 symboles) : bobines de relais (AC, à
accrochage, polarisées, temporisations, interrupteurs horaires, compteurs, relais à
maximum / minimum de tension), contacts NO/NF/inverseurs (avancés / retardés, de passage,
temporisés à la fermeture / à l'ouverture), boutons-poussoirs, boutons à tirer,
interrupteurs à clé, à pédale et sélecteurs à rappel par ressort ou à accrochage et
diagrammes de positions, arrêts d'urgence à réarmement par rotation / traction / clé,
interrupteurs à came / à galet / de pression / de débit / de niveau / à bilame, capteurs
inductifs, capacitifs, magnétiques et photoélectriques, fusibles (BT HPC),
interrupteurs-fusibles et sectionneurs-fusibles, sectionneurs et
interrupteurs-sectionneurs, disjoncteurs, DDR, disjoncteurs-moteurs, relais de surcharge,
moteurs et ventilateurs AC / DC / EC, voyants de signalisation, luminaires (L, N, PE),
balises, sirènes, appareils de mesure indicateurs, enregistreurs et intégrateurs,
transformateurs de courant, transformateurs monophasés et triphasés (couplages) et
autotransformateurs, redresseurs et convertisseurs, bornes, épissures et raccords de fil, entrées/sorties API,
potentiels, points d'interruption, et électronique : résistances, condensateurs (aussi
polarisés), diodes, diodes Zener et photodiodes, LED, transistors NPN / PNP, MOSFET à
canal N, thyristor, triac, thermistance CTN, photorésistance, optocoupleur et pont
redresseur.

## Symboles de plan d'installation

**Symboles de plan d'installation** (IEC 60617-11) : interrupteurs unipolaires,
va-et-vient, permutateurs, double allumage et de volet, variateur, bouton-poussoir, sortie
d'éclairage, applique, encastré lumineux, projecteur, luminaires fluorescent et de
secours, prises avec PE (simple, double, triple, avec interrupteur, étanche aux
projections, CEE triphasée), boîte de dérivation, boîte de raccordement d'appareil, prises
de données et d'antenne, élément chauffant, thermostat d'ambiance, moteur, ventilateur,
interphone de porte, sonnerie, détecteur de fumée, détecteur de mouvement, contact de
fenêtre ou de porte et tableau de distribution, chacun avec un point de connexion pour le
câble en haut. Les pages de plan d'installation dessinent un appareil avec le symbole de
plan de son article (*Symbole de plan* dans les données de montage de l'article, commande
`set_plan_symbol`, liste `plan_symbols`) ou celui de son type.

## Éditeur de symboles et bibliothèques

Outre les symboles IEC, il existe des symboles NFPA / JIC
(40 : bobines, bobines de temporisation, contacts, contacts à fermeture et à ouverture
temporisées, contacts de surcharge, contacts principaux, boutons-poussoirs, arrêt
d'urgence, sélecteur, interrupteurs à pédale, de fin de course, à flotteur, de pression, de
température, de débit et de proximité en NO et NF, disjoncteurs, sectionneurs, fusibles,
voyants, avertisseurs, électrovannes, transformateurs de commande, moteurs, résistances en
zigzag et condensateurs à plaque courbe), des symboles fluidiques (ISO 1219 : pompes,
compresseur, moteur hydraulique, vérins à simple et double effet, distributeurs 3/2, 4/2
et 5/2, clapets anti-retour, limiteurs de pression, vannes à boisseau sphérique et
régulateurs de débit, régulateur de pression, unité de conditionnement, filtre,
accumulateur, refroidisseur, manomètre, réservoir, silencieux), des symboles unifilaires
/ de vue d'ensemble (renvois vers l'appareil, hors de la liste des réseaux) et des boîtes
noires / boîtes API. Des jeux nationaux pour la Chine (GB), la Russie et la CEI (GOST) et
le Japon (JIS) portent les lettres d'appareil de GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) et JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), de sorte que les appareils placés sont numérotés
`-KM1`, `-MCCB1` ; ils sont dessinés comme les symboles IEC, que GB/T 4728 et JIS C 0617
adoptent (les proportions ESKD des dessins GOST ne sont pas reproduites). Le jeu suisse
(CH) dessine la borne, les bornes PE et N et la borne à quatre points de raccordement
avec un contour carré au lieu du cercle ; elles gardent la lettre `X` et se comportent
comme les bornes IEC dans les borniers, la numérotation et les rapports. Les symboles
personnels se dessinent dans l'éditeur de symboles (lignes, polylignes, polygones, arcs, demi-cercles, rectangles, cercles, textes,
champs de repère / d'étiquette, points de connexion sur la grille de 4 mm, fonction telle
que fonction principale, contact, borne, point API), ou se copient à partir d'un symbole
intégré ; ils sont enregistrés dans le projet et échangés sous forme de fichiers de
bibliothèque.

Un symbole peut avoir des **entrées** : des paramètres comme le nombre de prises ou l'USB,
chacun avec un type (oui / non, nombre, texte), une valeur par défaut et les valeurs
possibles. Dans l'éditeur de symboles, les points de connexion et les graphiques reçoivent
une condition sur celles-ci (`usb`, `outlets >= 2`) : ils sont présents tant qu'elle est
vraie, et un aperçu montre chaque combinaison. Les propriétés d'un symbole placé montrent ses
entrées sous forme de champs (commande `set_symbol_inputs`). Une modification conserve le
repère et les fils ; celle qui supprimerait un point de connexion avec un fil est refusée et
nomme le fil. Le symbole d'installation *Prise, 1 à 4 postes* dessine ainsi de une à quatre
prises, avec et sans USB et IP44. Le contrôle *Entrées des symboles* liste les entrées sans
valeur.

La liste des normes du projet décide de la façon dont les symboles livrés sont dessinés
(commande `set_standards`, aussi pour les seuls symboles avec `--kind symbol`) : avec `ch`
en tête, chaque borne est dessinée carrée ; avec `nfpa`, les bobines, contacts,
boutons-poussoirs, interrupteurs, disjoncteurs, fusibles, voyants, vannes, résistances et
condensateurs prennent leurs dessins NFPA. Les symboles placés restent tels quels et leurs points de connexion ne
bougent pas. Un symbole que la liste ne dessine pas est dessiné comme le dessine IEC, et
la vérification *Éléments de normes plus bas dans la liste* le nomme ;
`pin_library_item --kind symbol` garde un symbole dans une autre norme. GB, GOST et JIS
dessinent comme IEC ; leurs lettres d'appareil sont les schémas de codes lettres
GB/T 7159, GOST 2.710 et JIS C 0401. Le centre d'insertion ne propose plus les anciennes
clés des jeux nationaux et des symboles NFPA ayant un jumeau IEC (`gb_coil_km`,
`ch_term`, `nfpa_no`) : les pages qui les placent sont dessinées comme avant, et
`adopt_standard_keys` les réécrit en clés IEC et met leur norme en tête, tant que le
projet n'utilise qu'un seul jeu et que rien ne serait dessiné autrement.

Les **conventions américaines** sont désactivées dans un nouveau projet, qui est
métrique. *Fichier › Nouveau › Nouveau projet à partir d'un modèle* propose l'option *US :
pouces, symboles NFPA et barreaux d'échelle* (commande `adopt_us_conventions`) : les
longueurs, coordonnées et nouvelles cotes sont en pouces (propriété de projet *Unités
de mesure*), l'implantation affiche des pouces, les symboles NFPA passent avant les autres normes et les pages sans cadre
propre prennent le cadre *Tabloid échelle (NFPA)* (11 x 17 in). Ses lignes sont des
barreaux numérotés d'après la page, en descendant l'échelle de gauche puis celle de
droite : la page 20 a les barreaux 2001 à 2030 et 2031 à 2060, et les renvois et les
numéros d'appareils par position indiquent le barreau. Dans l'éditeur de cadres,
*Barreaux d'échelle* fait de tout cadre un tel cadre, avec le premier barreau (0 ou 1)
et le choix de faire commencer les numéros par la page. La bande de colonnes et la bande de
lignes ont chacune leur taille (*Bandes de colonnes / lignes* ; `strip` et `row_strip` de
`set_frame`) : les numéros de barreaux ont de la place sans que la bande de colonnes soit
haute.

**Une échelle à n'importe quel endroit d'une page** se place avec *Insertion › Texte ›
Barreaux d'échelle* et n'a pas besoin d'un cadre à échelle. C'est un texte qui figure à
chacun de ses barreaux, à partir du point cliqué vers le bas, et qui se sélectionne, se
déplace, se copie et se supprime d'un bloc. Ses propriétés donnent le premier barreau (un
numéro quelconque, une deuxième échelle peut donc continuer la première), le nombre de
barreaux, la distance entre eux et si les numéros commencent par la page ; `{rung}` dans le
texte est le numéro. Les renvois et les numéros d'appareils par position désignent un symbole
par le barreau à sa gauche : parmi les échelles à sa gauche compte la plus proche qui a un
barreau à sa hauteur, chaque barreau s'étendant jusqu'à la moitié de la distance au suivant.
À côté, au-dessus et au-dessous de toutes les échelles, le cadre donne l'emplacement comme
avant. Avec des échelles de 10 barreaux espacés de 20 mm au bord gauche (à partir de 1) et au
milieu (à partir de 11) de la page 20, une bobine à droite de l'échelle du milieu, à son
troisième barreau, est `/2013`. Une échelle n'est pas un appareil : elle n'a pas de repère et
ne figure dans aucune liste d'appareils. Ligne de commande / MCP : `add_text` et
`update_text` avec `rungs` (leur nombre ; 0 en fait un texte ordinaire), `rung_distance`,
`first_rung` et `rungs_after_page`.

**Modifier le symbole** dans le menu contextuel d'un symbole placé ou, pour le symbole
sélectionné, sous *Données de base › Symboles* ouvre l'éditeur de
symboles sur sa définition ; une modification de celui-ci vaut pour chaque placement du
symbole dans le projet.
Un symbole intégré se modifie sur une copie : **Copier le symbole dans le projet et le modifier** dans le menu contextuel le copie dans les
symboles du projet, dessine les symboles sélectionnés avec la copie et l'ouvre dans l'éditeur de symboles
(`copy_symbol_to_project`) ; ils gardent la définition de fonction du symbole intégré, de sorte que les vérifications, les rapports et
la simulation les traitent comme avant. Pour tous les placements à la fois, l'éditeur de symboles liste les symboles intégrés
que les pages utilisent : **Copier dans le projet et modifier les N placements** les dessine tous avec une seule copie, en une
seule étape d'annulation (`copy_symbol_for_all`) ; les placements sur des pages libérées, sur des pages qu'un autre
utilisateur détient et sur des pages qu'une section de travail retient restent inchangés ; l'éditeur dit avant combien une section en retient.
**Importer… › Dessin ou image (DXF, DWG, SVG, PNG, JPEG)…** importe un dessin (DXF, DWG, SVG) ou une image (PNG, JPEG) : un dialogue
demande sa taille (échelle, largeur ou hauteur ; les proportions restent) et s'il devient un nouveau symbole, nommé
d'après le fichier, ou s'ajoute au symbole ouvert. Une image devient une image, de 40 mm de large sauf autre choix,
un dessin ses lignes, formes et textes à la taille du fichier (un dessin SVG selon `width`, `height` et `viewBox`,
sans unité en pixels de 1/96 pouce) ; le coin supérieur gauche est le point
d'insertion, et les points de connexion se placent ensuite dessus. La commande
`create_symbol_from_image` fait de même (sauf pour DWG) avec une taille propre et des points de connexion
nommés (`pins` sous la forme `VIN:0,8;GND:40,8`, en mm depuis le coin supérieur gauche, y
vers le bas, sur la grille de 4 mm, chacun avec un nom et un point qui lui sont propres) ;
sa réponse indique ce qui manque encore au symbole. Les formes d'un dessin gardent
leurs couleurs, leurs épaisseurs et leurs types de ligne. Un fichier d'image peut peser jusqu'à 4 Mio.
**DXF :** *Exporter… › Le symbole sélectionné en dessin DXF* écrit le symbole entier
pour d'autres programmes de CAO : lignes, contours, cercles, remplissages et textes avec leurs
couleurs et épaisseurs de trait, un texte dynamique et chaque ligne d'un bloc d'attributs en texte
tel que `<LABEL>`, les points de connexion en blocs `OEC_PIN` avec des champs et les pontages en
lignes du calque `OEC_BRIDGE` ; ce qu'aucun objet d'un dessin ne contient, comme les conditions,
est gardé dans des champs masqués. Pour un symbole avec des images PNG ou JPEG, une boîte de
dialogue demande si elles sont écrites en fichiers à côté du dessin ou si le dessin est un seul
fichier avec des emplacements réservés. La boîte de dialogue propose aussi les **points de la
grille** autour du symbole, pour aligner des points de connexion dans le programme de CAO : ils sont
sur le calque verrouillé `OEC_GRID` et ne sont jamais relus. *Importer…*
relit un tel dessin, même modifié dans un programme de CAO, et le dessin de tout autre
programme comme graphique d'un nouveau symbole ; si le symbole ouvert contient des objets,
l'éditeur demande s'il faut y ajouter le dessin. Un dessin peut avoir jusqu'à 20 Mo et
50 000 objets.
**SVG :** *Exporter… › Le symbole sélectionné en dessin SVG* écrit le symbole pour les programmes de dessin
et les pages web, ses images dans le fichier. *Importer… › Dessin ou image (DXF, DWG, SVG, PNG, JPEG)…* relit un tel dessin comme symbole
entier, avec ses points de connexion et ses réglages, même modifié par un autre programme. Les textes à côté d'un
point de connexion sont sa désignation et ses champs ; les modifier modifie le point de connexion :
`DESIGNATION_SIDE` (`auto`, `left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` ou certains de
`up right down left`), `INTERNAL` (`yes`, `no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`,
`return`, `pilot`, `suction`, `leakage`, `measuring`, `passage`) et `WHEN` (sa condition). Un groupe copié est un
nouveau point de connexion. Inkscape montre les calques *Graphics*, *Bridges* et *Connection points* ; une ligne sur
*Bridges* d'un point de connexion à un autre est un pont. Avec *Points de la grille*, l'export ajoute la grille
sur un calque verrouillé, qui n'est pas importé.
Des autres dessins, les dégradés
viennent en contours ; la transparence, les filtres et les masques ne sont pas lus.
Un élément sélectionné montre des **poignées** comme les formes d'une page : les coins et
milieux des bords des rectangles, les coins des images (le rapport d'aspect est
conservé), les extrémités et sommets des lignes et polylignes, les extrémités et le milieu d'un arc, quatre points d'un cercle
pour son rayon. Sa **poignée de rotation** ronde le fait pivoter par pas de 15° (1° avec
Alt enfoncé) : les graphiques et images autour de leur milieu, les textes, champs et
blocs d'attributs autour de leur position. La largeur et la hauteur des rectangles et
des images et la longueur des lignes se saisissent dans ses propriétés.
Un rectangle, un polygone ou un cercle a un **contour** et un **fond**, chacun avec sa couleur ; le
contour a une épaisseur de trait, peut être en tirets et, sur une forme remplie, être omis. Tant qu'un
outil de dessin est choisi, les propriétés sont celles de ce qu'il dessine ensuite ; avec plusieurs
éléments sélectionnés, elles montrent ce que tous possèdent, et une modification s'applique à tous.
Le menu contextuel de la sélection change sa place dans l'ordre de dessin (**Ordre**) et l'aligne
(**Aligner**, **Répartir**) ; tant que rien n'est sélectionné, le volet montre les propriétés du symbole lui-même.
Une **image de l'article** (outil *Image de l'article*, deux coins de sa zone) réserve la
place de la photo produit d'un article du matériel, comme un champ celle d'un texte :
l'image de son article principal, de l'article à une position de sa liste d'articles ou
de l'article de la fonction. L'image remplit autant de la zone que son rapport
d'aspect le permet, centrée et droite, de sorte qu'un seul symbole montre n'importe quel
article sur une page de vue d'ensemble, de réseau ou de bus ; un article sans image
montre l'image de remplacement choisie, ou rien. Elle est dessinée sur la page et dans
les exports PDF et SVG (un export DXF en contient le cadre) et suit aussitôt une
nouvelle image de l'article.
Un symbole placé de la bibliothèque (un symbole personnel ou un symbole EPLAN importé)
peut être dessiné plus grand ou plus petit : **Échelle** dans ses propriétés (ou
`update_symbol` avec `scale`, 0,1 à 10) met à l'échelle ses graphiques et ses points de
connexion, tandis que ses textes gardent leur taille, afin que les symboles importés
s'accordent au dessin ; les fils à ses points de connexion suivent.
Un symbole placé peut être **remplacé** par un autre symbole de la bibliothèque :
**Remplacer le symbole…** dans le menu contextuel des symboles sélectionnés, ou le bouton
à côté du nom dans leurs propriétés, ouvre un sélecteur avec un aperçu de chaque symbole
qui convient, ceux de la même catégorie en premier et, sauf désactivation, ceux ayant
autant de points de connexion et de la même catégorie de fonction (des contacts pour un
contact) ; les symboles ayant plus de points de connexion et les symboles retirés ne sont
pas proposés ; une recherche avec `*` et `?` le restreint, un double-clic
ou Entrée remplace, tous les symboles sélectionnés en une seule étape d'annulation
(`update_symbol` avec `symbol`, `list_symbol_replacements` liste les symboles qui
conviennent). Son repère d'appareil, sa désignation (adresse API, numéro de borne), son texte de
fonction, les désignations de ses points de connexion, les propriétés placées et les
articles restent, et les fils à ses points de connexion suivent ceux du nouveau symbole
dans leur ordre. Un symbole de la bibliothèque prend l'échelle de l'ancien, sauf si sa
clé en donne une autre (`user:x@0.5`). Les points de connexion que le nouveau symbole
n'a pas laissent leurs fils ouverts ; une définition de fonction qui ne convient pas au
nouveau symbole est supprimée. Les potentiels, points d'interruption, jonctions et
graphiques ne sont échangés qu'avec des symboles de leur propre type, car leur
désignation nomme le réseau ; les boîtes d'appareil et les symboles dont le propre
symbole de bibliothèque manque ne sont pas échangés.
Un symbole qui ne doit plus être utilisé est **retiré** : **Retiré : n'est plus proposé pour de nouveaux placements** dans
ses propriétés dans l'éditeur de symboles (commande `retire_symbol_definition`, avec `retired` à false pour le proposer à
nouveau). Le centre d'insertion, ses favoris et Remplacer le symbole l'omettent, même si son nom exact est recherché ;
l'éditeur de symboles l'affiche toujours. Les pages qui le contiennent restent telles quelles et sont copiées et collées ;
une commande qui nomme sa clé le place, de même que les articles et macros qui l'utilisent. `list_symbols` ne le nomme que
pour sa clé ou son nom exact, avec `retired`. Un symbole retiré dans la bibliothèque maître l'est dans le projet à la
prochaine synchronisation ; une copie de ce symbole (*Dupliquer*) ne l'est pas.
**Supprimer** dans l'éditeur de symboles retire du projet un symbole qui n'est pas placé (commande
`delete_symbol_definition`). Si des articles du projet le nomment, par une fonction, comme symbole propre ou sur les plans
d'installation, l'éditeur les liste d'abord et demande confirmation ; la commande les liste dans sa réponse (`parts`). Les
articles gardent la clé, et le symbole intégré du type le remplace. Un nouveau nom (`rename_symbol_definition`) ne change
rien aux articles, qui nomment le symbole par sa clé.
**Remplacer tous les N symboles de ce type** dans ce sélecteur remplace tous les
placements de ce type de symbole dans le projet (un facteur d'échelle est ignoré),
chacun gardant son échelle, en une seule étape d'annulation (`replace_symbol_for_all`) ; les placements sur les
pages libérées, sur les pages verrouillées par d'autres utilisateurs et sur les pages qu'une section de travail retient restent
inchangés ; le sélecteur dit avant combien une section en retient.
Sans rien sélectionner sur les pages, le panneau **Remplacer des symboles en masse**
(ruban **Données de base**, groupe **Symboles**, ou **Affichage › Panneaux**) liste chaque
symbole placé dans le projet avec le nombre de ses placements (`list_symbol_types`). En
choisir un liste ses placements par page avec leurs repères et leurs textes de fonction,
tous cochés : **Aucun**, **Tous**, **Page actuelle seulement** et la case d'une page le
changent, **Afficher** mène à un placement. Les symboles qui conviennent à tous sont
proposés comme dans le sélecteur, et **Remplacer N symboles** dessine les placements cochés
avec celui choisi en une seule étape d'annulation ; les placements sur les pages libérées et
générées et sur les pages verrouillées par d'autres utilisateurs sont comptés et restent
inchangés.
**Placer dans une autre représentation** (menu contextuel d'un symbole sélectionné d'un
appareil, ou le ruban à côté de **Remplacer le symbole…**) dessine sa fonction une fois de
plus : le clic suivant sur une page place le symbole unifilaire d'un symbole multifilaire
(ou l'inverse), sur une page de vue d'ensemble le propre symbole de la fonction. Le nouveau
symbole affiche les données de la fonction (`place_function`) ; un refus (un type déjà
dessiné, une page qui ne l'admet pas) est affiché.
La valeur d'une ligne d'un bloc d'attributs peut être calculée : une **propriété de bloc**
du projet a un format. **Format…** (dans la ligne du bloc d'attributs, dans la **Base de
propriétés** ou dans le ruban) le modifie comme texte ou, dans l'onglet **Éléments**,
comme liste de ses parties et variables : chaque ligne a son champ, un choix de propriété
pour une propriété et des boutons pour la déplacer ou la supprimer ; **Ajouter une propriété**
ajoute une propriété comme nouvelle partie, et **Ajouter** propose textes, fonctions,
conditions, un **Texte de séparation** (dans un join) et variables. Les erreurs et les étapes
estimées s'affichent à chaque modification ; un enregistrement est une seule étape d'annulation.

Un format peut aussi définir une **liste**, par exemple les points d'E/S d'une carte ou les points de connexion d'un
appareil : il commence par `each point in connection_points`, et chaque ligne suivante est une partie d'une entrée
(`name: point.name`). Chaque entrée a alors ses propres textes (`user.points[2].name`). La grille des propriétés montre la
liste en une ligne qui s'ouvre sur ses entrées, et **Tout placer** sous **Placement des propriétés** place tous les textes en lignes à côté
du symbole. L'onglet **Galerie** de la **Base de propriétés** contient des formats prêts à l'emploi, comme un tableau des
E/S d'automate, une liste des E/S d'automate ou le câblage d'un appareil, avec un aperçu ; un format ne fait partie du
projet qu'après **Ajouter au projet**.

L'onglet **Définitions de propriétés** compte où chaque propriété utilisateur est utilisée et filtre la liste sur les
propriétés utilisées, inutilisées ou obsolètes. **Rechercher les utilisations** liste les objets qui ont une valeur et
les formats, éléments de bibliothèque, paramètres et révisions qui nomment la propriété ; **Afficher** va à un objet sur
sa page. **Supprimer les inutilisés** supprime exactement les propriétés que rien n'utilise, en une seule étape
d'annulation ; une propriété utilisée ne peut pas être supprimée. Une propriété marquée **Obsolète** garde ses valeurs
et les affiche, mais n'est plus proposée pour un nouvel usage.

Le texte de fonction ne contient que ce qui a été saisi. **Texte de fonction automatique** montre ce texte et, là où rien
n'a été saisi, ce que donne un format ; sans format, c'est le texte de fonction de chemin de la colonne. **Format du texte
de fonction automatique** se fixe pour le projet, dans une définition de fonction ou pour une seule fonction. Avec
`connection_points.signal_target`, il suit le signal à travers les bornes, les connecteurs et les points d'interruption,
aussi vers d'autres pages, jusqu'au premier appareil qui l'interrompt : une entrée d'automate montre alors le texte de son
capteur. `enter_automatic_function_texts` saisit les textes là où il n'y en a pas, pour qu'ils restent quand le circuit
change.

L'éditeur de symboles montre aussi les entrées d'une liste : choisissez-en une pour une ligne d'un bloc d'attributs, et
**Répéter** copie les textes, cadres et lignes sélectionnés pour les entrées suivantes, comme ci-dessous pour les points
d'E/S. **Position comme renvoi** est l'emplacement d'une fonction aussi court qu'un renvoi sur la page qui le montre
(`/4.2`).

Le symbole d'une carte d'API ou sa vue d'ensemble peut montrer les points d'E/S de l'appareil : **Adresse du point
d'E/S [n]**, **Description du point d'E/S [n]** et **Emplacement du point d'E/S [n]** sont l'adresse, le texte de
fonction et le renvoi du n-ième point, triés par adresse. Ils suivent les points, où les valeurs se modifient ; un
numéro pour lequel la carte n'a pas de point ne montre rien. Un symbole qui porte toutes les voies d'une carte montre
à la place l'adresse et le commentaire de sa n-ième voie, sans emplacement. L'emplacement est un lien vers le point :
Ctrl + clic dans l'éditeur, un clic dans le PDF. **Ajouter les textes d'un point d'E/S** (menu contextuel de l'éditeur
de symboles) place les trois textes du point suivant. Quand ils sont sélectionnés, **Répéter** sous **Points d'E/S**
copie la sélection, cadres et lignes compris, pour le nombre de points et à la distance indiqués.

## Contribuer un symbole

Les symboles livrés sont des fichiers de bibliothèque du code source, un fichier JSON par symbole dans le dossier de
sa norme : `crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` ou `general`). À l'exécution, ils sont
en lecture seule ; un projet en modifie une copie. Un nouveau symbole livré est un tel fichier, son numéro d'article
et les traductions de son nom ; il ne demande aucune modification du code Rust :

1. Dessiner le symbole dans l'éditeur de symboles d'un projet et l'y vérifier (points de connexion sur la grille,
   fonction, lettre d'identification).
2. **Exporter comme symbole livré…** sous ses propriétés : choisir la norme, la clé (par défaut : la clé sans
   `user:`), la catégorie du centre d'insertion et, pour un appareil, le modèle de fonction (par défaut : celui du
   symbole intégré qu'il copie), puis **Exporter…**. Le fichier est celui qu'un dossier de projet écrit pour le
   symbole sous cette clé, sans sa bibliothèque ni sa clé de tri.
3. Placer le fichier dans le dossier de sa norme. Le fichier d'ordre `symbol.order.json` à côté peut rester tel quel :
   un symbole qu'il ne nomme pas vient après ceux qu'il nomme.
4. `cargo run -p openecraft-model --example number_items` donne au symbole son numéro d'article figé, une ligne ajoutée
   à `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Ajouter le nom du symbole avec ses traductions allemande, française et espagnole à un fichier de catalogue
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) et lancer `cargo run -p openecraft-i18n --example tidy`.
6. Ouvrir une pull request avec ces changements ; `cargo test` vérifie le fichier (canonique, nommé d'après sa clé,
   dans le dossier de sa norme), son numéro et son nom.

La ligne de commande fait de même :

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Une clé qu'un symbole livré a dans d'autres normes donne un autre dessin de celui-ci dans la norme choisie, comme le
sont les bornes suisses carrées de `ch` : il garde les points de connexion de la clé (les mêmes repères aux mêmes
endroits), son modèle de fonction et sa classe, afin qu'un projet qui change de norme garde ses liaisons, et il garde
le numéro d'article de la clé. Sont refusés une clé que la norme choisie dessine déjà, dans `general` une clé qu'une
autre norme dessine (Général contient les symboles qu'aucune autre norme ne dessine), une ancienne clé d'un jeu
national ou de NFPA, un symbole avec des problèmes que l'éditeur affiche, la catégorie *Symboles utilisateur* et un
symbole d'appareil sans modèle de fonction.

Les fichiers sont la seule source des symboles livrés : un symbole livré se modifie dans son fichier, et c'est de là
que son nom est vérifié par rapport au catalogue et aux polices. Les anciennes clés des jeux nationaux et de NFPA
(`gb_coil_km`, `ch_term`, `nfpa_no`) sont listées dans `symbol.aliases.json`, à côté du dossier de la norme dont
elles nomment le dessin.
