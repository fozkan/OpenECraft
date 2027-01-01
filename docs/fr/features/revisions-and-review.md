# Révisions, revue et gestion des modifications

Révisions avec pages verrouillées et modifications marquées, le circuit d'approbation, les points de contrôle avec comparaison et fusion, les commentaires et annotations redline, et les demandes de modification.

## Révisions

Une révision enregistre un instantané de toutes les pages et peut les valider
(verrouiller) ; les pages verrouillées sont en lecture seule. Les modifications depuis
la dernière révision diffusée (symboles, fils, textes, graphiques, cotes, images,
définitions de liaisons et de câbles, pièces en T, régions, pages et leurs propriétés ajoutés / modifiés /
supprimés) sont listées, marquées sur les pages par un triangle de révision et
rapportées dans la *vue d'ensemble des révisions* ; les éléments modifiés nomment les
propriétés modifiées avec l'ancienne et la nouvelle valeur
(`Device tag: -K1 › -K2; Position`).

La commande `revision_changes` (ligne de commande, MCP, l'onglet Plugins) liste les
modifications depuis n'importe quelle révision ou n'importe quel point de contrôle, choisi par
son nom, et pas seulement depuis la dernière révision diffusée : les éléments modifiés de chaque
page et, pour une révision qui garde tout le projet (diffusée par cette version ou une version
ultérieure) et pour un point de contrôle, les appareils, borniers, connecteurs, câbles, articles
et paramètres modifiés, comparés à ce projet.

Le volet *Révisions* choisit comment les modifications sont marquées : *Style de révision*
choisit l'un des styles de révision du projet (*Style intégré* : le seul triangle de révision)
et *Marques depuis* la révision depuis laquelle les modifications sont marquées, dans la liste
des révisions (par défaut *Dernière révision diffusée*). Les pages à l'écran, la vue d'ensemble des
révisions et chaque export suivent ce choix ; la commande `set_revision_marking` règle les deux
en ligne de commande et dans MCP. Un export peut marquer les modifications autrement sans changer
le projet : les exports PDF, SVG, HTML, DXF et DWG prennent un *Style de révision* et des *Marques
depuis* qui leur sont propres (paramètres `style` et `since` ; par défaut *Comme dans le projet*).

Les *Repères de révision* du même volet règlent l'aspect du triangle avec l'indice de révision :
*Afficher* le masque partout (même là où le style de révision en place un), *Couleur propre* lui
donne sa propre couleur au lieu de celle des marques du style et *Taille* sa hauteur (3,8 mm sauf
modification, 1,5 à 20 mm) ; les pages, la vue d'ensemble et les exports suivent, et
`set_revision_marking` prend la même chose avec `marker`, `marker_color` et `marker_size`. Chaque
ligne de la liste des révisions a *Modifier la date, l'auteur et la description*, qui les corrige
aussi pour une révision libérée (son indice et les pages qu'elle conserve restent), et *Supprimer
la révision*, qui retire un brouillon comme une révision libérée après confirmation : les pages
qu'une révision libérée conservait sont perdues, la révision du projet revient à la dernière
libérée restante et les modifications sont marquées depuis celle-ci. Les commandes sont
`edit_revision` et `delete_revision`.

Une modification qui changerait des pages libérées (renommer un appareil ou un câble, un
identifiant de la structure, une cellule d'un tableau, un symbole sur une page, les codes
lettres) n'est pas simplement refusée : l'éditeur indique quelles pages sont libérées et
propose de démarrer la révision suivante. Oui garde l'état des pages libérées (une page
verrouillée sans révision reçoit d'abord son instantané), démarre la révision suivante comme
brouillon, déverrouille uniquement les pages nommées et effectue la modification, le tout en
une seule étape d'annulation ; libérez ensuite de nouveau la révision. Les pages qu'un
sous-projet détient sont verrouillées pour une autre raison et ne sont jamais déverrouillées
ainsi. En ligne de commande et dans MCP, chaque commande qui modifie le projet accepte le
paramètre `start_revision` pour ce oui ; sans lui, le refus nomme les pages et le paramètre.

Ce qu'une libération protège : la page avec tout ce qu'elle contient, les valeurs des propriétés de la
page et de ses symboles, et les données de ses appareils et câbles là où la page les montre (une
propriété placée, l'âme d'un fil). Ce qu'une page reprend seulement du reste du projet
continue de le suivre : le nombre de pages, les références croisées, le cartouche, le cadre et le
tampon, les bibliothèques et les normes, l'implantation de l'armoire et les rapports. Pour un état
inchangé, conservez le PDF exporté à la libération. Deux commandes mettent un nouveau projet à la
place de celui qui est ouvert, pages libérées comprises, et peuvent être annulées :
`generate_from_specification` et `generate_meter_cabinet`.

## Programmes et agents IA

Les diffusions et les validations de sécurité reviennent à une personne. Un script, un plugin ou un agent IA les prépare et
est refusé quand une étape en achèverait une, quelle que soit la commande :

- diffuser une révision, modifier ou supprimer une révision diffusée, les approbations et les approbateurs ;
- accepter un message d'une vérification de sécurité (fonctions de sécurité, court-circuit, valeurs assignées des jeux de
  barres et de l'ensemble) ;
- le vérificateur, le testeur, les réponses OK et Non conforme, les limites et la signature du rapport de vérification, et
  toute modification d'un rapport signé ;
- retirer une protection, et déverrouiller des pages diffusées sans commencer la révision suivante ;
- les valeurs mesurées dont répond un vérificateur ou un testeur, et qui a approuvé une page ou le projet dans le cartouche ;
- reprendre une branche qui en apporte.

Un programme peut commencer la révision suivante comme brouillon quand une révision est diffusée, saisir les valeurs mesurées et
proposer une modification des réglages de vérification ou l'acceptation d'un message avec `suggest_check_change`. Une personne
confirme ou rejette la proposition dans les *Réglages de vérification*.

*Réglages de vérification › Programmes et agents IA* fixe ce que les programmes peuvent modifier dans les réglages de
vérification : tout (par défaut), seulement des propositions pour les vérifications de sécurité, un niveau de performance requis plus bas ou une fonction de
sécurité supprimée et les jeux de règles, ou seulement des propositions. Quand un programme abaisse un tel niveau, les messages acceptés de cette fonction comptent de nouveau. Un programme ne peut pas modifier ce réglage. Chaque modification d'un programme est enregistrée avec la date, le
programme et la valeur précédente ; le volet *Révisions* liste celles faites depuis la dernière diffusion à côté du bouton qui diffuse
et montre toujours le réglage en vigueur. Il est enregistré dans le projet ; une version plus ancienne d'OpenECraft qui enregistre le
projet le remet à sa valeur par défaut.

Avant une diffusion, une personne voit quelles vérifications de sécurité sont désactivées ou abaissées à ce moment, avec le nombre
de leurs messages, quels qu'en soient l'auteur et la date : dans le volet *Révisions*, dans la question qui commence la révision
suivante et dans la question au terminal. Une vérification désactivée le reste après la diffusion, et est de nouveau nommée avant
la suivante.

Le réglage ne couvre pas les données avec lesquelles travaillent les vérifications de sécurité : l'alimentation, les canaux d'une
fonction de sécurité, les valeurs assignées déclarées d'une armoire. Un programme peut toujours les saisir ; chaque modification est
enregistrée et listée avec les autres. Les modifications des données d'article (le pouvoir de coupure, par exemple) ne sont pas enregistrées. Quand le projet donne plus tard d'autres verdicts ou limites que lors de la signature d'un
rapport de vérification, le rapport montre la signature comme *Périmé*.

Avant la fusion d'une branche, le volet *Branches du projet* liste les diffusions et les validations qu'elle apporte, avec les noms et les
dates. Il ne peut pas dire quel programme les a écrites. Par MCP, un agent n'écrase pas non plus un autre projet existant et ne répare un dossier de projet qu'avec des fichiers dans leur dernier état enregistré : une copie antérieure rétablirait ce qu'une personne a modifié depuis. Un agent IA qui dispose d'un shell peut lancer lui-même git ou `merge_project_file` ; le refus ne vaut que pour MCP. Un schéma de vérification dont un autre programme modifie le fichier est
repris et enregistré tant que le projet est ouvert ; celui modifié pendant qu'il était fermé est nommé dans le volet *Révisions*.
Une bibliothèque maître que le projet suit est enregistrée de la même façon.

Une modification dans l'éditeur compte comme celle d'une personne, sauf si un plugin ou un script enregistré l'a faite. La
question dans un terminal protège des erreurs et des agents ordinaires, pas de quelqu'un qui a son propre terminal. Le programme ne
peut pas non plus savoir qui commande la souris ou a modifié un fichier du projet en dehors de lui.

## Processus de diffusion

Lorsque des approbateurs sont définis (*Données de projet › Révisions… › Circuit
d'approbation* : noms d'utilisateur et nombre d'approbations nécessaires), une nouvelle
révision commence comme brouillon, est soumise à la revue, approuvée ou rejetée par
les approbateurs (avec enregistrement de l'utilisateur, de la date et d'une note) et
diffusée une fois approuvée. Les pages modifiées de quelque manière que ce soit après
la soumission bloquent la diffusion jusqu'à ce que la révision soit soumise de nouveau
(les approbations antérieures deviennent caduques).

## Points de contrôle et comparaison / fusion

Une révision diffusée garde le projet entier tel qu'il était à sa diffusion (pages, appareils,
articles, câbles, implantation d'armoire, paramètres). Un point de contrôle le garde aussi sans
rien diffuser : il figure avec les révisions, mais ne verrouille aucune page et ne prend aucun
indice de révision. *Données de projet › Comparer et points de contrôle…* crée et supprime les
points de contrôle et compare le projet à une révision, à un point de contrôle ou à un autre
fichier de projet : pages ajoutées / supprimées / modifiées (avec les éléments modifiés),
appareils, articles, potentiels, câbles, faisceaux, armoires, borniers, connecteurs, cartes
API et sections de paramètres. Les différences sélectionnées sont reprises. Un projet d'une
version antérieure est converti à l'ouverture : la référence qu'une diffusion a enregistrée
devient le projet de sa révision, une référence enregistrée à la main un point de contrôle. En
ligne de commande et dans MCP, la commande `checkpoint` crée un point de contrôle et, avec
`discard`, le supprime.

Les commandes `compare_projects` et `verify_incoming` (ligne de commande, MCP, l'onglet
Plugins ; le paramètre `revision` désigne une révision ou un point de contrôle, `baseline` est
son ancien nom) listent les modifications objet par objet, par l'identifiant de chaque objet :
ajoutés, supprimés, modifiés et déplacés, avec chaque propriété modifiée et son ancienne et
sa nouvelle valeur ; un appareil renommé est modifié, non supprimé et ajouté.
`verify_incoming` vérifie un projet entrant par rapport à une référence (une révision, un
point de contrôle ou un autre projet) sans modifier ni l'un ni l'autre : ses modifications, le
contrôle des données, les constats des contrôles que la référence n'a pas et les règles de
planification enfreintes.

Deux projets sans historique commun n'ont aucun identifiant en commun. Avec le paramètre `scheme`
à `standard`, les deux commandes associent pages, appareils, symboles, câbles et articles par les
identifiants qu'un autre système a donnés aux deux, puis par nom, repère, désignation et numéro.
Les objets impossibles à distinguer sont listés comme ambigus, et non comme ajoutés ou supprimés.
Les constats des contrôles restent reconnus par les identifiants : entre de tels projets,
`verify_incoming` les donne presque tous comme nouveaux.

Un projet peut garder ses propres schémas de comparaison, des éléments de bibliothèque qu'une
norme peut contenir aussi : `set_comparison_scheme` fixe pour chaque type d'objet les clés
d'association (des formats, essayés dans l'ordre) et les propriétés comparées, ou supprime un
schéma ; `list_comparison_schemes` liste ceux que `scheme` peut nommer.

Un *ensemble de schémas* nomme un schéma par type : un schéma de vérification, un schéma de comparaison, un schéma
d'importation, un schéma de repérage, un style de révision et un schéma de numérotation de l'indice de révision. L'utiliser
les règle tous en une seule étape d'annulation, par exemple pour une remise à un fournisseur ; un type qu'il ne nomme pas
garde son schéma, et s'il manque un schéma, rien ne change. Les ensembles se créent et s'utilisent sous *Données de base ›
Schémas* ou avec `set_workflow_bundle`, `use_workflow_bundle` et `list_workflow_bundles`. Un autre projet est alors comparé,
et une liste d'appareils importée, selon le schéma de l'ensemble, sauf si vous en choisissez un autre. Un ensemble repris
d'une bibliothèque d'entreprise apporte les schémas qu'il nomme.

Dans la fenêtre de comparaison, *Associer les objets par* choisit entre l'ID et un schéma de comparaison. Avec un
schéma, la fenêtre indique aussi combien d'objets de chaque type sont associés et liste ceux dont la clé n'est pas
unique. Rien ne peut alors être repris, car la reprise se fait par les ID. Le schéma vient du projet ouvert.
Une révision ou un point de contrôle est comparé par l'ID lorsqu'on le choisit. Si une comparaison s'arrête avant la fin,
la fenêtre indique que la liste n'est pas complète.

Pour un projet dans un dossier de projet, `list_deletions` (ligne de commande, MCP) nomme, d'après
l'historique du dossier, qui a supprimé les objets qu'une révision ou un point de contrôle possède
encore, et quand.
La fenêtre de comparaison affiche la même chose à côté de chaque objet supprimé, dès que les modifications sont enregistrées.
Si une partie de l'historique est endommagée, la fenêtre indique que les noms sont incertains.

Pour une comparaison avec un fichier de projet, la fenêtre propose *Vérifier le projet du fichier* : elle vérifie ce projet comme
`verify_incoming`, avec le projet ouvert comme référence et sans modifier l'un ni l'autre.
Si les deux projets n'ont aucun ID en commun, les messages de contrôle ne sont pas comparés : tous ceux du fichier sont listés.

## Revue : commentaires et annotations redline

Des commentaires à une position de page avec état (ouvert, en
cours, résolu, rejeté), auteur, date et réponses ; des annotations redline (à
modifier) et greenline (modifié tel que construit) sous forme de ligne, rectangle,
nuage de révision ou texte. Ils sont dessinés sur un calque propre (affiché à l'écran,
absent des exports), listés dans l'onglet *Révision* du navigateur et peuvent être
ajoutés aux pages validées et aux pages qu'un autre utilisateur a verrouillées. Sur le
serveur de projets, ils sont fusionnés enregistrement par enregistrement, sans verrous.
Les **commentaires PDF** qu'un relecteur a faits dans un export PDF (Acrobat ou une
autre visionneuse : notes, zones de texte, surlignages, formes, réponses) sont importés
dans le calque de revue (*Révision › Importer des commentaires PDF…*, commande
`import_pdf_comments`) ; les rectangles et les lignes deviennent aussi des annotations
redline, les commentaires déjà importés sont ignorés. Un commentaire va sur la page où il a été fait, même
si seules certaines pages ont été exportées, ou si des pages ont été déplacées depuis.

Le nom des commentaires, réponses, annotations, approbations et nouvelles révisions, qui
est aussi le nom comparé aux approbateurs, est un nom que le serveur de projets connaît
(l'utilisateur du projet partagé ouvert, même si la connexion a expiré,
l'appelant qu'un serveur derrière Cloudflare Access nomme, l'utilisateur connecté, un
nom d'utilisateur saisi pour le serveur) ; sans lui, le nom de *Paramètres › Général*
(aussi le créateur d'un nouveau projet), sinon le nom du compte de cet ordinateur ou le
créateur du projet. Un nom défini là change le nom avec lequel les approbations sont
vérifiées.

## Demandes de modification

Des demandes venant de l'intérieur ou de l'extérieur du projet (numéro, titre,
description, demandeur, origine, priorité, état, pages et appareils concernés,
révision de mise en oeuvre) avec des commentaires liés (*Données de projet › Demandes
de modification…*). Échange avec d'autres systèmes en CSV
(`Number;Title;Description;Requester;Origin;Date;Priority;
Status;Pages;Devices;Revision`) ou JSON ; l'import met à jour les demandes dont le
numéro est connu.

## Branches du projet

*Branches du projet* (à côté de *Comparer et points de contrôle*) garde les modifications à part d'un dossier de projet jusqu'à leur revue :
*Nouvelle branche* crée une branche du projet tel qu'il est, *Afficher* la modifie pendant que le projet attend sans
changement, *Revoir les modifications* affiche la branche et liste dans la comparaison ce qu'elle a modifié depuis
son début, et, de retour au projet, *Fusionner* reprend ses modifications dans le projet en une seule étape d'annulation, selon les mêmes règles que le
pilote de fusion de git. Là où la branche et le projet ont modifié la même valeur, la fusion s'arrête et liste les
fichiers : choisissez pour chacun *Garder ceux du projet* ou *Prendre ceux de la branche*, puis fusionnez de nouveau.
Une branche garde son début après une fusion : la fusionner une seconde fois ramène ce que le projet a modifié ou
supprimé depuis, c'est pourquoi une question est posée d'abord ; pour continuer, créez une nouvelle branche. Le titre et
la barre d'état nomment la branche affichée.
Les branches sont gardées dans `branches/` du dossier, pas dans git ; la ligne de commande et MCP ont les mêmes
fonctions (`branch_create` et les autres), et un agent IA peut être gardé sur sa propre branche
(`OPENECRAFT_MCP_BRANCH`).

*Reprendre les modifications du projet*, sur la branche affichée, y apporte en une seule étape d'annulation de la branche ce que le
projet a modifié depuis. Là où les deux ont modifié la même valeur, les fichiers sont listés comme pour la fusion ; choisissez un
côté pour chacun, puis *Reprendre avec ces côtés*. La branche repart alors du projet tel qu'il est : *Revoir les modifications* ne
montre que ses propres modifications, et ce qui est décidé n'est demandé de nouveau ni par la reprise suivante ni par la fusion.
Le projet est repris tel que son dossier le contient, sans ce qu'un autre programme n'y a pas encore enregistré. Une branche déjà
fusionnée ne reprend pas les modifications du projet, car une annulation de la fusion perdrait alors son travail : créez une
nouvelle branche, ou annulez d'abord la fusion. L'annulation ne suffit pas si le projet a lui-même modifié une valeur que la
branche a modifiée aussi : créez alors une nouvelle branche.

**Une branche d'une section de travail** confie une partie du projet à une personne : choisissez la section à côté du nom de la
nouvelle branche (*Projet entier* ne limite rien). La branche ne peut modifier que cette section, et le projet laisse la section
telle quelle jusqu'à la fusion de la branche ; les deux refusent toute autre modification en indiquant la raison.

- **Les objets sont fixés** à la création de la branche : les pages, appareils et câbles que la section contient alors, sans les
  pages de rapport. Modifier ou supprimer la section dans le projet ne change rien pour la branche. Les nouvelles pages, les
  nouveaux appareils et câbles doivent être sélectionnés par le filtre tel qu'il était, ou se trouver sur une page de la branche.
- **À la limite :** sur une page de la section, tout ce qui est dessiné peut être déplacé et connecté, aussi le contact d'un
  appareil extérieur, mais un tel appareil n'y est ni ajouté, ni supprimé, ni renommé. Renommer un appareil de la section
  atteint ses symboles sur les pages extérieures.
- **Ce qui ne peut pas être modifié est affiché** avant qu'une modification ne soit refusée : une page hors de la section sur la
  branche, ou une page de la section retenue dans le projet, porte 🔒 sur son onglet et dans la liste des pages et est en lecture
  seule ; la page et ses *Propriétés* nomment la section, dans le projet aussi la branche qui la retient. Sur une telle page, les
  textes d'un appareil qui peut encore changer restent modifiables dans *Propriétés* ; sur une page sans marque, *Propriétés*
  nomme l'appareil retenu.
- **Les listes à côté des pages** marquent de même par 🔒 avec la raison : un appareil, un câble ou une ligne de *Modifier dans un
  tableau* dont quelque chose est retenu, avec les commandes et les cellules qui seraient refusées désactivées, et sur une branche
  ou avec des droits sur une section, les articles du projet et l'implantation de l'armoire en entier. *Remplir* et *Remplacer* dans
  le tableau et un remplacement de symboles dans tout le projet laissent de côté ce qui est retenu et disent avant combien et
  pourquoi ; de même un fichier CSV ou Excel lu dans un tableau, *Copier dans le projet et modifier les N placements* et une mise à
  jour de boîtes de macro.
- **Borniers, Connecteurs, API et Non placés** désactivent, avec la raison, ce qui serait refusé : les pontages et les réglages d'un
  bornier, une borne ou une broche qui ne peut pas être déplacée, une carte, son octet de départ et ses points. Les potentiels, le
  matériel automate et les symboles du projet sont en lecture seule en entier sur une branche et avec des droits sur une section.
- **Les modifications du projet depuis** atteignent la branche avec *Reprendre les modifications du projet* : ce qui est hors de la
  section est repris tel quel, ce qui est dedans est fusionné. La branche garde ses objets et ceux qu'elle a créés. Ce que le projet
  a ajouté entre-temps à la section reste en lecture seule sur la branche, car le projet ne le retient pas, et les nouveaux objets
  suivent le filtre tel que le projet l'a maintenant.
- **Repères et numéros :** les repères automatiques continuent à partir du projet tel qu'il était à la création de la branche. Si
  le projet a donné entre-temps le même repère à un appareil à lui, la fusion et *Reprendre les modifications du projet* le nomment : renommez l'un des deux.
- **Les données du projet entier** (articles, formulaires, réglages, implantation d'armoire, commentaires) sont refusées sur la
  branche : ajoutez un nouvel article au projet, puis reprenez les modifications du projet. Les pages de rapport suivent de nouveau après la
  fusion.
- **Deux branches** ne peuvent pas retenir des sections qui ont un objet en commun. Une branche du projet entier peut modifier
  une section retenue, mais une telle modification n'est fusionnée qu'une fois la section rendue.
- *Libérer la section* rend la section sans fusion. La branche reste et peut encore être fusionnée, avec des conflits là où les
  deux côtés ont modifié une valeur, tant qu'aucune autre branche ne retient la section. Supprimer la branche la libère aussi.
- La fusion et la restitution de la section sont une seule étape d'annulation.

## Git

*Git* (à côté de *Branches du projet*, bureau uniquement) montre l'état du dépôt git où se trouve un dossier de projet ou
un projet divisé : sa branche, de combien de commits elle est en avance et en retard sur sa branche amont (au dernier
fetch), une fusion ou un rebase en cours, et les modifications depuis le dernier commit par page et par objet au lieu de
fichiers. Un clic sur un objet y mène, un clic sur ses propriétés modifiées montre les anciennes et les nouvelles valeurs
dans la comparaison, et *Comparer avec le dernier commit* les y montre toutes. Le volet relit l'état après chaque
écriture du dossier, quand l'éditeur reçoit le focus et avec *Actualiser*. La lecture ne modifie rien.

*Images des pages* dans le volet compare deux commits ou branches : choisissez ou saisissez les deux révisions sous *Avant*
et *Après* et cliquez sur *Comparer*. La liste nomme les pages dont l'aspect diffère, aussi par la modification d'un
appareil ou d'un cartouche, ainsi que les nouvelles et les supprimées. Un clic sur l'une d'elles la montre avant et après,
côte à côte : la molette zoome et le glissement déplace les deux images ensemble. Les deux états sont comparés tels qu'ils
ont été validés, sans les modifications qui ne sont dans aucun commit. *Annuler* met fin à une longue comparaison.

*Historique* dans le volet liste les modifications d'une page ou d'un appareil, la plus récente d'abord, avec leur date et leur
auteur, sous le commit qui les a apportées : celles de l'appareil sélectionné dans l'éditeur, sinon de la page qui y est
affichée. *Prendre la sélection* passe à ce qui est sélectionné maintenant, et *Choisir* propose chaque page et chaque appareil,
y compris ceux supprimés depuis. Les modifications d'un appareil sont celles de ses données, de son nom et de toutes ses
fonctions, quels que soient leur page et leur repère d'alors. Un clic sur un commit ouvre *Images des pages* sur lui et le commit
précédent. Une modification non validée figure sous *Dans aucun commit pour le moment*. La liste vient du dossier `history/` du
projet : ce qui a été dessiné avant qu'il existe, ou supprimé par un nettoyage, n'y est pas, et une modification d'une table du
projet (câbles, borniers, cartes API, implantation d'armoire) n'est pas listée sous un appareil. Dans un clone sans tous les
commits, le volet dit où il ne peut pas déterminer le commit ; rien n'est récupéré. Sans dépôt git, les modifications sont
listées sans commits.

*Configurer le dépôt* dans le volet (ou *Configurer git* à côté de *Git*, qui l'affiche) crée un dépôt dans le dossier du
projet là où il n'y en a pas et y enregistre ce dont OpenECraft a besoin : le pilote de fusion, les chemins longs sous
Windows, un hook qui vérifie chaque fusion (`post-merge`) et un autre qui écrit les dernières modifications de l'éditeur
dans les fichiers avant un commit (`pre-commit`). Un hook déjà présent est conservé, et le volet montre la ligne à lui
ajouter. Avec la case du workflow GitHub, il écrit aussi `.github/workflows/openecraft.yml`, qui vérifie le projet à
chaque pull request. Aucun commit n'est fait, et le relancer ne change rien.

*Faire un commit* dans le volet (ou *Commit dans git* à côté de *Git*) fait un commit des modifications du projet avec un
message proposé à partir d'elles, que vous pouvez changer. Les fichiers qui ne sont pas du projet ont une case dans la liste
et n'entrent dans le commit que s'ils sont cochés ; `.gitattributes`, `.gitignore` et le workflow le sont dès le début. Ce
qui a été indexé avec git et n'est pas coché reste indexé. Les dernières modifications de l'éditeur sont d'abord écrites dans
les fichiers, et les fichiers sont vérifiés comme avec `check_files` : un fichier endommagé empêche le commit. Quand un hook
le refuse, son message est affiché et rien n'est perdu. Vous pouvez continuer à travailler pendant ce temps ; ce que vous
modifiez alors reste pour le commit suivant. *Annuler* arrête un hook qui ne finit pas. Quand git ne connaît encore ni nom ni
adresse e-mail, le volet les demande et les conserve dans les réglages de ce dépôt. Pendant une fusion ou un rebase, et sans
branche, le volet ne fait aucun commit et dit pourquoi. Rien n'est envoyé.

*Fetch*, *Pull* et *Push* dans le volet (ou *Pull et push* à côté de *Git*) échangent les commits de la branche avec son dépôt
distant. *Fetch* ne modifie aucun fichier : le volet indique ensuite le retard de la branche. *Pull* fusionne les commits de la
branche amont et ne fait jamais de rebase ; faites d'abord le commit de vos modifications, car un pull avec des modifications
sans commit est refusé. Quand les deux côtés ont des commits, le volet les vérifie d'abord comme `merge_check` et montre ce que
les deux ont modifié : continuez avec *Fusionner quand même* ou laissez tout en l'état avec *Annuler*. Quand deux copies de
travail utilisent un même numéro de client, *Donner un nouveau numéro à cette copie de travail* y remédie ; faites-en le commit,
puis refaites le pull. Continuez à travailler pendant un pull : vos modifications sont refaites sur les fichiers reçus. *Push*
ne remplace jamais les commits des autres : quand le dépôt distant en a qui vous manquent, le volet propose le pull. Le premier
push d'une branche définit sa branche amont, et avec plusieurs dépôts distants vous en choisissez un. git se connecte comme
ailleurs sur cet ordinateur (assistant d'identification, agent SSH) ; rien ne demande dans un terminal, et *Annuler* arrête un
serveur qui ne répond pas.
Quand un dépôt n'a pas encore de dépôt distant, créez-en un vide sur GitHub ou un autre serveur, saisissez son adresse dans le
volet et cliquez sur *Ajouter le dépôt distant*. *Modifier l’adresse* la corrige tant que rien n'a été envoyé ni récupéré ;
ensuite, utilisez `git remote set-url`.

Une fusion avec des conflits reste en cours : le volet liste les fichiers, qui gardent pour l'instant le côté de votre branche,
et vos modifications sont gardées sans être écrites dans les fichiers. Pour chaque valeur que les deux
côtés ont modifiée, il montre l'objet, la propriété, la valeur d'avant et celles des deux branches : choisissez un côté pour chacune,
puis *Terminer la fusion* écrit les fichiers, vérifie le projet et fait le commit. Ce qu'un seul côté a modifié est fusionné sans
question. Pour une page ou un objet qu'un côté a supprimé et que l'autre a modifié, vous choisissez s'il reste : ses valeurs de propriétés, les données
de son appareil et sa structure reviennent avec lui. Quand les deux côtés
ont donné un repère ou un numéro à des objets différents, le volet montre d'abord ce que chacun devient ou pourquoi il reste. Un
fichier qui n'est pas du projet est laissé à git (`git add`) et doit être résolu d'abord ; les côtés choisis restent. Un hook qui refuse le commit ne change rien,
et vos choix restent. *Annuler la fusion* remet les fichiers et la branche comme avant, même après des choix ; ou terminez la
fusion avec git, et vos modifications vont dans le prochain commit. Un projet que vous ouvrez pendant une fusion retient aussi vos
modifications, mais celui dont les fichiers portent les marques de conflit de git ne s'ouvre pas : annulez cette fusion avec
`git merge --abort`. Une fusion lancée hors du volet pendant que le projet est ouvert ne retient rien. Un rebase ou un cherry-pick
est laissé à git. Le pull d'un projet divisé se fait de même ; quand un autre programme a ouvert
le dossier de projet, faites le pull là-bas. Un pull qui modifie des fichiers d'un autre projet ouvert dans l'éditeur est
refusé : fermez d'abord ce projet.

*Branches du dépôt* dans le volet (ou *Branches git* à côté de *Git*) liste les branches git. *Créer la branche* en crée une à
partir du commit extrait et emporte vos modifications. *Y passer* montre le projet tel que l'autre branche l'a, avec les étapes
d'annulation de cette branche. Faites d'abord le commit de vos modifications : avec des modifications sans commit, le changement
est refusé et propose *D'abord faire le commit*. Une branche que seul le dépôt distant a est créée sur cet ordinateur ; une
branche extraite dans un autre répertoire de travail y reste. Ce que vous modifiez pendant que git travaille est refait sur la
nouvelle branche. Le changement est aussi refusé quand l'autre branche n'a pas le projet au même emplacement, quand il modifie
des fichiers d'un autre projet ouvert dans l'éditeur, ou tant qu'un autre
programme travaille sur le projet. *Supprimer* n'enlève qu'une branche dont les commits sont fusionnés et laisse celle du dépôt
distant.

*Répertoires de travail pour les agents* dans le volet donne à un agent IA une branche dans un dossier à lui, pendant que votre
projet reste ouvert tel quel. *Créer un répertoire de travail* crée la branche à partir du commit extrait dans un nouveau dossier à
côté du dépôt ; les modifications sans commit restent chez vous. *Copier le dossier* copie le dossier du projet qui s'y trouve :
donnez-le au serveur MCP de l'agent comme `OPENECRAFT_MCP_ROOT` ([ligne de commande](../command-line.md)). Chaque répertoire de
travail crée ses objets sous un numéro de client à lui, si bien que rien n'est numéroté deux fois quand la branche est fusionnée.
*Retirer* efface le dossier et garde la branche, et est refusé tant que le dossier a des modifications sans commit, des
modifications non écrites dans ses fichiers, des fichiers que git ignore, ou un programme qui a ouvert le projet.
Un projet divisé n'a pas de verrou : on ne peut pas savoir si un autre programme en a ouvert un dans ce dossier ; fermez-le
d'abord là-bas.

*Cloner un dépôt git…* sous *Fichier › Ouvrir le projet* (bureau uniquement) apporte le projet d'un dépôt sur cet ordinateur : indiquez
son adresse, le dossier où il va et, si vous le souhaitez, un autre nom pour le nouveau dossier. L'adresse commence par `https://`
ou `ssh://`, ou est de la forme `user@server:path` ; une adresse avec un mot de passe est refusée, car git se connecte comme
ailleurs. Rien n'est jamais écrit dans un dossier déjà présent, et un clonage qui échoue ou que vous arrêtez avec *Annuler* ne
laisse rien. Le projet du clone est ouvert, même dans un sous-dossier ; s'il y en a plusieurs, vous choisissez, et sans projet le
dossier reste tel quel. Rien de ce que le dépôt apporte n'est exécuté, et les sous-modules ne sont pas récupérés. Le volet Git
propose ensuite *Configurer le dépôt*, car le pilote de fusion et les hooks sont propres à chaque ordinateur.

*Pull request chez GitHub* dans le volet (ou *Pull request* à côté de *Git*) montre la pull request ouverte de la branche avec ses
vérifications et la liste des pages modifiées, que le workflow GitHub du projet écrit, avec des liens vers GitHub. S'il n'y en a pas,
vous indiquez un titre, un texte et la branche dans laquelle fusionner, et *Créer la pull request* la crée. Une branche qui n'est pas
encore chez GitHub, ou à laquelle il y manque des commits, demande d'abord *Faire un push de la branche* : rien n'est envoyé tout
seul. Des commits que seul GitHub possède demandent d'abord un pull. Sur la branche par défaut, le volet demande une branche à part, et depuis un fork la pull request va au dépôt d'origine du
fork. Cela passe par `gh`, le programme en ligne de commande de GitHub, avec sa propre connexion (`gh auth login`). Sans lui, le
volet fait le push de la branche et ouvre la page de GitHub pour la pull request. Avec un autre serveur que github.com, tout
fonctionne sauf la pull request.

Le volet utilise le git installé sur l'ordinateur et le dit quand il n'y en a pas. Les réglages et les hooks d'un dépôt
peuvent nommer des programmes, et un dossier venu de quelqu'un d'autre peut les apporter. Le volet n'en lance aucun avant
que vous ne l'autorisiez : il les liste avant la configuration et avant un commit, et au lieu de l'état là où git en aurait besoin pour lire
les modifications (un filtre). Un dépôt distant dans un dossier, même partagé, est listé aussi : git exécute ses hooks sur
votre ordinateur. *Autoriser ces programmes* est retenu sur cet ordinateur pour ce dépôt, et la question est
posée de nouveau quand ils changent. Quand les hooks sont parmi les fichiers du dépôt et qu'un pull en apporte d'autres, le
volet demande avant que l'un d'eux ne s'exécute, et ne récupère rien tant que vous ne les autorisez pas. Le même état pour les scripts et les agents
IA : `git_status` ([ligne de commande](../command-line.md)).
