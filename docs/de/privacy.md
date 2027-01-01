# Datenschutzerklärung

Was die Programme von OpenECraft, die öffentlichen Server und die Website mit Ihren Projekten, Ihrem Konto und Ihren personenbezogenen Daten machen.

Letzte Änderung: 31. Dezember 2026. Diese Erklärung gilt für den Editor (Desktop und Web), die Artikelverwaltung,
die Kommandozeile und den MCP-Server, den Artikelserver und den Projektserver, die öffentlichen Dienste des
Projekts und die Website [openecraft.org](https://openecraft.org).

Kurz gesagt:

- OpenECraft hat kein Tracking, keine Analysedienste, keine Werbung und keine automatischen Absturzberichte.
- Ihre Projekte bleiben dort, wo Sie sie speichern. Sie verlassen Ihren Computer nur über eine Funktion, die Sie
  benutzen: einen Projektserver, einen freigegebenen Ordner, ein Git-Repository, einen KI-Dienst, ein Plugin oder
  einen Export, den Sie weitergeben.
- Sie können ohne Konto und ohne Netzwerkverbindung zeichnen, prüfen und exportieren.

## Wer verantwortlich ist

OpenECraft ist ein Open-Source-Projekt, das Nils Schlemminger betreut. Anschrift und E-Mail-Adresse stehen im
[Impressum](https://openecraft.org/#legal) der Website; bitte richten Sie Fragen und Anträge zu Ihren Daten
dorthin. Der Betreuer ist für die unten genannten öffentlichen Dienste verantwortlich.

Für einen Artikelserver oder Projektserver, den Ihre Firma oder jemand anderes betreibt, ist dessen Betreiber
verantwortlich. Der Betreuer von OpenECraft hat keinen Zugriff darauf und erhält nichts davon. Der eigene Hinweis
des Betreibers steht hinter *Datenschutz* auf der Webseite des Servers.

## Was auf Ihrem Computer bleibt

| Daten | Wo | Wie lange |
| --- | --- | --- |
| Projekte, Exporte und Artikeldatenbanken, die Sie speichern | In den Dateien und Ordnern, die Sie wählen | Bis Sie sie löschen |
| Wiederherstellungskopie des offenen Projekts, lokale Artikeldatenbank, zuletzt benutzte Projekte, Einstellungen, Vorlagen | In Ihrem Benutzerordner; unter Windows `%APPDATA%\OpenECraft` und `%LOCALAPPDATA%\OpenECraft` | Bis sie ersetzt oder gelöscht werden |
| Verlauf in einem Projektordner: wer wann was geändert hat, mit Ihrem Anmeldenamen oder dem Namen, den Sie eingestellt haben | Im Projektordner; er geht mit, wenn Sie den Ordner weitergeben | Bis Sie ihn löschen |
| Chats mit dem KI-Assistenten, höchstens 30 je Projekt | In Ihrem Benutzerordner, von OpenECraft nicht verschlüsselt | Bis Sie den Chat löschen oder neuere ihn ersetzen |
| Zertifikate und Computer, denen Sie vertrauen | In Ihrem Benutzerordner | Bis sie gelöscht werden |
| Anmeldetoken, Zugriffstoken und Schlüssel von KI-Diensten, die OpenECraft sich merken soll | In der Windows-Anmeldeinformationsverwaltung oder im macOS-Schlüsselbund | Bis Sie sich abmelden, sie entfernen oder der Server sie ablehnt |

Passwörter werden nicht gespeichert. Unter Linux und im Browser gelten Token und Schlüssel nur, bis das Programm
oder die Seite geschlossen wird. Die Kommandozeile schreibt eine Protokolldatei nur, wenn Sie eine angeben
(`OPENECRAFT_LOG`).

Die Deinstallation von OpenECraft entfernt die Programme, nicht Ihre Projekte und nicht die Daten in Ihrem
Benutzerordner: Löschen Sie die genannten Ordner und die gespeicherten Anmeldungen, um alles zu entfernen.

## Was wann an wen gesendet wird

Jeder Dienst, der angesprochen wird, erhält die IP-Adresse Ihrer Verbindung. Darüber hinaus:

| Empfänger | Wann | Was |
| --- | --- | --- |
| GitHub (Suche nach Updates) | Beim Start des Desktop-Editors, sofern Sie es nicht abschalten, und wenn Sie danach suchen | Die Anfrage nach der neuesten Version und das Herunterladen eines Updates |
| Öffentlicher Artikelserver von OpenECraft (voreingestellt) | Wenn Sie das Data Portal öffnen, die Artikelverwaltung starten oder mit der Kommandozeile oder einem KI-Agenten Artikel suchen | Ihre Suchen und die Artikel, die Sie öffnen |
| Artikelserver oder Projektserver, den Sie eintragen | Wenn Sie sich verbinden, anmelden oder damit arbeiten | Ihre Anmeldung, Ihre Suchen, die Artikel, Projekte und Änderungen, die Sie speichern |
| EPLAN Data Portal, Autodesk Vault | Wenn Sie sie verbinden | Ihre Anmeldung oder Ihr Zugriffstoken, Ihre Suchen, die ausgetauschten Dateien |
| Identitätsanbieter Ihrer Firma (z. B. Cloudflare Access, Microsoft Entra ID) | Wenn ein Server diese Anmeldung verlangt | Was Sie auf dessen Anmeldeseite in Ihrem Browser eingeben |
| KI-Dienst, den Sie verbinden | Wenn Sie eine Anfrage an den Assistenten senden | Siehe [KI-Assistent und KI-Agenten](#ki-assistent-und-ki-agenten) |
| Git-Server eines Repositorys | Wenn Sie abrufen, übertragen oder einen Pull Request öffnen | Das committete Projekt mit Name und E-Mail-Adresse aus Ihren Git-Einstellungen |
| GitHub (Fehlerbericht) | Wenn Sie den Bericht im Browser öffnen und dort absenden | Der Bericht, wie Sie ihn sehen; ein Issue ist öffentlich |

Diese Dienste haben eigene Datenschutzerklärungen. Einige verarbeiten Daten außerhalb der Europäischen Union.

## Projektserver und Artikelserver

Ein Server speichert, was seine Benutzer darauf speichern, damit ein Team zusammenarbeiten kann:

- **Konten:** Benutzername, Rolle, Gruppen, das von einem Administrator oder dem Benutzer eingetragene Profil (vollständiger Name,
  Kurzzeichen, Telefon, E-Mail) und bei lokalen Konten das Passwort als Argon2-Hash. Mit einem
  Firmenverzeichnis oder Cloudflare Access kommen der Name (der eine E-Mail-Adresse sein kann) und die Gruppen von
  dort. Eine Anmeldung endet nach 30 Tagen.
- **Projekte und Artikel:** ihr Inhalt und ihre Dateien, mit Angabe, wer sie wann angelegt und geändert hat. Ein
  Projektserver behält die letzten 50 Speicherungen eines Projekts (wer, wann, was); ein Artikelserver behält die
  letzten 20 Versionen eines Artikels, sofern der Betreiber keine andere Grenze setzt, die Favoriten eines
  Benutzers und wer einen Artikel vorgeschlagen hat.
- **Sitzungen eines Projektservers:** Benutzer, Projekt, Beginn, letzte Aktivität, Ende und Zahl der Speicherungen.
  Die letzten 5000 beendeten Sitzungen werden behalten.
- **Fehlgeschlagene Anmeldungen:** Benutzername und IP-Adresse, im Arbeitsspeicher, eine Stunde nach dem letzten
  Versuch vergessen.

Andere Benutzer, die ein Projekt sehen dürfen, sehen, wer es angelegt hat, wer es zuletzt geändert hat, wer daran
arbeitet und welche Seiten er gesperrt hat. Administratoren sehen die Konten und den Sitzungsverlauf. Wer was sehen
und ändern darf, legen die Rollen und Berechtigungen des Betreibers fest ([Zugriffssteuerung](access-control.md)).

Wird ein Projekt oder ein Konto auf dem Server gelöscht, ist es dort entfernt. Kopien in Sicherungen, im
Sitzungsverlauf und auf den Computern anderer Benutzer entfernt das nicht; fragen Sie den Betreiber.

## Öffentliche Dienste des Projekts

Der Betreuer betreibt die Website, den [Web-Editor](https://editor.openecraft.org), den
[Artikelserver](https://parts-server.openecraft.org) und den
[Projektserver](https://project-server.openecraft.org) auf einem Server, der bei einem Hosting-Anbieter gemietet ist.

- **Zugriffsprotokolle:** IP-Adresse, Zeit, aufgerufene Adresse (mit den Wörtern einer Artikelsuche), Ergebnis,
  verweisende Seite und Browser. Sie dienen dem Betrieb und der Sicherheit der Dienste und werden nach etwa zwei
  Wochen gelöscht. Die Serverprogramme protokollieren außerdem Fehler und Änderungen mit dem Namen des Benutzers und
  des Artikels oder Projekts; diese Protokolle werden nach Größe gelöscht, die ältesten zuerst.
- **Konten:** Zum Lesen der Artikel ist keines nötig, zum Arbeiten auf dem öffentlichen Projektserver schon; er ist
  zum Ausprobieren da, nicht für vertrauliche Projekte.
- **Sicherungen:** Sie entstehen vor einem Update der Dienste; die letzten fünf werden behalten. Daten, die Sie
  löschen, bleiben darin, bis neuere sie ersetzen.

Rechtsgrundlagen sind die Nutzung, um die Sie bitten (Artikel 6 Absatz 1 Buchstabe b DSGVO), und das berechtigte
Interesse am sicheren Betrieb der Dienste (Artikel 6 Absatz 1 Buchstabe f DSGVO). Die Daten werden nicht verkauft
und nicht für Werbung verwendet.

## KI-Assistent und KI-Agenten

Der Assistent tut nichts, bis Sie einen Dienst verbinden: Anthropic, OpenAI, Google Gemini, Mistral, OpenRouter,
einen anderen Dienst Ihrer Wahl, ein Modell auf Ihrem eigenen Computer (Ollama, LM Studio) oder das Programm eines
Abonnements (Claude Code, Codex, Gemini CLI).

- Eine Anfrage sendet Ihre Nachricht, den bisherigen Chat, was Sie anhängen (Seite, Auswahl, Prüfmeldungen) und was
  der Assistent zum Antworten aus dem Projekt liest. Mit einem Modell auf Ihrem eigenen Computer bleibt das dort.
- Die Daten gehen direkt von Ihrem Computer an den Dienst, unter Ihrem Konto und dessen Bedingungen. Der Betreuer
  von OpenECraft erhält sie nicht.
- Lesen läuft sofort; eine Änderung des Projekts wartet auf Ihre Erlaubnis, sofern Sie sie nicht vorher erteilt haben.
- Ein KI-Agent, der den MCP-Server oder den MCP-Endpunkt des Editors benutzt, gibt das Gelesene an seinen eigenen
  Anbieter weiter. Der Endpunkt nimmt nur Programme auf Ihrem Computer an, die sein Token haben.

Verbinden Sie keinen KI-Dienst mit Projekten, die Sie nicht an ihn weitergeben dürfen.

## Freigegebene Ordner, Git und Plugins

- **Projektordner auf einer Netzwerkfreigabe:** Die Programme der Benutzer verbinden sich direkt und verschlüsselt
  miteinander. Sie tauschen die Namen der Benutzer und ihrer Computer und die Änderungen des Projekts aus; der
  Gastgeber genehmigt, wer beitritt.
- **Git und Cloud-Ordner:** Wer das Repository oder den Ordner lesen kann, kann das Projekt und seinen Verlauf lesen.
- **Plugins:** Ein externes Plugin ist ein Programm seines Herstellers und läuft mit Ihren Rechten. Es kann Ihre
  Dateien lesen und das Netzwerk benutzen; für das, was es damit tut, ist sein Hersteller verantwortlich.

## Web-Editor und Website

Der Web-Editor, die Web-Artikelverwaltung und die Website setzen keine Cookies. Die Programme bewahren
Einstellungen, Projekte und Chats im Speicher Ihres Browsers auf; die Website bewahrt dort berechnete Verdrahtung
auf. Das Löschen der Websitedaten im Browser entfernt sie. Die Demos der Website laufen in Ihrem Browser und senden
kein Projekt.

## Sicherheit

- Die Programme lehnen unverschlüsselte Verbindungen zu anderen Computern ab, sofern Sie diesen Schutz nicht
  abschalten, und zeigen den Code eines unbekannten Zertifikats, bevor sie ihm vertrauen.
- Ein Update wird gegen die Prüfsummen seiner Version geprüft.
- OpenECraft verschlüsselt weder Projektdateien noch Chats noch die Daten eines Servers. Benutzen Sie für
  vertrauliche Projekte die Verschlüsselung Ihres Systems und die Zugriffsrechte Ihrer Ordner.

Bitte melden Sie eine Schwachstelle so, wie es die [Sicherheitsrichtlinie](https://github.com/nilres/OpenECraft/blob/master/SECURITY.md) beschreibt.

## Ihre Wahlmöglichkeiten

- **Updates:** *Einstellungen › Updates › Nicht nach Updates suchen* oder die Umgebungsvariable `OPENECRAFT_NO_UPDATE_CHECK`.
- **Server:** Tragen Sie statt des voreingestellten einen anderen Artikelserver ein; ohne Verbindung zu einem
  Projektserver wird kein Projekt an einen gesendet.
- **Anmeldungen:** *Angemeldet bleiben* (Projektserver) und *Token auf diesem Computer speichern* (EPLAN Data
  Portal) sind aus, bis Sie sie wählen. *Anmeldung speichern* (Artikelserver) ist an; schalten Sie es aus, um sich nur
  für die Sitzung anzumelden. *Abmelden* und *Gespeichertes Token entfernen* löschen das Gespeicherte.
- **KI-Assistent:** Entfernen Sie einen Dienst oder seinen Schlüssel in *Einstellungen › KI-Assistent*, löschen Sie
  Chats unter *Chats*.

## Ihre Rechte

Wo die DSGVO gilt, können Sie vom Betreiber eines Dienstes Auskunft über Ihre Daten, ihre Berichtigung, Löschung,
Einschränkung oder Übertragung verlangen und ihrer Verarbeitung widersprechen. Sie können eine Einwilligung
jederzeit widerrufen und sich bei einer Datenschutzaufsichtsbehörde beschweren. Für die öffentlichen Dienste des
Projekts schreiben Sie an die Adresse im [Impressum](https://openecraft.org/#legal).

## Änderungen dieser Erklärung

Dieses Dokument ändert sich mit den Programmen. Seine Adresse bleibt gleich, und seine früheren Fassungen stehen im
[Verlauf der Datei](https://github.com/nilres/OpenECraft/commits/master/docs/de/privacy.md).
