# Symbole und Bibliotheken

Die mitgelieferten Symbolbibliotheken (IEC, NFPA / JIC, GB, GOST, JIS, CH, Fluidtechnik, R&I, einpolig) und der Symboleditor für eigene Symbole.

## Symbolbibliothek IEC 60617

**Symbolbibliothek IEC 60617** (~330 Symbole): Relaisspulen (AC, Stromstoß, gepolt,
Zeitrelais, Zeitschaltuhren, Zähler, Über- / Unterspannungsrelais),
Schließer-/Öffner-/Wechslerkontakte (voreilend / nacheilend, Wischer, anzugs- /
abfallverzögert), Druck- / Zug- / Schlüssel- / Fuß- / Wahlschalter mit Rückstellung oder
Rastung und Schaltstellungsdiagrammen, Not-Halt mit Dreh- / Zug- / Schlüsselentriegelung,
Nocken- / Rollen- / Druck- / Strömungs- / Füllstand- / Bimetallschalter, induktive,
kapazitive, magnetische und optoelektronische Sensoren, Sicherungen (NH),
Sicherungsschalter und -trennschalter, Trennschalter und Lasttrennschalter,
Leistungsschalter, Fehlerstromschutzschalter, Motorschutzschalter, Überlastrelais, AC- /
DC- / EC-Motoren und Lüfter, Meldeleuchten, Leuchten (L, N, PE), Signalleuchten, Sirenen,
anzeigende, schreibende und zählende Messgeräte, Stromwandler,
1- und 3-phasige Transformatoren (Schaltgruppen) und Spartransformatoren, Gleichrichter
und Umrichter, Klemmen, Spleiße und Leitungsverbinder, SPS-Ein-/Ausgänge, Potenziale, Unterbrechungspunkte sowie
Elektronik: Widerstände, Kondensatoren (auch gepolt), Dioden, Z- und Fotodioden, LEDs,
NPN- / PNP-Transistoren, N-Kanal-MOSFET, Thyristor, Triac, NTC-Thermistor,
Fotowiderstand, Optokoppler und Brückengleichrichter.

## Symbole für Installationspläne

**Symbole für Installationspläne** (IEC 60617-11): Aus-, Wechsel-, Kreuz-, Serien- und
Jalousieschalter, Dimmer, Taster, Leuchtenauslass, Wandleuchte, Einbauleuchte, Strahler,
Leuchtstofflampe und Notleuchte, Steckdosen mit PE (einfach, doppelt, dreifach, mit
Schalter, spritzwassergeschützt, CEE-Drehstrom), Abzweigdose, Geräteanschlussdose, Daten-
und Antennendose, Heizelement, Raumthermostat, Motor, Lüfter, Türsprechstelle, Klingel,
Rauchwarnmelder, Bewegungsmelder, Fenster- oder Türkontakt und Verteiler, jeweils mit
einem Anschlusspunkt für das Kabel oben. Installationsplan-Seiten zeichnen ein
Betriebsmittel mit dem Plansymbol seines Artikels (*Plansymbol* in den Montagedaten des
Artikels, Befehl `set_plan_symbol`, Liste `plan_symbols`) oder dem seiner Art.

## Symboleditor und Bibliotheken

Neben den IEC-Symbolen gibt es NFPA- / JIC-Symbole
(40: Spulen, Zeitrelaisspulen, Kontakte, verzögert schließende und öffnende Kontakte,
Überlastkontakte, Hauptkontakte, Taster, Not-Halt, Wahl-, Fuß-, Grenz-, Schwimmer-, Druck-,
Temperatur-, Strömungs- und Näherungsschalter als Schließer und Öffner, Leistungsschalter,
Trennschalter, Sicherungen, Meldeleuchten,
Hupen, Magnetspulen, Steuertransformatoren, Motoren, Widerstände mit der Zickzacklinie und
Kondensatoren mit der gebogenen Platte), Fluidtechnik-Symbole (ISO 1219: Pumpen, Kompressor, Hydraulikmotor, einfach und
doppelt wirkende Zylinder, 3/2-, 4/2- und 5/2-Wegeventile, Rückschlag-, Druckbegrenzungs-,
Kugel- und Stromregelventile, Druckregler, Wartungseinheit, Filter, Speicher, Kühler,
Manometer, Behälter, Schalldämpfer), einpolige / Übersichtssymbole (Querverweise auf das
Betriebsmittel, nicht Teil
der Netzliste) und Black Boxes / SPS-Boxen. Nationale Sätze für China (GB), Russland und
die GUS (GOST) und Japan (JIS) tragen die Kennbuchstaben nach GB/T 7159 (`KM`, `KA`,
`QF`, `SB`, `HL` …), GOST 2.710 (`KM`, `KK`, `QF`, `SB`, `HL` …) und JIS C 0401
(`MC`, `MCCB`, `PBS`, `PL`, `THR` …), sodass platzierte Betriebsmittel als `-KM1`,
`-MCCB1` nummeriert werden; gezeichnet sind sie wie die IEC-Symbole, die GB/T 4728 und
JIS C 0617 übernehmen
(die ESKD-Proportionen der GOST-Zeichnungen werden nicht nachgebildet). Der Schweizer Satz
(CH) zeichnet die Klemme, die PE- und N-Klemme und die Klemme mit vier Anschlusspunkten
quadratisch statt rund; sie behalten den Kennbuchstaben `X` und verhalten sich in
Klemmenleisten, Nummerierung und Berichten wie die IEC-Klemmen. Eigene Symbole werden im Symboleditor gezeichnet
(Linien, Polylinien, Polygone, Bögen, Halbkreise, Rechtecke, Kreise, Texte, Kennzeichen- / Beschriftungsfelder, Anschlusspunkte im
4-mm-Raster, Funktion wie Hauptfunktion, Kontakt, Klemme, SPS-Punkt) oder von einem
mitgelieferten Symbol kopiert; sie werden im Projekt gespeichert und als
Bibliotheksdateien ausgetauscht.

Ein Symbol kann **Eingaben** haben: Parameter wie die Anzahl der Steckplätze oder USB, jeweils
mit einer Art (ja / nein, Zahl, Text), einer Vorgabe und den möglichen Werten. Im Symboleditor
bekommen Anschlusspunkte und Grafiken eine Bedingung darüber (`usb`, `outlets >= 2`): Sie sind
da, solange sie gilt, und eine Vorschau zeigt jede Kombination. Die Eigenschaften eines
platzierten Symbols zeigen seine Eingaben als Felder (Befehl `set_symbol_inputs`). Eine
Änderung behält Kennzeichen und Leitungen; eine, die einen Anschlusspunkt mit einer Leitung
entfernen würde, wird abgelehnt und nennt die Leitung. Das Installationssymbol *Steckdose, 1-
bis 4-fach* zeichnet so einfach bis vierfach mit und ohne USB und IP44. Die Prüfung *Eingaben
von Symbolen* listet Eingaben ohne Wert.

Die Liste der Normen des Projekts entscheidet, wie die mitgelieferten Symbole gezeichnet
werden (Befehl `set_standards`, mit `--kind symbol` auch nur für Symbole): mit `ch` vorn
wird jede Klemme quadratisch gezeichnet, mit `nfpa` erhalten Spulen, Kontakte, Taster,
Schalter, Leistungsschalter, Sicherungen, Leuchten, Ventile, Widerstände und Kondensatoren
ihre NFPA-Zeichnungen. Die
platzierten Symbole bleiben, wie sie sind, und ihre Anschlusspunkte verschieben sich nicht.
Ein Symbol, das die Liste nicht zeichnet, wird gezeichnet, wie IEC es zeichnet, und die
Prüfung *Elemente aus Normen weiter unten in der Liste* nennt es;
`pin_library_item --kind symbol` hält ein Symbol in einer anderen Norm. GB, GOST und JIS
zeichnen wie IEC; ihre Kennbuchstaben sind die Schemata von Kennbuchstaben GB/T 7159,
GOST 2.710 und JIS C 0401. Das Einfügezentrum bietet die alten Schlüssel der nationalen
Sätze und der NFPA-Symbole mit IEC-Gegenstück (`gb_coil_km`, `ch_term`, `nfpa_no`) nicht
mehr an: Seiten, die sie setzen, werden wie bisher gezeichnet, und `adopt_standard_keys`
schreibt sie auf die IEC-Schlüssel um und stellt ihre Norm nach vorn, solange das Projekt
nur einen Satz verwendet und nichts anders gezeichnet würde.

**US-Konventionen** sind in einem neuen Projekt aus, es ist metrisch. *Datei › Neu ›
Neues Projekt aus Vorlage* hat die Option *US: Zoll, NFPA-Symbole und Leitersprossen* (Befehl
`adopt_us_conventions`): Längen, Koordinaten und neue Bemaßungen werden in Zoll angegeben
(Projekteigenschaft *Maßeinheiten*), der Schaltschrankaufbau zeigt Zoll, die NFPA-Symbole kommen vor den anderen Normen, und
die Seiten ohne eigenen Rahmen erhalten den Rahmen *Tabloid Leiter (NFPA)* (11 x 17 in).
Seine Zeilen sind Sprossen, nach der Seite nummeriert, die linke Leiter hinab und dann die
rechte: Seite 20 hat die Sprossen 2001 bis 2030 und 2031 bis 2060, und Querverweise und
Gerätenummern nach Position nennen die Sprosse. Im Editor der Plotrahmen macht
*Leitersprossen* jeden Rahmen zu einem solchen, mit der ersten Sprosse (0 oder 1) und der
Wahl, ob die Nummern mit der Seite beginnen. Die Spaltenleiste und die Zeilenleiste haben je
ein eigenes Maß (*Spalten- / Zeilenleisten*; `strip` und `row_strip` von `set_frame`), sodass
die Sprossennummern Platz haben, ohne dass die Spaltenleiste hoch wird.

**Eine Leiter an beliebiger Stelle einer Seite** wird mit *Einfügen › Text › Leitersprossen*
platziert und braucht keinen Leiterrahmen. Sie ist ein Text, der an jeder ihrer Sprossen
steht, vom angeklickten Punkt abwärts, und wird als Ganzes ausgewählt, verschoben, kopiert
und gelöscht. Ihre Eigenschaften geben die erste Sprosse an (eine beliebige Nummer, sodass
eine zweite Leiter die erste fortsetzen kann), die Anzahl der Sprossen, ihren Abstand und ob
die Nummern mit der Seite beginnen; `{rung}` im Text ist die Nummer. Querverweise und
Gerätenummern nach Position nennen ein Symbol nach der Sprosse links von ihm: von den Leitern
links davon zählt die nächste, die auf seiner Höhe eine Sprosse hat, wobei jede Sprosse bis
zur Hälfte des Abstands zur nächsten reicht. Neben, über und unter allen Leitern gibt der
Plotrahmen den Ort an wie bisher. Mit Leitern von 10 Sprossen im Abstand von 20 mm am linken
Rand (ab 1) und in der Mitte (ab 11) der Seite 20 ist eine Spule rechts der mittleren Leiter
an deren dritter Sprosse `/2013`. Eine Leiter ist kein Betriebsmittel: sie hat kein
Kennzeichen und steht in keiner Betriebsmittelliste. Befehlszeile / MCP: `add_text` und
`update_text` mit `rungs` (wie viele; 0 macht daraus einen gewöhnlichen Text),
`rung_distance`, `first_rung` und `rungs_after_page`.

**Symbol bearbeiten** im Kontextmenü eines platzierten Symbols oder, für das ausgewählte,
unter *Stammdaten › Symbole* öffnet den Symboleditor mit seiner Definition: eine Änderung dort gilt für jede Platzierung des Symbols im
Projekt.
Ein eingebautes Symbol wird an einer Kopie geändert: **Symbol ins Projekt kopieren und bearbeiten** im Kontextmenü kopiert es in die
Symbole des Projekts, zeichnet die ausgewählten Symbole mit der Kopie und öffnet sie im Symboleditor
(`copy_symbol_to_project`); sie behalten die Funktionsdefinition des eingebauten Symbols, sodass Prüfungen, Auswertungen und
die Simulation sie wie zuvor behandeln. Für alle Platzierungen auf einmal listet der Symboleditor die eingebauten Symbole,
die die Seiten verwenden: **In das Projekt kopieren und alle N Platzierungen bearbeiten** zeichnet jede von ihnen mit einer
Kopie, ein Rückgängig-Schritt (`copy_symbol_for_all`); Platzierungen auf freigegebenen Seiten, auf Seiten, die ein anderer
Benutzer hält, und auf Seiten, die ein Arbeitsabschnitt behält, bleiben, wie sie sind; der Editor nennt vorher, wie viele ein Abschnitt behält.
**Importieren… › Zeichnung oder Bild (DXF, DWG, SVG, PNG, JPEG)…** importiert eine Zeichnung (DXF, DWG, SVG) oder ein Bild (PNG, JPEG): ein Dialog
fragt nach der Größe (Maßstab, Breite oder Höhe; die Proportionen bleiben) und ob daraus ein neues, nach der Datei
benanntes Symbol wird oder ob sie an das geöffnete angehängt wird. Ein Bild wird zu einem Bild von 40 mm Breite,
wenn nichts anderes gewählt ist, eine Zeichnung zu ihren Linien, Formen und Texten in der Größe der Datei (eine SVG-Zeichnung
nach `width`, `height` und `viewBox`, ohne Einheit in Pixeln von 1/96 Zoll); die linke obere
Ecke ist der Einfügepunkt, die Anschlusspunkte werden danach darauf gesetzt. Der Befehl
`create_symbol_from_image` tut dasselbe (nicht für DWG) mit einer eigenen Größe und benannten
Anschlusspunkten (`pins` als `VIN:0,8;GND:40,8`, in mm von der linken oberen Ecke, y nach
unten, im 4-mm-Raster, jeder mit eigenem Namen und eigenem Punkt); er antwortet mit dem,
was dem Symbol noch fehlt. Die Formen einer Zeichnung behalten
ihre Farben, Linienbreiten und Linienarten. Eine Bilddatei darf bis zu
4 MiB groß sein.
**DXF:** *Exportieren… › Das ausgewählte Symbol als DXF-Zeichnung* schreibt das ganze
Symbol für andere CAD-Programme: Linien, Umrisse, Kreise, Füllungen und Texte mit ihren Farben und
Linienbreiten, einen dynamischen Text und jede Zeile eines Attributblocks als Text wie `<LABEL>`,
die Anschlusspunkte als Blöcke `OEC_PIN` mit Feldern und die Brücken als Linien der Ebene
`OEC_BRIDGE`; was kein Objekt einer Zeichnung aufnimmt, etwa Bedingungen, steht in verborgenen
Feldern. Bei einem Symbol mit PNG- oder JPEG-Bildern fragt ein Dialog, ob sie als Dateien neben der
Zeichnung geschrieben werden oder die Zeichnung eine Datei mit Platzhaltern ist. Der Dialog bietet
auch die **Rasterpunkte** um das Symbol an, um Anschlusspunkte im CAD-Programm auszurichten: Sie
liegen auf dem gesperrten Layer `OEC_GRID` und werden nie zurückgelesen. *Importieren…*
liest eine solche Zeichnung zurück, auch nach Änderungen in einem CAD-Programm, und die
Zeichnung jedes anderen Programms als Grafik eines neuen Symbols; enthält das geöffnete
Symbol Objekte, fragt der Editor, ob die Zeichnung daran angehängt wird. Eine Zeichnung
darf bis zu 20 MB und 50.000 Objekte haben.
**SVG:** *Exportieren… › Das ausgewählte Symbol als SVG-Zeichnung* schreibt das Symbol für Zeichenprogramme
und Webseiten, seine Bilder in der Datei. *Importieren… › Zeichnung oder Bild (DXF, DWG, SVG, PNG, JPEG)…* liest eine solche Zeichnung als ganzes
Symbol zurück, mit Anschlusspunkten und Einstellungen, auch wenn ein anderes Programm sie geändert hat. Die Texte
neben einem Anschlusspunkt sind seine Bezeichnung und seine Felder; wer sie ändert, ändert den Anschlusspunkt:
`DESIGNATION_SIDE` (`auto`, `left`, `right`, `above`, `below`), `CONTACT_DIRECTION` (`all` oder einige von
`up right down left`), `INTERNAL` (`yes`, `no`), `FLUID_PORT` (`none`, `supply`, `pressure`, `working`, `exhaust`,
`return`, `pilot`, `suction`, `leakage`, `measuring`, `passage`) und `WHEN` (seine Bedingung). Eine kopierte Gruppe
ist ein neuer Anschlusspunkt. Inkscape zeigt die Ebenen *Graphics*, *Bridges* und *Connection points*; eine Linie auf
*Bridges* von einem Anschlusspunkt zu einem anderen ist eine Brücke. Mit *Rasterpunkte* kommt das
Raster als gesperrte Ebene dazu, die nicht importiert wird.
Aus anderen Zeichnungen
kommen Verläufe als Umrisse; Transparenz, Filter und Masken werden nicht gelesen.
Ein ausgewähltes Element zeigt **Griffe** wie die Formen einer Seite: die Ecken und
Kantenmitten von Rechtecken, die Ecken von Bildern (das Seitenverhältnis bleibt), die
Enden und Eckpunkte von Linien und Polylinien, Enden und Mitte eines Bogens, vier Punkte eines Kreises für seinen
Radius. Sein runder **Drehgriff** dreht es in Schritten von 15° (1° mit gehaltener
Alt-Taste): Grafiken und Bilder um ihre Mitte, Texte, Felder und Attributblöcke um ihre
Position. Breite und Höhe von Rechtecken und Bildern und die Länge von Linien lassen sich
in seinen Eigenschaften eintippen.
Ein Rechteck, Polygon oder Kreis hat eine **Kontur** und eine **Füllung** mit je eigener Farbe; die
Kontur hat eine Linienbreite, kann gestrichelt sein und bei einer gefüllten Form entfallen. Solange ein
Zeichenwerkzeug gewählt ist, gelten die Eigenschaften für das, was es als Nächstes zeichnet; bei
mehreren ausgewählten Elementen zeigen sie, was alle haben, und eine Änderung gilt für alle.
Das Kontextmenü der Auswahl ändert ihren Platz in der Zeichenreihenfolge (**Reihenfolge**) und richtet sie
aus (**Ausrichten**, **Verteilen**); solange nichts ausgewählt ist, zeigt der Bereich die Eigenschaften des Symbols selbst.
Ein **Artikelbild** (Werkzeug *Artikelbild*, zwei Ecken seines Bereichs) hält den Platz
für das Produktbild eines Artikels des Betriebsmittels frei, wie ein Feld den eines
Textes: das Bild seines Hauptartikels, des Artikels an einer Position seiner
Artikelliste oder des Artikels der Funktion. Das Bild füllt so viel des Bereichs, wie
sein Seitenverhältnis zulässt, mittig und aufrecht, sodass ein Symbol auf einer
Übersichts-, Netzwerk- oder Busseite jeden Artikel zeigt; ein Artikel ohne Bild zeigt
das dafür gewählte Ersatzbild oder nichts. Es wird auf der Seite und in den PDF- und
SVG-Exporten gezeichnet (ein DXF-Export enthält seinen Rahmen) und folgt einem neuen
Bild des Artikels sofort.
Ein platziertes Symbol der Bibliothek (ein eigenes oder ein importiertes EPLAN-Symbol)
lässt sich größer oder kleiner zeichnen: **Maßstab** in seinen Eigenschaften (oder
`update_symbol` mit `scale`, 0,1 bis 10)
skaliert seine Grafik und seine Anschlusspunkte, während seine Texte ihre Größe behalten,
sodass importierte Symbole zur Zeichnung passen; die Leitungen an seinen Anschlusspunkten
folgen.
Ein platziertes Symbol lässt sich durch ein anderes Symbol der Bibliothek **ersetzen**:
**Symbol ersetzen…** im Kontextmenü der ausgewählten Symbole oder die Schaltfläche neben
dem Namen in ihren Eigenschaften öffnet eine Auswahl mit einer Vorschau jedes passenden
Symbols, die der gleichen Kategorie zuerst und, sofern nicht abgeschaltet, die mit gleich
vielen Anschlüssen und der gleichen Funktionskategorie (Kontakte für einen Kontakt);
Symbole mit mehr Anschlüssen und zurückgezogene werden nicht angeboten; eine Suche mit `*` und `?` grenzt sie ein, ein Doppelklick oder die
Eingabetaste ersetzt, alle ausgewählten Symbole in einem Rückgängig-Schritt
(`update_symbol` mit `symbol`, `list_symbol_replacements` listet die passenden Symbole). Sein
Betriebsmittelkennzeichen, seine Bezeichnung (SPS-Adresse, Klemmennummer), sein
Funktionstext, seine Anschlussbezeichnungen, die platzierten Eigenschaften und die
Artikel bleiben, und die Leitungen an seinen Anschlusspunkten folgen denen des neuen
Symbols in ihrer Reihenfolge. Ein Symbol der Bibliothek übernimmt den Maßstab des
alten, sofern sein Schlüssel keinen anderen angibt (`user:x@0.5`). Anschlusspunkte, die
das neue Symbol nicht hat, lassen ihre Leitungen offen; eine Funktionsdefinition, die
nicht zum neuen Symbol passt, wird entfernt. Potenziale, Unterbrechungsstellen,
Verbindungsknoten und Grafiken werden nur mit Symbolen ihrer eigenen Art getauscht, da
ihre Bezeichnung das Netz benennt; Geräteboxen und Symbole, deren eigenes
Bibliothekssymbol fehlt, werden nicht getauscht.
Ein Symbol, das nicht mehr verwendet werden soll, wird **zurückgezogen**: **Zurückgezogen: nicht mehr zum Platzieren
angeboten** in seinen Eigenschaften im Symboleditor (Befehl `retire_symbol_definition`, mit `retired` false wird es wieder
angeboten). Das Einfügezentrum, seine Favoriten und Symbol ersetzen lassen es weg, auch wenn genau sein Name gesucht wird;
der Symboleditor führt es weiterhin auf. Die Seiten, auf denen es platziert ist, bleiben, wie sie sind, und werden kopiert
und eingefügt; ein Befehl, der seinen Schlüssel nennt, platziert es, ebenso die Artikel und Makros, die es verwenden.
`list_symbols` nennt es nur bei der Suche nach genau seinem Schlüssel oder Namen, mit `retired`. Ein in der Stammbibliothek
zurückgezogenes Symbol ist mit dem nächsten Abgleich auch im Projekt zurückgezogen; eine Kopie davon (*Duplizieren*) ist es nicht.
**Löschen** im Symboleditor entfernt ein Symbol, das nicht platziert ist (Befehl `delete_symbol_definition`). Nennen Artikel
des Projekts es, in einer Funktion, als eigenes Symbol oder auf Installationsplänen, listet der Editor sie vorher auf und
fragt nach; der Befehl listet sie in seiner Antwort (`parts`). Die Artikel behalten den Schlüssel, und das eingebaute Symbol
der Art steht dafür. Ein neuer Name (`rename_symbol_definition`) ändert an den Artikeln nichts, denn sie nennen das Symbol
mit seinem Schlüssel.
**Alle N Symbole dieses Typs ersetzen** in dieser Auswahl ersetzt stattdessen alle
Platzierungen dieses Symboltyps im Projekt (ein Maßstab wird übergangen), jede
behält ihren Maßstab, in einem Rückgängig-Schritt (`replace_symbol_for_all`); Platzierungen auf freigegebenen
Seiten, auf Seiten, die von anderen Benutzern gesperrt sind, und auf Seiten, die ein Arbeitsabschnitt hält, bleiben
unverändert; die Auswahl nennt vorher, wie viele ein Abschnitt hält.
Ohne etwas auf den Seiten zu markieren, listet der Bereich **Symbole massenweise ersetzen**
(Menüband **Stammdaten**, Gruppe **Symbole**, oder **Ansicht › Fenster**) jedes im Projekt
platzierte Symbol mit der Anzahl seiner Platzierungen (`list_symbol_types`). Wird eines
gewählt, listet er seine Platzierungen nach Seiten mit ihren Betriebsmittelkennzeichen und
Funktionstexten, alle angehakt: **Keine**, **Alle**, **Nur aktuelle Seite** und das Kästchen
einer Seite ändern das, **Anzeigen** springt zu einer Platzierung. Die Symbole, die zu allen
passen, werden wie in der Auswahl angeboten, und **N Symbole ersetzen** zeichnet die
angehakten Platzierungen in einem Rückgängig-Schritt mit dem gewählten; Platzierungen auf
freigegebenen und generierten Seiten und auf von anderen Benutzern gesperrten Seiten werden
gezählt und bleiben unverändert.
**In anderer Darstellungsart platzieren** (Kontextmenü eines ausgewählten Symbols eines
Betriebsmittels oder das Menüband neben **Symbol ersetzen…**) zeichnet seine
Funktion ein weiteres Mal: Der nächste Klick auf eine Seite platziert das Einliniensymbol
eines Mehrliniensymbols (oder umgekehrt), auf einer Übersichtsseite das eigene Symbol der
Funktion. Das neue Symbol zeigt die Daten der Funktion (`place_function`); eine Ablehnung
(eine schon gezeichnete Art, eine Seite, die sie nicht zulässt) wird gezeigt.
Der Wert einer Zeile eines Attributblocks kann berechnet werden: Eine **Blockeigenschaft**
des Projekts hat ein Format. **Format…** (in der Zeile des Attributblocks, in der
**Eigenschaftsdatenbank** oder im Menüband) bearbeitet es als Text oder, auf der
Registerkarte **Elemente**, als Liste seiner Teile und Variablen: Jede Zeile hat ihr Feld,
eine Eigenschaftsauswahl für eine Eigenschaft und Knöpfe zum Verschieben und Löschen;
**Eigenschaft hinzufügen** fügt eine Eigenschaft als neuen Teil an, und **Hinzufügen** bietet
Texte, Funktionen, Bedingungen, einen **Trenntext** (in einem Join) und Variablen. Fehler und
die geschätzten Schritte erscheinen bei jeder Änderung; ein Speichern ist ein Rückgängig-Schritt.

Ein Format kann auch eine **Liste** definieren, etwa die E/A-Punkte einer Karte oder die Anschlusspunkte eines
Betriebsmittels: Es beginnt mit `each point in connection_points`, und jede weitere Zeile ist ein Teil eines Eintrags
(`name: point.name`). Jeder Eintrag hat dann eigene Texte (`user.points[2].name`). Das Eigenschaftsraster zeigt die Liste
in einer Zeile, die sich zu ihren Einträgen öffnet, und **Alle platzieren** unter **Eigenschaftsplatzierung** setzt alle Texte in Zeilen
neben das Symbol. Die Registerkarte **Galerie** der **Eigenschaftsdatenbank** hat vorgefertigte Formate, etwa eine
SPS-E/A-Tabelle, eine SPS-E/A-Liste oder die Verdrahtung eines Betriebsmittels, mit einer Vorschau; eines gehört erst
nach **Zum Projekt hinzufügen** zum Projekt.

Die Registerkarte **Eigenschaftsdefinitionen** zählt, wo jede Benutzereigenschaft verwendet wird, und filtert die Liste
nach verwendeten, unbenutzten oder veralteten. **Verwendung suchen** listet die Objekte mit einem Wert und die Formate,
Bibliothekselemente, Einstellungen und Revisionen, die die Eigenschaft nennen; **Anzeigen** geht zu einem Objekt auf
seiner Seite. **Unbenutzte entfernen** entfernt genau die Eigenschaften, die nichts verwendet, in einem
Rückgängig-Schritt; eine verwendete kann nicht gelöscht werden. Eine als **Veraltet** markierte Eigenschaft behält und
zeigt ihre Werte, wird aber nicht mehr zur neuen Verwendung angeboten.

Der Funktionstext enthält nur, was eingegeben wurde. **Automatischer Funktionstext** zeigt diesen Text und, wo keiner
eingegeben wurde, was ein Format ergibt; ohne Format ist es der Pfadfunktionstext der Spalte. **Format des automatischen
Funktionstexts** wird für das Projekt, in einer Funktionsdefinition oder für eine einzelne Funktion gesetzt. Mit
`connection_points.signal_target` folgt es dem Signal durch Klemmen, Stecker und Abbruchstellen, auch auf andere Seiten,
bis zum ersten Betriebsmittel, das es unterbricht: Ein SPS-Eingang zeigt dann den Text seines Sensors.
`enter_automatic_function_texts` trägt die Texte ein, wo keiner eingegeben ist, damit sie bei Änderungen der Schaltung
bleiben.

Auch der Symboleditor zeigt die Einträge einer Liste: Wählen Sie einen für eine Zeile eines Attributblocks, und
**Wiederholen** kopiert die ausgewählten Texte, Rahmen und Linien für die folgenden Einträge, wie unten für die
E/A-Punkte. **Position als Querverweis** ist der Ort einer Funktion so kurz wie ein Querverweis auf der Seite, die ihn
zeigt (`/4.2`).

Das Symbol einer SPS-Karte oder ihre Übersicht kann die E/A-Punkte des Betriebsmittels zeigen: **E/A-Punkt: Adresse
[n]**, **E/A-Punkt: Beschreibung [n]** und **E/A-Punkt: Position [n]** sind die Adresse, der Funktionstext und der
Querverweis des n-ten Punkts, nach Adresse sortiert. Sie folgen den Punkten, an denen die Werte geändert werden; eine
Nummer, zu der die Karte keinen Punkt hat, zeigt nichts. Ein Symbol mit allen Kanälen einer Karte zeigt stattdessen
die Adresse und den Kommentar seines n-ten Kanals, ohne Position. Die Position ist ein Link zum Punkt: Strg + Klick im
Editor, ein Klick im PDF. **Texte eines E/A-Punkts hinzufügen** (Kontextmenü des Symboleditors) setzt die drei Texte
des nächsten Punkts. Sind sie ausgewählt, kopiert **Wiederholen** unter **E/A-Punkte** die Auswahl, auch Rahmen und
Linien, für die angegebene Anzahl der Punkte und im angegebenen Abstand.

## Ein Symbol beitragen

Die mitgelieferten Symbole sind Bibliotheksdateien im Quellcode, eine JSON-Datei pro Symbol im Ordner seiner Norm:
`crates/openecraft-model/library/<standard>/symbol/` (`iec`, `nfpa`, `ch` oder `general`). Zur Laufzeit werden sie nur
gelesen; ein Projekt ändert eine Kopie davon. Ein neues mitgeliefertes Symbol ist eine solche Datei, seine
Artikelnummer und die Übersetzungen seines Namens; es braucht keine Änderung am Rust-Code:

1. Das Symbol im Symboleditor eines Projekts zeichnen und dort prüfen (Anschlusspunkte im Raster, Funktion,
   Kennbuchstabe).
2. **Als mitgeliefertes Symbol exportieren…** unter seinen Eigenschaften: Norm, Schlüssel (Standard: der Schlüssel
   ohne `user:`), Kategorie des Einfügezentrums und für ein Gerät die Funktionsvorlage (Standard: die des integrierten
   Symbols, das es kopiert) wählen, dann **Exportieren…**. Die Datei ist die, die ein Projektordner für das Symbol unter
   diesem Schlüssel schreibt, ohne seine Bibliothek und seinen Sortierschlüssel.
3. Die Datei in den Ordner ihrer Norm legen. Die Reihenfolgedatei `symbol.order.json` daneben kann bleiben, wie sie
   ist: Ein Symbol, das sie nicht nennt, folgt den genannten.
4. `cargo run -p openecraft-model --example number_items` gibt dem Symbol seine feste Artikelnummer, eine Zeile am Ende
   von `crates/openecraft-model/src/item_schemes/symbols.tsv`.
5. Den Namen des Symbols mit seiner deutschen, französischen und spanischen Übersetzung in eine Katalogdatei eintragen
   (`crates/openecraft-i18n/src/catalog/common/required.tsv`) und `cargo run -p openecraft-i18n --example tidy`
   ausführen.
6. Einen Pull Request mit diesen Änderungen öffnen; `cargo test` prüft die Datei (kanonisch, nach ihrem Schlüssel
   benannt, im Ordner ihrer Norm), ihre Nummer und ihren Namen.

Die Kommandozeile macht dasselbe:

```
openecraft-cli -p plant export_symbol_file --key user:acme_lamp --folder crates/openecraft-model/library --standard iec --category loads --function_kind Signal
```

Ein Schlüssel, den ein mitgeliefertes Symbol in anderen Normen hat, ergibt eine weitere Zeichnung davon in der
gewählten Norm, wie es die quadratischen Schweizer Klemmen von `ch` sind: Sie behält die Anschlusspunkte des
Schlüssels (dieselben Bezeichnungen an denselben Stellen), seine Funktionsvorlage und seine Klasse, damit ein Projekt,
das seine Norm wechselt, seine Verbindungen behält, und sie behält die Artikelnummer des Schlüssels. Abgelehnt werden
ein Schlüssel, den die gewählte Norm schon zeichnet, in `general` ein Schlüssel, den eine andere Norm zeichnet
(Allgemein enthält die Symbole, die keine andere Norm zeichnet), ein alter Schlüssel eines nationalen Satzes oder von
NFPA, ein Symbol mit Problemen, die der Editor zeigt, die Kategorie *Benutzersymbole* und ein Gerätesymbol ohne
Funktionsvorlage.

Die Dateien sind die einzige Quelle der mitgelieferten Symbole: Ein mitgeliefertes Symbol wird in seiner Datei
geändert, und von dort wird sein Name gegen den Katalog und die Schriften geprüft. Die alten Schlüssel der nationalen
Sätze und von NFPA (`gb_coil_km`, `ch_term`, `nfpa_no`) stehen in `symbol.aliases.json` neben dem Ordner der Norm,
deren Zeichnung sie nennen.
