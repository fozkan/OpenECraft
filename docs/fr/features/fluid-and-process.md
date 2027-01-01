# Fluidique, procédé et ingénierie d'installation

Flexibles et tuyaux dans leurs propres réseaux, liens électro-fluidiques, boucles CCP, la préplanification de l'installation et l'ingénierie unifilaire / multifilaire.

## Fluidique

Les fils entre les orifices des symboles fluidiques et P&ID sont des flexibles / tuyaux
dans leurs propres réseaux (non mélangés aux potentiels électriques ; un orifice
fluidique sur un réseau électrique est une erreur), numérotés séparément des fils
(`H1`, `H2` …), avec fluide, diamètre nominal, couleur et longueur, listés dans la
*liste des flexibles*.

- *Raccords* : les symboles *Raccord en T*, *Raccord en croix*, *Raccord droit* et *Raccord coudé* relient des lignes
  comme des appareils avec un repère et un article : un flexible se termine à chaque bras, et l'article figure dans la
  nomenclature. Une simple dérivation des
  lignes dessinées reste un té sans article.

- *Liste des réseaux fluidiques* : chaque orifice reçoit sa fonction d'après sa
  désignation ISO 1219 / ISO 5599 (alimentation, pression P/1, travail A/B/2/4,
  échappement R/S/3/5, retour T, pilotage X/Y/Z/12/14, fuite L, en ligne) et chaque
  ligne de flexible son type (ligne de pression, de travail, de retour /
  d'échappement, de pilotage …) avec ses dérivations (tés).
- *Configuration des flexibles* : par flexible, tube ou tuyau, le type de ligne,
  l'article (au mètre), les raccords d'extrémité, la pression maximale et le rayon de
  courbure ; la longueur de coupe ajoute la surlongueur de coupe du projet par
  extrémité. Les tubes entre des appareils placés sont routés en 3D, dans une armoire
  comme dans un local, et la longueur de ce parcours compte lorsqu'aucune n'est fixée ;
  sans parcours 3D, c'est leur chemin par les goulottes de la plaque de montage. La *liste des tubes / tuyauteries* totalise les pièces, les longueurs
  de coupe, les coudes et les raccords par type, diamètre et article.
- *Tailles des raccordements* : une fonction d'un article indique les filetages ou les
  diamètres extérieurs de ses orifices (`G1/4`, `8 mm`), une taille pour tous ou une pour
  chacun ; un raccord indique d'abord la taille avec laquelle il se visse, puis celle du flexible.
- *Groupes d'appareils fluidiques* : terminaux de distributeurs, unités de traitement,
  blocs de distribution et groupes hydrauliques avec leurs appareils dans l'ordre des
  emplacements et le nombre de places.
- *Électro-fluidique* : les appareils fluidiques sont liés aux appareils électriques
  qui les actionnent ou les surveillent (bobines d'électrovannes, détecteurs de
  position et pressostats) ; les deux schémas affichent des références croisées l'un
  vers l'autre, et *Synchroniser* lie les électrovannes à la bobine de même numéro
  (`-QM3` → `-MB3`) et copie les textes de fonction.
- Contrôles : lignes de pression sur un retour / échappement, fluides ou diamètres
  différents sur un même flexible ou un même appareil, flexibles prévus pour une
  pression inférieure à la pression de service ou plus courts que leur parcours,
  raccords qui ne conviennent pas à leur orifice ou à leur flexible,
  électrovannes sans bobine, bobines sans vanne, liens erronés ou manquants, groupes
  pleins ou en double ; les échappements ouverts des appareils pneumatiques
  s'évacuent à l'atmosphère au lieu d'être des points de connexion ouverts.
- Rapports : *liste des réseaux fluidiques*, *configuration des flexibles*, *liste
  des tubes / tuyauteries*, *groupes d'appareils fluidiques*, *renvois
  électro-fluidiques*.

![Circuit pneumatique de l'exemple pneumatic_press avec vérins, distributeurs 5/2, régleurs de débit et références croisées vers les bobines d'électrovannes](../../images/pneumatics.png)

## Procédé (P&ID)

Les symboles P&ID (ISO 10628 : réservoir, pompes, vannes, échangeur de chaleur,
instruments) servent à la préplanification : les instruments portent des lettres de
fonction et un numéro de boucle (`TIC 101`), les boucles CCP de la préplanification
(*Outils › Fluide et procédé…*) listent leurs appareils, et la *vue d'ensemble des
boucles CCP* indique si chaque boucle est planifiée, en cours d'étude ou étudiée dans
le schéma.

## Préplanification

**Préplanification** (*Appareils › Préplanification…*) : l'installation sous forme
d'arborescence de segments (installation, zone, unité, …) avec la fonction et le lieu
hérités le long de l'arborescence et les appareils qui y sont planifiés (repère, type,
description, puissance, tension, article, macro) ; la puissance planifiée par
segment, des modèles de segments (les appareils d'un segment, ainsi que la description, la
fonction, le lieu et le niveau de détail avec lesquels commence un nouveau segment créé à partir
du modèle : *Nouveau sous-segment à partir du modèle*, `add_segment` avec `template`,
`set_segment_template`), l'état de chaque appareil planifié par rapport au
schéma (planifié, étudié, article différent ; également un contrôle et le rapport
*Préplanification*), des pages de schéma générées à partir des macros des
appareils non encore étudiés, et l'échange en CSV / Excel (commandes
`preplanning`, `add_segment`, `plan_device`, … ; outils `import_preplanning`,
`generate_preplanning_pages`). Un appareil généré, ou celui que nomme la commande
`refine_planned_device`, est le détail de son appareil planifié : l'appareil planifié
garde son ID, est lié à l'appareil par ID (aussi après un renommage de l'appareil) et
lui donne sa description et son article là où l'appareil n'en a pas.
Les objets de planification sont les tronçons et, dans un tronçon, les fonctions, boucles,
conteneurs de planification et plans de connexion (`create_planning_object` ; un objet va
dans un tronçon ou dans l'un de ses conteneurs, jamais dans une fonction). Chacun a un
niveau de détail (`set_planning_level`, 0 pour le plus grossier) ; la vérification
`preplanning` signale un niveau au-dessus du réglage `project.max_planning_level` (3 sans
valeur).
Un objet de planification peut être créé à partir d'une définition de tronçon
(`create_planning_object` avec `definition`), un élément de bibliothèque avec le type
d'objet, des valeurs par défaut et des enfants imbriqués ; les définitions intégrées, une par
type, ont le type pour clé (`segment`, `function`, …). Après un détaillage,
`refinement_diff` liste les valeurs de planification (description, article) modifiées depuis le
transfert ; une valeur modifiée à la main dans l'appareil est un conflit.
`apply_refinement_update` applique les autres en une étape et conserve les conflits. Un
appareil disparu est signalé par la vérification `preplanning` et n'est pas regénéré.

## Ingénierie unifilaire / multifilaire

**Ingénierie unifilaire / multifilaire** (*Appareils › Unifilaire / multifilaire…*) :
les appareils sont planifiés avec des symboles unifilaires (disjoncteur,
interrupteur-sectionneur, disjoncteur-moteur, fusible, relais de surcharge,
contacteur, moteur, transformateur) sur des pages de synoptique et étudiés dans le
schéma multifilaire ; les deux partagent le repère d'appareil. La fenêtre liste chaque
appareil comme planifié, étudié, absent du schéma unifilaire ou non concordant, et
génère le schéma d'une page unifilaire (symboles de puissance tripolaires,
conducteurs, bobines de contacteurs) ou un schéma unifilaire des appareils de
puissance du schéma (disposés de l'alimentation vers les charges). Le contrôle signale
les appareils planifiés, les symboles non concordants, les liaisons du schéma
unifilaire absentes du schéma et les textes de fonction différents ; *Synchroniser les
textes de fonction* remplit les textes vides à partir de l'autre représentation.
