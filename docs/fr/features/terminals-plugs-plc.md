# Borniers, connecteurs, API et marquage

Les borniers avec bornes à étages et accessoires, les connecteurs, les cartes API avec l'échange vers les outils de programmation d'API, et les repères pour l'atelier.

Une nouvelle borne rejoint avec le numéro suivant le bornier de la dernière borne placée ou sélectionnée ; sans celle-ci, elle commence au numéro 1 un nouveau bornier avec le prochain repère libre (`-X2` quand `-X1` existe), nommé selon le format des repères d'appareil du projet.

Avec un **sens de recherche** (Gauche, Droite, Haut ou Bas), une nouvelle borne rejoint plutôt le bornier de la borne la plus proche dans ce sens depuis l'endroit où elle est placée, et un contact ou une autre fonction sans repère propre prend le repère de l'appareil le plus proche portant sa lettre ; s'il n'y en a aucun dans ce sens, elle commence un nouveau bornier ou un nouvel appareil, et tant qu'elle est attachée au curseur elle affiche le repère qu'elle prendra ou `-X?`. Le projet le définit avec le paramètre *Sens de recherche de la reprise du bornier et du repère* (`set_setting search_direction Left`, aussi au niveau de l'entreprise, du poste de travail ou de l'utilisateur), une page le remplace par la propriété du même nom (`set_properties` avec `page.search_direction` ; vide : comme le projet). Sans sens de recherche, les bornes et les contacts rejoignent comme avant le dernier bornier ou appareil placé. Un repère repris est déterminé de nouveau quand la fonction est déplacée : déposée dans la rangée d'un autre bornier, une borne le rejoint, avec le prochain numéro libre si le sien y est pris. Un repère saisi lui est propre et reste ; *Reprendre le repère* dans les propriétés (`adopt_device_tag`) revient au repère repris. Les bornes des blocs à étages gardent leur bornier, les points API leur carte. Dans une boîte d'appareil, une fonction ne reprend le repère que des fonctions de la même boîte, sinon celui de la boîte. La propriété *Sens de recherche de la reprise du repère* (`function.tag_search_direction`) fait chercher une fonction en travers du sens de sa page (*En travers* : en haut au lieu de gauche, en bas au lieu de droite) ou prendre son repère des seules boîtes d'appareil (*Boîtes d'appareil seules*). Maj maintenue à la fin d'un déplacement (*Raccourcis clavier…* ; `keep_tags` de `move_items`) laisse les repères tels quels. La vérification *Repères repris* (`tag_adoption`) nomme les fonctions sans voisin et celles dont le voisin a maintenant un autre repère.

## Éditeur de borniers

Ordre des bornes (monter / descendre, trier ; `move_terminal` place une borne devant une autre, et une nouvelle borne prend sa place parmi ses voisines selon sa désignation), renumérotation 1 … n,
**ponts** (les bornes pontées partagent leur potentiel), bornes de réserve (dans le plan
de bornes et la nomenclature) ;
chaque borne a son article : les bornes PE prennent l'article du bornier dont les données
techniques contiennent `Terminal type: PE`, toutes les autres son article de passage
(nomenclature, longueur du bornier dans l'armoire, points de connexion par borne) ;
**accessoires automatiques** d'après les données techniques des articles de borne
(`End bracket: …`, `End plate: …`,
`Jumper: …` avec des articles de pont `Poles: n` ; un article de butée d'arrêt dans la
liste d'articles du bornier, groupe de produits `End bracket`, remplace celui des données
techniques, où qu'il figure dans la liste) : une butée d'arrêt aux deux
extrémités, un flasque d'extrémité après la dernière borne de chaque article, des ponts
enfichables de la plus courte longueur qui convient (coupés s'ils sont plus longs, dents
cassées aux bornes intermédiaires) – dans la nomenclature, le plan de bornes,
l'implantation d'armoire (2D / 3D) et la vérification ;
la fenêtre des borniers montre le bornier sur le rail avec ses ponts et possède un
commutateur pour les accessoires automatiques.
**Bornes à étages** : une borne à l'étage 2 ou supérieur se trouve sur le bloc de la
borne qui la précède (un article par bloc, données techniques `Levels: 2`) ; le plan de
bornes liste chaque étage, la disposition sur le rail et la nomenclature comptent les
blocs, et la vérification signale plus d'étages que l'article n'en a. Dans l'implantation, une borne d'un étage supérieur est câblée aux points de raccordement de son bloc, même avec une désignation propre. L'étage peut aussi être réglé sur le symbole de la borne lui-même (`set_terminal` avec
`id`, l'id du symbole donné par `get_strip` ; un numéro de borne comme `3@2` dans la
table des bornes, les propriétés, la fenêtre des borniers, `set_properties` ou le libellé
de `place_symbol` / `update_symbol` ; le champ *Étage de borne* des propriétés ; ou le
champ `level` du symbole dans le fichier du projet), de sorte que des bornes de même
désignation sur plusieurs étages, comme sur les schémas où chaque étage d'un bloc
s'appelle `3`, restent des bornes à part : chacune est une borne distincte dans la
netlist sous sa clé (`3@2` pour l'étage 2), le bornier la place sur le bloc de sa
désignation (une désignation, un bloc ; un bloc dessiné seulement à ses étages supérieurs
ne liste que ceux-ci), et les références (liste des connexions, plan de raccordement des
bornes, plan de bornes, netlist KiCad, recherche, table des bornes) nomment les étages
supérieurs `-X1:3@2`. Seuls `@1` à `@9` juste après une désignation sont un étage, `@1` ramenant un étage
propre du symbole à 1 ; un libellé comme `1@0` reste tel quel, et un numéro seul est le libellé, comme toujours. La table des bornes, `set_properties`
et les propriétés montrent la clé, et ce qu'on y écrit est la clé : un numéro seul ramène
une borne qui a un étage propre à l'étage 1. La désignation d'une borne (son libellé,
*Désignation*, le libellé de `update_symbol`, la colonne des bornes de la fenêtre des
borniers) garde un étage propre, vérifiée comme une clé. Dans la fenêtre des borniers et les propriétés, un numéro de
borne avec `@` est pris en compte avec Entrée ou en quittant le champ (Échap
l'abandonne), et le champ d'étage transmet son étage en relâchant ou en quittant le
champ. Une
désignation tient ses étages soit du bornier, soit de ses symboles ; une modification qui
les mélangerait, ou un changement d'étage qui donnerait une même clé à deux symboles, est
refusé avec la raison, et seules les bornes des pages de schéma ont des étages. La
vérification signale une désignation avec des étages des deux endroits, un bloc avec deux
bornes au même étage et un étage du fichier de projet qui n'est pas de 1 à 9 (il compte comme aucun étage, comme
0 ; un étage qui n'est pas un nombre entier jusqu'à 255 disparaît à l'enregistrement). Un pont est une chaîne de liaisons entre
bornes : il relie exactement les bornes qu'il lie, aussi sur un même étage d'un bloc à
l'autre, et reste sur elles quand elles changent de désignation, d'étage ou de place ;
supprimer une borne au milieu d'un pont relie ses voisines. Dans la fenêtre des borniers et le champ *Étage de borne*, une borne dont une autre
borne du schéma a aussi la désignation reçoit le nouvel étage sur son propre symbole, de
sorte que des bornes placées comme `3`, `3`, `3` deviennent une à une les étages d'un
bloc (un placement supplémentaire d'une borne est la même borne) ; une désignation avec
des étages sur ses symboles le reçoit sur le symbole de la ligne, toute autre par le
bornier, comme avant. Une désignation qui tient son étage du bornier le garde là :
l'étage 1 le reprend d'abord. La
renumérotation et la copie d'un bloc gardent ses étages sous un même numéro, et la liste
des révisions nomme un étage modifié. Un bornier placé en entier dans l'implantation
prend la longueur de ses blocs après un changement d'étage (`set_terminal`, `set_properties`, `place_symbol`,
`update_symbol`, la fenêtre des borniers, les propriétés, la table des bornes) et après `set_strip` avec
`order` ou `spares`, `renumber_strip`, une nouvelle désignation, le nombre de bornes de réserve et le déplacement, le tri et la renumérotation dans la fenêtre
des borniers (les accessoires la laissent telle quelle). Dans l'implantation, les étages supérieurs arrivent sur les points de
raccordement de leur bloc (les articles n'ont pas de points par étage), et un fil entre
deux étages d'une désignation est traité comme un fil entre deux bornes du bornier. **Types de pont** :
ponts enfichables (données techniques `Jumper`), ponts à cavalier (`Saddle jumper`) et
ponts filaires (n'importe quel étage, sans article) ; les ponts enfichables et à cavalier
doivent rester sur un seul étage. **Pas de fil là où il y a un pont** : les bornes sur un pont (autre que
filaire), sur une barre ou sur le rail de montage sont déjà reliées ; une ligne entre deux
d'entre elles figure donc dans la liste des connexions comme ce pont et n'est ni câblée,
ni coupée, ni repérée, et une chaîne d'appareils ne reçoit pas de second fil vers elles ;
un conducteur de câble reste un conducteur. Un fil entre deux bornes d'un même bornier (un pont filaire, ou une ligne sans pont) est câblé : il figure avec sa longueur dans la liste de contrôle du câblage, comme liaison interne au bornier qui ne passe pas par les goulottes. Commandes :
`list_strips`, `add_strip`, `add_spare_terminal`, `get_strip`, `set_terminal`, `set_terminal_part`, `set_jumper_kind`, `jumpers_from_drawing`, `set_strip`,
`move_terminal`, `set_terminals_open`, `swap_terminal_sides`, `move_terminals`, `sort_strip`, `join_terminals`, `split_terminals`, `optimize_terminals`, `set_main_terminals`, `set_area_part`, `list_area_parts`, `number_terminals`, `list_member_numberings`, `set_member_numbering`, `renumber_strip`, `renumber_jumpers`.

**Ponts à partir du dessin** (fenêtre des borniers, *Lignes dessinées entre bornes*) : une ligne dessinée entre deux bornes d'un bornier qui se trouvent côte à côte au même étage et ont le même article devient un pont à cavalier, un pont enfichable ou une barre de cuivre avec *Faire des ponts de ces lignes* (`jumpers_from_drawing`). La fenêtre nomme chaque ligne qui reste un fil et pourquoi : d'autres bornes ou un flasque d'extrémité entre les deux, des étages différents, des articles différents ou une borne qui n'accepte pas ce type de pont. Les lignes restent dans le dessin et sont alors listées comme ce pont.

**Article d'une borne** : une borne peut avoir un article propre au lieu de celui du bornier. Dans l'onglet *Articles* d'une borne, *S'applique à* indique si un article choisi vaut pour cette borne, les bornes sélectionnées ou le bornier entier, et *Revenir à l'article du bornier* retire à la borne son article propre ; plusieurs bornes sélectionnées affichent la même carte. Les autres bornes gardent leur article ; seules les bornes sans aucun article prennent le premier que reçoit le bornier, ce qu'un message indique. Un article qui n'est pas une borne, comme une butée d'arrêt, un flasque d'extrémité ou un pont, est refusé. Commande : `set_terminal_part`, avec `terminals`, `ids` ou `whole_strip`, et `part` (sans lui : de nouveau l'article du bornier).

**Plan de bornes : câblage, barres, couleurs.** À côté de tous les appareils de son
potentiel, le plan de bornes nomme les appareils câblés directement à chaque côté avec
câble et conducteur (*Câblé externe*, *Câblé interne*), le conducteur (*Type de
conducteur* : `L1`, `L2`, `L3`, `N`, `PE`) et le type de son pont (*Type de pont*, sous forme de code : `plug_in`, `saddle`, `wire`, `busbar`, `rail`). Le graphique lit ces colonnes ; la forme de tableau les omet, sauf si le formulaire du rapport les nomme ; une borne câblée depuis un
disjoncteur reçoit le conducteur de phase de son pôle, et chaque N d'un interrupteur
différentiel garde son propre nom de potentiel (`N.FI1`). Les appareils nommés sont des
liens vers leur page, dans le bleu des renvois. Par défaut seuls les appareils câblés
directement sont nommés : dans les propriétés de la page, *Seulement les appareils câblés
directement* désactivé nomme tous les appareils du potentiel, *Numéros des ponts*
désactivé masque les numéros des ponts, et avec la forme graphique *Conducteurs aux
couleurs de la CEI 60445* dessine L1 marron, L2 noir, L3 gris, N bleu et PE vert-jaune ;
sans, tout est noir comme imprimé et rien ne se perd, car le conducteur est écrit à
chaque borne. Les ponts reposent sur les bornes, chaque type reconnaissable à sa forme
(barre et rail de montage une barre épaisse, pont enfichable une barre, pont à cavalier
une double barre, pont filaire en tirets), avec une légende. **Barres** : le type de pont
*Barre de pontage* (`set_jumper_kind kind=busbar`) est la barre sur laquelle sont
montées les bornes N ou PE d'un tableau – un seul étage, bornes PE permises, pas
d'article de pont ; une barre N interrompue est une barre par section. Une barre touche
chaque borne sur laquelle elle repose : une barre qui passe une borne qui n'en fait pas
partie est signalée par la vérification des borniers ; la nomenclature compte sa longueur
en mètres (donnée technique `Busbar` de l'article de borne : l'article de la barre, les
largeurs des bornes sa longueur). Les numéros de
pont ne sont pas enregistrés : les chaînes sont numérotées 1 … n d'elles-mêmes dans l'ordre
du bornier, donc *Renuméroter les ponts 1 … n* dans la fenêtre du bornier
(`renumber_jumpers`) ne change rien. **PE par le rail
de montage** (fenêtre du bornier, `set_strip pe_rail=true`) : les bornes PE du bornier
touchent le rail de montage et sont reliées entre elles et à celles des autres borniers
de ce type du même tableau (l'armoire où ils sont placés, sinon leurs repères sans le
dernier aspect produit : `=HV+HWR-XPE`, `=HV+HWR-X1` : tableau `=HV+HWR`) ; le plan
les nomme *rail de montage*. La vérification *Conducteurs aux points de serrage des
bornes* donne une indication lorsque plus d'un conducteur aboutit à un point de serrage
d'une borne dont l'article ne dit rien de ses points de serrage (il faut une borne avec
plus de points de raccordement, un pont ou un embout double). Le symbole *Borne à quatre
points de raccordement* a deux points de serrage de chaque côté : un conducteur à chacun,
le plan de bornes nomme les deux conducteurs d'un côté.

**Constats d'un bornier** : la fenêtre des borniers liste ce que le contrôle du projet a trouvé sur les bornes du bornier, dont les ponts et les étages qui ne conviennent pas ; un clic mène à la borne. Tant que les constats sont d'un état antérieur, la fenêtre le dit, et *Contrôler ce bornier* met à jour ceux de ce bornier. En ligne de commande et via MCP : `check` avec `device` et le repère du bornier.

**Bornes ouvertes et fermées** (fenêtre des borniers, *Ouvrir les bornes* / *Fermer les bornes* pour les lignes marquées ; `set_terminals_open`) : une borne de
sectionnement, de commutation ou à fusible peut être ouverte. Ses deux côtés sont alors des réseaux séparés : quand un fil est mis en évidence,
dans les fenêtres des borniers, des connecteurs et de l'API, les tables, les brochages des connecteurs et les rapports et
définitions de rapport sur les mêmes objets. **Ce qui nomme quelque chose reste** : les numéros de fil, les couleurs et les sections, le potentiel écrit à un fil sur la
feuille et les variables d'un export API ne changent pas. La fenêtre des potentiels, la simulation, l'inspection et les fichiers d'échange voient la borne fermée. Le dessin la marque d'une croix, le plan de bornes de *(ouvert)* après le texte de fonction.
**Les calculs la considèrent fermée**, comme en service : protection, dimensionnement des câbles, charges, court-circuit, sélectivité et circuits de
l'installation. Leurs rapports nomment les bornes ouvertes dans une ligne à part, et le contrôle du projet liste chacune d'elles.

**Type d'une borne** (propriété *Type de borne* : traversée, sectionnement, fusible, commutation, diode, PE, N …) : la fenêtre des borniers l'a dans
la colonne *Type*, le plan de bornes dans *Type de borne* quand le formulaire de rapport la nomme, les définitions de rapport sur les bornes comme `type` et
`get_strip` comme `type`. Si aucun n'est saisi, il vient du symbole (bornes PE, N, de sectionnement et à fusible), sinon des données techniques
`Terminal type` de l'article, sinon c'est une borne de traversée. Le contrôle du bornier nomme aussi une borne dont les points sont reliés à l'intérieur
mais ont des types de potentiel différents (attribut `potential_type` des points).

**Adresse API derrière une borne ou une broche** : le plan de bornes et le plan de connecteurs ont la colonne *Adresse API* avec les adresses des points API auxquels mène une borne ou une broche, aussi à travers d'autres bornes, ponts et connecteurs. La forme tableau la montre quand le formulaire de rapport la nomme ; les définitions de rapport sur les bornes et les broches l'ont comme `plc_address`. Les potentiels d'alimentation ne nomment aucune adresse.

**Bornes dessinées en parties** (menu contextuel d'une borne, *Placer dans une autre représentation*, puis un clic sur une page de schéma ; `place_function`) : le nouveau symbole est une partie de la même borne. Il est câblé là où il se trouve et relié au potentiel de la borne ; un potentiel est ainsi disponible sur chaque page sans points d'interruption. Le bornier, les rapports et la nomenclature ont une seule borne, avec les appareils raccordés à toutes ses parties ; la désignation est celle de la borne, et une nouvelle partie montre les prochains points de raccordement libres de l'article (modèle de fonction, *Désignations des liaisons*) ; ils se modifient dans les propriétés. Le contrôle du bornier nomme un point de raccordement dessiné deux fois et un point que l'article n'a pas. Les références croisées mènent de la borne à ses parties et inversement. L'outil reste pour la partie suivante tant que l'article a des points de raccordement pas encore dessinés ; `distribute_terminal` les dessine tous en rangée, ou un nombre donné de parties. Une borne ouverte sépare ses parties comme ses propres côtés, et chaque partie est dessinée ouverte. Si la borne est supprimée, une partie prend sa place. `get_strip` donne les parties (`pieces`) de chaque borne.

**Optimiser les parties** (fenêtre du bornier, *Optimiser les parties…* ; `optimize_terminals`) réunit les représentations d'un bornier reliées entre elles en bornes complètes : jusqu'à ce qu'autant de points de raccordement soient raccordés que l'article en a. Ces points reçoivent les désignations de l'article. Cela vaut pour les lignes marquées, aussi pour des bornes dessinées une seule fois, ou pour toutes celles du bornier dessinées en parties. Les bornes normales, N, PE et de blindage peuvent recevoir chacune un article ; sans lui elles gardent le leur. Avec *Garder les désignations des bornes*, seules des bornes de même désignation sont réunies et aucune n'est divisée ; sans cela toutes sont réunies à nouveau et numérotées : dix représentations reliées et un article à quatre points donnent les bornes 1, 2 et 3. Aucun potentiel n'est séparé : là où une borne en devient plusieurs, elles reçoivent un pont. Sans autre réglage, les désignations, celles des points de raccordement et l'ordre du bornier restent ; *Placer côte à côte les bornes reliées* change l'ordre, pour les bornes PE seulement sur demande. Les étages d'une borne à plusieurs étages, les bornes ouvertes, celles placées seules dans l'implantation de l'armoire et celles de pages diffusées restent telles quelles et sont nommées avec la raison. Les bornes reliées à des canaux différents de fonctions de sécurité, ou l'une à un canal et l'autre à aucun, ne sont jamais réunies, ni une borne ouverte avec une fermée. La boîte de dialogue énumère ce qui va changer avant de le faire, `dry_run` le fait pour la commande. Les réseaux avant et après sont comparés : une exécution après laquelle un potentiel serait séparé ou deux seraient reliés est refusée et ne change rien.

**Numérotation selon une règle** (fenêtre des borniers et fenêtre des connecteurs, *Numéroter selon une règle…* ; `number_terminals`, `number_plug_pins`) : valeur de départ, pas, préfixe et suffixe, l'ordre (dans l'ordre affiché, page par page, étage par étage, par câbles externes et leurs conducteurs) et ce que deviennent les désignations avec lettres : elles restent, gardent leurs lettres avec un nouveau numéro ou cèdent la place au numéro. Un numéro par bloc change les étages `7`, `8a`, `9b` en `1`, `1a`, `1b`. Les bornes N et PE peuvent rester, avec ou sans numéro omis pour elles. On peut ne numéroter que les lignes marquées, ou que les désignations avec un `?` à la place d'un numéro ; les numéros de toutes les autres sont omis. La fenêtre montre chaque changement avant qu'il soit fait. Les ponts et les blocs restent sur leurs bornes, tout garde sa place sauf si le tri est choisi, et les broches d'un contre-connecteur couplé suivent, de sorte qu'elles s'enfichent toujours.

**Désignations des articles** (*Désignations des articles* ; `by_part` des commandes) donne aux bornes les désignations que nomment les modèles de fonction de leur article (article, *Fonctions*, colonne *Borne*) : dans une zone les modèles de son article, sinon ceux du premier article de borne du bornier qui en nomme, l'un après l'autre dans l'ordre du bornier. Les broches d'un connecteur prennent les repères de raccordement des fonctions de broche de ses boîtiers. Une borne sans modèle nommé reste telle quelle ; si deux zones donnaient la même désignation, la numérotation est refusée et les lignes d'une zone peuvent être marquées. L'import d'articles EPLAN apporte les désignations.

Une règle qui resservira se garde comme **schéma de numérotation**, un élément de bibliothèque avec un nom : *Enregistrer le schéma* dans la carte, *Schéma* en reprend un (`set_member_numbering`, `list_member_numberings` ; `number_terminals` et `number_plug_pins` avec `scheme`, les autres paramètres donnés modifient sa règle). Il sert aux borniers comme aux connecteurs, une norme du projet peut l'apporter, et enregistrer ou retirer un schéma ne renumérote rien.

**Déplacer et trier** (fenêtre des borniers et fenêtre des connecteurs) : les flèches d'une ligne marquée déplacent toutes les lignes marquées d'une place, avec les intervalles entre elles ; *Lignes marquées au début* et *Lignes marquées à la fin* les réunissent (`move_terminals`, `move_plug_pins`). *Trier* ordonne une fois le bornier ou le connecteur par désignation, page par page, par les câbles externes et leurs conducteurs, par ponts, de sorte que les bornes d'un pont se trouvent côte à côte, ou par numéro (`sort_strip`, `sort_plug_pins`). Les étages d'un bloc restent ensemble, un déplacement est une seule étape d'annulation et rien n'est renuméroté.
**Rapports d'un bornier** (fenêtre des borniers, *Rapports* ; `set_strip left_out_of=…`) : un bornier peut être laissé hors du plan de bornes, du plan de raccordement des bornes, de la vue d'ensemble des borniers ou de l'alignement des bornes, chacun pour soi. Partout ailleurs il reste un bornier : sur le rail, dans la nomenclature, dans la liste des réseaux et dans les contrôles. Les blocs de rapport perdent les pages d'un bornier laissé hors du rapport à leur prochaine génération. Vos propres définitions de rapport sur les bornes, les borniers et les éléments de bornier montrent chaque bornier ; le nom `listed` (`terminal.listed`, `terminal_strip.listed`, `strip_element.listed`) dit si le rapport intégré le montre, aussi comme filtre.

**Réunir et séparer des étages** (fenêtre des borniers, *Niveaux* pour les lignes marquées) : les bornes marquées deviennent les étages d'un bloc, ou de blocs de deux, trois ou quatre étages ; dix bornes par quatre donnent deux bornes à quatre étages et deux bornes simples. La première borne est en bas, ou en haut avec *Première borne à l’étage supérieur*. Un bloc est réuni avec tous ses étages, *Séparer en bornes simples* les remet côte à côte ; les désignations et les ponts restent. Les étages qui partagent une désignation sont numérotés avant d'être séparés. Commandes : `join_terminals`, `split_terminals`.

**Bornes principales et zones** (fenêtre des borniers, *En faire des bornes principales* pour les lignes marquées ; `set_main_terminals`) : une borne principale commence une zone du bornier qui va jusqu'à la borne principale suivante, un appareil sur le rail qui peut avoir son propre article (*Bornier sur le rail*, la liste des zones ; `set_area_part`). L'article compte une fois dans la nomenclature, et les bornes de la zone remplissent ses modèles de fonction dans l'ordre du bornier : un par fonction de borne, ou un par étage d'un article qui n'en a qu'une. Une borne au-delà du dernier modèle n'a pas d'article, est nommée par la vérification et n'en prend jamais un de la zone suivante ; `get_strip` liste les zones avec ce qui est libre. *Choisir un article…* dans la liste des zones ouvre la sélection d'articles avec les articles de borne qui conviennent : un modèle par borne de la zone avec assez de points de raccordement, et PE pour une borne PE (`list_area_parts`). Avec *Reprendre les désignations des points de raccordement* (`designations` de `set_area_part`), les bornes reçoivent celles des modèles qu'elles occupent ; une borne avec un autre nombre de points garde les siennes. Ce qui précède la première borne principale, et une zone sans article, a les articles du bornier. Un bloc est dans une seule zone, donc seule sa première borne peut être une borne principale. Sans *Utiliser les bornes principales* (`set_strip` avec `main_terminals`), le bornier est un seul appareil avec ses propres articles.

**Même numéro de fil des deux côtés** (fenêtre du bornier, `set_strip same_number=true`) :
les bornes du bornier sont des bornes de passage pour les numéros de fil. Lors de la
numérotation des liaisons, les fils des deux côtés d'une borne reçoivent un seul numéro,
celui du premier d'entre eux ; un numéro saisi à la main d'un côté est repris par les
autres. Avec *Un numéro par fil (entre deux points de raccordement)*, un côté prolongé
vers un autre fil garde ses propres numéros. La vérification *Câbles et numéros de fils*
avertit lorsque les côtés portent des numéros différents, p. ex. après l'activation de
l'option et avant une nouvelle numérotation des liaisons.

**Côté externe en bas** (fenêtre du bornier, `set_strip external_side=bottom`) : le côté supérieur
d'une borne est son côté externe dans le plan de bornes et les liaisons des bornes. Pour un
bornier dessiné entre les appareils de l'armoire au-dessus et le terrain en dessous, c'est le
côté inférieur.

**Inverser les côtés de bornes** (fenêtre des borniers, *Inverser les côtés* pour les lignes
marquées ; `swap_terminal_sides`) : le côté externe et le côté interne de ces bornes sont à
l'inverse de ce que dit leur bornier, p. ex. pour une borne dont le câble de terrain arrive de
l'autre côté. Le plan de bornes, le plan de raccordement des bornes et l'ordre par câbles externes
suivent, et la fenêtre signale une telle borne. Une seconde fois l'annule ; le dessin ne change pas.

Les **désignations des points de connexion** d'une borne (p. ex. `a` / `b`, `a` … `d` sur la
borne à quatre points de connexion) se saisissent dans *Propriétés › Points de connexion*
et sont dessinées aux extrémités de ses conducteurs, placées comme celles des autres
symboles ; les rapports et les listes nomment un point de connexion désigné après le numéro
de borne (`-X1:3:a`), un point sans désignation comme avant (`-X1:3`) (#796).

## Connecteurs

**Connecteurs** (*Appareils › Connecteurs…*, groupe de symboles *Connecteurs*) : broche
et douille (paire accouplée, deux points de connexion), broche mâle et douille femelle
(un chacune) ; repère = connecteur (`-X10`), désignation = broche. Les broches mâles et
femelles de même désignation sont accouplées : le potentiel passe, les deux côtés sont
des liaisons distinctes (numéros de fils, câbles). Un connecteur peut être couplé à un contre-connecteur d'un autre repère (`couple_plugs`, `uncouple_plugs` ; `get_plug`
nomme le contre-connecteur) : leurs broches de même désignation sont accouplées de la même façon, et la vérification
signale un contre-connecteur qui n'est pas un connecteur, qui n'existe plus ou qui n'est pas couplé en retour. Les broches sont numérotées par
connecteur lors du placement ; la fenêtre des connecteurs et le rapport *plan des
connecteurs* listent les broches dans l'ordre du connecteur (`move_plug_pin`, `move_plug_pins`, `number_plug_pins`, `sort_plug_pins` ; une nouvelle broche prend sa place selon sa désignation) avec le côté douilles, le
côté broches et le potentiel ; les articles avec des fonctions `Plug pin` donnent le
nombre de broches (les broches inutilisées sont listées comme réserve). La vérification
signale les broches placées deux fois et plus de broches que les articles du connecteur
n'en ont ; l'export KBL nomme l'article de boîtier des connecteurs avec toutes les
alvéoles de l'article.

**Contre-connecteur d'un autre repère.** Choisissez-le sous *Contre-connecteur* dans la fenêtre des connecteurs (*aucun*
le découple) ou avec `couple_plugs`. Le connecteur d'un appareil porte le repère de l'appareil devant le sien
(`-A1-X1`) et s'accouple de la même façon à un connecteur tel que `-X5`. Chaque broche montre le repère du
contre-connecteur et l'emplacement de la broche avec laquelle elle est accouplée (`-X5 /2.4`), un lien dans l'éditeur et
dans le PDF. Une broche que la définition du contre-connecteur possède et qu'aucune page ne montre est nommée par le
seul repère ; une broche sans partenaire ne montre rien. Dans une rangée de broches, la
première nomme le contre-connecteur, comme le repère, et les autres montrent le seul emplacement (`/2.4`). L'affichage et l'aspect du renvoi suivent les réglages des autres références croisées. Les
broches mâles et femelles d'un même repère n'en montrent pas.

**Définition d'un connecteur.** Un connecteur peut être défini avant qu'une broche soit placée : saisissez son repère sous
*Nouveau connecteur* dans la fenêtre des connecteurs (`define_plug`), ou appuyez sur *Définir* pour un connecteur qui a des
broches placées, que la définition reprend. La définition dit s'il s'agit d'un connecteur, d'un prolongateur ou d'une
embase et si ses broches sont mâles, femelles ou les deux, et contient un texte de fonction et les broches
(`add_plug_pins`, `remove_plug_pins`, `rename_plug_pin`). Un boîtier ajouté apporte les broches de ses définitions de
fonction ; son `Gender` donne leur côté. Les broches sans symbole sont listées comme non placées dans la fenêtre des
connecteurs, dans le navigateur de borniers et de connecteurs et sous *Non placés* : cliquez sur l'une d'elles ou
faites-la glisser dans la page. Une broche placée avec le repère du connecteur prend la première qui convient, sinon elle
est une broche de plus du connecteur. Supprimer la dernière broche placée laisse le connecteur ; supprimer l'appareil
le retire. La copie d'une broche est un nouveau connecteur avec toute la définition ; une broche coupée reprend sa place.

Les contacts sont des articles sur des broches (`set_plug_contacts`, ou la colonne *Contacts* de la fenêtre des
connecteurs). La nomenclature compte le boîtier une fois et chaque contact une fois par broche, que les broches soient
placées ou non. Des connecteurs définis avec des broches du même côté, tous deux mâles ou tous deux femelles, ne peuvent
pas être couplés, et la vérification signale plus de broches définies que le boîtier n'en a. Les connecteurs sans
définition fonctionnent comme avant. *Supprimer* dans la fenêtre des connecteurs (`delete_device`) supprime le connecteur
avec ses symboles et ses articles.

**Une ligne par côté.** La fenêtre des connecteurs liste chaque côté d'une broche sur sa propre ligne, mâle et femelle,
avec le boîtier, les contacts, la cible, le potentiel, le conducteur de câble et le texte de fonction de ce côté ; les
broches d'un connecteur couplé se trouvent à côté de celles du connecteur. *Contacts* dans une ligne définit les contacts
de son côté (`set_plug_contacts` avec `side`) ; ceux de l'autre côté restent. Un contact défini pour les deux côtés est
listé du côté que nomme son `Gender`, sans indication du côté mâle, et compté une fois. *Colonnes* choisit les colonnes,
et *Ajouter une propriété* en ajoute une avec une propriété de la broche ou du connecteur. Le choix est enregistré avec
une vue du projet (`plug_sides`), en une seule étape d'annulation : une vue intégrée est d'abord copiée dans le projet.
Une propriété de la broche est vide pour un côté sans symbole.

## Brochages des connecteurs et câbles plats

**Brochage** (fenêtre des connecteurs, export *Brochages des connecteurs (SVG)*
`pinouts`, commande `get_pinout`) : les faces d'accouplement du côté broches (mâle) et du
côté douilles (femelle, l'image miroir) avec chaque broche de l'article du connecteur à
sa place, remplie de la couleur du fil ou du conducteur de câble à la broche (réserves
vides), le détrompeur et un tableau des broches avec potentiel, cibles et conducteurs de
câble ; le survol d'une broche montre ses détails, un clic montre son symbole. La face
vient des données techniques de l'article de connecteur :
`Pin layout: circle 4` (broches sur un cercle, broche 1 à droite du détrompeur en haut,
comptées dans le sens antihoraire sur la face mâle comme dans l'IEC 61076-2-101),
`circle 7+1` (broches centrales en dernier), `circle 9+3` / `circle 11+5+1` (un anneau
intérieur, puis le centre), `row 8`,
`zigzag 10` (deux rangées, broches impaires au-dessus des broches paires : IDC),
`grid 2x5` (numérotées rangée par rangée), `cols 20x2` (numérotées colonne par colonne),
`dsub 9`, chacune au choix avec `+PE` ; pour toute autre face, les centres des broches en
mm : `points -3.5,2 3.5,2 0,-2` (face rectangulaire) ou
`round 0,9 -8,-3 8,-3` (face circulaire avec détrompeur). `Pitch`, `Coding` et `Gender`
(`male`, `female`, `hermaphroditic`) la complètent. Les broches numérotées d'un article
plus petit se trouvent à leur numéro (M8 à 3 broches : 1, 3, 4) ; les connecteurs sans
disposition sont montrés en une rangée.

Le catalogue contient, chacun en mâle et en femelle :

| Famille | Articles |
| --- | --- |
| Capteur / actionneur | M5, M8 (3 – 8 broches), M12 A, B (PROFIBUS), D, X (Ethernet 10 Gbit/s) et les codages de puissance S, K, T, L, 7/8" (3 – 6 broches) |
| Circulaire | M16 selon IEC 61076-2-106 (3 – 24 broches), M23 signal (12, 17, 19 broches), connecteurs de puissance M23 et M40 pour servomoteurs, connecteurs aviation GX12 / GX16 / GX20 |
| Vannes | DIN EN 175301-803 formes A, B et C, 2 + PE et 3 + PE |
| Rectangulaire | inserts pour connecteurs industriels lourds des séries A, D, E et Q avec PE, D-sub 9 – 37, DIN 41612 type C (32, 64, 96), connecteurs frontaux d'API (20, 40) |
| Carte | connecteurs femelles IDC et embases à boîtier 10 – 64, simple rangée 2,5 mm, double rangée 3,0 et 4,2 mm, borniers enfichables 3,5 / 5,08 / 7,62 mm |
| Données | RJ11, RJ12, RJ45, BNC |
| Engins mobiles | type DT étanche (2 – 12 broches) et système 1,5 mm (1 – 6 broches) |
| Puissance | CEE IEC 60309 16 / 32 / 63 A à 3, 4 et 5 pôles, connecteurs d'appareils IEC 60320 C5 – C20, Schuko, BS 1363, NEMA 5-15, L14-30, L21-30, connecteurs d'installation (3 – 5 pôles), connecteurs PV, connecteurs de batterie (hermaphrodites, 50 – 175 A), connecteurs banane de sécurité, connecteurs pour thermocouples |

**Câbles plats** (`Cable form: Flat` dans l'article de câble : câbles en nappe de 10 – 64
conducteurs au pas de 1,27 mm, câbles plats pour systèmes à festons) :
`connect_flat_cable` fait des fils d'un côté d'un connecteur des conducteurs du câble, la
broche n prenant le conducteur n. Les câbles en nappe (câbles plats avec un `Pitch`)
montrent des conducteurs gris avec le conducteur 1 en rouge sur les faces. La
vérification *Brochages des connecteurs et câbles plats* signale les broches que
l'article du connecteur n'a pas, les conducteurs d'un câble plat sur un connecteur IDC
(`Termination: IDC`) qui arrivent sur une autre broche et les câbles plats dont le nombre
de conducteurs diffère du nombre de broches du connecteur IDC.

## Navigateur de borniers et de connecteurs

**Navigateur de borniers et de connecteurs** (onglet de navigateur *Borniers /
connecteurs*) : les borniers avec leurs bornes dans l'ordre du rail (étages des blocs à
étages) et leurs réserves, les connecteurs avec leurs broches et leurs cibles et les
broches inutilisées des articles de connecteur ; un clic montre un élément placé, les
réserves et les broches inutilisées se glissent dans la page. Le bouton à côté de
*Borniers* (ou **Nouveau bornier…** dans Appareils › Bornes et dans la liste des
borniers de la fenêtre des borniers) crée un bornier sans bornes ; **Ajouter une borne
de réserve** dans le menu d'un bornier en ajoute une à sa fin, prête à être glissée
dans la page.

*Afficher en liste* à côté de *Connecteurs* liste les côtés des broches de tous les connecteurs au lieu de l'arborescence :
le champ au-dessus les filtre, un clic sur un en-tête trie, *Colonnes* choisit les colonnes et *Choisir la vue* prend une
autre vue de la racine `plug_side`, avec son filtre, son tri et ses groupes. La liste et la fenêtre des connecteurs
montrent les mêmes colonnes.

**Bornes selon un modèle** (**Générer des bornes…** dans le menu d'un bornier du navigateur et dans la fenêtre des borniers ; `generate_terminals`) : les désignations de la première borne, séparées par des virgules et avec l'étage du bas en premier, et le nombre de bornes. Le premier nombre de chaque désignation est incrémenté : 1, 1a, 1b, 1PE pour quatre bornes donne 16 désignations sur quatre bornes à quatre étages. Une plage à la fin dit la même chose en une ligne (`1,1a,1b,1PE,2-4PE`, ou `1-6` pour six bornes). Avec *Chaque désignation est une borne à part* elles se trouvent côte à côte. Une désignation avec PE est une borne de terre. Le dialogue liste ce qui est créé, et une désignation que le bornier a déjà est refusée. Les bornes sont aussitôt sur leur bornier, sur le rail, dans la nomenclature et comme bornes de réserve dans le plan de bornes, mais encore sur aucune page. Le navigateur liste chacune comme *non placée* : glissée dans une page ou placée avec `place_unplaced_function`, elle reste la même borne sur son bloc, et **Supprimer la borne** dans son menu l'enlève. Les ponts et les étages se règlent une fois la borne placée.

## Navigateur API

**Navigateur API** (onglet de navigateur *API*) : les cartes avec leurs canaux dans
l'ordre des adresses, ceux qui sont placés avec le texte de fonction et les appareils
raccordés (un clic montre le symbole), les canaux libres des cartes ayant une description
d'appareil à glisser dans la page.

## Vue d'ensemble API

Sélectionnez une fois la carte importée sous **Centre d'insertion › Appareils**, puis cliquez sur la feuille pour chaque canal successif. Pour une EL1008, les clics un à huit partagent un repère de carte. Le neuvième clic commence le canal 1 sur une autre carte. Échap termine le placement. Dépliez **Représentations** quand une variante de câblage particulière est requise : les variantes sont groupées par type de représentation, celles qui conviennent à la page ouverte en premier, et portent le nom de leur description dans la macro ; un aperçu plus grand s'affiche tant que le pointeur est sur l'une d'elles, et l'icône d'avertissement énumère ce que l'importation n'a pas pu associer.

Un EMA isolé avec des définitions de canaux reconnues a une entrée sous **Symboles** et utilise la même séquence de placement. Importez son XML d'article pour obtenir un article de catalogue, l'affectation à la nomenclature et les dimensions pour l'armoire.

Les macros analogiques Beckhoff avec un signal identifiable et ses bornes associées produisent un seul point API. Sur l'EL3174, l'entrée de tension `U1` utilise la borne 1 pour le signal et la borne 9 pour sa référence. Les deux bornes peuvent être câblées séparément. Les représentations en mode courant sont des alternatives pour les quatre mêmes canaux. Utilisez le Centre d'insertion pour sélectionner une représentation particulière. La vue d'ensemble API indique la borne du signal, et le réadressage de la carte laisse intactes les étiquettes des canaux analogiques. Les déclarations de variables TwinCAT conservent le type de données fourni. Les canaux sans type de données déclaré restent disponibles sur la feuille et dans la vue d'ensemble.

Pour les Beckhoff EL1008 et EL2008, importez le XML d'article avec l'EMA correspondant à côté. Placez un article sur le schéma pour utiliser son prochain canal disponible, ou choisissez un canal multifilaire particulier dans le Centre d'insertion. Les canaux de la même famille de macros partagent un repère de carte. Une fois les huit placés, le prochain dépôt par défaut commence une autre carte. Le navigateur API liste les canaux restants après le premier placement. La vue d'ensemble API modifie les adresses et les textes de fonction. Le réadressage utilise l'ordre des canaux importé même quand les points sont placés dans le désordre. Par exemple, le canal 2 utilise la borne physique 5 et le bit 1. Fixez un autre octet de départ pour une autre carte dans le même espace d'adresses. Le coupleur EK1100 conserve ses connexions d'alimentation et de bus.

L'adresse symbolique d'un point API se modifie ici ou dans l'onglet *Données* de ses propriétés ; un symbole de module y liste ses canaux. La liste d'affectation API montre les adresses symboliques dans sa dernière colonne dès qu'un point en a une.

Toutes les entrées / sorties par carte avec les appareils raccordés, adresses
et textes de fonction modifiables, octet de départ / châssis / emplacement de la carte,
réadressage (des points numériques ; les points analogiques gardent leurs adresses de
mot), **export / import de la table de symboles** (CSV : nom, type de données, adresse,
commentaire) pour les outils de programmation d'API, la table des variables de
**Siemens TIA Portal** (feuille Excel *PLC Tags*), l'import des tags de
**Rockwell Studio 5000** (alias des canaux de module), la table de symboles de
**Siemens STEP 7 classic** (SDF), une liste de variables globales pour
**Beckhoff TwinCAT 3** (TcGVL, `AT %I*` / `AT %Q*`), des variables pour
**Schneider Control Expert** (XSY, `EBOOL` avec adresses topologiques), des variables pour **Phoenix Contact PLCnext Engineer**
(PLCopen XML, `%IX` / `%QX`), des commentaires
d'appareil pour **Mitsubishi GX Works** (CSV, `X` / `Y` en octal) et des variables
globales IEC 61131-3 (CODESYS) ; les adresses
utilisées sur plusieurs cartes sont signalées. Chaque export écrit les noms de variables dans
les caractères et la longueur que son outil accepte (`ä` en `ae`, une espace en `_` ; au plus
24 caractères pour STEP 7, 32 pour Control Expert, 40 pour Studio 5000, 128 pour TIA Portal),
les garde uniques et liste après l'export chaque nom symbolique qu'il a modifié. La liste pour
TwinCAT 3 a été essayée avec TwinCAT 3.1.4024 : *Ajouter › Élément existant* la reprend telle
quelle, et comme elle est `qualified_only`, le programme nomme ses variables avec le nom de la
liste, `GVL_IO.Start`. La simulation peut tourner avec TwinCAT lui-même ([Un automate
externe](simulation.md#un-automate-externe)).

## Marquage

**Marquage** (*Liaisons › Marquage…* : texte des repères de fil, matériel par type avec
nombres de pièces et export ; *Fichier › Export › Exporter le marquage (CSV)…*, rapport
*Marquage*) : repères d'appareil (porte-étiquettes pour les appareils de porte ;
l'emplacement de l'armoire omis du repère), repères de borne dans l'ordre du rail avec le
repère du bornier, repères de fil (numéro de fil aux deux extrémités, ou marquage de
destination : chaque extrémité montre l'autre extrémité), repères de câble ; regroupés
par matériel de marquage dans l'ordre de pose, en CSV pour les logiciels de marquage
(UTF-8, `;`, en-tête `Material;Category;Text;Count;Enclosure;Group`) ; le matériel figure
dans la nomenclature. Les textes et les matériels sont des paramètres du projet
(`marking`).
Les **schémas de repérage** choisissent les repères, les colonnes et leur ordre, le
séparateur, l'en-tête et une ligne par étiquette imprimée, pour l'export CSV / texte et
Excel ; tables d'import intégrées pour Phoenix Contact CLIP PROJECT, Weidmüller M-Print
PRO, Brady, Murrplastik et Partex (points de départ – à copier et à adapter à la version
du programme), les schémas personnels sont enregistrés dans le projet ; celui d'une norme du projet passe avant et se copie pour être modifié (commandes
`marking_schemes`,
`set_marking_scheme`, `move_marking_column`, exporteurs `marking` / `marking_xlsx` avec
`scheme`). Un schéma peut aussi montrer l'article de ce qui est repéré – l'article principal de l'appareil, l'article
de la borne ou du câble : `PartNumber`, `TypeNumber`, `OrderNumber`, `Manufacturer`, `Description`.
