# Politique de confidentialité

Ce que les programmes d'OpenECraft, ses serveurs publics et son site web font de vos projets, de votre compte et de vos données personnelles.

Dernière modification : 31 décembre 2026. Cette politique couvre l'éditeur (bureau et web), le gestionnaire
d'articles, la ligne de commande et le serveur MCP, le serveur d'articles et le serveur de projets, les services
publics du projet et le site [openecraft.org](https://openecraft.org).

En bref :

- OpenECraft n'a ni pistage, ni outils d'analyse, ni publicité, ni rapports de plantage automatiques.
- Vos projets restent là où vous les enregistrez. Ils ne quittent votre ordinateur que par une fonction que vous
  utilisez : un serveur de projets, un dossier partagé, un dépôt git, un service d'IA, un plugin ou un export que
  vous transmettez.
- Vous pouvez dessiner, vérifier et exporter sans compte et sans connexion au réseau.

## Qui est responsable

OpenECraft est un projet open source maintenu par Nils Schlemminger. L'adresse postale et l'adresse e-mail figurent
dans les [mentions légales](https://openecraft.org/#legal) du site ; veuillez y envoyer vos questions et vos
demandes concernant vos données. Le mainteneur est responsable des services publics cités ci-dessous.

Un serveur d'articles ou de projets exploité par votre entreprise ou par un tiers relève de la responsabilité de son
exploitant. Le mainteneur d'OpenECraft n'y a pas accès et n'en reçoit rien. La notice de l'exploitant se trouve
derrière *Confidentialité* sur la page web du serveur.

## Ce qui reste sur votre ordinateur

| Données | Où | Combien de temps |
| --- | --- | --- |
| Projets, exports et bases d'articles que vous enregistrez | Les fichiers et dossiers que vous choisissez | Jusqu'à ce que vous les supprimiez |
| Copie de récupération du projet ouvert, base d'articles locale, projets récents, paramètres, modèles | Votre dossier utilisateur ; sous Windows `%APPDATA%\OpenECraft` et `%LOCALAPPDATA%\OpenECraft` | Jusqu'à leur remplacement ou leur suppression |
| Historique dans un dossier de projet : qui a modifié quoi et quand, avec votre nom de session ou le nom que vous avez défini | Le dossier du projet ; il suit le dossier quand vous le transmettez | Jusqu'à ce que vous le supprimiez |
| Discussions avec l'assistant IA, 30 au plus par projet | Votre dossier utilisateur, non chiffrées par OpenECraft | Jusqu'à ce que vous supprimiez la discussion ou que de plus récentes la remplacent |
| Certificats et ordinateurs auxquels vous faites confiance | Votre dossier utilisateur | Jusqu'à leur suppression |
| Jetons de connexion, jetons d'accès et clés de services d'IA que vous demandez à OpenECraft de mémoriser | Le Gestionnaire d'identification Windows ou le trousseau macOS | Jusqu'à ce que vous vous déconnectiez, les supprimiez ou que le serveur les refuse |

Les mots de passe ne sont pas enregistrés. Sous Linux et dans le navigateur, jetons et clés ne durent que jusqu'à la
fermeture du programme ou de la page. La ligne de commande n'écrit un journal que si vous en indiquez un
(`OPENECRAFT_LOG`).

La désinstallation d'OpenECraft supprime les programmes, pas vos projets ni les données de votre dossier
utilisateur : supprimez les dossiers ci-dessus et les connexions enregistrées pour tout effacer.

## Ce qui est envoyé, à qui et quand

Chaque service contacté reçoit l'adresse IP de votre connexion. En outre :

| Destinataire | Quand | Quoi |
| --- | --- | --- |
| GitHub (recherche de mises à jour) | Au démarrage de l'éditeur de bureau, sauf si vous la désactivez, et quand vous la demandez | La demande de la dernière version et le téléchargement d'une mise à jour |
| Serveur d'articles public d'OpenECraft (prédéfini) | Quand vous ouvrez le portail de données, démarrez le gestionnaire d'articles ou cherchez des articles avec la ligne de commande ou un agent IA | Vos recherches et les articles que vous ouvrez |
| Serveur d'articles ou de projets que vous indiquez | Quand vous vous y connectez ou travaillez avec lui | Votre connexion, vos recherches, les articles, projets et modifications que vous enregistrez |
| EPLAN Data Portal, Autodesk Vault | Quand vous les connectez | Votre connexion ou votre jeton d'accès, vos recherches, les fichiers échangés |
| Fournisseur d'identité de votre entreprise (p. ex. Cloudflare Access, Microsoft Entra ID) | Quand un serveur demande cette connexion | Ce que vous saisissez sur sa page de connexion dans votre navigateur |
| Service d'IA que vous connectez | Quand vous envoyez une demande à l'assistant | Voir [Assistant IA et agents IA](#assistant-ia-et-agents-ia) |
| Serveur git d'un dépôt | Quand vous récupérez, poussez ou ouvrez une pull request | Le projet validé, avec le nom et l'adresse e-mail de vos réglages git |
| GitHub (rapport de bogue) | Quand vous ouvrez le rapport dans le navigateur et l'y envoyez | Le rapport tel que vous le voyez ; un ticket est public |

Ces services ont leurs propres politiques de confidentialité. Certains traitent des données hors de l'Union européenne.

## Serveurs de projets et serveurs d'articles

Un serveur conserve ce que ses utilisateurs y enregistrent, pour qu'une équipe puisse travailler ensemble :

- **Comptes :** nom d'utilisateur, rôle, groupes, le profil saisi par un administrateur ou l'utilisateur (nom complet, code, téléphone,
  e-mail) et, pour les comptes locaux, le mot de passe sous forme
  d'empreinte Argon2. Avec un annuaire d'entreprise ou Cloudflare Access, le nom (qui peut être une adresse e-mail)
  et les groupes en proviennent. Une connexion prend fin après 30 jours.
- **Projets et articles :** leur contenu et leurs fichiers, avec qui les a créés et modifiés et quand. Un serveur de
  projets garde les 50 derniers enregistrements d'un projet (qui, quand, quoi) ; un serveur d'articles garde les
  20 dernières versions d'un article, sauf autre limite fixée par l'exploitant, les favoris d'un utilisateur et qui
  a proposé un article.
- **Sessions d'un serveur de projets :** utilisateur, projet, début, dernière activité, fin et nombre
  d'enregistrements. Les 5000 dernières sessions terminées sont conservées.
- **Échecs de connexion :** le nom d'utilisateur et l'adresse IP, en mémoire vive, oubliés une heure après la
  dernière tentative.

Les autres utilisateurs autorisés à voir un projet voient qui l'a créé, qui l'a modifié en dernier, qui y travaille
et quelles pages sont verrouillées par chacun. Les administrateurs voient les comptes et l'historique des sessions.
Les rôles et autorisations de l'exploitant définissent qui peut voir et modifier quoi
([contrôle d'accès](access-control.md)).

Supprimer un projet ou un compte sur le serveur l'y efface. Les copies dans les sauvegardes, dans l'historique des
sessions et sur les ordinateurs d'autres utilisateurs ne sont pas effacées ; adressez-vous à l'exploitant.

## Services publics du projet

Le mainteneur exploite le site web, l'[éditeur web](https://editor.openecraft.org), le
[serveur d'articles](https://parts-server.openecraft.org) et le
[serveur de projets](https://project-server.openecraft.org) sur un serveur loué chez un hébergeur.

- **Journaux d'accès :** adresse IP, heure, adresse demandée (avec les mots d'une recherche d'articles), résultat,
  page d'origine et navigateur. Ils servent au fonctionnement et à la sécurité des services et sont supprimés après
  environ deux semaines. Les programmes serveurs journalisent aussi les erreurs et les modifications, avec le nom de
  l'utilisateur et de l'article ou du projet ; ces journaux sont supprimés selon leur taille, les plus anciens d'abord.
- **Comptes :** lire les articles n'en demande pas, travailler sur le serveur de projets public si ; il est fait pour
  les essais, pas pour des projets confidentiels.
- **Sauvegardes :** faites avant une mise à jour des services ; les cinq dernières sont conservées. Les données que
  vous supprimez y restent jusqu'à ce que de plus récentes les remplacent.

Les bases légales sont l'utilisation que vous demandez (article 6, paragraphe 1, point b, du RGPD) et l'intérêt
légitime à exploiter les services en sécurité (article 6, paragraphe 1, point f, du RGPD). Les données ne sont ni
vendues ni utilisées pour la publicité.

## Assistant IA et agents IA

L'assistant ne fait rien tant que vous n'avez pas connecté un service : Anthropic, OpenAI, Google Gemini, Mistral,
OpenRouter, un autre service de votre choix, un modèle sur votre propre ordinateur (Ollama, LM Studio) ou le
programme d'un abonnement (Claude Code, Codex, Gemini CLI).

- Une demande envoie votre message, la discussion en cours, ce que vous joignez (page, sélection, messages de
  contrôle) et ce que l'assistant lit du projet pour répondre. Avec un modèle sur votre ordinateur, cela y reste.
- Les données vont directement de votre ordinateur au service, sous votre compte et ses conditions. Le mainteneur
  d'OpenECraft ne les reçoit pas.
- La lecture s'exécute aussitôt ; une modification du projet attend votre autorisation, sauf si vous l'avez déjà donnée.
- Un agent IA qui utilise le serveur MCP ou le point d'accès MCP de l'éditeur transmet ce qu'il lit à son propre
  fournisseur. Le point d'accès n'accepte que les programmes de votre ordinateur qui possèdent son jeton.

Ne connectez pas de service d'IA à des projets que vous n'avez pas le droit de lui transmettre.

## Dossiers partagés, git et plugins

- **Dossier de projet sur un partage réseau :** les programmes des utilisateurs se connectent directement entre eux,
  de façon chiffrée. Ils échangent les noms des utilisateurs et de leurs ordinateurs et les modifications du projet ;
  l'hôte approuve qui rejoint.
- **Git et dossiers cloud :** qui peut lire le dépôt ou le dossier peut lire le projet et son historique.
- **Plugins :** un plugin externe est un programme de son éditeur et s'exécute avec vos droits. Il peut lire vos
  fichiers et utiliser le réseau ; son éditeur est responsable de ce qu'il en fait.

## Éditeur web et site web

L'éditeur web, le gestionnaire d'articles web et le site web ne déposent aucun cookie. Les programmes gardent
paramètres, projets et discussions dans le stockage de votre navigateur ; le site web y garde le câblage calculé.
Effacer les données de site du navigateur les supprime. Les démos du site s'exécutent dans votre navigateur et
n'envoient aucun projet.

## Sécurité

- Les programmes refusent les connexions non chiffrées vers d'autres ordinateurs, sauf si vous désactivez cette
  protection, et montrent le code d'un certificat inconnu avant de lui faire confiance.
- Une mise à jour est vérifiée avec les sommes de contrôle de sa version.
- OpenECraft ne chiffre ni les fichiers de projet, ni les discussions, ni les données d'un serveur. Pour des projets
  confidentiels, utilisez le chiffrement de votre système et les droits d'accès de vos dossiers.

Veuillez signaler une vulnérabilité comme l'indique la [politique de sécurité](https://github.com/nilres/OpenECraft/blob/master/SECURITY.md).

## Vos choix

- **Mises à jour :** *Paramètres › Mises à jour › Ne pas rechercher de mises à jour*, ou la variable d'environnement `OPENECRAFT_NO_UPDATE_CHECK`.
- **Serveurs :** indiquez un autre serveur d'articles à la place de celui prédéfini ; sans connexion à un serveur de
  projets, aucun projet n'y est envoyé.
- **Connexions :** *Rester connecté* (serveur de projets) et *Mémoriser le jeton sur cet ordinateur* (EPLAN Data
  Portal) sont désactivés tant que vous ne les choisissez pas. *Mémoriser la connexion* (serveur d'articles) est
  activé ; décochez-le pour ne vous connecter que pour la session. *Se déconnecter* et *Supprimer le jeton enregistré*
  effacent ce qui a été enregistré.
- **Assistant IA :** retirez un service ou sa clé dans *Paramètres › Assistant IA*, supprimez des discussions dans
  *Discussions*.

## Vos droits

Là où le RGPD s'applique, vous pouvez demander à l'exploitant d'un service l'accès à vos données, leur rectification,
leur effacement, leur limitation ou leur portabilité, et vous opposer à leur traitement. Vous pouvez retirer un
consentement à tout moment et introduire une réclamation auprès d'une autorité de protection des données. Pour les
services publics du projet, écrivez à l'adresse des [mentions légales](https://openecraft.org/#legal).

## Modifications de cette politique

Ce document évolue avec les programmes. Son adresse reste la même et ses versions antérieures se trouvent dans
l'[historique du fichier](https://github.com/nilres/OpenECraft/commits/master/docs/fr/privacy.md).
