# Projektserver

Gemeinsame Projekte für ein Team: Mehrere Benutzer arbeiten am selben Projekt, jede Seite wird von einem von ihnen gesperrt.

`openecraft-project-server` speichert Projekte für ein Team. Mehrere Benutzer öffnen
dasselbe Projekt gleichzeitig und arbeiten an verschiedenen Seiten; eine Seite wird
jeweils von einem Benutzer bearbeitet.

```bash
cargo run --release -p openecraft-project-server -- --bind 0.0.0.0:8091 --data projects --token <secret>
cargo run --release -p openecraft-project-server -- --config project-server.toml
```

Als Container: `docker run -d -p 127.0.0.1:8091:8091 -e OPENECRAFT_PROJECT_TOKEN=<secret>
-v projects:/data ghcr.io/nilres/openecraft-project-server` (siehe [Installation](installation.md)).

- Konfigurationsdatei (`--config <file>` oder `OPENECRAFT_PROJECT_SERVER_CONFIG`): die
  Einstellungen der Kommandozeilenoptionen in TOML (`bind`, `data`, `token`,
  `admin_user`, `access`, `web`; siehe
  [`project-server/project-server.example.toml`](../../project-server/project-server.example.toml)),
  wie beim Artikelserver.
- **Webseite** (optional: `--web`, `--web true`, `OPENECRAFT_PROJECT_WEB=true` oder
  `web = true` in der Konfigurationsdatei; standardmäßig aus): `http://<server>:8091/`
  listet die Projekte, die der Benutzer sehen darf (mit den Seiten, der Revision, wer
  sie angelegt und zuletzt geändert hat, wer daran arbeitet und den Rechten des
  Benutzers), und zeigt jedes davon schreibgeschützt: die Seiten nach Abschnitt oder
  nach Struktur gruppiert, die Betriebsmittel mit den Stellen, an denen sie dargestellt
  sind, und die Seiten gezeichnet wie auf Papier (Zoom, Ziehen zum Verschieben,
  Pfeiltasten oder Bild auf / Bild ab für die nächste Seite). Von anderen Benutzern
  gesperrte Seiten sind mit 🔒 und dem Benutzer markiert; die Seite sieht alle 20 s nach
  dem Projekt und folgt neuen Revisionen. Benutzer melden sich mit ihrem Konto oder dem
  Servertoken an; ohne Anmeldung zeigt die Seite, was anonyme Anfragen sehen dürfen (die
  Zugriffseinstellungen). Projektleiter bearbeiten die Zuweisungen eines Projekts
  (*Berechtigungen*). Administratoren erhalten einen Bereich *Verwaltung*: eine
  Übersicht (Projekte in Verwendung, offene Sitzungen, Benutzer je Rolle,
  Zugriffseinstellungen), die Sitzungen (die offenen mit ihrem Benutzer samt Profil, Projekt,
  Beginn, letzter Aktivität, Speicherungen und gesperrten Seiten, und den Verlauf der
  beendeten mit ihrer Dauer und wie sie endeten: geschlossen, abgelaufen, abgemeldet
  oder Benutzer gelöscht), die Benutzer (Rolle, Projekte, Gruppen, Profil, Passwort), die
  Zugriffsrechte (Zugriff ohne Anmeldung, definierte Rollen, Zuweisungen) und die
  Verzeichnisdienste (Active Directory, LDAP, mit einem Test der Verbindung und einer
  Anmeldung). *Prüfprotokoll* eines Projekts zeigt dessen Protokoll für die Prüfung vor
  Ort, gemacht für ein Tablet oder ein Telefon: Prüfer und Bearbeiter geben dort die
  Daten des Protokolls, die Besichtigung und die Messergebnisse jedes Stromkreises ein,
  ohne das Projekt zu öffnen und ohne Sperre, unterschreiben das Protokoll und laden es
  als Excel-Arbeitsmappe herunter
  ([Prüfprotokoll](features/calculations.md#prüfprotokoll)).
  Die Seite gibt es in allen Sprachen der Anwendung; sie verwendet die unten
  beschriebene API, sodass der Server jede Anfrage wie für den Editor prüft. Ohne
  `--web` beantwortet der Server `/` mit einem kurzen Text und hat keine Seitenrouten.
- **Erstellt von, zuletzt geändert von, zuletzt geändert**: Der Server hält für jedes
  Projekt fest, wer es angelegt und wer die letzte Änderung daran gespeichert hat, und
  wann; die Projektliste des Editors (Bereich *Projektserver*), die Webseite und
  `GET /api/v1/projects` (`created_by`, `created_at`, `changed_by`, `changed_at`;
  Sekunden seit 1970, UTC) zeigen sie jedem, der das Projekt ansehen darf. Der Name ist
  der angemeldete Benutzer; auf einem Server ohne Konten (oder mit dem Servertoken) ist
  es der Benutzername, mit dem die Sitzung geöffnet wurde. Er ist unabhängig von
  *Erstellt von* in den Projekteigenschaften, das die Benutzer bearbeiten. Nur eine
  Speicherung, die das Projekt ändert, zählt: Das Öffnen oder Lesen eines Projekts, die
  Statusanfragen, die eine Sitzung am Leben halten, Sperren und das Speichern
  unveränderten Inhalts lassen es, wie es ist. Projekte früherer Serverversionen zeigen
  *Unbekannt* bis zu ihrer nächsten Änderung (das Anlegen bleibt unbekannt), und ein
  als Kopie eines anderen hochgeladenes Projekt ist ein neues Projekt des Benutzers,
  der es hochgeladen hat.
- Projektnamen, die sich nur in Groß- und Kleinschreibung unterscheiden, sind ein Name
  (Windows und macOS halten ihre Dateien nicht auseinander): Anfragen finden ein Projekt
  unter jeder Schreibweise seines Namens; Windows-Gerätenamen (`CON`, `NUL`, `COM1` …) und Namen, die
  mit einem Punkt enden, werden abgelehnt.
- Jedes Projekt wird als geteiltes Projekt in einem eigenen Ordner gespeichert
  (`<name>/<name>.oecp` mit einer kleinen Datei je Seite, Betriebsmittel und Artikel; es
  lässt sich im Desktop-Editor öffnen und unter Versionsverwaltung halten) neben
  `<name>.state.json` (Revision, ID-Zähler, wer das Projekt angelegt und zuletzt
  geändert hat, die letzten 50 Speicherungen: wer, wann und was sie geändert haben) im Datenverzeichnis. Eine Speicherung schreibt nur die Dateien, die sich
  geändert haben. Eine Datei, die ein anderes Programm inzwischen geändert hat, bleibt bis zum nächsten Start des Servers
  wie sie ist, außer die Speicherung ändert sie auch: Dann zählt das Projekt des Servers, die Datei wird ersetzt, und
  Administratoren sehen ihren Namen in der *Übersicht* der Webseite. Kann eine Datei nicht gelesen oder geschrieben werden,
  schlägt die Speicherung fehl, und nichts wird ersetzt: Speichern Sie noch einmal. Eine Seite und ihre Zeichnung zählen dabei als eine Datei. Hält ein
  anderes Programm eine Datei einer schon bestätigten Speicherung fest, versucht der Server es von selbst wieder, zuerst nach 10 Sekunden, dann in wachsenden Abständen bis zu 10 Minuten. Die
  *Übersicht* nennt, was noch nicht in den Dateien steht, was ersetzt wurde und was fehlschlug, jeweils mit Datum, bis zum
  Neustart des Servers; im Protokoll bleibt es stehen. Projektdateien früherer Versionen (`<name>.oec`) werden beim ersten
  Start umgewandelt und als `<name>.oec.bak` aufbewahrt.
- **Projekte, die der Server nicht öffnen kann:** Ein Projekt, dessen Dateien beschädigt sind oder ein
  neueres Dateiformat haben, wird beim Start übersprungen: Der Server lässt seine Dateien, wie sie
  sind, hält seinen Namen belegt, schreibt den Grund in sein Protokoll und stellt die anderen
  Projekte bereit. Administratoren sehen die Namen und die Gründe in der *Übersicht* der Webseite. Stellen Sie
  das Projekt aus einer Sicherung wieder her: Kopieren Sie es zuerst in einen anderen Ordner desselben
  Laufwerks und verschieben Sie dann den vollständigen Ordner und seine `<name>.state.json` an ihren Platz. Der Server
  versucht ein übersprungenes Projekt nach 10 Sekunden erneut, dann in wachsenden Abständen bis zu 10 Minuten, sobald
  seine Dateien unverändert bleiben, und bei jedem Start.
  Wurde ein Projekt schon angeboten, bevor eine langsame Wiederherstellung fertig war, starten Sie den Server danach neu. Kann
  `folders.json` nicht gelesen werden, liegen alle Projekte auf der obersten Ebene, und der Server
  lehnt Änderungen der Ordner ab, bis die Datei wiederhergestellt oder entfernt und der Server
  neu gestartet ist; die Zugriffsrechte bleiben, wie sie sind.
- **Mehrere Projekte zugleich:** Ein Projekt wird geschrieben, während die anderen bedient werden; nur wer dasselbe
  Projekt öffnet oder ändert, wartet auf dessen Speichern. Ein Speichern läuft weiter, wenn sein Editor die Verbindung verliert. Am Ende
  wartet der Server bis zu 30 Sekunden auf laufende Speichervorgänge und nennt im Protokoll die Projekte, auf die er nicht
  gewartet hat: Ein aufgezeichnetes Speichern wird beim nächsten Start beendet, jedes andere hat nicht stattgefunden.
- **Projekte eines älteren Dateiformats:** Der Server liest ein solches Projekt, wie es ist,
  und schreibt es bei der ersten Speicherung, die es ändert, im aktuellen Format. Danach
  können ältere Versionen von OpenECraft das Projekt nicht mehr öffnen, weder auf dem Server
  noch auf einem der Computer. Unmittelbar vor dieser Speicherung bewahrt der Server das
  Projekt einmal so auf, wie es war: in `.backups/<name>/format<N>/` im Datenverzeichnis
  (`<N>` ist das alte Format; `format<N>.1`, wenn unter dem Namen schon ein anderer Stand
  liegt); den Ort nennt er in seinem Protokoll. Lässt sich die Kopie nicht anlegen
  (Datenträger voll, keine Rechte), wird die Speicherung abgelehnt und das Projekt bleibt,
  wie es war. Die Kopien sind keine Projekte des Servers: Keine Liste, Seite oder Anfrage
  zeigt sie, nur wer das Datenverzeichnis lesen kann, erreicht sie. Wird ein Projekt
  gelöscht, werden auch seine Kopien gelöscht. Ein Administrator darf eine Kopie löschen,
  sobald niemand sie mehr braucht.
- **Dateien, die ein anderes Programm geändert hat:** Bevor eine Speicherung solche Dateien ersetzt, bewahrt der Server sie
  mit ihren Pfaden so auf, wie sie sind: in `.backups/<name>/changed-<revision>/` im Datenverzeichnis (`<revision>` ist die
  der Speicherung; `changed-<revision>.1`, wenn unter dem Namen schon andere Dateien liegen). Die *Übersicht* nennt den Ort
  und die Größe. Lässt sich die Kopie nicht anlegen, schlägt die Speicherung fehl und nichts wird ersetzt. Nur ein
  Stand, der genau in dem Augenblick geschrieben wird, in dem die Dateien an ihren Platz kommen, wird ohne Kopie ersetzt. Die Kopie enthält
  nur die ersetzten Dateien, sie ist kein Projekt: Um etwas zu übernehmen, vergleichen Sie sie mit denen des Projekts. Der
  Server löscht keine dieser Kopien, solange es das Projekt gibt: Ein Administrator löscht die, die niemand mehr braucht.
- **Eine Kopie von vor einem neuen Dateiformat wiederherstellen:** Halten Sie den Server an, verschieben Sie `<name>` und
  `<name>.state.json` aus dem Datenverzeichnis, kopieren Sie den Ordner `<name>` und die
  Datei `<name>.state.json` (falls vorhanden) aus `.backups/<name>/format<N>/` in das
  Datenverzeichnis und starten Sie die Serverversion, die Sie vorher verwendet haben. Alle
  Änderungen seit der Kopie fehlen dann. Auch die aktuelle Version öffnet das
  wiederhergestellte Projekt und konvertiert es bei der nächsten Änderung erneut.
- Mit `--token` (oder `OPENECRAFT_PROJECT_TOKEN`) braucht jede Anfrage
  `Authorization: Bearer <token>`; ohne Token, Benutzerkonten und Verzeichnisdienste
  kann jeder, der den Server erreicht, dessen Projekte ändern, aber nur Clients auf der
  eigenen Maschine des Servers dürfen Benutzer anlegen und die Zugriffseinstellungen
  ändern (damit niemand sonst den Server übernimmt, indem er den ersten Administrator
  anlegt).
- **HTTPS**: `--tls-cert <cert.pem> --tls-key <key.pem>` (`OPENECRAFT_PROJECT_TLS_CERT`,
  `OPENECRAFT_PROJECT_TLS_KEY`, `tls_cert` / `tls_key` in der Konfigurationsdatei) liefert HTTPS mit
  einem Zertifikat und seinem privaten Schlüssel (PEM, z. B. von Let's
  Encrypt); er liest sie beim Start, starten Sie ihn also nach einer Erneuerung neu. `--tls-self-signed` (`tls_self_signed = true`) erzeugt beim ersten
  Start ein selbstsigniertes Zertifikat und behält es im Ordner `.tls` des Datenverzeichnisses; der Server
  schreibt bei jedem Start seinen Fingerabdruck ins Log
  (`certificate AB12-CD34-EF56-7890-1122-3344 (SHA-256 …)`), damit die Benutzer ihn vergleichen.
  Ohne TLS-Option spricht der Server einfaches HTTP, sodass Token und Passwörter
  unverschlüsselt über das Netzwerk gehen: Halten Sie ihn dann auf `127.0.0.1` hinter
  einem TLS-Reverse-Proxy, wenn er von anderen Maschinen erreichbar ist, z. B. mit
  [Caddy](https://caddyserver.com/), das das Zertifikat holt:
  `caddy reverse-proxy --from projects.example.com --to 127.0.0.1:8091`. Der Editor
  verwendet dann `https://projects.example.com`.
- **Verschlüsselung erzwingen**: Der Editor, der Artikelmanager und die Kommandozeile
  senden einfaches `http://` nur an diesen Computer (`localhost`, `127.0.0.1`, `::1`)
  und lehnen es zu anderen Servern mit einer Meldung ab. Für Tests und geschlossene
  Labornetze wird es in *Einstellungen › Server › Erweitert* ausgeschaltet
  (Artikelmanager: *Erweitert* neben *Verbinden*; Kommandozeile:
  `OPENECRAFT_REQUIRE_ENCRYPTION=false`). Auch der Webeditor folgt der Einstellung, selbst
  wenn er über `http://` geöffnet ist.
- **Zertifikate**: Die Desktop-Programme und die Kommandozeile nehmen die Zertifikate der
  öffentlichen Zertifizierungsstellen. Bei der ersten Verbindung zu einem Server mit einem
  anderen, einem selbstsignierten Zertifikat oder einem der eigenen Zertifizierungsstelle
  eines Unternehmens, zeigen Editor und Artikelmanager seinen Code (*Erste Verbindung zu …
  Zertifikatscode AB12-CD34-EF56-7890-1122-3344*): Vergleichen Sie ihn mit dem Code im Log
  des Servers und wählen Sie *Vertrauen*. Die Kommandozeile lehnt mit dem Code ab und
  nimmt `--trust <code>` (oder `OPENECRAFT_TRUST`). Danach wird diesem Zertifikat, nicht
  der Zertifizierungsstelle dahinter, für diese Adresse vertraut (gepinnt), gleich auf
  welchen Namen es ausgestellt ist, bis es abläuft. Ein geändertes Zertifikat, für das
  keine öffentliche Zertifizierungsstelle bürgt, auch ein erneuertes der
  Zertifizierungsstelle eines Unternehmens, wird mit altem und neuem Code abgelehnt:
  Entfernen Sie den Pin unter *Einstellungen › Server › Erweitert › Vertrauenswürdige
  Zertifikate* (Artikelmanager: *Erweitert*) und verbinden Sie sich erneut, oder geben Sie
  der Kommandozeile den neuen Code. Ein Browser, und der Webeditor in ihm, vertraut dem,
  was sein Computer vertraut, und einem selbstsignierten Zertifikat nach seiner Warnung.
  Nur bei den Servern, die Sie eingeben, wird gefragt (Artikel- und Projektserver, Vault,
  ein eigener KI-Dienst); die eingebauten öffentlichen Dienste und die Updates brauchen
  ein Zertifikat einer öffentlichen Zertifizierungsstelle. Die Frage sagt auch, ob das
  Zertifikat für einen anderen Namen oder von einer unbekannten Zertifizierungsstelle
  ausgestellt wurde. *Abbrechen* gilt, bis das Programm geschlossen wird oder Sie sich
  selbst erneut verbinden (*Anmelden*, *Projekte auflisten*). Die Programme eines
  Benutzers teilen sich die Pins (`trusted-certificates.json` im Datenordner).
- Hinter einem Reverse-Proxy, der die ganze Adresse weitergibt, etwa einem Cloudflare
  Tunnel mit `https://example.com/projects`, starten Sie den Server mit
  `--base-path /projects` (`OPENECRAFT_PROJECT_BASE_PATH`, `base_path` in der
  Konfigurationsdatei): Er antwortet unter dem Pfad und weiterhin unter der Wurzel; der
  Editor verwendet dann `https://example.com/projects`.
- Hinter einem Reverse-Proxy kommt jede Anfrage von der Adresse des Proxys: Nennen Sie
  sie mit `--trusted-proxy 127.0.0.1` (`trusted_proxies` in der Konfigurationsdatei),
  damit fehlgeschlagene Anmeldungen je Client gezählt werden. Der Client ist die letzte
  Adresse von `X-Forwarded-For`, die nginx (mit
  `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for`), Caddy und ein Cloudflare
  Tunnel anfügen; `--client-ip-header` (`client_ip_header`) nennt einen anderen Header, den
  der Proxy selbst setzen muss ([Cloudflare](access-control.md#cloudflare-access-artikelserver)).
- **Benutzerkonten** (`users.json` im Datenverzeichnis, Argon2-Passwort-Hashes):
  Betrachter öffnen Projekte schreibgeschützt, Prüfer speichern außerdem Kommentare,
  Markierungen und Freigaben, Bearbeiter sperren, ändern, speichern und legen Projekte
  an, Projektleiter löschen außerdem Projekte und verwalten, wer sie verwenden darf,
  Administratoren verwalten außerdem die Benutzer; die Rolle eines Benutzers kann auf
  einige Projekte beschränkt werden (Namen mit `*` / `?`). `--admin-user <name>`
  (oder `OPENECRAFT_PROJECT_ADMIN_USER`) legt den ersten Administrator mit dem Passwort
  aus `OPENECRAFT_PROJECT_ADMIN_PASSWORD` an (mindestens 8 Zeichen, wie jedes Passwort).
  Benutzer melden sich über *Werkzeuge › Projektserver…* an (Benutzername, Passwort,
  *Anmelden*); der Server verwendet den Namen des Kontos an den Sperren, was auch immer
  die Anfrage sagt, und für die Kommentare, Antworten, Markierungen und Freigaben, die
  ein angemeldeter Benutzer hinzufügt (Freigaben anderer Benutzer bleiben, wie sie
  sind). Anonyme Aufrufer können den Namen eines Kontos nicht verwenden. Leiter eines
  Projekts dürfen Verweigerungen dafür hinzufügen, aber nur Administratoren heben sie
  auf. Benutzernamen haben höchstens 64 Zeichen und keine Steuerzeichen; ein neuer
  Benutzer braucht eine Rolle, Verzeichnisgruppen oder eine Zuweisung in den
  Zugriffseinstellungen. Administratoren können einem Konto ein **Profil** geben
  (vollständiger Name, Kurzzeichen, Telefon, E-Mail): Wer am selben Projekt arbeitet,
  sieht es im Fenster *Projektserver* (*Auch in diesem Projekt*) und in der Meldung einer
  abgelehnten Sperre oder Änderung, die alle nennt, die etwas davon gesperrt haben.
  Anonyme Aufrufer erhalten nur die Benutzernamen. Telefon und E-Mail ändern
  die Benutzer selbst mit *Meine Kontaktdaten…* über der Liste der Projekte. *Projekte…* eines Benutzers in der Verwaltung
  listet die Projekte auf, die er sehen darf, mit seinen Rechten. *Benutzer importieren…* in der
  Verwaltung legt Konten aus einer CSV-Datei an und ändert sie (eine Kopfzeile und ein Benutzer je Zeile: name,
  role, projects, groups, full_name, code, phone, email, password, provider): Es zeigt zuerst, was jede Zeile
  bewirkt, und übernimmt alle oder keine. Eine leere Zelle behält, was das Konto hat, ein vorhandenes Konto
  behält sein Passwort, und ein Benutzer mit der ID eines Verzeichnisdienstes als `provider` meldet sich dort an,
  mit den Gruppen, die das Verzeichnis nennt. Das Abmelden schließt die mit dieser Anmeldung geöffneten
  Projekte und gibt ihre Sperren frei; das Löschen eines Benutzers schließt alle
  seine. Eine fehlgeschlagene Anmeldung antwortet `wrong user name or password`,
  welches von beiden auch falsch war.
- **Zugriffskontrolle** (`access.json` im Datenverzeichnis, `--access`): Benutzer melden
  sich mit einem lokalen Konto oder mit Active-Directory- / LDAP-Verzeichnisdiensten
  an; Rollen (eingebaut oder von Administratoren definiert) werden Benutzern und
  Verzeichnisgruppen je Projekt zugewiesen, verweigernde Zuweisungen nehmen Rechte weg.
  Wer ein Projekt anlegt, verwaltet es; Projektleiter bearbeiten seine Zuweisungen im
  Abschnitt *Projektzugriff* des Projektserver-Fensters. Siehe
  [docs/access-control.md](access-control.md).
- Sperren: Jede Seite und die Projektdaten (Seitenliste und -reihenfolge,
  Betriebsmittel, Artikel, Schaltschrankaufbau, Einstellungen) werden getrennt gesperrt.
  Wer etwas bearbeitet, das er nicht gesperrt hat, fordert die Sperre automatisch an;
  hält ein anderer Benutzer sie, wird die Änderung zurückgenommen. Von anderen gesperrte
  Seiten sind schreibgeschützt und in der Seitenliste mit 🔒 und dem Namen des Benutzers
  markiert. Sperren enden, wenn sie freigegeben werden, wenn das Projekt geschlossen
  wird oder 90 s nachdem der Editor aufgehört hat, seinen Status zu senden (alle 15 s).
- Das Speichern führt nur das, was Sie gesperrt haben, in das Projekt des Servers
  zusammen; alles andere kommt vom Server. Änderungen anderer Benutzer werden
  automatisch geladen.
  Eine Speicherung nennt die Revision, von der aus bearbeitet wurde (`base_revision`;
  der Editor tut dies): Der Server übernimmt dann auch geänderte Seiten und
  Projektdaten, die niemand gesperrt hat (er sperrt sie zuerst für Sie), und antwortet
  mit den Änderungen, die er ausgelassen hat (`ignored`): von einem anderen Benutzer
  gesperrt, von einem anderen Benutzer seit dieser Revision geändert oder nicht erlaubt.
  Mit `strict` wird in diesem Fall nichts gespeichert (`409`). Der Server hält die
  letzten 16 Revisionen je Projekt im Speicher; eine Speicherung von einer älteren
  Revision aus (oder ohne `base_revision`) speichert nur, was gesperrt ist.
- **Rückgängig** nimmt nur Ihre eigenen Schritte zurück, auch auf Seiten, die Sie seitdem freigegeben haben (dabei
  wird die Sperre wie bei jeder Änderung angefordert). Hat ein anderer Benutzer seitdem eine Änderung derselben
  Eigenschaft gespeichert, werden Rückgängig und Wiederholen abgelehnt und nennen den Benutzer und die Zeit;
  *Start › Bearbeiten › Rest rückgängig machen* nimmt zurück, was von dem Schritt sonst niemand geändert hat. Der
  Server sendet die letzten Speicherungen mit dem Projekt (`saves`); ohne sie (ein älterer Server oder mehr als 50
  Speicherungen seitdem) nennt der Hinweis keinen Benutzer. Ein erneut vom Server geöffnetes Projekt beginnt ohne
  Schritte zum Rückgängigmachen.
- Jede Sitzung erhält ihren eigenen Bereich von Objekt-IDs, sodass Benutzer nie dieselbe
  ID erzeugen.
- **Sitzungsverlauf**: Jede beendete Sitzung (Benutzer, Projekt, Beginn, letzte
  Aktivität, Ende, Speicherungen, wie sie endete) wird an `sessions.jsonl` im
  Datenverzeichnis angehängt, je eine JSON-Zeile; der Server behält die letzten 5000 und
  schreibt die Datei neu, wenn sie auf doppelt so viele Zeilen angewachsen ist. Die
  Schlüssel der Sitzungen werden nie gespeichert oder gezeigt, nur ihre Nummern.
- Editoren bevorzugen das sitzungsgebundene `POST /projects/{name}/snapshot`. Nur bei
  404 oder 405 verwenden sie den älteren GET-Snapshot, gefolgt vom Status der aktuellen
  Sitzung. Beide müssen dieselbe Revision nennen, bevor der Snapshot angewendet wird;
  der Status liefert die Identitäten der eigenen Sperren. Authentifizierungsfehler
  lösen diesen Rückfall nicht aus. Ein während des Ladens geändertes Projekt wird erneut
  geladen.
- Im Editor: *Werkzeuge › Projektserver…* – die Server-URL, Ihren Benutzernamen und das
  Token eingeben, die Projekte auflisten und eines öffnen oder das aktuelle Projekt
  hochladen. Während ein gemeinsames Projekt geöffnet ist, speichert *Speichern*
  (`Strg+S`) auf dem Server; das Fenster und das Kontextmenü der Seitenliste sperren
  Seiten und geben sie frei. Die Statusleiste zeigt *Projektserver: … / Projekt: …*
  (*Verbindung verloren*, solange der Server seinen Status nicht beantwortet); ein aus
  der letzten Sitzung wiederhergestelltes oder auf dem Server geschlossenes Projekt
  erscheint als *Lokale Wiederherstellungskopie des Serverprojekts: …* und wird in
  einer lokalen Datei gespeichert.
- **Ein Link auf ein Serverprojekt** (Web-Editor): `…/#server=<Adresse>&open=<Projekt>`
  öffnet dieses Projekt auf diesem Server als gemeinsames Projekt, auch neben `#wiring`
  (`https://editor.example.com/#wiring&server=/projects&open=1E62` für ein Tablet in der
  Werkstatt). Die Adresse ist ein Pfad der eigenen Seite des Editors (`/projects`), nie eine
  vollständige Adresse: ein Link von irgendwem darf den Editor nicht auf einen anderen
  Server richten. Beide Teile werden bei Bedarf
  prozentkodiert (`open=Schrank%20A`). Der Link tritt für diesen Start an die Stelle von
  *Datei › Einstellungen › Beim Start*, ungespeicherte lokale Arbeit fragt zuerst, und
  der Server wird der gemerkte. Öffnet der Server das Projekt nicht (nicht vorhanden,
  nicht erreicht, abgelehnt), bietet der Dialog *Der Projektserver … konnte … nicht
  öffnen.* *Verbindung erneut versuchen* an; hat der Browser noch keinen Benutzernamen,
  fragt er dort danach und behält ihn für das nächste Mal. Neben einem Freigabecode
  (`#project=…`) gewinnt das Serverprojekt. Der Editor liest die Adresse beim Start: einen
  zweiten Link in einem neuen Tab öffnen oder die Seite neu laden.
- **Automatisches Speichern:** Während ein gemeinsames Projekt geöffnet ist, werden
  seine abgeschlossenen Änderungen von selbst auf dem Server gespeichert, 30 Sekunden
  nach einer Änderung und dann alle 30 Sekunden, solange die Arbeit weitergeht
  (*Datei › Einstellungen › Server* oder der Bereich *Projektserver*: ein / aus und das
  Intervall, 10 bis 600 s). Ein laufendes Ziehen oder eine laufende Texteingabe wird
  nicht gesendet; sie wird gespeichert, sobald sie abgeschlossen ist. Es läuft immer
  nur eine Speicherung, eine automatische Speicherung gibt keine Sperre frei und ohne
  Änderungen wird nichts gesendet. *Speichern* (`Strg+S`) speichert weiterhin sofort.
  Die Statusleiste und der Bereich unterscheiden die Zustände: *Gespeichert*, *Noch
  nicht gespeichert*, *Wird gespeichert…*, *Warten auf den Server* (keine Antwort,
  Sitzung beendet, abgemeldet: Die Änderungen werden gespeichert, sobald die Sitzung
  weitergeht), *Speichern fehlgeschlagen* (mit dem nächsten Intervall erneut versucht)
  und *Teilweise gespeichert* (der Server hat ausgelassen, was ein anderer Benutzer
  gesperrt oder geändert hat; Ihre Fassung bleibt im Bereich erhalten und wird nicht
  von selbst erneut gesendet), mit der Zeit der letzten vom Server bestätigten
  Speicherung. Ein Projekt gilt erst nach der Antwort des Servers als gespeichert. Die
  lokale Wiederherstellungskopie ist keine Speicherung auf dem Server: Während eines
  Ausfalls wird sie sofort geschrieben, und der Bereich sagt dies erst, nachdem sie
  geschrieben wurde.
- Die Projektliste wählt ein Projekt aus (ein Doppelklick öffnet es). *Eigenschaften…*
  lädt seine Eigenschaften vom Server (nie aus der Liste) und zeigt, wer es wann auf dem
  Server angelegt hat (*Unbekannt* für Projekte, die angelegt wurden, bevor der Server
  dies festhielt; dies ist nicht das *Erstellt von* der Zeichnung, das die Benutzer
  bearbeiten). Wer die Projektdaten bearbeiten darf, ändert sie dort, ohne das Projekt
  zu öffnen, sofern keine Sitzung die Projektdaten gesperrt hat; der Server ersetzt dann
  nur die Projektinformationen und lehnt ab, wenn sie seit dem Laden geändert wurden
  (*Neu laden* zeigt die neueren). Für das geöffnete gemeinsame Projekt ist
  *Eigenschaften…* der übliche Dialog, der die Projektdaten sperrt.
- *Projekt kopieren…* (für das ausgewählte oder das geöffnete gemeinsame Projekt) zeigt
  sofort die Eigenschaften der Kopie: einen freien Namen auf dem Server (*… (Kopie)*)
  und Titel, Beschreibung, Firma, Ersteller, Datum, Revision und Projekteigenschaften
  des Originals, alles änderbar. Bis *Anlegen und öffnen* existiert nichts auf dem
  Server; *Abbrechen* hinterlässt nichts, und eine abgelehnte Kopie (Name vergeben, kein
  Recht, sie anzulegen) behält die Eingaben zum Korrigieren. Die Kopie wird auf dem
  Server aus dem gespeicherten Stand erstellt: Änderungen, die noch niemand gespeichert
  hat, auch die anderer Benutzer, sind nicht Teil davon. Bei nicht gespeicherten
  Änderungen im geöffneten Projekt fragt der Editor zuerst, ob sie gespeichert werden
  sollen. Wurde das Original auf dem Server geändert, nachdem der Dialog es geladen hat,
  wird die Kopie erst nach erneuter Bestätigung erstellt. Sitzungen, Seitensperren und
  Zugriffsrechte werden nicht kopiert: Die Kopie wird in einer neuen Sitzung geöffnet
  und ein angemeldeter Benutzer verwaltet sie wie jedes Projekt, das er anlegt.
  Kommentare, Markierungen, Freigaben (mit ihren Unterschriften), Änderungsanträge,
  veröffentlichte Revisionen und Zwischenstände werden ausgelassen, sofern nicht *Auch
  Revisionen, Zwischenstände und Prüfvermerke kopieren* angehakt ist; die Freigebenden des
  Freigabeablaufs bleiben wie alle Einstellungen. Der Server hält fest, wer die Kopie
  wann und von welchem Projekt und welcher Revision angelegt hat.
- *Datei › Einstellungen › Beim Start* legt fest, was der Editor beim Start öffnet: die
  Startseite ohne Projekt, das letzte Projekt (ein
  Serverprojekt wird wieder auf dem Server geöffnet), die Projektliste des Servers oder
  eine gewählte Datei oder ein gewähltes Serverprojekt. Unter *Letztes Projekt wieder
  öffnen* öffnet *Im wieder geöffneten Projekt die zuletzt gezeigte Seite zeigen* die
  Seite, die beim Beenden des Editors zu sehen war (lokale Datei, Ordner oder
  Serverprojekt; nur auf dem Desktop). *Im wieder geöffneten Projekt die beim
  Beenden offenen Dialoge wieder öffnen* (`project.reopen_dialogs`) öffnet die Dialoge
  wieder, die beim Beenden des Editors offen waren: *Einstellungen* auf dem gezeigten
  Knoten, *Projekteigenschaften*, *Abschnittseigenschaften*, *Betriebsmittel
  nummerieren*, *Seiten neu nummerieren* und *Projektpflege*. Die Wahl ist auch die Einstellung
  `project.reopen_last_project`: zuerst zählt der Wert des Benutzers, dann die hier
  getroffene Wahl, dann Arbeitsplatz und Firma, die nur zählen, solange der Benutzer hier nie
  gewählt hat (jeder Klick auf eine Wahl zählt; Einstellungen früherer Versionen zählen
  eine andere Wahl als die Startseite); die Ebene, deren Wert entscheidet, steht unter der
  Wahl, die sie trifft. Ist die Datei oder der Ordner des letzten Projekts nicht mehr da,
  meldet eine Warnung das: ohne ungespeicherte Änderungen startet der Editor ohne Projekt
  oder öffnet die Datei, den Link oder das Projekt, mit dem er startet; ungespeicherte
  Änderungen bleiben geöffnet, Speichern fragt nach dem Ort. Nur eine Datei, die in einem
  vorhandenen Ordner mit Inhalt fehlt, gilt als verschwunden: ein Laufwerk oder eine
  Freigabe, die nicht da sind (ein abgezogener Stick, ein getrenntes Netzlaufwerk), ein
  leerer Ordner (ein nicht eingehängter Einhängepunkt) und ein Einhängepunkt behalten das
  Projekt. Kann der Server das Projekt
  nicht öffnen, bietet ein Dialog an, es erneut zu versuchen, sich anzumelden, ein
  anderes Projekt zu wählen oder mit der lokalen Kopie weiterzuarbeiten; nicht
  gespeicherte Änderungen der Kopie werden zuerst gespeichert oder verworfen, nie
  stillschweigend überschrieben.
- **Ordner**: die Projekte des Servers sind in Ordnern und Unterordnern sortiert, die
  alle Benutzer und Clients teilen (`folders.json` im Datenverzeichnis). Im Bereich
  *Projektserver* legt *Neuer Ordner…* einen Ordner auf der obersten Ebene an, und das
  Menü eines Ordners legt einen darin an (*Neuer Ordner darin…*), benennt ihn um
  (*Ordner umbenennen…*, was ihn auch mit seinem Inhalt verschiebt) oder löscht ihn
  (*Ordner löschen*, erst wenn kein Projekt mehr in ihm oder seinen Unterordnern liegt).
  Ein Projekt wird verschoben, indem man es auf einen Ordner oder auf *Oberste Ebene*
  zieht, oder mit *Verschieben nach* in seinem Menü; ein Ordner wird ebenso gezogen.
  Ordner öffnen und schließen sich mit einem Klick, und das Suchfeld durchsucht alle
  Ordner (auch ihre Namen). Die Startseite und die Webseite zeigen die Ordner ebenfalls.
  Die Ordner zu ändern braucht das Recht, Projekte auf dem ganzen Server anzulegen, ein
  Projekt zu verschieben das Recht, seine Projektdaten zu bearbeiten; die Zugriffsrechte
  der Projekte bleiben, wie sie sind, und eine Kopie liegt neben ihrem Original.
  Projekte früherer Versionen liegen auf der obersten Ebene.
- REST-API (`/api/v1`): `GET /info` (Name, Version und die Anzahl der Projekte, die der
  Aufrufer sehen darf; wird auch ohne Token beantwortet), `GET|POST /projects` (`POST`
  braucht das `project`), `GET|PUT|DELETE /projects/{name}`,
  `POST /projects/{name}/open|status|lock|release|close`, `GET|PUT /projects/{name}/access`,
  `GET|PUT /projects/{name}/properties` (die Projektinformationen mit der Revision, wer
  die Projektdaten gesperrt hat, den Rechten des Aufrufers, wer das Projekt angelegt und zuletzt geändert hat und wovon es kopiert wurde; `PUT`
  nimmt `user`, `revision` und `info`, zählt als letzte Änderung, braucht das Recht, die Projektdaten zu bearbeiten, antwortet `409`,
  solange die Projektdaten gesperrt sind, und `412`, wenn sich die Informationen seit `revision` geändert haben),
  `POST /projects/{name}/copy` (`name` und `user` der Kopie, optional die
  `revision`, die die Quelle noch haben muss – sonst `412` –, ihre `info` und `records`;
  braucht das Recht, die Quelle anzusehen und den neuen Namen anzulegen, antwortet wie
  das Öffnen eines Projekts),
  `PUT /projects/{name}/folder` (`folder`: verschiebt das Projekt, leer für die oberste
  Ebene), `GET|POST /folders`, `POST /folders/rename` (`from`, `to`), `POST
  /folders/delete` (`path`; `POST /folders` nimmt den `path` des neuen Ordners, Ordner
  durch `/` getrennt; alle antworten mit den `folders` des Servers, `FolderList`),
  `GET|PUT /projects/{name}/inspection?lang=de` (das Prüfprotokoll wie gespeichert: die
  Daten des Protokolls, die Besichtigung, die Stromkreise mit den Daten des Schaltplans,
  ihren Grenzwerten, Ergebnissen und Bewertungen, und die Bewertung des Protokolls,
  `InspectionSheet`; `PUT` nimmt `user`, `circuit` oder `source` (beide leer: die Daten
  des Protokolls und die Besichtigung als `check.<item>`), die `rev` seines Datensatzes wie geladen und die
  `values` nach Feld, braucht das Recht, Prüfvermerke zu speichern oder zu bearbeiten,
  antwortet `409`, wenn sich der Datensatz seit `rev` geändert hat, und zählt als
  Änderung des Projekts),
  `GET /projects/{name}/inspection.xlsx?lang=de` (das Protokoll als Excel-Arbeitsmappe:
  eine Zusammenfassung, die Stromkreise und die Quellen),
  `POST /login` (`user` und `password`; `name` wird für `user` angenommen, wie auf dem
  Artikelserver), `POST /logout`, `GET|POST /users` (`POST`: Konten aus einer Tabelle, `{csv, apply}`), `PUT|DELETE /users/{name}`, `GET /users/{name}/projects`, `PUT /session/contact`, `GET|PUT /access`,
  `GET /directories`, `PUT|DELETE /directories/{id}`, `POST /directories/{id}/test`
  (Administratoren; die Passwörter der Dienstkonten werden nie zurückgesendet),
  `GET /sessions?limit=` (Administratoren: die offenen Sitzungen und die zuletzt
  beendeten, `SessionList`) (siehe
  `openecraft_core::collab`). `GET /info` nennt auch den angemeldeten `user` (das
  Servertoken meldet sich als `admin` an), was der Aufrufer darf (`access`) und ob die
  Webseite eingeschaltet ist (`web`), Administratoren auch die Projekte, die nicht geöffnet werden konnten (`skipped`), und Hinweise zu Speicherungen (`notes`). Mit `--web` außerdem `GET /texts?lang=de` (die
  Texte der Seite), `GET /projects/{name}/view?lang=de` (Seiten, Abschnitte, Strukturen,
  Betriebsmittel, Sperren und die Rechte des Aufrufers, aus `openecraft_view`) und
  `GET /projects/{name}/pages/{id}/svg` (eine Seite als SVG); beide brauchen das Recht,
  das Projekt anzusehen, und werden aus einer Analyse je Projekt und Revision gezeichnet
  (die letzten 8 Projekte werden behalten).

## Öffentlicher Projektserver

Das Projekt betreibt einen öffentlichen Projektserver unter
[project-server.openecraft.org](https://project-server.openecraft.org) mit
eingeschalteter Webseite. Die Arbeit darauf braucht ein Konto: Melden Sie sich auf der
Webseite an, um die Projekte zu sehen, die Sie öffnen dürfen, geben Sie die Server-URL
`https://project-server.openecraft.org` im Bereich *Projektserver* des Editors ein und
melden Sie sich dort mit demselben Konto an. Er zeigt, wie mehrere Benutzer an einem
Projekt arbeiten; Projekte einer Firma gehören auf einen eigenen Projektserver (oben),
hinter eigenen Zugriffseinstellungen.

## Impressum, Haftungsausschluss und Datenschutzhinweis

Unter der Webseite (`--web`) stehen die Links *Datenschutz* und, wenn der Betreiber
einen Namen hat, *Impressum* (auf Englisch *Privacy* und *Legal notice*), die jeweils
einen Dialog öffnen, sowie die Haftungsausschlüsse von OpenECraft (keine Gewährleistung,
die genannten Produktnamen gehören ihren Inhabern). Sie sind ohne Anmeldung vorhanden,
wie bei der [Website](../website.md#legal-notice), deren Felder und Variablen dieselben
sind:

| Schlüssel von `[legal]` | Variable | Zeigt |
| --- | --- | --- |
| `name` | `OPENECRAFT_LEGAL_NAME` | Die Person oder Firma, die den Server betreibt; leer blendet das Impressum aus |
| `address` | `OPENECRAFT_LEGAL_ADDRESS` | Ihre Postanschrift |
| `email` | `OPENECRAFT_LEGAL_EMAIL` | E-Mail-Adresse, als Link |
| `phone` | `OPENECRAFT_LEGAL_PHONE` | Telefonnummer |
| `representative` | `OPENECRAFT_LEGAL_REPRESENTATIVE` | Wer eine Firma vertritt |
| `register` | `OPENECRAFT_LEGAL_REGISTER` | Registergericht und -nummer |
| `vat` | `OPENECRAFT_LEGAL_VAT_ID` | Umsatzsteuer-Identifikationsnummer |
| `responsible` | `OPENECRAFT_LEGAL_RESPONSIBLE` | Wer für den Inhalt verantwortlich ist, mit Anschrift |
| `text` | `OPENECRAFT_LEGAL_TEXT` | Weiterer Text: Haftungsausschlüsse, Streitbeilegung |
| `privacy` | `OPENECRAFT_LEGAL_PRIVACY` | Was der Betreiber dem Datenschutzhinweis hinzufügt: das Hosting, die Protokolle, an wen man sich wendet |

Setzen Sie sie in der Tabelle `[legal]` der Konfigurationsdatei oder mit den Variablen,
die Vorrang haben; Zeilen der Anschrift und der Texte werden durch `|` getrennt (oder
durch Zeilenumbrüche in der Datei). `GET /api/v1/legal` liefert sie als JSON. Die
Beschriftungen folgen der Sprache der Seite; die Werte werden gezeigt, wie sie gesetzt
sind.

Der Datenschutzhinweis sagt in der Sprache der Seite, was die Seite und der Server tun:
keine Cookies, kein Tracking, nichts von anderen Servern geladen; die Sprache, die
Einstellungen der Seite und der Schlüssel der Sitzung im Speicher des Browsers; die
Konten (Name, Rolle, Gruppen, das Passwort als Hash); die für kurze Zeit gemerkten
fehlgeschlagenen Anmeldungen; wer wann an welchem Projekt arbeitet (Sitzungen, Sperren, die zuletzt beendeten Sitzungen) und wer ein Projekt zuletzt geändert hat. Was nur der Betreiber weiß (wer den
Server hostet, was ein Reverse-Proxy protokolliert und wie lange, an wen man sich
wendet, wie es Artikel 13 DSGVO verlangt), wird in `privacy` gesetzt und darunter
gezeigt. Halten Sie die Texte wahr: Eine Änderung, die etwas anderes speichert oder
sendet, ändert auch sie (`renderLegal` von `common.js`, `privacy()` des Skripts der
Seite). Ob ein Server ein Impressum braucht und was darin stehen muss, hängt vom
Betreiber und vom Land ab: OpenECraft zeigt nur, was gesetzt ist.
