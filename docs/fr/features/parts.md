# Gestion des articles

La base de données d'articles partagée par tous les projets (style EPLAN) : données
commerciales, techniques et de montage, modèles de fonction, points de connexion,
graphiques 2D / 3D et l'import des données de fabricants. Les articles sont partagés
entre les installations par le
[serveur d'articles](../parts-server.md).

## Base de données d'articles

Une **base de données d'articles** globale partagée par tous les projets (arborescence
groupe principal / groupe / sous-groupe de produits, filtre), avec des données générales,
commerciales (prix, unité de prix, conditionnement, unité de quantité), techniques, de
montage (dimensions, poids), des accessoires et un **modèle de fonction** par article
(par exemple bobine A1/A2, contacts principaux, 13/14 NO). La base de données est
conservée dans un **dossier d'articles** : un fichier par article, son image et son
modèle 3D à côté (le dossier `parts/default/` des données de l'application sur le bureau,
un dossier du système de fichiers privé dans le navigateur). Un numéro d'article est
conservé exactement tel qu'il est donné, y compris un `/` que les numéros de fabricant
ont souvent (`TB.LNPG/M63`, `WAGO.750-306/000-005`, `PXC.0825670`, `PXC.0825670:/`,
`FES.5111184`, `HAR.09140060313`, `RIT.3584000`, `SLZ.10.01.29.00396`,
`PXC.SAC-4P-M12MS-M8FS SH BK/.../.`). Le fichier de l'article écrit `/`, `\` et un
point au début ou à la fin en `%2F`, `%5C` et `%2E`
(`parts/TB/LNPG%2FM63.json`) ; le numéro est lu dans le fichier, jamais dans son nom.
Un numéro ne doit pas être vide ou fait de points seulement, ni contenir de caractère de commande, ni commencer
ou finir par des espaces. Lorsque le fabricant a un code connu
(`PXC` pour Phoenix Contact, `WAGO`, `SE` pour Schneider Electric), le numéro commence par
ce code. Le numéro de commande et le numéro de type sont tous deux requis : le numéro est
ce préfixe, un point et le numéro de commande. Chaque fabricant a un numéro de commande
unique, le code de commande, donc le numéro d'article est toujours ce préfixe, un point et
le numéro de commande. Certains fabricants, tels que Phoenix Contact, WAGO et Balluff,
fournissent aussi un numéro de type distinct, la désignation descriptive du produit, qui
encode souvent des caractéristiques du produit et peut devenir très long, mais pas toujours.
Lorsqu'un fabricant n'a qu'un seul identifiant, le numéro de type reprend le numéro de
commande. Les libellés, les totaux de nomenclature, l'analyse de série et de courbe de
déclenchement, et les exports IFC et EPLAN peuvent utiliser le numéro de commande, le
numéro de type ou les deux, il est donc plus sûr de copier la valeur dans les deux
champs plutôt que de laisser `type_number` vide. Un `type_number` vide peut aussi
ressembler à des données manquantes ou inconnues, tandis que copier `order_number`
montre clairement que le fabricant n'a pas de numéro de type distinct. Le contrôle
qualité des catalogues partagés refuse un article qui ne suit pas cela. Les articles
personnels peuvent rester incomplets ; le contrôle avertit alors et
l'article peut encore être saisi et enregistré. Le gestionnaire d'articles OpenECraft montre
ces avertissements pendant que l'article est modifié. *Paramètres › Base
d'articles* liste les dossiers d'articles : l'un est actif, un autre (un checkout git, un
partage) peut être ajouté et activé. *Réinitialiser la base d'articles…* commence un
nouveau dossier vide et garde le précédent. Le premier démarrage d'une version avec
dossiers d'articles y déplace la base qu'une version antérieure conservait. Les
articles que le dossier ne peut pas garder tels quels sont nommés, et leurs données d'origine
restent dans son fichier `not-moved.json`. Un dossier
d'articles s'ouvre depuis son index de recherche (`.cache/parts-index.json`, reconstruit
à partir des fichiers d'articles s'il manque) : un fichier d'article est lu quand
l'article est affiché, modifié ou utilisé, si bien qu'une grande base s'ouvre vite.

- **Accessoires** qui ne fonctionnent qu'avec d'autres articles (contacts auxiliaires et
  de signalisation, blocs de contacts, onglet *Accessoires*) : un article liste ses
  accessoires, un accessoire peut nommer les articles auxquels il convient (*Compatible
  avec ces articles*) – l'un ou l'autre côté forme la paire, de sorte qu'un accessoire
  sert de nombreux articles et que les données d'un fabricant peuvent en ajouter un sans
  modifier ses articles principaux (le contact de signalisation Hager CZ001 nomme
  l'interrupteur différentiel CCA216D, le CDA440D nomme le CZ001). Un accessoire est
  marqué comme tel et dit où il est monté : en face avant (empilé en profondeur), sur le
  côté gauche ou droit (à côté de l'article sur le rail), sous l'article comme socle sur
  lequel il repose (le module pour composants univers N sous l'interrupteur-sectionneur à
  fusibles NH1 Hager LT153 : l'appareil prend l'encombrement du module, l'article se
  trouve centré devant lui), intégré dans l'article (le déclencheur à minimum de tension
  et le contact auxiliaire dans les logements du disjoncteur h3+ HNT161GR : pas de place
  propre, leurs bornes sont sur le disjoncteur, et leurs bobines dessinées à côté du
  disjoncteur sont des fonctions de l'accessoire, pas une seconde fonction principale) ou
  pas du tout.
  Plusieurs exemplaires d'un même article de base sont placés côte à côte le long du plus
  grand côté de l'article (les transformateurs de courant Hager LVZW150 clipsés derrière
  les trois pôles d'une réglette interrupteur-sectionneur à fusibles NH LVSG), des
  articles de base différents les uns sur les autres. Dans un projet, l'onglet *Articles*
  de l'appareil propose les accessoires qui conviennent à ses articles (*Ajouter un
  accessoire*) et montre l'article sur lequel chacun est monté ; ses fonctions s'ajoutent
  aux contacts de l'appareil ; la vérification `accessories` signale un accessoire sur un
  appareil sans article auquel il convient ; l'implantation d'armoire et la vue 3D le
  dessinent à sa place avec ses propres bornes, et l'appareil devient plus large ou plus
  profond. Un accessoire sans lequel l'article ne fonctionne pas est marqué *Requis* :
  choisir l'article pour un appareil l'ajoute, sauf si le réglage
  `project.skip_required_accessories` est activé, et la vérification
  `required_accessories` signale un appareil qui en manque. Placer l'article comme
  nouvel appareil l'ajoute aussi, dans la même étape d'annulation, et indique combien d'accessoires
  facultatifs peuvent être choisis ; la sélection d'article montre les deux à côté de l'article. Une
  **liste d'accessoires** (*Nouvelle liste d'accessoires*) est un enregistrement nommé de
  l'arborescence des articles qui contient des accessoires avec leurs quantités et auquel plusieurs
  articles renvoient : elle est modifiée une seule fois. Une liste requise avec *Insérer la liste
  complète* apporte tous ses accessoires, toute autre liste requise en demande un, et choisir la liste
  les ajoute tous. Les accessoires obligatoires sont ajoutés pour la quantité de l'article au moment où
  il est placé ou choisi ; une modification ultérieure de la quantité les laisse inchangés. Un accessoire et une liste d'accessoires ne peuvent pas avoir leurs propres
  accessoires. Ligne de commande / MCP :
  `list_accessories`, `add_accessory`, `add_accessories`, `list_accessory_lists`,
  `set_accessory_list`, `set_part_accessory`, `remove_part_accessory` ; serveur d'articles :
  `GET /parts/{number}/accessories` ;
  colonnes CSV `Accessory`, `Accessory mounting`, `Fits`, `Required accessories`, `Accessory list`
  (numéros d'article séparés par `,`, par ` | ` quand l'un contient une virgule) ;
  références BMEcat des types `accessories` et `base_product` ; XML EPLAN et EDZ
  `P_ARTICLE_ISACCESSORY` et `<accessoryposition>` (`necessary` : obligatoire ; une liste
  d'accessoires donne ses articles, obligatoires quand elle est insérée complète).
- **Liens** vers les pages et fichiers du fabricant (onglet *Liens*) : la fiche
  technique et une liste de liens, chacun avec son type (page produit, fiche technique,
  manuel, certificat, dessin, modèle 3D, données EPLAN (EDZ), description d'appareil
  (GSD, ESI), page de téléchargement) et un nom facultatif. Un lien peut aussi
  conserver une copie archivée de son adresse (`archive_url`, un instantané http ou
  https tel qu'une page de la Wayback Machine) pour le cas où l'adresse du fabricant
  cesserait plus tard de fonctionner. Les fichiers restent sur le site du fabricant
  et sont donc toujours à jour ; les détails de l'article, le portail de données et
  la page web du serveur d'articles les ouvrent dans le navigateur, ainsi que la
  copie archivée lorsqu'elle est indiquée. Un catalogue du serveur d'articles a ses
  propres liens (les pages de téléchargement du fabricant). Les catalogues fournis
  donnent à leurs articles la page produit du fabricant. Colonne CSV `Links`
  (`Type adresse [nom]`, ` | ` entre eux) et colonne CSV `Archive links`
  (`adresse archive`, ` | ` entre eux, seulement les liens qui ont une copie archivée) ;
  les documents BMEcat avec une adresse web
  et les documents externes d'EPLAN (`P_ARTICLE_EXTERNAL_DOCUMENT_1` …) sont lus et
  écrits comme liens.
- **Écarts entre sources** : fabricants et distributeurs publient parfois des
  spécifications contradictoires pour le même article. L'article conserve la valeur
  retenue dans son champ habituel (`description`, `tech_data`,
  `mounting_data.hole_thread`, …) et peut aussi lister des `discrepancies` : chacune
  nomme le champ, pourquoi cette valeur est conservée (`reason`) et ce que dit
  chaque source (`sources` : `value`, `source`, `url`, `archive_url` facultatif,
  `retrieved` au format `YYYY-MM-DD`). Les détails de l'article, le portail de
  données et la page web du serveur d'articles les montrent sous les liens. Les
  fichiers d'article JSON les portent ; la colonne CSV `Discrepancies` les tient
  comme un tableau JSON. Les anciens fichiers de catalogue et les fichiers CSV
  sans `discrepancies` restent lisibles.
- **Ensembles** : un article peut se composer d'articles composants avec des quantités
  (onglet *Accessoires*, colonne CSV `Components` : `NUM:2|NUM2`) ; la nomenclature les
  liste sous l'ensemble (ensembles imbriqués résolus à toute profondeur, prix considéré
  comme inclus). Elle prend les articles des appareils dans le relevé des articles, une
  ligne par référence d'article avec son appareil par son ID et, en dessous, les composants
  d'un ensemble ; la vérification `assembly_cycle` signale un article qui se contient
  lui-même par ses ensembles. Les fichiers XML EPLAN et EDZ donnent les composants à partir
  de `<assemblyposition>` et `<moduleposition>` (`count`) ; l'export XML EPLAN les écrit
  comme `<assemblyposition>`.
- **Variantes** : un article peut être une variante d'un autre (*Variante de* dans l'onglet
  *Portail de données*, `variant_of` dans les données de l'article, avec l'*ID de variante*
  `variant`). Le fichier de l'article de base contient toutes ses variantes, chacune avec son
  ID, son numéro d'article et seulement les champs qui diffèrent ; en fait partie un champ
  qu'une variante a vide ou à zéro là où son article de base a une valeur. Dans
  l'arborescence, la recherche et sur le serveur d'articles, chaque variante est un article
  entier sous son propre numéro. Quand l'article de base change, les champs qui étaient les
  mêmes dans la variante le suivent. Une variante dont l'article de base est dans un autre
  dossier d'articles, ou supprimé, a un fichier d'article entier à elle. Un article qui nomme
  un article de base sans ID de variante (anciens fichiers, un fichier CSV sans la colonne
  `Variant`) prend de son article de base les champs qu'il laisse vides ; dans la base de
  données d'articles, il devient une variante entière à l'ouverture, et sa prochaine
  modification le met dans le fichier de l'article de base. La vérification `variant_cycle`
  signale un tel article qui est une variante de lui-même. Colonnes CSV `Variant of` et
  `Variant`. Dans les fichiers XML EPLAN et EDZ, la variante 1 d'un article
  (`<variant>` ; la première, si aucune n'est 1) garde le numéro d'article et est l'article de
  base, les autres deviennent ses variantes : une sans numéro propre est numérotée
  `<numéro d'article>-V<P_ARTICLE_VARIANT>` (`-V2`, `-V3`, …), une avec son propre
  `P_ARTICLE_PARTNR` garde celui-ci. Les articles importés par une version plus ancienne sont
  regroupés quand ils sont importés à nouveau.
  L'export XML EPLAN écrit un article et ses variantes comme un seul `<part>` avec ses
  `<variant>`, avec leurs positions d'accessoires, de sorte que les articles importés se
  relisent tels qu'ils étaient ; une variante dont l'article de base n'est pas dans l'export
  est un `<part>` à part.
- **Variantes choisies par règle** : la *Règle de variante* d'une variante (onglet *Portail de
  données*) dit quand elle est celle à prendre, comme expression du langage de format lue sur
  l'appareil (`device.location = "A1"`). Choisir ou affecter l'article de base à un appareil prend
  la variante dont la règle s'applique, ou l'article de base si aucune ne s'applique ; quand les
  règles de plusieurs s'appliquent, la sélection est refusée et les nomme. `select_variants` (ligne
  de commande / MCP) suit à nouveau les règles après une modification du projet ; une variante sans
  règle a été choisie à la main et reste. L'article de base et ses variantes avec règle entrent
  ensemble dans le projet. Colonne CSV `Variant rule`.
- **Textes par langue** : la description et la remarque peuvent avoir un texte pour chaque langue
  (onglet *Général*, *Autres langues*). Les rapports, la nomenclature et les exports montrent celui
  de la langue source du projet, une sortie dans une autre langue celui de sa langue ; sinon la
  description et la remarque de l'article en tiennent lieu. Les pages avec des langues
  d'affichage montrent le texte de chacune, un texte que l'article n'a pas venant du dictionnaire de
  traduction. Les fichiers XML EPLAN et EDZ apportent
  et gardent toutes leurs langues. Colonnes CSV `Descriptions` et `Notes` (un objet JSON par code
  de langue).
- **Prix en plusieurs devises** : outre son prix, un article peut en avoir un pour chaque autre
  devise, chacun avec sa propre unité de prix (onglet *Prix / divers*, *Autres prix*). Le réglage du
  projet `project.part_currency` (*Devise des prix des articles* dans les paramètres) choisit celui
  que montrent les rapports, la nomenclature et les exports ; sans lui, chaque article montre le
  sien. Les prix ne sont jamais convertis : un article sans prix dans la devise choisie montre `?`,
  de même que les sommes dont il fait partie. Colonne CSV `Prices` (un objet JSON par devise). En
  ligne de commande / MCP, `set_part_data` définit les textes, les prix et la règle de variante d'un
  article du projet, `paste_part_data` reporte des domaines choisis d'un article sur plusieurs autres et
  `compare_parts` met des articles côte à côte. Dans la gestion des articles, *Reporter des données…* et
  *Comparer les articles* font de même avec les articles cochés dans l'arborescence. *Copier* demande quelles
  variantes de l'article sont copiées aussi (`copy_project_part`).
- **Données de montage typées** par article (onglet *Montage*) : distances (haut, bas,
  gauche, droite, avant, CEM, espace de service), trous de fixation avec filetage,
  découpes de porte, frontales et de face (plusieurs par article, chacune ronde ou rectangulaire
  avec son centre à partir du milieu de la vue de face, une rotation et un rayon de
  coin : tableau et aperçu dans l'onglet, forme textuelle
  `197 x 141 @ 0/-6.5 R3 15°; Ø16 @ 80/60`), puissance dissipée, dépassement d'un
  accessoire, fixation, faces, classe de collision et type de borne. Elles pilotent les
  vérifications de l'armoire, le perçage, les découpes et le calcul de climatisation ; le
  CSV a une colonne par valeur (`Power loss`, `Mounting holes`, …). Les articles plus
  anciens avec ces valeurs sous forme de lignes `Key: value` dans les données techniques
  fonctionnent toujours ; les imports et le catalogue intégré déplacent ces lignes dans
  les champs typés, l'éditeur d'articles le propose pour les articles existants. Les distances
  qui s'y trouvent et la `Stock length` des goulottes, rails et jeux de barres peuvent être données en mm, cm, m, km,
  in ou ft (`Stock length: 2 m`) ; un nombre sans unité est en mm.
  La puissance dissipée est lue en W, kW ou mW, les `Plate load` et `Door load` d'une enveloppe en kg, g, t, lb, N ou
  kN, les `Max temperature` et `Operating temperature` d'un appareil en °C, °F ou K (sans unité : W, kg et °C). Une
  valeur dans une autre unité compte comme absente ; les contrôles de l'implantation signalent une charge illisible.
- **Points de montage et surfaces de placement** du fabricant (onglet *Montage*, *Points de montage* ;
  colonne CSV `Mounting points`) : `handle foot 10/95/0; receiver front 0/0/60 45 x 90`. Un `handle` est un point
  d'accroche par lequel l'article est tenu, un `receiver` un point de montage qui reçoit le point d'accroche d'un
  autre article, chacun avec un nom et sa position depuis l'arête supérieure gauche du dos de l'article (x vers la
  droite, y vers le bas, z vers l'avant, mm) ; un point avec une taille est une surface de placement avec ses coins,
  les milieux de ses bords et son milieu. L'implantation d'armoire les propose à côté des points intégrés (commande
  `set_part_mounting`).
- **Macro du fabricant** (onglet *Graphiques*, *Macro*) : un fichier de macro avec une macro de fenêtre. Placer
  l'article sur une page dessine la macro, comme nouvel appareil avec l'article et ses accessoires obligatoires. Si
  la macro a une implantation, ses éléments sont la macro 3D de l'article : placé dans une armoire, l'article en
  apporte les autres éléments dans un groupe (commande `set_part_macro`).
- **Symbole d'une fonction** (onglet *Fonctions*, colonnes *Par défaut* et *Symbole*) : chaque fonction d'un article
  peut nommer le symbole avec lequel elle est placée : un symbole intégré, un symbole du projet ou une variante de
  symbole de l'article, avec autant de points de connexion que la fonction ; *(selon son type)* est le symbole intégré
  de son type. *Par défaut* marque la fonction avec laquelle l'article est placé ; sans marque, la variante de symbole
  par défaut est placée, sinon la première fonction. **Définir par défaut** à une variante de symbole retire la marque,
  et une macro du fabricant passe avant toutes. Les fonctions ouvertes d'un appareil sont aussi placées avec leurs
  symboles ; une variante de symbole seulement quand l'article a été placé dans le projet. Un symbole que ni le projet
  ni l'article n'a, ou qui a un autre nombre de points de connexion, n'est pas placé : le symbole intégré le remplace, et le
  contrôle `part_symbols` signale l'article et la fonction. Avant la suppression d'un symbole que des articles nomment,
  l'éditeur de symboles liste ces articles. Les symboles et la marque restent quand l'article est
  importé de nouveau ou mis à jour depuis le serveur d'articles. Colonne CSV `Function symbols` (un tableau JSON des
  clés, `*` devant celle de la fonction par défaut). Commandes : `list_part_functions`, `set_part_function`.
- **Symboles qui voyagent avec l'article** (onglet *Fonctions*, *Symboles dans l'article*) : un article emporte une copie
  des symboles de projet qu'il nomme quand il est transféré vers la base d'articles, envoyé au serveur d'articles ou
  exporté en JSON (*Extras* › *Symboles dans l'export JSON*, activé au départ), et de là dans les dossiers d'articles et
  leurs fichiers ZIP. **Copier les symboles dans l'article** le fait tout de suite. L'onglet montre de quel symbole et quel
  jour chaque copie a été faite ; modifier le symbole du projet ne change pas la copie, l'article en reçoit une nouvelle
  quand il quitte de nouveau le projet. Un projet sans le symbole reçoit la copie avec l'article. S'il a un autre dessin
  sous la même clé, son symbole reste et la copie vient à côté sous une nouvelle clé ; **Placer l'article avec** prend
  alors le symbole du projet, ou met la copie à sa place, tant qu'aucun symbole placé ne recevrait d'autres points de
  connexion. Le CSV, le XML EPLAN et les pages copiées n'emportent pas les dessins. Une copie illisible ou plus grande que
  tout symbole fait ici est laissée de côté. Commandes : `copy_part_symbols`, `use_part_symbols`.
- **Variantes de symbole** (onglet *Graphiques*) : les symboles qu'un import EPLAN (EDZ, XML d'articles) a donnés à
  l'article, chacun avec son dessin, sa clé, son type de fonction, son canal API, ses avertissements et ses placements
  non résolus. **Définir par défaut** fait d'une variante la fonction principale, placée quand aucune variante n'est
  choisie (une macro du fabricant passe avant). Sans choix par défaut, quand il manque au symbole importé les pôles d'un
  disjoncteur, d'un disjoncteur-moteur ou d'un interrupteur principal, l'éditeur demande s'il faut placer le symbole
  intégré ou le symbole importé. **Retirer** en enlève une ; les symboles déjà placés gardent leur
  dessin. **Modifier le symbole** ouvre le symbole dans l'éditeur de symboles dès que le projet l'a, donc après le
  placement de la variante ; la modification se voit sur chaque placement du projet, l'article lui-même garde le dessin
  importé. Le choix par défaut et les retraits restent quand l'article est importé de nouveau ou mis à jour depuis le
  serveur d'articles. Pour récupérer une variante retirée, supprimer l'article de la base d'articles et l'importer de
  nouveau, puis comparer les articles du projet avec la base (menu *Extras*) et reprendre ce qui diffère pour cet
  article. Commandes : `list_part_variants`, `set_part_variant_default`,
  `remove_part_variant`.
- **Points de connexion** par article (désignation, position dans la vue de face, la
  direction par laquelle le fil part) ; les articles qui n'en ont pas en propre les
  reçoivent des modèles de fonction selon la convention IEC (désignations impaires en
  haut, paires en bas, appareils de porte par l'arrière, modules API en bas, parafoudres
  avec la terre et le contact de télésignalisation en bas). Les appareils des catalogues
  fournis qui ne sont pas câblés ainsi (Victron, Pylontech, Beckhoff, alimentations
  Phoenix Contact) et les appareils 19 pouces (entrée d'alimentation à l'arrière) ont les
  leurs ; les modèles générés dessinent leurs bornes aux points de connexion. Modifiés
  dans l'éditeur d'articles (onglet *Points de connexion* : tableau, cliquer dans la vue
  de face pour en placer un) ; l'implantation d'armoire câble jusqu'à eux ; colonne CSV
  `Connection points` : `A1:22.5/0/55/up|A2:…`.
  Pour une borne en biais, *Tourné* donne l'angle par rapport à sa direction dans la vue
  de face et *Incliné* celui vers l'avant, en degrés ; le fil en part ainsi dans la vue 3D, sur la porte
  aussi. *Ouverture* est la profondeur où entre le conducteur : la longueur des embouts la
  suit. Dans la colonne CSV, ces valeurs sont derrière les limites des fils :
  `L:44/23/33/up/0.75/2.5/2/9/-30/0`.
  La *Longueur de dénudage* est celle du conducteur pour la borne : une extrémité nue est dénudée
  ainsi, et là où l'ouverture n'est pas connue, un embout est au plus aussi long. Le plus petit et le
  plus grand *Couple de serrage* de sa vis, en Nm, sont affichés par l'assistant de câblage. Dans la
  colonne CSV, ils sont en dernier : `1:5/0/40/up/0/0/0/0/0/0/9/0.5/0.6`.

## Graphiques et modèles 3D

Onglet *Graphiques* d'un article. **Image du produit** : un fichier PNG ou JPEG, conservé en petit
JPEG de 192 px au plus, comme l'image d'un fichier EDZ.

**Vue de face 2D** (SVG ou DXF) : un dessin DXF dans son unité (`$INSUNITS`), avec ses lignes, arcs,
cercles, polylignes, splines, références de bloc, surfaces pleines et textes ; ce qui se trouve sur un
calque masqué est omis. Si le fichier contient plusieurs vues (le dessin, ses présentations, ses
blocs), *Vue du dessin* en choisit une après l'import. *Pivoter de 90°* tourne la vue de face. Un
dessin d'une autre taille que les données de montage est étiré à celles-ci ; *Mettre à l'échelle de la
largeur de l'article* sert pour un dessin dans une autre unité. Pour un article avec un modèle 3D et
sans vue de face propre, *Créer à partir du modèle 3D* dessine la vue de face : les arêtes, contours
et limites de couleur du modèle visibles de face, sans les lignes entre les facettes d'une surface
ronde. Un modèle 3D tourné ensuite en demande une nouvelle : supprimer la vue de face et la créer à
nouveau.

**Modèle 3D** :

- **STL**, **OBJ** ;
- **STEP** : solides et modèles surfaciques des fichiers AP203 / AP214 / AP242, y
  compris les arêtes elliptiques et les polylignes, avec les couleurs de leurs surfaces,
  placés selon leur structure d'assemblage (aussi lorsque les corps d'une pièce dépendent d'une
  autre représentation, comme dans les modèles CAO de CADENAS, par exemple ceux de
  Rittal), tessellés et convertis en mm ;
- **IGES 5.3** : solides et surfaces limitées ;
- **Parasolid** (`.x_t` / `.x_b`) : corps des fichiers de transmission V13 et plus
  récents, plans, cylindres, cônes, sphères, tores et surfaces B tessellés exactement,
  congés et autres faces procédurales remplis à partir de leur contour ;
- **IFC** : corps tessellés, à facettes et extrudés de tous les produits, placés et
  convertis en mm ;
- **JT** : les maillages en bandes de triangles des fichiers JT 8 ;
- **SolidCraft** (`.sc`) : les corps du modèle que SolidCraft enregistre avec une
  conception, placés par ses composants ; plans et forme NURBS des faces courbes
  triangulés exactement, corps maillés tels quels. Une conception enregistrée sans le
  cache du modèle ne se lit que si elle ne contient que des corps maillés.

Le modèle de la plaque de montage d'un coffret, un fichier distinct comme le fichier
`CAD_MPL_…` des modèles CAO de Rittal, se lit avec *Importer son modèle…* sous *Plaque de
montage* : sa largeur et sa hauteur deviennent les données d'article
`Mounting size: 699 x 1896`, et un coffret de l'article reçoit une plaque de cette
taille, centrée sauf si l'article indique son `Mounting origin`.

Les articles avec des dimensions mais sans modèle en reçoivent un généré d'après ce
qu'ils sont : appareils sur rail DIN avec leurs bornes, leur levier ou leur afficheur,
bornes dans leurs couleurs (PE vert, N bleu), modules API, interrupteurs-sectionneurs à
fusibles, électronique murale avec afficheur, presse-étoupes (corps hexagonal, col et
dôme, en laiton nickelé ou en polyamide selon leur matériau et leur couleur), appareils
19 pouces et batteries en rack, modules PV, pompes, moteurs,
réservoirs, pompes à chaleur, compresseurs, sécheurs frigorifiques, vannes à levier ou à
actionneur, raccords de tuyauterie, collecteurs et unités de traitement d'air. Les
appareils des catalogues fournis sont dessinés d'après leurs photos de produit : les
onduleurs Victron avec leurs coins noirs et leur bande orange, le Cerbo GX et le
SmartShunt, le distributeur Lynx, les batteries en rack Pylontech avec poignées et
bornes, les interrupteurs-sectionneurs à fusibles, compteurs et appareils modulaires
Hager, les parafoudres DEHN avec leurs modules enfichables, les bornes EtherCAT
Beckhoff, les alimentations Phoenix Contact, les disjoncteurs-moteurs et contacteurs
Siemens. Les modèles générés sont peints (une couleur
par triangle, `colors` du maillage), comme les modèles STEP avec des couleurs de
surface ; les autres modèles importés prennent la couleur que la vue 3D donne à l'appareil. Les articles posés au sol se tiennent debout sur le sol d'une
pièce.

## Articles dans le projet

- **Articles du projet** : les articles sont copiés dans le projet lors de l'affectation ;
  *Extras › Comparer les articles du projet avec la base…* liste les différences champ par
  champ et reprend les champs cochés (commandes `list_project_part_differences`,
  `sync_project_parts`) ; transférer du projet vers la base de données, supprimer les articles
  du projet inutilisés.
- Boîte de dialogue **Sélection d'article** avec *sélection d'appareil* (seulement les
  articles qui fournissent la fonction principale de l'appareil) ; plusieurs articles par
  appareil avec quantité (contacteur + bloc auxiliaire). *Comparer les articles* met côte à
  côte les articles cochés dans son arbre ; celui qui y est choisi va à l'appareil.
- **Remplacer un article :** *Sélection d'article…* dans le menu contextuel d'un appareil
  remplace son article principal, *Remplacer l'article…* à côté d'un article dans
  l'onglet Articles des propriétés cet article ; une liste dans la boîte de dialogue
  passe du remplacement à l'ajout. Le nouvel article garde la place, la quantité et les
  fonctions liées à l'ancien ; les désignations des points de connexion restent
  (« Appliquer les désignations » prend celles du nouvel article). En ligne de commande /
  MCP : `replace_part`.
- Les modèles de fonction pilotent les **contacts de réserve** dans l'image de contacts,
  « Appliquer les désignations » (numéros des points de connexion issus de l'article) et
  le contrôle du projet (plus de fonctions placées que les articles n'en fournissent,
  articles manquants dans le projet).
  Un symbole du projet compte comme le symbole intégré dont il est une copie, un contact dessiné soi-même comme un contact de son type.
- **Sélection d'appareil en ligne de commande / MCP :** `select_part` fait d'un article
  l'article principal d'un appareil et associe ses modèles de fonction aux fonctions
  placées : une fonction garde le modèle de ses désignations de points de connexion,
  les autres prennent le modèle suivant de leur type et ses désignations. La commande
  liste les modèles restés libres (fonctions de réserve à placer) et les fonctions
  qu'aucun modèle ne fournit. Les accessoires d'un article et les articles d'un
  ensemble arrivent avec lui dans le projet. Les fonctions dont elle remplace les
  désignations propres sont listées avec les désignations qu'elles avaient. Une fonction garde
  le modèle auquel elle a été associée ; `open_templates`, `unpaired_functions` et
  `place_open_template` listent les modèles libres et les fonctions sans modèle et placent une
  fonction à partir d'un modèle libre.
- **Appareils à canaux (actionneurs KNX et similaires) :** un modèle de fonction peut nommer le
  canal qu'il représente (sa description, `Channel A`) ; une fonction placée à partir de lui, par
  `place_open_template` ou par *Appliquer les désignations*, reçoit ce nom comme texte de fonction, et
  la liste des fonctions non placées l'affiche. Ainsi un actionneur est un seul appareil : sa vue
  d'ensemble avec le raccordement au bus sur une page, chaque canal sur la page de son circuit
  avec un renvoi vers la vue d'ensemble et retour, une ligne dans la nomenclature. Les articles
  génériques `GEN.KNX-…` (alimentations, coupleur de ligne, routeur et interface IP, interface
  USB, actionneurs de commutation de 4 à 24 canaux, variateurs, actionneurs de stores, de
  chauffage et RGBW, entrées binaires) et les appareils KNX des catalogues fournis (ABB, Gira,
  Hager, Jung, MDT, Schneider Electric, Siemens, Theben) portent de tels modèles.
- **Bus KNX :** un appareil est un appareil KNX quand un de ses articles a `Bus: KNX` dans ses
  données techniques (ou que son bus de terrain est KNX). Son adresse physique est la propriété
  d'appareil *Adresse bus* (`1.1.5` ; une alimentation reçoit sa ligne, `1.1`). Le contrôle
  `knx` signale les adresses qui n'en sont pas ou sont attribuées deux fois, les lignes sans
  alimentation KNX, les lignes dont les appareils consomment plus de courant de bus que leurs
  alimentations n'en fournissent (`Bus current: 10 mA` dans les données techniques, 10 mA quand
  il manque) et les lignes de plus de 64 appareils ; l'évaluation *Appareils KNX* les liste par
  ligne. En ligne de commande / MCP : `list_knx_devices`, et `number_knx_addresses` numérote une
  ligne dans l'ordre du schéma.
- **Numéros d'article qui ne diffèrent que par la casse** (`SIE.3RT2015` et
  `Sie.3rt2015`) : le contrôle `part_number_case` les signale.
- **Contrôles des articles :** le contrôle du projet examine chaque article du projet, utilisé ou non : un numéro
  d'article attribué deux fois (`part_number_twice`), une propriété manquante ou erronée comme une dimension négative
  ou une tension sans unité (`part_properties`), un *Numéro ERP* ou *Numéro PDM* sur plusieurs articles
  (`part_system_numbers` ; le numéro qu'un import ERP a donné à l'article compte aussi), une fonction dont le symbole
  ne peut pas être placé (`part_symbols`) et les articles arrêtés avec
  leur successeur (`part_lifecycle`). Le schéma de contrôle dit lesquels sont exécutés et à quel niveau, et un message
  accepté comme contrôlé le reste à l'exécution suivante. L'arborescence des articles du projet marque ceux qui ont
  des messages ouverts, et un clic sur le message dans le volet Messages ouvre l'article.

Le volet *Nomenclature* liste chaque article avec sa quantité telle que le rapport la compte,
non groupé ou par fabricant, groupe de produits, structure ou emplacement des appareils. Un
clic sur le titre d'une colonne la trie. Un clic sur un numéro d'article montre ses appareils
sous la liste : on y change la quantité, on remplace l'article, et un clic sur le repère mène à
l'appareil sur sa page ou dans l'implantation d'armoire. Les enveloppes, plans de montage,
accessoires, rails, goulottes et jeux de barres de l'implantation et les câbles qui ont besoin de
l'article y ont aussi des lignes : un clic mène à l'emplacement, et l'article y est remplacé. Leur
quantité découle du projet et ne se modifie pas ; en la pointant, on voit de quoi. Les articles qui
découlent du système et de la taille d'une enveloppe, comme les panneaux latéraux, se modifient sur
l'enveloppe. Les faisceaux, le matériel de câblage et de repérage sont seulement nommés ; un câble
au mètre sans longueur compte comme `?`. Les numéros d'article qui ne diffèrent que par la casse ou
les espaces se nomment entre eux. Commandes : `list_bill_of_materials`, et pour les emplacements
`set_panel_item`, `set_enclosure`, `set_mounting_plane` et `apply_cable_part`.

*Grouper par* dans ce volet fait de la liste un arbre : choisissez fabricant, groupe de produits,
structure ou emplacement, ajoutez des niveaux avec *Puis par…* (emplacement, puis fabricant), ou
prenez avec *➕ Propriété* une propriété quelconque de l'article ou de l'appareil, aussi les vôtres.
Chaque groupe montre le nombre de ses lignes et se replie d'un clic. Un article dont plusieurs
groupes ont besoin figure dans chacun avec la quantité qui y est utilisée ; ensemble elles font le
total. *Aucune valeur* contient ce qui n'en a pas, comme les câbles et le matériel de câblage quand
les appareils donnent la valeur. Le groupement est conservé pour vous, pas dans le projet. Dans la
commande, `group_by` nomme les niveaux : `location,manufacturer` ou `part.supplier`.

*Numéros de position* dans ce volet donne à chaque article un numéro qui reste quand des
articles sont ajoutés ou supprimés : avec départ, pas, ordre et un comptage qui recommence par
fabricant ou groupe de produits. Tant qu'il y a des numéros, *Conserver les numéros attribués* est
coché et seuls les articles sans numéro reçoivent le suivant ; le numéro d'un article qui n'est
plus utilisé n'est pas attribué de nouveau. Un numéro isolé se saisit à son article, sous le
tableau, où il est indiqué si un autre article l'a déjà. Le rapport montre les numéros comme
position. Un article sans numéro n'y a pas de position, et le contrôle `bill_numbers` le nomme,
ainsi qu'un numéro attribué à plusieurs articles. Commandes : `number_bill_of_materials`,
`set_bill_position`, `remove_bill_positions`.

*Exporter en CSV…* et *Exporter en Excel…* dans ce volet écrivent les quantités dans un tableau à
modifier : une ligne par article de chaque appareil, avec un ID qui le retrouve. *Importer CSV /
Excel…* lit le tableau modifié et montre d'abord ce qu'il changerait ; les lignes qui ne peuvent pas
être reprises sont listées avec la raison. Ce qui est appliqué forme une seule étape d'annulation.
Les colonnes `quantity` et `position` sont relues, et le numéro de position vaut pour l'article dans
toutes ses lignes. Des colonnes peuvent être déplacées ou ajoutées ; une ligne absente et une
position vide ne changent rien. Les lignes avec `no` sous `editable` sont comptées par le programme,
comme les câbles, les armoires et le câblage. Exports : `bill_quantities_csv`,
`bill_quantities_xlsx` ; commande : `import_bill_quantities`.

*Articles sans appareil* dans ce volet montre, à la place de la nomenclature, les articles du
projet qu'aucun appareil, câble, faisceau ou appareil planifié ni rien dans l'implantation
n'utilise. Glissé par son numéro sur une page de schéma, un article y devient un appareil.
Le menu d'un article (clic droit) le montre dans la gestion des articles ou le retire du projet.
Commandes : `list_parts_without_device`, `place_part`, `delete_project_part`.

**Articles surveillés** (onglet *Appareils*, un volet) : les articles que le projet doit utiliser, saisis avant ou pendant
le dessin du schéma, chacun avec le nombre autorisé, la partie de l'installation et une description. Un article peut avoir
plusieurs entrées ; leurs nombres s'additionnent. Le volet montre combien sont utilisés et combien il en reste, comptés
comme dans la nomenclature, et liste les articles utilisés absents de la liste. Le contrôle `monitored_parts` avertit
d'un article utilisé plus souvent qu'autorisé et signale ce qui reste à utiliser. La liste ne modifie ni les appareils ni
la nomenclature.
*Placer l'appareil* sur une entrée accroche l'article au pointeur : le prochain clic sur une page place un appareil avec
lui. Un article utilisé qui n'est pas dans la liste peut aussi être glissé sur une page. *Importer CSV / Excel* lit des
entrées d'un fichier CSV ou d'un classeur Excel avec les colonnes `Part`, `Allowed`, `Section` et `Description`, ajoutées
à la liste ou à sa place ; l'export les écrit avec les quantités utilisées et restantes. Une ligne illisible fait refuser
le fichier.
*Par groupe de produits* liste les articles, aussi ceux utilisés absents de la liste, par groupe principal et groupe de
produits dans l'ordre de leurs numéros ; sans cela, ils sont dans l'ordre de saisie.
Commandes : `list_monitored_parts`, `set_monitored_part`, `remove_monitored_part` ; de la ligne de commande
`import_monitored_parts` ; exports `monitored_parts_csv` et `monitored_parts_xlsx`.

## Import et export

- **CSV** (séparé par `;`, noms d'en-tête) et **JSON**, import et export.
- Catalogues **BMEcat** (1.2 / 2005, tels que publiés par les fabricants et les
  grossistes, par exemple depuis l'EPLAN Data Portal ou les bases de données ETIM /
  eCl@ss) : identification, description, prix, fiche technique, la classe ETIM / eCl@ss
  et chaque caractéristique comme donnée technique ; les dimensions, le poids, le courant
  / la tension assignés et la puissance dissipée vont dans leurs champs (par nom de
  caractéristique, ou par les codes ETIM de la largeur, de la hauteur et de la
  profondeur).
- **XML d'articles EPLAN** : l'export de la gestion des articles d'EPLAN (`<part>` avec
  attributs `P_ARTICLE_*` et variantes, textes multilingues, groupes de produits par
  leurs numéros d'échange) est importé comme les autres formats, et les articles
  s'exportent en XML d'articles EPLAN pour le chemin inverse (gestion des articles,
  `parts_export --format eplan_xml`). Les modèles de fonction deviennent des modèles de
  fonction (entrées et sorties API comme fonctions API), les définitions de points de
  connexion des points de connexion (points de connexion sur des connecteurs comme
  `X10.1`) avec les fils que leurs bornes acceptent (plus petite et plus grande section
  en mm², converties depuis l'AWG là où seul celui-ci est donné, et le plus grand nombre
  de fils), les plans de perçage des trous de fixation : trous traversants (`Ø3.3`) ou
  taraudés (`M4`), tandis qu'une position rectangulaire ou un trou plus grand qu'une vis
  est une découpe de l'article, avec sa place et sa rotation (le `197 x 141` d'un pupitre
  IHM, 6,5 mm au-dessus du milieu de sa face avant) ; les enregistrements de perçage sont
  conservés tels quels avec l'article (leur sous-type et leur troisième dimension ne sont
  pas encore interprétés). Parmi les autres plans de perçage qu'un article énumère
  (chacun avec son propre décalage), le premier fait de découpes seulement est la
  **découpe frontale** de l'article, l'ouverture dans la porte devant lui sur la plaque
  de montage (la face avant d'un disjoncteur) ; les autres (raccordement arrière, tourné
  de 90°, autres découpes) sont conservés dans ses données de montage comme ses autres
  plans de perçage, avec lesquels un appareil placé peut être monté.
  Les données de rail d'EPLAN (hauteur d'encliquetage, décalage
  du centre) ou un texte nommant le rail
  (*DIN rail*, *Hutschiene*, *TS 35*, *TS 15*, *35 x 15*, *G 32*) font de l'article un
  article pour un rail de montage de cette taille (*Rail de montage 35 mm*).
- **EDZ** (archives de l'EPLAN Data Portal, 7-Zip ou ZIP comme ABB les publie) : le XML d'articles qu'elles
  contiennent est lu comme ci-dessus, avec les distances, la puissance dissipée et le
  lien vers la fiche technique. Les macros de fenêtre 2D incorporées deviennent des
  symboles du projet. Une macro est reconnue à son contenu, quelle que soit son extension
  (`.ema`, ou `.ems` comme EPLAN 2025 enregistre celles du Data Portal) ; un fichier de
  macro de l'article qui n'est pas une macro de fenêtre lisible par cette version est
  signalé comme tel. L'image du produit est conservée avec l'article sous forme de petit
  JPEG (192 px au plus) et montrée dans les détails de l'article avec ses données de
  montage (montage, trous, découpe, distances) et les fils que ses points de connexion
  acceptent.
  Une macro 3D de l'article (EPLAN Pro Panel, `…_3D.ema`, `P_ARTICLE_MACRO`) lui donne
  son modèle 3D quand il n'en a pas, aussi pour le XML d'articles d'un fichier EDZ
  décompressé ou d'un dossier de fabricant ; une macro dont les corps sont dans une forme
  que cette version ne lit pas, ou une macro introuvable, est signalée dans les
  diagnostics EPLAN de l'article.
  Le gestionnaire d'articles et `parts_import` enregistrent aussi les fichiers d'origine
  comme pièces jointes. Les enregistrements d'article du projet et du serveur portent les
  définitions converties et les diagnostics.
  Le XML d'article d'un fichier EDZ décompressé (`items/partxml/…part.xml`) est lu de la
  même façon : avec les fichiers de points de connexion et de plans de perçage à côté de
  lui et les macros et images sous `items/`.
- **Paquets d'armoire** (archives ZIP de configurateurs d'armoires tels que le
  configurateur Rittal) : la nomenclature (`bill-of-material.csv`) donne les articles, le
  premier est l'armoire configurée (préfixe du fabricant et nom d'après la macro EPLAN,
  par exemple `RIT.1360000`, taille d'après *WHD: 600x600x350 mm*, GTIN, identifiant de
  configuration et système de coffrets compacts dans ses données techniques) avec les
  autres lignes comme composants. L'aperçu de la macro EPLAN Pro Panel devient son image.
  Les corps de la macro (enveloppe, porte, plaque de montage, plaque passe-câbles,
  charnières et serrure) deviennent son modèle 3D, dressé debout avec la face avant vers
  +z ; une macro sans corps laisse ce rôle au modèle STEP, sans ses zones restreintes de
  découpe et de placement (gestionnaire d'articles et éditeur ; `parts_import` ne fait
  que joindre le fichier STEP). La
  face avant de la plaque de montage (ou sinon la plus grande surface tournée vers
  l'avant dans la moitié arrière de l'enveloppe) donne les données d'article
  `Mounting origin: 25/12.5/20` et
  `Mounting size: 550 x 575`, le côté des blocs de charnière à côté de la porte
  `Door hinge: right`, de sorte
  qu'une armoire de cet article reçoit cette plaque (voir
  [implantation d'armoire](panel-layout.md)).
  Les zones restreintes de la macro deviennent les *Zones interdites* de l'article
  (données de montage, `placing plate 0/0 550 x 20; cutout left 10/20 30 x 40` : type,
  face, place et taille dans les coordonnées de la face), chacune sur la face dans le
  plan de laquelle elle se trouve ; celles sur le cadre autour de la porte sont omises.
  L'implantation d'armoire les dessine et les vérifie (voir
  [implantation d'armoire](panel-layout.md#zones-interdites)). La macro, le projet EPLAN
  (`.zw1`), le fichier STEP et les documents PDF sont enregistrés comme pièces jointes.
- **Archives ZIP** telles que les fabricants les proposent au téléchargement : sans
  nomenclature, une archive est lue d'après les fichiers qu'elle contient. Tous ses fichiers
  EDZ, XML d'articles EPLAN (avec les macros, images et fiches techniques à côté), BMEcat,
  CSV et JSON sont importés en une fois, leurs articles fusionnés avec ceux déjà connus
  comme ci-dessous ; d'un article présent dans plusieurs fichiers, le premier est pris,
  dans cet ordre. Une archive avec seulement des macros EPLAN n'est pas un article : le
  message les nomme. Elle peut avoir 10 000 fichiers et 1 Go une fois décompressée, fichiers
  EDZ compris ; les archives ZIP qu'elle contient ne sont ouvertes que dans les paquets
  CAO.
- **Coquilles d'administration** (`.aasx`, CEI 63278 ; métamodèles 2.0 et 3.0, XML et
  JSON) : la plaque signalétique donne le fabricant, la référence, le type et la
  désignation, chaque autre valeur devient une ligne des données techniques
  (`Input/Voltage: 18 … 30`), les pièces nommées deviennent des accessoires. Les
  documents, dessins et modèles du paquet sont enregistrés comme pièces jointes, les
  adresses web comme liens ; un dessin DXF donne la vue de face, l'unique modèle STEP
  le modèle 3D.
- **Paquets DXF de l'EPLAN Data Portal** (ZIP avec `commercialdata.csv` et les macros en
  dessins) : les données commerciales donnent les articles ; un dessin multifilaire
  devient, pour chaque boîte noire, un symbole avec ses points de raccordement, et le
  modèle de fonctions de l'article ; les dessins unifilaires et d'ensemble deviennent
  des symboles sans points de raccordement dans la netlist, l'implantation la vue de
  face et les dimensions.
- **Paquets de WSCAD Universe** (`.wspak`, aussi plusieurs dans une archive ZIP) :
  l'article avec ses données et ses points de raccordement, et son symbole, qui peut
  être placé dans tout projet. Ce qu'un paquet contient sans équivalent dans l'article
  est signalé.
- **Paquets CAO** (ZIP de fabricants et de portails CAO avec `<numéro>_front.dxf`,
  `<numéro>_left.dxf`, …, un modèle STEP ou un fichier EDZ, aussi dans leurs propres
  archives ZIP) : les vues donnent les dimensions et la vue de face, celles d'une
  armoire avec `CAD_MPL_…_front.dxf` aussi `Mounting size`. Une dimension différente de
  celle que le dessin indique reste ouverte. Ce qu'un paquet laisse incertain est
  signalé, pas deviné.
- **Un article déjà connu :** un fichier EDZ, un XML d'articles EPLAN ou un paquet
  d'enveloppe dont l'article est déjà dans la base d'articles, sur le serveur
  d'articles ou dans un catalogue livré avec OpenECraft est fusionné avec cet article au
  lieu de le remplacer (l'éditeur, Parts Manager et `parts_import`). L'article connu est
  celui du même numéro, sinon celui de la même référence de commande du même fabricant
  (ou le seul article de cette référence ; une variante n'est reconnue qu'à son numéro) ; il garde son numéro, et les fichiers et
  références de l'import le suivent. Les valeurs de l'import l'emportent ; ce qui lui
  manque reste, comme les données d'article `Fields`, `Rows` et `Module spaces` des
  armoires et champs de Striebel & John. Le groupe et le sous-groupe restent, les
  données techniques sont fusionnées ligne par ligne (le `Clé: valeur` de l'import pour
  la même clé), les accessoires sont réunis. Les fichiers CSV, JSON et BMEcat
  remplacent toujours les articles de leurs numéros. Parts Manager et `parts_import`
  envoient un gros fichier en plusieurs requêtes ; un fichier qu'il contient plus grand
  que ce qu'accepte le serveur d'articles (32 Mo, comme certaines macros 3D d'ABB)
  n'est pas enregistré et est nommé, l'article garde le modèle qui en a été lu.

### Classes et schémas d'importation

Un article a une **classe** d'un système de classification (code, nom et système ; *Général* dans l'éditeur d'articles, les propriétés
`part.class` et `part.class_name`, colonnes CSV `Class system`, `Class` et `Class name`). Un catalogue BMEcat donne sa classe à chaque
produit. Le programme n'apporte pas de classes, car les données de ces systèmes sont sous licence : la boîte de dialogue *Classe des
articles* (*Choisir la classe…* dans l'éditeur d'articles et dans la boîte de dialogue *Import des articles*) montre l'arbre du
dernier catalogue BMEcat qui avait un système de classification, ou celui d'un fichier que vous y ouvrez :

- un catalogue BMEcat avec un système de classification,
- une liste CSV avec un en-tête : les colonnes `code` et `name`, et `parent` (le code de la classe au-dessus) ou `level` (1 au sommet) ; `system` nomme le système.

Un fichier avec plus de 200 000 classes ou 32 niveaux, avec un code en double ou une classe au-dessus d'elle-même est refusé. L'arbre
reste jusqu'à la fermeture du programme ; l'article garde sa classe.

Un **schéma d'importation d'articles** dit comment les catalogues d'un fournisseur sont lus. C'est un élément de bibliothèque du projet,
modifié dans le volet *Schémas* sous *Schémas d'importation d'articles*, et il peut venir d'un standard :

- *Fournisseurs* : un catalogue dont le fournisseur correspond à un des noms (`*` et `?`) prend le schéma de lui-même ; le suivant est donc lu comme le précédent. Un schéma sans fournisseurs vaut pour tous les autres catalogues.
- *Système de classification* et *Classe* : le système dont la classe est prise, et la classe des produits qui n'en ont pas.
- *Préfixe* et *Numéro d'article* : la première partie des références et leur modèle avec `{prefix}`, `{type}`, `{order}` et `{class}`.
- *Caractéristiques d'un produit* : une caractéristique par son code ou sa description, la propriété où elle va (`part.width`, `part.voltage`) ou la ligne des caractéristiques techniques, et le texte avec `{value}`, `{unit}` et `{feature}`. Une valeur qui ne convient pas à la propriété va dans les caractéristiques techniques ; les caractéristiques sans ligne sont lues comme sans schéma.
- *Groupes de produits des classes* : le groupe et le sous-groupe de produits d'une classe et des classes en dessous, utilisés aussi quand une classe est choisie dans la boîte de dialogue.

Commandes : `list_parts_import_schemes`, `set_parts_import_scheme`, `import_catalog_parts` (avec `class`, `classes`, `parts` et
`dry_run`), `list_part_classes`, `set_part_class` ; en ligne de commande `parts_import` avec `scheme`. Les catalogues dans des archives
ZIP et ceux importés dans Parts Manager ou sur la page du serveur d'articles sont lus sans schéma.

### Placer un symbole EPLAN

Ouvrez **Importer des articles** et sélectionnez l'EDZ ou le XML d'article du fabricant ; une boîte de dialogue annonce le résultat : pour chaque article, ce qu'il a reçu (modèles de fonction, points de connexion, plan de perçage, image, vue de face 2D, modèle 3D, les représentations de sa macro EPLAN) et ce qui n'a pas pu être lu (pour une connexion de la macro absente de ses symboles : l'appareil, les désignations, le symbole de bibliothèque et la raison), et **Afficher dans la gestion des articles** y ouvre l'article. Si l'import échoue, la boîte de dialogue en donne la raison ; **Signaler un bogue…** ouvre alors le rapport de bogue, rempli avec ce que l'import sait du fichier (aussi quand l'import a laissé quelque chose de côté). Sur le bureau, le XML d'article peut charger un EMA associé depuis le même répertoire. Sous **Centre d'insertion › Appareils**, cherchez l'article, sélectionnez-le, puis sélectionnez la variante avant de le placer. Chaque ligne a un aperçu et liste les propriétés ou les références de bibliothèque non résolues. Un EMA isolé peut aussi être ouvert avec **Importer une bibliothèque de symboles**. Les fenêtres à plusieurs appareils explicitement repérés peuvent être placées comme macros natives.

Le décodeur lit les macros de fenêtre PXF, les blocs de dessin incorporés, les transformations affines, les graphiques vectoriels de base, le texte, les images incorporées (jusqu'à 1 Mo chacune) et certains champs de propriétés. Ses correspondances SPECIAL intégrées couvrent les contacts d'API et d'appareil 13, 17 et 20, les formes de contact de connecteur et de bus 34, 35 et 37, la forme bilatérale 22 avec une désignation commune, et la forme de vue d'ensemble 40 ; le point de connexion d'appareil bilatéral 393 reçoit deux connexions comme la forme 22. Ces formes utilisent les dessins de contacts de la vue d'ensemble des symboles IEC d'EPLAN de 2007, p. 1–2. Les points de connexion d'appareil 391 et 392 des macros plus récentes (Festo, EPLAN 2025), absents de cette vue d'ensemble, sont des connexions simples dessinées comme la forme 17. Un point de connexion API ou d'appareil de la bibliothèque de symboles IEC à une seule connexion (les points L+, M et SH des macros ET 200SP de Siemens) est une connexion à son point d'insertion, et une fonction sans aucun point de connexion (la fonction principale d'une boîte API, SPECIAL 14) n'a rien à connecter, pas plus qu'une boîte noire dont les points de connexion restent ouverts (`n`, les capteurs des vannes de Festo), qui ne dessine que son cadre. Un contact de connecteur bilatéral de cette bibliothèque (les douilles et broches des servovariateurs de Festo, désignés `2:1` à l'extérieur et `2:1i` à l'intérieur) reçoit une connexion pour son côté extérieur au point d'insertion ; son côté intérieur, que la macro ne câble pas, n'en reçoit aucune. Une boîte API dessinée avec ses points de voie devient un module API complet : chaque point avec un type de données et une direction est une voie de la carte, numérotée par direction et par signal dans l'ordre de sa désignation de voie, de sorte que le module apparaît dans le navigateur API. Les points de connexion physiques XYZ continuent d'appartenir au modèle de l'armoire.

Les symboles de liaison d'une macro de fenêtre deviennent des objets natifs : les nœuds en T (SPECIAL 64, 66, 67 et 72), les angles (70) et les doubles dérivations (69) deviennent des jonctions en T, des coins et des croisements, les points d'interruption (8) le symbole de point d'interruption avec leur nom, tourné vers le point de connexion aligné avec lui, les points de définition de liaison sans graphisme (45) des points de définition de liaison, et les cadres de structure (2) des cadres de structure avec leur rectangle et leurs aspects. Les bras d'un symbole de liaison sont les directions des points de connexion de sa définition `user:eplan-lib:SPECIAL:NUMBER:VARIANT` (d'un export de projet), tournées avec le placement ; leur ordre donne la source et les deux cibles d'une jonction en T. Un angle sans cette définition se connecte comme les macros de Festo le dessinent (variantes A à D : droite et bas, droite et haut, haut et gauche, gauche et bas) ; tout autre symbole de liaison sans elle reste un placement non résolu. Une macro avec de tels objets est une macro de fenêtre, même avec un seul appareil, et son insertion trace les liaisons automatiques entre ses objets, si bien que ses fils apparaissent ; ils appartiennent à sa boîte de macro, si bien que la mise à jour de la boîte les retrace et que son enregistrement dans la bibliothèque les conserve. Avec *Connexion auto*, l'éditeur relie aussi les points de connexion encore libres au reste de la page.

L'importateur lit les références locales d'emplacement de broche et les références de transfert de potentiel connecteur/désignation entre guillemets. Les références réciproques et sans ambiguïté entre des contacts statiques mis en correspondance sur le même appareil créent des ponts natifs. Les règles à sens unique, les cibles manquantes, les identités d'appareil incertaines et les comportements d'appareil non pris en charge restent des diagnostics. L'importateur conserve les coupures de connexion auto, les métadonnées de câble/blindage et les points de définition de liaison séparément des segments de fil. Le XML source ne contient pas nécessairement une liste de fils routés de la source à la cible. [Logique des points de connexion EPLAN](https://www.eplan.help/en-us/Infoportal/Content/Plattform/2022/Content/htm/xfctdefbrowsergui_d_anschlusslogik.htm)

Dépliez **Placements non résolus** pour une variante d'article afin de voir le maître, l'objet source et les désignations de connecteur et de borne. Pour un fichier ou tout un dossier de fabricant, `cargo run -p openecraft-edz --example inspect -- PATH --references` produit en flux des lignes JSON avec les broches natives, les références en attente, les contrôles de liaison et l'état de transfert par représentation. Les coordonnées des placements non résolus sont des points d'insertion. Une définition native vérifiée de clé `user:eplan-lib:LIBRARY:NUMBER:VARIANT` fournit des ancrages de broche explicites. Un placement unifilaire portant une désignation par pôle sur chaque point de la définition (`1;2;3;4;5;6` pour trois pôles sur deux points) reçoit une broche par pôle sur chaque point, dans l'ordre de ses désignations : `1` sur le premier point, `2` sur le second, `3` de nouveau sur le premier ; les désignations d'un même point s'écrivent `1/3/5`. Un tel symbole est la représentation unifilaire de son appareil : une liaison unifilaire entre deux de ces points représente un conducteur par pôle, de la première désignation d'un point à la première de l'autre (`2`–`1`, `4`–`3`, `6`–`5`), et la vérification **Unifilaire / multifilaire** signale un conducteur que le schéma ne relie pas. Les dessins PDF non enregistrés peuvent être conservés sous `user:pdf-review:LIBRARY:NUMBER` pour comparaison et ne participent pas à la mise en correspondance.

Les variantes partielles peuvent être inspectées et placées. Les symboles maîtres manquants, les propriétés non prises en charge, les états d'espace réservé et les autres objets non traités sont signalés. Les réglages de calque incorporés ainsi que les épaisseurs de plume explicites et les couleurs prédéfinies sont repris. Les palettes personnalisées, les motifs de tirets exacts et les remplissages peuvent différer d'EPLAN. La reconstruction automatique du câblage d'un projet EPLAN complet et la conversion de modèles 3D sont hors du champ du décodeur 2D. La réimportation actualise les graphiques non modifiés dont les extrémités sont compatibles. Les modifications locales et les géométries de broche existantes priment sur une révision en conflit. Le choix par défaut et les variantes retirées d'un article restent tels quels (*Variantes de symbole* dans l'éditeur d'articles).

Les définitions `user:eplan-lib:LIBRARY:NUMBER:VARIANT` n'ont pas à être dessinées à la main : `import_eplan_symbols --path <export.epj>` les lit dans un export de projet (PXF) d'EPLAN (reconnu à son contenu, quelle que soit l'extension du fichier), qui contient les bibliothèques de symboles des données de base du projet : les points de connexion (avec leurs directions) et le graphisme de chaque variante. Il lit aussi l'export d'une seule bibliothèque de symboles (`.esl`, *Données de base › Symboles › Exporter* dans EPLAN), nommée par sa racine ; un export de projet enregistré sans ses données de base liste les bibliothèques sans leurs symboles. `--symbols` nomme les symboles à lire (`IEC_symbol/20/0`, ou `IEC_symbol/20` pour toutes les variantes) ; sans cela, l'outil lit les maîtres que les macros de ses articles n'ont pas pu associer et dont le projet n'a pas de définition, si bien que les définitions dessinées ou corrigées à la main restent ; `--refresh` relit aussi les définitions du projet. Une définition de même clé est remplacée, de sorte qu'un symbole de bibliothèque modifié est actualisé, et le résultat liste les clés remplacées. La même importation est la commande `import_eplan_symbol_definitions` du plugin de dessin, qui prend le texte de l'export (`xml`). Seuls les symboles demandés sont analysés, si bien qu'un gros export est lu en quelques secondes. Les macros de fenêtre et les articles importés auparavant gardent leurs placements non résolus : importez-les de nouveau pour les associer aux nouvelles définitions.

Dans l'éditeur, *Importer une bibliothèque de symboles…* et un fichier `.esl` déposé montrent les symboles de l'export dans l'aperçu d'importation, une ligne par symbole avec toutes ses variantes. Cochez les symboles dont le projet a besoin (une bibliothèque en contient des milliers) et appliquez : ils sont ajoutés en une seule étape d'annulation. Quand des articles du projet attendent des symboles du fichier, seuls ceux-ci sont cochés au départ. Une définition que le projet a déjà reste telle quelle, et l'aperçu compte celles qui sont dessinées autrement dans le fichier. `import_into --path <library.esl> --dry_run false` ajoute tous les symboles de l'export en ligne de commande.

Sur le bureau, l'éditeur prend ces définitions lui-même dans un dossier de tels exports de bibliothèques de symboles : *Paramètres › Général › Bibliothèques de symboles EPLAN › Choisir le dossier…* (ou la même ligne dans le dialogue *Import des articles*). Une importation d'un fichier EDZ, d'un fichier d'articles ou d'une macro de fenêtre ajoute alors au projet, depuis ce dossier, les définitions qui manquent à ses macros. OpenECraft ne fournit aucune bibliothèque de symboles EPLAN ; le dossier contient les exports de votre propre EPLAN, et `parts_import --master_data <dossier>` fait de même en ligne de commande.

## Préfixes de fabricant

Un numéro d'article s'écrit `<prefix>.<rest>` : le préfixe du fabricant, un point et le
reste du numéro (`SIE.3RT2015-1BB41`, `WAGO.221-412`, `PXC.2904600`). Le préfixe est le
texte avant le premier `.`. Un numéro sans `.` n'a pas de préfixe, et son fichier se
trouve dans le dossier `_`. Le fichier de l'article est `<prefix>/<rest>.json` sous le
dossier d'articles (`crates/openecraft-parts/src/part_file.rs`). Le dossier du préfixe
est écrit en majuscules et contient au plus 16 caractères ASCII, de sorte que `sie.x` et
`SIE.y` partagent le dossier `SIE`. Le numéro est lu dans le fichier, jamais dans son nom.

Les fichiers EPLAN donnent le fabricant et le fournisseur d'un article sous forme de code
(`SIE`). L'import écrit le nom d'un code connu (`Siemens`), tel que l'ont les catalogues
fournis ; un code inconnu reste tel quel. L'export vers EPLAN écrit de nouveau le code. Les
articles enregistrés avec un code par une version antérieure le gardent : les filtres, le
tri et le serveur d'articles traitent le code et le nom comme un seul fabricant et
affichent le nom, et la recherche trouve un article par les deux. `MANUFACTURERS` et
`ALIASES` dans `crates/openecraft-parts/src/tidy.rs` tiennent les codes intégrés, les noms
et les autres graphies qu'un import reconnaît (`Moeller` et `Eaton` sont `MOE`).

*Fabricants* dans la gestion des articles ouvre la liste des noms courts (`SIE`) et des noms
longs (`Siemens`), qui vaut aussi pour le fournisseur. Elle commence par les codes
intégrés ; les entrées peuvent être ajoutées, modifiées et supprimées, et *Restaurer les
entrées intégrées* abandonne ces modifications. Un nom court appartient à une seule entrée,
sans tenir compte de la casse. L'import de fichiers d'articles, l'export vers EPLAN, les
filtres, la recherche et les arborescences d'articles de l'éditeur suivent la liste ; les
articles restent tels qu'ils sont enregistrés. Un nom intégré seulement écrit autrement
(`Siemens AG`) couvre toujours les articles enregistrés sous `Siemens`. La liste appartient
à la base d'articles : le dossier d'articles garde les modifications dans
`manufacturers.json` (`{ "ACME": "Acme Controls", "GE": null }`, `null` pour une entrée
supprimée), si bien que les codes intégrés plus tard s'y ajoutent. Un serveur d'articles
garde sa propre liste, que *Fabricants* dans Parts Manager montre et modifie ;
*Télécharger dans la base* reprend ses entrées avec les articles. L'import
de projets EPLAN utilise la liste de la base d'articles, la ligne de commande celle de
`--parts_database` ou du serveur d'articles choisi. Les droits sur un serveur d'articles
suivent les codes intégrés.

Un import BMEcat construit un nouveau numéro à partir du premier mot du nom du
fabricant ou du fournisseur, lettres et chiffres ASCII seulement, en majuscules
(`Phoenix Contact GmbH` donne `PHOENIX.2904600`). Un catalogue contribué au dépôt utilise
le préfixe revendiqué du fabricant.

### Codes utilisés

| Code | Fabricant |
| --- | --- |
| `A-B` | Allen-Bradley |
| `ABB` | ABB |
| `AVE` | AVENTICS |
| `BAL` | Balluff |
| `BEL` | Belden |
| `BEN` | Bender |
| `CDF` | Cardiff Cable |
| `CG` | Carlo Gavazzi |
| `CHT` | Chint |
| `DAN` | Danfoss |
| `DOLD` | E. Dold & Söhne |
| `EKF` | EKF Elektrotechnica |
| `FBK` | Faber Kabel |
| `FES` | Festo |
| `FIN` | Finder |
| `GCC` | General Cable |
| `GE` | General Electric |
| `HELU` | Helukabel |
| `ISK` | Iskra |
| `JAN` | Janitza |
| `JFC` | Jinfeng Cable |
| `KLM` | Klemsan |
| `LAPP` | Lapp Kabel |
| `LOV` | Lovato Electric |
| `LSIS` | LS Industrial Systems |
| `MIT` | Mitsubishi Electric |
| `MOE` | Eaton (Moeller) |
| `MOL` | Molex |
| `NEX` | Nexans |
| `OEZ` | OEZ |
| `OMR` | Omron |
| `P+F` | Pepperl+Fuchs |
| `PILZ` | Pilz |
| `PXC` | Phoenix Contact |
| `RIT` | Rittal |
| `RXT` | Roxtec |
| `SAN` | Sassin |
| `SBA` | SBA-TrafoTech |
| `SCHM` | Schmersal |
| `SCHR` | Schrack Technik |
| `SE` | Schneider Electric |
| `SEW` | SEW-Eurodrive |
| `SICK` | SICK |
| `SIE` | Siemens |
| `SIG` | Sigmatek |
| `SIN` | Sinomags |
| `SKF` | SKF |
| `SMC` | SMC Corporation |
| `SNK` | Schunk |
| `STA` | R. Stahl |
| `TE` | TE Connectivity |
| `VAC` | Vacon |
| `VEGA` | VEGA |
| `VSY` | Vishay ESTA |
| `WAGO` | WAGO |
| `WEI` | Weidmüller |
| `WIE` | Wieland Electric |
| `ZIE` | Ziehl industrie-elektronik |

| Graphie | Code |
| --- | --- |
| Schneider | `SE` |
| Weidmueller | `WEI` |
| Moeller | `MOE` |
| Eaton | `MOE` |
| Pepperl Fuchs | `P+F` |
| Dold | `DOLD` |
| Stahl | `STA` |
| Lapp | `LAPP` |
| Iskra MIS | `ISK` |
| Janitza electronics | `JAN` |

Les catalogues fournis (`crates/openecraft-parts/catalogs/`) utilisent ces préfixes dans
leurs numéros d'article : `ABB`, `BECK`, `COSMO`, `DEH`, `GIRA`, `HAG`, `JAN`, `JINKO`,
`JUNG`, `LDV`, `LONGI`, `LOX`, `MDT`, `MEN`, `MER`, `PXC`, `PYL`, `SCH`, `SIE`, `SIG`,
`SJ`, `SPE`, `THEB`, `VIC`, `WAGO`, `WEI`. Les articles d'exemple génériques utilisent
`GEN`. Un préfixe déjà utilisé là est pris, même lorsque `MANUFACTURERS` ne le liste
pas. Schneider Electric est `SE` dans `MANUFACTURERS` ; les numéros du catalogue fourni
utilisent `SCH`. Le catalogue Signify fourni utilise `SIG` ; `MANUFACTURERS` liste `SIG`
comme Sigmatek. Ces numéros publiés restent tels quels.

### Choisir un préfixe

Un fabricant qui n'est pas encore listé reçoit un préfixe dans la même pull request qui
ajoute ses premiers articles :

1. Choisir un code ASCII court, sans ambiguïté, en majuscules, que `tidy.rs`, les
   catalogues fournis, `GEN` et `_` laissent libre. Un code doit identifier une marque.
2. Un code fabricant établi du portail de données EPLAN, s'il en existe un (`SIE`,
   `PXC`, `WAGO`), peut servir de référence utile pour l'interopérabilité. En principe,
   OpenECraft peut traduire entre les codes fabricant des fichiers `.edz` EPLAN et ses
   propres codes. Les contournements EPLAN tels que `A-B_N` restent inutilisés.
3. Ajouter le code et le nom du fabricant à `MANUFACTURERS`. Nommer une marque acquise
   ou une sous-marque `<Brand> by <Parent>`, y compris une chaîne à plusieurs niveaux
   (`Allen-Bradley by Rockwell Automation`, `SolaHD by Appleton by Emerson`). Ajouter
   les autres graphies du même fabricant à `ALIASES` lorsque les articles importés les
   portent, le nom de la marque seul aussi (`SolaHD`) : de `MANUFACTURERS`, seul le nom
   entier est reconnu.
4. Utiliser ce préfixe dans chaque nouveau numéro d'article du fabricant (`HAG.HTG911H`).

Le dossier du préfixe contient au plus 16 caractères ASCII. Préférer les lettres et les
chiffres. Garder un trait d'union ou un plus lorsque le code choisi en a un (`A-B`,
`P+F`).

### Acquisitions, fusions et sous-marques

Lorsqu'un fabricant en acquiert un autre, les préfixes des numéros d'article déjà publiés
restent. Renommer `MOE.…` en un nouveau préfixe Eaton laisserait derrière chaque projet
et chaque fichier EDZ, CSV et JSON qui nomme déjà l'ancien numéro.

Nommer une marque acquise ou une sous-marque `<Brand> by <Parent>`, y compris une chaîne
à plusieurs niveaux : `Allen-Bradley by Rockwell Automation`, `Moeller by Eaton`,
`Tripp-Lite by Eaton`, `SolaHD by Appleton by Emerson`, `Red Dot by ABB`,
`Thomas & Betts by ABB`, `Pass & Seymour by Legrand`.

Un code fabricant doit identifier une marque, de sorte qu'une sous-marque reste distincte
de son groupe parent. Eaton vend aussi des articles sous son propre nom (par exemple
`ETN.2050A11G25`). Les entrées actuelles de `tidy.rs` (`Allen-Bradley`,
`Eaton (Moeller)`, et la correspondance de `Moeller` et d'`Eaton` vers `MOE`) sont les
entrées héritées d'aujourd'hui ; les nouveaux codes suivent la convention ci-dessus.

- Les autres graphies du même fabricant vont dans `ALIASES`. Les articles Moeller déjà
  publiés portent `MOE`, de sorte que les graphies héritées `Moeller` et `Eaton`
  correspondent encore à `MOE`.
- Une marque encore vendue activement sous son propre nom reçoit un préfixe distinct.
  Les articles Merten du catalogue fourni sont `MER.…` ; les articles Schneider Electric
  de ce catalogue sont `SCH.…`. Il en va de même pour Red Dot by ABB, Thomas & Betts by
  ABB, Pass & Seymour by Legrand, Tripp-Lite by Eaton et SolaHD by Appleton by Emerson.
- Seuls les articles vraiment publiés uniquement sous le nom de la maison mère utilisent
  le préfixe de la maison mère.
- Les graphies historiques du nom acquis correspondent encore, par `ALIASES`, au code
  que les articles utilisent.

### Codes lisibles

OpenECraft garde des codes fabricant lisibles tels que `WAGO`, `SIE` et `PXC` dans le
numéro d'article. Une personne qui lit une nomenclature, un fichier CSV ou un dossier
d'articles voit le fabricant d'un coup d'œil, et une personne qui contribue peut vérifier
un préfixe sans chercher un identifiant. Des GUID opaques rendraient un renommage
ultérieur d'un code moins coûteux, et ils rendraient chaque fichier d'article plus
difficile à lire. Si un code change un jour, les anciens forks et les fichiers EDZ, CSV
et JSON gardent leur préfixe historique. Garder les fichiers lisibles et simples est le
bon équilibre pour l'instant.
