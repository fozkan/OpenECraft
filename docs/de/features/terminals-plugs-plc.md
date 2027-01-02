# Klemmenleisten, Stecker, SPS und Beschriftung

Klemmenleisten mit Etagenklemmen und Zubehör, Stecker, SPS-Karten mit dem Austausch zu SPS-Programmierwerkzeugen und die Beschriftungen für die Werkstatt.

Eine neue Klemme kommt mit der nächsten Nummer in die Klemmenleiste der zuletzt platzierten oder ausgewählten Klemme; ohne eine solche beginnt sie mit Nummer 1 eine neue Klemmenleiste mit dem nächsten freien Kennzeichen (`-X2`, wenn es `-X1` gibt), benannt nach dem Format der Betriebsmittelkennzeichen des Projekts.

Mit einer **Suchrichtung** (Links, Rechts, Oben oder Unten) kommt eine neue Klemme stattdessen in die Klemmenleiste der nächsten Klemme in dieser Richtung von ihrem Platz aus, und ein Kontakt oder eine andere Funktion ohne eigenes Kennzeichen übernimmt das Kennzeichen des nächsten Betriebsmittels mit ihrem Kennbuchstaben; liegt dort keines, beginnt sie eine neue Klemmenleiste oder ein neues Betriebsmittel, und solange sie am Mauszeiger hängt, zeigt sie das Kennzeichen, das sie übernimmt, oder `-X?`. Das Projekt legt sie mit der Einstellung *Suchrichtung der Übernahme von Klemmenleiste und Kennzeichen* fest (`set_setting search_direction Left`, auch auf der Ebene der Firma, des Arbeitsplatzes oder des Benutzers), eine Seite überschreibt sie mit der gleichnamigen Eigenschaft (`set_properties` mit `page.search_direction`; leer: wie das Projekt). Ohne Suchrichtung kommen Klemmen und Kontakte wie bisher zur zuletzt platzierten Klemmenleiste oder zum zuletzt platzierten Betriebsmittel. Ein übernommenes Kennzeichen wird beim Verschieben neu bestimmt: In der Reihe einer anderen Klemmenleiste abgelegt, kommt eine Klemme in diese, mit der nächsten freien Nummer, wenn ihre dort vergeben ist. Ein eingegebenes Kennzeichen ist ein eigenes und bleibt; *Kennzeichen übernehmen* in den Eigenschaften (`adopt_device_tag`) kehrt zum übernommenen zurück. Klemmen von Etagenblöcken behalten ihre Klemmenleiste, SPS-Anschlüsse ihre Karte. In einer Gerätebox übernimmt eine Funktion nur von den Funktionen in derselben Box, sonst das Kennzeichen der Box. Die Eigenschaft *Suchrichtung der Kennzeichenübernahme* (`function.tag_search_direction`) lässt eine einzelne Funktion quer zur Richtung ihrer Seite suchen (*Quer*: oben statt links, unten statt rechts) oder ihr Kennzeichen nur von Geräteboxen nehmen (*Nur Geräteboxen*). Umschalt am Ende einer Verschiebung (*Tastenkürzel…*; `keep_tags` von `move_items`) lässt die Kennzeichen, wie sie sind. Die Prüfung *Übernommene Kennzeichen* (`tag_adoption`) nennt Funktionen ohne Nachbarn und solche, deren Nachbar jetzt ein anderes Kennzeichen hat.

## Klemmenleisteneditor

Klemmenreihenfolge (nach oben / nach unten, sortieren; `move_terminal` setzt eine Klemme vor eine andere, und eine neue Klemme kommt nach ihrer Bezeichnung zwischen ihre Nachbarn), Neunummerierung 1 … n,
**Brücken** (gebrückte Klemmen teilen ihr Potenzial), Reserveklemmen (im Klemmenplan
und in der Stückliste);
jede Klemme hat ihren Artikel: PE-Klemmen nehmen den Artikel der Leiste mit den
technischen Daten `Terminal type: PE`, alle anderen deren Durchgangsklemmen-Artikel
(Stückliste, Länge der Leiste im Schaltschrank, Anschlusspunkte je Klemme);
**automatisches Zubehör**
aus den technischen Daten der Klemmenartikel (`End bracket: …`, `End plate: …`,
`Jumper: …` mit Brückenartikeln `Poles: n`; ein Endhalter-Artikel in der Artikelliste
der Leiste, Produktgruppe `End bracket`, ersetzt den aus den technischen Daten, wo er in der Liste auch steht): ein Endhalter an beiden Enden, ein
Abschlussdeckel nach der letzten Klemme jedes Artikels, Steckbrücken der kürzesten
passenden Länge (gekürzt, wenn länger, Zinken ausgebrochen bei Klemmen dazwischen) – in
der Stückliste, im Klemmenplan, im Schaltschrankaufbau (2D / 3D) und in der Prüfung;
das Fenster Klemmenleisten zeigt die Leiste auf der Schiene mit ihren Brücken und hat
einen Schalter für das automatische Zubehör.
**Etagenklemmen**: Eine Klemme auf Etage 2 oder höher sitzt auf dem Block der
Klemme davor (ein Artikel je Block, technische Daten `Levels: 2`); der Klemmenplan
listet jede Etage, der Aufbau auf der Schiene und die Stückliste zählen Blöcke,
und die Prüfung meldet mehr Etagen, als der Artikel hat. Im Aufbau wird eine Klemme auf einer oberen Etage an die Anschlusspunkte ihres Blocks verdrahtet, auch mit einer eigenen Bezeichnung. Die Etage lässt sich auch am Klemmensymbol selbst setzen (`set_terminal` mit `id`, der
Symbol-Id aus `get_strip`; eine Klemmennummer wie `3@2` in der Tabelle der Klemmen, den
Eigenschaften, dem Fenster Klemmenleisten, `set_properties` oder der Beschriftung von
`place_symbol` / `update_symbol`; das Feld *Klemmenetage* der Eigenschaften; oder das
Feld `level` des Symbols in der Projektdatei), sodass Klemmen mit derselben Bezeichnung
auf mehreren Etagen, wie auf Zeichnungen, in denen jede Etage eines Blocks `3` heißt,
eigene Klemmen bleiben: jede ist im Netz eine eigene Klemme unter ihrem Schlüssel (`3@2`
für Etage 2), die Leiste führt sie auf dem Block ihrer Bezeichnung (eine Bezeichnung, ein
Block; ein Block, der nur auf seinen oberen Etagen gezeichnet ist, führt nur diese), und
die Verweise (Verbindungsliste, Klemmenanschlussplan, Klemmenplan, KiCad-Netzliste,
Suche, Tabelle der Klemmen) nennen die oberen `-X1:3@2`. Nur `@1` bis `@9` direkt nach einer Bezeichnung ist eine Etage, wobei `@1` eine eigene
Etage des Symbols auf 1 zurücksetzt; eine Beschriftung wie `1@0` bleibt, wie sie ist,
und eine Nummer allein ist wie immer die Beschriftung. Die Tabelle der Klemmen,
`set_properties` und die Eigenschaften zeigen den Schlüssel, und was dort geschrieben
wird, ist der Schlüssel: eine Nummer allein setzt eine Klemme mit eigener Etage auf
Etage 1 zurück. Die Bezeichnung einer Klemme (ihre Beschriftung, *Bezeichnung*, die
Beschriftung von `update_symbol`, die Klemmenspalte des Fensters Klemmenleisten) behält
eine eigene Etage, geprüft wie ein Schlüssel. Im Fenster Klemmenleisten und in
den Eigenschaften wird eine Klemmennummer mit `@` mit Enter oder beim Verlassen des
Felds übernommen (Escape verwirft sie), und das Etagenfeld übergibt seine Etage beim
Loslassen oder beim Verlassen des Felds. Eine Bezeichnung hat ihre Etagen
entweder von der Leiste oder von ihren Symbolen; eine Änderung, die beide mischen würde,
oder eine Änderung der Etage, die zwei Symbolen einen Schlüssel gäbe, wird mit Grund
abgelehnt, und nur Klemmen auf Schaltplanseiten haben Etagen. Die Prüfung meldet eine
Bezeichnung mit Etagen von beiden Stellen, einen Block mit zwei Klemmen auf einer Etage
und eine Etage in der Projektdatei, die nicht 1 bis 9 ist (sie gilt wie 0 als keine
Etage; eine, die keine ganze Zahl bis 255 ist, fällt beim Speichern weg).
Eine Brücke ist eine Kette von Verbindungen zwischen Klemmen: sie überbrückt genau die
Klemmen, die sie verbindet, auch auf einer Etage über mehrere Blöcke, und bleibt an ihnen,
wenn sie eine andere Bezeichnung, Etage oder Stelle bekommen; das Löschen einer Klemme in
der Mitte einer Brücke verbindet ihre Nachbarn. Im Fenster Klemmenleisten und im Feld *Klemmenetage* bekommt eine Klemme, deren
Bezeichnung auch eine andere Klemme des Schaltplans hat, die neue Etage an ihrem eigenen
Symbol, sodass als `3`, `3`, `3` platzierte Klemmen eine nach der anderen die Etagen
eines Blocks werden (eine weitere Platzierung einer Klemme ist dieselbe Klemme); eine
Bezeichnung mit Etagen an ihren Symbolen bekommt sie am Symbol der Zeile, jede andere wie
bisher durch die Leiste. Eine Bezeichnung, die ihre Etage von der Leiste hat, behält sie
dort: Etage 1 nimmt sie zuerst zurück. Umnummerieren
und Kopieren eines Blocks halten seine Etagen unter einer Nummer, und die Revisionsliste
nennt eine geänderte Etage. Eine im Aufbauplan als Ganzes platzierte Leiste nimmt die
Länge ihrer Blöcke an nach einer Änderung der Etage (`set_terminal`, `set_properties`, `place_symbol`,
`update_symbol`, das Fenster Klemmenleisten, die Eigenschaften, die Tabelle der
Klemmen) und nach `set_strip` mit
`order` oder `spares`, `renumber_strip`, einer neuen Bezeichnung, der Anzahl Reserveklemmen und dem Verschieben, Sortieren und Umnummerieren im Fenster
Klemmenleisten (Zubehör lässt sie, wie sie ist). Im Aufbauplan landen die oberen Etagen auf den Anschlusspunkten ihres
Blocks (Artikel haben keine Punkte je Etage), und ein Draht zwischen zwei Etagen einer
Bezeichnung wird wie einer zwischen zwei Klemmen der Leiste behandelt. **Brückenarten**: Steckbrücken
(technische Daten `Jumper`), Sattelbrücken (`Saddle jumper`) und Drahtbrücken (jede
Etage, kein Artikel); Steck- und Sattelbrücken müssen auf einer Etage bleiben. **Keine
Drähte, wo eine Brücke ist**: Klemmen an einer Brücke (außer einer Drahtbrücke), an einer
Sammelschiene oder auf der Tragschiene sind schon verbunden; eine Linie zwischen zweien
von ihnen steht daher in der Verbindungsliste als diese Brücke und wird nicht verdrahtet,
abgelängt oder beschriftet, und eine Kette von Betriebsmitteln bekommt keinen zweiten
Draht zu ihnen; eine Kabelader bleibt eine Ader. Ein Draht zwischen zwei Klemmen einer Leiste (eine Drahtbrücke oder eine Linie ohne Brücke) wird verdrahtet: Er steht mit seiner Länge in der Verdrahtungs-Checkliste, als Verbindung innerhalb der Leiste, die nicht durch die Kanäle gelegt wird. Befehle:
`list_strips`, `add_strip`, `add_spare_terminal`, `get_strip`, `set_terminal`, `set_terminal_part`, `set_jumper_kind`, `jumpers_from_drawing`, `set_strip`,
`move_terminal`, `set_terminals_open`, `swap_terminal_sides`, `move_terminals`, `sort_strip`, `join_terminals`, `split_terminals`, `optimize_terminals`, `set_main_terminals`, `set_area_part`, `list_area_parts`, `number_terminals`, `list_member_numberings`, `set_member_numbering`, `renumber_strip`, `renumber_jumpers`.

**Brücken aus der Zeichnung** (Leistenfenster, *Zwischen Klemmen gezeichnete Linien*): Eine Linie zwischen zwei Klemmen einer Leiste, die nebeneinander auf einer Etage stehen und denselben Artikel haben, wird mit *Linien zu Brücken machen* eine Sattelbrücke, eine Steckbrücke oder eine Sammelschiene (`jumpers_from_drawing`). Das Fenster nennt jede Linie, die ein Draht bleibt, und warum: andere Klemmen oder ein Abschlussdeckel dazwischen, verschiedene Etagen, verschiedene Artikel oder eine Klemme, die diese Art Brücke nicht aufnimmt. Die Linien bleiben in der Zeichnung und werden dann als diese Brücke geführt.

**Artikel einer Klemme**: Eine Klemme kann statt des Artikels der Leiste einen eigenen haben. Im Reiter *Artikel* einer Klemme sagt *Gilt für*, ob ein gewählter Artikel für diese Klemme, die ausgewählten Klemmen oder die ganze Leiste ist, und *Zurück zum Artikel der Leiste* nimmt der Klemme ihren eigenen Artikel; mehrere ausgewählte Klemmen zeigen dieselbe Karte. Die anderen Klemmen behalten ihren Artikel; nur Klemmen ganz ohne Artikel nehmen den ersten, den die Leiste erhält, was eine Meldung sagt. Ein Artikel, der keine Klemme ist, etwa ein Endhalter, ein Abschlussdeckel oder eine Brücke, wird abgelehnt. Befehl: `set_terminal_part`, mit `terminals`, `ids` oder `whole_strip` und `part` (ohne: wieder der Artikel der Leiste).

**Klemmenplan: Verdrahtung, Sammelschienen, Farben.** Neben allen Betriebsmitteln seines
Potentials nennt der Klemmenplan die direkt an jede Seite verdrahteten Betriebsmittel mit
Kabel und Ader (*Extern verdrahtet*, *Intern verdrahtet*), den Leiter (*Leiterart*: `L1`,
`L2`, `L3`, `N`, `PE`) und die Art seiner Brücke (*Brückenart*, als Code: `plug_in`, `saddle`, `wire`, `busbar`, `rail`). Diese Spalten liest die Grafik; die Tabellenform lässt sie weg, außer das Berichtsformular nennt sie; eine von einem
Leitungsschutzschalter verdrahtete Klemme bekommt den Außenleiter seines Pols, und jedes
N eines Fehlerstromschutzschalters behält seinen eigenen Potentialnamen (`N.FI1`). Die
genannten Betriebsmittel sind Links auf ihre Seite, im Blau der Querverweise. Standardmäßig
werden nur die direkt verdrahteten Betriebsmittel genannt: in den Seiteneigenschaften nennt
*Nur direkt verdrahtete Betriebsmittel* ausgeschaltet alle Betriebsmittel des Potentials,
*Brückennummern* ausgeschaltet blendet die Nummern der Brücken aus, und bei der grafischen
Form zeichnet *Leiter in den Farben
nach IEC 60445* L1 braun, L2 schwarz, L3 grau, N blau und PE grün-gelb; ohne ist alles
schwarz wie gedruckt und nichts geht verloren, weil der Leiter an jeder Klemme steht. Die
Brücken liegen auf den Klemmen, jede Art an ihrer Form erkennbar (Sammelschiene und
Tragschiene ein dicker Balken, Steckbrücke ein Balken, Sattelbrücke ein Doppelbalken,
Drahtbrücke gestrichelt), mit Legende. **Sammelschienen**: die Brückenart *Sammelschiene*
(`set_jumper_kind kind=busbar`) ist die Schiene, auf der die N- oder PE-Klemmen eines
Verteilers sitzen – eine Etage, PE-Klemmen erlaubt, kein Brückenartikel; eine
unterbrochene N-Schiene ist eine Sammelschiene je Abschnitt. Eine Sammelschiene berührt
jede Klemme, auf der sie liegt: eine, die über eine Klemme hinweggeht, die nicht zu ihr
gehört, meldet die Prüfung der Leisten; die Stückliste zählt ihre Länge in Metern
(technische Daten `Busbar` des Klemmenartikels: der Artikel der Schiene, die Breiten der
Klemmen ihre Länge). Brückennummern werden nicht
gespeichert: die Ketten sind von selbst in der Reihenfolge der Leiste 1 … n nummeriert,
daher ändert *Brücken neu nummerieren 1 … n* im Leistenfenster (`renumber_jumpers`) nichts. **PE über die Tragschiene**
(Leistenfenster, `set_strip pe_rail=true`): die PE-Klemmen der Leiste kontaktieren die
Tragschiene und sind untereinander und mit denen der anderen solchen Leisten desselben
Verteilers verbunden (der Schrank, in dem sie platziert sind, sonst ihre Kennzeichen ohne
den letzten Produktaspekt: `=HV+HWR-XPE`, `=HV+HWR-X1`: Verteiler `=HV+HWR`); der Plan nennt
sie *Tragschiene*. Die Prüfung *Leiter an Klemmstellen* gibt einen Hinweis, wenn mehr als
ein Leiter an einer Klemmstelle einer Klemme endet, deren Artikel nichts über seine
Klemmstellen sagt (gebraucht wird eine Klemme mit mehr Anschlusspunkten, eine Brücke
oder eine Zwillingsaderendhülse). Das Symbol *Klemme mit vier Anschlusspunkten* hat zwei
Klemmstellen auf jeder Seite: an jeder ein Leiter, der Klemmenplan nennt beide Leiter
einer Seite.

**Befunde einer Leiste**: Das Leistenfenster führt auf, was die Projektprüfung über die Klemmen der Leiste gefunden hat, darunter Brücken und Etagen, die nicht passen; ein Klick führt zur Klemme. Solange die Befunde von einem früheren Stand sind, sagt das Fenster es, und *Diese Leiste prüfen* bringt die dieser Leiste auf den neuesten Stand. In der Befehlszeile und über MCP: `check` mit `device` und dem Kennzeichen der Leiste.

**Offene und geschlossene Klemmen** (Leistenfenster, *Klemmen öffnen* / *Klemmen schließen* für die markierten Zeilen; `set_terminals_open`): Eine Trenn-,
Schalt- oder Sicherungsklemme kann offen sein. Ihre beiden Seiten sind dann getrennte Netze: beim Hervorheben eines Drahts,
in den Fenstern der Leisten, Stecker und SPS, den Tabellen, den Steckerbelegungen und den Berichten und
Auswertungsdefinitionen über dieselben Dinge. **Was etwas benennt, bleibt**: Drahtnummern, Farben und Querschnitte, das Potential, das auf dem Blatt an einem
Draht steht, und die Variablen eines SPS-Exports ändern sich nicht. Das Fenster der Potentiale, die Simulation, die Prüfung und die Austauschdateien sehen die Klemme geschlossen. Die Zeichnung kennzeichnet sie mit einem Kreuz, der Klemmenplan mit *(offen)* nach dem Funktionstext.
**Die Berechnungen rechnen mit geschlossener Klemme**, wie im Betrieb: Schutz, Kabeldimensionierung, Lasten, Kurzschluss, Selektivität und die Stromkreise
der Installation. Ihre Berichte nennen die geöffneten Klemmen in einer eigenen Zeile, und die Projektprüfung führt jede auf.

**Typ einer Klemme** (Eigenschaft *Klemmentyp*: Durchgang, Trennklemme, Sicherung, Schaltklemme, Diode, PE, N …): Das Leistenfenster hat ihn in
der Spalte *Typ*, der Klemmenplan in *Klemmentyp*, wenn das Berichtsformular sie nennt, Auswertungsdefinitionen über Klemmen als `type` und
`get_strip` als `type`. Ist keiner eingegeben, kommt er vom Symbol (PE-, N-, Trenn- und Sicherungsklemmen), sonst aus den technischen Daten
`Terminal type` des Artikels, sonst ist es eine Durchgangsklemme. Die Prüfung der Leiste nennt auch eine Klemme, deren Anschlüsse innen verbunden
sind, aber verschiedene Potentialarten haben (Attribut `potential_type` der Anschlüsse).

**SPS-Adresse hinter einer Klemme oder einem Pin**: Der Klemmenplan und der Steckerplan haben die Spalte *SPS-Adresse* mit den Adressen der SPS-Punkte, zu denen eine Klemme oder ein Pin führt, auch über weitere Klemmen, Brücken und Stecker. Die Tabellenform zeigt sie, wenn das Berichtsformular sie nennt; Auswertungsdefinitionen über Klemmen und Steckerstifte haben sie als `plc_address`. Versorgungspotentiale nennen keine Adresse.

**Verteilt gezeichnete Klemmen** (Kontextmenü einer Klemme, *In anderer Darstellungsart platzieren*, dann ein Klick auf eine Schaltplanseite; `place_function`): Das neue Symbol ist ein Teil derselben Klemme. Es wird dort verdrahtet, wo es steht, und ist mit dem Potential der Klemme verbunden; so steht ein Potential auf jeder Seite ohne Unterbrechungspunkte bereit. Leiste, Auswertungen und Stückliste haben eine Klemme mit den Betriebsmitteln an allen ihren Teilen; die Bezeichnung ist die der Klemme, und ein neuer Teil zeigt die nächsten freien Anschlüsse des Artikels (Funktionsvorlage, *Verbindungsbezeichnungen*); sie lassen sich in den Eigenschaften ändern. Die Prüfung der Leiste nennt einen doppelt gezeichneten Anschluss und einen, den der Artikel nicht hat. Die Querverweise führen von der Klemme zu ihren Teilen und zurück. Das Werkzeug bleibt für den nächsten Teil, solange der Artikel noch nicht gezeichnete Anschlüsse hat; `distribute_terminal` zeichnet sie alle in einer Reihe oder eine gegebene Zahl von Teilen. Eine offene Klemme trennt ihre Teile wie ihre eigenen Seiten, und jeder Teil ist offen gezeichnet. Wird die Klemme gelöscht, tritt ein Teil an ihre Stelle. `get_strip` nennt die Teile (`pieces`) jeder Klemme.

**Teile optimieren** (Klemmenleistenfenster, *Teile optimieren…*; `optimize_terminals`) sammelt die miteinander verbundenen Darstellungen einer Leiste zu vollständigen Klemmen: bis so viele Anschlüsse verbunden sind, wie der Artikel hat. Diese Anschlüsse bekommen die Bezeichnungen des Artikels. Es gilt für die markierten Zeilen, auch für einmal gezeichnete Klemmen, oder für alle in Teilen gezeichneten der Leiste. Normale, N-, PE- und Schirmklemmen können je einen Artikel bekommen; ohne ihn behalten sie ihren. Mit *Klemmenbezeichnungen beibehalten* werden nur Klemmen einer Bezeichnung zusammengefasst und keine wird geteilt; ohne es werden alle neu gesammelt und nummeriert: zehn verbundene Darstellungen und ein Artikel mit vier Anschlüssen ergeben die Klemmen 1, 2 und 3. Kein Potential wird getrennt: wo aus einer Klemme mehrere werden, bekommen sie eine Brücke. Ohne andere Einstellungen bleiben die Bezeichnungen, die der Anschlüsse und die Reihenfolge der Leiste; *Verbundene Klemmen nebeneinander stellen* ändert die Reihenfolge, bei PE-Klemmen nur auf Wunsch. Etagen einer Etagenklemme, offene Klemmen, im Schaltschrankaufbau einzeln platzierte und solche auf freigegebenen Seiten bleiben, wie sie sind, und werden mit dem Grund genannt. Klemmen, die mit verschiedenen Kanälen von Sicherheitsfunktionen verbunden sind, oder eine mit einem und eine mit keinem, werden nie zusammengefasst, ebenso wenig eine offene mit einer geschlossenen. Der Dialog listet auf, was sich ändern wird, bevor es geschieht, `dry_run` tut es für den Befehl. Die Netze vorher und nachher werden verglichen: ein Lauf, nach dem ein Potential getrennt oder zwei verbunden wären, wird abgelehnt und ändert nichts.

**Nummerieren nach Regel** (Leistenfenster und Steckerfenster, *Nach Regel nummerieren…*; `number_terminals`, `number_plug_pins`): Startwert, Schrittweite, Präfix und Suffix, die Reihenfolge (in der angezeigten Reihenfolge, Seite für Seite, Etage für Etage, nach externen Kabeln und ihren Adern) und was mit Bezeichnungen mit Buchstaben geschieht: Sie bleiben, behalten ihre Buchstaben mit einer neuen Nummer oder weichen der Nummer. Eine Nummer je Block macht aus den Etagen `7`, `8a`, `9b` die Bezeichnungen `1`, `1a`, `1b`. N- und PE-Klemmen können bleiben, mit oder ohne eine für sie ausgelassene Nummer. Es lassen sich nur markierte Zeilen oder nur Bezeichnungen mit einem `?` anstelle einer Nummer nummerieren; die Nummern aller anderen werden ausgelassen. Das Fenster zeigt jede Änderung, bevor sie gemacht wird. Brücken und Blöcke bleiben auf ihren Klemmen, alles behält seinen Platz, wenn nicht Sortieren gewählt ist, und die Pins eines gekoppelten Gegensteckers folgen, sodass sie weiter ineinander stecken.

**Bezeichnungen der Artikel** (*Bezeichnungen der Artikel*; `by_part` der Befehle) gibt den Klemmen die Bezeichnungen, die die Funktionsvorlagen ihres Artikels nennen (Artikel, *Funktionen*, Spalte *Klemme*): in einem Bereich die Vorlagen seines Artikels, sonst die des ersten Klemmenartikels der Leiste, der welche nennt, eine nach der anderen in der Reihenfolge der Leiste. Pins eines Steckers bekommen die Anschlussbezeichnungen der Pinfunktionen seiner Gehäuse. Eine Klemme ohne benannte Vorlage bleibt, wie sie ist; würden zwei Bereiche dieselbe Bezeichnung geben, wird die Nummerierung abgelehnt, und die Zeilen eines Bereichs lassen sich markieren. Der Import von EPLAN-Artikeln bringt die Bezeichnungen mit.

Eine Regel, die wieder gebraucht wird, bleibt als **Nummerierungsschema** erhalten, ein Bibliothekselement mit Namen: *Schema speichern* in der Karte, *Schema* übernimmt eines (`set_member_numbering`, `list_member_numberings`; `number_terminals` und `number_plug_pins` mit `scheme`, die anderen angegebenen Parameter ändern seine Regel). Es gilt für Leisten und Stecker, eine Norm des Projekts kann es mitbringen, und Speichern oder Entfernen nummeriert nichts neu.

**Verschieben und Sortieren** (Leistenfenster und Steckerfenster): Die Pfeile einer markierten Zeile verschieben alle markierten Zeilen um einen Platz, mit den Lücken dazwischen; *Markierte Zeilen an den Anfang* und *Markierte Zeilen ans Ende* setzen sie zusammen (`move_terminals`, `move_plug_pins`). *Sortieren* ordnet die Leiste oder den Stecker einmal nach Bezeichnung, Seite für Seite, nach den externen Kabeln und ihren Adern, nach Brücken, sodass die Klemmen einer Brücke nebeneinander stehen, oder nach Nummer (`sort_strip`, `sort_plug_pins`). Die Etagen eines Blocks bleiben zusammen, eine Verschiebung ist ein Schritt zum Rückgängigmachen, und nichts wird umnummeriert.
**Berichte einer Leiste** (Leistenfenster, *Berichte*; `set_strip left_out_of=…`): Eine Leiste kann aus dem Klemmenplan, dem Klemmenanschlussplan, der Klemmenleistenübersicht oder der Klemmenaufreihung herausgelassen werden, aus jedem für sich. Überall sonst bleibt sie eine Leiste: auf der Schiene, in der Stückliste, in der Netzliste und in den Prüfungen. Berichtsblöcke verlieren die Seiten einer herausgelassenen Leiste mit ihrer nächsten Erzeugung. Eigene Auswertungsdefinitionen über Klemmen, Klemmleisten und Leistenelemente zeigen jede Leiste; der Name `listed` (`terminal.listed`, `terminal_strip.listed`, `strip_element.listed`) sagt, ob der eingebaute Bericht sie zeigt, auch als Filter.

**Etagen verbinden und trennen** (Leistenfenster, *Ebenen* für die markierten Zeilen): Markierte Klemmen werden die Etagen eines Blocks oder von Blöcken mit zwei, drei oder vier Etagen; zehn Klemmen zu viert ergeben zwei vierstöckige und zwei einzelne Klemmen. Die erste Klemme liegt unten oder mit *Erste Klemme auf der obersten Etage* oben. Ein Block geht mit allen seinen Etagen ein, *In einzelne Klemmen trennen* stellt sie wieder nebeneinander; Bezeichnungen und Brücken bleiben. Etagen mit gemeinsamer Bezeichnung werden vor dem Trennen nummeriert. Befehle: `join_terminals`, `split_terminals`.

**Hauptklemmen und Bereiche** (Leistenfenster, *Zu Hauptklemmen machen* für die markierten Zeilen; `set_main_terminals`): Eine Hauptklemme beginnt einen Bereich der Leiste, der bis zur nächsten Hauptklemme reicht, ein Gerät auf der Schiene, das einen eigenen Artikel haben kann (*Leiste auf der Tragschiene*, die Liste der Bereiche; `set_area_part`). Der Artikel zählt einmal in der Stückliste, und die Klemmen des Bereichs füllen seine Funktionsvorlagen in der Reihenfolge der Leiste: eine je Klemmenfunktion oder eine je Etage eines Artikels mit einer einzigen. Eine Klemme nach der letzten Vorlage hat keinen Artikel, wird von der Prüfung genannt und nimmt nie eine des nächsten Bereichs; `get_strip` listet die Bereiche mit dem, was offen ist. *Artikel wählen…* in der Liste der Bereiche öffnet die Artikelauswahl mit den Klemmenartikeln, die passen: eine Funktionsvorlage je Klemme des Bereichs mit genügend Anschlüssen, und PE für eine PE-Klemme (`list_area_parts`). Mit *Anschlussbezeichnungen übernehmen* (`designations` von `set_area_part`) bekommen die Klemmen die der Funktionsvorlagen, die sie belegen; eine mit einer anderen Zahl von Anschlüssen behält ihre eigenen. Was vor der ersten Hauptklemme steht, und ein Bereich ohne Artikel, hat die Artikel der Leiste. Ein Block steht in einem Bereich, daher kann nur seine erste Klemme eine Hauptklemme sein. Ohne *Hauptklemmen verwenden* (`set_strip` mit `main_terminals`) ist die Leiste ein Gerät mit ihren eigenen Artikeln.

**Dieselbe Leitungsnummer auf beiden Seiten** (Leistenfenster, `set_strip same_number=true`):
die Klemmen der Leiste sind Durchgangsklemmen für die Leitungsnummern. Beim Nummerieren der
Verbindungen erhalten die Leitungen auf beiden Seiten einer Klemme eine Nummer, die der
ersten von ihnen; eine von Hand gesetzte Nummer einer Seite übernehmen die anderen. Mit
*Eine Nummer je Leitung (zwischen zwei Anschlüssen)* behält eine Seite, die zu einer
weiteren Leitung weitergeführt wird, ihre eigenen Nummern. Die Prüfung *Kabel und
Leitungsnummern* warnt, wenn die Seiten verschiedene Nummern tragen, etwa nachdem die
Option eingeschaltet und bevor die Verbindungen neu nummeriert wurden.

**Externe Seite unten** (Leistenfenster, `set_strip external_side=bottom`): die obere Seite einer
Klemme ist im Klemmenplan und in den Klemmenverbindungen die externe. Bei einer Leiste, die
zwischen den Geräten des Schaltschranks darüber und dem Feld darunter gezeichnet ist, ist es die
untere.

**Seiten von Klemmen tauschen** (Leistenfenster, *Seiten tauschen* für die markierten Zeilen;
`swap_terminal_sides`): die externe und die interne Seite dieser Klemmen liegen umgekehrt, als ihre
Leiste es sagt, z. B. bei einer Klemme, deren Feldkabel von der anderen Seite kommt. Der
Klemmenplan, der Klemmenanschlussplan und die Reihenfolge nach externen Kabeln folgen, und das
Fenster kennzeichnet eine solche Klemme. Ein zweites Mal macht es rückgängig; die Zeichnung bleibt.

**Anschlussbezeichnungen** einer Klemme (z. B. `a` / `b`, `a` … `d` an der Klemme mit
vier Anschlusspunkten) werden in *Eigenschaften › Anschlusspunkte* eingetragen und an den
Enden ihrer Zuleitungen gezeichnet, platziert wie die anderer Symbole; Berichte und
Listen nennen einen Anschlusspunkt mit Bezeichnung nach der Klemmennummer (`-X1:3:a`),
einen ohne wie bisher (`-X1:3`) (#796).

## Stecker

**Stecker** (*Betriebsmittel › Stecker…*, Symbolgruppe *Stecker*): Stift und Buchse
(gestecktes Paar, zwei Anschlusspunkte), Steckerstift und Steckerbuchse (je einer);
Kennzeichen = Stecker (`-X10`),
Bezeichnung = Pin. Stift und Buchse derselben Bezeichnung sind gesteckt: Das
Potenzial geht hindurch, die beiden Seiten sind getrennte Verbindungen
(Verbindungsnummern,
Kabel). Ein Stecker kann mit einem Gegenstecker anderer Kennzeichnung gekoppelt werden (`couple_plugs`, `uncouple_plugs`; `get_plug`
nennt den Gegenstecker): Ihre Pins derselben Bezeichnung sind ebenso gesteckt, und die Prüfung meldet einen Gegenstecker,
der kein Stecker ist, fehlt oder nicht zurück gekoppelt ist. Pins werden beim Platzieren je Stecker nummeriert; das Steckerfenster und der
Bericht *Steckerplan* listen die Pins in Steckerreihenfolge (`move_plug_pin`, `move_plug_pins`, `number_plug_pins`, `sort_plug_pins`; ein neuer Pin kommt nach seiner Bezeichnung an seinen Platz) mit der Buchsenseite, der
Stiftseite und
dem Potenzial; Artikel mit Funktionen `Plug pin` geben die Pinzahl vor (unbenutzte Pins
werden als Reserve aufgeführt). Die Prüfung meldet doppelt platzierte Pins und mehr Pins,
als die Steckerartikel
haben; der KBL-Export nennt den Gehäuseartikel von Steckverbindern mit allen
Kammern des Artikels.

**Gegenstecker mit anderem Kennzeichen.** Er wird im Steckerfenster unter *Gegenstecker* gewählt (*keins* löst ihn) oder
mit `couple_plugs`. Der Stecker eines Betriebsmittels hat dessen Kennzeichen vor seinem eigenen (`-A1-X1`) und wird
ebenso mit einem Steckverbinder wie `-X5` gekoppelt. Jeder Pin zeigt das Kennzeichen des Gegensteckers und den Ort des
Pins, mit dem er gesteckt ist (`-X5 /2.4`), im Editor und im PDF als Link. Einen Pin, den die Definition des
Gegensteckers hat und keine Seite zeigt, nennt nur das Kennzeichen; ein Pin ohne Partner zeigt nichts. In einer Reihe
von Pins nennt der erste den Gegenstecker, wie das Kennzeichen, und die übrigen zeigen nur den Ort (`/2.4`). Anzeige und Aussehen des Verweises folgen den
Einstellungen der übrigen Querverweise. Stift und Buchse eines Kennzeichens zeigen keinen.

**Definition eines Steckers.** Ein Stecker kann definiert werden, bevor ein Pin platziert ist: sein Kennzeichen unter
*Neuer Stecker* im Steckerfenster eingeben (`define_plug`) oder bei einem Stecker mit platzierten Pins *Definieren* drücken;
die Definition übernimmt sie dann. Die Definition sagt, ob es ein Stecker, eine Kupplung oder eine Einbaudose ist und ob
seine Pins Stifte, Buchsen oder beides sind, und enthält einen Funktionstext und die Pins (`add_plug_pins`,
`remove_plug_pins`, `rename_plug_pin`). Ein hinzugefügtes Gehäuse bringt die Pins seiner Funktionsdefinitionen mit; sein
`Gender` gibt ihre Seite vor. Die Pins ohne Symbol stehen als nicht platziert im Steckerfenster, im Navigator für
Leisten und Stecker und unter *Nicht platziert*: einen anklicken oder in die Seite ziehen. Ein Pin, der mit dem
Kennzeichen des Steckers platziert wird, nimmt den ersten passenden davon, sonst ist er ein weiterer Pin des Steckers.
Wird der letzte platzierte Pin gelöscht, bleibt der Stecker; das Löschen des Betriebsmittels entfernt ihn. Eine Kopie
eines Pins ist ein neuer Stecker mit der ganzen Definition; ein ausgeschnittener Pin füllt seinen Platz wieder.

Kontakte sind Artikel an einzelnen Pins (`set_plug_contacts` oder die Spalte *Kontakte* des Steckerfensters). Die
Stückliste zählt das Gehäuse einmal und jeden Kontakt einmal je Pin, ob die Pins platziert sind oder nicht. Stecker, die
mit Pins derselben Seite definiert sind, beide mit Stiften oder beide mit Buchsen, lassen sich nicht koppeln, und die
Prüfung meldet mehr definierte Pins, als das Gehäuse hat. Stecker ohne Definition arbeiten wie bisher.
*Löschen* im Steckerfenster (`delete_device`) löscht den Stecker mit seinen Symbolen und Artikeln.

**Eine Zeile je Seite.** Das Steckerfenster listet jede Seite eines Pins in einer eigenen Zeile auf, Stift und Buchse,
mit Gehäuse, Kontakten, Ziel, Potenzial, Kabelader und Funktionstext dieser Seite; die Pins eines gekoppelten Steckers
stehen neben denen des Steckers. *Kontakte* in einer Zeile setzt die Kontakte ihrer Seite (`set_plug_contacts` mit
`side`); die der anderen Seite bleiben. Ein für beide Seiten gesetzter Kontakt steht auf der Seite, die sein `Gender`
nennt, ohne Angabe auf der Stiftseite, und wird einmal gezählt. *Spalten* wählt die Spalten, *Eigenschaft hinzufügen*
eine Eigenschaft des Pins oder des Steckers als weitere. Die Wahl wird mit einer Ansicht des Projekts gespeichert
(`plug_sides`), als ein Schritt zum Rückgängigmachen: Eine eingebaute Ansicht wird zuerst ins Projekt kopiert.
Eine Eigenschaft des Pins ist bei einer Seite ohne Symbol leer.

## Steckerbelegungen und Flachbandkabel

**Pinbelegung** (Steckerfenster, Export *Steckerbelegungen (SVG)* `pinouts`, Befehl
`get_pinout`): die Steckseiten der Stiftseite (male) und der Buchsenseite (female, das
Spiegelbild) mit jedem Pin des Steckerartikels an seinem Platz, gefüllt mit der Farbe
der Leitung oder Kabelader am Pin (Reserven leer), der Kodiernase und einer Pintabelle
mit
Potenzial, Zielen und Kabeladern; das Überfahren eines Pins zeigt seine Details, ein
Klick zeigt
sein Symbol. Die Steckseite kommt aus den technischen Daten des Steckverbinderartikels:
`Pin layout: circle 4` (Pins auf einem Kreis, Pin 1 rechts von der Nase oben, gezählt
gegen den Uhrzeigersinn auf der Stiftseite wie in IEC 61076-2-101), `circle 7+1`
(Mittelpins
zuletzt), `circle 9+3` / `circle 11+5+1` (ein innerer Ring, dann die Mitte), `row 8`,
`zigzag 10` (zwei Reihen, ungerade Pins über geraden Pins: IDC), `grid 2x5` (zeilenweise
nummeriert), `cols 20x2` (spaltenweise nummeriert), `dsub 9`, jeweils wahlweise `+PE`; für
jede
andere Steckseite die Pinmitten in mm: `points -3.5,2 3.5,2 0,-2` (rechteckige
Steckseite) oder
`round 0,9 -8,-3 8,-3` (runde Steckseite mit Nase). `Pitch`, `Coding` und `Gender`
(`male`,
`female`, `hermaphroditic`) vervollständigen sie. Nummerierte Pins eines kleineren
Artikels sitzen an ihrer
Nummer (M8 3-polig: 1, 3, 4); Stecker ohne Layout werden in einer Reihe gezeigt.

Der Katalog enthält, jeweils als Stift und Buchse:

| Familie | Artikel |
| --- | --- |
| Sensor / Aktor | M5, M8 (3 – 8 Pins), M12 A, B (PROFIBUS), D, X (10-Gbit/s-Ethernet) und die Leistungskodierungen S, K, T, L, 7/8" (3 – 6 Pins) |
| Rund | M16 nach IEC 61076-2-106 (3 – 24 Pins), M23 Signal (12, 17, 19 Pins), M23- und M40-Leistungssteckverbinder für Servomotoren, Rundsteckverbinder GX12 / GX16 / GX20 |
| Ventile | DIN EN 175301-803 Bauformen A, B und C, 2 + PE und 3 + PE |
| Rechteckig | Einsätze für schwere Steckverbinder der Baureihen A, D, E und Q mit PE, D-Sub 9 – 37, DIN 41612 Bauform C (32, 64, 96), SPS-Frontstecker (20, 40) |
| Leiterplatte | IDC-Buchsen und Wannenstecker 10 – 64, einreihig 2,5 mm, zweireihig 3,0 und 4,2 mm, steckbare Klemmenblöcke 3,5 / 5,08 / 7,62 mm |
| Daten | RJ11, RJ12, RJ45, BNC |
| Mobile Maschinen | abgedichteter Typ DT (2 – 12 Pins) und 1,5-mm-System (1 – 6 Pins) |
| Leistung | CEE IEC 60309 16 / 32 / 63 A mit 3, 4 und 5 Polen, Gerätesteckvorrichtungen IEC 60320 C5 – C20, Schuko, BS 1363, NEMA 5-15, L14-30, L21-30, Installationssteckverbinder (3 – 5 Pole), PV-Steckverbinder, Batteriesteckverbinder (hermaphroditisch, 50 – 175 A), Sicherheits-Bananenstecker, Thermoelementsteckverbinder |

**Flachkabel** (`Cable form: Flat` im Kabelartikel: Flachbandkabel 10 – 64 Adern mit
Raster 1,27 mm, Flachkabel für Leitungswagensysteme): `connect_flat_cable` macht die
Leitungen an
einer Seite eines Steckers zu Adern des Kabels, Pin n nimmt Ader n. Flachbandkabel
(Flachkabel
mit einem `Pitch`) zeigen auf den Steckseiten graue Adern mit Ader 1 in Rot. Die Prüfung
*Steckerbelegungen und Flachbandkabel* meldet Pins, die der Steckerartikel nicht hat,
Adern eines Flachkabels
an einem IDC-Steckverbinder (`Termination: IDC`), die auf einem anderen Pin landen, und
Flachkabel
mit einer anderen Aderzahl, als der IDC-Steckverbinder Pins hat.

## Navigator für Leisten und Stecker

**Navigator für Leisten und Stecker** (Navigator-Registerkarte *Klemmleisten / Stecker*):
die Klemmenleisten mit
ihren Klemmen in Schienenreihenfolge (Etagen von Etagenklemmenblöcken) und Reserven, die
Stecker mit
ihren Pins und Zielen sowie die unbenutzten Pins der Steckerartikel; ein Klick zeigt
ein platziertes
Element, Reserven und unbenutzte Pins werden in die Seite gezogen. Die Schaltfläche neben
*Klemmenleisten* (oder **Neue Klemmleiste…** unter Betriebsmittel › Klemmen und in der
Leistenliste des Fensters Klemmenleisten) legt eine Leiste ohne Klemmen an;
**Reserveklemme hinzufügen** im Menü einer Leiste fügt an ihrem Ende eine hinzu, die
sich in die Seite ziehen lässt.

*Als Liste anzeigen* neben *Stecker* listet statt des Baums die Seiten der Pins aller Stecker auf: Das Feld darüber
filtert sie, ein Klick auf eine Überschrift sortiert, *Spalten* wählt die Spalten, und *Ansicht wählen* nimmt eine andere
Ansicht der Wurzel `plug_side` mit eigenem Filter, eigener Sortierung und eigenen Gruppen. Die Liste und das
Steckerfenster zeigen dieselben Spalten.

**Klemmen nach einem Muster** (**Klemmen erzeugen…** im Menü einer Leiste im Navigator und im Leistenfenster; `generate_terminals`): die Bezeichnungen der ersten Klemme, durch Kommas getrennt und mit der untersten Etage zuerst, und die Anzahl der Klemmen. Die erste Zahl jeder Bezeichnung zählt hoch: 1, 1a, 1b, 1PE für vier Klemmen ergibt 16 Bezeichnungen auf vier Klemmen mit vier Etagen. Ein Bereich am Ende sagt dasselbe in einer Zeile (`1,1a,1b,1PE,2-4PE`, oder `1-6` für sechs Klemmen). Mit *Jede Bezeichnung ist eine eigene Klemme* stehen sie nebeneinander. Eine Bezeichnung mit PE ist eine Schutzleiterklemme. Der Dialog führt auf, was entsteht, und eine Bezeichnung, die die Leiste schon hat, wird abgelehnt. Die Klemmen sind sofort auf ihrer Leiste, auf der Schiene, in der Stückliste und als Reserveklemmen im Klemmenplan, aber noch auf keiner Seite. Der Navigator führt jede als *nicht platziert* auf: In eine Seite gezogen oder mit `place_unplaced_function` platziert bleibt sie dieselbe Klemme auf ihrem Block, und **Klemme löschen** in ihrem Menü entfernt sie. Brücken und Etagen werden gesetzt, sobald eine Klemme platziert ist.

## SPS-Navigator

**SPS-Navigator** (Navigator-Registerkarte *SPS*): die Karten mit ihren Kanälen in
Adressreihenfolge, platzierte mit Funktionstext und angeschlossenen Betriebsmitteln (ein
Klick zeigt das
Symbol), freie Kanäle von Karten mit einer Gerätebeschreibung zum Ziehen in die Seite.

## SPS-Übersicht

Die importierte Karte einmal unter **Einfügezentrum → Betriebsmittel** auswählen, dann für jeden weiteren Kanal auf das Blatt klicken. Bei einer EL1008 teilen sich die Klicks eins bis acht ein Kartenkennzeichen. Klick neun beginnt Kanal 1 auf einer weiteren Karte. Esc beendet das Platzieren. **Darstellungsarten** aufklappen, wenn eine bestimmte Verdrahtungsvariante gebraucht wird: Die Varianten sind nach Darstellungsart gruppiert, die zur geöffneten Seite passenden zuerst, und heißen wie ihre Beschreibung im Makro; eine größere Vorschau erscheint, solange der Zeiger auf einer steht, und das Warnsymbol listet auf, was der Import nicht zuordnen konnte.

Ein loses EMA mit erkannten Kanaldefinitionen hat einen Eintrag unter **Symbole** und verwendet dieselbe Platzierungsfolge. Für einen Katalogartikel, die Stücklistenzuordnung und die Schaltschrankmaße dessen Artikel-XML importieren.

Analoge Beckhoff-Makros mit einem erkennbaren Signal und dessen Begleitklemmen ergeben einen SPS-Punkt. Bei der EL3174 verwendet der Spannungseingang `U1` Klemme 1 für das Signal und Klemme 9 für dessen Bezug. Beide Klemmen lassen sich getrennt verdrahten. Darstellungen im Strommodus sind Alternativen für dieselben vier Kanäle. Über das Einfügezentrum wird eine bestimmte Darstellung gewählt. Die SPS-Übersicht meldet die Signalklemme, und das Neuadressieren der Karte lässt analoge Kanalbeschriftungen unberührt. TwinCAT-Variablendeklarationen behalten den gelieferten Datentyp. Kanäle ohne deklarierten Datentyp bleiben auf dem Blatt und in der Übersicht verfügbar.

Für Beckhoff EL1008 und EL2008 das Artikel-XML mit dem passenden EMA daneben importieren. Einen Artikel im Schaltplan platzieren, um seinen nächsten verfügbaren Kanal zu verwenden, oder im Einfügezentrum einen bestimmten allpoligen Kanal wählen. Kanäle aus derselben Makrofamilie teilen sich ein Kartenkennzeichen. Sind alle acht platziert, beginnt das nächste Standard-Ablegen eine weitere Karte. Der SPS-Navigator listet nach der ersten Platzierung die verbleibenden Kanäle. Die SPS-Übersicht bearbeitet Adressen und Funktionstexte. Das Neuadressieren verwendet die importierte Kanalreihenfolge, auch wenn Punkte außer der Reihe platziert werden. Zum Beispiel verwendet Kanal 2 die physische Klemme 5 und Bit 1. Für eine weitere Karte im selben Adressraum ein anderes Startbyte einstellen. Der Koppler EK1100 behält seine Versorgungs- und Busanschlüsse.

Die symbolische Adresse eines SPS-Punkts wird hier oder in der Registerkarte *Daten* seiner Eigenschaften bearbeitet; ein Baugruppensymbol listet dort seine Kanäle. Die SPS-Zuordnungsliste zeigt die symbolischen Adressen in ihrer letzten Spalte, sobald ein Punkt eine hat.

Alle Ein- / Ausgänge je Karte mit angeschlossenen Betriebsmitteln, bearbeitbaren
Adressen und Funktionstexten, Startbyte / Baugruppenträger / Steckplatz der Karte,
Neuadressierung (der
digitalen Punkte; analoge behalten ihre Wortadressen), **Export / Import der
Symboltabelle** (CSV: Name, Datentyp, Adresse, Kommentar) für SPS-Programmierwerkzeuge,
die Variablentabelle von **Siemens TIA Portal** (Excel-Blatt *PLC Tags*), der
Tag-Import von **Rockwell Studio 5000** (Aliase der Modulkanäle), die Symboltabelle
von **Siemens STEP 7 classic** (SDF), eine globale Variablenliste für **Beckhoff TwinCAT 3**
(TcGVL, `AT %I*` / `AT %Q*`), Variablen für **Schneider Control Expert** (XSY, `EBOOL`
mit topologischen Adressen), Variablen für **Phoenix Contact PLCnext Engineer**
(PLCopen XML, `%IX` / `%QX`), Operandenkommentare für **Mitsubishi GX Works** (CSV, `X` /
`Y`
oktal) und globale Variablen nach IEC 61131-3 (CODESYS); Adressen,
die auf mehreren Karten verwendet werden, werden gemeldet. Jeder Export schreibt die
Variablennamen in den Zeichen und der Länge, die sein Werkzeug annimmt (`ä` als `ae`, ein
Leerzeichen als `_`; höchstens 24 Zeichen für STEP 7, 32 für Control Expert, 40 für
Studio 5000, 128 für TIA Portal), hält sie eindeutig und listet nach dem Export jeden
symbolischen Namen, den er geändert hat. Die Liste für TwinCAT 3 wurde mit TwinCAT 3.1.4024
erprobt: *Hinzufügen › Vorhandenes Element* übernimmt sie unverändert, und da sie
`qualified_only` ist, nennt das Programm ihre Variablen mit dem Namen der Liste,
`GVL_IO.Start`. Die Simulation kann mit TwinCAT selbst laufen ([Eine externe
SPS](simulation.md#eine-externe-sps)).

## Beschriftung

**Beschriftung** (*Verbindungen › Beschriftung…*: Text der Leitungsmarkierer, Material je
Art mit Stückzahlen
und Export; *Datei › Export › Beschriftung exportieren (CSV)…*, Bericht *Beschriftung*): Betriebsmittelschilder (Bezeichnungsschilder
für Türgeräte; der Ort des Gehäuses wird aus dem Kennzeichen weggelassen),
Klemmenmarkierer
in Schienenreihenfolge mit dem Leistenschild, Leitungsmarkierer (Verbindungsnummer an
beiden Enden oder
Zielbeschriftung: jedes Ende zeigt das andere Ende), Kabelmarkierer; gruppiert nach
Beschriftungsmaterial in der Reihenfolge des Anbringens, als CSV für
Beschriftungssoftware (UTF-8,
`;`, Kopfzeile `Material;Category;Text;Count;Enclosure;Group`); das Material steht in der
Stückliste. Texte und Materialien sind Projekteinstellungen (`marking`).
**Beschriftungsschemata** wählen die Markierer, die Spalten und ihre Reihenfolge, das
Trennzeichen,
die Kopfzeile und eine Zeile je gedrucktem Schild, für den CSV- / Text- und
Excel-Export; mitgelieferte
Importtabellen für Phoenix Contact CLIP PROJECT, Weidmüller M-Print PRO, Brady,
Murrplastik und Partex (Ausgangspunkte – kopieren und an die Programmversion anpassen),
eigene Schemata werden im Projekt gespeichert; eines aus einer Norm des Projekts hat Vorrang und wird zum Ändern kopiert (Befehle `marking_schemes`,
`set_marking_scheme`, `move_marking_column`, Exporter `marking` / `marking_xlsx` mit
`scheme`). Ein Schema kann auch den Artikel des Beschrifteten zeigen – den Hauptartikel des Betriebsmittels, den Artikel
der Klemme oder des Kabels: `PartNumber`, `TypeNumber`, `OrderNumber`, `Manufacturer`, `Description`.
