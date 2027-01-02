# Makros, Konfigurator und Bearbeiten in Tabellen

Wiederverwendung von Schaltungen als Makros mit Varianten und Platzhaltern, vom Konfigurator erzeugte Seiten und Massenänderungen in Tabellen und Tabellenkalkulationen.

## Makros

Eine Auswahl oder eine ganze Seite in einer
Makrobibliothek speichern (mit der Anwendung gespeichert, JSON-Import / -Export).
Ein Makro einer Auswahl wird mit der Maus platziert (Geistervorschau, Betriebsmittel
erhalten neue Kennzeichen), das einer ganzen Seite fügt eine Seite ein.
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
Variante beim Einfügen wählen. **Makrokästen**: Platzierte Makros merken sich ihr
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
den geänderten Seiten (`pages`). Kästen, die ein Arbeitsabschnitt behält, bleiben, wie sie sind, und werden gezählt (`kept_by_working_sections`). Jede Platzierung behält ihre Betriebsmittelkennzeichen und
Platzhalterwerte.

**Das Fenster Makros** (*Ansicht › Fenster › Stammdaten › Makros*) enthält die
Makrobibliothek. **Filter …** findet Makros nach Namen; der Baum gruppiert sie nach ihrer
Kategorie, ein Ordner je Ebene (`Motors / Star-delta`), Makros ohne Kategorie unter
**(keine Kategorie)**. **Auswahl als Makro speichern…** und **Seite als Makro
speichern…** speichern aus der offenen Seite, **Bibliothek** exportiert die Bibliothek
als JSON und importiert Makros, auch DXF- und DWG-Zeichnungen, und **Makrokästen (n)** listet die Makrokästen des
Projekts mit ihrem Zustand (aktuell, in der Bibliothek geändert, nicht in der
Bibliothek) und Schaltflächen, um einen zu zeigen, zu aktualisieren, zurückzuspeichern
oder zu entfernen. Die Karte des gewählten Makros bearbeitet seine **Kategorie**,
Beschreibung und, bei einem Seitenmakro, **Seitenbeschreibung**; **Variante** wählt die
gezeigte und eingefügte Variante (**Variante löschen** entfernt eine andere als die
erste). **Wertesätze** benennt Sätze von Platzhalterwerten, und **Einfügen mit** setzt
einen ein. **➕ Einfügen (in die Seite klicken)** platziert ein Fenstermakro mit der Maus,
**➕ Als neue Seite einfügen** fügt ein Seitenmakro nach der offenen Seite ein, und
**Makro löschen** entfernt das Makro aus der Bibliothek.

**Objekte eines Makrokastens**: Ist auf der offenen Seite etwas ausgewählt, nimmt *Auswahl aufnehmen* in der Liste **Makrokästen (n)**
es in einen Kasten auf, und *Auswahl herausnehmen* gibt es frei; auf der Seite bewegt sich nichts. Das Objekt verlässt jeden
anderen Kasten, in dem es ist, außer einem um diesen Kasten herum, und ein Kasten wird nie leer. Ein herausgenommenes Objekt eines
Makros mit Parametern folgt dessen Werten nicht mehr und wird nicht als fehlend gemeldet. Was ein Kasten enthält, wählt *Anzeigen* aus, übernimmt das Zurückspeichern und ersetzt eine
Aktualisierung. Das Feld über der Liste filtert sie nach Makro, Seite oder Zustand. Befehle: `set_macro_box_items` (`macro_box`,
`add`, `release`) und `remove_macro_boxes` (`macro_box`, `name` oder `all`), das Kästen entfernt und ihre Elemente lässt, für ein
Projekt, das ohne sie weitergegeben werden soll.

**Baum der Makrokästen**: Die Liste **Makrokästen (n)** zeigt die Kästen *Nach Makro* oder *Nach Seite*, jede Ebene mit der Anzahl
ihrer Kästen. Die Schaltflächen unter dem Filter zeigen nur die eines Zustands: aktuell, in der Bibliothek geändert oder nicht in der
Bibliothek. Text im Filter öffnet die Ebenen, die ihn haben.

**Aktualisierungsschemata**: Ein Schema hält fest, welche Makrokästen eine Aktualisierung nimmt: die Namen von Makros und von Seiten, einer
pro Zeile, mit `*` für beliebige Zeichen und `?` für eines (Groß- und Kleinschreibung sind gleich), und *Nur Makros mit anderer Version*,
das die Kästen nimmt, deren Makro eine andere Version angibt als sie. Das in der Liste **Makrokästen (n)** gewählte Schema entscheidet,
was die Aktualisierung der geänderten Makros nimmt, und *Alle Makrokästen* aktualisiert jeden geänderten; die Schaltfläche neben einem
Kasten aktualisiert alle Kästen seines Makros, welches Schema auch gewählt ist. Was ein Schema auslässt, bleibt, wie es ist, und behält
seinen Zustand, und Namen, die nichts im Projekt hat, stehen darunter. Das Projekt behält ein Makro mit Parametern je Namen: Ein Schema,
das nur einige seiner Kästen nimmt, aktualisiert keinen davon und sagt es. *Neues Schema…* und *Schema bearbeiten…* öffnen den Bereich
*Schemata*. Die Schemata gehören dem Projekt und können aus einer Norm kommen. Befehle: `list_macro_update_schemes`,
`set_macro_update_scheme` (`name`, `macros`, `pages`, `new_version`, `remove`) und `scheme` von `update_macro` und `update_macro_boxes`.

**Daten eines Makros**: Die Karte eines Makros hat **Version**, **Quellprojekt** und **Quelle** (eine Zeichnungsnummer, ein Datenblatt). Ein
Makrokasten hält sie mit der Beschreibung seines Makros, sodass sie auch ohne die Bibliothek bekannt sind; die Liste **Makrokästen (n)**
zeigt die Version. Ein Kasten, dessen Makro eine andere Version hat, ist *in der Bibliothek geändert*: Die Aktualisierung schreibt die
neuen Daten und lässt die Elemente stehen, wenn der Inhalt derselbe ist. Ein Kasten ohne Version, wie alle, die platziert wurden, bevor das Makro
eine hatte, wird nicht allein wegen der Version gemeldet und erhält sie beim Aktualisieren oder Zurückspeichern. *Daten* in der Liste ändert
die eines Kastens: In einem Makroprojekt erhält sie das daraus generierte Makro, und das Zurückspeichern gibt das Eingegebene seinem Makro. Eine
Aktualisierung ersetzt das Eingegebene durch das, was das Makro angibt, und meldet es. Zwei Kästen eines Makros mit verschiedenen Versionen werden beim
Generieren abgelehnt. Befehle: `set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) und dieselben
Parameter von `define_macro_box`, `make_macro`, `define_macro` und `save_macro`.

**Einfügegriff**: Beim Speichern einer Auswahl als Makro nimmt *Mit einem Klick setzen* im Dialog *Als Makro speichern* den nächsten Klick in
die Seite als den Punkt, an dem das Makro beim Einfügen am Mauszeiger hängt; ohne ihn ist es die linke obere Ecke der Elemente. Der Griff
gehört zur Variante, bleibt beim Zurückspeichern eines Makrokastens erhalten und ist der Punkt, den `x` / `y` von `insert_macro` nennen.
Befehle: `handle_x` und `handle_y` (mm auf der Seite) von `make_macro` und `save_macro`. Der Dialog nimmt auch die Version, das Quellprojekt
(mit dem offenen Projekt ausgefüllt) und die Quelle.

**Makros mit mehreren Seiten**: Sind in der Seitenliste mehrere Seiten markiert, speichert *Seite als Makro speichern…* sie als ein Makro,
und *➕ Als neue Seiten einfügen* fügt alle in einem Rückgängig-Schritt nach der offenen Seite ein. Jede Seite behält ihre Struktur, ihre
Beschreibung und ob sie eine Übersichtsseite ist; ein Betriebsmittel, Kabel, eine Klemmenleiste oder ein Stecker auf mehreren von ihnen
bleibt eines und erhält ein neues Kennzeichen, wo das Projekt seines schon hat. Ein solches Makro ist für Zeichnungsseiten, hat keine
Parameter oder Komponenten und hinterlässt keinen Makrokasten, eine Aktualisierung erreicht seine Seiten also nicht. Konfigurationen,
Vorplanung und Darstellungsarten nehmen Makros mit einer Seite und melden das. Eine Version von OpenECraft, die diese Makros nicht kennt,
lehnt eine Bibliotheksdatei mit einem solchen ab. Befehle: `pages` von `make_macro` und `save_macro`.

**Makro aus einer Zeichnung**: *Makros importieren…* nimmt auch eine DXF- oder DWG-Datei. Ein Dialog zeigt die Größe der Zeichnung und
nimmt den Maßstab, die Breite oder die Höhe (1:1, solange nichts geändert wird); *Weiter* öffnet den Dialog *Als Makro speichern* mit dem
Dateinamen als Name und als Quelle, wo der Einfügegriff in mm ab der linken oberen Ecke der Zeichnung eingegeben wird. Das Makro enthält
die Grafiken und Texte, die *DXF / DWG als Seite importieren…* liest, auf den Ebenen der Zeichnung, Blöcke als Grafiken; beim Einfügen
kommen die Ebenen hinzu, die dem Projekt fehlen. Eine Datei wird ein Makro, nicht eines je Layout, und eine Zeichnung mit mehr als
50.000 Objekten wird abgelehnt. Auf der Kommandozeile
und über MCP:
`macro_from_drawing --macros macros.json --path pump.dwg --name Pump --handle_x 10 --handle_y 5` (auch `variant`, `category`,
`description`, `version`, `source_project`, `reference` und `scale`).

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
mit den Platzhalterwerten (`values`) ein: es wird bei `x` / `y` als Makrokasten
platziert oder, wenn es eine ganze Seite enthält, eine neue Seite nach `page`. Ohne Datei
gibt `make_macro` ein Makro als JSON zurück, und `insert_macro` nimmt es oder eine
Bibliothek als Text.

**Makroprojekte:** Ein Projekt mit der Projekteigenschaft **Makroprojekt** enthält
Makros zum Erzeugen. Jeder Makrokasten einer Zeichnungsseite ist ein Fenstermakro, jede
Seite mit der Seiteneigenschaft **Makro: Name** ein Seitenmakro; Makrokästen eines
Namens sind seine Varianten und Darstellungsarten (einpolig aus einem Makrokasten auf
einer Übersichtsseite oder mit `representation`). **Makros erzeugen**
(*Einfügen › Makros*) erzeugt sie alle in die Makrobibliothek; der Befehl
`generate_macros` gibt sie zurück, das Kommandozeilenwerkzeug `generate_macro_files`
(`folder`) schreibt eine Makrodatei je Makro, und `define_macro_box` macht Elemente
einer Seite zu einem Makrokasten (`ids`, `name`, `variant`, `representation`). Eine
zweimal definierte Variante oder Darstellungsart wird abgelehnt.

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

**Parameter**: ein Makro kann für eine ganze Familie von Komponenten stehen. Es hat dann
Parameter, die beim Einfügen gewählt werden, und die Kombinationen ihrer Werte, die es
gibt, jede mit ihrem Artikel. Eine Steckdose mit einem Auslass, oder mit drei und USB:

```json
{
  "parameters": [
    {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "3"]},
    {"name": "usb", "kind": "bool", "default": "false"}
  ],
  "combinations": [
    {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
    {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
  ],
  "bindings": [
    {"child": "x1", "property": "function.function_text", "value": "if(usb, \"With USB\", \"\")"}
  ]
}
```

Die Werte erreichen das Makro auf drei Wegen. Ein Symboleingang mit dem Namen eines
Parameters nimmt dessen Wert an, `outlets` zeichnet also die Auslässe des Symbols. Eine
Bindung schreibt eine Eigenschaft eines Symbols oder Texts (`child`, sein Schlüssel) mit
einem Ausdruck über die Parameter: `input.<name>`, `part`, `text` oder einen Schlüssel der
Eigenschaftsliste; ohne `child` wählt `variant` die Zeichnung. Der Artikel der Kombination
geht an das Betriebsmittel des Makros.

Werte ohne Kombination werden mit den vorhandenen abgelehnt, und ein Wert, den nur eine
Kombination offen lässt, folgt: drei Auslässe bringen USB mit. Ein Wertesatz des Makros ist
eine Voreinstellung. Die Felder unter *Einfügen mit* zeigen die Parameter vor den
Platzhaltern, und der Konfigurator gibt seine Werte ebenso weiter; die Vorplanung nimmt die Vorgaben. Der Befehl
`define_macro` (`macro`, mit `parameters`, `combinations`, `bindings`, `presets` und
`children`) prüft alles und gibt das Makro als JSON zurück, das als Makrobibliothek
geöffnet wird; eine über ein solches Makro gespeicherte Auswahl behält seine Parameter.
OpenECraft 0.1.7 und älter lassen sie beim Speichern der Bibliothek weg.

Das alles wird im Fenster Makros unter der Vorschau des gewählten Makros bearbeitet:
*Parameter hinzufügen*, *Kombination hinzufügen* und *Bindung hinzufügen*. Die Vorschau zeigt
das Makro mit den Werten unter *Einfügen mit*, und das Auge neben einer Kombination übernimmt
deren Werte dorthin. Eine leere Zelle einer Kombination lässt den Parameter frei. Was nicht
passt, steht unter *Parameter*, und das Makro wird damit nicht eingefügt. Ein neuer Name eines
Parameters gilt auch in den Kombinationen, Wertesätzen, Bindungen und Platzhaltern.

Das Projekt behält jedes Makro mit Parametern, das es verwendet, als Element der Art
`component_class` seiner Bibliothek: auch auf einem Rechner ohne die Makrobibliothek lassen
sich Kästen aktualisieren und zurückspeichern, und `sync_library` übernimmt ein
neueres aus einem anderen Projekt. Hat die Makrobibliothek eine andere Fassung eines solchen
Makros, gilt der Kasten als in der Bibliothek geändert; der Mauszeiger auf diesem Text zeigt
die Unterschiede, ebenso `update_macro` mit `dry_run` (`differences`), das nichts ändert. Die
Aktualisierung übernimmt die neue Fassung in das Projekt.
Das Projekt behält auch jedes Makro, das eine Konfiguration (unten) enthalten kann.

**Makros einer Norm**: Eine Norm des Projekts kann Fenster- und Seitenmakros enthalten, die
über ihren Namen gefunden werden, z. B. `motors/direct_on_line/3_kw`. Die erste Norm der
Liste, die den Namen hat, liefert das Makro, was auch immer die Makrobibliothek enthält; ohne
eine solche ist es das Makro der Bibliothek, dann die Kopie, die das Projekt behält. Der
Bereich Makros, das Einfügezentrum, der Konfigurator, die Vorplanung und die Befehle fügen es
alle so ein, und `insert_macro` mit `name` allein braucht keine Bibliothek. Nach einer
Änderung der Liste gelten die Kästen als in der Bibliothek geändert, und die Aktualisierung
gibt ihnen das Makro der Norm. Ein Kasten eines solchen Makros wird nicht in die Bibliothek
zurückgespeichert. `copy_library_item` (`kind` `component_class`) kopiert ein Makro mit
Parametern, das das Projekt behält, in eine Norm; der Abgleich mit der Stammbibliothek der
Norm bringt deren Makros. Kopiert wird die Kopie des Projekts, nicht das Makro der Makrobibliothek:
Ist dieses neuer, aktualisieren Sie zuerst die Kästen, sonst fallen sie auf das ältere zurück.
Ein Makro ohne Parameter behält ein Projekt nur für eine Konfiguration
(unten); jedes andere kommt nur als Datei in `library/<Norm>/component_class/` in eine Norm.
Die Makros, die eine Konfiguration enthält, werden in derselben Reihenfolge gefunden, und eines
aus einer Norm wird nicht daneben kopiert.

Ein platzierter Makrokasten behält die angegebenen Werte, und `set_macro_values` ändert sie an
Ort und Stelle, auch die Variante: Aus einer einfachen Steckdose wird eine dreifache mit USB,
die ihr Betriebsmittelkennzeichen, ihre Drähte und die von Hand geänderten Texte behält. Auch
eine aus einem Makro mit Parametern eingefügte Seite hat einen Makrokasten. Geschrieben
wird nur, was die Werte ändern, auch über eine Änderung von Hand, die die Antwort dann nennt.
Die Änderung wird abgelehnt, wenn ein Draht, der nicht zum Makro gehört, seinen Anschluss
verlöre; die Meldung nennt den Draht. Die Werte ändern sich nach dem Makro, aus dem der Kasten
platziert wurde, auch wenn eine Norm inzwischen ein anderes dieses Namens hat; hat das Projekt
dieses Makro nicht mehr, wird die Änderung abgelehnt, bis der Kasten aktualisiert ist. Auch die
Aktualisierung kann abgelehnt werden, wegen eines Drahts oder eines abgeschalteten Elements, und nennt
den Grund: Beheben Sie erst diesen, aktualisieren Sie dann und ändern Sie danach die Werte.
*Geänderte Makros aktualisieren* geht ebenso vor, wenn
sich das Makro ändert; ein Kasten, dessen Werte das Makro nicht mehr annimmt oder dessen
Drähte im Weg sind, bleibt unverändert und wird genannt. Eine Eingabe, die das Makro einem
Symbol vorgibt, wird am Makro geändert, nicht am Symbol. Die Prüfung *Werte platzierter Makros*
(`macro_values`) nennt Makros, deren Werte nicht mehr passen oder deren Symbole gelöscht wurden.

Das geht auch bei Makros, die nur Platzhalter haben. Das Projekt behält ein solches Makro nicht, seine Werte ändern sich
deshalb mit dem Makro der Makrobibliothek (`macro` des Befehls), solange es das ist, aus dem der Kasten platziert wurde; ein
*in der Bibliothek geändertes* wird zuerst aktualisiert. Auch ein **Wertesatz** lässt sich wählen (`preset`): Er tritt an die
Stelle der angegebenen Parameter, und ein Platzhalter, den er leer lässt oder nicht nennt, bleibt. Angeboten werden nur die Wertesätze, die
zur Variante und zu den Kombinationen passen, hier und unter *Einfügen mit*; der Mauszeiger auf *passen nicht* nennt die
übrigen mit dem Grund.

*Eigenschaften* zeigt diese Werte als Felder, wenn etwas von einem platzierten Makro ausgewählt
ist oder auf einer Seite aus einem Makro nichts. Angeboten werden nur Werte, für die es eine
Kombination gibt. Ein früher angegebener Wert, der nicht zum neuen passt, weicht: Drei
Steckdosen bringen USB mit, auch wenn USB ausgeschaltet war. Der Pfeil neben einem Feld nimmt
den angegebenen Wert zurück. Das *Einfügezentrum* listet die Voreinstellungen eines Makros
darunter auf und fügt das Makro mit ihren Werten ein.

**Komponenten**: Ein Makro kann andere Makros enthalten. Eine Pumpstation hat eine
Einspeisung, eine Seite je Pumpe und vielleicht eine Heizung:

```json
{
  "parameters": [
    {"name": "pumps", "kind": "number", "default": "2", "values": ["1", "2", "3", "4"]},
    {"name": "power", "kind": "number", "default": "4"},
    {"name": "heater", "kind": "bool", "default": "false"}
  ],
  "components": [
    {"key": "supply", "macro": "Supply"},
    {"key": "pump", "macro": "Pump feeder", "count": "pumps",
     "values": {"number": "index", "variant": "if(power > 5.5, \"SD\", \"DOL\")"},
     "structure": {"location": "join(\"\", \"P\", index)"}},
    {"key": "heater", "macro": "Heater", "enable": "heater"}
  ]
}
```

`count`, `enable`, `values` und `structure` (die Strukturkennzeichen `assignment`,
`function`, `installation`, `location`, `other` und `product`) sind Ausdrücke über die
Parameter des Makros; `index` ist die Nummer der Komponente, ab 1. Eine Komponente kennt nur
die Werte, die sie bekommt, und übernimmt Strukturkennzeichen, die sie nicht setzt, vom
Makro um sie herum. `macro` kann auch `{name}` sein, die Wahl eines Parameters der Art `macro`,
der die möglichen Makros auflistet. Eine Komponente ist ein Makro einer ganzen Seite oder ein Makro ohne
Zeichnung, das nur andere enthält.

`define_macro` nimmt auch die `components` an. Geben Sie ihm die Bibliothek mit deren Makros;
es lehnt unbekannte Makros und Parameter ab und ein Makro, das sich selbst enthält, auch über
andere. `show_component_tree` (`macro`, `name`, `values`) listet auf, was das Makro mit
diesen Werten enthält: jede Komponente mit Pfad (`pump[2]`), Makro, Werten,
Strukturkennzeichen und Zustand. Eine, deren Regel fehlschlägt, ist ein `error` mit dem
Grund, und die anderen werden trotzdem aufgelöst; ein Makro mit mehr als 1.000 Komponenten
wird abgelehnt. Einfügen fügt die eigene Zeichnung des Makros ohne die Komponenten ein.

Eine **Konfiguration** ist ein solches Makro mit seinen Werten, im Projekt gespeichert.
`create_config_instance` (`name`, `macro`, `library`, `values`, `structure`, `section`) legt
eine an und speichert jedes Makro, das sie enthalten kann, im Projekt, auch die, die ein
anderer Wert wählen würde; so wird sie auch auf einem Rechner ohne die Makrobibliothek
aufgelöst. `structure` gibt die Strukturkennzeichen um alle Komponenten an.
`set_config_values` ändert Werte, Strukturkennzeichen und den Abschnitt; Werte werden wie
beim Einfügen eines Makros geprüft. `pin_component` legt eine Komponente unabhängig von
ihrer Regel fest: `on`, `off` (mit allem darunter) oder `detached` (die Seite gehört Ihnen).
`list_config_instances` listet die Konfigurationen mit ihren Fehlern auf,
`show_component_tree` mit `instance` zeigt eine vollständig, und `delete_config_instance`
löscht sie. `update_macro` übernimmt eine neuere Fassung eines ihrer Makros in das Projekt.
Die Prüfung der Projektdaten nennt ein fehlendes Makro, eine festgelegte Komponente, die es
nicht mehr gibt, und eine Seite, deren Konfiguration nicht mehr existiert.

`generate_configuration` (`instance`) fügt für jede Komponente, deren Makro eine Seite ist,
eine Seite ein, in ihrer Reihenfolge, mit ihren Strukturkennzeichen und im Abschnitt der
Konfiguration. Nach einer Änderung lässt ein weiterer Lauf die Seiten folgen, als ein
Rückgängig-Schritt: Er fügt ein, was fehlt, ändert eine Seite, deren Werte, Makro oder
Strukturkennzeichen sich geändert haben, an Ort und Stelle, mit ihren Kennzeichen und den
Drähten, die woandershin führen, und löscht eine Seite, deren Komponente weg oder
ausgeschaltet ist, mit den Betriebsmitteln und Kabeln, die nur sie hatte. Was Sie auf eine
Seite gezeichnet haben, bleibt bei einer Änderung. Ein Symbol, ein Text oder die
Seitenbeschreibung, die Sie geändert oder gelöscht haben, bleibt so, während der Rest der Seite
folgt, und jeder Lauf listet es auf. Eine Seite bleibt als Ganzes, wie sie ist, und wird mit dem
Grund aufgelistet, wenn Sie einen Draht, eine Grafik oder die Zugehörigkeit eines Symbols zu
seinem Betriebsmittel geändert haben, wenn die neue Zeichnung ein geändertes Symbol oder einen
geänderten Text nicht hat oder anders verbinden würde, wenn sie freigegeben oder durch eine
Projektoption ausgeschaltet ist, wenn ein verdrahteter Anschluss wegfiele oder wenn sie gelöscht
würde und etwas enthält, das Sie gezeichnet oder geändert haben. Mit `dry_run` listet der Befehl
nur auf, was ein Lauf tun würde.

Über jeden Eintrag der Liste entscheiden Sie. `replace` von `generate_configuration` nennt, was
wieder wie erzeugt sein soll: IDs von Seiten, Symbolen und Texten oder die Einträge, wie sie
aufgelistet sind. Der Lauf überschreibt dann Ihre Änderungen und listet in `replaced` auf, was
da war; eine als Ganzes genannte Seite bekommt alles zurück, was auf ihr geändert wurde, auch
Drähte und Grafiken, und eine, deren Komponente weg ist, wird mit dem gelöscht, was Sie darauf
gezeichnet haben, außer sie hat auch Kommentare, Referenzzeichnungen oder etwas, das Sie aus dem
Erzeugten herausgenommen haben. Eine freigegebene Seite und eine, auf der ein von Ihnen gezeichneter Draht
seinen Anschluss verlöre, bleiben trotzdem und werden mit dem Grund aufgelistet.
`detach_generated` (`objects`, ebenso genannt) tut das Gegenteil: Ein Symbol, ein Text, eine
Beschreibung oder eine Seite gehört von da an Ihnen, und kein Lauf listet, ändert oder zeichnet
sie wieder. Die Komponente einer solchen Seite wird auf `detached` festgelegt.

Der Prüflauf *Seiten der Konfigurationen* findet Konfigurationen
mit veralteten Seiten und fehlerhafte Regeln.
Nummerieren ist keine solche Änderung, und von Ihnen geänderte Strukturkennzeichen bleiben,
während der Rest folgt. Auch Daten eines Betriebsmittels oder Kabels, die Sie geändert haben,
bleiben. Eine fehlerhafte Komponente wird aufgelistet, die anderen werden erzeugt.
Eine gelöschte Seite kommt mit dem nächsten Lauf wieder; legen Sie ihre Komponente auf `off`
fest, um sie wegzulassen. `made_by` gibt die Konfiguration und den Pfad der Komponente einer
solchen Seite, ihrer Elemente und ihrer Betriebsmittel an. `delete_config_instance` braucht
`pages`, wenn es erzeugte Seiten gibt: `keep` macht sie zu eigenen Seiten, `delete` löscht sie
außer denen von Komponenten mit `detached`.

**Im Editor** leistet dasselbe die Karte *Konfigurationen* des Konfigurators (*Projektdaten ›
Konfigurator…*). Wählen Sie ein Makro mit Komponenten, aus der Makrobibliothek oder aus dem
Projekt, und *Neue Konfiguration*. Seine Parameter sind Felder, und jede Komponente hat einen
Schalter, der sie auf ein oder aus festlegt; der Pfeil daneben lässt wieder ihre Regel
entscheiden. *Plan anzeigen* listet die Seiten auf, die *Erzeugen* einfügen, ändern und löschen
würde, und was bleibt, mit dem Grund: *Ersetzen* erzeugt und überschreibt, was dort von Hand
geändert wurde, *Zu meinem machen* nimmt es aus dem Erzeugten heraus. Jedes davon ist ein
Rückgängig-Schritt. Seiten, die ein anderer Benutzer eines geteilten Projekts gesperrt hat,
bleiben, wie sie sind. Das Beispielprojekt *20 · Pumpstation aus einer Konfiguration*
(`configured_pump_station`) zeigt es.

**EPLAN-Makros**: Eine Fenstermakrodatei (`.ema`, `.ems`), in der Symbolbibliothek geöffnet
oder mit `import_ema` gelesen, ergibt ein Makro je Darstellungsart. Seine Varianten A, B, …
sind die Werte von `variant`. Ein Platzhalterobjekt wird zu einem Parameter, der seinen
Wertesatz wählt, und einem Parameter je Variable; die Wertesätze sind die Kombinationen und
auch die Voreinstellungen, und der gespeicherte Satz ist die Vorgabe. Was es zuweist, wird
zu Bindungen: Funktionstext, Montageort, technische Kenngrößen und erste Artikelnummer einer
Funktion, freie Texte und jeder Text, der eine zugewiesene Eigenschaft zeigt. Andere
Zuweisungen stehen bei den Warnungen der Variante und behalten den gespeicherten Wert. Die
Kanäle einer SPS-Karte bleiben Symbole, die beim Platzieren ihre Karte finden.

## Konfigurator

**Konfigurator** (*Projektdaten › Konfigurator…*): Optionen mit ihren Auswahlwerten (z. B.
`STARTER` = DOL / SD) und Regeln, die ein Makro einer ganzen Seite in einer Variante mit
Platzhalterwerten (`NAME=Pump; POWER={POWER}`) einfügen, wenn ihre Bedingung zutrifft
(`STARTER=DOL & LINE!=2`, `LINE=1|2`). *Seiten erzeugen* behält eine erzeugte
Seite mit dem, was darauf geändert wurde, solange ihre Regel dasselbe Makro, dieselbe
Variante und dieselben Werte ergibt und das Makro in der Bibliothek dasselbe ist; die
anderen werden ersetzt, und Seiten, die keine Regel mehr verlangt, entfernt (erzeugte Seiten
sind in den Seiteneigenschaften markiert, abschalten, um eine zu behalten); Optionswerte füllen
`{OPTION}`-Platzhalter; Probleme (unbekanntes Makro, unbekannte Variante oder Option)
halten es an.

Jede Regel hat einen Schlüssel (`get_configuration`), der bleibt, wenn andere Regeln
hinzukommen oder entfernt werden. Eine erzeugte Seite und ihre Elemente nennen ihre Regel:
Der Befehl `made_by` gibt die Regel einer Seite (`page`), eines Elements (`id`) oder eines
Betriebsmittels (`device`) an oder alles, was eine Regel erzeugt hat (`rule`). Eine Kopie
einer solchen Seite ist eine eigene Seite.

`convert_configurator` (`library`, `name`) macht aus dem Konfigurator eine Konfiguration
(oben), als ein Rückgängig-Schritt: Eine Option wird ein Parameter, eine Regel eine Komponente
mit dem Schlüssel der Regel, ihre Bedingung das `enable` dieser Komponente. Die erzeugten
Seiten bleiben, wie sie sind, mit allem, was darauf gezeichnet oder geändert wurde, und gehören
zur Konfiguration; `generate_configuration` hat danach nur dann etwas zu tun, wenn auch *Seiten
erzeugen* etwas zu tun gehabt hätte. Eine Option, deren Name kein Wort der Formatsprache ist,
bekommt einen neuen (`STARTER` wird `starter`), den die Antwort auflistet. Optionen, die die
Bedingung einer Projektoption liest, bleiben neben den Parametern; die Seiten ändern sie nicht
mehr. Nichts wird umgewandelt, und die Gründe werden genannt, wenn ein Makro fehlt, eine
erzeugte Seite freigegeben ist oder ihre Regel nicht nennt oder eine Regel oder Option in einer
Konfiguration etwas anderes bedeuten würde (zum Beispiel ein Wert mit geschweiften Klammern).
Die Schaltfläche *In eine Konfiguration umwandeln* unter den Regeln tut es mit der Makrobibliothek des Editors.

## Bearbeiten in Tabellen

Ziehen Sie die Spaltengrenzen, um die Breite zu ändern. Ein Klick auf eine Überschrift
sortiert auf- oder absteigend (Zahlen nach Wert, Kennzeichen in natürlicher Reihenfolge);
ein Doppelklick auf die Überschrift oder Grenze passt die Spalte an ihren Inhalt an.
**Breite einpassen** verteilt die verfügbare Breite und wird beim ersten Öffnen ohne
gespeicherte Breiten automatisch angewendet. Die Breiten werden je Tabelle auf diesem
Computer gespeichert. Die Kopfzeile bleibt beim Scrollen sichtbar; große Tabellen
zeichnen nur sichtbare Zeilen. Die Sortierung ändert die Ansicht, nicht die Projektdaten.

**Bearbeiten in Tabellen** (*Projektdaten › In Tabelle bearbeiten…*): Betriebsmittel
(Kennzeichen, Funktionstext,
Beschreibung, Artikel), Verbindungen (Verbindungsnummer, Farbe, Querschnitt, Kabel, Ader),
Klemmen (Leiste, Nummer, Funktionstext) und das Prüfprotokoll (die
Ergebnisse, eine Zeile je Stromkreis; seine Daten und die Besichtigung, eine Zeile je
Wert) als
Zeilen; filtern, Zellen direkt bearbeiten (mit den
Editoren, die Plugins für die Eigenschaft einer Spalte haben, siehe [Eigenschaftseditoren](../plugins.md#eigenschaftseditoren)), eine
Spalte füllen oder in den gefilterten Zeilen suchen und ersetzen; CSV-Export / -Import
für Änderungen in einer
Tabellenkalkulation (Zeilen nach Schlüssel, nur geänderte Zellen werden übernommen;
hinzugefügte Zeilen ohne Schlüssel legen neue Objekte an, siehe unten; eine Tabelle, die
keine anlegen kann, nennt sie und übernimmt sie nicht);
Zeilen auf freigegebenen Seiten
bleiben unverändert. Das Umbenennen eines Betriebsmittels nimmt seine Leisten-, Stecker-
und SPS-Kartendaten mit.
Die Projektartikel sind eine eigene Tabelle: Texte, Nummern, Preis, elektrische Werte, Größe und Gewicht.
Der Hin- und Rückweg funktioniert auch mit **Excel**-Dateien (`.xlsx`: exportieren,
ändern, importieren) und ohne den Editor: `table_get --table devices --path devices.xlsx`
schreibt eine Tabelle, `table_import` übernimmt die geänderte Datei (CSV oder Excel, am
Inhalt erkannt);
Eine **neue Zeile** legt ein neues Objekt an: Eine Zeile ohne Schlüssel oder eine kopierte
Zeile mit neuem Kennzeichen, Namen oder neuer Nummer wird ein Betriebsmittel ohne Symbol (es bleibt in der
Tabelle und kann später platziert werden), ein Kabel, eine Seite nach der Seite der Zeile
davor oder ein Artikel, mit den Werten ihrer Zellen; eine Zeile, deren Objekt inzwischen
gelöscht wurde, wird gemeldet und nicht übernommen. Alles zusammen ist ein Schritt für Rückgängig.
Berichtstabellen werden aus dem Fenster Berichte und mit `report
--format xlsx --path …` als Excel-Arbeitsmappen exportiert (fette, fixierte Kopfzeile mit
Filter, Zahlen als Zahlen,
Codes wie `007` als Text erhalten).
