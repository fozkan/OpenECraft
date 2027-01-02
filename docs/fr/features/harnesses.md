# Faisceaux de câbles

Faisceaux avec topologie 3D, protections et fixations, export KBL, l'interface faisceaux
pour les machines et les plans de clouage (*Liaisons › Faisceaux…*). Le projet d'exemple
`conveyor` comporte un faisceau de porte.

## Les faisceaux et leurs fils

Des liaisons point à point individuelles (`-S1:13 – -K1:A1`) sont affectées à des
faisceaux (`-WH1`), indépendamment des autres liaisons de la même section de
potentiel ; les affectations suivent les appareils renommés, les liaisons manquantes
sont signalées par le contrôle. Le rapport *données de faisceau* liste leurs fils avec
la longueur (routée dans l'implantation d'armoire ou longueur de terrain du faisceau)
et le traitement d'extrémité, la fenêtre des faisceaux montre les connecteurs avec
leur brochage et le diamètre du toron.

Le *Navigateur de faisceaux* (*Liaisons › Navigateur de faisceaux*) liste les faisceaux avec leurs connecteurs, fils,
protections, fixations et articles. Un clic sur une ligne la sélectionne sur sa page et dans l'implantation de
l'armoire ; le fil ou le connecteur sélectionné sur la page est marqué dans la liste. *Modifier le faisceau* dans le
menu contextuel d'un faisceau ouvre sa fenêtre. Les lignes sont celles de la vue `harness_items`, qui peut être copiée
dans le projet et modifiée.

## Géométrie 3D du faisceau

Noeuds et segments avec des courbes médianes dérivées des parcours 3D de
l'implantation d'armoire (les connecteurs situés en dehors étant placés autour d'un
noeud commun), ou enregistrées dans le faisceau et modifiées (positions, rayons de
courbure, longueurs sur planche, points de contrôle) ; chaque fil est routé à travers
les segments, chaque segment a son diamètre de toron ; ruban, tubes, gaines annelées,
gaines et gaines thermorétractables sur (des parties de) segments, clips, colliers,
passe-fils et supports à des emplacements ; le contrôle signale les topologies
rompues et les rayons de courbure trop petits ; export du toron en 3D (glTF, JT, SolidCraft).

La vue 3D de l'implantation d'armoire montre les torons des faisceaux dont la topologie est
enregistrée : leurs segments à l'épaisseur de leur toron, avec leurs protections et
fixations. Un clic sur un segment montre sa longueur, son diamètre, ce qui s'y trouve et
ses fils ; un fil choisi marque les segments qu'il parcourt. *Afficher › Masquer les
faisceaux* omet les torons.

Le segment choisi montre des poignées : un nœud ou un point de sa courbe se déplace à la
souris, aussi sur les points de montage d'une platine ou d'un élément ; un nœud sur un
appareil suit l'appareil. Le menu contextuel divise le segment sous le pointeur, en joint
deux à un nœud, en trace un nouveau depuis un nœud, ajoute une fixation ou une
protection, ferme ou supprime le segment et y fait passer un fil ou l'en écarte (une
règle de routage).

Dans un faisceau placé dans une armoire, un câble passe dans le faisceau comme un tout : il
compte avec son diamètre extérieur, ses conducteurs ont une seule longueur et les exports
indiquent son blindage.

## Matériel

Le matériel d'un faisceau comprend les contacts, joints et bouchons d'alvéole de ses extrémités, ses protections selon
la longueur couverte (en mètres si l'article est vendu au mètre), ses fixations et ses autres articles. La nomenclature
contient l'article d'un faisceau, ou le matériel d'un faisceau sans article ; le choix *Faisceaux dans la nomenclature*
dans la fenêtre des faisceaux (réglage `project.harness_material`) en fait toujours le matériel, ou les deux. L'embout
d'un fil du faisceau est compté avec le faisceau et non une seconde fois avec le câblage de l'armoire. La fenêtre des
faisceaux et la commande `harness_material` listent le matériel.

## KBL

VDA 4964, schéma KBL 2.4 SR-1, vérifié par rapport au schéma dans les tests : un
conteneur par faisceau avec les fils généraux et les câbles (conducteurs), les boîtiers
de connecteurs avec emplacements et alvéoles, les contacts, joints et obturateurs
d'alvéoles, les protections de fils, fixations, accessoires, pièces jointes à la
livraison, assemblages et composants, les liaisons entre points de contact, les
liaisons du schéma (potentiels), les groupes de câblage, les options de projet sous
forme de modules, les révisions, approbations, unités, tolérances par défaut et la
topologie 3D (exporteurs `kbl`, `kbl_zip`).

## Interface faisceaux

Pour les machines et les outils ([harness-interface.md](../../harness-interface.md)) :
les données complètes des faisceaux en JSON (`harness_json`, commande `harness_data`)
et la liste de traitement des fils pour les machines de coupe, de dénudage et de
sertissage (`harness_processing`, CSV dans l'ordre de traitement avec longueurs de
coupe, longueurs de dénudage, contacts et joints), aussi aux formats de Komax
(`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) et Rittal Wire Terminal
(`wire_rittal`, CSV) ; le plugin *Faisceaux* modifie la
topologie, les protections, les fixations, le traitement d'extrémité et les autres
pièces depuis la ligne de commande et MCP.

Les fils simples d'une armoire entrent aussi dans ces quatre listes : `source` choisit
`harness`, `panel` (les fils routés dans l'implantation d'armoire qui n'appartiennent à aucun
faisceau et ne sont pas des conducteurs de câble) ou `all`, `enclosure` une armoire. Sans
eux, les listes contiennent les faisceaux, et les fils d'armoire dans un projet qui n'en a
pas. Un fil qui continue dans une autre armoire figure dans la liste de celle où il commence :
il n'est donc coupé qu'une fois. Les longueurs sont celles du routage, les longueurs de
dénudage et les embouts ceux des extrémités ; d'un embout double, la liste nomme l'article une
fois, au premier de ses deux fils qui y figure. Les liaisons que l'implantation n'a pas pu
router n'ont pas de longueur et n'y figurent pas : vérifiez d'abord les fils ouverts.

**Seulement le nouveau :** le projet peut retenir quels fils la machine a reçus.
*Enregistrer les nouveaux fils…* dans *Espace de montage › Usinage* enregistre les fils
nouveaux ou modifiés depuis la dernière liste et les note (paramètre `scope=new` des quatre
listes, puis `mark_wires_exported`). Un fil est modifié quand son numéro, sa couleur, sa
section, sa longueur de coupe, ses longueurs de dénudage, ses contacts ou ses joints
diffèrent, pas quand un appareil est renommé. `wire_removals` liste les fils exportés qui ne
servent plus : `deleted` (supprimé), `changed` (l'état fabriqué avant) et `not_routed`
(encore relié, mais maintenant sans chemin ou sans longueur). Un fil seul devenu conducteur
d'un câble, ou un conducteur devenu fil seul, est modifié lui aussi ; la liste nomme le câble
et le conducteur d'alors. Un fil sans longueur attend d'en avoir une, et une copie du projet
commence sans ce relevé. *Retirés* (`forget_exported_wires`)
enlève les supprimés et les modifiés, `wire_export_status` les compte tous. La liste de fils
de production (`wire_list`) contient toujours chaque fil.

**Seulement les fils sélectionnés :** *Enregistrer les fils sélectionnés…* au même endroit
enregistre la liste des fils sélectionnés sur la page affichée ; le paramètre `wires` les
désigne dans les quatre listes. Ils ne sont pas notés comme exportés. La liste générale
indique aussi le faisceau de chaque fil, la direction dans laquelle il quitte ses extrémités
ainsi que les goulottes et les chemins de routage qu'il emprunte, et accepte un autre
séparateur et un autre jeu de caractères (`separator`, `encoding`).

**Textes sur les fils :** une machine qui imprime sur les fils reçoit un texte pour le début, la fin et le milieu de chaque
fil (`text_from`, `text_to`, `text_middle` des listes pour Komax, Schleuniger et Rittal). `{wire}`, `{from}`, `{to}`,
`{harness}`, `{color}` et `{section}` représentent les valeurs du fil : `{wire} {to}` imprime son numéro et sa destination.
La liste a alors les colonnes `TextFrom`, `TextTo` et `TextMiddle` ; un profil d'exportation garde les textes d'une machine.
Un fil simple d'une armoire n'a pas de `{harness}`. *Enregistrer les nouveaux fils…* et *Enregistrer les fils
sélectionnés…* écrivent la liste sans textes : exportez-la plutôt avec `scope=new` ou `wires` et les textes, après
`scope=new` puis `mark_wires_exported`.

## Plans de clouage

Planches à l'échelle : le toron sous forme de branches allant d'un noeud commun aux
connecteurs, chacune aussi longue que l'exigent les longueurs de fil et aussi épaisse
que son toron, avec les clous, les longueurs de branche et le tableau de brochage de
chaque connecteur, sur A3 à la plus petite échelle normalisée qui convient (fenêtre
des faisceaux › *Plan de clouage (SVG)…*, exporteur `nailboard`, commande
`harness_nailboard`).

Un faisceau dont la topologie est enregistrée est dessiné avec cette topologie : chaque
segment à sa longueur réglée et aussi épais que les fils qui y passent, les branches là
où elles quittent le toron, un clou à chaque noeud, les protections et les fixations à
leur place et listées dessous avec leurs pièces. Les branches restent écartées, les
directions sont donc celles de la planche et non celles de l'armoire. Un segment qui
ferme une boucle est une ligne en tirets, un segment trop court pour l'échelle porte une
marque de coupure. Un grand toron reçoit une feuille plus grande, jusqu'à A0.
