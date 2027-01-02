# Kabelbäume

Kabelbäume mit 3D-Topologie, Schutz- und Befestigungselementen, KBL-Export, der
Kabelbaum-Schnittstelle für Maschinen und Nagelbrettzeichnungen (*Verbindungen ›
Kabelbäume…*). Das Beispielprojekt `conveyor` hat einen Türkabelbaum.

## Kabelbäume und ihre Leitungen

Einzelne Punkt-zu-Punkt-Verbindungen (`-S1:13 – -K1:A1`) werden Kabelbäumen zugeordnet
(`-WH1`), unabhängig von den anderen Verbindungen desselben Potenzialabschnitts;
Zuordnungen folgen umbenannten Betriebsmitteln, fehlende Verbindungen werden von der
Prüfung gemeldet. Die Auswertung *Kabelbaumdaten* listet ihre Leitungen mit Länge (im
Schaltschrankaufbau verlegt oder die im Kabelbaum eingetragene Länge) und Endenbehandlung auf, das
Kabelbaumfenster zeigt die Steckverbinder mit ihrer Pinbelegung und den
Bündeldurchmesser.

Der *Kabelbaum-Navigator* (*Verbindungen › Kabelbaum-Navigator*) listet die Kabelbäume mit ihren Steckern,
Leitungen, Schutzelementen, Befestigungen und Artikeln auf. Ein Klick auf eine Zeile wählt sie auf ihrer Seite und im
Schaltschrankaufbau aus; die auf der Seite ausgewählte Leitung oder der ausgewählte Stecker ist in der Liste markiert.
*Kabelbaum bearbeiten* im Kontextmenü eines Kabelbaums öffnet sein Fenster. Die Zeilen sind die der Ansicht
`harness_items`, die ins Projekt kopiert und geändert werden kann.

## 3D-Kabelbaumgeometrie

Knoten und Segmente mit Mittellinien, abgeleitet aus den 3D-Verlegungen des
Schaltschrankaufbaus (Steckverbinder außerhalb davon um einen gemeinsamen Knoten
angeordnet) oder im Kabelbaum gespeichert und bearbeitet (Positionen, Biegeradien,
Nagelbrettlängen, Stützpunkte); jede Leitung wird durch die Segmente geführt, jedes
Segment hat seinen Bündeldurchmesser; Band, Schläuche, Wellrohre, Geflechtschläuche und
Schrumpfschlauch auf (Teilen von) Segmenten, Clips, Kabelbinder, Tüllen und Halter an
Positionen; die Prüfung meldet unterbrochene Topologien und zu kleine Biegeradien;
Export des Bündels in 3D (glTF, JT, SolidCraft).

Die 3D-Ansicht des Schaltschrankaufbaus zeigt die Bündel der Kabelbäume mit gespeicherter
Topologie: ihre Segmente so dick wie ihr Bündel, mit den Schutz- und
Befestigungselementen darauf. Ein Klick auf ein Segment zeigt seine Länge, seinen
Durchmesser, was darauf sitzt und seine Leitungen; eine gewählte Leitung markiert die
Segmente, durch die sie läuft. *Anzeigen › Kabelbäume ausblenden* lässt die Bündel weg.

Das gewählte Segment zeigt Griffe: ein Knoten oder ein Punkt seiner Kurve wird gezogen,
auch auf die Montagepunkte einer Platte oder eines Objekts; ein Knoten auf einem Gerät
geht mit dem Gerät. Das Kontextmenü teilt das Segment am Zeiger, verbindet zwei an einem
Knoten, zeichnet ein neues von einem Knoten aus, fügt eine Befestigung oder einen Schutz
hinzu, schließt oder löscht das Segment und führt eine Leitung hindurch oder hält sie
fern (eine Verlegungsregel).

In einem Kabelbaum, der in einem Schrank liegt, läuft ein Kabel als Ganzes im Bündel: es
zählt mit seinem Außendurchmesser, seine Adern haben eine Länge, und die Exporte nennen
seinen Schirm.

## Material

Das Material eines Kabelbaums sind die Kontakte, Dichtungen und Blindstopfen seiner Enden, sein Schutz nach der
abgedeckten Länge (in Metern, wenn der Artikel nach Metern verkauft wird), seine Befestigungen und seine weiteren
Artikel. Die Stückliste führt den Artikel eines Kabelbaums oder das Material eines Kabelbaums ohne Artikel; die Auswahl
*Kabelbäume in der Stückliste* im Kabelbaumfenster (Einstellung `project.harness_material`) macht daraus immer das
Material oder beides. Eine Aderendhülse einer Leitung des Kabelbaums zählt zum Kabelbaum und nicht noch einmal zur
Schaltschrankverdrahtung. Das Kabelbaumfenster und der Befehl `harness_material` listen das Material auf.

## KBL

VDA 4964, Schema KBL 2.4 SR-1, in den Tests gegen das Schema geprüft: ein Container je
Kabelbaum mit allgemeinen Leitungen und Kabeln (Adern), Steckverbindergehäusen mit
Slots und Kammern, Kontakten, Dichtungen und Blindstopfen, Leitungsschutz,
Befestigungen, Zubehör, Beipackteilen, Baugruppen und Komponenten, den Verbindungen
zwischen Kontaktpunkten, Schaltplanverbindungen (Potenzialen), Verdrahtungsgruppen,
Projektoptionen als Modulen, Revisionen, Freigaben, Einheiten, Standardtoleranzen und
der 3D-Topologie (Exporter `kbl`, `kbl_zip`).

## Kabelbaum-Schnittstelle

Für Maschinen und Werkzeuge ([harness-interface.md](../../harness-interface.md)): die
vollständigen Kabelbaumdaten als JSON (`harness_json`, Befehl `harness_data`) und die
Leitungsfertigungsliste für Schneide-, Abisolier- und Crimpautomaten
(`harness_processing`, CSV in Fertigungsreihenfolge mit Zuschnittlängen,
Abisolierlängen, Kontakten und Dichtungen), auch in den Formaten von Komax
(`wire_komax`, CSV), Schleuniger (`wire_schleuniger`, XML) und Rittal Wire Terminal
(`wire_rittal`, CSV); das Plugin *Kabelbäume* bearbeitet
Topologie, Schutzelemente, Befestigungen, Endenbehandlung und weitere Teile von der
Kommandozeile und über MCP.

Auch die Einzeladern eines Schaltschranks kommen in diese vier Listen: `source` wählt
`harness`, `panel` (die im Schaltschrankaufbau verlegten Leitungen, die zu keinem Kabelbaum
gehören und keine Kabelader sind) oder `all`, `enclosure` einen Schrank. Ohne sie enthalten
die Listen die Kabelbäume, in einem Projekt ohne Kabelbäume die Schrankleitungen. Eine
Leitung, die in einen anderen Schrank weiterläuft, steht in der Liste des Schranks, in dem
sie beginnt, und wird so nur einmal zugeschnitten. Die Längen sind die der Verlegung im
Schrank, Abisolierlängen und Aderendhülsen die der Leitungsenden; bei einer Zwillingshülse
steht der Artikel einmal, bei der ersten ihrer beiden Leitungen, die in der Liste ist.
Verbindungen, die der Schaltschrankaufbau nicht verlegen konnte, haben keine Länge und
fehlen: zuerst die offenen Leitungen prüfen.

**Nur Neues:** Das Projekt kann festhalten, welche Leitungen der Automat bekam. *Neue
Leitungen speichern…* unter *Layoutbereich › Bearbeitung* speichert die Leitungen, die seit
der letzten Liste neu oder geändert sind, und hält sie fest (Parameter `scope=new` der vier
Listen, danach `mark_wires_exported`). Eine Leitung gilt als geändert, wenn Nummer, Farbe,
Querschnitt, Zuschnittlänge, Abisolierlängen, Kontakte oder Dichtungen abweichen, nicht wenn
ein Gerät umbenannt wird. `wire_removals` listet die exportierten Leitungen, die nicht mehr
gebraucht werden: `deleted` (gelöscht), `changed` (der zuvor gefertigte Stand) und
`not_routed` (noch verbunden, aber jetzt ohne Weg oder ohne Länge). Auch eine Einzelleitung,
die zur Kabelader wurde, und eine Ader, die zur Einzelleitung wurde, gelten als geändert; die
Liste nennt das Kabel und die Ader von damals. Eine Leitung ohne Länge wartet, bis sie eine
hat, und eine Kopie des Projekts beginnt ohne diese Aufzeichnung. *Ausgebaut*
(`forget_exported_wires`) entfernt die gelöschten und geänderten, `wire_export_status` zählt
alle. Die Produktions-Leitungsliste (`wire_list`) enthält immer jede Leitung.

**Nur die ausgewählten Leitungen:** *Ausgewählte Leitungen speichern…* an derselben Stelle
speichert die Liste der Leitungen, die auf der angezeigten Seite ausgewählt sind; der
Parameter `wires` benennt sie in den vier Listen. Als exportiert vermerkt werden sie nicht.
Die allgemeine Liste nennt außerdem das Bündel jeder Leitung, die Richtung, in der sie ihre
Enden verlässt, und die Kabelkanäle und Verlegewege, durch die sie läuft, und nimmt ein
anderes Trennzeichen und einen anderen Zeichensatz (`separator`, `encoding`).

**Texte auf den Leitungen:** Ein Automat, der auf die Leitungen druckt, bekommt je einen Text für Anfang, Ende und Mitte
jeder Leitung (`text_from`, `text_to`, `text_middle` der Listen für Komax, Schleuniger und Rittal). `{wire}`, `{from}`,
`{to}`, `{harness}`, `{color}` und `{section}` stehen für die Werte der Leitung: `{wire} {to}` druckt ihre Nummer und ihr
Ziel. Die Liste hat dann die Spalten `TextFrom`, `TextTo` und `TextMiddle`; ein Exportprofil behält die Texte je Automat.
Eine Einzelleitung eines Schaltschranks hat kein `{harness}`. *Neue Leitungen speichern…* und *Ausgewählte
Leitungen speichern…* schreiben die Liste ohne Texte: stattdessen mit `scope=new` oder `wires` und den Texten
exportieren, nach `scope=new` dann `mark_wires_exported`.

## Nagelbrettzeichnungen

Maßstäbliche Nagelbretter: das Bündel als Äste von einem gemeinsamen Knoten zu den
Steckverbindern, jeder so lang, wie es die Leitungslängen erfordern, und so dick wie
sein Bündel, mit Nägeln, Astlängen und der Pintabelle jedes Steckverbinders, auf A3 im
kleinsten Normmaßstab, der passt (Kabelbaumfenster › *Nagelbrett (SVG)…*, Exporter
`nailboard`, Befehl `harness_nailboard`).

Ein Kabelbaum mit gespeicherter Topologie wird mit dieser Topologie gezeichnet: jedes
Segment in seiner eingestellten Länge und so dick wie die Leitungen darin, die Abzweige
dort, wo sie das Bündel verlassen, ein Nagel an jedem Knoten, Schutzelemente und
Befestigungen an ihrer Stelle und darunter mit ihren Teilen aufgelistet. Die Abzweige
halten Abstand, die Richtungen sind also die des Bretts und nicht die im Schrank. Ein
Segment, das eine Schleife schließt, ist eine gestrichelte Linie, eines, das für den
Maßstab zu kurz ist, hat ein Bruchzeichen. Ein großes Bündel bekommt ein größeres Blatt,
bis A0.
