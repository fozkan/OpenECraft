# Artikelverwaltung

Die Artikeldatenbank, die sich alle Projekte teilen (EPLAN-Stil): kaufmännische,
technische und Montagedaten, Funktionsvorlagen, Anschlusspunkte, 2D- / 3D-Grafik und der
Import von Herstellerdaten. Zwischen Installationen werden Artikel über den
[Artikelserver](../parts-server.md) geteilt.

## Artikeldatenbank

Eine globale **Artikeldatenbank**, die sich alle Projekte teilen (Baum aus
Produkthauptgruppe / Gruppe / Untergruppe, Filter), mit allgemeinen, kaufmännischen
(Preis, Preiseinheit, Verpackungseinheit, Mengeneinheit), technischen und Montagedaten
(Abmessungen, Gewicht), Zubehör und einer **Funktionsvorlage** je Artikel (z. B. Spule
A1/A2, Hauptkontakte, 13/14 Schließer). Die Datenbank liegt
in einem **Artikelordner**: eine Datei je Artikel, sein Bild und 3D-Modell daneben (der
Ordner `parts/default/` der App-Daten auf dem Desktop, ein Ordner des privaten
Dateisystems im Browser). Eine Artikelnummer bleibt genau so, wie sie angegeben ist,
auch mit einem `/`, das Herstellerartikelnummern oft haben (`TB.LNPG/M63`,
`WAGO.750-306/000-005`, `PXC.0825670`, `PXC.0825670:/`, `FES.5111184`,
`HAR.09140060313`, `RIT.3584000`, `SLZ.10.01.29.00396`,
`PXC.SAC-4P-M12MS-M8FS SH BK/.../.`). Die Datei des Artikels schreibt `/`, `\` und
einen Punkt am Anfang oder Ende als `%2F`, `%5C` und `%2E`
(`parts/TB/LNPG%2FM63.json`); gelesen wird die Nummer aus der Datei, nie aus ihrem
Namen. Eine Nummer darf nicht leer sein oder nur aus Punkten bestehen, kein Steuerzeichen enthalten und nicht mit
Leerzeichen beginnen oder enden. Hat der Hersteller einen bekannten Code
(`PXC` für Phoenix Contact, `WAGO`, `SE` für Schneider Electric), beginnt die Nummer mit
diesem Code. Bestellnummer und Typnummer sind beide erforderlich: die Nummer ist dieses
Präfix, ein Punkt und die Bestellnummer. Jeder Hersteller hat eine eindeutige Bestellnummer,
den Bestellcode, daher ist die Artikelnummer immer dieses Präfix, ein Punkt und die
Bestellnummer. Manche Hersteller, etwa Phoenix Contact, WAGO und Balluff, geben zusätzlich
eine eigene Typnummer an, die beschreibende Produktbezeichnung, die oft Produkteigenschaften
kodiert und sehr lang werden kann, allerdings nicht immer. Hat ein Hersteller nur eine
Kennung, wiederholt die Typnummer die Bestellnummer. Beschriftungen, Stücklistensummen,
die Auswertung von Baureihe und Auslösekurve sowie IFC- und EPLAN-Exporte können die
Bestellnummer, die Typnummer oder beide verwenden, daher ist es sicherer, den Wert in
beide Felder zu kopieren, statt `type_number` leer zu lassen. Eine leere `type_number`
kann außerdem wie fehlende oder unbekannte Daten wirken, während das Kopieren von
`order_number` klar macht, dass der Hersteller keine eigene Typnummer hat. Die
Qualitätsprüfung der gemeinsamen Kataloge lehnt einen Artikel ab, der dem nicht folgt.
Eigene Artikel dürfen unvollständig bleiben;
die Prüfung warnt dann, und der Artikel lässt sich weiter eingeben und speichern. Die
OpenECraft-Artikelverwaltung zeigt diese Warnungen, während der Artikel bearbeitet wird. *Einstellungen › Artikeldatenbank* listet die Artikelordner:
einer ist aktiv, ein weiterer (ein Git-Checkout, eine Freigabe) lässt sich hinzufügen und
aktivieren. *Artikeldatenbank zurücksetzen…* beginnt einen neuen leeren Ordner und behält
den bisherigen. Der erste Start einer Version mit Artikelordnern verschiebt die Datenbank,
die eine frühere Version hielt, dorthin. Artikel, die der Ordner nicht unverändert halten
kann, werden genannt, und ihre ursprünglichen Daten bleiben darin in `not-moved.json`. Ein Artikelordner öffnet sich aus seinem
Suchindex (`.cache/parts-index.json`, aus den Artikeldateien neu gebaut, wenn er fehlt):
eine Artikeldatei wird gelesen, wenn der Artikel gezeigt, bearbeitet oder verwendet
wird, so öffnet sich auch eine große Datenbank schnell.

- **Zubehör**, das nur mit anderen Artikeln funktioniert (Hilfs- und Meldekontakte,
  Kontaktblöcke, Registerkarte *Zubehör*): Ein Artikel listet sein Zubehör, ein Zubehör
  kann die Artikel nennen, zu denen es passt (*Passt zu diesen Artikeln*) – jede Seite
  stellt das Paar her, sodass ein Zubehör vielen Artikeln dient und die Daten eines
  Herstellers eines hinzufügen können, ohne dessen Hauptartikel zu ändern (der
  Meldekontakt Hager CZ001 nennt den FI-Schutzschalter CCA216D, der CDA440D
  nennt den CZ001). Ein Zubehör ist als solches gekennzeichnet und sagt, wo es montiert
  wird: auf der Front (in der Tiefe gestapelt), auf der linken oder rechten Seite (neben
  dem Artikel auf der Schiene), unter dem Artikel als Sockel, auf dem er steht (das
  Bausteinmodul univers N unter dem
  NH1-Sicherungslasttrennschalter Hager LT153: Das Betriebsmittel übernimmt die
  Grundfläche des Moduls, der Artikel sitzt mittig davor), in den Artikel eingebaut (der
  Unterspannungsauslöser und der Hilfsschalter in den Steckplätzen des
  h3+-Leistungsschalters HNT161GR: kein eigener Platz, ihre Klemmen sind am Schalter, und
  ihre neben dem Schalter gezeichneten Spulen sind Funktionen des Zubehörs, keine zweite
  Hauptfunktion) oder gar nicht.
  Mehrere eines Sockelartikels liegen nebeneinander entlang der längeren Seite des
  Artikels (die Stromwandler Hager LVZW150, hinter den drei Polen einer
  NH-Sicherungslasttrennschalterleiste LVSG eingeklipst), verschiedene Sockelartikel aufeinander. In einem Projekt bietet die Registerkarte *Artikel* des Betriebsmittels das Zubehör an, das zu
  seinen Artikeln passt (*Zubehör hinzufügen*), und zeigt den Artikel, auf dem jedes
  sitzt; seine Funktionen kommen zu den Kontakten des Betriebsmittels hinzu; die Prüfung
  `accessories` meldet ein Zubehör an einem Betriebsmittel ohne einen Artikel, zu dem es
  passt; der Schaltschrankaufbau und die 3D-Ansicht zeichnen es an seinem Platz mit
  eigenen Klemmen, und das Betriebsmittel wird breiter oder tiefer. Zubehör, ohne das der
  Artikel nicht arbeitet, ist als *Gefordert* markiert: Die Auswahl des Artikels für ein
  Betriebsmittel fügt es hinzu, außer die Einstellung `project.skip_required_accessories`
  ist an, und die Prüfung `required_accessories` meldet ein Betriebsmittel, dem es fehlt.
  Das Platzieren des Artikels
  als neues Betriebsmittel fügt es im selben Rückgängig-Schritt ebenfalls hinzu und meldet, wie viel
  optionales Zubehör wählbar ist; die Artikelauswahl listet beides neben dem Artikel. Eine
  **Zubehörliste** (*Neue Zubehörliste*) ist ein benannter Datensatz im Artikelbaum, der Zubehör mit
  Mengen enthält und auf den viele Artikel verweisen, sodass sie einmal bearbeitet wird. Eine
  erforderliche Liste mit *Liste komplett einfügen* bringt ihr gesamtes Zubehör mit, jede andere
  erforderliche Liste verlangt eines davon, und die Wahl der Liste fügt alles hinzu. Erforderliches
  Zubehör wird für die Menge hinzugefügt, die der Artikel beim Platzieren oder Wählen hat; eine spätere
  Änderung der Menge lässt es unverändert. Ein Zubehör und
  eine Zubehörliste können kein eigenes Zubehör haben. Befehlszeile / MCP:
  `list_accessories`, `add_accessory`, `add_accessories`, `list_accessory_lists`,
  `set_accessory_list`, `set_part_accessory`, `remove_part_accessory`; Artikelserver: `GET /parts/{number}/accessories`;
  CSV-Spalten `Accessory`, `Accessory mounting`, `Fits`, `Required accessories`, `Accessory list`
  (Artikelnummern durch `,` getrennt, durch ` | `, wenn eine ein Komma enthält);
  BMEcat-Referenzen der Arten `accessories` und `base_product`; EPLAN-XML und EDZ
  `P_ARTICLE_ISACCESSORY` und `<accessoryposition>` (`necessary`: erforderlich; eine
  Zubehörliste gibt ihre Artikel, erforderlich, wenn sie komplett eingefügt wird).
- **Links** zu Seiten und Dateien des Herstellers (Reiter *Links*): das Datenblatt und
  eine Liste von Links, jeder mit seiner Art (Produktseite, Datenblatt, Handbuch,
  Zertifikat, Zeichnung, 3D-Modell, EPLAN-Daten (EDZ), Gerätebeschreibung (GSD, ESI),
  Download-Seite) und einem optionalen Namen. Ein Link kann außerdem eine archivierte
  Kopie seiner Adresse halten (`archive_url`, eine http- oder https-Aufnahme wie eine
  Seite der Wayback Machine), falls die Adresse des Herstellers später ausfällt. Die
  Dateien bleiben auf der Seite des Herstellers und sind so immer aktuell; die
  Artikeldetails, das Datenportal und die Webseite des Artikelservers öffnen sie im
  Browser und daneben die archivierte Kopie, wenn eine angegeben ist. Ein Katalog des
  Artikelservers hat eigene Links (die Download-Seiten des Herstellers). Die
  mitgelieferten Kataloge geben ihren Artikeln die Produktseite des Herstellers.
  CSV-Spalte `Links` (`Art Adresse [Name]`, ` | ` dazwischen) und CSV-Spalte `Archive links`
  (`Adresse Archiv`, ` | ` dazwischen, nur Links mit einer archivierten Kopie); BMEcat-Dokumente mit
  Webadresse und die externen Dokumente von EPLAN (`P_ARTICLE_EXTERNAL_DOCUMENT_1` …)
  werden als Links gelesen und geschrieben.
- **Quellenabweichungen**: Hersteller und Händler veröffentlichen zum selben Artikel
  mitunter widersprüchliche Angaben. Der Artikel behält den maßgeblichen Wert in
  seinem üblichen Feld (`description`, `tech_data`, `mounting_data.hole_thread`, …)
  und kann zusätzlich `discrepancies` führen: jeder Eintrag nennt das Feld, warum
  dieser Wert gilt (`reason`) und was jede Quelle sagt (`sources`: `value`, `source`,
  `url`, optional `archive_url`, `retrieved` als `YYYY-MM-DD`). Die Artikeldetails,
  das Datenportal und die Webseite des Artikelservers zeigen sie unter den Links.
  JSON-Artikeldateien tragen sie; die CSV-Spalte `Discrepancies` hält sie als
  JSON-Array. Ältere Katalogdateien und CSV-Dateien ohne `discrepancies` bleiben
  lesbar.
- **Baugruppen**: Ein Artikel kann aus Komponentenartikeln mit Mengen bestehen
  (Registerkarte *Zubehör*, CSV-Spalte `Components`: `NUM:2|NUM2`); die Stückliste führt
  sie unter der Baugruppe auf (verschachtelte Baugruppen in jeder Tiefe aufgelöst, im Preis
  enthalten). Sie nimmt die Artikel der Betriebsmittel aus der Artikelaufstellung, eine Zeile
  je Artikelreferenz mit ihrem Betriebsmittel über dessen ID und darunter die Komponenten
  einer Baugruppe; die Prüfung `assembly_cycle` meldet einen Artikel, der sich über seine
  Baugruppen selbst enthält. EPLAN-XML- und EDZ-Dateien liefern die Komponenten aus
  `<assemblyposition>` und `<moduleposition>` (`count`); der EPLAN-XML-Export schreibt sie
  als `<assemblyposition>`.
- **Varianten**: Ein Artikel kann eine Variante eines anderen sein (*Variante von* auf der
  Registerkarte *Data Portal*, `variant_of` in den Artikeldaten, mit der *Varianten-ID*
  `variant`). Die Datei des Basisartikels enthält alle seine Varianten, jede mit ihrer ID,
  ihrer Artikelnummer und nur den Feldern, die abweichen; dazu gehört auch ein Feld, das eine
  Variante leer oder auf null hat, wo der Basisartikel einen Wert hat. Im Baum, in der Suche
  und auf dem Artikelserver ist jede Variante ein ganzer Artikel unter ihrer eigenen Nummer.
  Ändert sich der Basisartikel, folgen ihm die Felder, die in der Variante gleich waren.
  Eine Variante, deren Basisartikel in einem anderen Artikelordner liegt oder gelöscht ist,
  hat eine ganze Artikeldatei für sich. Ein Artikel, der einen Basisartikel ohne
  Varianten-ID nennt (ältere Dateien, eine CSV-Datei ohne die Spalte `Variant`), übernimmt
  die Felder, die er leer lässt, von seinem Basisartikel; in der Artikeldatenbank wird er
  beim Öffnen eine ganze Variante, und seine nächste Änderung bringt ihn in die Datei des
  Basisartikels. Die Prüfung `variant_cycle` meldet einen solchen Artikel, der eine Variante
  seiner selbst ist. CSV-Spalten `Variant of` und `Variant`. In EPLAN-XML- und EDZ-Dateien
  behält Variante 1 eines Artikels (`<variant>`; die erste, wenn keine 1 ist) die
  Artikelnummer und ist der Basisartikel, die anderen werden seine Varianten: Eine ohne
  eigene Artikelnummer wird `<Artikelnummer>-V<P_ARTICLE_VARIANT>` nummeriert (`-V2`, `-V3`,
  …), eine mit eigener `P_ARTICLE_PARTNR` behält diese. Mit einer älteren Version
  importierte Artikel werden gruppiert, wenn sie erneut importiert werden.
  Der EPLAN-XML-Export schreibt einen Artikel und seine Varianten als einen `<part>` mit
  seinen `<variant>`, mit ihren Zubehörpositionen, sodass importierte Artikel so
  zurückgelesen werden, wie sie waren; eine Variante, deren Basisartikel nicht im Export ist,
  ist ein eigener `<part>`.
- **Varianten nach Regel**: Die *Variantenregel* einer Variante (Registerkarte *Data Portal*) sagt,
  wann sie zu nehmen ist, als Ausdruck der Formatsprache, der am Gerät gelesen wird
  (`device.location = "A1"`). Wird der Basisartikel für ein Gerät gewählt oder ihm zugewiesen, wird
  die Variante genommen, deren Regel zutrifft, oder der Basisartikel, wenn keine zutrifft; treffen
  die Regeln mehrerer zu, wird die Auswahl abgelehnt und nennt sie. `select_variants`
  (Kommandozeile / MCP) folgt den Regeln erneut, nachdem sich das Projekt geändert hat; eine
  Variante ohne Regel wurde von Hand gewählt und bleibt. Der Basisartikel und seine Varianten mit
  Regel kommen gemeinsam in das Projekt. CSV-Spalte `Variant rule`.
- **Texte je Sprache**: Beschreibung und Hinweis können für jede Sprache einen Text haben
  (Registerkarte *Allgemein*, *Weitere Sprachen*). Auswertungen, die Stückliste und Exporte zeigen
  den der Quellsprache des Projekts, eine Ausgabe in einer anderen Sprache den ihrer Sprache; ohne
  einen stehen Beschreibung und Hinweis des Artikels dafür. Seiten mit Anzeigesprachen zeigen den Text
  in jeder davon, einen, den der Artikel nicht hat, aus dem Übersetzungswörterbuch. EPLAN-XML- und EDZ-Dateien bringen und
  behalten alle ihre Sprachen. CSV-Spalten `Descriptions` und `Notes` (ein JSON-Objekt nach
  Sprachcode).
- **Preise in mehreren Währungen**: Neben seinem Preis kann ein Artikel für jede weitere Währung
  einen haben, jeweils mit eigener Preiseinheit (Registerkarte *Preise / Sonstiges*, *Weitere Preise*).
  Die Projekteinstellung `project.part_currency` (*Währung der Artikelpreise* in den Einstellungen)
  wählt den, den Auswertungen, die Stückliste und Exporte zeigen; ohne sie zeigt jeder Artikel
  seinen eigenen. Preise werden nie umgerechnet: Ein Artikel ohne Preis in der gewählten Währung
  zeigt `?`, ebenso die Summen, zu denen er gehört. CSV-Spalte `Prices` (ein JSON-Objekt nach
  Währung). Auf der Kommandozeile / MCP setzt `set_part_data` die Texte, die Preise und die
  Variantenregel eines Projektartikels, `paste_part_data` überträgt gewählte Bereiche eines Artikels auf
  viele andere, und `compare_parts` stellt Artikel nebeneinander. In der Artikelverwaltung tun
  *Daten übertragen…* und *Artikel vergleichen* dasselbe mit den im Baum angehakten Artikeln. *Kopieren* fragt, welche
  Varianten des Artikels mitkopiert werden (`copy_project_part`).
- **Typisierte Montagedaten** je Artikel (Registerkarte *Montage*): Abstände (oben, unten,
  links, rechts, vorne, EMV, Serviceraum), Befestigungsbohrungen mit Gewinde, Tür-, Front- und
  Flächenausschnitte (mehrere je Artikel, jeder rund oder rechteckig mit seiner Mitte ab
  der Mitte der Frontansicht, einer Drehung und einem Eckenradius: Tabelle und Vorschau
  in der Registerkarte, Textform
  `197 x 141 @ 0/-6.5 R3 15°; Ø16 @ 80/60`), Verlustleistung, wie weit ein Zubehör übersteht, Befestigung, Flächen, Kollisionsklasse und
  Klemmentyp. Sie steuern die Schaltschrankprüfungen, das Bohren, die Ausschnitte und die
  Klimaberechnung; CSV hat eine Spalte je Wert (`Power loss`, `Mounting holes`, …).
  Ältere Artikel mit diesen Werten als Zeilen `Key: value` in den technischen Daten
  funktionieren weiterhin; Importe und der mitgelieferte Katalog verschieben solche
  Zeilen in die typisierten Felder, der Artikeleditor bietet es für vorhandene Artikel
  an. Abstände darin und die `Stock length` von Kanälen, Schienen und Sammelschienen können in mm, cm, m, km, in
  oder ft angegeben werden (`Stock length: 2 m`); eine Zahl ohne Einheit gilt in mm.
  Die Verlustleistung wird in W, kW oder mW gelesen, `Plate load` und `Door load` eines Gehäuses in kg, g, t, lb, N
  oder kN, `Max temperature` und `Operating temperature` eines Geräts in °C, °F oder K (ohne Einheit W, kg und °C).
  Ein Wert in einer anderen Einheit gilt als fehlend; die Aufbauprüfungen nennen eine Last, die sie nicht lesen können.
- **Montagepunkte und Platzierungsflächen** des Herstellers (Registerkarte *Montage*, *Montagepunkte*;
  CSV-Spalte `Mounting points`): `handle foot 10/95/0; receiver front 0/0/60 45 x 90`. Ein `handle` ist ein
  Anfasspunkt, an dem der Artikel gehalten wird, ein `receiver` ein Montagepunkt, der den Anfasspunkt eines anderen
  Artikels aufnimmt, jeweils mit einem Namen und dem Ort von der linken oberen Kante der Rückseite des Artikels
  (x nach rechts, y nach unten, z nach vorn, mm); einer mit einer Größe ist eine Platzierungsfläche mit ihren Ecken,
  Kantenmitten und ihrer Mitte. Der Schaltschrankaufbau bietet sie neben den eingebauten Punkten an (Befehl
  `set_part_mounting`).
- **Makro des Herstellers** (Registerkarte *Grafik*, *Makro*): eine Makrodatei mit einem Fenstermakro. Wird der
  Artikel auf einer Seite platziert, wird das Makro gezeichnet, als neues Gerät mit dem Artikel und seinem
  erforderlichen Zubehör. Hat das Makro einen Schaltschrankaufbau, sind dessen Elemente das 3D-Makro des Artikels: In ein
  Gehäuse platziert, bringt der Artikel die übrigen in einer Gruppe mit (Befehl `set_part_macro`).
- **Symbol einer Funktion** (Registerkarte *Funktionen*, Spalten *Vorgabe* und *Symbol*): Jede Funktion eines Artikels
  kann das Symbol nennen, mit dem sie platziert wird: ein eingebautes, eines des Projekts oder eine Symbolvariante des
  Artikels, mit so vielen Anschlüssen wie die Funktion; *(nach seiner Art)* ist das eingebaute Symbol ihrer Art.
  *Vorgabe* markiert die Funktion, mit der der Artikel platziert wird; ohne Markierung wird die Vorgabe der
  Symbolvarianten platziert, sonst die erste Funktion. **Als Vorgabe setzen** an einer Symbolvariante nimmt die
  Markierung weg, und ein Makro des Herstellers geht allen vor. Auch die offenen Funktionen eines Geräts werden mit
  ihren Symbolen platziert; eine Symbolvariante erst, wenn der Artikel im Projekt platziert wurde. Ein Symbol, das weder
  das Projekt noch der Artikel hat, oder eines mit einer anderen Zahl von Anschlüssen wird nicht platziert: Das eingebaute steht
  dafür, und die Prüfung `part_symbols` meldet Artikel und Funktion. Bevor ein Symbol gelöscht
  wird, das Artikel nennen, listet der Symboleditor diese Artikel auf. Symbole und Markierung bleiben, wenn der Artikel
  erneut importiert oder vom Artikelserver aktualisiert wird. CSV-Spalte `Function symbols` (ein JSON-Array der
  Schlüssel, `*` vor dem der Vorgabe). Befehle: `list_part_functions`, `set_part_function`.
- **Symbole, die mit dem Artikel reisen** (Registerkarte *Funktionen*, *Symbole im Artikel*): Ein Artikel nimmt eine Kopie
  der Projektsymbole, die er nennt, mit, wenn er in die Artikeldatenbank übertragen, auf den Artikelserver hochgeladen
  oder als JSON exportiert wird (*Extras* › *Symbole im JSON-Export*, zu Beginn an), und von dort in Artikelordner und
  deren ZIP-Dateien. **Symbole in den Artikel kopieren** tut es sofort. Die Registerkarte zeigt, von welchem Symbol und an
  welchem Tag jede Kopie gemacht wurde; das Bearbeiten des Projektsymbols ändert die Kopie nicht, der Artikel bekommt eine
  neue, wenn er das Projekt wieder verlässt. Ein Projekt ohne das Symbol bekommt die Kopie mit dem Artikel. Hat es unter
  demselben Schlüssel eine andere Zeichnung, bleibt sein Symbol, und die Kopie kommt unter einem neuen Schlüssel dazu;
  **Artikel platzieren mit** nimmt dann das Symbol des Projekts oder setzt die Kopie an dessen Stelle, solange kein
  platziertes Symbol andere Anschlüsse bekäme. CSV, EPLAN-XML und kopierte Seiten tragen die Zeichnungen nicht. Eine
  Kopie, die sich nicht lesen lässt oder größer ist als jedes hier gemachte Symbol, wird ausgelassen. Befehle:
  `copy_part_symbols`, `use_part_symbols`.
- **Symbolvarianten** (Registerkarte *Grafik*): die Symbole, die ein EPLAN-Import (EDZ, Artikel-XML) dem Artikel
  gegeben hat, jeweils mit Zeichnung, Schlüssel, Funktionstyp, SPS-Kanal, Warnungen und nicht aufgelösten
  Platzierungen. **Als Vorgabe setzen** macht eine zur Hauptfunktion, die platziert wird, wenn keine Variante gewählt
  ist (ein Makro des Herstellers geht vor). Ist keine Vorgabe gesetzt und fehlen dem importierten Symbol die Pole eines
  Leitungsschutzschalters, Motorschutzschalters oder Hauptschalters, fragt der Editor, ob das integrierte oder das
  importierte Symbol platziert wird. **Entfernen** nimmt eine weg; bereits platzierte Symbole behalten ihre
  Zeichnung. **Symbol bearbeiten** öffnet das Symbol im Symboleditor, sobald das Projekt es hat, also nachdem die
  Variante platziert wurde; die Änderung zeigt sich an jeder Platzierung im Projekt, der Artikel selbst behält die
  importierte Zeichnung. Vorgabe und Entfernungen bleiben, wenn der Artikel erneut importiert oder vom Artikelserver
  aktualisiert wird. Um eine entfernte Variante zurückzubekommen, den Artikel aus der Artikeldatenbank löschen und neu
  importieren, dann die Projektartikel mit der Datenbank vergleichen (Menü *Extras*) und übernehmen, was bei diesem
  Artikel abweicht. Befehle: `list_part_variants`, `set_part_variant_default`,
  `remove_part_variant`.
- **Anschlusspunkte** je Artikel (Bezeichnung, Position in der Frontansicht, die
  Richtung, in der der Draht abgeht); Artikel ohne eigene erhalten sie aus den
  Funktionsvorlagen nach der IEC-Konvention (ungerade Bezeichnungen oben, gerade unten,
  Türgeräte von hinten, SPS-Module unten, Überspannungsableiter mit der Erde und
  dem Fernmeldekontakt unten). Die Betriebsmittel der mitgelieferten Kataloge,
  die nicht so verdrahtet werden (Victron, Pylontech, Beckhoff, Netzteile von Phoenix
  Contact), und die 19-Zoll-Geräte (Netzeingang hinten) haben eigene; erzeugte
  Modelle zeichnen ihre Klemmen an den Anschlusspunkten. Bearbeitet im Artikeleditor
  (Registerkarte *Anschlusspunkte*: Tabelle, in die Frontansicht klicken, um einen zu
  platzieren); der Schaltschrankaufbau
  verdrahtet zu ihnen; CSV-Spalte `Connection points`: `A1:22.5/0/55/up|A2:…`.
  Ein schräger Anschluss ist in der Frontansicht aus seiner Richtung *Gedreht* und nach
  vorn *Gekippt*, in Grad; so geht der Draht in der 3D-Ansicht ab, auch an der Tür.
  *Öffnung* ist, wie tief der Leiter hineingeht: Danach richtet sich die Länge der
  Aderendhülsen. In der CSV-Spalte stehen sie hinter den Grenzen der Drähte:
  `L:44/23/33/up/0.75/2.5/2/9/-30/0`.
  Die *Abisolierlänge* ist, wie weit ein Leiter für die Klemmstelle abisoliert wird: Ein blankes Ende
  wird so abisoliert, und wo die Öffnung nicht bekannt ist, ist eine Aderendhülse höchstens so lang. Das
  kleinste und größte *Anzugsdrehmoment* der Schraube, in Nm, zeigt der Verdrahtungsassistent. In der
  CSV-Spalte stehen sie zuletzt: `1:5/0/40/up/0/0/0/0/0/0/9/0.5/0.6`.

## Grafik und 3D-Modelle

Register *Grafik* eines Artikels. **Produktbild**: eine PNG- oder JPEG-Datei, als kleines JPEG
von höchstens 192 px gespeichert, wie das Bild einer EDZ-Datei.

**2D-Frontansicht** (SVG oder DXF): eine DXF-Zeichnung in ihrer Einheit (`$INSUNITS`), mit ihren
Linien, Bögen, Kreisen, Polylinien, Splines, Blockreferenzen, gefüllten Flächen und Texten; was auf
einem ausgeblendeten Layer liegt, entfällt. Enthält die Datei mehrere Ansichten (die Zeichnung, ihre
Layouts, ihre Blöcke), wählt *Ansicht der Zeichnung* nach dem Import eine davon. *Um 90° drehen* dreht die
Frontansicht. Eine Zeichnung mit anderer Größe als die Montagedaten wird auf diese gestreckt;
*Auf die Breite des Artikels skalieren* ist für eine Zeichnung in einer anderen Einheit. Für einen
Artikel mit 3D-Modell und ohne eigene Frontansicht zeichnet *Aus dem 3D-Modell erzeugen* die
Frontansicht: die von vorn sichtbaren Kanten, Umrisse und Farbgrenzen des Modells, ohne die Linien
zwischen den Facetten einer runden Fläche. Ein später gedrehtes 3D-Modell braucht eine neue: die
Frontansicht entfernen und erneut erzeugen.

**3D-Modell**:

- **STL**, **OBJ**;
- **STEP**: Volumen- und Flächenmodelle aus AP203- / AP214- / AP242-Dateien,
  einschließlich elliptischer Kanten und Polylinien, mit ihren Flächenfarben, nach ihrer
  Baugruppenstruktur platziert (auch wo die Körper eines Teils an einer weiteren
  Darstellung hängen, wie in den CAD-Modellen von CADENAS, etwa denen von Rittal),
  tesselliert und in mm umgerechnet;
- **IGES 5.3**: Volumenkörper und getrimmte Flächen;
- **Parasolid** (`.x_t` / `.x_b`): Körper aus Transmit-Dateien ab V13, Ebenen,
  Zylinder, Kegel, Kugeln, Tori und B-Flächen exakt tesselliert, Verrundungen und andere
  prozedurale Flächen aus ihrer Berandung gefüllt;
- **IFC**: tessellierte, facettierte und extrudierte Körper aller Produkte, platziert und
  in mm umgerechnet;
- **JT**: die Tri-Strip-Netze von JT-8-Dateien;
- **SolidCraft** (`.sc`): die Körper des Modells, das SolidCraft mit einer Konstruktion
  speichert, platziert durch ihre Komponenten; Ebenen und die NURBS-Form gekrümmter
  Flächen exakt trianguliert, Netzkörper unverändert. Eine ohne Modell-Cache gespeicherte
  Konstruktion wird nur gelesen, wenn sie allein Netzkörper enthält.

Das Modell der Montageplatte eines Gehäuses, eine eigene Datei wie die Datei `CAD_MPL_…`
der CAD-Modelle von Rittal, wird mit *Ihr Modell importieren…* unter *Montageplatte*
gelesen: Seine Breite und Höhe werden die Artikeldaten `Mounting size: 699 x 1896`, und
ein Gehäuse des Artikels erhält eine Platte dieser Größe, mittig, sofern der Artikel
keinen `Mounting origin` nennt.

Artikel mit Abmessungen, aber ohne Modell erhalten ein erzeugtes, je nachdem, was sie
sind: Reiheneinbaugeräte mit ihren Klemmen, Kipphebel oder Anzeige, Klemmen in ihren
Farben (PE
grün, N blau), SPS-Module, Sicherungslasttrennschalter, wandmontierte Elektronik mit
Anzeige, Kabelverschraubungen (Sechskantkörper, Hals und Hutmutter, aus vernickeltem
Messing oder Polyamid
nach Material und Farbe), 19-Zoll-Geräte und Rack-Batterien, PV-Module, Pumpen, Motoren,
Behälter, Wärmepumpen, Kompressoren, Kältetrockner, Ventile mit Hebel oder Antrieb,
Rohrverbinder, Verteiler und Wartungseinheiten. Betriebsmittel der mitgelieferten Kataloge
werden nach ihren Produktfotos gezeichnet: Victron-Wechselrichter mit ihren schwarzen
Eckkappen
und dem orangefarbenen Band, Cerbo GX und SmartShunt, der Lynx-Verteiler, Pylontech-Rack-Batterien
mit Griffen und Klemmen, Hager-Sicherungslasttrennschalter, Zähler und
Reiheneinbaugeräte, DEHN-Ableiter mit ihren Steckmodulen, Beckhoff-EtherCAT-Klemmen,
 Netzteile von Phoenix Contact, Motorschutzschalter und
Schütze von Siemens. Erzeugte Modelle sind eingefärbt (eine Farbe
je Dreieck, `colors` des Netzes), ebenso STEP-Modelle mit Flächenfarben; andere
importierte nehmen die Farbe, die die 3D-Ansicht dem Betriebsmittel gibt. Bodenstehende Artikel stehen aufrecht auf dem Boden eines Raums.

## Artikel im Projekt

- **Projektartikel**: Artikel werden beim Zuweisen in das Projekt kopiert;
  *Extras › Projektartikel mit der Datenbank vergleichen…* listet die Unterschiede Feld für
  Feld und übernimmt die angehakten Felder (Befehle `list_project_part_differences`,
  `sync_project_parts`); Projekt → Datenbank übernehmen, nicht verwendete Projektartikel
  entfernen.
- Dialog **Artikelauswahl** mit *Gerätewahl* (nur Artikel, die die Hauptfunktion des
  Betriebsmittels bereitstellen); mehrere Artikel je Betriebsmittel mit Menge (Schütz +
  Hilfsschalterblock). *Artikel vergleichen* stellt die in seinem Baum angehakten Artikel
  nebeneinander; der dort gewählte geht an das Betriebsmittel.
- **Artikel ersetzen:** *Artikelauswahl…* im Kontextmenü eines Betriebsmittels ersetzt
  seinen Hauptartikel, *Artikel ersetzen…* neben einem Artikel im Register Artikel der
  Eigenschaften diesen Artikel; eine Liste im Dialog wechselt zwischen Ersetzen und
  Hinzufügen. Der neue Artikel behält den Platz, die Menge und die an den alten
  gebundenen Funktionen; die Anschlussbezeichnungen bleiben („Bezeichnungen übernehmen“
  nimmt die des neuen Artikels). Auf der Kommandozeile / MCP: `replace_part`.
- Funktionsvorlagen steuern **Reservekontakte** im Kontaktspiegel, „Bezeichnungen
  übernehmen“ (Anschlussnummern aus dem Artikel) und die Projektprüfung (mehr
  Funktionen platziert, als die Artikel bereitstellen, im Projekt fehlende Artikel).
  Ein Symbol des Projekts zählt als das eingebaute, von dem es eine Kopie ist, ein selbst gezeichneter Kontakt als Kontakt seiner Art.
- **Gerätewahl auf der Kommandozeile / MCP:** `select_part` macht einen Artikel zum
  Hauptartikel eines Betriebsmittels und ordnet seine Funktionsvorlagen den platzierten
  Funktionen zu: eine Funktion behält die Vorlage ihrer Anschlussbezeichnungen, die
  anderen nehmen die nächste Vorlage ihrer Art und deren Bezeichnungen. Es listet die
  offenen Vorlagen (Reservefunktionen zum Platzieren) und die Funktionen, die keine
  Vorlage bereitstellt. Zubehör eines Artikels und die Artikel einer Baugruppe kommen
  mit ihm ins Projekt. Funktionen, deren eigene Bezeichnungen es ersetzt, listet es mit
  den Bezeichnungen, die sie hatten. Eine Funktion behält die Vorlage, mit der sie gepaart
  wurde; `open_templates`, `unpaired_functions` und `place_open_template` listen die offenen
  Vorlagen und die Funktionen ohne eine und platzieren eine Funktion aus einer offenen Vorlage.
- **Geräte mit Kanälen (KNX-Aktoren und ähnliche):** Eine Funktionsvorlage kann den Kanal nennen,
  für den sie steht (ihre Beschreibung, `Channel A`); eine aus ihr platzierte Funktion, mit
  `place_open_template` oder mit *Bezeichnungen übernehmen*, erhält diesen Namen als
  Funktionstext, und die Liste der nicht platzierten Funktionen zeigt ihn. So ist ein Aktor ein
  Gerät: seine Übersicht mit dem Busanschluss auf einer Seite, jeder Kanal auf der Seite seines
  Stromkreises mit einem Querverweis zur Übersicht und zurück, eine Zeile in der Stückliste. Die
  generischen Artikel `GEN.KNX-…` (Spannungsversorgungen, Linienkoppler, IP-Router und
  -Schnittstelle, USB-Schnittstelle, Schaltaktoren mit 4 bis 24 Kanälen, Dimmer, Jalousie-,
  Heizungs- und RGBW-Aktoren, Binäreingänge) und die KNX-Geräte der mitgelieferten Kataloge (ABB,
  Gira, Hager, Jung, MDT, Schneider Electric, Siemens, Theben) tragen solche Vorlagen.
- **KNX-Bus:** Ein Gerät ist ein KNX-Gerät, wenn einer seiner Artikel `Bus: KNX` in seinen
  technischen Daten hat (oder sein Feldbus KNX ist). Seine physikalische Adresse ist die
  Geräteeigenschaft *Busadresse* (`1.1.5`; eine Spannungsversorgung erhält ihre Linie, `1.1`). Die
  Prüfung `knx` meldet Adressen, die keine sind oder doppelt vergeben, Linien ohne
  KNX-Spannungsversorgung, Linien, deren Geräte mehr Busstrom ziehen, als ihre Versorgungen
  liefern (`Bus current: 10 mA` in den technischen Daten, 10 mA, wo er fehlt), und Linien mit
  mehr als 64 Geräten; die Auswertung *KNX-Geräte* listet sie nach Linie. Auf der Kommandozeile /
  MCP: `list_knx_devices`, und `number_knx_addresses` nummeriert eine Linie in
  Schaltplanreihenfolge.
- **Artikelnummern, die sich nur in der Groß-/Kleinschreibung unterscheiden**
  (`SIE.3RT2015` und `Sie.3rt2015`): die Prüfung `part_number_case` warnt vor ihnen.
- **Prüfungen der Artikel:** die Projektprüfung sieht jeden Artikel des Projekts an, ob verwendet oder nicht: eine
  doppelt vergebene Artikelnummer (`part_number_twice`), eine fehlende oder fehlerhafte Eigenschaft wie ein negatives
  Maß oder eine Spannung ohne Einheit (`part_properties`), eine *ERP-Nummer* oder *PDM-Nummer* an mehreren Artikeln
  (`part_system_numbers`; auch die Nummer, die ein ERP-Import dem Artikel gab, zählt), eine Funktion, deren Symbol
  nicht platziert werden kann (`part_symbols`), und abgekündigte Artikel mit
  ihrem Nachfolger (`part_lifecycle`). Das Prüfschema sagt, welche davon laufen und mit welcher Stufe, und eine als
  geprüft akzeptierte Meldung bleibt beim nächsten Lauf akzeptiert. Der Artikelbaum der Projektartikel markiert die
  Artikel mit offenen Meldungen, und ein Klick auf die Meldung im Bereich Meldungen öffnet den Artikel.

Der Bereich *Stückliste* listet jeden Artikel mit seiner Menge, wie der Report sie zählt,
nicht gruppiert oder nach Hersteller, Produktgruppe, Struktur oder Ort der Betriebsmittel. Ein
Klick auf einen Spaltentitel sortiert sie. Ein Klick auf eine Artikelnummer zeigt ihre
Betriebsmittel unter der Liste: Dort wird die Menge geändert, der Artikel ersetzt, und ein
Klick auf das Kennzeichen geht zum Betriebsmittel auf seiner Seite oder im Schaltschrankaufbau.
Die Gehäuse, Montageebenen, Zubehörteile, Schienen, Kanäle und Sammelschienen des
Schaltschrankaufbaus und die Kabel, die den Artikel brauchen, haben dort auch Zeilen: Ein Klick
geht zu der Stelle, und der Artikel wird dort ersetzt. Ihre Menge folgt aus dem Projekt und wird
nicht geändert; zeigt man auf sie, steht da, woraus. Artikel, die aus System und Größe eines
Gehäuses folgen, etwa Seitenwände, werden am Gehäuse geändert. Kabelbäume, Verdrahtungs- und
Beschriftungsmaterial sind nur genannt; ein Kabel nach Metern ohne Länge zählt als `?`.
Artikelnummern, die sich nur in Groß- und Kleinschreibung oder Leerzeichen unterscheiden, nennen
einander. Befehle: `list_bill_of_materials` und für die Stellen `set_panel_item`,
`set_enclosure`, `set_mounting_plane` und `apply_cable_part`.

*Gruppieren nach* in diesem Bereich macht aus der Liste einen Baum: Wählen Sie Hersteller,
Produktgruppe, Struktur oder Ort, mit *Dann nach…* weitere Ebenen (Ort, dann Hersteller) oder mit
*➕ Eigenschaft* eine beliebige Eigenschaft des Artikels oder des Betriebsmittels, auch eigene.
Jede Gruppe zeigt die Anzahl ihrer Zeilen und klappt mit einem Klick zu. Ein Artikel, den mehrere
Gruppen brauchen, steht in jeder mit der dort verwendeten Menge; zusammen ergeben sie die
Gesamtmenge. *Kein Wert* enthält, was keinen hat, etwa Kabel und Verdrahtungsmaterial, wenn die
Betriebsmittel den Wert geben. Die Gruppierung bleibt für Sie erhalten, nicht im Projekt. Im
Befehl nennt `group_by` die Ebenen: `location,manufacturer` oder `part.supplier`.

*Positionsnummern* in diesem Bereich gibt jedem Artikel eine Nummer, die bleibt, wenn Artikel
hinzukommen oder wegfallen: mit Start, Schrittweite, Reihenfolge und einer Zählung, die je
Hersteller oder Produktgruppe neu beginnt. Solange es Nummern gibt, ist *Vergebene Nummern
behalten* angehakt, und nur die Artikel ohne Nummer bekommen die nächste; die Nummer eines nicht
mehr verwendeten Artikels wird nicht noch einmal vergeben. Eine einzelne Nummer wird unter der
Tabelle bei ihrem Artikel eingegeben; hat sie schon ein anderer Artikel, steht das dort. Der
Report zeigt die Nummern als Position. Ein Artikel ohne Nummer hat dort keine Position, und die
Prüfung `bill_numbers` nennt ihn, ebenso eine an mehrere Artikel vergebene Nummer. Befehle:
`number_bill_of_materials`, `set_bill_position`, `remove_bill_positions`.

*CSV exportieren…* und *Excel exportieren…* in diesem Bereich schreiben die Mengen als Tabelle zum
Bearbeiten: eine Zeile je Artikel jedes Betriebsmittels mit einer ID, die ihn wiederfindet.
*CSV / Excel importieren…* liest die bearbeitete Tabelle und zeigt zuerst, was sie ändern würde;
Zeilen, die nicht übernommen werden können, werden mit dem Grund gelistet. Was übernommen wird, ist
ein Rückgängig-Schritt. Zurückgelesen werden die Spalten `quantity` und `position`, und die
Positionsnummer gilt für den Artikel in allen seinen Zeilen. Spalten dürfen verschoben oder ergänzt
werden; eine fehlende Zeile und eine leere Position ändern nichts. Zeilen mit `no` unter `editable`
zählt das Programm, etwa Kabel, Gehäuse und Verdrahtung. Exporte: `bill_quantities_csv`,
`bill_quantities_xlsx`; Befehl: `import_bill_quantities`.

*Artikel ohne Betriebsmittel* in diesem Bereich zeigt statt der Stückliste die Artikel des
Projekts, die kein Betriebsmittel, kein Kabel, kein Kabelbaum, kein geplantes Betriebsmittel und
nichts im Schaltschrankaufbau verwendet. An seiner Nummer auf eine Schaltplanseite gezogen wird
ein Artikel dort zum Betriebsmittel. Das Menü eines Artikels (Rechtsklick) zeigt ihn in der
Artikelverwaltung oder entfernt ihn aus dem Projekt. Befehle: `list_parts_without_device`,
`place_part`, `delete_project_part`.

**Überwachte Artikel** (Register *Betriebsmittel*, ein Bereich): die Artikel, die das Projekt verwenden soll, eingetragen
bevor oder während der Schaltplan entsteht, jeder mit erlaubter Anzahl, Anlagenteil und Beschreibung. Ein Artikel kann
mehrere Einträge haben; ihre Anzahlen werden addiert. Der Bereich zeigt, wie viele verwendet und wie viele übrig sind,
gezählt wie in der Stückliste, und listet verwendete Artikel, die nicht auf der Liste stehen. Die Prüfung
`monitored_parts` warnt bei einem Artikel, der öfter als erlaubt verwendet wird, und weist auf das hin, was noch zu
verwenden ist. Die Liste ändert weder Betriebsmittel noch Stückliste.
*Betriebsmittel platzieren* bei einem Eintrag hängt den Artikel an den Mauszeiger: der nächste Klick auf eine Seite
platziert ein Betriebsmittel mit ihm. Ein verwendeter Artikel, der nicht auf der Liste steht, lässt sich auch auf eine
Seite ziehen. *CSV / Excel importieren* liest Einträge aus einer CSV-Datei oder einer Excel-Arbeitsmappe mit den Spalten
`Part`, `Allowed`, `Section` und `Description`, zusätzlich zur Liste oder an ihrer Stelle; der Export schreibt sie mit den
verwendeten und übrigen Mengen. Eine Zeile, die sich nicht lesen lässt, weist die Datei zurück.
*Nach Produktgruppe* listet die Artikel, auch die verwendeten außerhalb der Liste, nach Hauptgruppe und Produktgruppe in der
Reihenfolge ihrer Artikelnummern; sonst stehen sie in der Reihenfolge ihrer Eingabe.
Befehle: `list_monitored_parts`, `set_monitored_part`, `remove_monitored_part`; der Kommandozeile
`import_monitored_parts`; Exporte `monitored_parts_csv` und `monitored_parts_xlsx`.

## Import und Export

- **CSV** (durch `;` getrennt, Kopfzeilennamen) und **JSON**, Import und Export.
- **BMEcat**-Kataloge (1.2 / 2005, wie sie Hersteller und Großhändler veröffentlichen,
  z. B. aus dem EPLAN Data Portal oder aus ETIM- / eCl@ss-Datenpools): Identifikation,
  Beschreibung, Preis, Datenblatt, die ETIM- / eCl@ss-Klasse und jedes Merkmal als
  technische Daten; Abmessungen, Gewicht, Bemessungsstrom / -spannung und Verlustleistung
  gehen in ihre Felder (nach Merkmalsname oder den ETIM-Codes für Breite, Höhe und Tiefe).
- **EPLAN-Artikel-XML**: Der Export der Artikelverwaltung von EPLAN (`<part>` mit
  `P_ARTICLE_*`-Attributen und Varianten, mehrsprachigen Texten, Produktgruppen nach ihren
  Austauschnummern) wird wie die anderen Formate importiert, und Artikel werden für den
  Rückweg als EPLAN-Artikel-XML exportiert (Artikelverwaltung,
  `parts_export --format eplan_xml`). Funktionsvorlagen
  werden Funktionsvorlagen (SPS-Ein- und -Ausgänge als SPS-Funktionen),
  Anschlusspunktdefinitionen Anschlusspunkte (Anschlusspunkte an Steckern als
  `X10.1`) mit den Drähten, die ihre Klemmstellen aufnehmen (kleinster und größter
  Querschnitt in mm², aus AWG umgerechnet, wo nur das angegeben ist, und die größte Zahl
  von Drähten), Bohrbilder
  Befestigungsbohrungen: Durchgangsbohrungen (`Ø3.3`) oder Gewindebohrungen (`M4`),
  während eine rechteckige
  Position oder eine Bohrung, die größer als eine Schraube ist, ein Ausschnitt des
  Artikels ist, mit Platz und
  Drehung (`197 x 141` eines HMI-Panels, 6,5 mm über der Mitte seiner Front); die
  Bohrdatensätze werden unverändert mit dem Artikel aufbewahrt (ihr Untertyp und ihre
  dritte Dimension werden noch nicht
  ausgewertet). Von den weiteren Bohrbildern, die ein Artikel aufführt (jedes mit seinem
  eigenen Versatz), ist das erste nur aus Ausschnitten der **Frontausschnitt** des
  Artikels, die Öffnung in der Tür vor ihm auf der Montageplatte (die Front eines
  Leistungsschalters); die anderen (Anschluss von hinten, um 90° gedreht, weitere
  Ausschnitte) werden als seine weiteren Bohrbilder in seinen Montagedaten aufbewahrt,
  mit denen ein platziertes Betriebsmittel montiert werden kann.
  Die Schienendaten von EPLAN (Rasthöhe, Mittenversatz) oder ein Text, der
  die Schiene nennt
  (*DIN rail*, *Hutschiene*, *TS 35*, *TS 15*, *35 x 15*, *G 32*), machen den Artikel zu
  einem für
  eine Tragschiene dieser Größe (*Tragschiene 35 mm*).
- **EDZ** (Archive des EPLAN Data Portal, 7-Zip oder ZIP, wie ABB sie veröffentlicht): Das Artikel-XML darin wird wie oben
  gelesen, zusammen mit Abständen, Verlustleistung und dem Link zum Datenblatt.
  Eingebettete 2D-Fenstermakros werden Projektsymbole. Ein Makro wird an seinem Inhalt
  erkannt, gleich welche Endung es hat (`.ema`, oder `.ems`, wie EPLAN 2025 die Makros des
  Data Portal speichert); eine Makrodatei des Artikels, die kein Fenstermakro ist, das
  diese Version liest, wird als solche gemeldet. Das Produktbild wird als kleines
  JPEG (höchstens 192 px) mit dem Artikel aufbewahrt und in den Artikeldetails mit seinen
  Montagedaten
  (Montage, Bohrungen, Ausschnitt, Abstände) und den Drähten gezeigt, die seine
  Anschlusspunkte aufnehmen.
  Ein 3D-Makro des Artikels (EPLAN Pro Panel, `…_3D.ema`, `P_ARTICLE_MACRO`) gibt ihm
  sein 3D-Modell, wenn er keines hat, auch für das Artikel-XML einer entpackten EDZ-Datei
  oder eines
  Herstellerordners; ein Makro, dessen Körper in einer Form vorliegen, die diese Version
  nicht liest, oder eines, das nicht gefunden wird, wird
  in der EPLAN-Diagnose des Artikels gemeldet.
  Parts Manager und `parts_import` speichern auch die Originaldateien als Anhänge. Die
  Artikeldatensätze des Projekts und des Servers tragen die umgewandelten Definitionen
  und die Diagnose.
  Das Artikel-XML einer entpackten EDZ-Datei (`items/partxml/…part.xml`) wird genauso
  gelesen: mit den Dateien für Anschlusspunkte und Bohrbilder daneben und den Makros
  und Bildern unter `items/`.
- **Gehäusepakete** (ZIP-Archive von Gehäusekonfiguratoren wie dem
  Rittal-Konfigurator): Die Stückliste (`bill-of-material.csv`) liefert die Artikel, der
  erste ist das konfigurierte Gehäuse (Herstellerpräfix und Name aus dem
  EPLAN-Makro, z. B. `RIT.1360000`, Größe aus *WHD: 600x600x350 mm*, GTIN, Konfigurations-ID
  und Kompaktgehäusesystem in seinen technischen Daten) mit den weiteren Zeilen als seinen
  Komponenten. Die Vorschau des EPLAN-Pro-Panel-Makros wird sein Bild. Die
  Körper des Makros (Gehäuse, Tür, Montageplatte, Flanschplatte, Scharniere und Schloss)
  werden sein 3D-Modell, aufrecht gestellt mit der Front in Richtung +z; ein Makro ohne
  Körper überlässt es dem STEP-Modell, ohne dessen Sperrflächen für Ausschnitte und
  Platzierung
  (Parts Manager und der Editor; `parts_import` hängt nur die STEP-Datei an). Die
  Front der Montageplatte (oder sonst die größte zur Front gewandte Fläche in der
  hinteren
  Hälfte des Gehäuses) liefert die Artikeldaten `Mounting origin: 25/12.5/20` und
  `Mounting size: 550 x 575`, die Seite der Scharnierblöcke neben der Tür
  `Door hinge: right`, sodass
  ein Gehäuse des Artikels diese Platte erhält (siehe
  [Schaltschrankaufbau](panel-layout.md)).
  Die Sperrflächen des Makros werden die *Sperrflächen* des Artikels (Montagedaten,
  `placing plate 0/0 550 x 20; cutout left 10/20 30 x 40`: Art, Fläche, Platz und
  Größe in den Koordinaten der Fläche), jede auf der Fläche, in deren Ebene sie liegt;
  die auf
  dem Rahmen um die Tür werden weggelassen. Der Schaltschrankaufbau zeichnet und prüft sie
  (siehe
  [Schaltschrankaufbau](panel-layout.md#sperrflächen)). Das Makro, das EPLAN-Projekt
  (`.zw1`), die STEP-Datei und die PDF-Dokumente werden als Anhänge gespeichert.
- **ZIP-Archive**, wie Hersteller sie zum Herunterladen anbieten: Ohne Stückliste wird ein
  Archiv nach den Dateien darin gelesen. Alle EDZ-Dateien, EPLAN-Artikel-XML (mit den
  Makros, Bildern und Datenblättern daneben), BMEcat-, CSV- und JSON-Dateien
  werden auf einmal importiert, ihre Artikel wie unten mit den bekannten zusammengeführt;
  von einem Artikel in mehreren der Dateien gilt der erste, in dieser Reihenfolge. Ein
  Archiv nur mit EPLAN-Makros ist kein Artikel: Die Meldung nennt sie. Es darf 10.000
  Dateien haben und entpackt 1 GB groß sein, die EDZ-Dateien darin eingeschlossen;
  ZIP-Archive darin werden nur bei CAD-Paketen geöffnet.
- **Verwaltungsschalen** (`.aasx`, IEC 63278; Metamodell 2.0 und 3.0, XML und JSON): Das
  Typenschild gibt Hersteller, Bestellnummer, Typ und Bezeichnung, jeder andere Wert
  wird eine Zeile der technischen Daten (`Input/Voltage: 18 … 30`), genannte Teile
  werden Zubehör. Dokumente, Zeichnungen und Modelle im Paket werden als Anhänge
  gespeichert, Webadressen als Links; eine DXF-Zeichnung gibt die Frontansicht, das
  einzige STEP-Modell das 3D-Modell.
- **DXF-Pakete des EPLAN Data Portal** (ZIP mit `commercialdata.csv` und den Makros als
  Zeichnungen): Die kaufmännischen Daten geben die Artikel; eine mehrpolige Zeichnung
  wird je Black Box ein Symbol mit ihren Anschlüssen und die Funktionsschablone des
  Artikels; einpolige und Übersichtszeichnungen werden Symbole ohne Anschlüsse in der
  Netzliste, der Schaltschrankaufbau die Frontansicht und das Maß.
- **Pakete aus WSCAD Universe** (`.wspak`, auch mehrere in einem ZIP-Archiv): der
  Artikel mit seinen Daten und Anschlüssen und sein Symbol, das in jedem Projekt
  platziert werden kann. Was ein Paket ohne Gegenstück im Artikel enthält, wird
  gemeldet.
- **CAD-Pakete** (ZIP von Herstellern und CAD-Portalen mit `<Nummer>_front.dxf`,
  `<Nummer>_left.dxf`, …, einem STEP-Modell oder einer EDZ-Datei, auch in eigenen
  ZIP-Archiven): Die Ansichten geben Maße und Frontansicht, die eines Gehäuses mit
  `CAD_MPL_…_front.dxf` auch `Mounting size`. Ein Maß, das von dem in der Zeichnung
  genannten abweicht, bleibt offen. Was ein Paket offen lässt, wird gemeldet, nicht
  geraten.
- **Ein schon bekannter Artikel:** eine EDZ-Datei, ein EPLAN-Artikel-XML oder ein
  Gehäusepaket, dessen Artikel schon in der Artikeldatenbank, auf dem Artikelserver
  oder in einem mit OpenECraft gelieferten Katalog ist, wird mit diesem Artikel
  zusammengeführt, statt ihn zu ersetzen (Editor, Parts Manager und `parts_import`).
  Der bekannte Artikel ist der mit derselben Nummer, sonst der mit derselben
  Bestellnummer vom selben Hersteller (oder der einzige Artikel mit dieser
  Bestellnummer; eine Variante wird nur an ihrer Nummer erkannt); er behält seine Nummer, und die Dateien und Verweise des Imports
  folgen ihm. Die Werte des Imports gewinnen; was ihm fehlt, bleibt, etwa die
  Artikeldaten `Fields`, `Rows` und `Module spaces` der Schränke und Felder von
  Striebel & John. Gruppe und Untergruppe bleiben, die technischen Daten werden Zeile
  für Zeile zusammengeführt (das `Schlüssel: Wert` des Imports für denselben
  Schlüssel), Zubehör wird vereinigt. CSV-, JSON- und BMEcat-Dateien ersetzen die
  Artikel ihrer Nummern weiterhin. Parts Manager und `parts_import` laden eine große
  Datei in mehreren Anfragen hoch; eine Datei darin, die größer ist, als der
  Artikelserver annimmt (32 MB, etwa manche 3D-Makros von ABB), wird nicht gespeichert
  und genannt, der Artikel behält das daraus gelesene Modell.

### Klassen und Importschemata

Ein Artikel hat eine **Klasse** eines Klassifikationssystems (Code, Name und System; *Allgemein* im Artikeleditor, die Eigenschaften
`part.class` und `part.class_name`, CSV-Spalten `Class system`, `Class` und `Class name`). Ein BMEcat-Katalog gibt jedem Produkt seine
Klasse. Das Programm bringt keine Klassen mit, da die Daten solcher Systeme lizenziert sind: Der Dialog *Klasse der Artikel* (*Klasse
wählen…* im Artikeleditor und im Dialog *Artikelimport*) zeigt den Baum des letzten BMEcat-Katalogs mit einem
Klassifikationssystem oder den einer Datei, die Sie dort öffnen:

- ein BMEcat-Katalog mit einem Klassifikationssystem,
- eine CSV-Liste mit Kopfzeile: die Spalten `code` und `name` und dazu `parent` (der Code der Klasse darüber) oder `level` (1 ganz oben); `system` nennt das System.

Eine Datei mit mehr als 200.000 Klassen oder 32 Ebenen, mit einem doppelten Code oder mit einer Klasse über sich selbst wird abgelehnt.
Der Baum bleibt, bis das Programm beendet wird; der Artikel behält seine Klasse.

Ein **Importschema für Artikel** sagt, wie die Kataloge eines Lieferanten gelesen werden. Es ist ein Bibliothekselement des Projekts,
wird im Bereich *Schemata* unter *Importschemata für Artikel* bearbeitet und kann aus einem Standard kommen:

- *Lieferanten*: Ein Katalog, dessen Lieferant zu einem der Namen passt (`*` und `?`), nimmt das Schema von selbst, der nächste wird also wie der vorige gelesen. Ein Schema ohne Lieferanten gilt für alle anderen Kataloge.
- *Klassifikationssystem* und *Klasse*: das System, aus dem die Klasse genommen wird, und die Klasse der Produkte ohne eine.
- *Präfix* und *Artikelnummer*: der erste Teil der Artikelnummern und ihr Muster mit `{prefix}`, `{type}`, `{order}` und `{class}`.
- *Merkmale eines Produkts*: ein Merkmal nach Code oder Beschreibung, die Eigenschaft, in die es geht (`part.width`, `part.voltage`), oder die Zeile der technischen Daten, und der Text mit `{value}`, `{unit}` und `{feature}`. Ein Wert, der nicht zur Eigenschaft passt, geht in die technischen Daten; Merkmale ohne Zeile werden wie ohne Schema gelesen.
- *Produktgruppen der Klassen*: Produktgruppe und Produktuntergruppe einer Klasse und der Klassen darunter, auch beim Wählen einer Klasse im Dialog.

Befehle: `list_parts_import_schemes`, `set_parts_import_scheme`, `import_catalog_parts` (mit `class`, `classes`, `parts` und
`dry_run`), `list_part_classes`, `set_part_class`; auf der Befehlszeile `parts_import` mit `scheme`. Kataloge in ZIP-Archiven und
solche, die im Parts Manager oder auf der Seite des Artikelservers importiert werden, werden ohne Schema gelesen.

### Ein EPLAN-Symbol platzieren

**Artikel importieren** öffnen und die EDZ-Datei oder das Artikel-XML des Herstellers auswählen; ein Dialog meldet das Ergebnis: für jeden Artikel, was er bekommen hat (Funktionsvorlagen, Anschlusspunkte, Bohrbild, Bild, 2D-Frontansicht, 3D-Modell, die Darstellungen seines EPLAN-Makros) und was nicht gelesen werden konnte (bei einem Anschluss des Makros, der in seinen Symbolen fehlt: das Betriebsmittel, die Bezeichnungen, das Bibliothekssymbol und der Grund), und **In der Artikelverwaltung zeigen** öffnet den Artikel dort. Schlägt der Import fehl, nennt der Dialog den Grund; **Fehler melden…** öffnet dann den Fehlerbericht, ausgefüllt mit dem, was der Import über die Datei weiß (auch wenn der Import etwas ausgelassen hat). Auf dem Desktop kann das Artikel-XML ein begleitendes EMA aus demselben Verzeichnis laden. Unter **Einfügezentrum → Betriebsmittel** den Artikel suchen, auswählen und dann vor dem Platzieren die Variante wählen. Jede Zeile hat eine Vorschau und listet nicht aufgelöste Eigenschaften oder Bibliotheksverweise. Ein loses EMA lässt sich auch mit **Symbolbibliothek importieren** öffnen. Ausdrücklich gekennzeichnete Fenster mit mehreren Betriebsmitteln lassen sich als native Makros platzieren.

Der Decoder liest PXF-Fenstermakros, eingebettete Zeichnungsblöcke, affine Transformationen, einfache Vektorgrafik, Text, eingebettete Bilder (bis 1 MB je Bild) und ausgewählte Eigenschaftsfelder. Seine eingebauten SPECIAL-Zuordnungen decken die SPS- und Gerätekontakte 13, 17 und 20, die Stecker- und Buskontaktformen 34, 35 und 37, die zweiseitige Form 22 mit gemeinsamer Bezeichnung und die Übersichtsform 40 ab; der zweiseitige Geräteanschlusspunkt 393 erhält wie Form 22 zwei Anschlüsse. Diese Formen verwenden die Kontaktzeichnungen der EPLAN-IEC-Symbolübersicht von 2007, S. 1–2. Die Geräteanschlusspunkte 391 und 392 neuerer Makros (Festo, EPLAN 2025), die diese Übersicht nicht enthält, sind einzelne Anschlüsse, gezeichnet wie Form 17. Ein SPS- oder Geräteanschlusspunkt der IEC-Symbolbibliothek mit einem Anschluss (die Punkte L+, M und SH der ET-200SP-Makros von Siemens) ist ein Anschluss an seinem Einfügepunkt, und eine Funktion ganz ohne Anschlusspunkt (die Hauptfunktion eines SPS-Kastens, SPECIAL 14) hat nichts anzuschließen, ebenso wenig eine Blackbox, deren Anschlusspunkte offen bleiben (`n`, die Sensoren der Ventile von Festo); sie zeichnet nur ihren Rahmen. Ein zweiseitiger Steckerkontakt dieser Bibliothek (die Buchsen und Stifte der Servoregler von Festo, außen `2:1` und innen `2:1i` bezeichnet) erhält für seine Außenseite einen Anschluss am Einfügepunkt; seine Innenseite, die das Makro nicht verdrahtet, erhält keinen. Ein SPS-Kasten, der mit seinen Kanalpunkten gezeichnet ist, wird zu einer vollständigen SPS-Baugruppe: Jeder Punkt mit Datentyp und Richtung ist ein Kanal der Karte, je Richtung und Signal in der Reihenfolge seiner Kanalbezeichnung nummeriert, sodass die Baugruppe im SPS-Navigator erscheint. Physische XYZ-Anschlusspunkte gehören weiterhin zum Schaltschrankmodell.

Verbindungssymbole eines Fenstermakros werden zu nativen Objekten: T-Knoten (SPECIAL 64, 66, 67 und 72), Winkel (70) und Doppelabzweige (69) werden zu T-Abzweigen, Ecken und Kreuzungen, Unterbrechungsstellen (8) zum Symbol der Unterbrechungsstelle mit ihrem Namen, zum Anschlusspunkt in ihrer Linie gedreht, Verbindungsdefinitionspunkte ohne Grafik (45) zu Verbindungsdefinitionspunkten und Strukturkästen (2) zu Strukturkästen mit ihrem Rechteck und ihren Aspekten. Die Arme eines Verbindungssymbols sind die Richtungen der Anschlusspunkte seiner Definition `user:eplan-lib:SPECIAL:NUMBER:VARIANT` (aus einem Projektexport), mit der Platzierung gedreht; ihre Reihenfolge ergibt die Quelle und die beiden Ziele eines T-Abzweigs. Ein Winkel ohne diese Definition verbindet so, wie die Makros von Festo ihn zeichnen (Varianten A bis D: rechts und unten, rechts und oben, oben und links, links und unten); jedes andere Verbindungssymbol ohne sie bleibt eine nicht aufgelöste Platzierung. Ein Makro mit solchen Objekten ist ein Fenstermakro, auch mit nur einem Betriebsmittel, und sein Einfügen zeichnet die automatischen Verbindungen zwischen seinen Objekten, sodass seine Verbindungen erscheinen; sie gehören zu seinem Makrokasten, sodass das Aktualisieren des Kastens sie neu zeichnet und das Zurückspeichern sie behält. Mit *Autoverbinden* verbindet der Editor auch die noch freien Anschlusspunkte mit dem Rest der Seite.

Der Importer liest lokale Pin-Slot-Verweise und in Anführungszeichen gesetzte Verweise zur Potenzialweiterleitung über Stecker/Bezeichnung. Wechselseitige, eindeutige Verweise zwischen zugeordneten statischen Kontakten desselben Betriebsmittels erzeugen native Brücken. Einseitige Regeln, fehlende Ziele, unsichere Betriebsmittelidentitäten und nicht unterstütztes Betriebsmittelverhalten bleiben Diagnosen. Der Importer hält Autoverbinden-Unterbrechungen, Kabel-/Schirm-Metadaten und Verbindungsdefinitionspunkte getrennt von Leitungsstücken. Das Quell-XML enthält nicht unbedingt eine verlegte Drahtliste von Quelle zu Ziel. [EPLAN-Anschlusslogik](https://www.eplan.help/en-us/Infoportal/Content/Plattform/2022/Content/htm/xfctdefbrowsergui_d_anschlusslogik.htm)

**Nicht aufgelöste Platzierungen** einer Artikelvariante aufklappen, um den Master, das Quellobjekt sowie die Stecker- und Klemmenbezeichnungen zu sehen. Für eine Datei oder einen ganzen Herstellerordner gibt `cargo run -p openecraft-edz --example inspect -- PATH --references` JSON-Zeilen mit nativen Pins, offenen Verweisen, Verbindungssteuerungen und dem Weiterleitungsstatus je Darstellung aus. Koordinaten an nicht aufgelösten Platzierungen sind Einfügepunkte. Eine geprüfte native Definition mit dem Schlüssel `user:eplan-lib:LIBRARY:NUMBER:VARIANT` liefert ausdrückliche Pin-Anker. Eine Platzierung in einpoliger Darstellung mit einer Bezeichnung je Pol an jedem Punkt der Definition (`1;2;3;4;5;6` für drei Pole an zwei Punkten) erhält an jedem Punkt einen Pin je Pol, in der Reihenfolge ihrer Bezeichnungen: `1` am ersten Punkt, `2` am zweiten, `3` wieder am ersten; die Bezeichnungen an einem Punkt werden als `1/3/5` geschrieben. Ein solches Symbol ist die einpolige Darstellung seines Betriebsmittels: Eine einpolige Verbindung zwischen zwei dieser Punkte steht für einen Leiter je Pol, von der ersten Bezeichnung des einen Punkts zur ersten des anderen (`2`–`1`, `4`–`3`, `6`–`5`), und die Prüfung **Einpolig / allpolig** meldet einen Leiter, den der Schaltplan nicht verbindet. Nicht registrierte PDF-Grafik kann zum Vergleich unter `user:pdf-review:LIBRARY:NUMBER` aufbewahrt werden und nimmt nicht an der Zuordnung teil.

Unvollständige Varianten lassen sich prüfen und platzieren. Fehlende Mastersymbole, nicht unterstützte Eigenschaften, Platzhalterzustände und andere nicht behandelte Objekte werden gemeldet. Eingebettete Ebeneneinstellungen sowie ausdrückliche Stiftbreiten und vordefinierte Farben werden übernommen. Eigene Paletten, exakte Strichmuster und Füllungen können von EPLAN abweichen. Die automatische Rekonstruktion der Verdrahtung eines vollständigen EPLAN-Projekts und die Umwandlung von 3D-Modellen liegen außerhalb des 2D-Decoders. Ein erneuter Import aktualisiert unbearbeitete Grafik mit kompatiblen Endpunkten. Lokale Änderungen und vorhandene Pin-Geometrien haben Vorrang vor einer widersprechenden Revision. Die Vorgabe und die entfernten Varianten eines Artikels bleiben wie gewählt (*Symbolvarianten* im Artikeleditor).

Die Definitionen `user:eplan-lib:LIBRARY:NUMBER:VARIANT` müssen nicht von Hand gezeichnet werden: `import_eplan_symbols --path <export.epj>` liest sie aus einem Projektexport (PXF) von EPLAN (am Inhalt erkannt, gleich welche Endung die Datei hat), der die Symbolbibliotheken der Stammdaten des Projekts enthält: die Anschlusspunkte (mit ihren Richtungen) und die Grafik jeder Variante. Es liest auch den Export einer einzelnen Symbolbibliothek (`.esl`, *Stammdaten › Symbole › Exportieren* in EPLAN), die ihre Wurzel benennt; ein Projektexport ohne Stammdaten führt die Bibliotheken ohne ihre Symbole auf. `--symbols` nennt die zu lesenden Symbole (`IEC_symbol/20/0` oder `IEC_symbol/20` für alle Varianten); ohne Angabe liest das Werkzeug die Master, die die Makros seiner Artikel nicht zuordnen konnten und für die das Projekt keine Definition hat, sodass von Hand gezeichnete oder korrigierte Definitionen bleiben; `--refresh` liest auch die Definitionen des Projekts erneut. Eine Definition mit demselben Schlüssel wird ersetzt, sodass ein geändertes Bibliothekssymbol aktualisiert wird, und das Ergebnis nennt die ersetzten Schlüssel. Derselbe Import ist der Befehl `import_eplan_symbol_definitions` des Zeichnungs-Plugins, der den Text des Exports annimmt (`xml`). Nur die gewünschten Symbole werden gelesen, sodass auch ein großer Export in Sekunden eingelesen ist. Zuvor importierte Fenstermakros und Artikel behalten ihre nicht aufgelösten Platzierungen: Importieren Sie sie erneut, um sie mit den neuen Definitionen abzubilden.

Im Editor zeigen *Symbolbibliothek importieren…* und eine abgelegte `.esl`-Datei die Symbole des Exports in der Importvorschau, eine Zeile je Symbol mit allen seinen Varianten. Haken Sie die Symbole an, die das Projekt braucht (eine Bibliothek enthält Tausende), und übernehmen Sie sie: Sie kommen in einem Rückgängig-Schritt hinzu. Warten Artikel des Projekts auf Symbole der Datei, sind zuerst nur diese angehakt. Eine Definition, die das Projekt schon hat, bleibt, wie sie ist, und die Vorschau zählt die in der Datei anders gezeichneten. `import_into --path <library.esl> --dry_run false` fügt auf der Kommandozeile alle Symbole des Exports hinzu.

Auf dem Desktop nimmt der Editor diese Definitionen selbst aus einem Ordner mit solchen Exporten von Symbolbibliotheken: *Einstellungen › Allgemein › EPLAN-Symbolbibliotheken › Ordner wählen…* (oder dieselbe Zeile im Dialog *Artikelimport*). Ein Import einer EDZ-Datei, einer Artikeldatei oder eines Fenstermakros fügt dann die Definitionen, die seinen Makros fehlen, aus diesem Ordner dem Projekt hinzu. OpenECraft liefert keine EPLAN-Symbolbibliotheken mit; der Ordner enthält die Exporte Ihres eigenen EPLAN, und `parts_import --master_data <Ordner>` macht dasselbe auf der Kommandozeile.

## Herstellerpräfixe

Eine Artikelnummer wird als `<prefix>.<rest>` geschrieben: das Herstellerpräfix, ein Punkt
und der Rest der Nummer (`SIE.3RT2015-1BB41`, `WAGO.221-412`, `PXC.2904600`). Das Präfix
ist der Text vor dem ersten `.`. Eine Nummer ohne `.` hat kein Präfix, und ihre Datei liegt
im Ordner `_`. Die Datei des Artikels ist `<prefix>/<rest>.json` unter dem Artikelordner
(`crates/openecraft-parts/src/part_file.rs`). Der Präfixordner wird in Großbuchstaben
geschrieben und fasst höchstens 16 ASCII-Zeichen, sodass `sie.x` und `SIE.y` den Ordner
`SIE` teilen. Gelesen wird die Nummer aus der Datei, nie aus ihrem Namen.

EPLAN-Dateien geben Hersteller und Lieferant eines Artikels als Code an (`SIE`). Der Import
schreibt den Namen eines bekannten Codes (`Siemens`), wie ihn die mitgelieferten Kataloge
haben; ein unbekannter bleibt, wie er ist. Der Export nach EPLAN schreibt wieder den Code.
Artikel, die eine frühere Version mit einem Code gespeichert hat, behalten ihn: Filter,
Sortierung und der Artikelserver behandeln Code und Namen als einen Hersteller und zeigen
den Namen, und die Suche findet einen Artikel über beide. `MANUFACTURERS` und `ALIASES` in
`crates/openecraft-parts/src/tidy.rs` halten die eingebauten Codes, die Namen und andere
Schreibweisen, die ein Import erkennt (`Moeller` und `Eaton` sind `MOE`).

*Hersteller* in der Artikelverwaltung öffnet die Liste der Kurznamen (`SIE`) und Langnamen
(`Siemens`), die auch für den Lieferanten gilt. Sie beginnt mit den eingebauten Codes;
Einträge lassen sich hinzufügen, ändern und löschen, und *Eingebaute Einträge
wiederherstellen* verwirft diese Änderungen. Ein Kurzname gehört zu einem Eintrag, ohne
Rücksicht auf Groß- und Kleinschreibung. Der Import von Artikeldateien, der Export nach
EPLAN, die Filter, die Suche und die Artikelbäume des Editors folgen der Liste; Artikel
bleiben, wie sie gespeichert sind. Ein eingebauter Name, der nur anders geschrieben wurde
(`Siemens AG`), gilt weiter für die als `Siemens` gespeicherten Artikel. Die Liste gehört
zur Artikeldatenbank: Der Artikelordner hält die Änderungen in `manufacturers.json`
(`{ "ACME": "Acme Controls", "GE": null }`, `null` für einen gelöschten Eintrag), sodass
spätere eingebaute Codes dazukommen. Ein Artikelserver hält eine eigene Liste, die
*Hersteller* im Parts Manager zeigt und bearbeitet; *In Datenbank laden* übernimmt
ihre Einträge mit den Artikeln. Der Import von EPLAN-Projekten verwendet die Liste der
Artikeldatenbank, die Befehlszeile die von `--parts_database` oder des gewählten
Artikelservers. Die Rechte auf einem Artikelserver richten sich nach den eingebauten Codes.

Ein
BMEcat-Import baut eine neue Nummer aus dem ersten Wort des Hersteller- oder
Lieferantennamens, nur ASCII-Buchstaben und Ziffern, in Großbuchstaben
(`Phoenix Contact GmbH` ergibt `PHOENIX.2904600`). Ein Katalog, der zum Repository
beigetragen wird, verwendet das beanspruchte Präfix des Herstellers.

### Verwendete Codes

| Code | Hersteller |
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

| Schreibweise | Code |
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

Die mitgelieferten Kataloge (`crates/openecraft-parts/catalogs/`) verwenden diese Präfixe
in ihren Artikelnummern: `ABB`, `BECK`, `COSMO`, `DEH`, `GIRA`, `HAG`, `JAN`, `JINKO`,
`JUNG`, `LDV`, `LONGI`, `LOX`, `MDT`, `MEN`, `MER`, `PXC`, `PYL`, `SCH`, `SIE`, `SIG`,
`SJ`, `SPE`, `THEB`, `VIC`, `WAGO`, `WEI`. Die generischen Beispielartikel verwenden
`GEN`. Ein dort schon verwendetes Präfix ist vergeben, auch wenn `MANUFACTURERS` es
nicht aufführt. Schneider Electric ist `SE` in `MANUFACTURERS`; die Artikelnummern des
mitgelieferten Katalogs verwenden `SCH`. Der mitgelieferte Signify-Katalog verwendet
`SIG`; `MANUFACTURERS` führt `SIG` als Sigmatek. Diese veröffentlichten Nummern bleiben,
wie sie sind.

### Ein Präfix wählen

Ein Hersteller, der noch nicht aufgeführt ist, erhält ein Präfix im selben Pull Request,
der seine ersten Artikel hinzufügt:

1. Einen kurzen, eindeutigen ASCII-Code in Großbuchstaben wählen, den `tidy.rs`, die
   mitgelieferten Kataloge, `GEN` und `_` frei lassen. Ein Code soll eine Marke
   bezeichnen.
2. Ein etablierter Herstellercode des EPLAN Data Portal, wenn es einen gibt (`SIE`,
   `PXC`, `WAGO`), kann eine nützliche Referenz für die Interoperabilität sein. Im
   Prinzip kann OpenECraft zwischen den Herstellercodes von EPLAN-`.edz`-Dateien und
   den eigenen Codes übersetzen. EPLAN-Behelfslösungen wie `A-B_N` bleiben ungenutzt.
3. Den Code und den Herstellernamen zu `MANUFACTURERS` hinzufügen. Eine übernommene
   Marke oder eine Untermarke als `<Brand> by <Parent>` benennen, auch bei einer
   mehrstufigen Kette (`Allen-Bradley by Rockwell Automation`,
   `SolaHD by Appleton by Emerson`). Andere Schreibweisen desselben Herstellers zu
   `ALIASES` hinzufügen, wenn importierte Artikel sie tragen, auch den Namen der Marke
   allein (`SolaHD`): Aus `MANUFACTURERS` wird nur der ganze Name erkannt.
4. Dieses Präfix in jeder neuen Artikelnummer des Herstellers verwenden (`HAG.HTG911H`).

Der Präfixordner fasst höchstens 16 ASCII-Zeichen. Buchstaben und Ziffern bevorzugen.
Einen Bindestrich oder ein Plus behalten, wenn der gewählte Code eines hat (`A-B`,
`P+F`).

### Übernahmen, Fusionen und Untermarken

Wenn ein Hersteller einen anderen übernimmt, bleiben die Präfixe bereits veröffentlichter
Artikelnummern. `MOE.…` in ein neues Eaton-Präfix umzubenennen würde jedes Projekt und
jede EDZ-, CSV- und JSON-Datei zurücklassen, die schon die alte Nummer nennt.

Eine übernommene Marke oder eine Untermarke als `<Brand> by <Parent>` benennen, auch bei
einer mehrstufigen Kette: `Allen-Bradley by Rockwell Automation`, `Moeller by Eaton`,
`Tripp-Lite by Eaton`, `SolaHD by Appleton by Emerson`, `Red Dot by ABB`,
`Thomas & Betts by ABB`, `Pass & Seymour by Legrand`.

Ein Herstellercode soll eine Marke bezeichnen, sodass eine Untermarke von ihrem
Mutterkonzern unterscheidbar bleibt. Eaton verkauft auch Artikel unter eigenem Namen
(zum Beispiel `ETN.2050A11G25`). Die bestehenden Einträge in `tidy.rs` (`Allen-Bradley`,
`Eaton (Moeller)` und die Abbildung von `Moeller` und `Eaton` auf `MOE`) sind die
heutigen Legacy-Einträge; neue Codes folgen der Konvention oben.

- Andere Schreibweisen desselben Herstellers gehören in `ALIASES`. Die veröffentlichten
  Moeller-Artikel tragen schon `MOE`, deshalb werden die Legacy-Schreibweisen `Moeller`
  und `Eaton` weiter auf `MOE` abgebildet.
- Eine Marke, die weiter aktiv unter eigenem Namen verkauft wird, erhält ein eigenes
  Präfix. Merten-Artikel des mitgelieferten Katalogs sind `MER.…`;
  Schneider-Electric-Artikel dieses Katalogs sind `SCH.…`. Dasselbe gilt für Red Dot by
  ABB, Thomas & Betts by ABB, Pass & Seymour by Legrand, Tripp-Lite by Eaton und
  SolaHD by Appleton by Emerson.
- Nur Artikel, die wirklich allein unter dem Namen des Mutterkonzerns veröffentlicht
  werden, verwenden das Präfix des Mutterkonzerns.
- Historische Schreibweisen des übernommenen Namens werden weiter über `ALIASES` auf den
  Code abgebildet, den die Artikel verwenden.

### Lesbare Codes

OpenECraft behält lesbare Herstellercodes wie `WAGO`, `SIE` und `PXC` in der
Artikelnummer. Wer eine Stückliste, eine CSV-Datei oder einen Artikelordner liest, sieht
den Hersteller auf einen Blick, und wer beiträgt, kann ein Präfix prüfen, ohne eine
Kennung nachzuschlagen. Undurchsichtige GUIDs würden ein späteres Umbenennen eines Codes
billiger machen, und sie würden jede Artikeldatei schwerer lesbar machen. Wenn sich ein
Code je ändert, behalten alte Forks und EDZ-, CSV- und JSON-Dateien ihr historisches
Präfix. Die Dateien lesbar und einfach zu halten, ist für jetzt das richtige Gleichgewicht.
