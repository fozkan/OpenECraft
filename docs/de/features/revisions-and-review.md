# Revisionen, Kommentierung und Änderungsmanagement

Revisionen mit gesperrten Seiten und markierten Änderungen, der Genehmigungsablauf, Zwischenstände mit Vergleichen und Zusammenführen, Kommentare und Redlining sowie Änderungsanträge.

## Revisionen

Eine Revision speichert einen Schnappschuss aller Seiten und kann sie freigeben
(sperren); gesperrte Seiten sind schreibgeschützt. Änderungen seit der letzten
freigegebenen Revision (hinzugefügte / geänderte /
entfernte Symbole, Drähte, Texte, Grafiken, Bemaßungen, Bilder, Verbindungs- und
Kabeldefinitionen, T-Stücke, Regionen, Seiten und ihre Eigenschaften) werden aufgelistet, auf den Seiten
mit einem Revisionsdreieck markiert und in der *Revisionsübersicht* ausgewertet;
geänderte Elemente nennen die geänderten Eigenschaften mit altem und neuem Wert
(`Device tag: -K1 › -K2; Position`).

Der Befehl `revision_changes` (Kommandozeile, MCP, die Registerkarte Plugins) listet die
Änderungen seit einer beliebigen, über ihren Namen gewählten Revision oder einem Zwischenstand
auf, nicht nur seit der letzten freigegebenen Revision: die geänderten Elemente jeder Seite und,
für eine Revision, die das ganze Projekt hält (freigegeben von dieser oder einer späteren
Version), und einen Zwischenstand die geänderten Geräte, Klemmleisten, Stecker, Kabel, Artikel
und Einstellungen, verglichen mit diesem Projekt.

Der Bereich *Revisionen* wählt, wie die Änderungen markiert werden: *Revisionsstil* wählt einen
der Revisionsstile des Projekts (*Eingebauter Stil*: nur das Revisionsdreieck) und
*Markierungen seit* die Revision, seit der die Änderungen markiert werden, aus der Liste der
Revisionen (vorgegeben: *Letzte freigegebene Revision*). Die Seiten am Bildschirm, die
Revisionsübersicht und jeder Export folgen der Wahl; der Befehl `set_revision_marking` setzt
beides auf der Kommandozeile und in MCP. Ein Export kann die Änderungen anders markieren, ohne das
Projekt zu ändern: Die Exporte PDF, SVG, HTML, DXF und DWG nehmen einen eigenen *Revisionsstil* und
eigene *Markierungen seit* (Parameter `style` und `since`; vorgegeben *Wie im Projekt*).

*Revisionsmarken* im selben Bereich legen das Aussehen des Dreiecks mit dem Revisionsindex fest:
*Anzeigen* blendet es überall aus (auch wo der Revisionsstil eines setzt), *Eigene Farbe* gibt ihm
eine eigene Farbe statt der der Markierungen des Stils und *Größe* seine Höhe (3,8 mm, wenn nicht
geändert, 1,5 bis 20 mm); die Seiten, die Übersicht und die Exporte folgen, und
`set_revision_marking` nimmt dasselbe als `marker`, `marker_color` und `marker_size`. Jede Zeile der
Revisionsliste hat *Datum, Autor und Beschreibung bearbeiten*, das diese auch bei einer
freigegebenen Revision korrigiert (ihr Index und die aufbewahrten Seiten bleiben), und *Revision
löschen*, das nach einer Rückfrage einen Entwurf wie eine freigegebene Revision entfernt: die
Seiten, die eine freigegebene aufbewahrt hat, gehen verloren, die Revision des Projekts geht auf
die letzte verbliebene freigegebene zurück und die Änderungen werden seit ihr markiert. Die Befehle
sind `edit_revision` und `delete_revision`.

Eine Änderung, die freigegebene Seiten ändern würde (Umbenennen eines Geräts oder Kabels, einer
Kennung der Struktur, eine Tabellenzelle, ein Symbol auf einer Seite, die Buchstabencodes), wird
nicht einfach abgelehnt: Der Editor nennt die freigegebenen Seiten und bietet an, die nächste
Revision zu starten. Ja behält den Stand der freigegebenen Seiten (eine Seite, die ohne Revision
gesperrt ist, bekommt zuerst ihren Schnappschuss), startet die nächste Revision als Entwurf,
entsperrt nur die genannten Seiten und führt die Änderung aus, alles in einem Rückgängig-Schritt;
geben Sie die Revision danach wieder frei. Seiten, die ein Teilprojekt hält, sind aus einem
anderen Grund gesperrt und werden so nie entsperrt. In der Befehlszeile und in MCP nimmt jeder
Befehl, der das Projekt ändert, den Parameter `start_revision` für dieses Ja; ohne ihn nennt die
Ablehnung die Seiten und den Parameter.

Was eine Freigabe schützt: die Seite mit allem, was sie enthält, die Eigenschaftswerte der Seite und
ihrer Symbole und die Daten ihrer Geräte und Kabel, soweit die Seite sie zeigt (eine platzierte
Eigenschaft, die Ader eines Drahts). Was eine Seite nur aus dem übrigen Projekt übernimmt, folgt ihm
weiter: die Anzahl der Seiten, Querverweise, Schriftfeld, Plotrahmen und Stempel, Bibliotheken
und Normen, der Schaltschrankaufbau und Auswertungen. Für einen unveränderten Stand behalten Sie das
bei der Freigabe exportierte PDF. Zwei Befehle setzen ein neues Projekt an die Stelle des offenen,
auch seiner freigegebenen Seiten, und lassen sich rückgängig machen: `generate_from_specification`
und `generate_meter_cabinet`.

## Programme und KI-Agenten

Freigaben und sicherheitsrelevante Abnahmen bleiben einer Person vorbehalten. Ein Skript, ein Plugin oder ein KI-Agent
bereitet sie vor und wird abgelehnt, wenn ein Schritt eine abschließen würde, gleich mit welchem Befehl:

- eine Revision freigeben, eine freigegebene ändern oder löschen, Genehmigungen und Genehmiger;
- eine Meldung einer Sicherheitsprüfung akzeptieren (Sicherheitsfunktionen, Kurzschluss, Bemessungswerte der
  Sammelschienen und der Schaltgerätekombination);
- Prüfer, die Antworten OK und Nicht OK, die Grenzwerte und die Unterschrift des Prüfprotokolls sowie jede Änderung
  eines unterschriebenen Protokolls;
- einen Schutz aufheben und freigegebene Seiten entsperren, ohne die nächste Revision zu starten;
- Messwerte, für die ein Prüfer einsteht, und wer eine Seite oder das Projekt im Schriftfeld genehmigt hat;
- einen Zweig übernehmen, der etwas davon mitbringt.

Ein Programm kann die nächste Revision als Entwurf starten, wenn eine freigegeben ist, Messwerte eintragen und eine Änderung der
Prüfeinstellungen oder das Akzeptieren einer Meldung mit `suggest_check_change` vorschlagen. Eine Person bestätigt oder verwirft
den Vorschlag in den *Prüfeinstellungen*.

*Prüfeinstellungen › Programme und KI-Agenten* legt fest, was Programme an den Prüfeinstellungen ändern dürfen: alles (der
Standard), für die Sicherheitsprüfungen, einen niedrigeren geforderten Performance Level oder eine entfernte Sicherheitsfunktion und die Regelsätze nur
Vorschläge, oder nur Vorschläge. Senkt ein Programm einen solchen Level, zählen die akzeptierten Meldungen dieser Sicherheitsfunktion wieder. Ein Programm kann diese Einstellung nicht
ändern. Jede Änderung eines Programms wird mit Datum, Programm und vorherigem Wert aufgezeichnet; der Bereich *Revisionen* listet die
seit der letzten Freigabe neben der Schaltfläche zum Freigeben auf und zeigt immer die geltende Einstellung. Sie wird im Projekt gespeichert; eine ältere
Version von OpenECraft, die das Projekt speichert, setzt sie auf den Standard zurück.

Vor einer Freigabe sieht eine Person, welche Sicherheitsprüfungen jetzt ausgeschaltet oder herabgestuft sind, mit der Zahl ihrer
Meldungen, gleich wer sie wann geändert hat: im Bereich *Revisionen*, in der Frage, die die nächste Revision startet, und in der
Frage am Terminal. Eine ausgeschaltete Prüfung bleibt nach der Freigabe ausgeschaltet und wird vor der nächsten wieder genannt.

Die Einstellung gilt nicht für die Daten, mit denen die Sicherheitsprüfungen arbeiten: die Einspeisung, die Kanäle einer
Sicherheitsfunktion, die angegebenen Bemessungswerte eines Schaltschranks. Ein Programm darf sie immer eintragen; jede Änderung
wird aufgezeichnet und mit den anderen aufgelistet. Änderungen der Artikeldaten (etwa des Schaltvermögens) werden nicht aufgezeichnet. Ergibt das Projekt später andere Ergebnisse oder Grenzwerte als bei der
Unterschrift eines Prüfprotokolls, zeigt das Protokoll die Unterschrift als *Veraltet*.

Bevor ein Zweig zusammengeführt wird, listet der Bereich *Projektzweige* die Freigaben und Abnahmen auf, die er mitbringt, mit Namen und
Datum. Welches Programm sie geschrieben hat, ist nicht erkennbar. Über MCP überschreibt ein Agent auch kein anderes vorhandenes Projekt und repariert einen Projektordner nur mit Dateien im zuletzt gespeicherten Stand: Eine frühere Kopie würde zurückbringen, was eine Person seitdem geändert hat. Ein KI-Agent mit einer Shell kann git oder `merge_project_file` selbst ausführen; die Ablehnung gilt nur für MCP. Ein Prüfschema, dessen Datei ein anderes Programm ändert, wird bei
geöffnetem Projekt übernommen und aufgezeichnet; eines, das bei geschlossenem Projekt geändert wurde, nennt der Bereich *Revisionen*.
Eine Masterbibliothek, der das Projekt folgt, wird ebenso aufgezeichnet.

Eine Bearbeitung im Editor gilt als die einer Person, außer ein Plugin oder ein gespeichertes Skript hat sie gemacht. Die
Frage am Terminal schützt vor Versehen und gewöhnlichen Agenten, nicht vor jemandem mit einem eigenen Terminal. Das Programm
erkennt auch nicht, wer die Maus steuert oder eine Projektdatei außerhalb geändert hat.

## Freigabeablauf

Sind Genehmiger festgelegt (*Projektdaten › Revisionen… ›
Genehmigungsablauf*: Benutzernamen und die Anzahl der nötigen Genehmigungen), beginnt
eine neue Revision als Entwurf, wird zur Prüfung eingereicht, von den Genehmigern
genehmigt oder abgelehnt (festgehalten mit Benutzer, Datum und Notiz) und nach der
Genehmigung freigegeben. Seiten, die nach dem Einreichen in irgendeiner Weise geändert
wurden, blockieren die Freigabe, bis die Revision erneut eingereicht wird (frühere
Genehmigungen werden ungültig).

## Zwischenstände und Vergleichen / Zusammenführen

Eine freigegebene Revision hält das gesamte Projekt, wie es bei ihrer Freigabe war (Seiten,
Betriebsmittel, Artikel, Kabel, Schaltschrankaufbau, Einstellungen). Ein Zwischenstand hält es
ebenso, ohne etwas freizugeben: Er steht bei den Revisionen, sperrt aber keine Seiten und
bekommt keinen Revisionsindex. *Projektdaten › Vergleichen und Zwischenstände…* legt
Zwischenstände an und löscht sie und vergleicht das Projekt mit einer Revision, einem
Zwischenstand oder einer anderen Projektdatei: hinzugefügte / entfernte / geänderte Seiten
(mit den geänderten Elementen), Betriebsmittel, Artikel, Potenziale, Kabel, Kabelbäume,
Gehäuse, Klemmenleisten, Stecker, SPS-Karten und Abschnitte der Einstellungen. Ausgewählte
Unterschiede werden übernommen. Ein Projekt einer früheren Version wird beim Öffnen
umgewandelt: Die Baseline, die eine Freigabe gespeichert hat, wird zum Projekt ihrer Revision,
eine von Hand gespeicherte Baseline zu einem Zwischenstand. In der Kommandozeile und in MCP legt
der Befehl `checkpoint` einen Zwischenstand an und entfernt ihn mit `discard`.

Die Befehle `compare_projects` und `verify_incoming` (Kommandozeile, MCP, die Registerkarte
Plugins; der Parameter `revision` nennt eine Revision oder einen Zwischenstand, `baseline` ist
sein früherer Name) listen die Änderungen Objekt für Objekt nach der ID jedes Objekts: hinzugefügt,
entfernt, geändert und verschoben, mit jeder geänderten Eigenschaft und ihrem alten und
neuen Wert; ein umbenanntes Betriebsmittel ist geändert, nicht entfernt und hinzugefügt.
`verify_incoming` prüft ein eingehendes Projekt gegen eine Referenz (eine Revision, einen
Zwischenstand oder ein anderes Projekt), ohne eines der beiden zu ändern: seine Änderungen, die Datenprüfung,
die Prüfbefunde, die die Referenz nicht hat, und die verletzten Planungsregeln.

Zwei Projekte ohne gemeinsame Geschichte haben keine gemeinsamen IDs. Mit dem Parameter `scheme`
auf `standard` ordnen beide Befehle Seiten, Betriebsmittel, Symbole, Kabel und Artikel nach den
IDs zu, die ein anderes System beiden gegeben hat, dann nach Name, Kennzeichen, Bezeichnung und
Nummer. Objekte, die sich nicht unterscheiden lassen, stehen als mehrdeutig in der Liste, nicht
als hinzugefügt oder entfernt. Die Prüfbefunde werden weiter an den IDs erkannt: Zwischen solchen
Projekten nennt `verify_incoming` fast alle als neu.

Ein Projekt kann eigene Vergleichsschemata halten, als Bibliothekselemente, die auch eine Norm
enthalten kann: `set_comparison_scheme` legt je Objektart die Zuordnungsschlüssel (Formate, der
Reihe nach versucht) und die verglichenen Eigenschaften fest oder entfernt ein Schema;
`list_comparison_schemes` listet die, die `scheme` nennen kann.

Ein *Ablaufpaket* nennt je Art ein Schema: ein Prüfschema, ein Vergleichsschema, ein Importschema, ein
Beschriftungsschema, einen Revisionsstil und ein Nummernschema des Revisionsindex. Es zu verwenden setzt alle in einem
Rückgängig-Schritt, zum Beispiel für die Übergabe an einen Lieferanten; eine nicht genannte Art behält ihr Schema, und
fehlt ein Schema, ändert sich nichts. Pakete werden unter *Stammdaten › Schemata* oder mit `set_workflow_bundle`,
`use_workflow_bundle` und `list_workflow_bundles` angelegt und verwendet. Ein anderes Projekt wird dann nach dem Schema des
Pakets verglichen und eine Geräteliste damit importiert, solange Sie kein anderes wählen. Ein Paket aus einer
Firmenbibliothek bringt die Schemata mit, die es nennt.

Im Vergleich wählt *Objekte zuordnen nach* zwischen der ID und einem Vergleichsschema. Mit einem Schema sagt das
Fenster auch, wie viele Objekte jeder Art zugeordnet sind, und listet die, deren Schlüssel nicht eindeutig ist.
Übernehmen lässt sich dann nichts, denn das geht nach den IDs. Das Schema kommt aus dem geöffneten Projekt.
Eine Revision oder ein Zwischenstand wird bei der Auswahl nach der ID verglichen. Endet ein Vergleich vorzeitig, sagt das
Fenster, dass die Liste nicht vollständig ist.

Bei einem Projekt in einem Projektordner nennt `list_deletions` (Befehlszeile, MCP) aus dem
Verlauf des Ordners, wer die Objekte gelöscht hat, die eine Revision oder ein Zwischenstand noch
hat, und wann.
Das Fenster Vergleichen zeigt dasselbe neben jedem gelöschten Objekt, sobald die Änderungen gespeichert sind.
Ist ein Teil des Verlaufs beschädigt, sagt das Fenster, dass die Namen unsicher sind.

Beim Vergleich mit einer Projektdatei bietet das Fenster *Projekt der Datei prüfen*: Es prüft dieses Projekt wie
`verify_incoming`, mit dem geöffneten Projekt als Referenz und ohne eines der beiden zu ändern.
Haben die Projekte keine ID gemeinsam, werden die Prüfmeldungen nicht verglichen, sondern alle des Projekts der Datei gelistet.

## Kommentierung: Kommentare und Redlining

Kommentare an einer Seitenposition mit Status (offen, in
Arbeit, erledigt, abgelehnt), Autor, Datum und Antworten; Redline- (zu ändern) und
Greenline-Markierungen (geändert wie gebaut) als Linie, Rechteck, Revisionswolke oder
Text. Sie werden auf einer eigenen Ebene gezeichnet (auf dem Bildschirm sichtbar, nicht
in Exporten), in der Registerkarte *Kommentare* des Navigators aufgelistet und können
auch auf freigegebenen Seiten und auf Seiten angebracht werden, die ein anderer
Benutzer gesperrt hat. Auf dem Projektserver werden sie Datensatz für Datensatz ohne
Sperren zusammengeführt.
**PDF-Kommentare**, die ein Prüfer in einem PDF-Export angebracht hat (Acrobat oder ein
anderer Viewer: Notizen, Textfelder, Hervorhebungen, Formen, Antworten), werden in die
Kommentarebene importiert (*Kommentare › PDF-Kommentare importieren…*, Befehl
`import_pdf_comments`); Rechtecke und Linien werden zusätzlich zu Redline-Markierungen,
bereits importierte Kommentare werden übersprungen. Ein Kommentar kommt auf die Seite, auf der er
gemacht wurde, auch wenn nur einige Seiten exportiert oder Seiten seither verschoben wurden.

Der Name an Kommentaren, Antworten, Markierungen, Freigaben und neuen Revisionen, der
auch mit den Freigebenden verglichen wird, ist ein Name, den der Projektserver kennt
(der Benutzer des geöffneten gemeinsamen Projekts, auch bei abgelaufener Anmeldung,
der Aufrufer, den ein Server hinter Cloudflare Access nennt, der angemeldete Benutzer,
ein für den Server eingegebener Benutzername); ohne ihn der Name aus *Einstellungen ›
Allgemein* (auch Ersteller eines neuen Projekts), sonst der Name des Kontos dieses
Computers oder der Ersteller des Projekts. Ein dort gesetzter Name ändert den Namen,
mit dem Freigaben geprüft werden.

## Änderungsanträge

Anträge von innerhalb oder außerhalb des Projekts (Nummer, Titel,
Beschreibung, Antragsteller, Herkunft, Priorität, Status, betroffene Seiten und
Betriebsmittel, umsetzende Revision) mit verknüpften Kommentaren (*Projektdaten ›
Änderungsanträge…*). Austausch mit anderen Systemen als CSV
(`Number;Title;Description;Requester;Origin;Date;Priority;
Status;Pages;Devices;Revision`) oder JSON; der Import aktualisiert Anträge mit
bekannter Nummer.

## Projektzweige

*Projektzweige* (neben *Vergleichen und Zwischenstände*) hält Änderungen von einem Projektordner getrennt, bis sie geprüft sind: *Neuer
Zweig* erzeugt einen Zweig des Projekts, wie es ist, *Anzeigen* bearbeitet ihn, während das Projekt unverändert wartet,
*Änderungen prüfen* zeigt den Zweig und listet im Vergleich, was er seit seinem Beginn geändert hat, und zurück im
Projekt übernimmt *Zusammenführen* seine Änderungen als ein Rückgängig-Schritt ins Projekt, nach denselben Regeln wie der Merge-Treiber von git. Wo Zweig
und Projekt denselben Wert geändert haben, hält das Zusammenführen an und listet die Dateien: Wählen Sie je Datei *Die
des Projekts behalten* oder *Die des Zweigs übernehmen* und führen Sie erneut zusammen. Ein Zweig behält nach dem
Zusammenführen seinen Beginn: Ihn ein zweites Mal zusammenzuführen bringt zurück, was das Projekt seitdem geändert oder
entfernt hat, deshalb wird vorher gefragt; für weitere Arbeit erzeugen Sie einen neuen Zweig. Titel und Statusleiste
nennen den angezeigten Zweig. Zweige liegen in `branches/`
des Ordners, nicht in git; die Kommandozeile und MCP haben dieselben Funktionen (`branch_create` und die anderen), und
ein KI-Agent kann auf einem eigenen Zweig gehalten werden (`OPENECRAFT_MCP_BRANCH`).

*Projektänderungen übernehmen* bringt am angezeigten Zweig als ein Rückgängig-Schritt des Zweigs hinein, was das Projekt seitdem
geändert hat. Wo beide denselben Wert geändert haben, listet es die Dateien wie das Zusammenführen; wählen Sie je Datei eine Seite,
dann *Mit diesen Seiten übernehmen*. Der Zweig geht danach vom Projekt aus, wie es jetzt ist: *Änderungen prüfen* zeigt nur seine
eigenen Änderungen, und was entschieden ist, fragt weder die nächste Übernahme noch das Zusammenführen erneut. Das Projekt
wird übernommen, wie sein Ordner es enthält, ohne das, was ein anderes Programm dort noch nicht gespeichert hat. Ein Zweig, der
schon zusammengeführt wurde, übernimmt keine Projektänderungen, weil seine Arbeit sonst verloren ginge, wenn das Zusammenführen
rückgängig gemacht wird: Erzeugen Sie einen neuen Zweig, oder machen Sie zuerst das Zusammenführen rückgängig.
Das reicht nicht, wenn das Projekt selbst einen Wert geändert hat, den auch der Zweig geändert hat: Erzeugen Sie dann einen neuen
Zweig.

**Ein Zweig eines Arbeitsabschnitts** gibt einen Teil des Projekts an eine Person: Wählen Sie den Abschnitt neben dem Namen des
neuen Zweigs (*Ganzes Projekt* beschränkt nichts). Der Zweig darf nur diesen Abschnitt ändern, und das Projekt lässt den
Abschnitt, wie er ist, bis der Zweig zusammengeführt ist; beide lehnen jede andere Änderung mit dem Grund ab.

- **Die Objekte stehen fest**, sobald der Zweig erzeugt ist: die Seiten, Betriebsmittel und Kabel, die der Abschnitt dann
  enthält, ohne die Auswertungsseiten. Den Abschnitt im Projekt zu ändern oder zu löschen ändert für den Zweig nichts. Neue
  Seiten, Betriebsmittel und Kabel muss der Filter, wie er war, auswählen, oder sie liegen auf einer Seite des Zweigs.
- **Über die Grenze:** Auf einer Seite des Abschnitts darf alles Gezeichnete verschoben und verbunden werden, auch der Kontakt
  eines Betriebsmittels außerhalb; ein solches wird dort aber nicht hinzugefügt, gelöscht oder umbenannt. Das Umbenennen
  eines Betriebsmittels des Abschnitts erreicht seine Symbole auf den Seiten außerhalb.
- **Was nicht geändert werden darf, ist gezeigt,** bevor eine Änderung abgelehnt wird: Eine Seite außerhalb des Abschnitts auf dem
  Zweig oder eine Seite des gehaltenen Abschnitts im Projekt hat 🔒 auf ihrer Registerkarte und in der Seitenliste und ist
  schreibgeschützt, und die Seite und ihre *Eigenschaften* nennen den Abschnitt, im Projekt auch den Zweig, der ihn hält. Auf
  einer solchen Seite bleiben die Texte eines Betriebsmittels, das sich noch ändern darf, in *Eigenschaften* bearbeitbar; auf
  einer Seite ohne Markierung nennen *Eigenschaften* das Betriebsmittel, das bleiben muss.
- **Die Listen neben den Seiten** markieren dasselbe mit 🔒 und dem Grund: ein Betriebsmittel, ein Kabel oder eine Zeile von
  *In Tabelle bearbeiten*, von denen etwas bleiben muss, wobei die Befehle und Zellen gesperrt sind, die abgelehnt würden, und auf
  einem Zweig oder mit Rechten an einem Abschnitt die Artikel des Projekts und den Schaltschrankaufbau als Ganzes. *Füllen* und
  *Ersetzen* in der Tabelle und ein Ersetzen von Symbolen im ganzen Projekt lassen aus, was bleiben muss, und nennen vorher Anzahl
  und Grund; ebenso eine in eine Tabelle eingelesene CSV- oder Excel-Datei, *In das Projekt kopieren und alle N Platzierungen
  bearbeiten* und eine Aktualisierung von Makrokästen.
- **Klemmenleisten, Stecker, SPS und Nicht platziert** sperren mit dem Grund, was abgelehnt würde: die Brücken und Einstellungen einer
  Leiste, eine Klemme oder einen Stift, die nicht verschoben werden dürfen, eine Karte, ihr Startbyte und ihre Punkte. Die
  Potenziale, die SPS-Hardware und die Symbole des Projekts sind auf einem Zweig und mit Rechten an einem Abschnitt als Ganzes
  schreibgeschützt.
- **Änderungen des Projekts seitdem** erreichen den Zweig mit *Projektänderungen übernehmen*: Was außerhalb des Abschnitts liegt,
  wird übernommen, wie es ist, was darin liegt, wird zusammengeführt. Der Zweig behält seine Objekte und die, die er erzeugt hat.
  Was das Projekt dem Abschnitt inzwischen hinzugefügt hat, bleibt auf dem Zweig schreibgeschützt, weil das Projekt es nicht
  hält, und neue Objekte folgen dem Filter, wie das Projekt ihn jetzt hat.
- **Kennzeichen und Nummern:** Automatische Kennzeichen zählen vom Projekt weiter, wie es beim Erzeugen des Zweigs war. Hat das
  Projekt inzwischen einem eigenen Betriebsmittel dasselbe Kennzeichen gegeben, nennen es das Zusammenführen und *Projektänderungen übernehmen*: Benennen Sie eines
  der beiden um.
- **Daten des ganzen Projekts** (Artikel, Formulare, Einstellungen, Schaltschrankaufbau, Kommentare) werden auf dem Zweig
  abgelehnt: Nehmen Sie einen neuen Artikel ins Projekt auf und übernehmen Sie dann die Projektänderungen. Auswertungsseiten folgen nach dem
  Zusammenführen wieder.
- **Zwei Zweige** können keine Abschnitte halten, die ein Objekt gemeinsam haben. Ein Zweig des ganzen Projekts darf einen
  gehaltenen Abschnitt ändern, führt eine solche Änderung aber erst zusammen, wenn der Abschnitt zurückgegeben ist.
- *Abschnitt freigeben* gibt den Abschnitt ohne Zusammenführen zurück. Der Zweig bleibt und lässt sich weiter zusammenführen, mit
  Konflikten, wo beide Seiten einen Wert geändert haben, solange kein anderer Zweig den Abschnitt hält. Auch das Verwerfen des
  Zweigs gibt ihn frei.
- Das Zusammenführen und die Rückgabe des Abschnitts sind ein Rückgängig-Schritt.

## Git

*Git* (neben *Projektzweige*, nur Desktop) zeigt den Zustand des git-Repositorys, in dem ein Projektordner oder
aufgeteiltes Projekt liegt: seinen Zweig, wie viele Commits er vor und hinter seinem Upstream-Branch liegt (Stand des
letzten Fetch), einen laufenden Merge oder Rebase und die Änderungen seit dem letzten Commit nach Seite und Objekt statt
nach Dateien. Ein Klick auf ein Objekt führt zu ihm, ein Klick auf seine geänderten Eigenschaften zeigt die alten und die
neuen Werte im Vergleich, und *Mit dem letzten Commit vergleichen* zeigt dort alle. Das Fenster liest den Zustand nach
jedem Schreiben des Ordners neu, wenn der Editor den Fokus erhält und mit *Aktualisieren*. Das Lesen
ändert nichts.

*Seitenbilder* im Fenster vergleicht zwei Commits oder Zweige: Wählen oder tippen Sie die beiden Revisionen unter *Vorher*
und *Nachher* und klicken Sie auf *Vergleichen*. Die Liste nennt die Seiten, die anders aussehen, auch durch die Änderung
eines Geräts oder eines Schriftfelds, und die neuen und die entfernten. Ein Klick auf eine zeigt sie vorher und nachher
nebeneinander: Das Mausrad zoomt, und Ziehen verschiebt beide Bilder gemeinsam. Verglichen werden die beiden Zustände, wie
sie committet wurden; nicht committete Änderungen sind nicht dabei. *Abbrechen* beendet einen langen Vergleich.

*Verlauf* im Fenster listet die Änderungen einer Seite oder eines Betriebsmittels auf, die neueste zuerst, mit Zeit und Autor,
unter dem Commit, der sie gebracht hat: die des im Editor gewählten Betriebsmittels, sonst der dort gezeigten Seite. *Auswahl
übernehmen* wechselt zu dem, was jetzt gewählt ist, und *Wählen* bietet jede Seite und jedes Betriebsmittel an, auch die
seither entfernten. Zu einem Betriebsmittel gehören die Änderungen an seinen Daten, seinem Namen und allen seinen Funktionen,
auf welcher Seite und unter welchem Kennzeichen auch immer. Ein Klick auf einen Commit öffnet *Seitenbilder* mit ihm und dem
Commit davor. Eine nicht committete Änderung steht unter *Noch in keinem Commit*. Die Liste kommt aus dem Ordner `history/` des
Projekts: Was gezeichnet wurde, bevor der Ordner einen hatte, oder was eine Bereinigung entfernt hat, fehlt darin, und eine
Änderung an einer Tabelle des Projekts (Kabel, Klemmenleisten, SPS-Karten, Schaltschrankaufbau) steht nicht beim Betriebsmittel.
In einem Klon ohne alle Commits sagt das Fenster, wo es den Commit nicht bestimmen kann; geholt wird nichts. Ohne
git-Repository werden die Änderungen ohne Commits aufgelistet.

*Repository einrichten* im Fenster (oder *Git einrichten* neben *Git*, das es anzeigt) legt im Ordner des Projekts ein
Repository an, wo keines ist, und registriert darin, was OpenECraft braucht: den Merge-Treiber, lange Pfade unter Windows,
einen Hook, der jeden Merge prüft (`post-merge`), und einen, der vor einem Commit die letzten Änderungen des Editors in die
Dateien schreibt (`pre-commit`). Ein schon vorhandener Hook bleibt erhalten, und das Fenster zeigt die Zeile, die in ihn
gehört. Mit dem Haken für den GitHub-Workflow schreibt es auch `.github/workflows/openecraft.yml`, der das Projekt bei
jedem Pull Request prüft. Es wird nichts committet, und ein erneuter Lauf ändert nichts.

*Committen* im Fenster (oder *In git committen* neben *Git*) committet die Änderungen des Projekts mit einer Nachricht, die
aus ihnen vorgeschlagen wird und die Sie ändern können. Dateien, die nicht zum Projekt gehören, haben in der Liste einen
Haken und kommen nur mit ihm in den Commit; `.gitattributes`, `.gitignore` und der Workflow sind von Anfang an angehakt. Was
mit git vorgemerkt wurde und nicht angehakt ist, bleibt vorgemerkt. Zuerst werden die letzten Änderungen des Editors in die
Dateien geschrieben und die Dateien geprüft wie mit `check_files`: Eine fehlerhafte verhindert den Commit. Lehnt ein Hook ihn
ab, wird seine Meldung angezeigt, und nichts geht verloren. Sie können währenddessen weiterarbeiten; was Sie dann ändern,
bleibt für den nächsten Commit. *Abbrechen* beendet einen Hook, der nicht endet. Kennt git noch keinen Namen und keine
E-Mail-Adresse, fragt das Fenster danach und speichert sie in den Einstellungen dieses Repositorys. Während eines Merges oder
Rebase und ohne Zweig committet das Fenster nichts und sagt, warum. Es wird nichts gesendet.

*Fetch*, *Pull* und *Push* im Fenster (oder *Pull und Push* neben *Git*) tauschen die Commits des Zweigs mit seinem Remote aus.
*Fetch* ändert keine Datei: Danach zeigt das Fenster, wie weit der Zweig zurückliegt. *Pull* führt die Commits des
Upstream-Branches zusammen und macht nie einen Rebase; committen Sie zuerst Ihre eigenen Änderungen, denn ein Pull mit nicht
committeten Änderungen wird abgelehnt. Haben beide Seiten Commits, prüft das Fenster sie zuerst wie `merge_check` und zeigt,
was beide geändert haben: Machen Sie mit *Trotzdem zusammenführen* weiter, oder lassen Sie mit *Abbrechen* alles, wie es ist.
Verwenden zwei Arbeitskopien eine Clientnummer, behebt das *Dieser Arbeitskopie eine neue Nummer geben*; committen Sie das,
dann machen Sie den Pull noch einmal. Arbeiten Sie während eines Pulls weiter: Ihre Änderungen werden auf den neuen Dateien
wiederholt. *Push* ersetzt nie Commits anderer: Hat das Remote welche, die Ihnen fehlen, bietet das Fenster den Pull an. Der
erste Push eines Zweigs legt seinen Upstream-Branch fest, und bei mehreren Remotes wählen Sie eines. git meldet sich an wie
sonst auf diesem Computer (Credential Helper, SSH-Agent); nichts fragt in einem Terminal, und *Abbrechen* beendet einen
Server, der nicht antwortet.
Hat ein Repository noch kein Remote, legen Sie bei GitHub oder auf einem anderen Server ein leeres an, geben Sie dessen Adresse
im Fenster ein und klicken Sie auf *Remote hinzufügen*. *Adresse ändern* berichtigt sie, bis etwas gepusht oder geholt wurde;
danach hilft `git remote set-url`.

Ein Merge mit Konflikten bleibt im Gang: Das Fenster listet die Dateien, die vorerst die Seite Ihres Zweigs behalten, und Ihre
Änderungen werden aufbewahrt, aber nicht in die Dateien geschrieben. Für jeden Wert, den beide
Seiten geändert haben, zeigt es das Objekt, die Eigenschaft, den Wert davor und die beider Zweige: Wählen Sie jeweils eine Seite,
dann schreibt *Merge abschließen* die Dateien, prüft das Projekt und macht den Commit. Was nur eine Seite geändert hat, wird ohne
Frage zusammengeführt. Bei einer Seite oder einem Objekt, das der eine Zweig gelöscht und der andere geändert hat, wählen Sie, ob es
bleibt: Seine Eigenschaftswerte, die Daten seines Betriebsmittels und seine Struktur kommen mit ihm zurück. Haben beide Seiten ein Kennzeichen oder eine Nummer verschiedenen Objekten gegeben, zeigt das Fenster zuerst, was
daraus wird oder warum es bleibt. Eine Datei, die nicht zum Projekt gehört, bleibt git überlassen (`git add`) und muss zuerst gelöst
werden; die gewählten Seiten bleiben. Ein Hook, der den Commit ablehnt, ändert nichts, und Ihre Wahl bleibt. *Merge zurücknehmen* setzt die Dateien und den Zweig
auf den Stand davor zurück, auch nach einer Wahl; oder schließen Sie den Merge mit git ab, und Ihre Änderungen kommen in den nächsten
Commit. Auch ein Projekt, das Sie während eines Merge öffnen, hält Ihre Änderungen zurück; eines mit Konfliktmarken von git in den Dateien
lässt sich aber nicht öffnen: Nehmen Sie diesen Merge mit `git merge --abort` zurück. Ein Merge, der außerhalb des Fensters gestartet
wurde, während das Projekt offen ist, hält nichts zurück. Ein Rebase oder Cherry-Pick bleibt git überlassen. Bei einem geteilten Projekt geht der Pull genauso; hat ein
anderes Programm den Projektordner geöffnet, machen Sie den Pull dort. Ein Pull, der Dateien eines anderen im Editor
geöffneten Projekts ändert, wird abgelehnt: Schließen Sie zuerst dieses Projekt.

*Zweige des Repositorys* im Fenster (oder *Git-Zweige* neben *Git*) listet die git-Zweige. *Zweig erzeugen* legt einen vom
ausgecheckten Commit an und nimmt Ihre Änderungen mit. *Dorthin wechseln* zeigt das Projekt, wie der andere Zweig es hat, mit den
Rückgängig-Schritten jenes Zweigs. Committen Sie Ihre Änderungen zuerst: Mit nicht committeten Änderungen wird der Wechsel
abgelehnt und bietet *Zuerst committen* an. Ein Zweig, den nur das Remote hat, wird auf diesem Computer angelegt; einer, der in
einem anderen Arbeitsverzeichnis ausgecheckt ist, bleibt dort. Was Sie bearbeiten, während git arbeitet, wird auf dem neuen Zweig
wiederholt. Der Wechsel wird auch abgelehnt, wenn der andere Zweig das Projekt nicht am selben Ort hat, wenn er Dateien eines
anderen im Editor geöffneten Projekts ändert oder solange ein anderes
Programm am Projekt arbeitet. *Löschen* entfernt nur einen Zweig, dessen Commits zusammengeführt sind, und lässt den beim Remote.

*Arbeitsverzeichnisse für Agenten* im Fenster gibt einem KI-Agenten einen Zweig in einem eigenen Ordner, während Ihr Projekt
geöffnet bleibt, wie es ist. *Arbeitsverzeichnis erstellen* legt den Zweig vom ausgecheckten Commit in einem neuen Ordner neben dem
Repository an; nicht committete Änderungen bleiben bei Ihnen. *Ordner kopieren* kopiert den Ordner des Projekts dort: Geben Sie ihn
dem MCP-Server des Agenten als `OPENECRAFT_MCP_ROOT` ([Kommandozeile](../command-line.md)). Jedes Arbeitsverzeichnis legt seine
Objekte unter einer eigenen Client-Nummer an, sodass beim Zusammenführen des Zweigs nichts doppelt nummeriert ist. *Entfernen*
löscht den Ordner und behält den Zweig und wird abgelehnt, solange der Ordner nicht committete Änderungen, nicht in die Dateien
geschriebene Bearbeitungen oder von git ignorierte Dateien hat oder ein Programm das Projekt dort geöffnet hat.
Ein geteiltes Projekt hat keine Sperre: Ob ein anderes Programm dort eines geöffnet hat, lässt sich nicht feststellen; schließen
Sie es dort zuerst.

*Git-Repository klonen…* unter *Datei › Projekt öffnen* (nur Desktop) holt das Projekt eines Repositorys auf diesen Computer: Geben
Sie seine Adresse an, den Ordner, in den es kommt, und, wenn Sie möchten, einen anderen Namen für den neuen Ordner. Die Adresse
beginnt mit `https://` oder `ssh://` oder lautet `user@server:path`; eine mit Passwort wird abgelehnt, denn git meldet sich an wie
sonst auch. In einen schon vorhandenen Ordner wird nie geschrieben, und ein Klon, der fehlschlägt oder den Sie mit *Abbrechen*
beenden, hinterlässt nichts. Das Projekt im Klon wird geöffnet, auch eines in einem Unterordner; bei mehreren wählen Sie, und ohne
Projekt bleibt der Ordner, wie er ist. Nichts, was das Repository mitbringt, wird ausgeführt, und Submodule werden nicht geholt.
Das Fenster Git bietet danach *Repository einrichten* an, denn Merge-Treiber und Hooks gehören zu jedem Computer.

*Pull Request bei GitHub* im Fenster (oder *Pull Request* neben *Git*) zeigt den offenen Pull Request des Zweigs mit seinen
Prüfungen und der Liste der geänderten Seiten, die der GitHub-Workflow des Projekts schreibt, mit Links zu GitHub. Gibt es keinen,
geben Sie einen Titel, einen Text und den Zweig an, in den zusammengeführt wird, und *Pull Request erstellen* erstellt ihn. Ein
Zweig, der noch nicht bei GitHub ist oder dem dort Commits fehlen, braucht zuerst *Zweig pushen*: Von selbst wird nichts gesendet.
Commits, die nur GitHub hat, brauchen zuerst einen Pull.
Auf dem Standardzweig verlangt das Fenster einen eigenen Zweig, und aus einem Fork geht der Pull Request an das Repository, aus dem
der Fork entstand. Dafür dient `gh`, das Kommandozeilenprogramm von GitHub, mit seiner eigenen Anmeldung (`gh auth login`). Ohne es
pusht das Fenster den Zweig und öffnet die Seite von GitHub für den Pull Request. Bei einem anderen Server als github.com geht alles
außer dem Pull Request.

Das Fenster verwendet das auf dem Computer installierte git und sagt es, wenn keines da ist. Die Einstellungen und Hooks
eines Repositorys können Programme nennen, und ein Ordner von jemand anderem kann sie mitbringen. Das Fenster startet
keines davon, bevor Sie es erlauben: Es listet sie vor der Einrichtung und vor einem Commit auf, und statt des Zustands dort, wo git eines
bräuchte, um die Änderungen zu lesen (einen Filter). Auch ein Remote in einem Ordner, etwa einem freigegebenen, wird
aufgelistet: git führt dessen Hooks auf Ihrem Computer aus. *Diese Programme erlauben* wird auf diesem Computer für dieses
Repository gespeichert, und Sie werden erneut gefragt, wenn sie sich ändern. Liegen die Hooks unter den Dateien des
Repositorys und bringt ein Pull andere, fragt das Fenster, bevor einer davon läuft, und übernimmt nichts, bis Sie sie erlauben. Derselbe Zustand für
Skripte und KI-Agenten: `git_status` ([Kommandozeile](../command-line.md)).
