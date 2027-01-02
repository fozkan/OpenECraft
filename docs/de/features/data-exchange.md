# Ausgabe und Datenaustausch

PDF-, DXF- / DWG-, SVG- und 3D-Exporte, DXF- / DWG-Import, die Schicht für die Unternehmensintegration (ERP, PDM, PLM, ECAD, MCAD, Beschaffung, Verdrahtungsautomaten), der Austausch mit KiCad und FreeCAD, Projekte von Elektroplanung und Autodesk Vault.

## Ausgabe / Datenaustausch

**PDF** aller Seiten oder einer Seitenauswahl (`1-3, 5`;
auch für das HTML-Druckdokument; *Datei › Drucken* bietet alle Seiten oder die aktuelle
Seite im Druckdialog des Systems an, im Browser in dessen Druckdialog) mit Lesezeichen je Seite, anklickbaren
Querverweisen und Auswertungszeilen (Links auf ausgelassene Seiten entfallen); Texte jenseits von Latin-1 wie Polnisch, Tschechisch, Türkisch,
Griechisch oder Kyrillisch werden mit einer eingebetteten Teilmenge der Schrift Ubuntu
geschrieben, durchsuchbar und kopierbar, auf Wunsch auf ein Papierformat mit Rand skaliert (Exportoptionen `paper` und
`margin`, z. B. ein A3-Projekt auf A4; Kommentare darin werden an ihrer Stelle zurückgelesen), mit Links, die mit
einem gewählten Zoom öffnen (`zoom`: `page` oder ein Prozentwert), und Lesezeichen nach dem Seitenbaum oder je Seitentyp
(`bookmarks`) mit einem Text nach Wahl (`bookmark_text`, z. B. `{sheet} {page.description}`),
in mehreren Sprachen des Projekts in einer Datei (`languages`, z. B. `de, en`: alle Seiten einmal je
Sprache, jede Sprache mit eigenen Lesezeichen), auf Wunsch mit einer Seite je Betriebsmittel hinter den Zeichnungen
(`device_pages`: seine Eigenschaften, seine Artikel und ein Link zu jeder Stelle, an der es gezeichnet ist; seine
Hauptfunktion in der Zeichnung führt dorthin; `device_filter` nimmt nur die Betriebsmittel mit passendem Kennzeichen, z. B.
`*-K*, =A1*`; `device_areas` wählt ihre Abschnitte und deren Reihenfolge, `device_properties` und `part_properties` die
Eigenschaften darin, auf Wunsch jede unter eigenem Namen, z. B. `device.description=Zweck; device.width`), auf Wunsch mit Links durch alle Stellen eines Betriebsmittels (`jump_chain`: ein Klick auf das linke Drittel
eines Symbols führt zur nächsten Stelle, auf das rechte zur vorherigen, in der Mitte zur Hauptfunktion), auf Wunsch schreibgeschützt
(`read_only`: Leseprogramme lehnen Änderungen und Kommentare ab, eine Regel und kein Schloss) oder mit einem Passwort zum
Öffnen (`password`: mit AES-256 verschlüsselt; ein gespeichertes Exportprofil bewahrt es nie auf) oder für die
schnelle Webanzeige (`fast_web_view`: ein Leseprogramm zeigt die Seiten einer Datei auf einem Webserver, bevor es sie ganz
geladen hat), **DXF** und **DWG**
(AutoCAD 2004 in Millimetern, dieselbe Zeichnung: Layer nach Art, durchgezogene und
gestrichelte Linientypen, der Textstil `OEC` in Arial) je Seite oder alle Seiten nebeneinander, oder als
Blätter (Exportoption *Sheets*, `sheets`): ein Papierbereichs-Layout je Seite, nach der
Seite benannt, mit ihrem Papierformat, in einer DXF oder DWG von AutoCAD 2004, oder die gewählten Seiten als je eine Datei in
einem ZIP-Archiv (`dxf_zip`, `dwg_zip`), nach der Seite benannt, auf Wunsch in einem Ordner
je Strukturkennzeichen des Seitenbaums (`folders`) oder mit eigenen Namen
(`file_name`, in jedem Archiv von Seiten: die Platzhalter der Schriftfelder, `/` zwischen Ordnern, z. B.
`{page.function}/{page.name} {page.description}`); jedes Symbol
ist eine Blockreferenz mit Betriebsmittelkennzeichen, Funktionstext und
Anschlussbezeichnungen als Attributen (Exportoption *Explode*, `explode`: einzelne
Linien und Texte stattdessen), SVG oder PDF je Seite (`svg_zip`, `pdf_zip`: die gewählten Seiten als je eine Datei in einem ZIP-Archiv), Seiten als Bilder (**PNG**, **JPG**, **BMP**, **GIF** oder **TIFF**: `png`, `jpg`, `bmp`, `gif`, `tiff` eine Seite, `png_zip` eine Datei je Seite mit ihrem Namen, vom Dateityp `type`; 100 bis 10000
Pixel breit, in Farbe, Grau oder Schwarzweiß; `depth`: 24 Bit Farbe, 8 Bit Grau oder 1 Bit, `quality` eines JPG), die Seiten als **Visio**-Zeichnung (`vsdx`, ein Zeichenblatt je Seite, jedes Symbol eine Gruppe mit dem Namen seines Geräts, wiederholte aus einem gemeinsamen Master; `explode`: einzelne Formen; *Datei › Import* liest `.vsdx`- und `.vdx`-Zeichnungen mit ihren Mastern (Schablonen) als Stromlaufplanseiten, `visio`), druckbares HTML, Fertigungs-Leitungsliste (CSV mit Drahtnummern,
Enden, Farbe, Querschnitt, verlegter Länge, Abisolierlänge und Anschlussart beider
Enden (Aderendhülse nach DIN 46228-4, Zwillingsaderendhülse, Ring-, Gabel-,
Stiftkabelschuh, Flachstecker oder Flachsteckhülse) mit ihren Artikeln, eine
Zwillingsaderendhülse mit dem anderen Draht benannt und beim ersten der beiden
aufgeführt, Kabeladern; Schaltschrankdrähte nach Querschnitt, Farbe und Länge sortiert
für Drahtkonfektionierautomaten; Aderendhülsen und Kabelschuhe auch in der Stückliste;
mit einer UTF-8-Byte-Order-Mark, wie
die Auswertungs-CSVs des Editors, damit Tabellenkalkulationen `mm²` und Umlaute anzeigen), Auswertungs-CSVs, SPS-Symboltabellen,
NC-Daten von Montageplatten, der **Schaltschrankaufbau in 3D** als **glTF 2.0** (Viewer,
Web, PLM; Meter, ein Knoten je Gehäuse und Element, Farben), **STEP AP214** (MCAD;
facettierte Volumenkörper mit Farben, Millimeter, z nach oben), **IGES 5.3** (MCAD;
B-Rep-Volumenkörper mit ebenen Flächen, offene Schalen für nicht geschlossene Netze,
Farben und Namen), **IFC4** (BIM; ein Verteiler je Gehäuse mit seinen Komponenten als
triangulierte Elemente; die GlobalId eines Gehäuses und jedes Elements ist die GUID des
Objekts, ein BIM-Programm findet es daher im nächsten Export wieder, auch wenn es verschoben
oder umbenannt wurde; der Eigenschaftssatz `OpenECraft_Part` eines Gehäuses und jedes
Elements enthält Betriebsmittelkennzeichen, Artikelnummer, Hersteller, Typnummer,
Beschreibung und Gewicht in kg seines Artikels (bei Tragschiene, Kanal oder Sammelschiene für die Schnittlänge), soweit das Projekt sie kennt), **JT** (PLM-Viewer; Tri-Strip-Netze je Element, Aufbau nach
JT 8.1), **Parasolid XT** (MCAD wie SolidWorks, NX, Solid Edge, Onshape;
Transmit-Text des Schemas V13 in Metern, jedes geschlossene Teil ein facettierter
Volumenkörper, dessen koplanare Dreiecke zu ebenen Flächen zusammengefasst sind, offene
Netze ein Flächenkörper) und **SolidCraft** (`.sc`, die Konstruktionen des parametrischen
CAD SolidCraft; eine Komponente je Gehäuse mit einem Netzkörper je Element, Farben,
Millimeter, z nach oben) –
Wände, Tür, Montageplatte, Schienen, Kanäle, Sammelschienen und Betriebsmittel mit den
3D-Modellen ihrer Artikel.
**DXF- / DWG-Import** (*Datei › Import › DXF / DWG als Seite importieren…*): alte Zeichnungen als Grafik
auf einer neuen Schaltplanseite – Linien, Polylinien, Kreise, Bögen, Ellipsen, Splines,
Texte, MTEXT, Blockreferenzen und Bemaßungen, in ihren Einheiten, auf die
Zeichenfläche verkleinert, wenn sie größer sind. Kreise, Bögen und ganze Ellipsen
bleiben solche Formen, eine Polylinie eine Polylinie (ihre Ausbuchtungen Bögen), Splines
und Teile von Ellipsen werden Polylinien entlang der Kurve; die Layer der Zeichnung
werden Layer des Projekts mit ihrem Zustand (aus oder gefroren: verborgen, gesperrt,
nicht geplottet) und ihrer Farbe, Layer 0 der Standardlayer; Elemente auf Layer 0 eines
Blocks kommen auf den Layer der Blockreferenz, und ein Layer des Projekts mit demselben
Namen in anderer Schreibung nimmt seine Elemente auf. Eine von OpenECraft exportierte
Zeichnung bringt ihre Elemente auf die Layer des Projekts zurück, von denen sie kamen. DWG-Dateien von AutoCAD R12 … 2018
werden mit dem reinen Rust-Crate [acadrust](https://crates.io/crates/acadrust) gelesen
(und geschrieben), auch im Browser. EDZ-Dateien des EPLAN Data Portal werden als Artikel gelesen (siehe [Artikelverwaltung](parts.md)); ihre 2D-Fenstermakros werden zu Symbolen und ihre 3D-Makros zu den
3D-Modellen der Artikel.

**Exportprofile**: Die Zeile *Exportprofil* des Exportfensters bewahrt dessen Einstellungen unter einem Namen im Projekt
auf (*Speichern*), übernimmt sie wieder aus der Liste und löscht sie. *Datei › Export* listet die Profile unter
*Exportprofile des Projekts* auf, und die Kommandozeile führt eines mit `export --profile Customer --path plan.pdf` aus.
Ein Profil nennt eine Seite nur, wenn eine andere als die geöffnete eingetragen ist; eine leer gelassene Seite bedeutet
alle Seiten. Ein Passwort wird nie aufbewahrt.

Die Dateien, die die Links des Projekts nennen, gehen mit dem Export *PDF-Dokument mit seinen verlinkten Dokumenten (ZIP)*
(`pdf_documents`) mit: das PDF und daneben ein Ordner `documents` mit den ins Projekt gesammelten Dateien
(`collect_referenced_files`), zu denen die Links der Texte führen; die Dateien auf dem Datenträger werden nicht gelesen. Sind
verlinkte Dateien nicht gesammelt, nennt der Export sie und erzeugt keine Datei; mit `skip_missing` lässt er sie weg und sagt,
welche. Ein Passwort schützt das PDF, nicht die Dokumente daneben.

**Eine Zeichnung auf der offenen Seite** (*Einfügen › Grafik › DXF / DWG…*): Eine DXF- oder
DWG-Datei wird wie ein Bild mit dem nächsten Klick platziert. Ein Dialog zeigt zuerst ihre
Größe und nimmt den Maßstab, die Breite oder die Höhe an; sie wird nie ungefragt verkleinert,
eine Schaltfläche passt eine große in den Zeichenbereich ein. Ihre Elemente sind bearbeitbare
Grafik und Texte, nach dem Klick ausgewählt, auf den Layern der Zeichnung; Blöcke werden
Grafik, keine Symbole.

Eine Zeichnung, deren Blöcke ein Betriebsmittelkennzeichen als Attribut tragen (`TAG`,
`NAME`, `DEVICE`, `DESIGNATION` oder `BMK`), öffnet sich zuerst in der Importvorschau. Die
Vorschau listet die Seite, die Symbole und die Betriebsmittel, die der Import hinzufügen
würde, die Betriebsmittel, die das Projekt schon hat (am Kennzeichen gefunden; sie behalten
ihre Daten und bekommen nur die Artikel und Eigenschaften, die ihnen fehlen), und die
Elemente, die er auslässt. Nichts ändert sich bis *Alles importieren*: Das importiert die
Zeichnung als einen Rückgängig-Schritt und zeigt die neue Seite. Die Parameter über der Liste
wandeln die Blöcke in Symbole um (anfangs angehakt), verkleinern eine große Zeichnung und
ordnen die Attribute zu, z. B. `BMK=tag,PN=part`. Kommandozeile / MCP: `import_dxf` und
`import_dwg` mit `symbols`, und `dry_run` für den Vorschlag.

**Referenzzeichnungen** (*Einfügen › Referenzzeichnung…*; der Abschnitt
*Referenzzeichnungen* der *Seiteneigenschaften* und, für eine Etage, der Registerkarte
*Grundriss auf Papier* des Bereichs *Gebäude*): die DXF oder DWG eines anderen Gewerks –
der Grundriss des Architekten, der Plan der Lüftung – liegt blass unter einer Seite oder
einer Etage, ohne Teil davon zu werden. Sie ist mit ihrer Datei verknüpft (relativ zum
Projektordner, wenn die Datei darin oder daneben liegt) und als eingebettete Kopie
gespeichert, sodass sich das Projekt überall öffnen lässt. Ihr Ursprung liegt an einem
Punkt der Seite, und ihre Millimeter werden durch den Maßstab der Seite geteilt: die
erste auf einer Seite ohne Maßstab gibt der Seite einen Normmaßstab, in den sie passt,
die nächsten übernehmen die Platzierung der ersten, sodass alle dieselben Koordinaten
haben. Unter einer Etage liegt die Zeichnung in den Millimetern des Gebäudes ab seinem
Ursprung und wird auf den Installationsplänen der Etage und in ihrem Lageplan
gezeichnet. Name, Ursprung, Maßstab, Winkel und wie blass sie gezeichnet wird, werden im
Abschnitt geändert, und jeder ihrer Layer wird angezeigt oder ausgeblendet, gedruckt
oder nicht. Hat sich die Datei geändert, sagt es der Abschnitt: *Neu laden* liest sie
erneut (*Einfügen › Referenzzeichnungen neu laden* alle), Platzierung und geschaltete
Layer bleiben; *Neu laden aus…* liest einen neuen Stand aus einer anderen Datei und
verknüpft diese. Der DXF- / DWG-Export einer Seite mit der Option `reference` schreibt
die Seite in den Koordinaten dieser Referenzzeichnung, ohne Rahmen, damit das andere
Gewerk sie als externe Referenz übernimmt; `with_reference` fügt die Referenzzeichnungen
selbst auf eigenen Layern hinzu.
Drei Optionen schreiben eine DXF-Datei für Programme, die weniger lesen: `index_colors` (die
nächste Farbe des Farbindex statt Echtfarben), `no_line_weights` und `utf8` (Texte in UTF-8,
AutoCAD 2007). Die Dialoge des Symboleditors und der Schriftfelder bieten sie auch an; ohne
sie wird die Datei wie bisher geschrieben. Die Kommandozeile und der MCP-Server haben
`add_reference_drawing`, `reload_reference_drawings`, `list_reference_drawings`,
`set_reference_drawing` und `delete_reference_drawing`.

## Unternehmensintegration

**Unternehmensintegration** (*Werkzeuge › Unternehmensintegration…*): eine
Integrationsschicht mit Konnektoren für **ERP** (Artikelstamm und Stückliste, CSV),
**PDM** (Projekt- und Seitenmetadaten, JSON), **PLM** (Konstruktionsstückliste, JSON),
**ECAD** (Bauteile und Netzliste für den Leiterplattenentwurf, JSON), **MCAD**
(Platzierung der Betriebsmittel, CSV), **Beschaffung** (Bestellliste je Lieferant,
Bestand und Verpackungseinheiten berücksichtigt, CSV) und **Verdrahtungsautomaten**
(Auftragsliste mit Zuschnittlänge, Abisolierung und Aderendhülsen, CSV). Alle
Konnektoren arbeiten in beide Richtungen und teilen sich ein neutrales Feldvokabular:
Exporte verwenden die Feldcodes als Spalten / Schlüssel, Importe erkennen die Codes,
gängige englische und deutsche Spaltennamen (`Material`, `Bestand`, `refdes` …) und die
Spaltenzuordnung eines *Profils* (z. B. `MATNR` → `erp_number` für SAP). Importe werden
als Liste von Änderungen angezeigt, die geprüft und übernommen werden: ERP-Nummern,
Preise, Bestand und Lieferzeiten, PLM-Element-IDs, Revisionen und Lebenszyklusstatus
(verwendete abgekündigte Artikel werden von der Prüfung gemeldet),
PDM-Dokumentnummern und -status, Artikelzuweisungen aus dem ECAD-System,
Betriebsmittelpositionen aus dem MCAD-System, Auftragsbestätigungen und die
Rückmeldung der Drahtkonfektionierung als Verdrahtungsmarkierungen. Jeder Export
speichert die exportierten Werte, so dass Werte, die seither auf beiden Seiten geändert
wurden, als Konflikte gemeldet werden und Werte, die das andere System unverändert
gelassen hat, lokale Änderungen niemals überschreiben. Eine neutrale Austauschdatei
(`openecraft.exchange/1`, JSON) enthält alles für Systeme ohne Konnektor;
das Austauschprotokoll wird im Projekt geführt. Betriebsmittel, ihre Plätze im
Schaltschrankaufbau und Seiten tragen die GUID des Objekts (`guid`), sodass ein Import ein seit
dem Export umbenanntes Betriebsmittel oder eine umbenannte Seite daran wiederfindet.

Dieselben Dateien liest *Datei › Import › In offenes Projekt importieren* (Kommandozeile und
MCP: `import_into`, z. B. `--merger plm --options profile=Name`): die Importvorschau zeigt, was
sie ändern, und wendet es als einen Rückgängig-Schritt an; Konflikte bleiben, wie sie im Projekt sind.

## KiCad und FreeCAD

OpenECraft tauscht Daten mit den freien Werkzeugen für den Leiterplattenentwurf, [KiCad](https://www.kicad.org),
und für die mechanische Konstruktion, [FreeCAD](https://www.freecad.org), in deren eigenen Dateiformaten aus.

| Was | Richtung | Wie |
| --- | --- | --- |
| Eine Platine als Betriebsmittel | KiCad → OpenECraft | *Datei › Import › KiCad-Platine als Betriebsmittel importieren…* liest die Netzliste der Platine (`.net`) |
| Eine Schaltung für eine Platine | OpenECraft → KiCad | *Datei › Export*, *KiCad-Netzliste*; im Platineneditor von KiCad *Datei › Importieren › Netzliste* |
| Symbole | beide | *Datei › Export*, *KiCad-Symbolbibliothek*; *Symbolbibliothek importieren…* liest `.kicad_sym` |
| Artikelnummern und Beschreibungen | KiCad → OpenECraft | Konnektor *KiCad* der Unternehmensintegration: eine Netzliste oder eine Stückliste (CSV) |
| Der Schaltschrankaufbau in 3D | OpenECraft → FreeCAD | *Datei › Export*, *Schaltschrankaufbau in 3D für FreeCAD*: ein Makro, das den Aufbau erzeugt |
| Positionen der Geräte | FreeCAD → OpenECraft | Konnektor *FreeCAD* der Unternehmensintegration: das in FreeCAD gespeicherte Dokument (`.FCStd`) |
| 3D-Modelle von Artikeln und Platinen | KiCad, FreeCAD → OpenECraft | STEP-Dateien als 3D-Modell eines Artikels |
| Zeichnungen | beide | DXF |

**Eine in KiCad entworfene Platine als Betriebsmittel.** Die Netzliste im
Schaltplaneditor von KiCad schreiben (*Datei › Exportieren › Netzliste…*, Format
KiCad, oder `kicad-cli sch export netlist`). *KiCad-Platine als Betriebsmittel
importieren…* fügt eine Schaltplanseite mit einer Gerätebox für die Platine und einem
Geräteanschlusspunkt für jeden Pin ihrer Steckverbinder ein (`J1.1`, `J1.2` …), an
jedem Pin steht das Netz der Platine (`+24V`, `IN1`). Die Platine wird dann wie jedes
andere Betriebsmittel verdrahtet und erscheint in den Verbindungslisten, Kabelplänen
und der Stückliste. Steckverbinder sind die Bauteile mit den Referenzen J, P, X, CN,
CON, TB oder XS und die der KiCad-Bibliotheken *Connector* und *TerminalBlock*, ohne
Testpunkte (TP) und Steckbrücken (JP); eine
Platine mit vielen Pins wird auf weiteren Boxen und Seiten fortgesetzt. Die Platine
bekommt einen Artikel (`PCB.<Name>`) mit Titel, Firma und Revision des Schriftfelds
und der Liste ihrer Bauteile. Das Werkzeug `import_kicad` der Kommandozeile und des
MCP-Servers nimmt außerdem die Platinendatei (`.kicad_pcb`), deren Umriss auf der Lage
`Edge.Cuts` die Größe des Artikels ergibt, das Betriebsmittelkennzeichen und die
Bauteile, deren Pins die Anschlüsse sind. Das 3D-Modell der Platine ist die
STEP-Datei, die KiCad schreibt (*Datei › Exportieren › STEP*,
`kicad-cli pcb export step`), dem Artikel zugewiesen wie jedes Modell.

**Die Schaltung als KiCad-Netzliste.** Jedes Betriebsmittel mit elektrischen
Anschlüssen ist ein Bauteil (Referenz: das Betriebsmittelkennzeichen, Wert: die
Typnummer seines Artikels, Felder *Part number*, *Manufacturer* und *Order number*),
jedes Potenzial ein Netz aus Anschlusspunkten. Footprints werden in KiCad zugewiesen;
ihre Pads heißen wie die Anschlusspunkte (`A1`, `13`). Die Bauteile behalten ihre
Identität von Export zu Export, so dass der Platineneditor ein Layout aktualisiert,
statt neu zu beginnen. Eine Netzliste oder eine Stückliste (CSV mit der Spalte
*Reference*), die aus KiCad zurückkommt, weist über den Konnektor *KiCad*
Artikelnummern und Beschreibungen zu, als Liste von Änderungen zur Durchsicht.

**Symbole.** Der Export schreibt die im Projekt platzierten Symbole und seine
Benutzersymbole (mit dem Parameter `all` die ganze Bibliothek) als
KiCad-Symbolbibliothek: 4 mm hier sind 2,54 mm (100 mil) dort, so dass die
Anschlusspunkte auf dem Raster von KiCad liegen. Eine `.kicad_sym`-Datei wird als
Benutzersymbole in einer nach der Datei benannten Bibliothek gelesen, 1,27 mm
(50 mil) dort als 4 mm hier: ein Symbol je
Einheit (`LM358 A`, `LM358 B`), die Pinnamen innen, abgeleitete Symbole mit der Grafik
ihres Elternsymbols, Spannungssymbole als Potenziale. Erneutes Lesen einer Bibliothek
ersetzt ihre Symbole.

**Der Schaltschrankaufbau in FreeCAD.** Der Export ist ein Makro: in FreeCAD
ausgeführt (*Makro › Makros…*), erzeugt es ein Dokument mit einem Part-Container je
Gehäuse und einem Objekt je Komponente, Schiene, Kanal und Gerät, benannt mit den
Betriebsmittelkennzeichen, als Volumenkörper (Objekte mit sehr vielen Dreiecken
bleiben Netze; zwei Einstellungen am Anfang des Makros entscheiden). Jedes Gerät
trägt Kennzeichen, Artikelnummer, Gehäuse, Montagefläche und Platz als Eigenschaften
der Gruppe *OpenECraft*. Geräte in FreeCAD verschieben, das Dokument speichern und die
`.FCStd`-Datei mit dem Konnektor *FreeCAD* lesen: die Positionen kommen als Liste von
Änderungen zurück, mit der Konflikterkennung jedes Konnektors. In FreeCAD
konstruierte Modelle werden Artikeln als STEP-Dateien zugewiesen.

```bash
openecraft-cli -p plant.oec import_kicad --path relay-io.net --board relay-io.kicad_pcb
openecraft-cli -p plant.oec import_kicad --path Device.kicad_sym
openecraft-cli -p plant.oec export --format kicad_netlist --path plant.net
openecraft-cli -p plant.oec export --format kicad_symbols --path plant.kicad_sym
openecraft-cli -p plant.oec integration_export --connector freecad --path plant.FCMacro
openecraft-cli -p plant.oec integration_import --connector freecad --path plant.FCStd --apply
```

## Eigenschaften einer IFC-Datei

Die Eigenschaftssätze einer IFC-Datei (`.ifc`, IFC2x3 bis IFC4.3), etwa eines Gebäudemodells eines anderen
Gewerks, werden auf die Betriebsmittel des offenen Projekts gelesen: *Datei › Import › In offenes Projekt importieren*, auf der
Befehlszeile und über MCP `import_into --merger ifc_properties`. Die Importvorschau zeigt zuerst jede
Änderung; angewendet wird sie als ein Schritt, der sich rückgängig machen lässt.

- **Welches Betriebsmittel:** Ein Element wird über seine GlobalId gefunden, die eines Exports von OpenECraft oder die, die ein
  früherer Import behalten hat, sodass ein inzwischen umbenanntes Betriebsmittel wiedergefunden wird. Nur eine unbekannte ID wird über das
  Kennzeichen oder den Namen des Elements zugeordnet (oder über die Eigenschaft, die der Parameter `tag` nennt); ihre ID wird dann behalten. Es wird kein Betriebsmittel angelegt:
  Ein Element mit einem Kennzeichen, das das Projekt nicht hat, wird aufgeführt, andere werden nur gezählt.
- **Welche Eigenschaft:** Eine der Datei füllt die im Projekt definierte Eigenschaft gleichen Namens. Der
  Parameter `map` ordnet andere zu: `Pset_Motor.Efficiency=user.class`, mehrere durch Semikolons getrennt.
- **Werte:** Einzelwerte des Elements und seines Typs mit ihren Einheiten. Eine Zahl, deren Einheit die Datei nicht
  nennt oder die keine SI-Einheit ist, und ein Wert, den die Eigenschaft nicht annimmt, werden aufgeführt und nicht übernommen. Listen,
  Tabellen und Mengensätze werden nicht gelesen, ebenso wenig Geometrie, Räume und Kabelwege.

## Projekte von Elektroplanung

Projekte des Freeware-Programms *Elektroplanung* (`.epr`) werden als eigenes Projekt
geöffnet: *Datei › Import › Projekt eines anderen Programms importieren…*, *Datei › Öffnen*
oder `import_project` auf der Kommandozeile. Vom alten Programm wird nichts gebraucht: Die
Datei enthält ihre Symbole, und jedes verwendete wird ein Projektsymbol mit seiner
Zeichnung und seinen Anschlüssen (Bibliothek *Elektroplanung*), im Bild und mit den
Zusatzoptionen des gesetzten Symbols.

| In der Datei | Im Projekt |
| --- | --- |
| Anlage | Funktion (`=`) ihrer Seiten; eine einzige Anlage ohne Kennzeichen braucht keine |
| Schaltplanblatt | Schaltplanseite (A4, so viele Spalten wie die Anlage Strompfade hat) mit ihrem Ort (`+`) |
| Deckblatt, Inhaltsverzeichnis, Querverweise, Klemmenplan, Sicherungsübersicht, Artikelliste | Deckblatt und Berichtsseiten, von OpenECraft gefüllt: die Querverweise als Betriebsmittelliste, die Sicherungsübersicht als Bericht *Verteilerübersicht* |
| Schriftfeld | Schriftfeld der Seiten mit denselben Linien, Texten und Platzhaltern; Erstellt, Geändert, Bearbeiter, Zeichnungsnummer, Eigentümer und Kunde sind Eigenschaften des Projekts und seiner Seiten |
| Gesetztes Symbol | Projektsymbol mit BMK, Funktionstext, Wert (*Technische Kenngrößen*) und Artikel |
| Kontakt mit dem BMK einer Spule oder eines anderen Betriebsmittels | Nebenfunktion dieses Betriebsmittels, in seinem Kontaktspiegel aufgeführt |
| Leitung, Sammelschiene | Drähte; eine Sammelschiene benennt ihr Potenzial |
| Klemmstelle | Klemme ihrer Leiste; Klemmen mit derselben Nummer werden die Etagen einer Klemme |
| Verweis auf ein anderes Blatt | Abbruchstelle, wo eine Leitung oder Sammelschiene an ihm endet, mit demselben Namen wie der Verweis des anderen Blatts, der zurückzeigt; sonst ein Hinweis |
| Linie, Rechteck, Kreis, Kurve, Text, Tabelle, Bild | Grafik, Texte und Bilder der Seite |

Drähte werden dort verbunden, wo die Datei eine Verbindung nennt, nicht wo sie sich zufällig
berühren: Die Seiten stehen auf *Explizite Drahtverbindungen verlangen*. Die Datei sagt
nicht, welcher Verweis des anderen Blatts eine Leitung fortsetzt: Zwei Verweise werden
verbunden, wenn ihre Texte den Strompfad des jeweils anderen nennen (`2.1` und `1.8`),
sonst in ihrer Reihenfolge von oben. Ein Blatt, dessen Zeichnung größer ist als die
Zeichenfläche seiner Seite, wird verkleinert, wenn der Import das soll (*Blätter …
passend verkleinern* im Dialog des Imports, `fit=true` auf der Kommandozeile). Der Dialog
sagt, wie viele Blätter nicht passen, und nennt jedes von ihnen damit, wie weit seine
Zeichnung über die Zeichenfläche hinausragt, in Prozent der Fläche;
`import_project --inspect` sagt dasselbe auf der Kommandozeile, ohne zu importieren. Die
Texte des Schriftfelds stehen in der Mitte ihrer Felder, so groß, wie das Feld es
zulässt. Nach dem
Import nennt eine Meldung, was die Datei enthält und das Projekt nicht, etwa Verweise,
die nach ihrer Reihenfolge verbunden wurden oder kein anderes Ende gefunden haben. Das
Dateiformat ist in `docs/epr-format.md` des Repositorys beschrieben.

**Grundrisse als Räume** (*Die Grundrisse … im Layout aufbauen* im Dialog des Imports,
`rooms=true` auf der Kommandozeile): Ein Blatt ohne Leitungen, dessen Zeichnung benannte
Räume mit Geräten darin umschließt, wird eine Ebene eines Gebäudes im Layout, ein Gebäude
je Anlage mit den Blättern als Ebenen von unten nach oben. Linien und Rechtecke sind die
Wände, ein Text darin benennt den Raum, eine Kurve an einer Wand ist der Aufschlag einer
Tür, und zwei Wandenden, die einander gegenüberliegen, sind eine Öffnung. Die Symbole des
Blatts hängen mit ihren Betriebsmittelkennzeichen als Artikel der Rauminstallation in
ihren Räumen – Steckdosen, Schalter und Thermostate an der nächsten Wand, Deckenleuchten
und Rauchwarnmelder an der Decke; ein Symbol ohne Artikel seiner Art steht dort als
Geräteanschlussdose. Die Seite des Blatts wird die Installationsplanseite seiner Ebene.
Sie wird aus den Räumen gezeichnet, sodass eine im Layout verschobene Wand, Tür oder ein
verschobenes Gerät sich auch auf der Seite bewegt, und was auf der Seite gezogen wird,
bewegt sich im Layout. Der Maßstab ist, was ein Text des Blatts nennt (`M 1:50`), sonst 1 : 50, oder
`plan_scale`. Schräge Wände bekommen rechtwinklige Ecken, und was das Blatt neben seinen
Räumen zeichnet (Legenden, Hinweise), wird nicht importiert. Eine Tür oder Wand, die bis
zu einem Millimeter neben ihrer Wand gezeichnet ist, wird auf sie gesetzt. Der Dialog des
Imports sagt, wie viele Blätter Grundrisse sind und wie viele Räume, Türen und Geräte
jedes enthält.

## Projekte anderer CAD-Programme

Projekte dieser Programme werden als eigene Projekte geöffnet: *Datei › Import › Projekt
eines anderen Programms importieren…*, *Datei › Öffnen* oder `import_project` auf der
Kommandozeile. Die Datei wird direkt gelesen; das andere Programm wird nicht gebraucht.

| Programm | Dateien |
| --- | --- |
| EPLAN Electric P8 | Projektsicherung (`.zw1`), Exportarchiv (`.epdz`), AutomationML-Export (`.aml`), Projektexport mit seinen Symbolbibliotheken (`.epj` und die `.sdb`-Ordner in einer ZIP-Datei) |
| WSCAD | Projektsicherung (`.wsPRAX`), Projektordner (ZIP-Datei), eine einzelne Seite als Zeichnung (`.wsELD`, `.wsCBD` und andere) |
| AutoCAD Electrical | die Projektdatei mit ihren Zeichnungen (`.wdp` und `.dwg` in einer ZIP-Datei) |
| SEE Electrical | Projekt (`.sep`) |
| sPlan 8 | Zeichnung (`.spl8`) |
| QElectroTech | Projekt (`.qet`, `.qetz`), Element (`.elmt`), mehrere Elemente (ZIP-Datei) |
| KiCad | Schaltplan (`.kicad_sch`), der Projektordner mit allen Blättern (ZIP-Datei) |
| FluidSIM | Schaltkreis (`.circ`), mehrere Schaltkreise einer Anlage (ZIP-Datei) |
| TIA Portal | Tabellen der SPS-Variablen (`.xlsx`, `.xml`) und Bausteine in KOP und FUP (`.xml`), eine Datei oder eine ZIP-Datei |

Die Seiten kommen mit Symbolen, Leitungen, Potenzialen, Unterbrechungspunkten, Klemmen,
Kabeln, SPS-Adressen und Artikeln, soweit die Datei sie enthält. Symbole, die das Programm
nicht hat, werden Symbole des Projekts mit der Zeichnung der Quelle.

**Was verbunden ist.** Eine Verbindung kommt aus dem, was die Datei sagt: aus ihrer
Verbindungsliste, wenn sie eine hat, sonst aus der Zeichnung nach den Regeln des
Programms, von dem sie stammt. Bleibt es danach offen, wird nichts verbunden, und die
Meldung nach dem Import sagt es: Eine fehlende Leitung fällt auf, eine falsche nicht. Die
Meldung nennt alles, was das Projekt nicht so enthält wie die Quelle, mit den Stellen: was
fehlt, was nur Zeichnung ist, was nicht eindeutig war. `openecraft-cli import_project`
gibt dieselbe Liste aus.

**TIA Portal.** Variablen und Bausteine werden das SPS-Programm des Projekts. Netzwerke,
die das Programm nicht aufnehmen kann, nennt die Meldung.

```bash
openecraft-cli -p plant.oec import_project --path backup.zw1
openecraft-cli -p board.oec import_project --path kicad-project.zip
```

## Projekte aus einem EPLAN-Export

Ein Projektexport von EPLAN (`.epj`, das PXF-Format, Wurzeltyp `Project`) wird mit denselben
Befehlen wie oben als eigenes Projekt geöffnet (*Datei › Import › Projekt eines anderen
Programms importieren…*, im Editor auch *Datei › Öffnen*, und `import_project` auf der Kommandozeile). Die Datei wird nicht als Baum geladen: die Seiten
und die Symboldefinitionen, die sie brauchen, werden aus ihrem Text gelesen; Exporte von
mehreren hundert Megabyte sind daher möglich. Dieser erste Schritt bringt die Seiten der
Zeichnung; nur in einer Richtung. Die Artikel, die das Projekt verwendet, werden ebenfalls
mit ihren Daten und ihren Funktionsvorlagen importiert, und jedes Gerät erhält die Artikel,
die seine Funktionen nennen. Eine Funktion der Kategorie Klemme wird eine Klemme ihrer
Leiste und erhält die Bezeichnung, die der Export dort dafür gibt; so behält die Leiste
ihre Klemmen in der Reihenfolge ihrer Bezeichnungen. Die Kabeldefinitionslinien werden zu
Kabeln, während die Potenziale in einem späteren Schritt folgen.

| Im Export | Im Projekt |
| --- | --- |
| Stromlaufplanseite (mehrzeilig) | Stromlaufplanseite in der Reihenfolge des Exports, mit Nummer (`3`, Unterseite `3.a`) und Beschreibung; eine Nummer, die eine andere Seite schon hat, erhält `_2`, `_3` … |
| Formular und Zeichnungsmaßstab einer Seite | das Blatt der Seite: die Größe ihres Formulars mal ihr Maßstab, als eingebauter oder eigener Plotrahmen; eine Seite ohne Formular erhält das kleinste Standardblatt ab A3, das ihren Inhalt aufnimmt |
| Funktionsplatzierung | ein eigenes Symbol, mit dem Symbol gezeichnet, das der Export definiert, und mit der Bezeichnung seines Geräts (`-K11`) als Kennzeichen, davor die `=`- und `+`-Texte des Strukturkastens, in dem sein Platz liegt (`=A+B-K11`); dieselbe Bezeichnung auf zwei Seiten ist ein Gerät, seine erste Funktion die Hauptfunktion, die anderen Hilfsfunktionen; eine Funktion ohne nummerierte Bezeichnung hat kein Kennzeichen |
| Auf der Seite gezeichnete Linien, Polygone, Kreise und Texte | Linien, Polygone, Kreise und Texte der Seite |
| Kabeldefinitionslinie (eine `SPECIAL/4`-Funktion mit einer Linie über Leitungen) | eine Kabeldefinition: die gekreuzten Leitungen werden Adern ihres Kabels, das seine Bezeichnung nennt (`-W1`) und die `=`- und `+`-Texte des Strukturkastens erhält, in dem seine Linie liegt; eine Linie ohne Länge bleibt eine Verbindungsmarke; ein Kabel, das auf einer weiteren Seite gezeichnet ist, behält die Adern des ersten und bekommt eine für jede Leitung, die ihm noch fehlt; ein Verbindungsdefinitionspunkt, an dem die Linie eine Leitung kreuzt, gibt der Ader ihre Nummer oder Farbe; das Kabel übernimmt Artikel und Querschnitt der Linie und die freien Adern des Artikels |
| Objekt-ID einer Seite, einer platzierten Funktion oder einer Kabeldefinitionslinie (`A1`) | ein Fremdschlüssel des Systems `eplan` |
| Übersichts-, Kabelübersichts-, Aufbau- und Modellansichtsseiten | ausgelassen: der Export enthält keine Zeichnung der Übersichtsseiten, sie werden aus dem Projekt erzeugt; der Aufbau folgt in einem späteren Schritt |

Die Leitungen einer Seite sind die automatischen Verbindungen zwischen Anschlusspunkten, die
sich treffen; die Leitungen und Leitungsnummern des Exports werden nicht gelesen. Der Import
nennt, was er ausgelassen hat: die Seiten jeder Art und die, die er nicht lesen konnte (eine
fehlerhafte Seite stoppt den Import nicht), die Platzierungen, deren Symbol er nicht zeichnen
kann, Verbindungsmarken, Platzhalter und Übergaben und die Datensätze, die er nicht
verstanden hat. Potenziale werden noch nicht importiert.

Der Bericht *Importbericht* (*Berichte*, `report --kind import_report` auf der Befehlszeile) führt
alles einzeln auf und bleibt im Projekt: jede ausgelassene Seite, jedes Symbol, Gerät und Kabel und
jeden Verbindungs- oder Potenzialpunkt mit Seite und ID in der Datei, jede Eigenschaft, die der Import
nicht liest (mit ihrer Nummer, ihrer Häufigkeit und ihrem ersten Wert, sodass ein verlorener Funktionstext
auffällt), und die Datensätze neben den Seiten mit ihrem Namen. Eine Zeile springt zu ihrem Objekt oder
ihrer Seite. Die Attribute der Datensätze selbst werden nicht aufgeführt.

Die Zahlen vor der Seitennummer einer Seitenkennung (`1 2:5`) sind keine Strukturtexte, und der
Export verknüpft sie nicht mit den Texten; die Struktur der Seiten wird deshalb nicht importiert:
Seiten behalten ihre Nummern, Geräte ihre einfachen Kennzeichen. Nur ein Gerät oder Kabel in einem
Strukturkasten der Seite erhält dessen `=`- und `+`-Texte. Ein Kennzeichen unter zwei verschiedenen
Strukturnummern lässt sich nicht unterscheiden: das erste behält es, die späteren bleiben ohne
Kennzeichen, und der Import zählt sie. Ein Kabel darunter wird gar nicht importiert. Über einen Unterbrechungspunkt der automatischen Verbindung
des Exports werden keine Leitungen gezogen.

## Autodesk Vault

OpenECraft verbindet sich über die Vault Data API (REST,
`/AutodeskDM/Services/api/vault/v2`) mit Autodesk Vault Professional 2025.2 oder neuer,
so dass Projekte, Dokumente und 3D-Modelle direkt mit dem PDM-System statt über Dateien
ausgetauscht werden.

- Im Editor: *Werkzeuge › Autodesk Vault…* – die Serveradresse, den Tresor (Knowledge
  Vault), Benutzername und Passwort (oder das Zugriffstoken einer Vault-Sitzung oder
  eines Autodesk-Kontos) eingeben und *Anmelden*. Die Ordner durchblättern und die
  Dateieigenschaften unterhalb des angezeigten Ordners durchsuchen.
- **Import**: Eine ausgewählte Datei wird als Projekt geöffnet (`.oec`, `.oecz`), in
  die Artikeldatenbank importiert (CSV, JSON, BMEcat, EPLAN XML, EDZ, Gehäusepakete als ZIP), als 2D- / 3D-Modell eines
  Artikels zugewiesen (SVG, STEP, IGES, Parasolid, JT, SolidCraft, IFC, STL, OBJ – z. B. Modelle der mechanischen Konstruktion, die
  im Tresor liegen), als Seite (DXF, DWG) oder als Dokumentseite (PDF, Office-Dateien,
  Bilder) eingefügt, mit einem Konnektor der Integrationsschicht gelesen oder als
  lokale Datei gespeichert. Der Dateiname schlägt die Verwendung vor.
- **Export**: Die Projektdatei, jeder Export von *Datei › Export* (PDF, DXF / DWG, der
  Schaltschrankaufbau in 3D als STEP, IGES, Parasolid, JT, SolidCraft, glTF oder IFC, Auswertungen, SPS-Tabellen, Exporte von
  Plugins) und die Konnektor-Exporte kommen in den angezeigten Ordner. Eine Datei
  gleichen Namens dort erhält eine neue Version (ausgecheckt, in Teilen hochgeladen,
  mit dem Kommentar eingecheckt; das Auschecken wird rückgängig gemacht, wenn etwas
  fehlschlägt), andernfalls wird die Datei hinzugefügt.
  Ein aus dem Tresor geöffnetes Projekt wird mit *Datei › Speichern (… in Vault einchecken)* wieder eingecheckt.
- **Elemente**: *Artikelverknüpfungen aus Vault-Elementen aktualisieren* findet das
  Vault-Element jedes Projektartikels (über die Elementnummer oder seine Eigenschaft
  *Part Number*) und zeigt die Elementnummern, Revisionen und Lebenszyklusstatus als
  Änderungen des PLM-Konnektors zur Prüfung an, mit derselben Konflikterkennung wie bei
  Dateiimporten.
- Kommandozeile / MCP: `vault_connect`, `vault_browse`, `vault_items`, `vault_download`,
  `vault_open`, `vault_upload`, `vault_sync_items`. Eine MCP-Sitzung meldet sich einmal
  mit `vault_connect` an; die Kommandozeile startet je Aufruf eine Sitzung und nimmt
  Server, Token und Tresor-ID aus `OPENECRAFT_VAULT_URL`, `OPENECRAFT_VAULT_TOKEN` und
  `OPENECRAFT_VAULT_ID` (`vault_connect` zeigt Token und Tresor-ID einer Anmeldung).

```bash
openecraft-cli vault_connect --url https://vault.example.com --user anna --password …
export OPENECRAFT_VAULT_URL=https://vault.example.com OPENECRAFT_VAULT_TOKEN=V:… OPENECRAFT_VAULT_ID=101
openecraft-cli vault_browse --query "Plant 1"
openecraft-cli -p plant.oec vault_upload --folder 42 --format step --comment "Panel layout"
```

- Passwörter werden nicht gespeichert, und das Token wird nur im Arbeitsspeicher
  gehalten. Die Browser-Version benötigt einen Vault-Server (oder einen Reverse-Proxy
  davor), der Cross-Origin-Anfragen von der Adresse des Editors zulässt.
