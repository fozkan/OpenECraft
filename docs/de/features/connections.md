# Leitungen, Kabel, Potenziale und Nummerierung

Wie Verbindungen zu Kabel, Farbe, Querschnitt und Nummer kommen und wie Betriebsmittel, Seiten und Leitungen nummeriert werden.

## Potentialdefinitionen

**Potentialdefinitionen** (*Verbindungen › Potenziale…*): Art (L, N, PE, DC +/−, Signal),
Spannung, Aderfarbe (Codes nach IEC 60757) und Querschnitt je Potenzial; Voreinstellungen
IEC 60204-1 (Maschinen, neue Projekte) und IEC 60445 (Phasenfarben). Leitungen ohne
eigene Farbe / eigenen Querschnitt übernehmen sie von einer mit ihnen verbundenen
Leitung (oder über eine Unterbrechungsstelle fortgesetzten), sonst vom Potenzial ihrer
Verbindung (auch hinter Klemmen), sonst aus der Projektvorgabe für Verbindungen ohne
definiertes Potenzial; Kabeladern behalten die Werte des Kabels.
Eine Verbindung ohne eigenes Potenzial übernimmt das vor den Polen eines Geräts (nie einen Schutzleiter), dessen
Funktionsdefinition es weiterführt (*Potenzial wird durch die Pole weitergeführt*:
standardmäßig Leitungsschutzschalter, Sicherungen, Fehlerstromschutzschalter,
Motorschutzschalter, Überlastrelais, Hauptschalter und Hauptkontakte, ein Zähler über die
Anschlusspaare, durch die der Strom fließt), sodass die Leitung hinter einem
Leitungsschutzschalter weiterhin L1 ist; dort von Hand gesetzte Werte gehören dem Abzweig
und werden nicht als Abweichung gemeldet.
Ein Unterbrechungspunkt dahinter mit eigenem Namen (`3L1`) beendet das Potenzial nicht, es sei
denn, dieser Name ist ein Potenzial des Projekts.
Welche Anschlusspunkte einen Pol bilden, sagt die Funktionsdefinition (*Strom fließt durch*):
die eingebauten paaren `1:2 3:4 5:6 7:8 N:N'`, `L1:T1`, `1/L1:2/T1` und Ähnliche ihres
Symbols, gleich welche Bezeichnungen das platzierte Symbol hat; eine Definition des Projekts
für ein Symbol mit anderen Namen gibt eigene Paare an. Die Prüfung meldet ein Schutzgerät,
dessen Definition kein passendes Paar hat.
Die Leitungseigenschaften zeigen den automatischen Wert und woher er kommt; die
Leitungslisten, die Schaltschrankverdrahtung, die Kanalfüllung, die Aderendhülsen, die
Kabelbäume und die Beschriftung verwenden ihn. Die Prüfung meldet GNYE außerhalb von
Schutzleitern und PE in anderen Farben, manuelle Werte, die von der Definition abweichen,
und Potenziale ohne Definition. *Ansicht › Aderfarben* (mit dem Projekt gespeichert)
zeichnet die Leitungen im Schaltplan und im PDF- / SVG-Export in ihrer Farbe;
zweifarbige Leitungen wie GNYE werden gestrichelt in ihrer zweiten Farbe gezeichnet.
Die Adern von Kabeln werden in der Farbe der Ader gezeichnet. *Farbe der Adern von Kabeln* in *Verbindungen › Leitungskreuzungen…*
(`set_wire_colors --cores potential`) zeichnet sie stattdessen in der Farbe ihres Potentials; eine am Draht selbst gesetzte
Farbe gewinnt, und Auswertungen behalten die Farbe der Ader.
*Farbcodes des Projekts* (im selben Fenster oder `set_wire_color_code`) ergänzen die Codes
der IEC 60757, jeder mit seinem Namen und der Farbe, in der er gezeichnet wird, etwa
`LBU` hellblau für den Neutralleiter und `DBU` dunkelblau für DC-Steuerstromkreise; sie
gelten überall, wo eine Aderfarbe angegeben wird (Verbindungen, Potenziale, Vorgabe, zwei
Farben wie `WH/LBU`), und Verbindungslisten, Verbindungsbeschriftungen und Markierung
zeigen sie so, wie sie geschrieben sind. Ein Code, den Verbindungen oder Potenziale
verwenden, kann nicht gelöscht werden. Auswertungsformate lesen den Namen der Farbe als `connection.color_name`
(`list_connections` gibt ihn auch aus): die der IEC 60757 übersetzt das Programm, die des Projekts sein Wörterbuch.

In einem neuen Projekt gehen die Vorgaben des Projekts durch die Potenziale weiter: Eine Verbindung eines definierten Potenzials
übernimmt vom Projekt jeden Wert (Farbe, Querschnitt, Leitertyp, Artikel), den weder ihre Leitung noch ihre Klasse noch das Potenzial
setzt. Ein Schutzleiter übernimmt keine Farbvorgabe. Ein älteres Projekt zeigt weiter, was es zeigte, bis im Bereich Potenziale *Über die
Potenziale weitergeben* eingeschaltet wird; vorher wird genannt, wie viele Verbindungen andere Werte erhalten. Der Befehl
`set_wire_defaults` nimmt `through_potentials`, und `dry_run` zählt nur.

Ein Potenzial und ein Verbindungsdefinitionspunkt können eine **Ebene** nennen (*Ebene* im Bereich Potenziale und in den Eigenschaften
des Punkts, `line_layer` von `set_potential` und der Befehle der Definitionspunkte): Die Verbindungen werden mit Linienart und Linienstärke
der Ebene gezeichnet und mit ihrer Farbe, wo sie keine Aderfarbe zeigen, am Bildschirm, im Druck und in Exporten. Der Punkt geht dem Potenzial
vor. Eine ausgeblendete oder nicht gedruckte Ebene blendet die Verbindungen nicht aus.

**Verfolgen** (*Verbindungen › Potenziale*) hebt die Verbindung der ausgewählten Leitung auf jeder Seite hervor und bleibt beim
Blättern an; derselbe Befehl erneut schaltet es aus. *Netz verfolgen* folgt den Leitungen über Unterbrechungspunkte bis zu den
nächsten Anschlüssen von Betriebsmitteln und Klemmen, *Signal verfolgen* geht weiter durch Klemmen, Stecker und
Schutzgeräte (Sicherungen, Leitungsschutzschalter) bis zu den Hauptkontakten, die es schalten, und den Verbrauchern, *Potenzial verfolgen* auch
durch Hauptkontakte und Hauptschalter. Das Verfolgen endet, wo eine Leitung einen eigenen Potenzialnamen hat (`1L1` hinter einem Schutzschalter). Der Befehl
`track_connection` (`wire`, `extent` net, signal oder potential) listet die erreichten Seiten, Leitungen und Anschlüsse.

Die Karte *Stellen im Schaltplan* im Bereich Potenziale (*Verbindungen › Potenziale*) listet jedes Potenzial mit einem Symbol,
auch eines ohne Definition: die Querverweise seiner Potenzialsymbole und Unterbrechungspunkte (ein Klick zeigt einen), seine Seiten
und *Potenzial verfolgen*, das es von dort aus verfolgt. Der Befehl `list_potential_places` (wahlweise `name`) liefert dasselbe mit den Leitungen.

**Nur die Leitungsnummer** in den Eigenschaften eines Verbindungsdefinitionspunkts (`number_only` der Befehle der Definitionspunkte) macht ihn zu einem
Punkt allein für die Nummer: Seine anderen Werte entfallen, die Befehle lehnen neue ab, und die Leiter behalten ihre, auch die Kabelader. Eine
Farbe, die im Bereich Verbindungen für die Verbindung eingegeben wird, kommt an einen anderen ihrer Punkte oder an einen neuen.

**Verdrahtungsreihenfolge**: In den Eigenschaften einer Leitung oder eines Verbindungsdefinitionspunkts auf einem Netz mit drei oder mehr Anschlüssen listet
*Verdrahtungsreihenfolge* diese in der Reihenfolge, in der sie verdrahtet werden. Die Pfeile verschieben einen, *Einer nach dem anderen* verdrahtet jeden mit
dem nächsten, *Alle vom ersten* jeden anderen mit dem ersten. Die Reihenfolge steht an einem Verbindungsdefinitionspunkt auf dem Netz und zählt in der
Verbindungsliste, den Verdrahtungslisten und im Schaltschrankaufbau; *Wie gezeichnet* nimmt sie weg. Gezeichnete Ziele gehen vor: Ein Netz mit einem
T-Stück oder auf einer Seite, die ihre gezeichneten Leitungsziele verwendet, wird verdrahtet, wie es gezeichnet ist. Anschlüsse, die später dazukommen, folgen am Ende. Sie bleibt bei ihren Betriebsmitteln, wenn diese umbenannt, verschoben oder kopiert
werden; die Prüfung widersprüchlicher Definitionspunkte meldet eine, die einen Anschluss nennt, der nicht mehr auf dem Netz liegt. Befehl:
`set_wiring_order`.
*Kürzeste im Schaltschrankaufbau* bringt die Anschlüsse in die eine Kette mit den kürzesten Leitungen zwischen den Betriebsmitteln, wie sie platziert sind,
geführt durch die Kabelkanäle. `order_wiring` tut es für jedes Netz (`dry_run`: listet nur, was es spart); ein Netz mit einer von Hand gesetzten Verdrahtungsreihenfolge
bleibt, wenn nicht eine seiner Leitungen genannt ist, und eines mit gezeichneten Zielen, Brücken, Kabeln oder nicht platzierten Betriebsmitteln immer. Eine Reihenfolge, die er
ermittelt hat, ermittelt er neu.

**Regeln für die Verdrahtungsreihenfolge**: *Verdrahtungsreihenfolge von Netzen* in *Verbindungen › Leitungskreuzungen…* (`wiring_rules`) sagt, wie ein Netz
ohne gezeichnete Ziele verdrahtet wird. Es zählt die erste Regel für die Art und den Namen seines Potenzials: *Einer nach dem anderen* mit den kürzesten
Leitungen, *Alle vom ersten* oder *Wie gezeichnet*, was das Netz lässt, wie es ist, etwa einen Sicherheitskreis, dessen Reihenfolge zur Auslegung gehört.
*Erstes Betriebsmittel* nennt das Betriebsmittel, von dem es ausgeht, etwa die Schiene des Schutzleiters `-XPE*` (mit oder ohne seine Struktur); *Je Gehäuse* hält die Betriebsmittel eines
Gehäuses zusammen, damit wenige Leitungen es verlassen. *Nach den Regeln* in *Verdrahtungsreihenfolge* wendet sie auf ein Netz an, `order_wiring` auf alle.
Die Prüfung *Verdrahtungsreihenfolge von Netzen* meldet ein Netz, dessen Reihenfolge sich nicht ermitteln lässt, zum Beispiel weil ein Betriebsmittel nicht
platziert ist. Eine einmal ermittelte Reihenfolge bleibt, wenn Betriebsmittel verschoben werden, bis sie neu ermittelt wird; auf einer freigegebenen Seite
ändert sie sich nicht.

**Mehrere Punkte auf einer Verbindung** fasst *Punkte der Verbindung zusammenfassen* in den Eigenschaften eines von ihnen zusammen, im ganzen Projekt
`merge_definition_points` (`dry_run`: listet sie nur): Der Punkt, der zuerst zählt, übernimmt die Werte, die nur die anderen angeben, und ihre Beschreibungen,
die anderen entfallen. Die Verbindung behält ihre Werte. Ein Punkt mit einer Kabelader seiner eigenen Leitung bleibt, ebenso Punkte auf freigegebenen Seiten.

**Freigabe**: Eine Revision, die freigegeben wird, behält die Reihenfolge jedes Netzes, auch derer, für die niemand eine gesetzt hat. Solange die Seiten eines
Netzes freigegeben sind, wird es in Auswertungen, Fertigungsdaten und im Schaltschrankaufbau in dieser Reihenfolge verdrahtet, auch wenn ein Betriebsmittel in
ein anderes Gehäuse kommt; sobald eine seiner Seiten in der nächsten Revision geändert wird, ergibt sich die Reihenfolge wieder aus dem Definitionspunkt, der
Zeichnung und dem Schaltschrankaufbau. Die Prüfung *Verdrahtungsreihenfolge von Netzen* nennt ein Netz, das andere Anschlüsse hat als bei seiner Freigabe.

Ein Potenzial nennt seine **Frequenz** und seine **Gegenpotenziale**: die, an die ein Verbraucher an ihm auch angeschlossen sein darf (`N`, `L2`
und `L3` für `L1`). Die Prüfung der Potenzialdefinitionen meldet einen Motor, eine Heizung, eine Spule, ein Ventil, eine Bremse, eine Leuchte oder
eine Steckdose zwischen zwei Potenzialen, von denen eines seine Gegenpotenziale nennt und keines das andere; ein Schutzleiter passt zu jedem
Potenzial. Sie kennt nur die Potenziale, die den Verbraucher mit Namen, durch Sicherungen oder Hauptkontakte erreichen: Eine Spule hinter einem
Steuerkontakt wird nicht geprüft, ein Potenzial ohne Gegenpotenziale auch nicht. `set_potential` nimmt `frequency` und `counter_potentials`.

## Verbindungsklassen

**Verbindungsklassen** (*Verbindungen › Verbindungsklassen*) geben Verbindungen, die
elektrisch getrennt sind, aber einem Standard folgen – Steuerung 24 V, Sicherheit,
Analogsignale –, eine gemeinsame Farbe, einen Querschnitt und einen Leitertyp, ohne
ihre Netze zu verbinden. Der Bereich listet die Klassen mit der Zahl ihrer Verbindungen;
eine Klasse wird in ihrem Feld umbenannt (Escape behält den alten Namen), und ihre
Verbindungen folgen. Eine Verbindung, mehrere Verbindungen oder ein
Verbindungsdefinitionspunkt wählen ihre Klasse im Feld *Verbindungsklasse* der
Eigenschaften; ein Definitionspunkt gibt seine Klasse den Verbindungen seiner
Verbindung. Eine Verbindung nimmt eine Farbe oder einen Querschnitt, die an ihr oder an
einer mit ihr verbunden gezeichneten Verbindung gesetzt sind, sonst die ihrer Klasse
oder der Klasse einer mit ihr verbundenen Verbindung, sonst die ihres Potenzials,
andernfalls die Projektvorgabe: Eine geänderte Klasse ändert jede ihrer Verbindungen
ohne eigenen Wert. Eine entfernte Klasse gibt ihren Verbindungen die Werte ihres
Potenzials zurück; das Umbenennen oder Entfernen einer Klasse, deren Verbindungen auf
freigegebenen Seiten liegen, fragt nach der nächsten Revision. In ein anderes Projekt
kopierte Seiten bringen die Klassen mit, die dem Ziel fehlen. Die Prüfung nennt
Verbindungen einer Klasse, die das Projekt nicht hat.

**Leitertyp** und **Artikel** (Artikelnummer) einer Leitung haben Vorgaben in derselben Reihenfolge wie die Farbe: Eine
Verbindungsklasse, die Definition des Potenzials und, für Verbindungen ohne definiertes Potenzial, das Projekt
(*Verbindungen › Potenziale*, Befehle `set_connection_class`, `set_potential` und `set_wire_defaults`) können sie nennen. Ein
leeres Feld einer Leitung oder eines Definitionspunkts zeigt den geltenden Wert und seine Herkunft. Kabeladern übernehmen keine
Vorgabe, denn ihr Material ist das Kabel.

## Kabel

Kabeldefinitionen (Kennzeichen, Typ, Adern, Querschnitt, Länge, Artikel aus der
Produktgruppe *Kabel*). Leitungen werden Adern zugewiesen (mehrere Leitungen auf einmal
erhalten die freien Adern der Reihe nach, die Leitungen einer Verbindung teilen sich eine
Ader; *Nach oben* und *Nach unten* des Kabel-Navigators oder `move_cable_core` ändern die
Reihenfolge der Adern und damit, welche freie Ader die nächste Leitung erhält, während die
Leitungen ihre behalten); Adern und das Kabelkennzeichen werden im Schaltplan gezeigt, mit einem Strich quer
über die Leitung, wo eine Kabeldefinitionslinie des Kabels sie kreuzt (sonst bei 30 % der
Leitung). Die Aderbezeichnung und das Kabelkennzeichen einer ausgewählten Leitung lassen
sich an ihren Platz ziehen und behalten ihren Versatz von dort; *Zurücksetzen*
in den Leitungseigenschaften (oder `update_wire` mit leerem `core_offset` /
`cable_offset`)
platziert sie wieder automatisch. Berichte Kabelübersicht und
Kabelplan, Kabel in der Stückliste nach Länge, Prüfungen auf unbekannte Kabel, Adern, die
doppelt verwendet werden oder nicht im Kabel sind.

*Einheit der Kabellängen* in *Verbindungen › Leitungskreuzungen…* (`cable_length_unit --unit ft`) gibt die Längen
im Fenster *Kabel*, in der Kabelübersicht, im Kabelanschlussplan, in den Kabelsummen und in der
Kabeldimensionierung in Fuß statt in Metern an. Die Kabel behalten ihre Längen, gespeichert in Metern; ein
Auswertungsformular findet die Längenspalte in beiden Einheiten. Die Stückliste, die Tabellen, eigene
Auswertungsdefinitionen und die Befehle bleiben bei Metern.

Die *Bemessungsspannung* eines Kabels ist die seines Artikels oder die im Fenster *Kabel* eingetragene (`set_cable --voltage "300/500 V"`);
von zwei Werten zählt der zwischen den Leitern. Die Wahl eines anderen Artikels, der eine Spannung nennt, löscht den Eintrag. Die Prüfung
*Bemessungsspannung der Kabel* und der Kabelnavigator vergleichen sie mit den Spannungen der Potenziale, die das Kabel führt: eine
höhere ist ein Fehler. Fehlende Daten gelten nie als gut: ohne Bemessungsspannung, mit einer Verbindung, deren Potenzial
keine nennt, oder mit mehreren Phasen von 230 V, zwischen denen 400 V liegen können, lautet die Antwort nicht geprüft.
`list_cable_voltages` listet den Vergleich.

Das Filterfeld des Kabel-Navigators behält die Kabel, deren Kennzeichen, Typ, Artikel oder
Beschreibung den Text enthält. *Ansicht wählen* im Bereichsmenü (`⋯`) bietet *Kabel nach Struktur*,
*Kabel nach Typ* und *Kabel nach Artikel* an; dieselben Ansichten zeigt `run_view`, mit dem Text als Eingabe `text`.

Bei einem Kabel mit Artikel vergleicht der Kabelnavigator die Adern mit denen, die der Artikel nennt: Eine Ader mit dem
Vermerk *nicht im Artikel* hat der Artikel nicht, und eine Zeile unter den Adern nennt die des Artikels, die dem Kabel
fehlen. Ist der Artikel unbekannt oder nennt er keine Adern, sagt die Zeile, dass nichts geprüft wurde. `list_cable_cores`
antwortet dasselbe mit `in_part` an jeder Ader und `missing`.

Eine Kabeldefinitionslinie kann einen *Schirm* zeichnen. Mit einem Namen in ihren Eigenschaften ist er der Schirm dieses
Namens am Kabel (`show_shield --page 1 --id 42 --name S1`): Ein neuer umfasst die Adern, die die Linie kreuzt, und eine
weitere Linie mit demselben Namen, auch auf einer anderen Seite, zeigt denselben Schirm und fügt die Adern hinzu, die sie
kreuzt. Ein anderer Name ist ein anderer Schirm; an der einzigen Linie eingegeben, die einen Schirm zeigt, benennt er ihn um. Der
Name steht vor dem Anfang der Linie. Eine gekürzte Linie nimmt dem Schirm keine Ader. Die Prüfung der Kabeladern
meldet einen Namen, zu dem das Kabel keinen Schirm hat, und eine gekreuzte Ader, die der Schirm nicht umfasst; der Befehl
`show_shield` mit demselben Namen fügt die Ader hinzu.
Die Adern eines Kabels werden als Bezeichnungen mit Leerzeichen dazwischen eingegeben (`BN BK GY GNYE`)
oder in Kurzform: `4x1.5` ergibt die Adern 1 bis 4 mit 1,5 mm², `4G1.5` drei Adern und den Schutzleiter
GNYE, `2x2x0.5` zwei verseilte Paare, `3x14 AWG` eine Größe in AWG und `4G` nur die Adern. Die Leitungen bleiben
auf den Adern an ihrer Stelle. Die Eingabetaste oder das Verlassen des Feldes übernimmt die Adern; eine
Kurzform, die kein Kabel ergibt (`3x120+70`, `0x1.5`), wird mit dem Grund abgelehnt. `add_cable` und `set_cable` nehmen dasselbe in `cores`.

**Aderpaare** im Kontextmenü eines Kabels im Kabel-Navigator legt fest, welche Adern miteinander verseilt sind: paarweise oder in Sternvierern, in der Reihenfolge
der Adern, ohne den Schutzleiter. Die Eingabe der Adern als `2x2x0.5` tut es auch, ebenso ein Kabelartikel, dessen Daten sie nennen
(`Core pairs: 1 1 2 2`). Die Eigenschaft *Aderpaare* des Kabels nimmt jede andere Aufteilung an. Jede Ader zeigt ihr Paar im
Navigator, und die Prüfung `cable_cores` meldet ein Paar mit nur einer Ader.

*Zusatzlänge der Feldkabel* in den Eigenschaften eines Betriebsmittels kommt zu jedem Feldkabel hinzu, das an ihm endet, einmal je
Ende, z. B. für den Weg in einer Maschine vom letzten Knoten bis zum Motor. Sie gilt zusätzlich zur Reserve und zur Länge im Schaltschrank, die
die Regeln der *Feldverdrahtung* jedem Kabel geben; danach wird die Schnittlänge aufgerundet. `field_plan` zeigt beide Enden als
`extra_m`. Eine negative Länge wird gemeldet und nicht addiert. In 3D verlegte Kabel in einem Schaltschrank lesen sie nicht.

**Kabel erzeugen…** in *Verbindungen › Kabel* erzeugt Kabel für die Verbindungen ohne Kabel:
die zwischen Geräten verschiedener Einbauorte (`+`) im ganzen Projekt oder auf der aktuellen Seite
oder alle Verbindungen der ausgewählten Geräte. Jedes Gerätepaar erhält ein Kabel mit einer Ader je
Verbindung, oder jedes Symbol eines Geräts sein eigenes (der Motor und seine Bremse); der
Schutzleiter nimmt die grün-gelbe Ader. Der Dialog listet die Kabel, bevor sich etwas ändert, und
quer über die nebeneinander laufenden Leitungen wird eine Kabeldefinitionslinie gezeichnet. Ein
Querschnitt, den keine Verbindung nennt, bleibt leer. Ein weiterer Lauf, auch mit anderen
Einstellungen, ersetzt die zuvor erzeugten Kabel; ein Kabel, das noch eine Verbindung führt, behält
Kennzeichen, Artikel und Länge. Von Hand angelegte Kabel werden nie geändert: *Als manuelle Kabel
behalten* macht erzeugte zu solchen, *Erzeugte Kabel löschen* entfernt sie. Kabel auf
freigegebenen Seiten bleiben, wie sie sind, und Verbindungen, die auf einer freigegebenen Seite
enden, bleiben ohne Kabel; der Dialog nennt ihre Anzahl.

**Kabel nummerieren…** in *Verbindungen › Nummerierung* gibt den Kabeln neue Kennzeichen in der
Reihenfolge der Zeichnung, gezählt je Struktur und Kennbuchstaben, zuerst mit einer Liste der alten
und neuen Kennzeichen. *Vorhandene Kabelkennzeichen behalten* nummeriert nur die Kabel mit einem
Fragezeichen im Kennzeichen (`-W?`). Jedes Kabel behält seine Buchstaben, solange
*Kennbuchstaben jedes Kabels behalten* an ist. Die Kabel freigegebener Seiten behalten ihre Kennzeichen und
werden genannt.

**Kabelartikel wählen…** in *Verbindungen › Kabel* gibt den erzeugten Kabeln (oder allen) einen
Artikel: den ersten der Vorauswahlliste mit genug Adern für die Verbindungen und die Reserveadern.
Ein Schutzleiter braucht eine grün-gelbe Ader, und kein anderer Leiter kommt auf eine solche. Ein
Artikel ist nie dünner als das geplante Kabel und nie für eine niedrigere Spannung, als seine
Potenziale angeben; von mehreren Spannungen wird die niedrigste genommen, die reicht. Was wegen
fehlender Daten nicht verglichen werden kann, steht unter *Nicht nachgewiesen*. Die Liste, die
Reserveadern und die Spannung jedes Eintrags gehören zum Projekt; ohne Liste kommt jeder Kabelartikel
in Frage. *Artikel nur von Hand wählen* im Kabel-Navigator nimmt ein Kabel von der Auswahl aus.
*Kabel erzeugen…* kann die Kabel im selben Schritt nummerieren und ihre Artikel wählen.
Kabel freigegebener Seiten behalten ihren Artikel und werden genannt.

**Adern neu zuordnen** im Kontextmenü eines Kabels im Kabel-Navigator legt seine Verbindungen auf
passende Adern: einen Schutzleiter auf eine Schutzleiterader, einen Schirm auf einen Schirm und eine
Verbindung, deren Leitung oder Potenzial einen Querschnitt oder deren Leitung eine Farbe angibt, nur
auf eine Ader, die das auch angibt. Eine Ader ohne Querschnitt ist keine Antwort auf eine Verbindung,
die einen verlangt. Passende Verbindungen bleiben; *Alle Adern neu zuordnen* nimmt sie neu in der
Reihenfolge der Zeichnung. Wozu keine Ader passt, bleibt, wo es ist, und wird genannt. Reserveadern
bleiben frei.

*Aderpaar* in den Eigenschaften eines Verbindungsdefinitionspunkts (`pair` seiner Befehle) nennt das Paar, zu dem seine Verbindung gehört: Adern neu
zuordnen legt sie nur auf eine Ader dieses Paars, und `cable_cores` meldet eine Ader eines anderen Paars. `2`, `2.1` und `2.2` sind ein Paar: Der Teil
hinter dem Punkt zählt seine Adern. Bleibt das Feld leer, passt jede Ader.

**Leiter durch einen Stromwandler**: Mit *Der Leiter läuft durch* in den Eigenschaften eines Stromwandlers (`function.conductor_passes`) läuft der Leiter
seiner Primärseite in einem Stück durch ihn, wie bei einem Aufsteck- oder Schienenstromwandler. Die Verbindung geht dann vom Betriebsmittel davor zum
Betriebsmittel dahinter, mit einer Nummer, einer Länge und zwei Leitungsenden; P1 und P2 zeigen nur, wo sie durchläuft. Potenziale, Strom und Schutz
gehen durch wie bisher. `list_connections` und Auswertungsformate nennen die Wandler, durch die eine Verbindung läuft (`feedthroughs`), für alle, die nach der
Liste verdrahten; wo sich mehrere Verbindungen die Leitungen eines Netzes teilen, wird keiner genannt. Ohne die Einstellung enden die Leitungen an P1 und P2.

**Spleiße und Leitungsverbinder** (Symbole *Spleiß*, *Spleiß, vier Anschlüsse* und *Leitungsverbinder* bei den
Klemmen) sind Betriebsmittel mit Kennzeichen und Artikeln. Jede Leitung endet an ihnen und ist eine eigene Verbindung, während das Potenzial durchgeht,
anders als bei einem T-Stück, das nur sagt, wie ein Netz verdrahtet ist. *Durchgehende Verbindungen* in den Eigenschaften eines Spleißes
(`function.continuous_points`, z. B. `1:2`, oder `1:2 3:4` bei vier Anschlüssen) nennt die Anschlüsse, zwischen denen ein Leiter ungeschnitten durchläuft,
wie bei einer Abzweigklemme auf einer Leitung: Das ist eine Verbindung mit einer Nummer und einer Länge, die Listen nennen den Spleiß als einen, durch den
sie läuft (`feedthroughs`), und der Abzweig endet weiterhin am Spleiß.
Die Prüfung *Durchgehende Verbindungen von Spleißen* (`continuous_connections`) meldet ein Paar, an dem kein Leiter durchläuft, etwa eines mit
einem Anschluss, den der Spleiß nicht hat.

Eine von Hand gezeichnete Linie ohne Artikel nummeriert die Adern ihres neuen Kabels. Mit einem *Standardkabel* unter
*Verbindungen › Leitungskreuzungen…* (`standard_cable --part GEN.CBL-5G2.5`) erhalten die gekreuzten Verbindungen die
passenden Adern dieses Kabels mit seinem Querschnitt und den verseilten Paaren; das neue Kabel hat nur diese Adern und übernimmt weder den Artikel
noch seinen Typ. Eine Verbindung, zu der keine Ader passt, erhält keine, und die Prüfung der Definitionslinie nennt sie.
Über Leitungen eines Kabels gezeichnet, gehört die Linie zu diesem Kabel und gibt dessen freie Adern den anderen
Verbindungen.

*Länge bekannt* im Kontextmenü eines Kabels im Kabelnavigator (`set_cable --cable -W1 --length 12 --fixed_length true`) behält
die eingetragene Länge, z. B. die eines fertig gekauften Kabels: *Schnittlängen übernehmen* der *Feldverdrahtung*
(`field_plan --apply true`) und *Kabellängen schreiben* der Gebäudeinstallation lassen sie stehen. Die Prüfung *Feldverdrahtung* meldet eine
bekannte Länge, die kürzer ist als der geplante Weg mit seinen Abgängen und Reserven, und ein so markiertes Kabel ohne Länge.

## Verbindungs- und Kabeldefinitionen

Adertexte von Kabeln halten automatisch Abstand zur Definitionslinie und zu ihrer Leitung.
Das Layout prüft geschätzte Textflächen, andere Kabelbeschriftungen, Leitungen, nahe
Symbolgrafik, Pin-/Eigenschafts-/Kennzeichentexte und freie Texte. Es probiert eine
begrenzte Menge naher Positionen in fester Reihenfolge; es garantiert nicht, dass jede
dichte Zeichnung einen freien Platz hat. Verbleibende Konflikte haben im Editor einen
roten Umriss.
Vorhandene manuelle Versätze behalten ihre ursprüngliche Bedeutung und werden nie
stillschweigend zurückgesetzt.

Diese Änderung der Darstellung gilt auch für automatische Beschriftungen in bestehenden
Projekten, einschließlich freigegebener Seiten und PDF-/SVG-Exporte. Das Freigeben einer
Seite schützt ihre Daten vor Änderungen; es friert die Darstellung nicht ein. Manuelle
Versätze behalten ihre Positionen.
Für einen unveränderten Stand einer früheren Freigabe das bei der Freigabe exportierte
PDF aufbewahren.
Der Editor berechnet ein Seitenlayout je Bild und verwendet die tatsächlich gezeichneten
Textflächen sowohl für die Auswahl als auch für das Ziehen. Mehrseitige Exporte
verwenden ihren Projektindex wieder.

Beim Überfahren eines Adertextes oder des Kabelkennzeichens neben einer Leitung wird
dessen Ziehfläche sichtbar. Direkt ziehen, um nur den Text zu verschieben, ohne zuerst
die Leitung auszuwählen; das geht auch bei einer vorherigen Mehrfachauswahl.
Leitungsenden bleiben eigene Geometriegriffe.
Freigegebene Seiten und schreibgeschützt geöffnete Projekte lassen sich so nicht ändern.

Eine Kabeldefinition auswählen und **Adertexte ausrichten…** in ihrem Kontextmenü, im
Menüband Verbindungen oder in ihren Eigenschaften wählen. Oberhalb/links oder
unterhalb/rechts und einen Mindestabstand wählen. Die Seite zeigt eine Vorschau; bis
**Übernehmen** ändert sich nichts.
Die gekreuzten Adertexte dieses Kabels auf dieser Seite werden gemeinsam ausgerichtet,
mit einem gemeinsamen Abstand, der bei Bedarf vergrößert wird, um Hindernissen
auszuweichen. Das Übernehmen ersetzt ihre manuellen Positionen bewusst in einem
Rückgängig-Schritt. Positionen der Kabelkennzeichen, Leitungsgeometrie,
Kabel-/Aderzuordnungen und andere Seiten bleiben unverändert. Wird keine freie
Platzierung gefunden, die Optionen ändern oder die Texte einzeln platzieren.
Gespeicherte Positionen überstehen Speichern/erneutes Öffnen und verwenden denselben
Darstellungsweg für den SVG-/PDF-Export.

Ein Kabel, das auf mehreren Seiten gezeichnet ist, nennt unter der Beschriftung jeder seiner
Definitionslinien, wo seine Linien auf den anderen Seiten stehen, etwa `/2.4`. Die Verweise haben
das Format der Querverweise des Projekts (mit *Nur den ersten Querverweis je Darstellungsart anzeigen*: der erste davon) und führen mit
Strg + Klick und als Links der PDF-Datei zur anderen Linie. Ein Kabel auf nur einer Seite zeigt keine.

Um ein Kabel umzubenennen, auf seine Definitionslinie oder Beschriftung rechtsklicken und
**Kabel umbenennen…** wählen. Dieselbe Aktion steht im Kabelnavigator und in den
Eigenschaften, die mit F2 oder einem Doppelklick geöffnet werden. Der Dialog markiert das
vollständige Kennzeichen: das neue Kennzeichen eingeben und die Eingabetaste drücken oder
mit Esc abbrechen. Verweise auf allen Seiten folgen der Umbenennung, die sich in einem
Schritt rückgängig machen lässt. Doppelte Kennzeichen und Änderungen an freigegebenen
Seiten werden abgelehnt. Gemeinsame Projekte holen die Projektsperre und die Sperren der
betroffenen Seiten, bevor die Änderung angewendet wird. Das Abbrechen gibt nur die vom
Dialog neu angeforderten Sperren frei, nachdem ihre Anforderung abgeschlossen ist;
Sperren, die andere lokale Änderungen schützen, bleiben.
Die Aktion steht auch in *Verbindungen › Kabel*. Die Automatisierung kann `rename_cable`
mit `cable` (aktuelles vollständiges Kennzeichen) und `tag` (neues vollständiges
Kennzeichen) verwenden.
Ältere Projektserver werden unterstützt: Fehlt der Endpunkt für den Sitzungs-Snapshot,
kombiniert der Editor den älteren Snapshot mit dem Sperrstatus der Sitzung bei derselben
Revision. Bei einer neueren Revision während des Ladens wird erneut versucht, statt
Stände zu mischen.

Das Zeichnen einer Kabeldefinition zeigt eine Vorschau der gekreuzten Leitungen und der
freien Adern. Ihre Eigenschaften zeigen die Zahl der zugeordneten/nicht zugeordneten und
die Zuordnungsreihenfolge, beginnend am ersten Punkt der Linie. Das Umkehren der Linie
kehrt die Reihenfolge für freie Adern um;
vorhandene Zuordnungen behalten ihre Ader. Adern, die bereits anderswo im Projekt
verwendet werden, stehen nicht zur Verfügung. Die Kabelbeschriftung (zum Beispiel
`4x1.5`) beschreibt das eingetragene Kabel,
nicht die Zahl der Kreuzungen.

Eine ausgewählte Kabeldefinitionslinie hat an jedem Ende einen Griff. Mit ihm wird die
Linie länger oder kürzer gezogen, zum Beispiel über eine für PE ergänzte Leitung: Die dann
gekreuzten Leitungen erhalten freie Adern des Kabels wie beim Zeichnen der Linie, im selben
Rückgängig-Schritt. Nicht mehr gekreuzte Leitungen behalten Kabel und Ader. Die Texte an
der Linie werden für sich gezogen, solange sie ausgewählt ist, und im Textmodus;
*Textposition zurücksetzen* bringt sie an das Ende der Linie zurück.

Eine Linie, die den Schirm ihres Kabels zeigt, hat einen dritten Griff in der Mitte des
Schirms: Mit ihm wird der Schirm allein verschoben, zum Beispiel entlang der Leitungen an
anderen Beschriftungen vorbei. *Schirmposition zurücksetzen* bringt ihn in die Mitte der
Linie zurück.

Um einen Schirm anzuschließen, zum Beispiel an die Klemme `-X1:PE`, wird an jedem Ende, an
dem er aufgelegt ist, das Symbol *Kabelschirm* (Kategorie Black Boxes) platziert, in seinen
Eigenschaften das Kabel und sein Schirm gewählt und sein Anschlusspunkt verdrahtet. Die
Verbindungsliste zeigt dann `-W1:SH` nach `-X1:PE`; der Schirm belegt keine Ader und ist kein
Betriebsmittel. Alle Symbole eines Schirms haben dasselbe Potential. Das Symbol bleibt bei
seinem Schirm, wenn das Kabel umbenannt wird; eine Kopie hat den Schirm des kopierten Kabels
oder keinen, wenn das Kabel nicht mitkopiert wird. Die Prüfung meldet ein Symbol ohne Kabel
oder mit einem Schirm, den es nicht mehr gibt, und einen Schirm, der an anderen Enden
gezeichnet ist, als für das Kabel eingestellt.

Die Eigenschaften der Linie stehen in der Reihenfolge Daten, Artikel und Darstellung: die
Daten ihres Kabels mit Funktionstext und Beschreibung, der Artikel des Kabels, gewählt wie
in *Verbindungen › Kabel*, mit Hersteller, Typnummer und Beschreibung, und die an der Linie
angezeigten Eigenschaften des Kabels und seines Artikels. Das sind Kennzeichen, Typ und
Adern mit Querschnitt, bis andere gewählt werden; eine ohne Wert belegt keine Zeile.

Gibt es zu wenige freie Adern oder hat eine gekreuzte Leitung bereits eine
widersprechende Zuordnung, wird **keine der anstehenden Leitungen zugeordnet**. Die Linie
bleibt mit einer Prüfwarnung und einem Korrekturhinweis in ihren Eigenschaften im
Plan. Die Aderliste bearbeiten oder ein anderes Kabel wählen, dann **Gekreuzte
Verbindungen zuordnen** wählen. Vorhandene
Zuordnungen müssen ausdrücklich in den Leitungseigenschaften geändert werden; ein anderes
Kabel wird nie stillschweigend überschrieben. Die physische Kabel-/Aderliste wird nie
automatisch vergrößert, um eine Abweichung verschwinden zu lassen.

Wird das Anlegen eines neuen Kabels durch eine widersprechende Zuordnung blockiert, bleibt
nur die Definitionslinie erhalten: Es wird kein unbenutztes Kabel angelegt. Nach dem
Beheben des Konflikts ein Kabel in ihren Eigenschaften wählen. Eine importierte
Aderbezeichnung ohne
Kabel ist ebenfalls ein Konflikt; sie ausdrücklich in den Leitungseigenschaften löschen
oder ändern.
Die deaktivierte Schaltfläche **Gekreuzte Verbindungen zuordnen** erklärt beim Überfahren
Engpässe und Konflikte. Interaktive Vorschauen verwenden den Zuordnungsindex der Sitzung
wieder; das Anwenden
prüft immer das aktuelle Projekt erneut.

Die Automatisierung verwendet `preview_cable_definition` mit `page`, zwei `points` und
einem optionalen `cable` für eine reine Lesevorschau. `apply_cable_definition` nimmt
`page` und die `id` der Definition und meldet `changed` sowie die resultierende
`assignment`.
`add_cable_definition` behält seine bisherigen Antwortfelder und ergänzt `assignment`,
einschließlich Zählwerten, freier Adern, Konflikten und geordneter
Leitungs-/Ader-Kandidaten.
`update_cable_definition` nimmt `page` und die `id` der Definition mit neuen `points`, der
Liste `shown` von Eigenschaftsschlüsseln oder beidem. `move_text` und `reset_text` mit dem
Feld `cable_definition` verschieben die Texte der Linie; `apply_cable_part` setzt den
Artikel des Kabels, `set_properties` seinen Funktionstext (`cable.function_text`).
Mit `shield`, `shield_dx` und `shield_dy` zeichnet `update_cable_definition` den Schirm und
setzt seinen Abstand von der Mitte der Linie in mm.
`set_shield_point` (`id` des Symbols, `cable`, optional `shield`) bindet ein Symbol *Kabelschirm*;
`place_symbol` mit `cable_shield` und dem Kabel als `tag` platziert es gebunden.

Ein Verbindungsdefinitionspunkt auf einer Leitung legt
Nummer, Farbe und Querschnitt der ganzen Verbindung und die Ader seiner Leitung fest; eine
Kabeldefinitionslinie, die über Leitungen gezeichnet wird, macht sie zu Adern eines Kabels
(neues Kabel mit nummerierten Adern oder ein gewähltes). Ein Punkt bleibt auf seinem Stück
der Leitung, wenn die Leitung verschoben, gestreckt, gebogen, neu geführt, durch ein eingefügtes
Symbol geteilt oder mit einer Leitung in einer Flucht verbunden wird. Die Nummer wird vom
Punkt gelesen und bleibt so bei diesen Änderungen erhalten; eine für die Verbindung
eingegebene Nummer erhält auch der Punkt, und automatische Nummern, die von Hand gesetzte
überschreiben, nehmen diese von den Punkten. Leitungen tragen keine Nummer: Das Nummerieren
einer Verbindung ohne Punkt setzt einen Punkt für ihre Nummer, der nur als Leitungsnummer
gezeichnet wird und mit seiner Leitung wandert, und die Leitungsnummern eines älteren
Projekts gehen beim Öffnen auf solche Punkte über. Geben zwei Punkte einer Verbindung
verschiedene Werte, wie nach dem Zusammenfassen zweier Leitungen, gilt der Punkt näher an
der Quelle der Verbindung; die Prüfung *Widersprüchliche Definitionspunkte*
(`conflicting_definition_points`) meldet die Verbindung einmal. Die Eigenschaften der
Leitung zeigen, woher die Nummer und die Werte der
Punkte kommen. Die *Beschreibung* eines Punkts ist eine Bemerkung zu seiner Verbindung, die Auswertungsformate zeigen können. Ein Punkt, den der Befehl `place_definition_point`
auf keine Linie setzt, plant eine Verbindung zwischen zwei Anschlüssen, bevor sie gezeichnet
ist; der Befehl `list_connections` führt sie mit den Werten des Punkts. Die dazwischen gezeichnete Verbindung übernimmt den
Punkt mit seinen Werten; die Prüfung meldet einen geplanten Punkt, den sie nicht übernehmen konnte, etwa auf einer freigegebenen Seite. Die Prüfung meldet
Linien unbekannter Kabel; die Prüfung *Definitionspunkte auf keiner Verbindung*
(`orphan_definition_point`) meldet Punkte neben
Leitungen.

Mit dem Werkzeug *Verbindungsdefinitionspunkt* über mehrere Leitungen ziehen setzt einen Punkt
auf jede davon. Die Punkte sind danach ausgewählt: Farbe, Querschnitt und Verbindungsklasse,
die in den Eigenschaften eingegeben werden, gelten für alle, und *Ausrichten* und *Verteilen* schieben die
Punkte auf ihren Leitungen. Die Befehle `place_definition_points` (eine Linie aus zwei
`points`) und `update_definition_points` (`ids` und die Werte) tun dasselbe.

Ein Definitionspunkt legt auch den **Leitertyp**, den **Artikel** (die Artikelnummer der Leitung) und die **Länge** in
Metern seiner Verbindung fest. Der Leitertyp geht wie die Farbe auf die Leitungen; Artikel und Länge werden vom
Punkt gelesen. Die Länge gilt für eine Verbindung: Auf Leitungen, die sich mehrere Verbindungen teilen, wird sie nicht
verwendet, und die Listen lassen die Länge leer. Die Befehle, die Definitionspunkte setzen oder ändern, und
`update_connections` nehmen `wire_type`, `part` und `length`; `list_connections` und die Auswertungsformate
`connection.wire_type`, `connection.part` und `connection.length` geben sie aus.

Die **Gruppierung** einer Verbindung ist ein freier Text an ihrem Definitionspunkt, z. B. `Safety`. Eine Gruppe der
Leitungsnummerierung kann alle Verbindungen mit einem Wert nehmen (siehe Leitungsnummerierung). Dieselben Befehle nehmen
sie als `group`, und `list_connections` gibt sie aus.

## Verbindungssymbole: T-Stücke, Ecken, Kreuzungen und Brücken

Drei Betriebsmittel auf einem Potenzial können als A–B und A–C oder als A–B und B–C
verdrahtet sein; die Netzliste allein kann das nicht unterscheiden. Ein **T-Stück**
(*Einfügen › Verbindungen ›
T-Stück*, platziert, wo drei Leitungen zusammentreffen) speichert diese Wahl mit dem
Projekt, im Sinne der Verbindungssymbole von EPLAN: Seine drei Anschlüsse sind der Stamm
(die Richtung des T-Stücks: links, rechts, oben oder unten) und die beiden Arme des
Balkens quer dazu. Vier Varianten je Richtung benennen den Anschluss der *Quelle* und die
Reihenfolge der beiden *Ziele*:

| Variante | Quelle | Erstes Ziel | Zweites Ziel |
| --- | --- | --- | --- |
| 1 | linker / oberer Arm | der andere Arm (geradeaus) | der Stamm |
| 2 | rechter / unterer Arm | der andere Arm (geradeaus) | der Stamm |
| 3 | Stamm | linker / oberer Arm | rechter / unterer Arm |
| 4 | Stamm | rechter / unterer Arm | linker / oberer Arm |

Die beiden physischen Drähte der Verbindung laufen vom Betriebsmittel an der Quelle zum
Betriebsmittel am ersten Ziel und zum Betriebsmittel am zweiten Ziel. Das Betriebsmittel
eines Anschlusses ist der erste Anschlusspunkt entlang seiner Leitung, auch über
Unterbrechungspunkte hinweg; wo die Leitung ein anderes T-Stück erreicht, gibt dieses
seine Ziele weiter (wenn die Leitung an seiner Quelle ankommt) oder seine Quelle. Die
Verbindungsliste, die Verbindungspläne, die
Schaltschrankverdrahtung, die Kabelbäume und jeder andere Nutzer der Verbindungen
verwenden dieses Ergebnis. Verbindungen ohne T-Stück behalten wie bisher die
Schaltplanreihenfolge, und ein
T-Stück, das nicht zu seinen Leitungen passt (nicht drei Leitungen, keine in seiner
Richtung, ein Anschlusspunkt an der Stelle), wird ignoriert und von der Prüfung
*Verbindungssymbole* gemeldet, ebenso zwei Symbole auf einem Punkt und eine Verbindung,
deren Symbole sie in einer
Schleife verdrahten (mehr Drähte, als ihre Betriebsmittel brauchen, z. B. die Quellen
zweier T-Stücke, die sich über eine
Leitung hinweg gegenüberstehen).

Das Symbol ist eine kurze Diagonale von der Quelle zum zweiten Ziel (das erste Ziel
liegt geradeaus): Die Leitung zum zweiten Ziel knickt in die Diagonale ab, statt am
Punkt des Abzweigs zu beginnen, in ihrer eigenen Farbe, sodass der Abzweig auf einen
Blick lesbar ist; *Darstellung › Punkt* zeichnet stattdessen den üblichen
Verbindungspunkt und behält die Verlegung. Das Fenster Eigenschaften zeigt die vier
Varianten als Vorschauen mit nummerierten Zielen, die Richtung und die Drähte der
Verbindung. Das Drehen oder Spiegeln der Zeichnung dreht das T-Stück mit seinen
Leitungen. Verbindungssymbole folgen ihren Leitungen:
Bewegt sich ein Betriebsmittel oder ein Abgang entlang der Schiene, gleitet das T-Stück
mit dem Abgang; bewegt sich die Schiene, dehnen sich ihre Abgänge und das T-Stück bleibt
auf ihr; bewegt sich der ganze Knoten,
bewegt sich das T-Stück mit.

Solange ein Werkzeug für Verbindungssymbole aktiv ist, enthält das Fenster Eigenschaften
(vom Werkzeug wieder eingeblendet,
wenn es geschlossen war) die Verlegungen des nächsten Symbols zur Auswahl, Tab schaltet sie durch und R (Drehen) dreht das Symbol. Ein gerade
platziertes Symbol ist nicht ausgewählt, diese Auswahl wirkt also nur auf die noch zu
platzierenden Symbole; ein
platziertes wird geändert, indem man es auswählt. Ein T-Stück oder eine Ecke dreht sich
zu den Leitungen, die schon an seinem Punkt sind (auf einer durchgehenden Leitung quer
zu ihr), und bei eingeschaltetem *Autoverbinden* zu den meisten Anschlusspunkten, die
ihm gegenüberliegen; die Vorschau zeigt die Leitungen, die es bekommt. Die gewählte
Verlegung bleibt, und wo mehrere Richtungen gleich gut passen, gilt die Richtung von R.

Eine **Ecke** (*Einfügen › Verbindungen › Ecke*) ist das zweite Verbindungssymbol: zwei
Leitungen, die sich im rechten Winkel treffen, mit vier Ausrichtungen (Tab oder R wählt
beim Platzieren die nächste).
Sie
ändert keine Verlegung; ihr Nutzen ist das automatische Verdrahten: Ist *Autoverbinden*
eingeschaltet, zeichnet das Platzieren einer
Ecke (oder eines T-Stücks) Leitungen von Anschlusspunkten, die ihren freien Armen
geradeaus zugewandt sind (auch von einem T-Stück auf einer durchlaufenden Leitung), und
ein Symbol, das so platziert
oder verschoben wird, dass ein Anschlusspunkt einem freien Arm zugewandt ist, wird mit ihm verdrahtet. So verdrahtet eine Ecke am Treffpunkt zweier Verbindungen beide
mit. Eine Ecke, die zu ihren Leitungen passt, wird als nichts weiter als der Knick
gezeichnet; eine ohne ihre beiden
Leitungen zeigt ihre Arme in der Fehlerfarbe und wird von der Prüfung gemeldet.

Eine **Kreuzung** (*Einfügen › Verbindungen › Kreuzung*) verbindet die beiden Leitungen,
die sich an ihrem Punkt kreuzen und ohne sie unverbunden bleiben. Sie besteht aus zwei
verbundenen T-Stücken: Jedes Ende
ihrer geraden Linie (senkrecht oder waagerecht) ist zuerst geradeaus mit dem anderen Ende
und als Zweites quer mit einem Arm verdrahtet; die beiden Varianten entscheiden, welches
Ende den linken / oberen
Arm nimmt. Im Beispiel von EPLAN führt eine senkrechte Kreuzung der Variante 2 eine
Verbindung von oben
zuerst nach unten und als Zweites nach links, und eine von unten zuerst nach oben und als
Zweites nach rechts. Eine **Brücke** (*Einfügen › Verbindungen › Brücke*) hat ebenfalls
vier Leitungen
und ist ein Stern von der Seite, von der die Verbindung kommt, zu den drei anderen: zuerst
die gegenüberliegende
Seite, dann die linke oder obere, dann die rechte oder untere. Beide lassen sich als
Punkt zeichnen, behalten dann ihre Verlegung und drehen sich mit der Zeichnung. Jedes
Symbol ist eine Liste von
Verknüpfungen zwischen seinen Armen; wo eine Leitung ein anderes Symbol erreicht, gibt
dieses Symbol die
Betriebsmittel der Arme weiter, die mit dem verknüpft sind, an dem die Leitung ankommt.

Ein Verbindungssymbol, das auf ein anderes platziert wird, **nimmt dessen Platz ein**: ein T-Stück auf einer Ecke behält die zwei Leitungen, dreht sich nach ihnen
und wird mit *Autoverbinden* mit dem Anschluss verbunden, der seinem neuen Arm gegenüberliegt. Ein Symbol ohne Arm für eine der Leitungen dort wird
abgelehnt, und ein Trennpunkt ersetzt nichts. Solange ein Symbolwerkzeug aktiv ist, zeichnet *Punkt* im Bereich Eigenschaften die nächsten Symbole als Punkt, für alle Werkzeuge, bis es
ausgeschaltet wird; *Einstellungen › 2D- und 3D-Umgebung* sagt, womit die Werkzeuge beginnen. Befehle: `replace` von `add_t_junction`, `add_corner`, `add_crossing` und `add_bridge`.

Eine **diagonale Verbindung** (*Einfügen › Verbindungen › Diagonale Verbindung*) läuft gerade zwischen den zwei angeklickten Punkten, auch schräg: zwei
davon tauschen die Plätze zweier Phasen. Diagonalen, die sich kreuzen, verbinden sich nicht, und auf das Ende einer Diagonale gehört kein
Verbindungssymbol. Befehl: `add_wire` mit den zwei Punkten.

Ein **Trennpunkt** (*Einfügen › Verbindungen › Trennpunkt*) hält zwei einander zugewandte Anschlüsse
getrennt: Automatische Verbindungen laufen nicht darüber. Auf eine Leitung gesetzt, entfernt er die Verbindung bis zum
nächsten Anschluss oder Abzweig auf beiden Seiten. Er wird als kleines Kreuz nur auf dem Bildschirm gezeichnet, nicht in
Ausdrucken und Exporten, und verbindet keine Leitungen; die Prüfung meldet einen, durch den eine Leitung läuft. Ohne den Trennpunkt
zeichnet *Autoverbinden* die Verbindung wieder. Trennpunkte aus EPLAN-Makros und Projektexporten werden ebenfalls gesetzt.

Befehle: `add_t_junction` (Richtung aus den Leitungen dort, wenn nicht angegeben),
`add_corner`
(Arme aus den Leitungen dort, z. B. `down left`), `add_crossing` (`line` vertical oder
horizontal, `variant` 1 oder 2), `add_bridge` (`direction`, aus der die Verbindung
kommt), alle
mit `autoconnect`, um die Leitungen zu zugewandten Anschlusspunkten zu zeichnen, `add_break_point`, `update_connection_symbol`,
`list_connection_symbols` (Art, Verlegung, Verknüpfungen und die Drähte von jedem).
`autoconnect`
nimmt auch die IDs von Verbindungssymbolen.

## Einen Ausschnitt trennen

*Start › Ausschnitt trennen* schneidet die Auswahl aus und behält ihre Verbindungen: Jede Leitung, die den Ausschnitt verlässt, endet an einem
Unterbrechungspunkt mit der nächsten freien Nummer, und der Ausschnitt nimmt einen Punkt derselben Nummer an einer kurzen Leitung mit. Auf einer
anderen Seite eingefügt ist er verbunden wie zuvor, und jeder Punkt verweist auf sein Gegenstück. Der Befehl `move_circuit_section` erledigt beides in
einem Schritt, mit einem `prefix` für die Nummern.

## Quelle und Ziel

Jede Verbindung läuft von einer Quelle zu einem Ziel: das *Von* und *Nach* der
Verbindungsliste, die Fertigungsleitungsliste mit den Abschlüssen beider Enden und
`list_connections`. Die erste Regel, die entscheidet, gewinnt:

1. **Vertauschen:** *Quelle und Ziel vertauschen* an einer Leitung (ihr Kontextmenü oder
   *Verbindungen › Quelle und Ziel*, `exchange_connection_ends --from -K1:13 --to -X1:3`)
   dreht diese eine Verbindung in einem Rückgängig-Schritt um. Die Abschlüsse und die
   übrigen Daten jedes Endes bleiben an ihrem Anschluss und wechseln so mit ihm die Spalte.
2. **Vorgabe:** ein Anschluss einer platzierten Funktion kann als *Quelle* oder *Ziel*
   festgelegt werden (*Quelle oder Ziel* in ihren Eigenschaften, `set_connection_point_end`);
   zwei Enden mit derselben Vorgabe überlassen die Entscheidung der nächsten Regel.
3. **Die Zeichnung:** gerichtete T-Verbindungen, gezeichnete Leitungsziele und die Kabel
   einer Seite mit einem Kabel je Verbindung nennen ihre Quelle.
4. **Projekteinstellung** (*Verbindungen › Leitungskreuzungen…*, *Quelle und Ziel von
   Verbindungen*, `wire_settings --source_by`): *Nach Platzierung* (der Standard, das zuerst
   platzierte Ende: Seite, dann von links nach rechts, von oben nach unten) oder *Nach
   BMK-Reihenfolge* (das Ende, dessen BMK mit seinen Strukturkennzeichen zuerst kommt, danach
   der Anschluss, sodass zwei Funktionen dieselbe Quelle ergeben, wo und wann immer sie
   gezeichnet werden). Enden ohne BMK behalten die Platzierung.

Ein Kabel hat eine eigene Quelle und ein eigenes Ziel, die Kabelübersicht, Kabelplan und
Kabelverbindungen an erster und zweiter Stelle nennen. *Quelle und Ziel von Kabeln* in *Verbindungen ›
Leitungskreuzungen…* (`cable_end_rules`) enthält die Regeln in ihrer Reihenfolge; die erste, die die
beiden Enden unterscheidet, entscheidet anhand der ersten Verbindung des Kabels. Ein neues Projekt hat diese:

1. das Ende an einer Klemme oder einem Stecker ist die Quelle, wenn das andere an keiner liegt;
2. das Ende, dessen Strukturkennzeichen in der Strukturkennzeichenverwaltung zuerst kommen, ist die Quelle;
3. ein Ende mit dem Kennbuchstaben X ist das Ziel eines Endes mit anderen Kennbuchstaben;
4. das Ende, dessen BMK zuerst kommt, ist die Quelle, Zahlen nach ihrem Wert (`-K8` vor `-K12`).

Regeln lassen sich verschieben, umkehren, hinzufügen und entfernen; entscheidet keine, zählt die
Quelle der ersten Verbindung. Ein Projekt aus der Zeit vor diesen Regeln hat keine, seine Auswertungen
bleiben also, wie sie waren; *Standardregeln* (`cable_end_rules --default true`) nimmt die eines neuen Projekts. Die Tabelle gehört zum Projekt und geht mit einem Einstellungsschema mit.
*Quelle und Ziel vertauschen* im Kontextmenü eines Kabels im Kabel-Navigator
(`set_cable --exchange_ends true`) dreht ein einzelnes Kabel um. Die Verbindungen selbst behalten ihre Quelle.

## Verbindungsnummern

Eine Nummer je Verbindung (alle ihre Leitungsstücke; die beiden Seiten einer
Klemme sind getrennte Verbindungen). Automatische Nummerierung: fortlaufend, Seite/Spalte
(`3.4.1`) oder nach Potenzialname (`L1`, `+24V`), mit Präfix und Startwert; manuell
gesetzte Nummern bleiben erhalten. Gezeigt im Schaltplan, in der Verbindungsliste und
der Leitungsliste des Schaltschranks; Prüfungen auf widersprüchliche und doppelte
Nummern. Ein Projekt mit Verbindungsnummern wird im Dateiformat 2026.12.20 geschrieben, das
Version 0.1.6 und ältere nicht öffnen.

Für vorkonfektionierte Leitungen kann das Projekt stattdessen jede Leitung nummerieren
(*Eine Nummer je Leitung* in der Leitungsnummerierung, `set_wire_numbering --per wire`):
Eine Verbindung wird in ihre Leitungen geteilt, wie sie zwischen den Anschlüssen der
Geräte gezeichnet sind, sodass eine Verbindung von A über B nach C zwei Nummern erhält,
eine für A–B und eine für B–C. Ecken und T-Stücke teilen eine Leitung nicht, ebenso
wenig Unterbrechungspunkte (die Leitung geht auf einer anderen Seite weiter). Die
Leitungsliste nimmt die Nummer der Leitung zwischen ihren beiden Anschlüssen, und eine
Nummer, die in die Eigenschaften einer Leitung eingetragen oder von einem
Verbindungsdefinitionspunkt gesetzt wird, gilt nur für diese Leitung.

Die Schaltfläche hinter dem Feld *Leitungsnummer* gibt die nächste freie Nummer: die letzten Ziffern der Nummer über alle
verwendeten Nummern weitergezählt, bei leerem Feld die erste freie der Nummerierung (Befehl `next_wire_number`). Der Bereich *Verbindungen* listet
die Verbindungen nach Nummer; *Ansicht wählen* in seinem Menü (`⋯`) gruppiert sie nach Quelle und Ziel, Potenzial, Klasse, Kabel oder Seite.
Ein Klick wählt eine Verbindung und zeigt sie, Strg fügt weitere hinzu und Umschalt einen Bereich; Nummer, Farbe, Querschnitt, Klasse und Beschreibung über
der Liste gehören zu den gewählten und werden für alle auf einmal geändert, auf ihren Definitionspunkten; eine Verbindung ohne Punkt
erhält einen. Ein geleertes Feld entfernt den Wert wieder, sodass Klasse, Potenzial und Projekt gelten. Befehl: `update_connections`.
Nachdem dort eine Leitungsnummer geändert wurde, bietet der Bereich an, die neue auch den anderen Verbindungen zu geben, die noch die alte haben
(Befehl `carry_over_wire_number`); Verbindungen auf freigegebenen Seiten und die, die der Filter der Leitungsnummerierung auslässt, behalten ihre.
**Unplatzierte Verbindungen** verbinden zwei Anschlüsse ohne Zeichnung: *Neue unplatzierte Verbindung* im Bereich oder
`add_unplaced_connection`. Der Bereich zeigt sie kursiv, und die Listen und Auswertungen enthalten sie. Die später zwischen den zwei Anschlüssen
gezeichnete Verbindung übernimmt ihre Werte, und die unplatzierte entfällt. *Platzierung löschen* im Menü einer gezeichneten Verbindung entfernt ihre Leitungen und
behält sie als unplatzierte mit ihren Werten (`unplace_connection`); eine Kabelader und eine Verbindung von mehr als zwei
Anschlüssen werden abgelehnt.
*Auf eine Leitung platzieren* im Menü einer Verbindung, oder unter den Werten der gewählten, bringt ihre Daten auf eine andere Leitung der
Zeichnung: auf die Leitung klicken, oder über mehrere ziehen, um die gewählten Verbindungen der Reihe nach zu platzieren. Ein
Verbindungsdefinitionspunkt dort gibt der Verbindung der Leitung, was an der platzierten gesetzt ist. Eine unplatzierte Verbindung ist damit
gezeichnet und nicht mehr unter den unplatzierten; eine gezeichnete behält Nummer und Länge für sich (`place_connection`).
Umgekehrt listet *Daten einer vorhandenen Verbindung* in den Eigenschaften einer Leitung oder eines Verbindungsdefinitionspunkts die Verbindungen, deren
Daten übernommen werden können: zuerst die zwischen denselben Anschlüssen, dann die mit einem gemeinsamen, dann die übrigen unplatzierten. Der
Definitionspunkt dort übernimmt sie.

## Nummerierung

**Nummerierung** (im Sinne der Offline-Nummerierung von EPLAN): *Betriebsmittel ›
Betriebsmittel nummerieren…* nummeriert Betriebsmittelkennzeichen je Struktur und
Kennbuchstabe in Schaltplanreihenfolge
(Seite, Spalte, von oben nach unten) nach einem Format neu: `letter & n` (`-K1`),
`letter & page & "." & n` (`-K3.1`), `letter & page & column` (`-K34`) oder im NFPA-Stil
`page & column & letter` (`-34K`), mit Startwert, Schrittweite, Buchstaben und
Geltungsbereich sowie einer
Vorschau der neuen Kennzeichen; alles, was auf ein Kennzeichen verweist, folgt (Artikel,
Leisten,
Stecker, SPS-Daten, Schaltschrankaufbau, Kabelbäume); Kennzeichen von Betriebsmitteln,
die nicht platziert sind
(Betriebsmittelliste, Schaltschrankaufbau), werden nicht an andere vergeben. Gezählt wird
Spalte für Spalte oder Zeile für Zeile (von links nach rechts, dann nach unten; `renumber_devices --rows`). *Start ›
Seiten neu nummerieren…* nummeriert Seiten
mit Startwert und Schrittweite, je Struktur neu beginnend und unter Beibehaltung der
Unterseiten (`3.a`; *Start › Neue Seite › Neue
Unterseite* fügt `3.1`, `3.2`, … nach der aktuellen Seite ein). Seitenabschnitte
enthalten Seiten
und Unterabschnitte wie Verzeichnisse (*Start › Neuer Abschnitt*, Seiten im Navigator
*Seiten* darauf ziehen); die Seitennamen tragen die Abschnittsnummern (`2.3.1`), folgen,
wenn ein
Abschnitt neu nummeriert oder verschoben wird, und das Neunummerieren zählt je Abschnitt. *Abschnittseigenschaften* legt fest, was in den Namen aller Abschnitte zwischen Abschnitt und Seitennummer steht: `.` (`C.1`, der Standard), nichts (`C1`) oder ein anderes Zeichen (`C-1`); eine Seite, die in einen anderen Abschnitt verschoben wird, behält ihre Nummer (`C3` wird `D3`; `set_section_separator`).
Die Leitungsnummerierung
erhält ein Schema *Format* mit Platzhaltern (`{page}`, `{column}`, `{row}`,
`{potential}`, `{kind}`, `{color}`, `{cross_section}`, Zähler `{n}`, gezählt je
Wert des Rests), Zählerstellen und Schrittweite sowie Potenzialarten, die keine Nummer
erhalten
(z. B. PE). Befehle: `renumber_devices`, `renumber_pages`, `set_wire_numbering`.

**Filter der Leitungsnummerierung** legen fest, welche Verbindungen eine Nummer erhalten: keine bestimmter
Potenzialarten, nur die bestimmter Gewerke (Elektrotechnik, Fluidtechnik, Verfahrenstechnik), nur die an einer
Funktion mit einer der gewählten Funktionsdefinitionen, nur die aus Einzelleitungen, Kabeladern oder Leitungen von
Kabelbäumen. Eine ausgelassene Verbindung verliert eine automatische Nummer; eine von Hand gesetzte bleibt. *Nummern
nicht auf den Seiten zeigen* behält die Nummern nur in den Listen; auf einer Leitung platzierte Beschriftungen zeigen
sie weiterhin. `set_wire_numbering` nimmt `skip_kinds`, `trades`, `functions`, `conductors` und `hidden`.

**Nummerierungsschemata für Leitungen und Betriebsmittel** halten diese Einstellungen unter einem Namen fest: *Schema
speichern* in der Leitungsnummerierung und in *Betriebsmittelkennzeichen…* speichert, wonach das Projekt jetzt
nummeriert, und die Liste daneben übernimmt ein Schema. Das Projekt nummeriert nach einer Kopie: Ein später geändertes
Schema ändert nichts, bis es wieder übernommen wird; vorhandene Nummern und Kennzeichen bleiben bis zum nächsten Lauf.
Ein Schema enthält die Leitungsnummerierung, die Kennzeichen neuer Betriebsmittel mit ihren Formaten je Kennbuchstabe
oder beides. Das Fenster *Schemata* bearbeitet, kopiert, exportiert und importiert Schemata; ein in ein anderes Projekt
importiertes Schema nummeriert genauso. Sie sind Bibliothekselemente: Eine Norm des Projekts kann sie mitbringen. Ein
Schema kann auch nur einen Filter enthalten: Neben *Leitungen nummerieren* gewählt (`renumber_wires --filter Control`),
begrenzt er diesen Lauf, und alle anderen Verbindungen behalten ihre Nummern. Befehle: `list_designation_schemes`, `set_designation_scheme`, `use_designation_scheme`, `export_designation_scheme`,
`import_designation_scheme`.

**Gruppen der Leitungsnummerierung** nummerieren manche Verbindungen auf ihre eigene Weise. Sie stehen in einer
Reihenfolge: Die erste Gruppe, die eine Verbindung nimmt, nummeriert sie, keine spätere tut es, und die Einstellungen der
Nummerierung nummerieren den Rest. Eine Gruppe nimmt alle Verbindungen, die an SPS-Anschlüssen, die an einem
Betriebsmittel oder die mit einem Wert der Gruppierung, jeweils begrenzt durch den Filter der Nummerierung und einen
eigenen Filter. Sie hat ihre eigene Bezeichnung, ihr eigenes Präfix und ihren eigenen Zähler und ihren eigenen Umfang:
eine Nummer für eine Verbindung, für jede Leitung oder für ein Potenzial. Ein **Unterzähler** zählt hinter der
Bezeichnung, damit sich Verbindungen mit derselben unterscheiden (`24V.1`, `24V.2`); er beginnt für jedes Potenzial oder
jede Seite neu oder zählt durch das Projekt. Die Gruppen gehören zu einem Schema: Das Fenster *Schemata* bearbeitet sie,
und die Leitungsnummerierung nennt die verwendeten.

Eine Gruppe nach Betriebsmittel behält die ID des Betriebsmittels und gilt daher auch nach einer Änderung des
Kennzeichens. In einem anderen Projekt kann dieselbe ID einem anderen Betriebsmittel gehören: Dort nummeriert die Gruppe
nichts, bis ihr Betriebsmittel neu gewählt ist, und das Fenster, die Leitungsnummerierung und die Befehle nennen sie
(`groups_without_device`). Nach dem Kennzeichen suchen die Gruppen nie. *Speichern unter* und neue Projekte aus einer
Vorlage nehmen sie mit. Auf der Kommandozeile nehmen `set_wire_numbering` und `set_designation_scheme` `groups`, mit dem
Betriebsmittel nach seinem Kennzeichen:

```json
[{ "name": "Cards", "by": "plc", "prefix": "D" },
 { "name": "Supply", "by": "device", "device": "-T1", "extent": "wire", "scheme": "Potential", "sub": { "scope": "potential" } }]
```

Die Betriebsmittelnummerierung nimmt alle Betriebsmittel, die auf der aktuellen Seite, die auf der Seite
ausgewählten oder die einer Struktur mit allem darunter (`=A1` nimmt auch die Betriebsmittel von
`=A1.P2`). *Nur Kennzeichen mit Fragezeichen* nummeriert die Betriebsmittel, die später nummeriert werden
sollen (`-K1?`), und lässt alle anderen. *Ein Zähler für verschiedene Kennbuchstaben* zählt die
Betriebsmittel einer Struktur gemeinsam: `-K1`, `-K1?`, `-KT1` und `-KA1` werden zu `-K1`, `-K2`, `-KT3`
und `-KA4`; ohne ihn zählt jeder Buchstabe für sich. Ein Kennzeichen in der Liste lässt sich berichtigen,
bevor die Betriebsmittel nummeriert werden; die übrigen Betriebsmittel werden wie ohne es gezählt, und
*Berichtigte Kennzeichen verwerfen* nimmt wieder die Nummern. Ein Kennzeichen, das dann auch ein anderes
Betriebsmittel hat oder das keines sein kann, ist rot mit dem Grund, und nichts wird nummeriert, bis
keines mehr übrig ist. `renumber_devices` nimmt `devices`, `structure`, `only_open`, `group` und `tags`;
mit `dry_run` listet es die neuen Kennzeichen und die Konflikte auf.

**Kennzeichen neuer Betriebsmittel**: *Betriebsmittel › Betriebsmittelkennzeichen…*
legt fest, wie ein Betriebsmittel beim Platzieren sein Kennzeichen erhält.
Standardmäßig erhält es seine Kennbuchstaben und die nächste Nummer seiner Struktur
(`-K1`, `-K2`). Mit *Neue Betriebsmittel nach Format kennzeichnen* folgt das
Kennzeichen einem Format, das den Platz des Betriebsmittels nennen kann:
`letter & pad_digits(page, 2) & "." & column & row` ergibt `-Q09.2B` für einen Schutzschalter auf Seite 9
in Spalte 2, Zeile B (`pad_digits(page, 2)` schreibt mindestens zwei Stellen; `column` ist die Spalte, die die Leiste
zeigt, über das Projekt oder die Struktur weitergezählt, wenn der Plotrahmen seine
Spalten so nummeriert). Ein Format ist ein Ausdruck der Formatsprache, der die Namen `letter`, `page`,
`column`, `row` und den Zähler `n` (allein oder als `pad(n, 3)`) mit `&` verbindet; Formate älterer
Versionen (`{letter}{n}`) werden beim Lesen umgewandelt. Ein Format lässt
sich je Kennbuchstabe festlegen, ein zweites Betriebsmittel am selben Ort erhält `.2`,
und mit `n` zählt der Zähler je Ort. Kontakte und andere Funktionen eines
Betriebsmittels behalten sein Kennzeichen; das Verschieben eines Betriebsmittels ändert
es nie, *Betriebsmittel nummerieren…* beginnt mit demselben Format und bringt die
Kennzeichen wieder in Einklang mit ihren Plätzen. Einmal vergebene Nummern werden nicht
wieder vergeben, außer *Lücken gelöschter Betriebsmittel füllen* ist gewählt; jedes
automatisch vergebene Kennzeichen wird im Verlauf markiert. Befehle: `device_tags`,
`next_device_tag`.

*Beim Platzieren eines Symbols* wählt zwischen einer Nummer, einem später zu nummerierenden Kennzeichen
(`-K1?`, es wird keine Nummer verbraucht) und keinem Kennzeichen. Ohne Kennzeichen bleiben ein
Betriebsmittel und seine Kontakte unbenannt; Klemmen, Spleiße, Stecker, SPS-Karten, Gerätekästen und platzierte
Artikel erhalten immer eines, ebenso ein Symbol, dessen Kennzeichen eingegeben wurde. *Betriebsmittel
nummerieren…* mit *Auch Betriebsmittel ohne Kennzeichen* nummeriert die Hauptfunktionen ohne Kennzeichen
auf den Schaltplanseiten; Kontakte ohne Kennzeichen behalten keines, da ihr Betriebsmittel nicht bekannt
ist. Bis dahin nennt die Prüfung `open_tags` diese Betriebsmittel. Befehle: `device_tags` mit `insertion`,
`renumber_devices` mit `untagged`.
