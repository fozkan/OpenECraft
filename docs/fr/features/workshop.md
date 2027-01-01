# Assistants de câblage et de montage

L'implantation d'armoire sous forme de liste de contrôle pour l'atelier, sur un poste de bureau ou une tablette.

![L'assistant de câblage avec la liste de contrôle, le fil courant avec ses données et le fil mis en évidence en 3D](../../images/wiring-assistant.png)

## Assistant de câblage

**Assistant de câblage** (dans l'esprit d'EPLAN Smart Wiring) : l'espace de travail
*Câblage* transforme les fils routés de l'implantation d'armoire en une liste de
contrôle adaptée au tactile pour l'atelier – triée par appareil, position, section ou
numéro de fil – avec le fil courant mis en évidence en 3D, sa couleur, sa section, sa
longueur, sa longueur de dénudage et l'embout ou la cosse de chaque extrémité (deux
fils partageant un embout double l'un après l'autre, *sertir avec le fil vers …*), et
l'avancement en fils et en mètres. Les fils sont marqués comme câblés ou comme
problème (avec une note) ; les marques sont enregistrées dans le projet, de sorte que
les fils modifiés dans le schéma après leur câblage sont signalés par le contrôle. La
version web ouvre l'assistant directement avec `…/#wiring` (bureau : `--wiring`), ce
qui fait d'une tablette dans l'atelier un poste de câblage bon marché ; liste de
contrôle avec état en CSV.

Un fil peut aussi être raccordé **une extrémité après l'autre** : les boutons portant les
deux points de connexion marquent une extrémité, la seconde rend le fil câblé ; d'ici là il
compte pour moitié dans l'avancement. Si le schéma modifie le fil entre-temps, il est montré
comme modifié, même après la seconde extrémité. *Verrouiller* retient un fil pour l'instant,
avec la raison dans la note : un fil verrouillé est sauté et refuse tout autre état jusqu'à ce
que *Déverrouiller* le ramène là où il en était. Le filtre *Modifié* montre les fils modifiés
depuis leur raccordement et les fils marqués qui ne sont plus dans le projet. La commande est
`mark_wire` avec l'état `from`, `to`, `locked` ou `unlocked`.

## Assistant de montage

**Assistant de montage** (dans l'esprit d'EPLAN Smart Mounting) : le commutateur
*Montage* de l'espace de travail *Câblage* liste les éléments de l'implantation
d'armoire dans l'ordre de montage – découpes, rails, goulottes et jeux de barres,
appareils, accessoires, puis porte et parois – avec l'élément courant mis en évidence
en 3D, son emplacement, sa taille et son article, et l'avancement. Les éléments sont
marqués comme montés ou comme problème (avec une note) ; les éléments déplacés ou
dotés d'un autre article après leur montage sont signalés par le contrôle. Commandes
`mounting_list`, `mark_mounted` et `remove_old_mounting_marks` ; liste de contrôle avec état en CSV.

Un fil ou un élément cliqué dans la vue 2D ou 3D est rendu visible dans sa liste de
contrôle ; Paramètres › Apparence › *Faire défiler jusqu'au fil ou composant sélectionné*
désactive ce comportement.

## La vue 3D des assistants

La vue se tourne vers chaque fil ou élément qui devient l'actuel. *Garder la vue* conserve plutôt son
angle, son zoom et sa place ; seulement pour une autre armoire, ou quand rien de l'armoire n'est
visible, elle montre toute l'armoire du même côté. *Ajuster* montre toute l'armoire du côté habituel.
L'équipement est opaque, transparent ou masqué : l'élément actuel, ou les appareils aux deux extrémités
du fil actuel, restent toujours opaques, et tant que rien n'est l'actuel, tout est opaque. Un clic
choisit l'équipement transparent, pas l'équipement masqué ; dans l'assistant de câblage aussi un fil
derrière l'équipement transparent. Le fil actuel est dessiné dans la couleur de la sélection sur tout
son chemin, quelle que soit sa propre couleur. Ces réglages ne font pas partie du projet.

## Trouver par un code scanné

Les deux assistants ont un champ pour un **code scanné ou saisi**. Cliquez-y une fois. Un lecteur de codes-barres
ou de codes QR qui fonctionne comme un clavier saisit le code et envoie Entrée ou Tab ; le champ est alors prêt
pour le code suivant, même après le marquage du fil ou de l'élément. Dans l'assistant de câblage, un code est l'ID
d'un fil dans les listes pour machines à fils, un numéro de fil ou, à défaut, un point de raccordement
(`-K1:A1`), une borne ou un appareil (`-K1`) ; dans l'assistant de montage, un repère d'appareil ou, à défaut, un
numéro d'article. Un repère est trouvé aussi sans sa structure. Les majuscules et minuscules ne comptent que si
quelque chose est écrit exactement comme le code. Parmi plusieurs résultats vient d'abord le premier qui demande
encore du travail, ceux de l'armoire affichée avant les autres ; Entrée ou le même code encore une fois passe au
suivant. La commande est `find_by_code`.
