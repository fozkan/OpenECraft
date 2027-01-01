# Verdrahtungs- und Montageassistenten

Der Schaltschrankaufbau als Checkliste für die Werkstatt, am Desktop oder auf dem Tablet.

![Der Verdrahtungsassistent mit der Checkliste, dem aktuellen Draht mit seinen Daten und dem in 3D hervorgehobenen Draht](../../images/wiring-assistant.png)

## Verdrahtungsassistent

**Verdrahtungsassistent** (im Sinne von EPLAN Smart Wiring): Der Arbeitsbereich
*Verdrahtung* macht aus den verlegten Drähten des Schaltschrankaufbaus eine
touchfreundliche Checkliste für die Werkstatt – sortiert nach Betriebsmittel, Position,
Querschnitt oder Drahtnummer – mit dem aktuellen Draht in 3D hervorgehoben, seiner
Farbe, seinem Querschnitt, seiner Länge, der Abisolierlänge und der Aderendhülse oder
dem Kabelschuh jedes Endes (zwei Drähte, die sich eine Zwillingsaderendhülse teilen,
nacheinander, *zusammen mit der Leitung nach … crimpen*) sowie dem Fortschritt in Drähten und Metern. Drähte werden als verdrahtet oder als
Problem (mit einer Notiz) markiert; die Markierungen werden im Projekt gespeichert, so
dass Drähte, die im Schaltplan geändert wurden, nachdem sie verdrahtet waren, von der
Prüfung gemeldet werden. Die Web-Version öffnet den Assistenten direkt mit `…/#wiring`
(Desktop: `--wiring`), was ein Tablet in der Werkstatt zu einem günstigen
Verdrahtungsplatz macht; Checkliste mit Status als CSV.

Ein Draht lässt sich auch **ein Ende nach dem anderen** anschließen: Die Schaltflächen mit
den beiden Anschlusspunkten markieren ein Ende, das zweite macht den Draht verdrahtet; bis
dahin zählt er im Fortschritt halb. Ändert der Schaltplan den Draht dazwischen, wird er als
geändert angezeigt, auch nach dem zweiten Ende. *Sperren* hält einen Draht vorerst von der
Verdrahtung zurück, mit dem Grund in der Notiz: Ein gesperrter Draht wird übergangen und
lehnt jeden anderen Status ab, bis *Entsperren* zurückbringt, wie weit er war. Der Filter
*Geändert* zeigt die seit dem Anschließen geänderten Drähte und die markierten, die nicht mehr
im Projekt sind. Der Befehl ist `mark_wire` mit dem Status `from`, `to`, `locked` oder
`unlocked`.

## Montageassistent

**Montageassistent** (im Sinne von EPLAN Smart Mounting): Der Schalter *Montage* des
Arbeitsbereichs *Verdrahtung* listet die Elemente des Schaltschrankaufbaus in
Montagereihenfolge auf – Ausschnitte, Schienen, Kanäle und Sammelschienen,
Betriebsmittel, Zubehör, dann Tür und Wände – mit dem aktuellen Element in 3D
hervorgehoben, seinem Platz, seiner Größe und seinem Artikel sowie dem Fortschritt.
Elemente werden als montiert oder als Problem (mit einer Notiz) markiert; Elemente, die
verschoben wurden oder einen anderen Artikel erhalten haben, nachdem sie montiert
waren, werden von der Prüfung gemeldet. Befehle `mounting_list`, `mark_mounted` und `remove_old_mounting_marks`;
Checkliste mit Status als CSV.

Ein in der 2D- oder 3D-Ansicht angeklickter Draht oder ein Element wird in seiner
Checkliste ins Bild geblättert; Einstellungen › Erscheinungsbild › *Zum ausgewählten Draht oder
Betriebsmittel blättern* schaltet dies ab.

## Die 3D-Ansicht der Assistenten

Die Ansicht wendet sich jedem Draht oder Element zu, das das aktuelle wird. *Ansicht halten* behält
stattdessen Winkel, Zoom und Ort; nur bei einem anderen Gehäuse, oder wenn vom Gehäuse nichts zu sehen
ist, zeigt sie das ganze Gehäuse von derselben Seite. *Einpassen* zeigt das ganze Gehäuse von der
üblichen Seite. Die Ausrüstung ist undurchsichtig, durchscheinend oder ausgeblendet: das aktuelle
Element oder die Betriebsmittel an beiden Enden des aktuellen Drahts bleiben immer undurchsichtig, und
solange nichts das aktuelle ist, ist alles undurchsichtig. Ein Klick wählt durchscheinende Ausrüstung,
ausgeblendete nicht; im Verdrahtungsassistenten auch einen Draht hinter durchscheinender Ausrüstung. Der
aktuelle Draht ist auf seinem ganzen Weg in der Farbe der Auswahl gezeichnet, welche Farbe er selbst
auch hat. Diese Einstellungen gehören nicht zum Projekt.

## Über einen gescannten Code finden

Beide Assistenten haben ein Feld für einen **gescannten oder eingegebenen Code**. Einmal hineinklicken.
Ein Barcode- oder QR-Scanner, der wie eine Tastatur arbeitet, gibt den Code ein und sendet Enter oder Tab;
danach ist das Feld für den nächsten Code bereit, auch nachdem der Draht oder das Element markiert wurde. Im
Verdrahtungsassistenten ist ein Code die ID eines Drahts in den Listen für Drahtmaschinen, eine Drahtnummer
oder sonst ein Anschluss (`-K1:A1`), eine Klemme oder ein Betriebsmittel (`-K1`); im Montageassistenten ein
Betriebsmittelkennzeichen oder sonst eine Artikelnummer. Ein Kennzeichen wird auch ohne seine Struktur
gefunden. Groß- und Kleinschreibung zählen nur, wenn etwas genau so geschrieben ist wie der Code. Bei mehreren
Treffern kommt zuerst der erste, an dem noch etwas zu tun ist, die des gezeigten Gehäuses vor den anderen;
Enter oder derselbe Code noch einmal geht zum nächsten. Der Befehl ist `find_by_code`.
