# Fils, câbles, potentiels et numérotation

Comment les liaisons reçoivent leur câble, leur couleur, leur section et leur numéro, et comment les appareils, les pages et les fils sont numérotés.

## Définitions de potentiel

**Définitions de potentiel** (*Liaisons › Potentiels…*) : type (L, N, PE, DC +/-, signal),
tension, couleur de fil (codes IEC 60757) et section par potentiel ; préréglages
IEC 60204-1 (machines, nouveaux projets) et IEC 60445 (couleurs des phases). Les fils
sans couleur / section propre les prennent d'un fil dessiné relié à eux (ou prolongé
par un point d'interruption), sinon du potentiel de leur liaison
(aussi derrière des bornes), sinon de la valeur par défaut du projet pour les liaisons
sans potentiel défini ; les conducteurs de câble gardent les valeurs du câble.
Une liaison sans potentiel propre prend celui d'avant les pôles d'un appareil (jamais un conducteur de protection) dont la
définition de fonction le transmet (*Le potentiel traverse les pôles* : par défaut
disjoncteurs, fusibles, interrupteurs différentiels, disjoncteurs-moteurs, relais de
surcharge, interrupteurs principaux et contacts principaux, un compteur par les paires
que le courant traverse), de sorte que le fil après un disjoncteur reste L1 ; les valeurs
saisies à la main y sont celles de la dérivation et ne sont pas signalées comme des écarts.
Un point d'interruption placé derrière avec un nom propre (`3L1`) n'arrête pas le potentiel,
sauf si ce nom est un potentiel du projet.
La définition de fonction dit quels points de connexion forment un pôle (*Courant traversant*) :
celles intégrées associent `1:2 3:4 5:6 7:8 N:N'`, `L1:T1`, `1/L1:2/T1` et semblables de leur
symbole, quels que soient les repères du symbole placé ; une définition du projet pour un
symbole aux autres noms déclare ses propres paires. La vérification signale un appareil de
protection dont la définition n'a aucune paire correspondante.
Les propriétés du fil montrent la valeur automatique et d'où elle vient ; les listes de fils,
le câblage de l'armoire, le remplissage des goulottes, les embouts, les faisceaux et le
marquage l'utilisent. La vérification signale le GNYE hors des conducteurs de protection
et le PE dans d'autres couleurs, les valeurs manuelles qui diffèrent de la définition et
les potentiels sans définition. *Affichage › Couleurs des fils* (enregistré avec le
projet) dessine les fils dans leur couleur sur le schéma et dans l'export PDF / SVG ; les
fils bicolores tels que GNYE sont dessinés en pointillé dans leur seconde couleur.
Les conducteurs des câbles sont dessinés dans la couleur du conducteur. *Couleur des conducteurs des câbles* dans *Liaisons ›
Croisements de fils…* (`set_wire_colors --cores potential`) les dessine dans la couleur de leur potentiel ; une couleur
définie sur le fil lui-même l'emporte, et les rapports gardent la couleur du conducteur.
Les *codes de couleur du projet* (dans la même fenêtre, ou `set_wire_color_code`)
complètent ceux de l'IEC 60757, chacun avec son nom et la couleur dans laquelle il est
dessiné, par exemple `LBU` bleu clair pour le neutre et `DBU` bleu foncé pour les circuits
de commande DC ; ils sont acceptés partout où une couleur de fil l'est (fils, potentiels,
valeur par défaut, deux couleurs telles que `WH/LBU`) et les listes de fils, les
repères de fils et le marquage les affichent tels qu'ils sont écrits. Un code utilisé
par des fils ou des potentiels ne peut pas être supprimé. Les formats de rapport lisent le nom de la couleur sous
`connection.color_name` (`list_connections` le donne aussi) : ceux de l'IEC 60757 sont traduits par le programme, ceux du projet par son
dictionnaire.

Dans un nouveau projet, les valeurs par défaut du projet passent par les potentiels : une liaison d'un potentiel défini prend du projet
chaque valeur (couleur, section, type de conducteur, article) que ni son fil, ni sa classe, ni le potentiel ne définissent. Un conducteur
de protection ne prend pas de couleur par défaut. Un projet plus ancien montre toujours la même chose jusqu'à ce que *Transmettre par les
potentiels* soit activé dans le volet Potentiels, qui indique d'abord combien de liaisons reçoivent d'autres valeurs ; la commande
`set_wire_defaults` prend `through_potentials`, et `dry_run` ne fait que compter.

Un potentiel et un point de définition de liaison peuvent nommer un **calque** (*Calque* dans le volet Potentiels et dans les propriétés du
point, `line_layer` de `set_potential` et des commandes des points de définition) : les liaisons sont dessinées avec le type et l'épaisseur
de ligne du calque, et avec sa couleur là où elles ne montrent pas de couleur de fil, à l'écran, à l'impression et dans les exports. Le point passe avant
le potentiel. Masquer le calque, ou ne pas l'imprimer, ne masque pas les liaisons.

**Suivi** (*Liaisons › Potentiels*) met en évidence la liaison du fil sélectionné sur chaque page et reste actif quand vous
tournez les pages ; la même commande l'arrête. *Suivre le réseau* suit les fils par les points d'interruption jusqu'aux
prochains points de raccordement d'appareils et de bornes, *Suivre le signal* continue à travers bornes, connecteurs et
appareils de protection (fusibles, disjoncteurs) jusqu'aux contacts principaux qui le commutent et aux récepteurs, *Suivre le potentiel* à travers
les contacts principaux et interrupteurs principaux aussi. Le suivi s'arrête où un fil a son propre nom de potentiel (`1L1` derrière un disjoncteur). La commande
`track_connection` (`wire`, `extent` net, signal ou potential) liste les pages, fils et points de raccordement atteints.

La carte *Emplacements dans le schéma* du volet Potentiels (*Liaisons › Potentiels*) liste chaque potentiel qui a un symbole,
même sans définition : les renvois de ses symboles de potentiel et points d'interruption (un clic en montre un), ses pages et
*Suivre le potentiel*, qui le suit à partir de là. La commande `list_potential_places` (`name` facultatif) donne la même chose avec les fils.

**Seulement le numéro de fil** dans les propriétés d'un point de définition de liaison (`number_only` des commandes des points de définition) en fait un
point pour le numéro et rien d'autre : ses autres valeurs disparaissent, les commandes en refusent de nouvelles, et les fils gardent les leurs, le conducteur
de câble aussi. Une couleur saisie pour la liaison dans le volet Liaisons va à un autre de ses points, ou à un nouveau.

**Ordre de câblage** : dans les propriétés d'un fil ou d'un point de définition de liaison sur un réseau de trois points de raccordement ou plus, *Ordre de
câblage* les liste dans l'ordre où ils sont câblés. Les flèches en déplacent un, *L'un après l'autre* câble chacun au suivant, *Tous depuis le premier*
câble chaque autre au premier. L'ordre est gardé à un point de définition de liaison sur le réseau et compte dans la liste des
liaisons, les listes de câblage et l'implantation d'armoire ; *Tel que dessiné* l'enlève. Les cibles dessinées l'emportent : un réseau avec une pièce en T
ou sur une page qui utilise ses cibles de fil dessinées est câblé comme il est dessiné. Les points de raccordement qui
arrivent plus tard suivent à la fin. Il reste avec ses appareils quand ils sont renommés, déplacés ou copiés ; la vérification des points de définition
contradictoires signale celui qui nomme un point de raccordement qui n'est plus sur le réseau. Commande : `set_wiring_order`.
*Le plus court dans l'implantation* met les points de raccordement dans la chaîne aux fils les plus courts entre les appareils tels qu'ils sont placés, menés
par les goulottes. `order_wiring` le fait pour chaque réseau (`dry_run` : liste seulement ce qu'il économiserait) ; un réseau avec un ordre de câblage fixé à la main
reste tel quel sauf si un de ses fils est nommé, et un réseau avec des cibles dessinées, des ponts, des câbles ou des appareils non placés toujours. Un ordre
qu'elle a déterminé, elle le détermine à nouveau.

**Règles pour l'ordre de câblage** : *Ordre de câblage des réseaux* dans *Liaisons › Croisements de fils…* (`wiring_rules`) dit comment un réseau sans cibles
dessinées est câblé. La première règle pour le type et le nom de son potentiel compte : *L'un après l'autre* avec les fils les plus courts, *Tous depuis le
premier*, ou *Tel que dessiné*, qui laisse le réseau tel quel, par exemple un circuit de sécurité dont l'ordre fait partie de la conception. *Premier appareil*
nomme l'appareil dont il part, comme la barre de terre de protection `-XPE*` (avec ou sans sa structure) ; *Par armoire* garde ensemble les appareils d'une armoire, pour que peu de fils
en sortent. *Selon les règles* dans *Ordre de câblage* les applique à un réseau, `order_wiring` à tous. La vérification *Ordre de câblage des réseaux*
signale un réseau dont l'ordre ne peut pas être déterminé, par exemple parce qu'un appareil n'est pas placé. Un ordre une fois déterminé reste quand des
appareils sont déplacés, jusqu'à ce qu'il soit déterminé à nouveau ; sur une page validée il ne change pas.

**Plusieurs points sur une liaison** se réunissent avec *Fusionner les points de la liaison* dans les propriétés de l'un d'eux, ou dans tout le projet avec
`merge_definition_points` (`dry_run` : les liste seulement) : le point qui compte en premier prend les valeurs que seuls les autres donnent et leurs
descriptions, et les autres disparaissent. La liaison garde ses valeurs. Un point avec un conducteur de câble de son propre fil reste, de même que les points
des pages validées.

**Validation** : une révision validée garde l'ordre de chaque réseau, aussi de ceux pour lesquels personne n'en a fixé. Tant que les pages d'un réseau sont
validées, il est câblé dans cet ordre dans les rapports, les données de fabrication et l'implantation, même si un appareil passe dans une autre armoire ; dès
qu'une de ses pages est modifiée dans la révision suivante, l'ordre vient de nouveau du point de définition, du dessin et de l'implantation. La vérification
*Ordre de câblage des réseaux* nomme un réseau qui a d'autres points de raccordement qu'à sa validation.

Un potentiel indique sa **fréquence** et ses **contre-potentiels** : ceux auxquels un consommateur sur lui peut aussi être raccordé (`N`, `L2` et
`L3` pour `L1`). La vérification des définitions de potentiel signale un moteur, un chauffage, une bobine, une vanne, un frein, une lampe ou une
prise entre deux potentiels dont l'un indique ses contre-potentiels et dont aucun ne nomme l'autre ; un conducteur de protection va avec tout
potentiel. Elle ne connaît que les potentiels qui atteignent le consommateur par leur nom, à travers les fusibles ou les contacts principaux : une bobine
derrière un contact de commande n'est pas vérifiée, un potentiel sans contre-potentiels non plus. `set_potential` prend `frequency` et `counter_potentials`.

## Classes de liaison

Les **classes de liaison** (*Liaisons › Classes de liaison*) donnent aux fils
électriquement séparés mais qui suivent une même norme – commande 24 V, sécurité,
signaux analogiques – une couleur, une section et un type de conducteur communs, sans
relier leurs réseaux. Le volet liste les classes avec le nombre de fils de chacune ;
une classe se renomme dans son champ (Échap garde l'ancien nom) et ses fils suivent.
Un fil, plusieurs fils ou un point de définition de liaison choisissent leur classe
dans le champ *Classe de liaison* des propriétés ; un point de définition donne sa
classe aux fils de sa liaison. Un fil prend la couleur ou la section définie sur lui
ou sur un fil dessiné relié à lui, sinon celle de sa classe ou de la classe d'un fil
relié à lui, sinon celle de son potentiel, à défaut la valeur par défaut du projet :
modifier une classe modifie chacun de ses fils sans valeur propre. Supprimer une classe
rend à ses fils les valeurs de leur potentiel ; renommer ou supprimer une classe dont
des fils se trouvent sur des pages publiées demande la révision suivante. Les pages
copiées dans un autre projet apportent les classes qui manquent à la cible. La
vérification signale les fils d'une classe que le projet n'a pas.

Le **type de conducteur** et l'**article** (référence) d'un fil ont des valeurs par défaut dans le même ordre que la
couleur : une classe de liaison, la définition du potentiel et, pour les liaisons sans potentiel défini, le projet
(*Liaisons › Potentiels*, commandes `set_connection_class`, `set_potential` et `set_wire_defaults`) peuvent les nommer. Un
champ vide d'un fil ou d'un point de définition montre la valeur en vigueur et son origine. Les conducteurs d'un câble ne prennent
aucune valeur par défaut, car leur matériel est le câble.

## Câbles

Définitions de câble (repère, type, conducteurs, section, longueur, article du
groupe de produits *Câbles*). Les fils sont affectés à des conducteurs (plusieurs fils à
la fois reçoivent les conducteurs libres dans l'ordre, les fils d'une même liaison
partagent un conducteur ; *Monter* et *Descendre* du navigateur des câbles, ou
`move_cable_core`, changent l'ordre des conducteurs, et donc le conducteur libre que reçoit
le fil suivant, tandis que les fils gardent le leur) ; les conducteurs et le repère du câble sont montrés sur le
schéma, avec un trait en travers du fil là où une ligne de définition de câble du câble
le croise (sinon à 30 % du fil). La désignation du conducteur et le repère du câble d'un
fil sélectionné peuvent être glissés en place et gardent leur décalage à partir de là ;
*Réinitialiser* dans les propriétés du fil (ou `update_wire` avec un `core_offset` /
`cable_offset` vide) les place de nouveau automatiquement. Rapports vue d'ensemble des
câbles et schéma de câbles, câbles dans la nomenclature selon leur longueur,
vérifications des câbles inconnus, des conducteurs utilisés deux fois ou absents du
câble.

*Unité des longueurs de câbles* dans *Liaisons › Croisements de fils…* (`cable_length_unit --unit ft`) donne les
longueurs de la fenêtre *Câbles*, de la vue d'ensemble des câbles, du plan de raccordement des câbles, des totaux
de câbles et du dimensionnement des câbles en pieds au lieu de mètres. Les câbles gardent leurs longueurs,
enregistrées en mètres ; un formulaire de rapport trouve la colonne des longueurs dans les deux unités. La
nomenclature, les tableaux, vos propres définitions de rapport et les commandes restent en mètres.

La *Tension assignée* d'un câble est celle de son article, ou celle saisie dans la fenêtre *Câbles* (`set_cable --voltage "300/500 V"`) ;
de deux valeurs, celle entre les conducteurs compte. Choisir un autre article qui indique une tension efface la saisie. La vérification
*Tension assignée des câbles* et le navigateur de câbles la comparent aux tensions des potentiels que porte le câble : une tension
supérieure est une erreur. Des données manquantes ne valent jamais accord : sans tension assignée, avec une liaison dont le potentiel
n'en indique aucune, ou avec plusieurs phases de 230 V entre lesquelles il peut y avoir 400 V, la réponse est non vérifié.
`list_cable_voltages` liste la comparaison.

Le champ de filtre du navigateur des câbles garde les câbles dont le repère, le type, l'article ou la
description contient le texte. *Choisir la vue* dans le menu du volet (`⋯`) propose *Câbles par structure*,
*Câbles par type* et *Câbles par article* ; `run_view` affiche les mêmes vues, avec le texte comme entrée `text`.

Pour un câble avec article, le navigateur de câbles compare les conducteurs à ceux que l'article indique : un conducteur
marqué *absent de l'article* n'existe pas dans l'article, et une ligne sous les conducteurs nomme ceux de l'article qui
manquent au câble. Si l'article est inconnu ou n'indique aucun conducteur, la ligne dit que rien n'a été vérifié.
`list_cable_cores` répond de même avec `in_part` à chaque conducteur et `missing`.

Une ligne de définition de câble peut dessiner un *blindage*. Avec un nom dans ses propriétés, il est le blindage de ce nom
du câble (`show_shield --page 1 --id 42 --name S1`) : un nouveau couvre les conducteurs que la ligne croise, et une autre
ligne du même nom, aussi sur une autre page, montre le même blindage et ajoute les conducteurs qu'elle croise. Un autre nom
est un autre blindage ; saisi à la seule ligne qui montre un blindage, il le renomme. Le nom se trouve avant le début de la
ligne. Une ligne raccourcie n'enlève aucun conducteur au blindage. La vérification des conducteurs de câble signale un nom
dont le câble n'a pas de blindage et un conducteur croisé que le blindage ne couvre pas ; `show_shield` avec le même nom
ajoute le conducteur.
Les conducteurs d'un câble se saisissent comme désignations séparées par des espaces (`BN BK GY GNYE`)
ou en notation abrégée : `4x1.5` donne les conducteurs 1 à 4 de 1,5 mm², `4G1.5` trois conducteurs et le
conducteur de protection GNYE, `2x2x0.5` deux paires torsadées, `3x14 AWG` une taille en AWG, et `4G` les conducteurs
seuls. Les fils restent sur les conducteurs à leur place. Entrée ou la sortie du champ prend les
conducteurs ; une notation qui ne donne pas de câble (`3x120+70`, `0x1.5`) est refusée avec la raison. `add_cable` et `set_cable` prennent la même chose dans `cores`.

**Paires de conducteurs** dans le menu contextuel d'un câble du navigateur des câbles dit quels conducteurs sont torsadés entre eux : par paires ou en quartes étoile, dans
l'ordre des conducteurs, sans le conducteur de protection. Saisir les conducteurs comme `2x2x0.5` le fait aussi, de même qu'un article
de câble dont les données les nomment (`Core pairs: 1 1 2 2`). La propriété *Paires de conducteurs* du câble accepte toute autre
répartition. Chaque conducteur montre sa paire dans le navigateur, et la vérification `cable_cores` signale une paire d'un seul conducteur.

*Longueur supplémentaire des câbles de terrain* dans les propriétés d'un appareil s'ajoute à chaque câble de terrain qui se termine à
cet appareil, une fois par extrémité, p. ex. pour le trajet dans une machine du dernier nœud au moteur. Elle vient en plus de la réserve et de la
longueur dans l'armoire que les règles du *Câblage de terrain* donnent à chaque câble ; la longueur de coupe est arrondie ensuite.
`field_plan` montre les deux extrémités sous `extra_m`. Une longueur négative est signalée et n'est pas ajoutée. Les câbles posés en 3D
dans une armoire ne la lisent pas.

**Générer des câbles…** dans *Liaisons › Câbles* crée des câbles pour les liaisons qui n'en ont
pas : celles entre appareils d'emplacements différents (`+`) dans tout le projet ou sur la page
actuelle, ou toutes les liaisons des appareils sélectionnés. Chaque paire d'appareils reçoit un
câble avec un conducteur par liaison, ou chaque symbole d'un appareil le sien (le moteur et son
frein) ; le conducteur de protection prend le conducteur vert-jaune. La boîte de dialogue liste les
câbles avant toute modification, et une ligne de définition de câble est dessinée en travers des
fils qui se suivent côte à côte. Une section qu'aucune liaison ne donne reste vide. Une nouvelle
exécution, même avec d'autres réglages, remplace les câbles générés auparavant ; un câble qui porte
encore une liaison garde son repère, son article et sa longueur. Les câbles créés à la main ne sont
jamais modifiés : *Conserver comme câbles manuels* y transforme les câbles générés, *Supprimer les
câbles générés* les retire. Les câbles montrés sur des pages libérées restent tels
quels, et les liaisons qui aboutissent sur une page libérée restent sans câble ; la boîte de
dialogue en donne le nombre.

**Numéroter les câbles…** dans *Liaisons › Numérotation* donne aux câbles de nouveaux repères dans
l'ordre du dessin, comptés par structure et lettres repères, avec d'abord une liste des anciens et
des nouveaux repères. *Conserver les repères de câble existants* ne numérote que les câbles dont le
repère contient un point d'interrogation (`-W?`). Chaque câble garde ses lettres tant que
*Conserver les lettres repères de chaque câble* est activé. Les câbles des pages libérées gardent leur repère et
sont nommés.

**Choisir les articles de câble…** dans *Liaisons › Câbles* donne aux câbles générés (ou à tous) un
article : le premier de la liste de présélection qui a assez de conducteurs pour les liaisons et les
conducteurs de réserve. Un conducteur de protection demande un conducteur vert-jaune, et aucun autre
n'y est placé. Un article n'est jamais plus fin que le câble prévu, ni pour une tension plus basse que
celle de ses potentiels ; parmi plusieurs tensions, la plus basse qui suffit est prise. Ce qui ne peut
pas être comparé faute de données est indiqué sous *Non vérifié*. La liste, les conducteurs de réserve
et la tension de chaque entrée appartiennent au projet ; sans liste, chaque câble est candidat.
*Choisir l'article à la main seulement* dans le navigateur des câbles exclut un câble de la sélection.
*Générer des câbles…* peut numéroter les câbles et choisir leurs articles dans la même étape.
Les câbles des pages libérées gardent leur article et sont nommés.

**Réaffecter les conducteurs** dans le menu contextuel d'un câble du navigateur des câbles place ses
liaisons sur des conducteurs qui conviennent : un conducteur de protection sur un conducteur de
protection, un blindage sur un blindage, et une liaison dont le fil ou le potentiel indique une
section, ou dont le fil indique une couleur, seulement sur un conducteur qui l'indique aussi. Un
conducteur sans section ne répond pas à une liaison qui en demande une. Les liaisons qui conviennent
restent ; *Réaffecter tous les conducteurs* les reprend dans l'ordre du dessin. Ce à quoi rien ne
convient reste où il est et est nommé. Les conducteurs de réserve restent libres.

*Paire de conducteurs* dans les propriétés d'un point de définition de liaison (`pair` de ses commandes) nomme la paire à laquelle appartient sa liaison :
Réaffecter les conducteurs ne la met que sur un conducteur de cette paire, et `cable_cores` signale un conducteur d'une autre paire. `2`, `2.1` et `2.2`
sont une seule paire : la partie après le point compte ses conducteurs. Si le champ est vide, tout conducteur convient.

**Conducteur à travers un transformateur de courant** : avec *Le conducteur passe à travers* dans les propriétés d'un transformateur de courant
(`function.conductor_passes`), le conducteur de son primaire le traverse d'un seul tenant, comme dans un transformateur torique ou à barre. La liaison va
alors de l'appareil placé avant à celui placé après, avec un numéro, une longueur et deux extrémités de fil ; P1 et P2 montrent seulement où elle passe.
Les potentiels, le courant et la protection passent comme avant. `list_connections` et les formats de rapport nomment les transformateurs qu'une liaison
traverse (`feedthroughs`), pour qui câble d'après la liste ; là où plusieurs liaisons partagent les fils d'un réseau, aucun n'est nommé. Sans ce réglage,
les fils se terminent en P1 et P2.

**Épissures et raccords de fil** (symboles *Épissure*, *Épissure, quatre raccordements* et *Raccord de fil* parmi les bornes) sont des appareils avec un
repère et des articles. Chaque fil s'y termine et forme une liaison à lui, tandis que le potentiel passe, contrairement à une pièce en T, qui dit seulement
comment un réseau est câblé. *Liaisons continues* dans les propriétés d'une épissure (`function.continuous_points`, p. ex. `1:2`, ou `1:2 3:4` pour quatre
raccordements) nomme les points de raccordement entre lesquels un conducteur passe sans être coupé, comme avec une dérivation serrée sur un fil : c'est une
seule liaison avec un numéro et une longueur, les listes nomment l'épissure parmi celles qu'elle traverse (`feedthroughs`), et la dérivation se termine
toujours à l'épissure. La vérification *Liaisons continues des épissures* (`continuous_connections`) signale une paire où aucun conducteur ne passe, par
exemple avec un point de raccordement que l'épissure n'a pas.

Une ligne tracée à la main sans article numérote les conducteurs de son nouveau câble. Avec un *Câble standard* dans
*Liaisons › Croisements de fils…* (`standard_cable --part GEN.CBL-5G2.5`), les liaisons croisées reçoivent les conducteurs de ce câble
qui leur conviennent, avec sa section et les paires torsadées ; le nouveau câble n'a que ces conducteurs et ne reprend ni l'article ni son type.
Une liaison à laquelle aucun conducteur ne convient n'en reçoit pas, et la vérification de la ligne de définition la
nomme. Tracée sur des fils d'un câble, la ligne appartient à ce câble et donne ses conducteurs libres aux autres liaisons.

*Longueur connue* dans le menu contextuel d'un câble du navigateur de câbles (`set_cable --cable -W1 --length 12 --fixed_length true`)
garde la longueur saisie, p. ex. celle d'un câble préconfectionné : *Reprendre les longueurs de coupe* du *Câblage de terrain*
(`field_plan --apply true`) et *Écrire les longueurs de câble* de l'installation du bâtiment n'y touchent pas. Le contrôle *Câblage de terrain* signale une
longueur connue inférieure au cheminement planifié avec ses descentes et ses réserves, et un câble ainsi marqué sans longueur.

## Définitions de liaison et de câble

Les textes des conducteurs de câble se tiennent automatiquement à l'écart de la ligne de
définition et de leur fil. La mise en page vérifie les zones de texte estimées, les
autres textes de câble, les fils, les graphiques de symboles voisins, les textes de
broche / de propriété / de repère et les textes libres. Elle essaie un ensemble borné de
positions voisines dans un ordre déterministe ; elle ne garantit pas que chaque dessin
chargé ait une place libre. Les conflits restants ont un contour rouge dans l'éditeur.
Les décalages manuels existants gardent leur signification d'origine et ne sont jamais
réinitialisés en silence.

Ce changement de rendu s'applique aussi aux textes automatiques des projets existants,
y compris les pages validées et les exports PDF/SVG. Valider une page protège ses données
contre les modifications ; cela ne fige pas le moteur de rendu. Les décalages manuels
gardent leurs positions.
Pour une trace inchangée d'une validation antérieure, conservez le PDF exporté lors de
la validation.
L'éditeur calcule une mise en page par image et utilise les zones de texte réellement
dessinées pour la sélection comme pour le glissement. Les exports de plusieurs pages
réutilisent leur index de projet.

Survolez un texte de conducteur ou le repère de câble à côté d'un fil pour voir sa cible
de glissement. Faites-le glisser directement pour ne déplacer que le texte, sans d'abord
sélectionner le fil ; cela fonctionne aussi avec une sélection multiple préalable. Les
extrémités de fil restent des poignées de géométrie séparées.
Les pages validées et les projets ouverts en lecture seule ne peuvent pas être modifiés
de cette façon.

Sélectionnez une définition de câble et choisissez **Aligner les textes des
conducteurs…** dans son menu contextuel, dans le ruban Liaisons ou dans ses propriétés.
Choisissez au-dessus/à gauche ou au-dessous/à droite et une distance minimale. La page
montre un aperçu ; rien ne change avant **Appliquer**.
Les textes des conducteurs croisés de ce câble sur cette page sont alignés ensemble, avec
une distance commune augmentée au besoin pour éviter les obstacles. L'application
remplace délibérément leurs positions manuelles en une seule étape d'annulation. Les
positions des repères de câble, la géométrie des fils, les affectations câble/conducteur
et les autres pages restent inchangées. Si aucun placement dégagé n'est trouvé, changez
les options ou placez les textes un par un. Les positions enregistrées survivent à
l'enregistrement et à la réouverture et utilisent le même chemin de rendu pour l'export
SVG/PDF.

Un câble dessiné sur plusieurs pages indique sous le texte de chacune de ses lignes de définition
où se trouvent ses lignes sur les autres pages, par exemple `/2.4`. Les renvois ont le format des
renvois du projet (avec *N'afficher que le premier renvoi par type de représentation* : le premier d'entre eux) et mènent à l'autre ligne
avec Ctrl + clic et comme liens du PDF. Un câble dessiné sur une seule page n'en montre aucun.

Pour renommer un câble, cliquez avec le bouton droit sur sa ligne de définition ou son
texte et choisissez **Renommer le câble…**. La même action se trouve dans le navigateur
de câbles et dans les propriétés ouvertes avec F2 ou un double-clic. La boîte de dialogue
sélectionne le repère entier : saisissez le nouveau repère et appuyez sur Entrée, ou
appuyez sur Échap pour annuler. Les références sur toutes les pages suivent le
renommage, qui peut être annulé en une étape. Les repères en double et les modifications
de pages validées sont refusés. Les projets partagés acquièrent les verrous du projet et
des pages concernées avant d'appliquer la modification. L'annulation ne libère que les
verrous nouvellement demandés par la boîte de dialogue, une fois leur demande terminée ;
les verrous qui protègent d'autres modifications locales restent.
L'action se trouve aussi dans *Liaisons › Câbles*. L'automatisation peut utiliser
`rename_cable` avec `cable` (repère complet actuel) et `tag` (nouveau repère complet).
Les serveurs de projets plus anciens sont pris en charge : si le point d'accès de
l'instantané de session est absent, l'éditeur combine l'ancien instantané avec l'état des
verrous de la session à la même révision. Une révision plus récente pendant le chargement
entraîne une nouvelle tentative au lieu d'un mélange d'états.

Le tracé d'une définition de câble donne un aperçu des fils croisés et des conducteurs
libres. Ses propriétés montrent les nombres d'affectés/non affectés et l'ordre
d'affectation, en commençant au premier point de la ligne. Inverser la ligne inverse
l'ordre pour les conducteurs libres ; les affectations existantes gardent leur
conducteur. Les conducteurs déjà utilisés ailleurs dans le projet ne sont pas
disponibles. Le texte du câble (par exemple `4x1.5`) décrit le câble saisi, pas le nombre
de croisements.

Une ligne de définition de câble sélectionnée a une poignée à chaque extrémité. Elle
allonge ou raccourcit la ligne, par exemple par-dessus un fil ajouté pour le PE : les fils
alors croisés prennent des conducteurs libres du câble comme au tracé de la ligne, dans la
même étape d'annulation. Les fils qu'elle ne croise plus gardent leur câble et leur
conducteur. Les textes de la ligne se glissent seuls tant qu'elle est sélectionnée, ainsi
qu'en mode texte ; *Réinitialiser la position du texte* les ramène au bout de la ligne.

Une ligne qui montre le blindage de son câble a une troisième poignée, au milieu du
blindage : elle déplace le blindage seul, par exemple le long des fils à côté d'autres
textes. *Réinitialiser la position du blindage* le ramène au milieu de la ligne.

Pour raccorder un blindage, par exemple à la borne `-X1:PE`, placer le symbole *Blindage de
câble* (catégorie boîtes noires) à chaque extrémité où il est raccordé, choisir dans ses
propriétés le câble et son blindage et câbler son point de connexion. La liste des liaisons
montre alors `-W1:SH` vers `-X1:PE` ; le blindage n'occupe aucun conducteur et n'est pas un
appareil. Tous les symboles d'un blindage ont le même potentiel. Le symbole reste avec son
blindage quand le câble est renommé ; une copie a le blindage du câble copié, ou aucun si le
câble n'est pas copié avec elle. La vérification signale un symbole sans câble ou dont le
blindage n'existe plus, et un blindage dessiné à d'autres extrémités que celles réglées pour
le câble.

Les propriétés de la ligne suivent l'ordre données, article et affichage : les données de
son câble avec texte de fonction et description, l'article du câble, choisi comme dans
*Liaisons › Câbles*, avec son fabricant, sa référence et sa description, et les propriétés du
câble et de son article affichées près de la ligne. Ce sont le repère, le type et les
conducteurs avec la section tant que d'autres ne sont pas choisies ; une propriété sans
valeur n'occupe pas de ligne.

S'il y a trop peu de conducteurs libres ou si un fil croisé a déjà une affectation
contradictoire, **aucun des fils en attente n'est affecté**. La ligne reste dans le plan
avec un avertissement de vérification et une indication de correction dans ses
propriétés. Modifiez la liste des conducteurs ou sélectionnez un autre câble, puis
choisissez **Affecter les fils croisés**. Les affectations existantes doivent être
modifiées explicitement dans les propriétés du fil ; un autre câble n'est jamais écrasé
en silence. La liste physique câble/conducteurs n'est jamais agrandie automatiquement
pour faire disparaître une incohérence.

Quand la création d'un nouveau câble est bloquée par une affectation contradictoire,
seule la ligne de définition est conservée : aucun câble inutilisé n'est créé.
Sélectionnez un câble dans ses propriétés après avoir corrigé le conflit. Une désignation
de conducteur importée sans câble est aussi un conflit ; effacez-la ou modifiez-la
explicitement dans les propriétés du fil.
Le bouton **Affecter les fils croisés** désactivé explique les manques et les conflits
au survol. Les aperçus interactifs réutilisent l'index d'affectation de la session ;
l'application vérifie toujours de nouveau le projet actuel.

L'automatisation utilise `preview_cable_definition` avec `page`, deux `points` et un
`cable` facultatif pour un aperçu en lecture seule. `apply_cable_definition` prend `page`
et l'`id` de la définition, et rapporte `changed` ainsi que l'`assignment` qui en résulte.
`add_cable_definition` garde ses champs de réponse existants et ajoute `assignment`,
avec les nombres, les conducteurs libres, les conflits et les candidats fil/conducteur
ordonnés.
`update_cable_definition` prend `page` et l'`id` de la définition avec de nouveaux `points`,
la liste `shown` de clés de propriétés, ou les deux. `move_text` et `reset_text` avec le
champ `cable_definition` déplacent les textes de la ligne ; `apply_cable_part` fixe
l'article du câble, `set_properties` son texte de fonction (`cable.function_text`).
Avec `shield`, `shield_dx` et `shield_dy`, `update_cable_definition` dessine le blindage et
fixe sa distance au milieu de la ligne en mm.
`set_shield_point` (`id` du symbole, `cable`, `shield` facultatif) lie un symbole *Blindage de câble* ;
`place_symbol` avec `cable_shield` et le câble comme `tag` le place déjà lié.

Un point de définition de liaison sur un fil fixe
le numéro, la couleur et la section de toute la liaison et le conducteur de son fil ; une
ligne de définition de câble tracée à travers des fils en fait des conducteurs d'un câble
(nouveau câble à conducteurs numérotés, ou un câble choisi). Un point reste sur son
morceau de fil quand le fil est déplacé, étiré, courbé, retracé, coupé par un symbole inséré ou
joint à un fil aligné. Le numéro est lu sur le point et tient donc à travers ces
modifications ; un numéro saisi pour la liaison devient aussi celui du point, et les
numéros automatiques qui remplacent ceux saisis à la main les retirent des points. Les fils ne
portent pas de numéro : numéroter une liaison sans point en place un pour son numéro,
dessiné seulement comme numéro de fil et déplacé avec son fil, et les numéros de fil d'un
projet plus ancien passent sur de tels points à l'ouverture. Quand deux points d'une
liaison donnent des valeurs différentes, comme après la jonction de deux fils, le point le
plus près de la source de la liaison compte ; la vérification *Points de définition
contradictoires* (`conflicting_definition_points`) signale la liaison une fois. Les
propriétés du fil montrent d'où viennent le numéro et les
valeurs des points. La *Description* d'un point est une remarque sur sa liaison, que les formats de rapport peuvent montrer. Un point placé sur aucune ligne par la
commande `place_definition_point` planifie une liaison entre deux points de raccordement
avant qu'elle soit dessinée ; la commande `list_connections` la liste avec les valeurs du point. La liaison dessinée entre eux reprend
le point avec ses valeurs ; la vérification signale un point planifié qu'elle n'a pas pu reprendre, comme sur une page validée. La
vérification signale les lignes de câbles inconnus ; la
vérification *Points de définition sur aucun fil* (`orphan_definition_point`) signale
les points à côté des fils.

Glisser l'outil *Point de définition de liaison* à travers plusieurs fils place un point sur
chacun d'eux. Les points sont alors sélectionnés : la couleur, la section et la classe de liaison
saisies dans les propriétés vont sur tous, et *Aligner* et *Répartir* font glisser les
points le long de leurs fils. Les commandes `place_definition_points` (une ligne de deux
`points`) et `update_definition_points` (`ids` et les valeurs) font de même.

Un point de définition fixe aussi le **type de conducteur**, l'**article** (la référence du fil) et la **longueur** en
mètres de sa liaison. Le type de conducteur va sur les fils comme la couleur ; l'article et la longueur sont lus sur
le point. La longueur vaut pour une seule liaison : sur des fils que plusieurs liaisons partagent, elle n'est pas
utilisée et les listes laissent la longueur vide. Les commandes qui placent ou modifient des points de définition et
`update_connections` prennent `wire_type`, `part` et `length` ; `list_connections` et les formats de rapport
`connection.wire_type`, `connection.part` et `connection.length` les donnent.

Le **groupement** d'une liaison est un texte libre à son point de définition, p. ex. `Safety`. Un groupe de la
numérotation des fils peut prendre toutes les liaisons d'une même valeur (voir la numérotation des fils). Les mêmes
commandes l'acceptent comme `group`, et `list_connections` le donne.

## Symboles de liaison : pièces en T, coins, croisements et ponts

Trois appareils sur un même potentiel peuvent être câblés A–B et A–C ou A–B et B–C ; la
liste des réseaux seule ne permet pas de les distinguer. Une **pièce en T** (*Insertion ›
Liaisons › Pièce en T*, placée là où trois fils se rencontrent) enregistre ce choix avec
le projet, dans l'esprit des symboles de liaison d'EPLAN : ses trois accès sont le pied
(la direction de la pièce : gauche, droite, haut ou bas) et les deux bras de la barre en
travers. Quatre variantes par direction désignent l'accès *source* et l'ordre des deux
*cibles* :

| Variante | Source | Première cible | Seconde cible |
| --- | --- | --- | --- |
| 1 | bras gauche / supérieur | l'autre bras (tout droit) | le pied |
| 2 | bras droit / inférieur | l'autre bras (tout droit) | le pied |
| 3 | pied | bras gauche / supérieur | bras droit / inférieur |
| 4 | pied | bras droit / inférieur | bras gauche / supérieur |

Les deux fils physiques de la liaison vont de l'appareil à la source à l'appareil à la
première cible et à l'appareil à la seconde cible. L'appareil d'un accès est le premier
point de connexion le long de son fil, aussi à travers des points d'interruption ; là où
le fil atteint une autre pièce en T, celle-ci transmet ses cibles (quand le fil arrive à
sa source) ou sa source. La liste des liaisons, les schémas de liaisons, le câblage de
l'armoire, les faisceaux et tout autre consommateur des liaisons utilisent ce résultat.
Les liaisons sans pièce en T gardent l'ordre du schéma comme auparavant, et une pièce qui
ne convient pas à ses fils (pas trois fils, aucun dans sa direction, un point de
connexion à cet endroit) est ignorée et signalée par la vérification *Symboles de
liaison*, de même que deux symboles sur un point et une liaison que ses symboles câblent
en boucle (plus de fils que ses appareils n'en demandent, par exemple les sources de deux
pièces en T qui se font face de part et d'autre d'un fil).

Le symbole est une courte diagonale de la source à la seconde cible (la première cible
est tout droit) : le fil vers la seconde cible s'infléchit dans la diagonale au lieu de
partir du point de la pièce en T, dans sa propre couleur, de sorte que la dérivation se
lit d'un coup d'œil ; *Représentation › Point* dessine à la place le point de connexion
habituel et garde le cheminement. Le panneau des propriétés montre les quatre variantes
sous forme d'aperçus avec les cibles numérotées, la direction, et les fils de la liaison.
Faire pivoter ou refléter le dessin tourne la pièce avec ses fils. Les symboles de
liaison suivent leurs fils : quand un appareil ou une dérivation se déplace le long du
rail, la pièce en T glisse avec la dérivation ; quand le rail se déplace, ses dérivations
s'étirent et la pièce reste dessus ; quand tout le point de jonction se déplace, la pièce
se déplace avec lui.

Tant qu'un outil de symbole de liaison est actif, le panneau Propriétés (réaffiché par
l'outil quand il était fermé) contient les cheminements du prochain symbole parmi
lesquels choisir, Tab les parcourt et R (Pivoter) tourne le symbole. Un symbole qui vient
d'être placé n'est pas sélectionné, ces choix n'agissent donc que sur les symboles encore
à placer ; un symbole placé se modifie en le sélectionnant. Une pièce en T ou un coin se
tourne vers les fils déjà présents en son point (sur un fil qui le traverse, en travers
de ce fil) et, avec la *Connexion auto* activée, vers le plus de points de connexion qui
lui font face ; l'aperçu montre les fils qu'il recevra. Le cheminement choisi reste, et
là où plusieurs directions conviennent autant, c'est la direction de R qui compte.

Un **coin** (*Insertion › Liaisons › Coin*) est le deuxième symbole de liaison : deux
fils qui se rencontrent à angle droit, avec quatre orientations (Tab ou R choisit la
suivante pendant le placement). Il
ne change aucun cheminement ; son utilité est le câblage automatique : avec *Connexion
auto* activé, placer un coin (ou une pièce en T) trace des fils depuis les points de
connexion qui font face tout droit à ses bras libres (aussi depuis une pièce en T sur un
fil qui le traverse), et un symbole placé ou déplacé de sorte qu'un point de connexion
fasse face à un bras libre y est câblé. Ainsi, un coin au point de rencontre de deux
liaisons les câble toutes les deux. Un coin qui convient à ses fils n'est dessiné que
comme le coude ; un coin sans ses deux fils montre ses bras dans la couleur d'erreur et
est signalé par la vérification.

Un **croisement** (*Insertion › Liaisons › Croisement*) relie les deux fils qui se
croisent en son point, lesquels restent non reliés sans lui. Ce sont deux pièces en T
réunies : chaque extrémité de sa ligne droite (verticale ou horizontale) est câblée tout
droit vers l'autre extrémité d'abord et en travers vers un bras ensuite ; les deux
variantes décident quelle extrémité prend le bras gauche / supérieur. Dans l'exemple
d'EPLAN, un croisement vertical de variante 2 mène une liaison venant du haut d'abord
vers le bas puis vers la gauche, et une liaison venant du bas d'abord vers le haut puis
vers la droite. Un **pont** (*Insertion › Liaisons › Pont*) a lui aussi quatre fils et
forme une étoile du côté d'où vient la liaison vers les trois autres : le côté opposé
d'abord, puis le gauche ou le supérieur, puis le droit ou l'inférieur. Les deux peuvent
être dessinés comme un point, gardent alors leur cheminement, et tournent avec le dessin.
Chaque symbole est une liste de liens entre ses bras ; là où un fil atteint un autre
symbole, ce symbole transmet les appareils des bras liés à celui par lequel le fil
arrive.

Un symbole de liaison placé sur un autre **prend sa place** : une pièce en T sur un coin garde les deux fils, se tourne vers eux et, avec
*Connexion auto*, est reliée au point de raccordement en face de son nouveau bras. Un symbole sans bras pour un des fils est refusé, et un point de coupure ne remplace rien. Tant qu'un outil de symbole est actif, *Point* dans le volet Propriétés dessine les prochains symboles comme un point, pour tous les outils jusqu'à ce
qu'il soit désactivé ; *Paramètres › Environnement 2D et 3D* dit par quoi les outils commencent. Commandes : `replace` de `add_t_junction`, `add_corner`, `add_crossing` et `add_bridge`.

Une **liaison diagonale** (*Insertion › Liaisons › Liaison diagonale*) est droite entre les deux points cliqués, aussi en biais : deux d'entre elles
échangent les places de deux phases. Des diagonales qui se croisent ne se joignent pas, et aucun symbole de liaison ne va sur l'extrémité d'une
diagonale. Commande : `add_wire` avec les deux points.

Un **point de coupure** (*Insertion › Liaisons › Point de coupure*) garde séparés deux points de raccordement qui
se font face : les liaisons automatiques ne le traversent pas. Placé sur un fil, il retire la liaison jusqu'au prochain
point de raccordement ou dérivation des deux côtés. Il est dessiné comme une petite croix à l'écran seulement, pas à
l'impression ni dans les exports, et ne joint aucun fil ; la vérification signale celui qu'un fil traverse. Sans le point de coupure,
*Connexion auto* dessine de nouveau la liaison. Les points de coupure des macros et exports de projet EPLAN sont placés aussi.

Commandes : `add_t_junction` (direction d'après les fils présents quand elle n'est pas
donnée), `add_corner` (bras d'après les fils présents, par exemple `down left`),
`add_crossing` (`line` vertical ou horizontal, `variant` 1 ou 2), `add_bridge`
(`direction` d'où vient la liaison), toutes avec `autoconnect` pour tracer les fils vers
les points de connexion en face, `add_break_point`, `update_connection_symbol`,
`list_connection_symbols` (type, cheminement, liens et les fils de chacun).
`autoconnect` prend aussi les identifiants de symboles de liaison.

## Couper une section

*Accueil › Couper la section* coupe la sélection en gardant ses liaisons : chaque fil qui quitte la section se termine à un
point d'interruption portant le prochain numéro libre, et la section emporte un point du même numéro sur un fil court. Collée sur
une autre page, elle est reliée comme avant, et chaque point renvoie à sa contrepartie. La commande `move_circuit_section` fait les deux en
une étape, avec un `prefix` pour les numéros.

## Source et cible

Chaque liaison va d'une source à une cible : le *De* et le *Vers* de la liste des liaisons,
la liste de fils de fabrication avec les terminaisons des deux extrémités et
`list_connections`. La première règle qui décide l'emporte :

1. **Permutation :** *Permuter source et cible* sur un fil (son menu contextuel ou
   *Liaisons › Source et cible*, `exchange_connection_ends --from -K1:13 --to -X1:3`)
   inverse cette seule liaison en une étape d'annulation. Les terminaisons et les autres
   données de chaque extrémité restent à leur point de connexion et changent donc de
   colonne avec lui.
2. **Présélection :** un point de connexion d'une fonction placée peut être défini comme
   *Source* ou *Cible* (*Source ou cible* dans ses propriétés, `set_connection_point_end`) ;
   deux extrémités avec la même présélection laissent la décision à la règle suivante.
3. **Le dessin :** les jonctions en T orientées, les cibles de fils dessinées et les câbles
   d'une page avec un câble par liaison nomment leur source.
4. **Option du projet** (*Liaisons › Croisements de fils…*, *Source et cible des
   liaisons*, `wire_settings --source_by`) : *Par placement* (par défaut, l'extrémité placée
   en premier : page, puis de gauche à droite, de haut en bas) ou *Par ordre des repères*
   (l'extrémité dont le repère avec ses identifiants de structure vient en premier, puis le
   point de connexion, de sorte que deux fonctions donnent la même source quels que
   soient l'endroit et le moment où elles sont dessinées). Les extrémités sans repère gardent le placement.

Un câble a sa propre source et sa propre cible, que la vue d'ensemble des câbles, le schéma de câbles et
les liaisons de câble indiquent en premier et en second. *Source et cible des câbles* dans *Liaisons ›
Croisements de fils…* (`cable_end_rules`) contient les règles dans leur ordre ; la première qui distingue
les deux extrémités décide, d'après la première liaison du câble. Un nouveau projet a celles-ci :

1. l'extrémité à une borne ou un connecteur est la source, quand l'autre n'est à aucun ;
2. l'extrémité dont les identifiants de structure viennent en premier dans la gestion des identificateurs de structure est la source ;
3. une extrémité avec la lettre X est la cible d'une extrémité avec d'autres lettres ;
4. l'extrémité dont le repère vient en premier est la source, les nombres selon leur valeur (`-K8` avant `-K12`).

Les règles se déplacent, s'inversent, s'ajoutent et se suppriment ; si aucune ne décide, la source de la
première liaison compte. Un projet antérieur à ces règles n'en a pas, ses rapports restent donc tels
quels ; *Règles par défaut* (`cable_end_rules --default true`) prend celles d'un nouveau projet. Le tableau appartient au projet et suit un schéma de paramètres.
*Permuter source et cible* dans le menu contextuel d'un câble du navigateur des câbles
(`set_cable --exchange_ends true`) retourne un seul câble. Les liaisons elles-mêmes gardent leur source.

## Numéros de fils

Un numéro par liaison (tous ses segments de fil ; les deux côtés d'une
borne sont des liaisons distinctes). Numérotation automatique : séquentielle,
page/colonne (`3.4.1`) ou par nom de potentiel (`L1`, `+24V`), avec préfixe et valeur de
départ ; les numéros fixés à la main sont conservés. Montrés sur le schéma, dans la liste
des liaisons et la liste de fils de l'armoire ; vérifications des numéros contradictoires
et en double. Un projet avec des numéros de liaison est écrit au format de fichier 2026.12.20,
que la version 0.1.6 et les plus anciennes refusent d'ouvrir.

Pour des fils précoupés, le projet peut plutôt numéroter chaque fil (*Un numéro par
fil* dans la numérotation des fils, `set_wire_numbering --per wire`) : une liaison est
divisée en ses fils tels qu'ils sont dessinés entre les points de raccordement des
appareils, de sorte qu'une liaison bouclée de A par B vers C reçoit deux numéros, un
pour A–B et un pour B–C. Les coins et les pièces en T ne divisent pas un fil, pas plus
que les points d'interruption (le fil continue sur une autre page). La liste de fils prend le numéro
du fil entre ses deux points de raccordement, et un numéro saisi dans les propriétés
d'un fil ou fixé par un point de définition de liaison ne vaut que pour ce fil.

Le bouton derrière le champ *Numéro de fil* donne le prochain numéro libre : les derniers chiffres du numéro comptés plus loin au-delà de
tous les numéros utilisés, ou pour un champ vide le premier libre de la numérotation (commande `next_wire_number`). Le volet *Liaisons* liste les
liaisons par numéro ; *Choisir la vue* dans son menu (`⋯`) les groupe par source et cible, potentiel, classe, câble ou page.
Un clic choisit une liaison et la montre, Ctrl en ajoute d'autres et Maj une plage ; numéro, couleur, section, classe et description au-dessus de la
liste sont ceux des liaisons choisies et se modifient pour toutes à la fois, sur leurs points de définition ; une liaison sans point en
reçoit un. Un champ vidé retire la valeur, de sorte que classe, potentiel et projet comptent. Commande : `update_connections`.
Après la modification d'un numéro de fil à cet endroit, le volet propose de donner le nouveau aux autres liaisons qui ont encore l'ancien (commande
`carry_over_wire_number`) ; les liaisons sur des pages validées et celles que le filtre de la numérotation des fils laisse de côté gardent le leur.
Les **liaisons non placées** relient deux points de raccordement sans dessin : *Nouvelle liaison non placée* dans le volet, ou
`add_unplaced_connection`. Le volet les montre en italique, et les listes et rapports les contiennent. La liaison dessinée plus tard entre les deux
points reprend leurs valeurs, et la liaison non placée disparaît. *Supprimer le placement* dans le menu d'une liaison dessinée retire ses fils et
la garde comme liaison non placée avec ses valeurs (`unplace_connection`) ; un conducteur de câble et une liaison de plus de deux
points de raccordement sont refusés.
*Placer sur un fil* dans le menu d'une liaison, ou sous les valeurs de celles choisies, met ses données sur un autre fil du dessin : cliquez sur le
fil, ou glissez sur plusieurs pour placer les liaisons choisies dans l'ordre. Un point de définition de liaison y donne à la liaison du fil ce qui est
fixé sur celle placée. Une liaison non placée est alors dessinée et n'est plus parmi les non placées ; une liaison dessinée garde son numéro et sa
longueur pour elle (`place_connection`).
Dans l'autre sens, *Données d'une liaison existante* dans les propriétés d'un fil ou d'un point de définition de liaison liste les liaisons dont les données
peuvent être reprises : d'abord celles entre les mêmes points de raccordement, puis celles qui en ont un en commun, puis les autres non placées. Le point
de définition qui s'y trouve les reprend.

## Numérotation

**Numérotation** (dans l'esprit de la numérotation hors ligne d'EPLAN) : *Appareils ›
Numérotation des appareils…* renumérote les repères d'appareil par structure et lettre
d'identification dans l'ordre du schéma (page, colonne, de haut en bas) selon un format :
`letter & n` (`-K1`),
`letter & page & "." & n` (`-K3.1`), `letter & page & column` (`-K34`) ou style NFPA
`page & column & letter` (`-34K`), avec valeur de départ, pas, lettres et portée, et un
aperçu des nouveaux repères ; tout ce qui se réfère à un repère suit (articles, borniers,
connecteurs, données API, implantation d'armoire, faisceaux) ; les repères d'appareils
qui ne sont pas placés (liste des appareils, implantation d'armoire) ne sont pas donnés à
d'autres. Le comptage va colonne par colonne ou rangée par rangée (de gauche à droite, puis
vers le bas ; `renumber_devices --rows`). *Accueil › Renuméroter les pages…* numérote les pages avec départ et pas, en
recommençant par structure et en gardant les sous-pages (`3.a` ; *Accueil › Nouvelle page
› Nouvelle sous-page* insère `3.1`, `3.2`, … après la page courante). Les sections de
pages contiennent des pages et des sous-sections comme des répertoires (*Accueil ›
Nouvelle section*, faites glisser des pages dessus dans le navigateur *Pages*) ; les noms
des pages portent les numéros de section (`2.3.1`), suivent quand une section est
renumérotée ou déplacée, et la renumérotation compte par section. *Propriétés de la section* définit ce qui sépare la section et le numéro de page dans les noms de toutes les sections : `.` (`C.1`, par défaut), rien (`C1`) ou un autre caractère (`C-1`) ; une page déplacée dans une autre section garde son numéro (`C3` devient `D3` ; `set_section_separator`). La numérotation des
fils reçoit un schéma *Format* avec des espaces réservés (`{page}`, `{column}`, `{row}`,
`{potential}`, `{kind}`, `{color}`, `{cross_section}`, compteur `{n}` compté par
valeur du reste), le nombre de chiffres du compteur et le pas, et les types de potentiel
qui ne reçoivent pas de numéro (par exemple PE). Commandes : `renumber_devices`,
`renumber_pages`, `set_wire_numbering`.

**Les filtres de la numérotation des fils** disent quelles liaisons reçoivent un numéro : aucune de certains types de
potentiel, seulement celles de certains métiers (électrotechnique, technique des fluides, génie des procédés),
seulement celles à une fonction ayant une des définitions de fonction choisies, seulement celles portées par des fils
isolés, des conducteurs de câble ou des fils de faisceaux. Une liaison exclue perd un numéro automatique ; un numéro
saisi à la main reste. *Ne pas afficher les numéros sur les pages* ne garde les numéros que dans les listes ; les
étiquettes placées sur un fil les affichent encore. `set_wire_numbering` accepte `skip_kinds`, `trades`, `functions`,
`conductors` et `hidden`.

**Les schémas de numérotation des fils et des appareils** gardent ces réglages sous un nom : *Enregistrer le schéma*
dans la numérotation des fils et dans *Repères des appareils…* enregistre ce selon quoi le projet numérote
actuellement, et la liste voisine reprend un schéma. Le projet numérote selon une copie : un schéma modifié plus tard
ne change rien tant qu'il n'est pas repris ; les numéros et repères existants restent jusqu'au prochain passage. Un
schéma contient la numérotation des fils, les repères des nouveaux appareils avec leurs formats par lettre repère, ou
les deux. Le volet *Schémas* modifie, copie, exporte et importe les schémas ; un schéma importé dans un autre projet
numérote de la même manière. Ce sont des éléments de bibliothèque : une norme du projet peut les apporter. Un schéma
peut aussi ne contenir qu'un filtre : choisi à côté de *Numéroter les fils* (`renumber_wires --filter Control`), il
limite ce passage, et toutes les autres liaisons gardent leurs numéros. Commandes : `list_designation_schemes`, `set_designation_scheme`, `use_designation_scheme`, `export_designation_scheme`,
`import_designation_scheme`.

**Les groupes de la numérotation des fils** numérotent certaines liaisons à leur façon. Ils ont un ordre : le premier
groupe qui prend une liaison la numérote, aucun suivant ne le fait, et les réglages de la numérotation numérotent le
reste. Un groupe prend toutes les liaisons, celles aux points de raccordement d'automate, celles à un appareil ou celles
d'une valeur du groupement, chaque fois limitées par le filtre de la numérotation et par un filtre propre. Il a sa propre
désignation, son préfixe et son compteur, et sa propre étendue : un numéro pour une liaison, pour chaque fil ou pour un
potentiel. Un **sous-compteur** compte après la désignation, pour que les liaisons de même désignation diffèrent
(`24V.1`, `24V.2`) ; il recommence pour chaque potentiel ou chaque page, ou compte dans tout le projet. Les groupes font
partie d'un schéma : le volet *Schémas* les modifie, et la numérotation des fils nomme ceux qui sont utilisés.

Un groupe par appareil garde l'ID de l'appareil et reste donc valable après un changement de repère. Dans un autre
projet, le même ID peut être celui d'un autre appareil : le groupe n'y numérote rien tant que son appareil n'est pas
choisi de nouveau, et le volet, la numérotation des fils et les commandes le nomment (`groups_without_device`). Les
groupes ne cherchent jamais par le repère. *Enregistrer sous* et les nouveaux projets issus d'un modèle les conservent. En
ligne de commande, `set_wire_numbering` et `set_designation_scheme` acceptent `groups`, avec l'appareil par son repère :

```json
[{ "name": "Cards", "by": "plc", "prefix": "D" },
 { "name": "Supply", "by": "device", "device": "-T1", "extent": "wire", "scheme": "Potential", "sub": { "scope": "potential" } }]
```

La numérotation des appareils prend tous les appareils, ceux de la page courante, ceux sélectionnés sur la
page ou ceux d'une structure avec tout ce qui est en dessous (`=A1` prend aussi les appareils de
`=A1.P2`). *Seulement les repères avec un point d'interrogation* numérote les appareils à numéroter plus
tard (`-K1?`) et laisse tous les autres. *Un seul compteur pour différentes lettres d'identification*
compte ensemble les appareils d'une structure : `-K1`, `-K1?`, `-KT1` et `-KA1` deviennent `-K1`, `-K2`,
`-KT3` et `-KA4` ; sans cette option, chaque lettre compte à part. Un repère de la liste peut être corrigé
avant la numérotation ; les autres appareils sont comptés comme sans lui, et *Abandonner les repères
corrigés* reprend les numéros. Un repère qu'un autre appareil aurait aussi, ou qui ne peut pas en être un,
est en rouge avec la raison, et rien n'est numéroté tant qu'il en reste un. `renumber_devices` accepte
`devices`, `structure`, `only_open`, `group` et `tags` ; avec `dry_run`, il liste les nouveaux repères et
les conflits.

**Repères des nouveaux appareils** : *Appareils › Repères des appareils…* définit
comment un appareil reçoit son repère quand il est placé. Par défaut, il reçoit ses
lettres repères et le numéro suivant de sa structure (`-K1`, `-K2`). Avec *Repérer les
nouveaux appareils selon un format*, le repère suit un format qui peut nommer
l'emplacement de l'appareil : `letter & pad_digits(page, 2) & "." & column & row` donne `-Q09.2B` à un
disjoncteur en page 9, colonne 2, ligne B (`pad_digits(page, 2)` écrit au moins deux chiffres ; `column` est la colonne que montre la bande,
poursuivie sur le projet ou la structure quand le cadre numérote ainsi ses colonnes). Un format est une expression du langage de format qui relie
les noms `letter`, `page`, `column`, `row` et le compteur `n` (seul ou comme `pad(n, 3)`) par `&` ; les
formats des versions antérieures (`{letter}{n}`) sont convertis à la lecture.
Un format peut être fixé par lettre repère, un deuxième appareil au même emplacement
reçoit `.2`, et avec `n` le compteur compte par emplacement. Les contacts et autres
fonctions d'un appareil gardent son repère ; déplacer un appareil ne le change jamais,
*Numérotation des appareils…* part du même format et remet les repères en accord avec
leurs emplacements. Un numéro attribué une fois n'est plus réattribué, sauf si *Combler
les trous des appareils supprimés* est choisi ; chaque repère attribué automatiquement
est marqué dans l'historique. Commandes : `device_tags`, `next_device_tag`.

*Au placement d'un symbole* choisit entre un numéro, un repère à numéroter plus tard (`-K1?`, aucun numéro
n'est consommé) et aucun repère. Sans repère, un appareil et ses contacts restent sans nom ; bornes, épissures,
connecteurs, cartes API, boîtes d'appareil et articles placés en reçoivent toujours un, comme un symbole
dont le repère a été saisi. *Numérotation des appareils…* avec *Aussi les appareils sans repère* numérote
les fonctions principales sans repère sur les pages de schéma ; les contacts sans repère n'en reçoivent
pas, car leur appareil n'est pas connu. D'ici là, le contrôle `open_tags` nomme ces appareils.
Commandes : `device_tags` avec `insertion`, `renumber_devices` avec `untagged`.
