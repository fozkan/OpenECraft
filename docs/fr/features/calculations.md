# Dimensionnement électrique, calculs et vérification

Dimensionnement des conducteurs, court-circuit et coordination des protections, bilan de puissance, CEM, sécurité fonctionnelle et jeux de règles – tous intégrés au contrôle du projet – ainsi que le rapport de vérification de l'installation.

## Dimensionnement électrique

**Dimensionnement électrique** (IEC 60204-1) : les fils situés derrière un appareil de
protection – depuis son côté charge, à travers les contacts principaux et les relais de
surcharge – doivent supporter son courant assigné (`Current` de l'article, la valeur
haute d'une plage de réglage ; courant admissible selon le tableau 6, méthode B1) ;
les câbles reçoivent leur chute de tension jusqu'aux charges en aval
(√3 pour trois conducteurs, cuivre à la température de
service), rapport *Dimensionnement des câbles* ; le contrôle signale les fils et câbles
trop fins (erreurs) et les chutes de tension supérieures à 5 %. Un câble qui alimente
des appareils de protection, par exemple celui d'un tableau divisionnaire, est vérifié
avec le courant maximal possible : leurs courants assignés, sans dépasser ce que laisse
passer l'appareil en amont, les appareils tripolaires étant supposés chargés également
sur leurs phases. Une remarque du contrôle indique ce courant ; si la chute de tension
était alors trop grande, le câble reste *non vérifié* (pas dans les projets NFPA). Le
courant admissible est corrigé selon la température ambiante, le groupement des circuits
(IEC 60364-5-52, B.52.17 ; un nombre entre deux de ceux du tableau prend le facteur
du plus grand), l'aluminium et l'isolation PR. De 150 à 300 mm² s'appliquent les valeurs
de l'IEC 60364-5-52 (tableaux B.52.4 et B.52.5, méthode B1, trois conducteurs chargés,
pour 30 °C et corrigées de même) ; les messages et le rapport indiquent cette source. Un
câble compte avec le matériau conducteur qu'il indique lui-même ou que son article indique
(données de l'article `Conductor material: Aluminium`), sinon avec celui du projet. Une
barre d'un jeu de barres de l'implantation de l'armoire supporte le courant assigné
qu'indique son article (`Rated current: 800 A`), sans correction : un fil sur ses
conducteurs, de la section de la barre (`Bar: Cu 30 x 10 mm` : 300 mm²), qui n'appartient à
aucun câble et n'a pas de type de fil, est la barre. Un article sans ces données est *non
vérifié*. Un interrupteur-sectionneur
à fusibles équipé de barrettes de sectionnement (sous-groupe d'articles `Solid link`,
le sectionnement avant et après les transformateurs d'un comptage) ne fait que
sectionner : il ne protège rien, n'a pas de sélectivité propre et le courant le
traverse ; la charge d'un câble est le courant assigné de l'article qui assure la
fonction à son extrémité (la commande motorisée d'un disjoncteur, non le
disjoncteur). Le courant traverse le primaire des transformateurs de courant ; il
traverse les appareils de mesure et les fonctions génériques par les paires de
points de connexion que leur définition de fonction indique (*Courant traversant*,
`1:2 3:4 5:6 N:N'`) ; un compteur sur transformateurs n'en indique aucune. Le côté
réseau d'un appareil est celui tourné vers l'alimentation : les repères impairs
(1, 3, 5), les pairs (2, 4, 6) d'un appareil alimenté par ceux-ci, comme un
interrupteur-sectionneur à fusibles monté à l'envers ; `L1` / `T1` et `1/L1` / `2/T1` valent 1
et 2. Un appareil dont les repères n'indiquent aucun côté est *Non vérifié*. De même un
appareil relié à une phase ou à un potentiel positif, dessiné avec un symbole du projet et dont ni le symbole ni une
définition de fonction n'indique le type : lui affecter une définition de fonction dans ses propriétés. Un
conducteur qui aboutit à un appareil de protection plus petit – une dérivation d'un
jeu de barres vers un disjoncteur – est protégé contre les surcharges par cet appareil
(IEC 60364-4-43, 433.2.2), sauf s'il alimente aussi un contact ou un interrupteur que ne
suit aucun relais de surcharge.

**Valeurs assignées définies pour un appareil** : *Courant assigné* et *Puissance
assignée* dans les propriétés d'un appareil passent avant les données de son article –
dans le dimensionnement électrique, le bilan de puissance, le calcul de court-circuit,
l'échauffement, le bus KNX et la simulation. Si une seule des deux est définie pour un
moteur, un variateur, un chauffage, une vanne, un frein, un appareil de signalisation ou
une alimentation, l'autre suit en proportion de celle de l'article. Ce sont les valeurs
de la fonction principale de l'appareil (le disjoncteur, pas sa commande motorisée ; le
bouton-poussoir, pas son voyant). Le contrôle signale une valeur qui n'est pas un nombre
supérieur à 0 ; les calculs prennent alors celle de l'article. Quand les articles d'un
appareil n'ont pas de modèles de fonction, c'est son article principal qui protège ; le
contrôle signale un appareil dessiné comme appareil de protection dont aucun article
n'en est un avec un courant assigné.

**Un appareil de protection ou un relais de surcharge compte avec ce à quoi son article
peut être réglé**, quoi que l'appareil indique comme *Réglage du courant* ou *Courant
assigné* : un fusible et un disjoncteur de caractéristique B, C, D, K ou Z gardent le
courant de l'article, une plage de réglage limite la valeur à ses extrémités, et le
contrôle le dit. Lorsque l'article ne dit pas s'il est réglable (ni caractéristique, ni
plage), le plus grand des deux courants compte. Lorsque l'article n'indique qu'un courant qui peut être le haut d'une
plage (un déclencheur électronique, un relais) et que l'appareil indique moins, le résultat
est *Non vérifié* : saisir la plage de réglage dans l'article, par exemple `100 - 250 A`.
Un relais dont la plage finit en dessous du courant de son moteur est un avertissement. Les
résultats qui reposent sur les valeurs d'exemple d'un article inventé (`GEN.…`) nomment
l'article.
Un courant de l'article se lit comme `63 A`, `3 x 63 A` ou une plage telle que `10 - 16 A`,
`10...16 A` ou `10 to 16 A` ; un autre texte est signalé.

**La chute de tension compte de l'alimentation à la charge** : les chutes des câbles en série
sont additionnées, à travers les bornes, les contacts et les appareils de protection, et
comparées à la limite. Un message par charge, à son dernier câble, indique la chute totale,
la part de ce câble et les câbles en amont ; le rapport montre la somme sous *Depuis
l'alimentation (%)*. De plusieurs chemins vers une charge (étoile-triangle, deux
alimentations), celui dont la chute est la plus élevée compte. Derrière un bloc
d'alimentation, un transformateur et un variateur, la somme recommence. Les charges derrière des
appareils de protection comptent sur les câbles en amont avec le facteur de simultanéité du
calcul des charges, au plus avec ce que laisse passer l'appareil en amont du câble, et sur
trois phases comme réparties également ; chacune au moins avec son propre courant. Si seul le
courant maximal que des charges peuvent absorber est trop élevé, le câble est *Non vérifié*.
Un câble sans longueur ou section, ou dont le côté alimenté n'est pas connu, n'est pas dans
la somme.

**Les charges en aval d'un câble sont additionnées**, par conducteur et supposées en service
en même temps, à travers les bornes, d'autres câbles, les contacts et les contacteurs ; une
information les nomme et aucun facteur de simultanéité n'est appliqué. Un moteur atteint deux
fois (inversion, étoile-triangle) compte une fois. Les contacteurs qui se verrouillent
mutuellement ne sont pas reconnus : leurs moteurs sont additionnés. Des prises, la plus
grande compte, au plus avec ce que l'appareil de protection en amont laisse à côté des autres
charges. Chaque appareil atteint est jugé :
il est compté, laisse passer le courant, ne consomme notoirement rien (parafoudre, entrée
d'automate, voltmètre) ou est nommé comme *Non vérifié*. Un courant qui n'est qu'une limite
supérieure – ce que des contacts supportent, ce qu'une alimentation fournit – est
additionné aussi. Un appareil qui n'indique que ce que ses contacts supportent, ou une charge sans
indication de sa consommation, ne fait échouer aucun câble : le résultat est *Non vérifié*,
de même lorsque le dessin n'indique pas de quel côté un câble est alimenté. Ce qu'une carte
d'automate ou un autre appareil alimente à ses autres points de connexion est ajouté à sa propre
consommation ; si la carte a une seconde alimentation par un autre chemin, le câble est
*Non vérifié*. Une alimentation, un transformateur et un convertisseur comptent avec leurs seules
valeurs assignées. La tension d'une charge est celle entre ses propres points de connexion, à travers
les appareils de protection et les contacts : phase et neutre comme le neutre l'indique, deux phases, plus et moins, ou
le secondaire d'un transformateur. Avec la tension indiquée par ses données, la plus basse compte ; une charge soumise
à plus que sa tension assignée est *Non vérifié*, de même qu'une puissance sans aucune tension. Un démarreur
progressif compte avec le courant du moteur en aval.

**Un relais de surcharge dans les enroulements d'un moteur étoile-triangle**, entre le
contacteur de ligne et le moteur, conduit le courant assigné divisé par 1,73 et lui est
comparé ; un relais en amont des contacteurs conduit le courant entier.

**Les projets selon une norme américaine** sont dimensionnés avec les tables de NFPA
79:2024 (jeu de règles *NFPA 79* ou *UL 508A*, ou un nouveau projet avec les conventions
américaines) ou de NFPA 70:2026 (jeu de règles *NFPA 70 (NEC)*) ; *Tables de
dimensionnement* dans les conditions de pose en choisit d'autres. Chaque résultat nomme sa
table, sa colonne et ses facteurs. Un logiciel a lu ces valeurs dans les normes ; aucune
personne ne les a comparées aux normes.
- Les sections sont en AWG et kcmil ; un fil en mm² compte pour la section inférieure la
  plus proche. Le dimensionnement des fils écrit des AWG et des kcmil.
- Le courant admissible dépend de la température assignée de l'isolant (60, 75 ou 90 °C)
  et des bornes (NFPA 70, 110.14(C)), de la température ambiante et du nombre de
  conducteurs actifs. Sans isolant indiqué, la colonne 60 °C compte ; ce que seule une
  colonne supérieure permettrait est *non vérifié*.
- Un fil doit supporter le courant de son dispositif de protection ; le calibre
  normalisé suivant au-dessus de son courant admissible est permis (240.4(B)), dans les limites des petits conducteurs (240.4(D)). Dans un circuit
  de moteur, le dispositif peut être plus grand (NFPA 79, table 7.2.10.1.1 ; NFPA 70, table
  430.52(C)(1)) si un relais de surcharge protège le moteur ; les fils supportent alors
  125 % du plus grand moteur et les autres charges.
- Le courant du moteur vient des tables 430.248 et 430.250, d'après la puissance en hp
  (`10 hp`, ou une puissance qui est une ligne de la table) et la tension. Le relais de
  surcharge se règle d'après la plaque : le courant assigné de l'appareil, sinon le `Current`
  de son article. Si la plaque dépasse la table, elle compte pour les fils ; en dessous de
  1200 tr/min (vitesse assignée) la plus grande valeur compte pour les fils, la plus petite
  pour le dispositif de protection. Un moteur dont on ne connaît qu'un courant, ou dont les
  tables n'ont pas la puissance ou la tension (7,5 kW, 400 V), est calculé d'après sa plaque
  et *non vérifié* ; un moteur au-delà des tables compte d'après sa plaque. Que NFPA 70, 430.6
  vaille aussi avec NFPA 79 est notre lecture. Un projet ne peut pas indiquer ses exceptions :
  moteurs à couple élevé, à plusieurs vitesses, moteurs-couple, pompes à rotor noyé et
  moteurs marqués en ampères seulement.
- Les fusibles indiquent leur classe
  dans les données techniques `Fuse class` (`J time-delay`, `J fast`) ; sans la rapidité, la
  limite inférieure compte.
- Une chute de tension supérieure à 3 % dans un câble, ou à 5 % de l'alimentation à une
  charge, est un avertissement : le NEC le recommande, il ne l'exige pas.
- Pas encore couverts, et *non vérifiés* : conducteurs des variateurs (430.122), protection
  des transformateurs (450.5) et, là où ils décident, dérivations, moteurs CC et conducteurs
  étoile-triangle.
- Chaque fil est jugé d'après ce qui se trouve au-delà : un tronc d'après toutes les charges,
  une branche d'après les siennes. Des branches plus fines vers des dispositifs de protection
  ou des moteurs sont *non vérifiées*, car les règles des dérivations ne sont pas contrôlées.
  En dessous de 14 AWG, un dispositif de calibre supérieur est *non vérifié* sauf s'il est
  un disjoncteur électronique dont l'article l'indique (`Trip type: electronic`) avec un
  `Current limit`.
- Un relais de surcharge ou un disjoncteur-moteur peut être réglé à 115 % du courant de la
  plaque du moteur (430.32), 125 % pour certains moteurs : son `Current` (plage de réglage) ou
  son réglage de courant est comparé. Sa `Trip class` compte pour les moteurs en 16 et 18 AWG ;
  le dispositif de protection y indique les sections pour lesquelles il est marqué (`Marked for`).
- Ce que le schéma laisse ouvert est *non vérifié*, jamais « aucune charge » : anneaux, fils
  parallèles, deuxième chemin ou autre alimentation. Le neutre et les autres conducteurs de
  retour ne sont pas contrôlés, ni les fils à la sortie d'une alimentation sans dispositif de
  protection.
- Une bobine ne compte pas comme charge ; le courant de son article est celui des contacts.
- Les conducteurs d'un câble comptent comme conducteurs actifs, même si un nombre plus petit
  est indiqué ; un câble n'est jamais à l'air libre.
- Une section a besoin de son unité : `14`, `250` ou `14 THHN` sont *non vérifiés* ; `2/0` est
  en AWG, `2.5` en mm².
- Un moteur compte avec la tension de son circuit, sinon celle de son article. Sans courant sur
  sa plaque, son relais de surcharge est *non vérifié* ; sans relais, c'est le moteur.
  De plusieurs courants (`28/14 A` pour `230/460 V`), celui à la place de la tension de son
  circuit compte ; si ce n'est pas clair, si une tension est illisible ou si un seul courant
  vaut pour plusieurs tensions, il est *non vérifié*.
- Derrière les contacts, les capteurs, les appareils de mesure et les appareils de fonction
  inconnue, les charges ne sont pas suivies : un fil qui n'y supporte pas le dispositif de
  protection le plus proche en amont est *non vérifié*. Le dimensionnement n'amincit jamais un
  fil.
- Des moteurs peuvent être verrouillés entre eux, ce que le schéma ne dit pas. La propriété
  *Les moteurs en aval fonctionnent ensemble* du dispositif de protection l'indique ; qu'ils
  le font, celle du projet aussi, pour tous. Sans elle, un dispositif admis seulement si tous
  fonctionnent ensemble est *non vérifié*. Des moteurs qu'aucun contacteur ne sépare comptent
  ensemble, un moteur derrière deux contacteurs compte une fois.
- Le service de démarrage AC-3 est supposé. Un disjoncteur indique son déclenchement dans les
  données techniques `Trip type` (`inverse time` ou `instantaneous`) ; un disjoncteur à
  déclenchement instantané n'est admis que dans un démarreur combiné listé et est *non
  vérifié*.

## Calculs électriques et vérification

Les contrôles du court-circuit, du dimensionnement des fils et des câbles, de la protection
des moteurs contre les surcharges et de la sécurité fonctionnelle ont l'un de trois
résultats : *OK*, *Non conforme* ou *Non vérifié*. *Non vérifié* nomme l'appareil et ce qui
manque (`-Q3 : non vérifié, pouvoir de coupure manquant`). C'est une erreur pour la sécurité
fonctionnelle et pour le court-circuit (pouvoir de coupure, énergie passante, tenue des jeux
de barres, longueur et section des câbles) et un avertissement pour le dimensionnement. Le
bilan de puissance, le bilan des alimentations et les caractéristiques des ensembles ne
l'ont pas encore : ils omettent ce dont les données manquent, comme un moteur sans puissance
ni courant.

Les valeurs par défaut sur lesquelles repose un résultat sont indiquées comme hypothèses
(message du niveau information) : caractéristique C, courant différentiel assigné de 30 mA,
pouvoir de fermeture déduit du pouvoir de coupure, 10 kA et R/X prédéfinis au point
d'alimentation, courant de défaut minimal déduit du maximal, conducteurs de protection de
même section que les conducteurs de phase, 40 °C et un seul circuit.

Chaque fil compte avec sa propre section, un conducteur de câble avec celle qu'indique sa
ligne dans le câble, sinon avec celle du câble ; une section entre deux de celles des
tableaux compte avec le courant de la plus petite, une section supérieure à 300 mm² avec
celui de 300 mm², et n'est pas vérifiée lorsque celui-ci ne suffit pas. Des
conducteurs en parallèle entre les deux mêmes points de connexion comptent ensemble s'ils
sont identiques, sinon ils ne sont pas vérifiés. Les câbles en série derrière un appareil de
protection s'additionnent, et chacun doit supporter l'énergie passante à son début ; là où
le dessin n'indique pas l'ordre (en parallèle, en boucle), ils ne sont pas vérifiés.
Derrière un relais de surcharge, c'est son réglage qui compte ; les fils placés devant lui
peuvent aussi être dimensionnés selon ce réglage, mais doivent supporter l'énergie que
laisse passer l'appareil placé devant eux. Un relais ou un disjoncteur moteur qui ne peut
être réglé qu'à plus de 1,2 fois le courant de ses moteurs est une erreur (une limite
d'OpenECraft, pas d'une norme), à partir de 1,05 fois un avertissement. Le
courant d'un moteur est celui de son article ou le *Courant assigné* saisi sur l'appareil. La commande
`size_wires` remplace une section trop faible, même saisie à la main, et n'indique pas les
fils qu'il ne peut pas dimensionner.

Un sous-système redondant (catégorie 3 ou 4) nomme les appareils de son deuxième canal ou
indique par *Identique* que ses appareils sont installés en double ; un nouveau sous-système
commence sans catégorie, sans DCavg et sans mesures contre les défaillances de cause
commune. L'équipement de test de la catégorie 2 n'est pas contrôlé.

**Calculs électriques et vérification** (*Outils › Calculs électriques…*) :
- *Approvisionnement* : tension, schéma de liaison à la terre (TN-S, TN-C, TN-C-S, TT,
  IT), courants de court-circuit maximal et minimal au point d'alimentation, courant
  assigné ;
- *Court-circuit et coordination des protections* (IEC 60909-0 pour les réseaux
  radiaux, IEC 60364-4-41, -4-43) : la source d'après les courants de court-circuit au
  point d'alimentation (avec son R/X) ou d'après un transformateur (puissance assignée,
  uk, pertes en charge, facteur de correction KT) et le réseau amont (S''kQ) ; les
  câbles de l'alimentation jusqu'à chaque appareil de protection, puis jusqu'à
  l'extrémité de son circuit (à travers les interrupteurs-sectionneurs à fusibles et le
  primaire des transformateurs de courant et les compteurs d'énergie
  directs) ; les moteurs asynchrones sur le réseau ajoutent
  ILR / IrM = 5 (ou `Locked rotor current`) lorsqu'ils dépassent 1 % du courant de
  l'alimentation. Les appareils de protection du réseau avec leurs bandes
  temps-courant (IEC 60898-1 B / C / D / K / Z, protection moteur classe 10, fusibles
  gG / aM, déclencheurs électroniques LSI avec `Long-time delay`, `Short-time pickup`,
  `Short-time delay` ; données techniques de l'article `Characteristic`, `Breaking
  capacity`, `Making capacity`, `Instantaneous trip`, `Let-through energy`,
  `Pre-arcing energy`), remplacées par les courbes du fabricant lorsqu'elles sont
  données (`Trip curve min` / `Trip curve max` : `1.5: 600; 3: 20; 10: 0.01` en
  multiples de In, `Let-through energy: 1 kA: 8000; 6 kA: 25000`). Les bandes des
  fusibles s'arrêtent à 4 ms, une courbe du fabricant à son dernier temps : un courant
  de défaut au-delà coupe plus vite (`< 0.004` s), l'énergie traversante est prise à ce
  temps. Sont vérifiés : le pouvoir de coupure par rapport au courant de court-circuit
  et le pouvoir de fermeture par rapport à sa valeur de crête (κ d'après R/X), la
  coupure au courant de défaut minimal à l'extrémité de chaque circuit dans les temps du
  tableau 41.1 selon U0 (TN 0,8 / 0,4 / 0,2 / 0,1 s, TT 0,3 / 0,2 / 0,07 / 0,04 s,
  circuits de distribution 5 s / 1 s ; TT : dispositif différentiel nécessaire ; IT : le
  second défaut, sous U ou, avec un neutre distribué, sous U0), la tenue k²S² des
  câbles, la sélectivité avec l'appareil amont (totale / partielle jusqu'à un courant)
  d'après la table de coordination du fabricant, les fusibles gG dans un rapport de 1,6,
  l'énergie de préarc d'un fusible amont ou les bandes temps-courant ; la protection
  d'accompagnement de la table de coordination couvre un pouvoir de coupure trop faible.
  Les tables de coordination (limites de sélectivité et d'accompagnement en kA par
  référence d'article) se modifient dans la fenêtre et avec `coordination_table`.
  Rapports *Court-circuit et coupure*, *Sélectivité* (avec sa base) ;
- *Caractéristiques assignées des jeux de barres* (CEI 61439-1) : chaque jeu de barres
  de l'implantation d'armoire face aux courants de court-circuit à ses barres (ceux des
  appareils qu'elles alimentent, sinon ceux de l'appareil en amont ou de
  l'alimentation) avec son `Rated short-time withstand current: 25 kA 1 s` (`Icw` ;
  au-delà, l'énergie que laisse passer l'appareil en amont compte) et son `Rated peak
  withstand current: 52.5 kA` (`Ipk`), et les courants assignés des appareils qu'il
  alimente avec le facteur de simultanéité face à son `Rated current` ;
- *Caractéristiques assignées de l'ensemble (IEC 61439)* (CEI 61439-1, -2) : chaque
  ensemble de l'implantation d'armoire (une juxtaposition ou une armoire seule) avec
  les caractéristiques assignées déclarées dans ses propriétés (courant assigné InA,
  facteur de diversité assigné, Icw avec sa durée, Ipk, Icc avec le plus grand
  dispositif de protection pour lequel il est valable, indice de protection, forme de
  séparation) : InA face aux courants assignés de ses dispositifs de protection
  d'arrivée et au courant qui peut entrer (par eux, sinon par les dispositifs de
  protection en amont ou depuis l'alimentation), les départs avec le facteur de
  diversité assigné (sinon celui du tableau 101 selon leur nombre) face à InA ; Icw
  (au-delà, l'énergie que laisse passer le dispositif de protection aux bornes
  d'arrivée ou en amont compte), Ipk et Icc face aux courants de court-circuit aux
  bornes d'arrivée et à ses jeux de barres, Icc seulement avec un dispositif de
  protection aux bornes d'arrivée ou en amont qui ne dépasse pas celui pour lequel il
  est valable. Rapport *Caractéristiques assignées de l'ensemble (IEC 61439)*, commande
  `assembly_ratings` ;
- *Vérification de l'échauffement* (CEI 61439-1, 10.10.4), par armoire de
  l'implantation et à part de son estimation du refroidissement : chaque circuit est
  chargé à 80 % du courant assigné de ses appareils, un appareil dont l'article a un
  `Rated current` compte donc pour 0,8² = 64 % de sa `Power loss` (les pertes
  croissent avec I²), les autres appareils et une *Puissance dissipée* saisie
  pour un appareil comptent en entier, la
  dissipation supplémentaire de l'armoire en entier. Un compartiment unique jusqu'à
  630 A dont l'article d'enveloppe donne sa puissance dissipée admissible
  (`Permissible power loss: 250 W` ou `Power loss at 20 K: 87.2 W`) est vérifié
  lorsque la puissance dissipée y reste et que les appareils supportent l'air à
  l'échauffement donné par le fabricant (10.10.4.2). Sinon, jusqu'à 1600 A, la méthode
  de l'IEC/TR 60890 (10.10.4.3) : la surface de refroidissement effective Ae à partir
  des faces de l'armoire et de leurs facteurs de surface (toit 1,4, toit couvert 0,7,
  côtés libres 0,9, côtés contre un mur ou un voisin 0,5, pas de fond),
  l'échauffement de l'air à mi-hauteur Δt0.5 = d · k · P^x et en haut
  Δt1.0 = c · Δt0.5 (x = 0,804 sans et 0,715 avec ouvertures de ventilation, d d'après
  les cloisons horizontales, k et c d'après les courbes du rapport selon Ae, l'entrée
  d'air et la forme de l'armoire ; jusqu'à Ae = 1,25 m² Δt0.75 jusqu'au toit ; plus
  large que 1,5 m ou au-delà de 11,5 m² en sections fictives) et la température de
  l'air (35 °C ambiants, ou la température ambiante maximale de l'armoire si elle est
  plus élevée) au bord supérieur de chaque appareil face à la température ambiante
  maximale de son article (`Max temperature`, `Operating temperature`) ou, sans elle,
  la température d'air maximale des contrôles d'implantation pour les appareils sans
  données. Au-delà de 1600 A, avec plus de trois cloisons ou une sortie d'air
  inférieure à 1,1 fois l'entrée, l'échauffement doit être vérifié par essai.
  Approximations : le courant assigné d'une armoire est le plus grand courant assigné
  de ses appareils, les circuits ne sont pas limités ensemble à celui-ci, sous la
  mi-hauteur la droite est prolongée, les ouvertures de ventilation des armoires
  jusqu'à 1,25 m² ne comptent pas (tout du côté de la sécurité), et k et c sont des
  points relevés sur les courbes de l'IEC/TR 60890 (tels que tabulés dans l'Electrical
  installation handbook d'ABB), interpolés linéairement. Rapport *Vérification de l'échauffement
  (IEC 61439-1)* ; le contrôle avertit lorsque la puissance dissipée ou l'air à un
  appareil est trop élevé, la commande `temperature_rise` donne les facteurs ;
- *Bilan de puissance* : moteurs, variateurs, chauffages, alimentations et
  transformateurs du réseau avec puissance active / apparente et courant (`Power`,
  `Current`, `Power factor`, `Efficiency` ; une alimentation dont la puissance est
  donnée en VA comme puissance apparente), la charge (sa phase la plus chargée,
  chaque phase avec le facteur de simultanéité de ses propres charges ; une charge
  entre deux phases compte sur les deux, à la tension entre phases, aussi dans les
  courants de phase et le déséquilibre) de chaque appareil de protection, la
  demande avec le facteur de diversité assigné de l'IEC 61439-1
  (tableau 101) ou un facteur fixé, les courants de phase et le déséquilibre, et le
  bilan de charge de chaque alimentation 24 V (`Coil power`, `Current consumption`) ;
  rapports *Bilan de puissance*, *Bilan de charge des alimentations* ;
- *CEM* : câbles moteur des variateurs de fréquence blindés aux deux extrémités,
  signaux analogiques dans des câbles blindés, pas de conducteurs de puissance et de
  signal dans un même câble, protection contre les surtensions ;
- *Sécurité fonctionnelle* (ISO 13849-1) : fonctions de sécurité composées de
  sous-systèmes avec leurs appareils, catégorie, DCavg, manoeuvres par an et CCF ; PL
  par la procédure simplifiée (figure 5) d'après `MTTFd` / `B10d` des articles ou les
  valeurs certifiées `PL` / `PFHd`, combinés selon le tableau 11 ou, lorsque chaque
  sous-système a un PFHd, par leur somme, avec le SIL correspondant ; un second canal
  composé d'autres appareils est symétrisé (D.2), le DCavg provient du `DC` des
  appareils lorsque le sous-système n'en donne pas (annexe E), les appareils dont le
  T10d tombe dans la durée de mission de 20 ans sont nommés pour remplacement ;
  rapport *Fonctions de sécurité* ;
- *Jeux de règles* : bibliothèques intégrées (IEC 60204-1, IEC 61439-1,
  NFPA 79, UL 508A, NFPA 70, ISO 13849-1, CEM) et jeux de règles client (import / export
  JSON) qui resserrent les limites (chute de tension, temps de coupure, sections
  minimales, réserve de charge, déséquilibre de phases, sélectivité totale, blindage,
  protection contre les surtensions) et ajoutent des contrôles
  « chaque élément d'un périmètre (projet, pages, appareils, articles, câbles,
  liaisons, potentiels, enveloppes) qui remplit ces conditions doit remplir celle-ci » ; rapport
  *Vérification des règles* ; tous les résultats font partie du contrôle du projet.
  Une enveloppe offre ses dimensions, son article avec ses données techniques, la
  grille de ses champs (emplacements de compteur, fixations de compteur, emplacements
  de réserve et de commande, modules, zone du point de raccordement, espace pour
  appareils supplémentaires, schémas de liaison à la terre) et le gestionnaire de réseau
  du projet, de sorte que les règles qu'un gestionnaire de réseau ajoute pour les
  armoires de comptage sont aussi un fichier de jeu de règles (exemple :
  `examples/rule-sets/grid-operator-meter-cabinets.json`).

## Rapport de vérification

Le **rapport de vérification** (vérification initiale, IEC 60364-6 / DIN VDE
0100-600) comprend quatre parties : les données du rapport avec l'examen visuel, les
sources des circuits TBTS, TBTP et séparés, les circuits avec leurs résultats, et le
verdict avec la signature. Il est présenté dans les rapports *Rapport de vérification*
(les circuits), *Rapport de vérification : TBTS, TBTP et séparation* et
*Rapport de vérification : synthèse*, modifié dans le panneau *Outils › Rapport de vérification* de l'éditeur (les mêmes
sections que la page web : données du rapport et examen visuel, limites, signature,
une section par source et par circuit, *Exporter en Excel*), dans *Données de projet ›
Modifier dans un tableau* (*Rapport de vérification*, une ligne par circuit, et
*Rapport de vérification : données*, une ligne par valeur du rapport et des sources),
avec la commande `inspection_report` et sur la page web du serveur de projets.

**Les circuits** sont les appareils de protection alimentés par le réseau, dans l'ordre
du schéma, renseignés à partir du schéma :

- circuit (repère d'appareil), description (de l'appareil, sinon son texte de
  fonction), phases, les câbles derrière l'appareil avec leurs types, la section (des
  câbles, sinon des fils) ;
- appareil de protection : caractéristique de déclenchement et courant assigné
  (données d'article, comme pour le calcul de court-circuit) ;
- dispositif différentiel protégeant le circuit (le sien ou un dispositif amont) avec
  son type (`Residual current type` de l'appareil ou de son article ; un `S`, comme
  dans `A S`, désigne un dispositif sélectif) et son courant différentiel assigné ;
- l'impédance de boucle la plus élevée admise : deux tiers de U0 / Ia (Ia : le courant
  qui coupe dans le temps du tableau 41.1 ; IEC 60364-6, annexe C ; également en
  schéma TT, 411.5.4 ; IT : le second défaut, U / 2 Ia ou, avec un neutre distribué,
  U0 / 2 Ia, 411.6.4), ou, lorsqu'un dispositif différentiel protège le circuit,
  U0 / IΔn (TN, IT) et 50 V / IΔn (TT : RA × IΔn ≤ UL, 411.5.3 ; Zs inclut RA).

Ce que le projet ne donne pas est indiqué comme *manquant*, jamais supposé : pas de
caractéristique C, pas de 30 mA et aucune limite qui en découle, contrairement aux
calculs, qui les supposent.

Les résultats d'un circuit, conservés tels que saisis (`0,35`, `> 500`) et vérifiés
par rapport à leurs limites :

| Résultat | Limite |
| --- | --- |
| Continuité du conducteur de protection (Ω) | pas de limite dans la norme ; à côté, la résistance calculée d'après les câbles du circuit (longueur, section, matériau du conducteur à 20 °C), un avis au-delà de 1,5 fois celle-ci |
| Tension d'essai d'isolement (V) | au moins 500 V jusqu'à 500 V nominal, 1000 V au-delà (tableau 6.1) |
| Isolement L–PE (MΩ ; les conducteurs de phase, ou tous les conducteurs actifs reliés entre eux, par rapport à PE) | au moins 1 MΩ |
| Isolement N–PE et L–N (MΩ, lorsqu'ils sont mesurés séparément) | au moins 1 MΩ |
| Impédance de boucle Zs (Ω) | l'impédance de boucle la plus élevée ci-dessus |
| Chute de tension (%) | la limite des jeux de règles (5 % sans jeu de règles) |
| Courant de déclenchement DDR (mA) | ½ IΔn … IΔn |
| Temps de déclenchement DDR à IΔn (ms) | au plus 300 ms ; type S 130 … 500 ms |
| Temps de déclenchement DDR à 5 × IΔn (ms) | au plus 40 ms ; type S 50 … 150 ms |
| Tension de contact UB à IΔn (V) | au plus 50 V |
| Polarité | OK / Non conforme |
| Ordre des phases (circuits triphasés) | OK / Non conforme |
| Essai de fonctionnement (appareillage, verrouillages, commandes) | OK / Non conforme |
| Vérifié par, date, appareil de mesure, remarque | enregistrés |

Un circuit est *Non conforme* lorsqu'une valeur sort de sa limite ou qu'un essai a
échoué, *Conforme* lorsque la continuité, l'isolement (avec sa tension d'essai),
l'impédance de boucle, la polarité, l'essai de fonctionnement, (en triphasé) l'ordre
des phases et (avec un DDR) le temps de déclenchement à IΔn sont présents, *Incomplet*
entre les deux et *Non vérifié* sans valeurs.

**TBTS, TBTP et séparation électrique** (6.4.3.4) : chaque alimentation et chaque
transformateur du schéma est une source, avec sa tension de sortie (la `Voltage` de
l'article après le `/`, comme dans `230 V / 24 V DC`, ou `Output voltage` ; CC pour
les alimentations, CA pour les transformateurs). Le vérificateur choisit sa mesure de
protection – TBTS, TBTP, séparation électrique ou aucune mesure propre – et saisit
l'isolement de ses circuits par rapport aux autres circuits et à la terre avec la
tension d'essai : TBTS et TBTP au moins 250 V et 0,5 MΩ (tableau 6.1), séparation
électrique comme le réseau. Une source TBTS ou TBTP au-delà de 50 V CA ou 120 V CC
n'est pas conforme.

**Le courant de défaut mesuré à l'origine** est vérifié par rapport aux pouvoirs de
coupure des appareils de protection (données d'article, `Breaking capacity` ;
434.5.1) : un appareil alimenté directement depuis l'origine dont le pouvoir de
coupure est inférieur n'est pas conforme, un appareil plus en aval (où le courant de
défaut est plus faible) est marqué à vérifier ; la protection d'accompagnement par
l'appareil amont (tables de coordination) le couvre.

**Les données du rapport** : client, lieu de l'installation, installateur, motif de
la vérification (installation neuve, extension, modification, réparation),
vérificateur, appareils de mesure (IEC 61557), les valeurs mesurées à l'origine
(impédance de boucle externe Ze, courant de défaut présumé, résistance de la prise
de terre RA, liaison équipotentielle principale, la résistance des sols et parois
isolants des locaux non conducteurs : au moins 50 kΩ jusqu'à 500 V, 100 kΩ au-delà,
IEC 60364-4-41, C.1) et la date de la prochaine inspection. En schéma TT, RA ne doit
pas dépasser 50 V / le plus grand courant différentiel assigné de l'installation. En
schéma IT, le rapport ajoute l'essai de fonctionnement du contrôleur permanent
d'isolement et le courant de premier défaut Id, qui ne doit pas dépasser 50 V / RA
(411.6.2). **L'examen visuel** (6.4.2)
répond à 16 points par OK, Non conforme ou Sans objet : protection contre les chocs
électriques, barrières coupe-feu, conducteurs, appareils de protection, appareils de
sectionnement et de commande, influences externes, identification de N et PE,
appareils de commande unipolaires dans les conducteurs de phase, schémas et
avertissements, repérage, connexions, conducteurs de protection et d'équipotentialité,
accessibilité, protection complémentaire par DDR de 30 mA au plus, protection contre
les surtensions, mesures contre les perturbations électromagnétiques. Des points
propres sont ajoutés pour l'installation (les points de l'édition selon laquelle
l'installation est vérifiée, la liste de contrôle d'un client) ; ils participent au
verdict comme les autres.

**Les limites** sont des paramètres du rapport : chacune a une valeur par défaut et sa
source, et un projet fixe d'autres valeurs lorsque l'édition de la norme selon
laquelle il est vérifié diffère (*Limites* sur la carte du rapport de la page web, les
lignes `limit.<name>` de *Rapport de vérification : données*, `limit.<name>` dans le
`header` de `inspection_report`). Les valeurs par défaut ont été comparées à des
sources secondaires publiques (documents de fabricants et de formation) en
novembre 2026, non au texte des normes :

| Limite | Valeur par défaut | Source |
| --- | --- | --- |
| Résistance d'isolement minimale du réseau | 1 MΩ | IEC 60364-6, tableau 6.1 (6A dans l'édition 2006) |
| Résistance d'isolement minimale et tension d'essai TBTS et TBTP | 0,5 MΩ sous 250 V | IEC 60364-6, tableau 6.1 |
| Part de U0 / Ia que l'impédance de boucle mesurée peut atteindre | ⅔ | IEC 60364-6, annexe informative (C.61.3.6.2 de l'édition 2006) ; la BS 7671 utilise 0,8 |
| Tension limite conventionnelle de contact UL | 50 V | IEC 60364-4-41, 411.5.3 (TT), 411.6.2 (IT) |
| Temps de déclenchement DDR à IΔn / 5 × IΔn | 300 ms / 40 ms | IEC 61008-1, IEC 61009-1 |
| DDR sélectifs à IΔn / 5 × IΔn | 130 – 500 ms / 50 – 150 ms | IEC 61008-1, IEC 61009-1 |
| Tension maximale TBTS et TBTP | 50 V CA, 120 V CC | IEC 60364-4-41, 414.1.1 |
| Sols et parois isolants | 50 kΩ jusqu'à 500 V, 100 kΩ au-delà | IEC 60364-4-41, C.1 (les guides britanniques utilisent 0,5 MΩ) |
| Conducteur de protection : avis au-delà de la résistance calculée | 1,5 fois | OpenECraft ; la norme ne fixe pas de limite |

**Le verdict** du rapport est *Non conforme* lorsqu'un circuit, une source, un point
de l'examen visuel ou une valeur du rapport échoue, *Conforme* lorsque chaque circuit
et chaque source est conforme, que chaque point a une réponse, que le vérificateur est
nommé, que (TT) RA est mesurée et que (IT) le contrôleur permanent d'isolement est
essayé. **La signature** enregistre qui a signé et quand ; toute modification
ultérieure des données ou d'un résultat retire la signature. Le rapport s'exporte en
classeur Excel (sur la page web avec une feuille de synthèse, les circuits et les
sources).

**Sur site, avec une tablette ou un téléphone :** la page web du serveur de projets
([serveur de projets](../project-server.md)) montre le rapport de chaque projet sous
*Rapport de vérification* : une carte avec les données du rapport, l'examen visuel,
le verdict et *Signer le rapport*, une carte par source de circuits TBTS, TBTP ou
séparés, puis une carte par circuit avec les données
du schéma et les champs des résultats (clavier numérique, la limite à côté de chaque
champ, les valeurs hors limites marquées aussitôt ; la tension d'essai d'isolement, le
vérificateur, la date du jour et le dernier appareil de mesure sont préremplis pour un
nouveau circuit). Quiconque peut enregistrer des révisions ou modifier le projet les y
saisit et enregistre chaque carte séparément, sans ouvrir le projet et sans verrou ;
les valeurs non encore enregistrées restent dans le navigateur (même en cas de perte
de connexion). Les éditeurs qui ont le projet ouvert les reprennent à la révision
suivante ; leurs propres enregistrements les conservent (les données et les résultats
sont fusionnés carte par carte, comme les enregistrements de révision). *Excel*
télécharge le rapport.
