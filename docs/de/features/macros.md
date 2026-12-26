# Makros, Konfigurator und Bearbeiten in Tabellen

Wiederverwendung von Schaltungen als Makros mit Varianten und Platzhaltern, vom Konfigurator erzeugte Seiten und Massenänderungen in Tabellen und Tabellenkalkulationen.

## Makros

Eine Auswahl (Fenstermakro) oder eine ganze Seite (Seitenmakro) in einer
Makrobibliothek speichern (mit der Anwendung gespeichert, JSON-Import / -Export).
Fenstermakros werden mit der Maus platziert (Geistervorschau, Betriebsmittel erhalten
neue Kennzeichen), Seitenmakros fügen eine Seite ein.
Kopierte Makros führen eigene Symboldefinitionen, Betriebsmittelzuordnungen und
referenzierte Katalogartikel mit, für ihre Klemmen, Steckerstifte und SPS-Punkte
auch die Reihenfolge, Brücken und Ebenen der Klemmenleiste, die Reihenfolge der Stifte
und die SPS-Karte mit ihrer Station. Eingefügte Klemmen und Stifte erhalten die
nächsten freien Nummern in dieser Reihenfolge, ein Stecker, den das Projekt schon hat,
ein neues Kennzeichen, ein SPS-Punkt auf einer Karte des Projekts deren nächste freie
Adresse, eine Karte, die dem Projekt fehlt, wird angelegt. Vorschauen lösen diese mitgeführten Definitionen vor
dem Einfügen auf. Das Einfügen
in ein anderes Projekt erhält vorhandene Katalogeinträge und lokale Symboländerungen.
Platzhalter wie `{MOTOR}` in Kennzeichen, Texten, Funktionstexten und Bezeichnungen
werden beim Einfügen aus **Wertesätzen** gefüllt. **Varianten**: Ein Makro kann dieselbe
Funktion in mehreren Ausführungen enthalten (A, B, … – z. B. Direktanlauf und
Stern-Dreieck); eine
Auswahl unter dem Namen eines vorhandenen Makros mit einer anderen Variante speichern, die
Variante beim Einfügen wählen. **Makrokästen**: Platzierte Fenstermakros merken sich ihr
Makro, ihre Variante, Platzhalterwerte und Elemente (gestrichelter Rahmen auf dem
Bildschirm, *Ansicht › Makrokästen*);
*Makros › Makrokästen › Geänderte Makros aktualisieren* ersetzt den Inhalt der Kästen,
deren
Makro sich in der Bibliothek geändert hat, ein auf der Seite bearbeiteter Kasten wird in
die
Bibliothek zurückgespeichert (Befehl `list_macro_boxes`, Werkzeug `update_macro_boxes`).
Die Schaltfläche neben einem geänderten Kasten aktualisiert jede Platzierung nur dieses
Makros; der Befehl `update_macro` (Makro- oder Bibliotheks-JSON, `name`) und
`update_macro_boxes` mit `name` tun dasselbe als ein Rückgängig-Schritt und antworten mit
den geänderten Seiten (`pages`). Jede Platzierung behält ihre Betriebsmittelkennzeichen und
Platzhalterwerte.

**Das Fenster Makros** (*Ansicht › Fenster › Stammdaten › Makros*) enthält die
Makrobibliothek. **Filter …** findet Makros nach Namen; der Baum gruppiert sie nach ihrer
Kategorie, ein Ordner je Ebene (`Motors / Star-delta`), Makros ohne Kategorie unter
**(keine Kategorie)**. **Auswahl als Makro speichern…** und **Seite als Makro
speichern…** speichern aus der offenen Seite, **Bibliothek** exportiert die Bibliothek
als JSON und importiert Makros, und **Makrokästen (n)** listet die Makrokästen des
Projekts mit ihrem Zustand (aktuell, in der Bibliothek geändert, nicht in der
Bibliothek) und Schaltflächen, um einen zu zeigen, zu aktualisieren, zurückzuspeichern
oder zu entfernen. Die Karte des gewählten Makros bearbeitet seine **Kategorie**,
Beschreibung und, bei einem Seitenmakro, **Seitenbeschreibung**; **Variante** wählt die
gezeigte und eingefügte Variante (**Variante löschen** entfernt eine andere als die
erste). **Wertesätze** benennt Sätze von Platzhalterwerten, und **Einfügen mit** setzt
einen ein. **➕ Einfügen (in die Seite klicken)** platziert ein Fenstermakro mit der Maus,
**➕ Als neue Seite einfügen** fügt ein Seitenmakro nach der offenen Seite ein, und
**Makro löschen** entfernt das Makro aus der Bibliothek.

**3D-Makros** des Aufbauplans: eine aus einem 3D-Makro eingefügte Baugruppe merkt sich
das Makro. Wird ein 3D-Makro unter seinem Namen erneut gespeichert (*Als 3D-Makro
speichern…*) oder durch *Bibliothek abgleichen*
geändert (*Platzierte 3D-Makros aktualisieren*), erhält jede seiner Baugruppen im selben
Rückgängig-Schritt die neuen Elemente des Makros: jede bleibt an ihrem Platz auf ihrer
Fläche (auch von Hand verschoben), ihre Elemente behalten ihre IDs und platzierten
Betriebsmittel. Der Befehl `update_panel_macro` (`macro`) tut dasselbe und nennt die
Gehäuse; ebenso `save_panel_macro` mit `update` und `sync_library` mit
`update_placements`, ohne sie nennen sie die zu aktualisierenden Platzierungen
(`placements`, `panel_macros`).

**Kommandozeile und MCP**: `save_macro` speichert Elemente einer Seite (`ids`) oder die
ganze Seite als Makro oder weitere Variante (`variant`) eines Makros in einer
Makrobibliotheksdatei, mit den Projektdaten, die es verwendet, wie der Editor;
`list_macros` und `delete_macro` zeigen und entfernen Makros und Varianten der Datei.
`insert_library_macro` fügt das Makro `name` der Datei in seiner Variante (`variant`)
mit den Platzhalterwerten (`values`) ein: ein Fenstermakro wird bei `x` / `y` als
Makrokasten platziert, ein Seitenmakro wird eine neue Seite nach `page`. Ohne Datei
gibt `make_macro` ein Makro als JSON zurück, und `insert_macro` nimmt es oder eine
Bibliothek als Text.

**Darstellungsarten:** Ein Makro kann mehrpolige, einpolige, Montageplan- und
Vorplanungselemente enthalten. Auf einer Übersichtsseite platziert zeichnet es seine
einpoligen Elemente, auf einem Montageplan seine Elemente des Montageplans, in einem
Vorplanungssegment fügt es seine geplanten Betriebsmittel hinzu
(`insert_macro --segment`), auf jeder anderen Seite seine mehrpoligen Elemente.
`set_macro_representation` fügt eine Art aus Elementen einer Seite, Elementen eines
Montageplans oder den geplanten Betriebsmitteln eines Segments hinzu.
Ein Seitenmakro mit einer einpoligen Zeichnung wird eine Seite **Übersicht**, wenn es
nach einer Übersichtsseite eingefügt wird oder einpolig seine eigene Art ist; nach jeder
anderen Seite fügt es eine Schaltplanseite mit seinen mehrpoligen Elementen ein.

Im Fenster **Makros** nennt die Karte eines Makros seine **Darstellungsarten**.
**Mehrpolig aus der offenen Seite übernehmen** (auf einer Übersichtsseite einpolig, auf
einem Montageplan den Schaltschrankaufbau) fügt die Art aus der Auswahl hinzu, oder aus
der ganzen Seite, wenn nichts gewählt ist; **Vorplanung aus dem gewählten Segment
übernehmen** übernimmt die geplanten Betriebsmittel des im Fenster **Vorplanung**
gewählten Segments. Bei offenem Montageplan eingefügt öffnet das Makro den **Layoutbereich**
seines Gehäuses, und ein Klick platziert seine Elemente. Im Fenster **Vorplanung** fügt
**Makro einfügen** die geplanten Betriebsmittel eines Makros zum gewählten Segment hinzu.
Die eigene Zeichnung des Makros wird so nicht übernommen: Speichern Sie die Auswahl oder
die Seite als Makro mit demselben Namen, um sie in der genannten Variante zu ersetzen.
Auf der Kommandozeile nimmt `insert_library_macro` ein `segment` statt einer `page`, und
`list_macros` nennt die Darstellungsarten jedes Makros (`representations`).

## Konfigurator

**Konfigurator** (*Projektdaten › Konfigurator…*): Optionen mit ihren Auswahlwerten (z. B.
`STARTER` = DOL / SD) und Regeln, die ein Seitenmakro in einer Variante mit
Platzhalterwerten (`NAME=Pump; POWER={POWER}`) einfügen, wenn ihre Bedingung zutrifft
(`STARTER=DOL & LINE!=2`, `LINE=1|2`). *Seiten erzeugen* ersetzt die zuvor erzeugten
Seiten (in den Seiteneigenschaften markiert, abschalten, um eine zu behalten);
Optionswerte füllen
`{OPTION}`-Platzhalter; Probleme (unbekanntes Makro, unbekannte Variante oder Option)
halten es an.

## Bearbeiten in Tabellen

**Bearbeiten in Tabellen** (*Projektdaten › In Tabelle bearbeiten…*): Betriebsmittel
(Kennzeichen, Funktionstext,
Beschreibung, Artikel), Verbindungen (Verbindungsnummer, Farbe, Querschnitt, Kabel, Ader),
Klemmen (Leiste, Nummer, Funktionstext) und das Prüfprotokoll (die
Ergebnisse, eine Zeile je Stromkreis; seine Daten und die Besichtigung, eine Zeile je
Wert) als
Zeilen; filtern, Zellen direkt bearbeiten, eine
Spalte füllen oder in den gefilterten Zeilen suchen und ersetzen; CSV-Export / -Import
für Änderungen in einer
Tabellenkalkulation (Zeilen nach Schlüssel, nur geänderte Zellen werden übernommen);
Zeilen auf freigegebenen Seiten
bleiben unverändert. Das Umbenennen eines Betriebsmittels nimmt seine Leisten-, Stecker-
und SPS-Kartendaten mit.
Der Hin- und Rückweg funktioniert auch mit **Excel**-Dateien (`.xlsx`: exportieren,
ändern, importieren) und ohne den Editor: `table_get --table devices --path devices.xlsx`
schreibt eine Tabelle, `table_import` übernimmt die geänderte Datei (CSV oder Excel, am
Inhalt erkannt);
Berichtstabellen werden aus dem Fenster Berichte und mit `report
--format xlsx --path …` als Excel-Arbeitsmappen exportiert (fette, fixierte Kopfzeile mit
Filter, Zahlen als Zahlen,
Codes wie `007` als Text erhalten).
