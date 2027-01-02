# Plugins

OpenECraft wird über das Crate `openecraft-api` erweitert. Ein Plugin fügt hinzu:

| Erweiterung | Was sie ist | Editor | Kommandozeile / MCP |
| --- | --- | --- | --- |
| Befehl | Funktion auf dem Projekt mit typisierten Parametern, liefert JSON | Bereich *Plugin-Befehle* (Registerkarte *Plugins*: jeder Befehl nach Plugin mit einer Suche; Favoriten, in der Reihenfolge, die ihnen *Nach oben* / *Nach unten* im Bereich geben, zuletzt verwendete Befehle und ein Menü je externem Plugin auf der Registerkarte; ein Formular für die Parameter, dessen Pflichtparameter `page`, `id` und `ids` die angezeigte Seite und ihre Auswahl ausfüllen; die Eigenschaften eines Symbols zeigen seine Element-ID) und die Befehlssuche | ein eigener Befehl / ein eigenes Werkzeug |
| Prüfung | fügt der Projektprüfung Meldungen hinzu | Bereich *Meldungen* | `check` |
| Bericht | aus dem Projekt erzeugte Tabelle, oder eine, die vom Projekt abhängt (`reg.report_source(…)`) oder ein Code-Schritt von Auswertungsdefinitionen (`reg.report_step(…)`) | Bereich *Berichte*, Berichtsseiten und Auswertungsblöcke | `report --kind <name>` |
| Exporter | aus dem Projekt erzeugte Datei | *Datei › Export* | `export --format <name>` |
| Importer | Projektdatei eines anderen Programms, als neues Projekt gelesen | *Datei › Import › Projekt eines anderen Programms importieren…* und *Datei › Öffnen* | `import_project` |
| Merger | Datei eines anderen Systems, deren Datensätze in das offene Projekt importiert werden, zuerst als Vorschlag gezeigt | *Datei › Import › In offenes Projekt importieren* | `import_into` |
| Prompt | Aufgabe für einen KI-Assistenten, aus dem Projekt und den Parametern geschrieben | `/name` im Bereich *KI-Assistent* | `list_prompts`, `get_prompt`; MCP `prompts/list`, `prompts/get` |
| Menüband-Schaltfläche | Schaltfläche mit einem Titel in einer Gruppe, die einen Befehl desselben Plugins startet (`Registry::ribbon_button`) | Registerkarte *Plugins* | aufgelistet von `plugins` |

Ein Importer liest die Bytes einer Datei und antwortet mit einem eigenen Projekt und, in
Sätzen, mit dem, was die Datei enthält und das Projekt nicht (`Registry::importer`, mit
den Dateiendungen, die er liest); die Frontends wählen ihn nach der Endung der Datei. Die
Parameter eines Importers (`Registry::importer_with`) sind das, was der Benutzer wählen
kann: Der Editor fragt vor dem Import nach ihnen, die Kommandozeile nimmt sie als
`--options`. Ein Importer kann außerdem sagen, was über eine Datei zu wissen ist, bevor
sie importiert wird (`Registry::notes`): Der Editor zeigt diese Sätze über den
Parametern, die Kommandozeile mit `import_project --inspect`. Ein Importer, der einen optionalen Parameter
`manufacturers` vom Typ `object` angibt, bekommt darin die geänderten Hersteller der verwendeten
Artikeldatenbank (`{ "ACME": "Acme Controls", "GE": null }`); niemand wird danach gefragt. Das eingebaute Plugin
`project_imports` liest die Projekte von Elektroplanung (`.epr`), die Projektexporte von EPLAN (`.epj`) und
Visio-Zeichnungen (`.vsdx`, `.vdx`); bei
`.epr` nennt es auch die Blätter, die nicht auf ihre Seite passen.

Ein Merger (`Registry::merger`) liest eine Datei eines anderen Systems in Datensätze (`interchange::Incoming`: das System und je Datensatz seine fremde ID, sein Schlüssel und seine Felder) und schreibt nie. Der Host ordnet jeden Datensatz einem Objekt des offenen Projekts zu, zuerst über den Fremdschlüssel des Systems, dann über seinen Schlüssel (das Betriebsmittelkennzeichen), sonst ist er neu; ein Datensatz, der auf mehr als eine Weise passt, wird als mehrdeutig gelistet, nie geraten. `import_into` zeigt den Vorschlag (hinzugefügt, geändert mit altem und neuem Wert, unverändert, mehrdeutig) und macht ihn mit `dry_run` false zu einem Rückgängig-Schritt, der auch die Fremdschlüssel der neuen Objekte speichert. Das eingebaute Plugin `project_imports` hat `device_list`, eine Betriebsmittelliste als CSV (Spalten `tag`, `id`, `description`, `part`). Nur Betriebsmittel werden zugeordnet: ein Datensatz mit einem anderen `kind` wird als mehrdeutig gelistet. Ein Merger eines eingebauten oder einkompilierten Plugins, der andere Objekte importiert, vergleicht die Datei selbst (`Registry::own_merger`): er macht den Vorschlag aus dem Projekt, seiner Analyse, der Datei und den Parametern und wendet die daraus gewählten Zeilen an (`Proposal::ticked` nennt die zuerst angehakten Zeilen, `eplan_symbols` von `project_imports` liest so die Symbole einer EPLAN-Symbolbibliothek); ein als Konflikt markierter Wert (seit dem letzten Austausch auf beiden Seiten geändert) bleibt, außer `import_into` bekommt `overwrite`. So meldet das Plugin `integration` seine Konnektoren an (`erp`, `pdm`, `plm`, `ecad`, `mcad`, `procurement`, `wiring_machine`, `kicad`, `freecad`, mit den Parametern `profile` und `date`). Ohne `merger` liest eine Datei der erste Import, der Datensätze liest, sonst der einzige, der sie liest; sind es mehrere Konnektoren, nennt `import_into` sie und die Vorschau bietet die Wahl an. Ein Importschema des Projekts (`set_import_scheme`, `list_import_schemes`, `remove_import_scheme`; *Importschema* in der Vorschau) liest eine Datei, deren Spalten anders heißen: die Spalte des Schlüssels, der fremden ID und jedes Felds, jeweils mit einer Umrechnung, einem Ausdruck der Formatsprache über den `value` der Spalte (`upper(trim(value))`, `"-" & value`, `regex_replace(value, "^=A1", "")`; ein leerer Wert bleibt leer; Schritte älterer Versionen wie `trim|upper|prefix:-` werden beim Lesen des Schemas in den Ausdruck umgewandelt; ein Feld, dessen Umrechnung sich nicht lesen lässt oder fehlschlägt, wird mit dem Status `invalid` und seinem `error` gelistet und ausgelassen, eine Schlüssel- oder ID-Spalte mit einer solchen Umrechnung bricht den Import ab), und was mit einem Objekt mit einem Schlüssel des Systems geschieht, das die Datei nicht mehr nennt (`leave`; `mark`: gelistet; `delete`: zum Löschen vorgeschlagen, erst gelöscht, wenn ausgewählt); `import_into` nimmt es als `scheme`. Ein Merger behält jede Spalte eines Datensatzes so, wie die Datei sie nennt, in `source`, das ein Schema liest. Dieselben Zeilen beschreiben zwei eingebaute Importe, die keine Merger sind: `import_integration` (ERP, PDM, PLM) antwortet mit ihnen in `rows` (ein Datensatz, der zu nichts passt, ist mehrdeutig) und speichert die Dokumentnummern der Seiten, die er ändert, als Fremdschlüssel des Connectors, sodass eine inzwischen umbenannte Seite über ihre Nummer gefunden wird; `import_automationml` mit `dry_run` antwortet mit einem Vorschlag, dessen `whole` true ist (er wird als Ganzes angewendet: Stationen, Bussysteme, Baugruppen), und speichert die ID jeder Baugruppe als Fremdschlüssel des Systems `automationml`, sodass eine Karte, deren Betriebsmittelkennzeichen sich geändert hat, wiedergefunden wird. Ein Projekt hat eine eigene ID (`ProjectInfo::id`, jedes neue Projekt bekommt eine; ein Projekt einer älteren Version hat keine): Die GUID eines Objekts in Austauschdateien wird aus ihr und der ID des Objekts abgeleitet (`objectid::guid`, `Project::guid`), bleibt also, wenn das Objekt umbenannt wird, und der Import findet das Objekt über sie, ohne einen Schlüssel zu speichern (`objectid::object_of_guid`), auch wenn es inzwischen gelöscht wurde (als mehrdeutig aufgeführt). Ein Projektordner hat die ID seines Projekts (ein Ordner einer älteren Version, dessen Projekt eine andere ID hat, lässt dem Projekt seine eigene, sodass zuvor geschriebene Austauschdateien ihre GUIDs behalten); *Speichern unter…* in eine andere Datei, *Projekt kopieren* und *Neue Projekt-ID* geben dem Projekt eine neue ID, sodass die GUIDs der Kopie nicht die des Originals sind, während ein Klon, eine Sicherung oder eine Arbeitskopie sie behält. Das System dieser IDs ist `openecraft` (`interchange::OWN`): Der Exporter `device_list` schreibt die Geräteliste standardmäßig mit ihnen (`system` nennt ein anderes System, dessen Schlüssel die Datei erhält, auch in einem Exportprofil), sodass eine anderswo bearbeitete Liste über den Merger `device_list` mit dem System `openecraft` zurückkommt; der AutomationML-Export gibt jeder Baugruppe die GUID ihres Geräts.

Ein Prompt (`Registry::prompt`) ist eine häufige Aufgabe für einen KI-Assistenten: Sein
Text, für das Modell und auf Englisch, wird aus dem Projekt und den Parametern des
Benutzers geschrieben. Das eingebaute Plugin `assistant_prompts` hat `review_project`,
`fix_errors`, `explain_page`, `draw_circuit` und `suggest_parts`.

Namen sind snake_case und unter allen Plugins eindeutig; Befehle dürfen nicht den Namen
eines eingebauten Werkzeugs tragen. Änderungen, die ein Befehl am Projekt vornimmt, sind
ein Rückgängig-Schritt: Jede Oberfläche führt einen Befehl als Transaktion des
Operationsprotokolls des Projekts aus (mit dem Namen des Befehls und der Oberfläche),
ein fehlgeschlagener Befehl ändert nichts, und die Nacharbeiten danach (Geräte folgen
Strukturrahmen und Regionen, Kabelverschraubungen) gehören zum selben Schritt. Das Projekt, das ein
externes Plugin zurückgibt, wird als Unterschied zu dem Projekt aufgezeichnet, das es
bekommen hat. Eine Änderung, die kein Rückgängig-Schritt werden kann (sie passt nicht zum
zuletzt übernommenen Projekt), wird abgelehnt: Der Befehl schlägt fehl und das Projekt bleibt, wie es war.
Befehle aller Plugins können als Stapel laufen (das Werkzeug `batch`, `Plugins::run_batch`): ein Schritt
für alle, die Auswertung, die folgenden Auswertungsseiten und das Schreiben eines Projektordners einmal
am Ende; schlägt einer fehl, wird der ganze Stapel zurückgenommen und der Fehler nennt seinen Schritt, ab 0 gezählt.
Mit `dry_run` (`output::preview_batch`) laufen die Befehle auf einer Kopie mit eigenem Verlauf: Das
Projekt und sein Verlauf bleiben, wie sie waren, und die Antwort führt die Änderungen jedes Objekts auf (`changes`)
und die typisierten Operationen des Schritts (`ops`, `output::ops_json`); über `output::PREVIEW_LIMIT` nennt sie nur die Anzahlen.

Ein Rust-Plugin kann einen Befehl mit `reg.command_ctx(name, help, params, body)`
statt `reg.command(…)` registrieren: Der Rumpf bekommt einen `Ctx` (`project`, `set`,
`create`, `delete`, `edit`) statt eines `&mut Project`, und was er ändert, wird als
typisierte Operationen aufgezeichnet, sodass Rückgängig und Wiederholen die Ids der
Dinge behalten, die der Befehl angelegt, gelöscht und verschoben hat. `Command` hat ein
neues öffentliches Feld `ctx` (`None` bei Befehlen, die `reg.command` registriert; die
Befehle externer Plugins haben eines) und wird von der
Registry gebaut; Code, der ein `Command { … }`-Literal baut, muss es ergänzen.
Der Tabellentyp `builtin::Spec` und `builtin::add_commands` von `openecraft-api` sind
entfernt: Ein eingebauter Befehl ist ein Eintrag `CtxSpec` (`add_ctx_commands`).
`openecraft-cli plugins` listet die geladenen Plugins,
*Werkzeuge › Plugins verwalten* im Editor aktiviert und deaktiviert sie (vom Editor
gemerkt).

Geben Sie in *Plugins › Plugins verwalten* einen Plugin-Ordner ein, der `plugin.json`
enthält, oder einen übergeordneten Ordner, dessen Unterordner Plugins enthalten, und
klicken Sie auf *Plugins laden*. Der Editor lädt sie für die aktuelle Sitzung und merkt
sich brauchbare Ordner für spätere Starts. Ein fehlgeschlagenes Nachbar-Plugin
verhindert nicht, dass geladene Plugins gemerkt werden. `OPENECRAFT_PLUGINS` bleibt für
die Konfiguration über die Umgebung verfügbar.

## Rust-Plugins

Eingebaute Plugins liegen in `crates/openecraft-api/src/builtin.rs` und seinen
Untermodulen und werden in jedes Frontend kompiliert (auch in die Web-Version): die
Projektprüfungen, Berichte und Exporte von `openecraft-core`, Projektstatistik,
Schaltschrankaufbau-Prüfungen, Schaltschrankfertigung, Artikel-Lebenszyklus und ein
Plugin je Bereich von Projektbefehlen (Seiten, Blätter, Zeichnung, Geräteboxen,
Betriebsmittel, Stecker, SPS, Potenziale, Verfahrenstechnik, Übersichtsschaltpläne,
Tabellen, Engineering, Elektrotechnik, Schaltschrankaufbau, Räume, Gebäude, Beleuchtung,
19-Zoll-Racks, Verlegung, Feldverdrahtung, Verdrahtung, Kabelbäume, Integration,
Sprachen, Bibliothekselemente, Struktur, Regionen, Eigenschaften, Konfigurator, Auswertungsblöcke, Projektverwaltung).
Ein Bereich listet seine Befehle in einer Tabelle `CTX_COMMANDS` von `CtxSpec`s
(`builtin/<area>.rs`), Rümpfen, die über einen `Ctx` laufen; die Kommandozeile und der MCP-Server bieten sie als Werkzeuge
neben den Sitzungswerkzeugen von `cli/` an. Die Werkzeuge, die eine Oberfläche mit
offenem Projekt selbst ausführt, weil sie ihre Rückgängig-Historie, ihre Datei oder den Computer
brauchen (`undo`, `redo`, `project_info`, `set_project_info`, `assign_part`,
`add_title_block_image`, `batch`, `run_code`), sind einmal in `openecraft_api::output::HOSTED` definiert, und was sie am
Projekt ändern, ist gemeinsam; der MCP-Server und der KI-Assistent des Editors führen sie am geöffneten Projekt aus,
jede Änderung dort ein Rückgängig-Schritt, und seine `find_tools` und `describe_tool` nennen die
Werkzeuge des Servers ohne Oberfläche, die er auslässt, mit dem Grund. Die Projektprüfungen selbst sind
Registry-Einträge von `openecraft_core::checks` (ein `Check` je Bereich, mit einem
snake_case-Namen), und die Arten, Parameter und Tabellen der Registry sind in
`openecraft_core::{ext, params, table}` definiert. Ein Plugin implementiert `Plugin`:

```rust
use openecraft_api::{param, Info, Kind, Plugin, Registry, Table, Text};
use openecraft_core::issue::{Issue, Severity};
use openecraft_i18n::tr_const;

pub struct Spares;

impl Plugin for Spares {
    fn info(&self) -> Info {
        Info { id: "spares".into(), name: Text::Borrowed(tr_const!("Spare parts")), version: "1.0".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("set_spares", tr_const!("Sets the spare quantity of a part"), vec![param("number", Kind::Str, tr_const!("Part number"))], |prj, args| {
            // change `prj`, return JSON
            Ok(serde_json::json!({ "part": args.req("number") }))
        })
        .check("spares_missing", tr_const!("Spare parts"), |prj, analysis| Ok(vec![Issue::plain(Severity::Info, "nothing missing", None)]))
        .report("spares", tr_const!("Spare parts"), |prj, analysis| Ok(Table::new([tr_const!("Part")])))
        .keywords(["IEC 60300-3-4", "Spares"])
        .exporter("spares_csv", tr_const!("Spare parts (CSV)"), "csv", |prj| Ok(String::new()));
        Ok(())
    }
}
```

`accepts` (nach einem `exporter_with`) gibt die Zeichen an, die das Ziel des zuletzt
hinzugefügten Exporters in Namen annimmt (`Charset`: `Charset::iec_identifier()` für
SPS-Variablen, `with_max_len`). Der Exporter bildet seine Namen mit `charset::Names` ab und
gibt sie mit der Datei als `Exported { content, changed }` zurück; der Editor zeigt die
geänderten Namen nach dem Export, `export` der Kommandozeile und von MCP listet sie unter
`changed`, und `list_exports` nennt das `accepts` jedes Exporters.

`own_languages` (nach einem `exporter_with` mit dem Parameter `exporters::LANGUAGES`) gibt an, dass der zuletzt
hinzugefügte Exporter mehrere Sprachen in eine Datei schreibt, wie es der PDF-Export tut. Nennt `languages`
Sprachen, übergibt ihm der Host das Projekt so, wie es geschrieben ist, statt übersetzt in die Sprache des Exports;
`exporters::languages` liest die Namen, `translation::with_language` übersetzt in jede davon.

Ein Exportprofil des Projekts (`set_export_profile`, `list_export_profiles`,
`remove_export_profile`; unter *Exportprofile des Projekts* in Datei › Exportieren) ist ein
Export mit seinen Einstellungen für ein Ziel: der Exporter, die Sprache, die Werte seiner
Parameter als Text und die Zeichen, die das Ziel annimmt. `export` nimmt es als `profile`
(die anderen angegebenen Parameter haben Vorrang); ein Exporter mit `accepts` bekommt diese
Zeichen dann als Parameter `charset` (das JSON von `accepts`; `interchange::charset_of`) und
schreibt seine Namen in ihnen statt in seinen eigenen. Importschemata und
Exportprofile sind Bibliothekselemente (`import_scheme`, `export_profile`; `library/general/`):
ein Bibliotheksabgleich übernimmt sie aus der Stammbibliothek der Firma (`set_library_master`,
`sync_library`), und auf der Kommandozeile finden `import_into` und `export` auch eines der Stammbibliothek, das dem
Projekt fehlt (das des Projekts mit demselben Namen, sein eigenes oder das einer seiner Normen, hat Vorrang). Auch eine Norm des Projekts kann sie enthalten. Ein Ordner eines älteren
Layouts hält sie bis zum nächsten Speichern in seinem Index.
Ein leeres `style` oder `since` des Profils zählt (der eingebaute Stil, die letzte freigegebene Revision), ein leeres
`page` bedeutet alle Seiten auch im Editor, der sonst die geöffnete Seite angibt; andere Optionen ohne Wert entfallen.

Die Zeichnungsexporte PDF, SVG, HTML, DXF und DWG nehmen eine eigene Revisionsmarkierung:
`style` (ein Revisionsstil des Projekts über seinen Namen; leer: der eingebaute) und `since`
(die Revision, seit der die Änderungen markiert werden; leer: die letzte freigegebene), die
Parameter `openecraft_core::exporters::{REVISION_STYLE, REVISION_SINCE}`. Ein Exporter eines
Rust-Plugins, der Seiten zeichnet, nimmt beide in seine Parameter auf und zeichnet über
`exporters::marked`, das ihm eine Kopie des Projekts mit dieser Markierung gibt
(`revision::set_marking`, das einen Namen ablehnt, den das Projekt nicht hat) und eine Analyse
mit den Änderungen der Kopie (`Analysis::with_changes`); ohne sie bekommt er das Projekt und
die Analyse, wie sie sind. Das Projekt und der Bildschirm ändern sich nie. Die Ergänzungen sind
abwärtskompatibel; `API_VERSION` bleibt unverändert.

`keywords` sind weitere Suchbegriffe des zuletzt hinzugefügten Berichts, nicht
übersetzt: die Normen, denen er folgt, und andere Namen. Der Bereich *Berichte*,
`list_reports` (`search`) und die Website finden einen Bericht über jedes Wort der Suche
in seinem Titel wie gezeigt, seinem Namen oder einem Schlüsselwort, ohne Rücksicht auf
Groß- und Kleinschreibung, Leerzeichen und Satzzeichen (`Report::matches`), sodass
`VDE 0100 600` das Prüfprotokoll über `DIN VDE 0100-600` findet.

Berichte, die vom Projekt abhängen, kommen von `reg.report_source(|prj, _steps| …)`: einer Funktion, die sie für das angefragte Projekt liefert, aufgeführt nach den festen Berichten von `Plugins::reports_of(&prj)` (und gefunden von `Plugins::report_of`) im Bereich *Berichte*, in `list_reports`, `report --kind`, auf Berichtsseiten, in Auswertungsblöcken und auf der Website. Ein Name, den ein fester Bericht schon hat, entfällt. Das eingebaute Plugin `project_reports` veröffentlicht so die Auswertungsdefinitionen des Projekts (`forms.report_defs`, Roadmap 3.20): `define_report` speichert eine, `list_report_definitions` listet sie auf und `delete_report` löscht eine; eine Definition läuft auf dem Projekt, für das sie angefragt wird, sodass ihre Tabelle jeder Änderung der Definition folgt. Ein externes Plugin bietet sie mit `"report_source": true` in seiner Antwort auf `describe` an: Der Host fragt dann `list_reports`.

Eine Auswertungsdefinition kann in einem Code-Schritt enden (`ReportDef::code`): `reg.report_step(name, title, |prj, an, table| …)` erhält die Tabelle der Definition und liefert die angezeigte Tabelle, für das, was Formate nicht ausdrücken können (Diagramme, Berechnungen). Die Berichtsquelle von `project_reports` erhält die Schritte aller aktivierten Plugins (`reg.report_source(|prj, steps| …)`), sodass ein Schritt eines beliebigen Plugins die Definitionen jedes Projekts bedient; eine Definition, die einen Schritt nennt, den kein aktiviertes Plugin hat, oder deren Schritt fehlschlägt, liefert eine Tabelle, die das sagt (`Table::failed`: ihre Auswertungsblöcke behalten ihre Seiten), nie die Tabelle ohne den Schritt. Eine Zeile mit mehr Werten als Spalten wird abgelehnt, eine kürzere aufgefüllt. `list_report_steps` listet die Schritte auf. Ein externes Plugin deklariert sie mit `report_steps` in seiner Antwort auf `describe` und beantwortet die Anfrage `report_step`.

Ein mit `reg.report_step` registrierter Schritt liest alles, daher wird die Definition, die ihn nennt, bei jeder Analyse neu berechnet. `reg.report_step_reads(name, title, &[Area::…], |rd, table| …)` deklariert, was der Schritt liest: Er erhält die Tabelle und einen `Reader` dieser Bereiche (`Layout`, `Parts`, `Pages`, `Rest`, `Netlist`, `Open`, `Connections`, `Index`, `Ends`, `Forms`, `Template`, `Info`, `Printing`, `Routing`, `Field`, `Wiring`, `OpenWires`, `DuctFill`, `Issues`), und die Tabelle der Definition bleibt erhalten, solange die Bereiche der Definition, die des Schritts und die Definition unverändert bleiben. Jede Registrierung eines Schritts ist für die Abfragen eine andere, sodass ein erneut geladenes Plugin nie eine Tabelle seines früheren Schritts liefert. `list_report_steps` gibt die Bereiche eines solchen Schritts als `reads` aus. Ein externes Plugin deklariert sie mit `reads` eines Schritts in `report_steps` (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`, wie bei Berichten): Die Anfrage `report_step` enthält dann das Projekt nur mit diesen Bereichen; ohne `reads` oder mit einem Namen, den der Host nicht kennt, liest der Schritt alles. Eine Definition mit einem Schritt und sonst nichts (keine Spalten, Formate oder Summenzeile) listet keine Objekte auf: der Schritt erstellt die ganze Tabelle, und nur die Bereiche des Schritts werden gelesen. Die eingebauten Auswertungen, die Formate nicht liefern, laufen so; ihre Funktionen sind Schritte mit den Namen der Auswertungen (`short_circuit`, `cable_diagram`), die auch die Definitionen eines Projekts nennen können.

Die Tabellen der Berichte sind Abfragen (`openecraft_core::report_queries`): Sie bleiben erhalten, solange Projekt und Sprache unverändert sind. Ein mit `reg.report(…)` hinzugefügter Bericht liest alles, seine Tabelle wird daher wie bisher bei jeder Analyse neu berechnet. Ein Bericht kann angeben, was er liest: `reg.report(…).reads(&[Area::Pages, Area::Rest, Area::Netlist], stamp, |rd| …)` (oder `Report::reads` und `Report::areas` eines eingebauten) gibt eine Funktion eines `Reader`, dessen `view(&[Area::Pages, Area::Rest])` das Projekt mit nur diesen Bereichen liefert (der Rest ist leer) und dessen `netlist()`, `open()`, `connections()`, `index()`, `ends()`, `routing()` (die 3D-Verlegung), `field()` (die Feldplanung), `wiring()` (die virtuelle Verdrahtung des Aufbaus), `open_wires()` (die Verbindungen, die sie nicht verlegen konnte), `duct_fill()` (die Füllgrade der Kabelkanäle) und `issues()` (was die Prüfungen gefunden haben) liefern, was die Analyse abgeleitet hat; seine Tabelle bleibt dann erhalten, solange diese Bereiche, die Sprache und der optionale `stamp` (eine Zahl für das, was der Bericht außerdem liest, etwa die Gerätemodelle der Simulation) unverändert sind. Das Lesen eines nicht deklarierten Bereichs nennt `Analysis::reports_undeclared`; die Tests der Berichte prüfen, dass nichts genannt wird. Ein Bericht, dessen Funktionen für jedes Projekt neu entstehen (eine Berichtsquelle), setzt `Report::key`, eine Zahl für das, was er berechnet: Die Abfragen erkennen ihn dann an dieser Zahl statt an den Adressen seiner Funktionen, sodass seine Tabelle über Analysen hinweg erhalten bleibt. Eine Berichtsdefinition ohne Codeschritt gibt so an, was sie liest: `Area::Pages`, `Area::Rest` und `Area::Info` sowie die Bereiche der Analyse, die ihre Wurzel nimmt (`Area::Netlist` für Netze und SPS-Kanäle, `Area::Open` für Schläuche und Rohre, `Area::Index` für PLT-Stellen, `Area::Index` und `Area::Connections` für Beschriftungen und Anschlusspunkte, `Area::Connections` für Verbindungen, Klemmen, Steckerstifte und Kabeladern, `Area::Routing` für Verlegewege und Bündel, `Area::Field` für Feldkabel, `Area::Netlist` und `Area::Open` für Klemmenleisten, keine für Leistenelemente; der Potentialausgleich liest nur das Projekt); ihr Schlüssel ist die Definition selbst, sodass das Bearbeiten einer anderen Definition oder eines Schriftfelds ihre Tabelle erhält. Ihr `stamp` ist der der Einstellungen dieses Computers (`settings::stamp`), die ein Format zeigen kann. Eine Definition mit einem Codeschritt, der angibt, was er liest, nimmt dessen Bereiche dazu und seine Registrierung in den Schlüssel; mit einem anderen liest sie alles. Eine fehlgeschlagene Tabelle (ein Plugin ohne rechtzeitige Antwort, ein Fehler) bleibt nicht erhalten: Die nächste Analyse fragt erneut. Die portierten eingebauten Berichte von `project_reports` laufen aus Auswertungsdefinitionen, die mit dem Programm ausgeliefert werden (`report_def::shipped`: die SPS-Zuordnungsliste, die Rohr- / Schlauchmaterialliste, die PLT-Stellenübersicht, die Klemmen-, Stecker-, Geräte- und Kabelanschlusspläne, die Verlege- und Bündelliste, die Klemmenleistenübersicht und die Klemmenaufreihung), geben ihr Gelesenes wie die Definitionen eines Projekts an und behalten ihre Namen: Eine Definition eines Projekts mit einem dieser Namen wird abgelehnt, unter einem anderen Namen kann sie dieselben Zeilen zeigen. Prüfungen sind ebenso Abfragen: `reg.check(…)` liest alles und läuft bei jeder Analyse; `reg.check(…).check_reads(&[Area::Pages, Area::Rest, Area::Netlist], |rd| …)` (oder `Check::reading` einer eingebauten) findet die Meldungen über denselben `Reader`, und `Check::declared` vergleicht stattdessen einen Ausschnitt des Projekts; ihre Meldungen bleiben in den `CheckQueries` der `QueryDb` der Sitzung erhalten, solange das Gelesene und die Sprache unverändert sind. `Area::Ends` (die Aderenden der Analyse), `Area::Forms`, `Area::Template`, `Area::Info` (die Projektinformationen) und `Area::Printing` (die Ebenen und Revisionen, mit denen eine Seite gedruckt wird, und seit welcher Revision Änderungen markiert werden) dienen Berichten und Prüfungen gleichermaßen. `Area::Issues` ist nur für Berichte: Die Meldungen liegen erst nach den Prüfungen vor, daher wird ein Bericht, der sie liest, neu gefragt, wenn sie sich ändern. Das Lesen eines Bereichs, den eine Prüfung nicht deklariert hat, nennt `CheckQueries::undeclared`. Ein Eintrag der Registry ist die Einheit der Abfrage; kein Frontend hält daneben einen eigenen Cache. Ein Bericht eines externen Plugins gibt mit `reads` in seinem Eintrag von `describe` an, was er liest: eine Liste aus `layout`, `parts`, `pages` und `rest` oder aus der Analyse `connections` und `nets` ([Verbindungen und Netze in Anfragen](#verbindungen-und-netze-in-anfragen)). Die Anfrage `report` enthält dann das Projekt mit nur diesen Bereichen, und die Tabelle bleibt erhalten, solange sie unverändert sind; ohne `reads` oder mit einem Namen, den der Host nicht kennt, liest der Bericht alles. Ein externes Plugin hat keinen `stamp`. Eine Prüfung eines externen Plugins gibt ebenso mit `reads` in ihrem Eintrag von `describe` an, was sie liest: Die Anfrage `check` enthält dann das Projekt mit nur diesen Bereichen, und ihre Meldungen bleiben erhalten, solange diese unverändert sind.

Als `&'static str` angegebene Texte sind englische Katalogeinträge (`tr_const!`, siehe
AGENTS.md) und werden übersetzt gezeigt. Meldungen einer Prüfung tragen entweder einen
fertigen Text (`Issue::plain`) oder, wie die eingebauten Prüfungen, einen Katalogeintrag
mit seinen Argumenten
(`openecraft_core::issue!(Severity::Warning, target, "Cable {} defined {} times", tag, n)`),
den `Issue::message()` in der aktuellen Sprache ausgibt; das Werkzeug `check` meldet die
Vorlage als `key` neben der Meldung.

Ein **Schema von Kennbuchstaben** legt fest, wie die Buchstaben der
Betriebsmittelkennzeichen geschrieben werden: den Code jeder Objektklasse von
`openecraft_core::letter_codes::CLASSES` (`relay`, `contactor`, `fuse`, `motor`,
`cable`, …), weitere zulässige Codes nach `|`:

```rust
use openecraft_api::LetterScheme;

reg.letter_scheme(LetterScheme {
    name: "company_x".into(),
    title: "Company X".into(),
    description: "Two letters, contactors as KM".into(),
    codes: [("contactor".to_string(), "KM|QA".to_string()), ("relay".to_string(), "KA".to_string()), ("winch".to_string(), "MW".to_string())].into(),
    classes: [("winch".to_string(), "Winch".to_string())].into(),
    one_letter: false,
});
```

Ein Projekt, das das Schema wählt (*Strukturkennzeichenverwaltung › Kennbuchstaben*,
`letter_schemes`), speichert es mit seinen Codes, sodass es ohne das Plugin lesbar
bleibt: Neue Betriebsmittel erhalten den ersten Code ihrer Klasse, die Prüfung
*Kennbuchstaben der Betriebsmittelkennzeichen* meldet Kennzeichen, deren Buchstaben zu
keinem der Codes passen (eine gröbere oder feinere Ebene zählt, `Q` und `QAA` passen zu
`QA`), und die Umstellung benennt sie um. Eine Klasse ohne Code behält die Buchstaben
des Symbols (mit `one_letter` nur den ersten). Die eingebauten Schemata (IEC
81346-2:2009 mit einem oder zwei Buchstaben, IEC 81346-2:2019, DIN 40719-2) sind
Einträge des Plugins `structure`; `letter_schemes` mit `codes` listet die Klassen.

Ein Schema kann eigene Klassen mitbringen (`classes`, Schlüssel → Titel) samt ihren
Codes: Betriebsmittel erhalten sie wie die eingebauten über die für sie gesetzte
Klasse (Eigenschaft `device.letter_class`), ein Benutzersymbol oder die Produktgruppe
ihres Artikels; die Prüfung meldet ein Betriebsmittel einer Klasse, die das Projekt
nicht kennt.

Ein **Nummerierungsschema** legt fest, welche Segmente die Elementnummern der Symbole oder
Funktionsdefinitionen des Projekts haben (`kind`: `symbol` oder `function_definition`):

```rust
reg.numbering_scheme(NumberingScheme {
    name: "company_x_symbols".into(),
    title: "Company X symbols".into(),
    description: "Plant, connection points, count".into(),
    scheme: ItemScheme {
        kind: "symbol".into(),
        segments: vec![
            Segment { key: "plant".into(), name: "Plant".into(), step: 10 },
            Segment { key: "points".into(), ..Default::default() },
            Segment { key: "count".into(), ..Default::default() },
        ],
    },
});
```

`list_numbering_schemes` listet die Schemata der Plugins unter `offered`, und
`set_numbering_scheme` mit `kind` und `scheme` (dem Namen) kopiert eines in das Projekt,
sodass das Projekt das Plugin nicht mehr braucht. Das Segment `points` wird mit den
Anschlüssen des Elements verglichen. Ein Schema einer anderen Art, ohne Segmente, mit zwei
Segmenten desselben Schlüssels oder mit der Schrittweite 0 führt zur Ablehnung des Plugins.

Eine **Ansicht** ist ein Navigator oder eine Liste von Objekten als Definition: die
Objekte einer Art (`root`, bisher Betriebsmittel), die `filter` behält, Ebene für Ebene
gruppiert, mit einem Text je Spalte. Sie besteht nur aus Daten; der Host wertet sie aus:

```rust
use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef, ViewLevel};

reg.view(ViewDef {
    name: "devices_by_location".into(),
    title: "Devices by location".into(),
    root: ReportRoot::Device,
    levels: vec![ViewLevel { by: LevelKey::Format("device.location".into()) }],
    ..Default::default()
});
```

Eine Ebene gruppiert nach der Struktur (`LevelKey::Structure`, als JSON
`{"by": "structure"}`), nach dem Typ (`{"by": "type"}`) oder nach dem Wert eines Formats
(`{"by": {"format": "…"}}`); ohne Ebenen ist die Ansicht eine Liste. `leaf` ist der Titel
eines Objekts als Format, `sorts` geben die Reihenfolge, und jede der `inputs` ist ein Text,
der die Objekte behält, bei denen eines ihrer Formate (`of`) ihn enthält. Das eingebaute
Plugin `project_views` bringt `devices_by_structure` und `devices_by_type` mit, für die Seiten
`pages` und `pages_by_structure` (Ebenen `section`, `page_tree` und `panel_layout`), die Tabelle `page_list` sowie `connections` und `cables` (die Kabel auch nach `structure`: `cables_by_structure`).
Die Wurzel `wire_unit` listet die Nummerierungseinheiten der Verbindungen, aus der Analyse; eine
Einheit ist das Objekt `wire:<id>` ihrer ersten Leitung, und ihre Formate lesen `wire.number`,
`wire.points`, `wire.name`, `wire.source`, `wire.target` (die Betriebsmittel ihrer ersten Verbindung), `wire.potential`, `wire.color`, `wire.cross_section`, `wire.class`, `wire.cable` und `wire.page`. Die Ansichten `messages` (Wurzel `issue`: die Meldungen der Prüfung nach der
Kategorie ihrer Prüfung, jede das Objekt `issue:<key>` ihres Befunds; Namen `issue.severity`, `issue.check`,
`issue.message`, `issue.code`, `issue.page`, `issue.object`, `issue.category`, `issue.accepted`) und `comments`
(Wurzel `comment`: die Kommentare des Reviews, `comment:<id>`; Namen `comment.number`, `comment.status`,
`comment.page`, `comment.author`, `comment.date`, `comment.text`, `comment.done`) zeigen der Bereich Meldungen
und die Liste des Bereichs Kommentare. Die Ansichten `plc` (Wurzel `plc_point`: die Kanäle der SPS-Karten, auch
die ohne Symbol, nach Station und Baugruppenträger, und eine Zeile für eine Karte ohne Kanäle; Namen `channel.card`, `channel.address`, `channel.name`, `channel.terminal`, `channel.kind`,
`channel.text`, `channel.connected`, `channel.location`, `channel.placed`, `channel.symbolic`, `channel.station`, `channel.rack`, `channel.type`; `plc_by_type` ordnet sie nach dem Typ der Karte), `terminal_strips` (Wurzel
`strip_terminal`: Klemmen und Reserveklemmen; `strip.tag`, `strip.terminal`, `strip.spare`) und `plugs` (Wurzel
`plug_contact`: Stifte und unbenutzte Stifte der Steckerartikel; `plug.tag`, `plug.pin`, `plug.connected`,
`plug.placed`) sind die der Bereiche SPS und Klemmleisten / Stecker, `plug_sides` (Wurzel `plug_side`: eine Zeile je Seite eines Stifts; `plug.tag`, `plug.pin`, `plug.side`, `plug.housing`, `plug.contacts`, `plug.connected`,
`plug.potential`, `plug.core`, `plug.function_text`, `plug.location`, `plug.counterpart`, `plug.placed`) ist die Liste dieses Bereichs und gibt dem Steckerfenster seine Spalten, wobei Formeln wie ein `filter` diese Namen eines Objekts lesen können (`plug.side = "female" and plug.placed`), und `unplaced` (Wurzel
`unplaced`: freie Kanäle, Funktionen der Artikel und definierte Potenziale ohne Symbol; `unplaced.kind`,
`unplaced.device`, `unplaced.title`, `unplaced.label`, `unplaced.symbol`) die des Bereichs Nicht platziert und des
Einfügezentrums; `harness_items` (Wurzel `harness_item`: jeder Kabelbaum mit seinen Steckern, Leitungen, Schutzelementen, Befestigungen und Artikeln; `harness.tag`, `harness.kind`, `harness.name`, `harness.text`, `harness.part`, `harness.location`, `harness.number`, `harness.color`,
`harness.cross_section`, `harness.length`, `harness.count`) ist die des Kabelbaum-Navigators, ihre Zeilen sind die Objekte `place:harness_<kind>:<tag>:<designation>`; jede ihrer Zeilen ist das Objekt
`place:<kind>:<tag>:<designation>`, vor und nach dem Platzieren dasselbe. Ein Projekt
hält eigene Ansichten (`forms.view_defs`), die `define_view` speichert und `delete_view`
löscht; das Umbenennen einer Eigenschaft schreibt ihre Formate um, die sie lesen. `Plugins::views_of(&prj)` listet die Ansichten der Plugins, dann die des Projekts
(`Plugins::view_of` findet eine nach ihrem Namen); ein schon aufgeführter Name entfällt.
`list_views` listet sie auf, und `run_view` zeigt eine Gruppe einer Ansicht: die Gruppen
darunter, jede mit ihrem `path` und der Anzahl ihrer Objekte, und die Objekte direkt darin
(ab `offset`, höchstens `limit`). Ein `path`, als `group` angegeben, zeigt diese Gruppe. Ein
externes Plugin deklariert sie mit `views` in seiner Antwort auf `describe`. Eine Ansicht mit
`working_section` ist ein Arbeitsabschnitt des Projekts (`openecraft_core::working_sections`):
ein Exporter, der den Parameter `exporters::WORKING_SECTION` nimmt und seine Seiten von
`exporters::selected_pages` holt, lässt sich auf einen beschränken.

Ein **Gerätemodell** sagt der Simulation, was ein platziertes Symbol in der Schaltung
ist: die Pfade zwischen seinen Anschlüssen (Kontakte, Verbraucher, Quellen) und was sein
Betriebsmittel bewegt. Es ist eine Funktion vom platzierten Symbol zu seiner `Shape`,
`None` für ein Symbol, das es nicht kennt:

```rust
use openecraft_api::DeviceModel;
use openecraft_core::parts::FnKind;
use openecraft_core::simulation::{Drive, Path, Shape};

reg.device_model(DeviceModel::new("beacons", "Beacons of company X", |_, symbol, _| {
    let lamp = Shape::new(FnKind::Signal, vec![Path::Load { a: 0, b: 1 }], Drive::None);
    (symbol.sym == "x_beacon").then(|| Shape { power: Some(12.0), voltage: Some(24.0), ..lamp })
}));
```

Die Simulation fragt das zuletzt registrierte Modell zuerst, sodass ein Plugin ersetzen
kann, was ein eingebautes Modell aus einem Symbol macht (Plugin `simulation`: `contacts`,
`switches`, `protective_devices`, `loads`, `sources`, `passing_devices`). `power` (W) und
`voltage` (V) gelten, wo das Projekt keine Daten des Betriebsmittels hat. Das Kommando
`simulate`, die Prüfung *Simulationsszenarien*, die Berichte der Simulation und das
Werkzeug `simulation_step` bauen die Schaltung mit den Modellen aller aktivierten
Plugins.

## Externe Plugins

Ein externes Plugin ist ein Programm in beliebiger Sprache in einem eigenen Ordner:

```
my_plugin/
  plugin.json
  main.py
```

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "description": "What it does",
  "api": 1,
  "run": ["python3", "main.py"]
}
```

`plugin.json` kann auch `"graphics": false` sagen: Kein Eintrag des Plugins liest die Zeichnungen der Seiten, sofern er nichts anderes sagt (`graphics` von `describe`, unten).

Die Ordner, die Plugin-Ordner enthalten, werden in der Umgebungsvariable
`OPENECRAFT_PLUGINS` (getrennt wie `PATH`) für den Editor und die Kommandozeile
angegeben, oder mit `openecraft-cli --plugins <folder>`. Plugins, die Programme sind, gibt es im Browser
nicht, [WASM-Plugins](#wasm-plugins) schon.

### Installieren, aktualisieren und deinstallieren

`openecraft-cli plugin install` legt ein externes Plugin in den Ordner der installierten Plugins, den der Editor und
die Kommandozeile bei jedem Start laden:

```bash
openecraft-cli plugin install https://github.com/owner/repo/my_plugin
openecraft-cli plugin list --check true
openecraft-cli plugin update my_plugin
openecraft-cli plugin uninstall my_plugin
```

- **Quelle.** Ein Git-Repository (`https://`, `ssh://`, `git@host:…` oder ein Pfad auf diesem Rechner), ein Ordner oder
  ein ZIP-Archiv (`https://….zip` oder eine Datei). Ein Ordner des Repositorys folgt auf GitHub seinem Namen, sonst
  auf `.git/`; andernfalls nennen Sie ihn mit `--folder`. Für ein Repository muss git installiert sein.
- **Version.** Aus einem Repository wird das Tag der höchsten Version installiert (`v1.2.3` oder `1.2.3`, keine
  Vorabversionen wie `v2.0-beta`), ohne solche Tags der Standard-Branch; `--version <tag>` wählt ein Tag.
  `plugin update` nimmt das nächsthöhere, ohne Id für alle Plugins; `--check true` fragt nur nach. Ein Ordner oder
  Archiv gilt als neuer, wenn die `version` in seiner `plugin.json` abweicht.
- **Sicherheit.** Das Installieren startet nichts vom Plugin: Seine Dateien werden ohne Hooks und Submodule kopiert,
  und seine `plugin.json` wird gelesen. Sobald Sie ihm vertrauen ([Vertrauen](#vertrauen)), wird es geladen:
  Ein Programm läuft mit den Rechten des Benutzers, ein [WASM-Plugin](#wasm-plugins) in einer Sandbox. Eine Id, die nicht snake_case ist, ein Pfad, der die Quelle verlässt, ein
  symbolischer Link und eine Adresse mit Passwort werden abgelehnt. Ein KI-Agent (MCP) kann die installierten Plugins
  auflisten, aber nicht ändern.
- **Dateien.** Eine Aktualisierung ersetzt den ganzen Ordner des Plugins: Es darf dort keine eigenen Daten ablegen. Der
  Ordner ist `plugins` im Datenordner dieses Rechners (Windows: `%LOCALAPPDATA%\OpenECraft\data`) oder der in der
  Umgebungsvariable `OPENECRAFT_INSTALLED_PLUGINS`.

Die Werkzeuge heißen auch `plugin_install`, `plugin_list`, `plugin_update`, `plugin_uninstall` und `plugin_trust`.

Der Bereich Plugins des Editors tut dasselbe: Quelle eingeben und Installieren wählen, Nach Updates suchen zeigt für jede neuere Version eine Schaltfläche, und Deinstallieren entfernt ein Plugin. Ein eben installiertes Plugin startet mit Plugin laden oder beim nächsten Start; die Aktualisierung eines geladenen Plugins lädt die neue Version sofort.

### Vertrauen

Ein externes Plugin, das ein Programm ist, hat alle Ihre Rechte: Es kann alle Dateien lesen, ändern und versenden, auf die Sie
Zugriff haben. Die Befehlszeile lädt deshalb kein externes Plugin, bevor Sie gesagt haben, dass Sie ihm vertrauen. Bis dahin nennt ein
Hinweis das Plugin, und alles andere funktioniert wie gewohnt:

```bash
openecraft-cli plugin trust my_plugin
openecraft-cli plugin trust my_plugin --digest <digest>
openecraft-cli plugin trust my_plugin --digest <digest> --decline
```

Die erste Zeile zeigt das Plugin, ohne es zu starten: wen es als Autor nennt, woher es kam, die Befehlszeile, die es startet,
was es darf, den Schlüssel, der es signiert hat, und seinen Digest. Die zweite vertraut diesen Dateien, die dritte lehnt sie
ab; nach einem abgelehnten Plugin wird nicht erneut gefragt. Die Antwort lässt sich auf demselben Weg ändern.
Auch ein [WASM-Plugin](#wasm-plugins) braucht eine Antwort, startet aber kein Programm: Es läuft in einer Sandbox ohne Dateien und
Netzwerk, und die Frage zeigt, welche `capabilities` es angibt: das offene Projekt lesen, es auch ändern oder keines von beidem.

- **Die Antwort gilt für den Digest**, also für die Namen und Inhalte aller Dateien: Nach einer Aktualisierung oder jeder
  anderen Änderung fragt die Befehlszeile erneut.
- **`--plugins <folder>`** gilt als Antwort für diesen einen Befehl, passend für ein Plugin, das Sie entwickeln. Die Ordner von
  `OPENECRAFT_PLUGINS` und die installierten Plugins brauchen eine Antwort.
- **Wo sie steht:** in `trusted-plugins.json` im Datenordner dieses Rechners, nie in einem Projekt.
- **Ein KI-Agent (MCP)** kann weder antworten noch eine Datei in den Ordnern der Plugins oder die Datei der Antworten nennen,
  was immer `OPENECRAFT_MCP_ROOT` sagt. Einen Agenten, der auf diesem Rechner selbst Befehle ausführt, hält das nicht auf.

Der Editor fragt in einem Fenster, wenn er startet oder wenn Sie ein Plugin laden, mit denselben Angaben; seine Schaltflächen
nehmen erst nach einer Sekunde einen Klick an. Die Antworten stehen in derselben Datei: Ein Plugin, dem Sie im Editor
vertrauen, läuft auch auf der Befehlszeile. Der Bereich Plugins führt die nicht gestarteten Plugins auf: **Antworten…** öffnet
die Frage erneut, auch nach einem Nein, und **Nicht mehr vertrauen** nimmt ein geladenes Plugin heraus. Der KI-Assistent und
andere mit dem Editor verbundene Agenten können die Frage weder beantworten noch öffnen.

### API-Versionen

`api` in `plugin.json` ist die niedrigste API-Version, mit der das Plugin läuft, `api_max` (optional) die höchste, die es
unterstützt: `"api": 1, "api_max": 2`. Ein Host außerhalb des Bereichs lehnt das Plugin beim Installieren, Aktualisieren
und Laden ab, mit einer Meldung, die den Bereich nennt; die vor einer Aktualisierung installierte Version bleibt. Ohne
`api_max` lädt es jede spätere Version.

| API-Version | Änderungen |
| --- | --- |
| 2 | Reihenfolge, Ebenen und Blöcke der Klemmen und Stifte stehen an ihren Symbolen statt in `strips[].order`, `strips[].levels` und `plugs[].order`; die Zeilen von `plugs` haben `mate`. Ein Projekt, mit dem ein für API 1 geschriebenes Plugin antwortet, wird umgewandelt. |
| 1 | Die erste Version |

Ergänzungen, die für ein bestehendes Plugin nichts ändern, erhöhen die Version nicht; sie sind bei den Daten beschrieben, die sie betreffen.

### Signaturen

`author` in `plugin.json` nennt, wer das Plugin gemacht hat; das ist nur eine Behauptung. Eine Signatur zeigt, dass die
Dateien die sind, die der Besitzer eines Schlüssels signiert hat:

```bash
openecraft-cli plugin key company.key
openecraft-cli plugin sign my_plugin --key company.key
```

`plugin key` schreibt einen neuen geheimen Schlüssel in die Datei und antwortet mit dem öffentlichen Schlüssel. Halten Sie
den geheimen Schlüssel aus dem Plugin und jedem Repository heraus. `plugin sign` schreibt `plugin.sig.json` in den Ordner
des Plugins: eine Ed25519-Signatur über die Namen und Inhalte aller seiner Dateien. Signieren Sie zuletzt, nach jeder
Änderung. In einem Git-Repository wird der letzte Commit signiert, denn er wird installiert: Committen Sie die Änderungen,
signieren Sie, committen Sie dann `plugin.sig.json` und setzen Sie das Versions-Tag. Eine Arbeitskopie mit anderen
Zeilenenden oder ignorierten Dateien passt selbst nicht zu dieser Signatur.

Ein Plugin, dessen Dateien nicht zu seiner Signatur passen, wird nicht geladen, und ein signiertes Plugin, dessen Dateien
sich ändern, während es geladen ist, hält an, bis es erneut geladen wird; es darf also nicht in seinen eigenen Ordner
schreiben. Symbolische Links können nicht signiert werden. Eine Signatur allein macht ein Plugin nicht vertrauenswürdig. Ein KI-Agent
(MCP) kann weder Schlüssel erzeugen noch signieren.

Der erste Eintrag von `run`, auch bei einem SPS-Gateway, ist das Programm. Als relativer Pfad (`bin/tool`) muss es eine
Datei im Ordner des Plugins sein, sonst wird das Plugin nicht geladen; `..` führt nicht hinaus. Ein bloßer Name
(`python3`) wird in `PATH` gesucht, und ein absoluter Pfad gilt, wie er ist: Beide liegen außerhalb des Plugins, seine
Signatur sagt also nichts über sie. `plugin sign` lehnt eine Befehlszeile mit einem relativen Pfad ab, der `..` enthält.

### Plugins einer Firma

Eine Firma wählt Plugins für alle ihre Rechner in der Datei `plugins.json` neben der Einstellungsdatei, die
`OPENECRAFT_COMPANY_SETTINGS` nennt. Sie werden installiert und starten ohne Frage:

```json
{
  "plugins": [
    { "id": "house_rules", "source": "https://github.com/acme/openecraft-plugins", "folder": "house_rules", "version": "1.4" },
    { "id": "sap_export", "source": "plugins/sap_export", "digest": "<digest>" }
  ],
  "keys": [{ "name": "ACME", "key": "<public key>" }]
}
```

- **`digest`** nennt genau diese Dateien; `plugin trust <id>` zeigt den Digest eines installierten Plugins. Ohne ihn braucht ein
  Eintrag die genaue `version` seiner `plugin.json` und die Signatur mit einem der `keys`. Aus einem Repository wird der Tag
  dieser Version (`1.4` oder `v1.4`) installiert.
- **`source`** ist, was `plugin install` annimmt, oder ein Pfad ab dem Ordner der Datei. Ohne sie darf das Plugin starten, wird
  aber nicht von selbst installiert.
- **Die Firma entscheidet:** Eine andere Version eines hier genannten Plugins wird abgelehnt, auch eine signierte, und die Antwort
  des Benutzers zählt dafür nicht. Ein mit einem der `keys` signiertes Plugin startet auf jedem Rechner, auch ungenannt.
  Dasselbe gilt für ein WASM-Plugin aus einer ZIP-Datei, auch für ein aus einer früheren Sitzung behaltenes:
  Wird sein Schlüssel zurückgezogen oder nennt die Firma es nicht mehr, fragt es beim nächsten Start und läuft nicht, bevor Sie Ja sagen.
- **Wann installiert wird:** der Editor tut es nach seinem Start neben dem Fenster, die Befehlszeile vor einem Befehl, der Plugins
  verwendet. Ein Plugin, das nicht in einer Minute geholt werden kann, ergibt einen Hinweis; das Installierte bleibt.
- **Wenn die Datei nicht lesbar ist** (der Ordner fehlt oder ein Eintrag ist falsch), zählt nichts daraus: Ein Hinweis sagt es, und
  nach ihren Plugins wird wie nach anderen gefragt.
- **Wer sie ändern darf,** entscheiden die Rechte am Ordner: Wer die Datei schreiben kann, kann auf jedem Rechner Programme
  starten. KI-Agenten (MCP) können sie nicht nennen, und ein Projekt kann solche Einträge nicht enthalten.

### Protokoll

Für jede Anfrage startet OpenECraft das Programm (`run`, im Plugin-Ordner), schreibt ein
JSON-Objekt auf dessen stdin und liest ein JSON-Objekt von dessen stdout, beide in UTF-8
(`LC_MESSAGES` enthält die Sprache des Editors, etwa `de`; Python wird mit `PYTHONUTF8=1` und `PYTHONIOENCODING=utf-8` gestartet; wo `python3`
nicht installiert ist, wie unter Windows, wird stattdessen `python` gestartet). Jede
Anfrage hat `"api": 2`, eine `method` und `lang`, den Code der Sprache, in der der Host seine Texte schreibt (`en`, `de`, `fr`, …), für Texte, die ein Plugin in der Sprache des Benutzers schreibt. Eine Antwort `{"error": "message"}` (oder ein
Exit-Code ungleich null, mit der Meldung auf stderr) ist ein Fehler. Eine Fehlerantwort kann die Art des Fehlers mit einem optionalen `code` nennen, einem der Codes der [Kommandozeile](command-line.md#fehlercodes-und-die-protokolldatei) (`{"error": "No pump P9", "code": "not_found"}`); der Host gibt ihn an die Kommandozeile, den MCP-Server und den Editor weiter, ein unbekannter oder fehlender Code ist `failed`. Ein Rust-Plugin nennt ihn mit `openecraft_api::coded(ErrorKind::NotFound, message)`, ein Frontend liest ihn mit `openecraft_api::kind_of`; `API_VERSION` bleibt gleich. `project` ist das
Projekt wie in einer `.oec`-Datei. Ein Programm, das nach 5 Minuten nicht geantwortet
hat, wird beendet und die Anfrage schlägt fehl. Ein Programm läuft mit den Rechten des
Benutzers, ein [WASM-Plugin](#wasm-plugins) in einer Sandbox: Laden Sie nur Plugin-Ordner, denen Sie vertrauen.

Anfragen enthalten außerdem `project_features`, ein Array, das die Modellunterstützung
des laufenden Hosts bekannt gibt (`PROJECT_FEATURES` in `openecraft-api`); jedes Merkmal
ist mit den Daten beschrieben, die es betrifft, zum Beispiel `directional_pin_contacts`,
`explicit_wire_junctions`, `directed_junction_paths`, `fluid_port_roles`,
`wire_hide_labels` und `scoped_connections`; mit `simulation_scenarios` hält das Projekt die Szenarien der
Simulation (`simulation.scenarios`). Importer können Merkmale verlangen, bevor
sie ein geändertes Projekt zurückgeben; die Verwendung einer getrennten aktualisierten
CLI gibt einem älteren Editor diese Merkmale nicht.

| Anfrage | Antwort |
| --- | --- |
| `{"method": "describe"}` | `{"commands": [{"name", "help", "params": [{"name", "kind", "required", "help"}], "effect", "needs_project", "graphics", "right"}], "checks": [{"name", "title", "explanation", "scope", "pages", "reads": ["…"], "graphics", "trade"}], "reports": [{"name", "title", "keywords": ["…"], "reads": ["…"], "graphics"}], "exporters": [{"name", "title", "extension", "params", "accepts", "own_languages", "graphics"}], "importers": [{"name", "title", "extensions": ["…"], "params", "notes"}], "mergers": [{"name", "title", "extensions": ["…"], "params"}], "letter_schemes": [{"name", "title", "description", "codes": {"<class>": "QA\|FC"}, "classes": {"<class>": "<title>"}, "one_letter"}], "numbering_schemes": [{"name", "title", "description", "kind": "symbol", "segments": [{"key", "name", "step"}]}], "views": [{"name", "title", "root": "device", "filter", "levels": [{"by"}], "leaf", "sorts": [{"format", "descending"}], "columns": [{"header", "format", "width"}], "inputs": [{"name", "label", "of": ["…"]}]}], "prompts": [{"name", "title", "help", "params", "graphics"}], "device_models": [{"name", "title", "symbols": ["…"], "kind", "drive", "latching", "paths": [{"type", "a", "b"}], "power", "voltage"}], "ribbon": [{"command", "title", "group"}], "panes": [{"name", "title", "help"}], "symbols": [<user symbol>], "events": ["changed", {"event": "changed", "areas": ["…"], "kinds": ["…"], "objects": ["…"], "interval", "edits", "own"}], "report_source", "report_steps": [{"name", "title", "reads": ["…"]}], "translators": [{"name", "title", "help"}], "gallery": [{"key", "name", "description", "class", "format"}], "record_kinds": [{"name", "title", "version", "fields": {"<name>": {"title", "type", "merge"}}}], "operations": [{"name", "title", "help", "params", "effect", "graphics", "right", "changes": ["…"]}], "property_editors": [{"name", "title", "keys": ["…"], "dialog", "graphics"}], "before_removal": [{"name", "title", "kinds": ["…"], "graphics"}], "plc_gateways": [{"name", "title", "run": ["…"], "params"}]}` (`report_source`: das Plugin beantwortet `list_reports`; `report_steps`: Code-Schritte von Auswertungsdefinitionen, beantwortet von `report_step`; ein Host, der sie nicht kennt, übergeht sie) (alle Listen optional, `params` von Exportern und `keywords` von Berichten und `scope` von Prüfungen ebenfalls: `"local"`, wenn die Befunde nur von den abgefragten Objekten und ihren Nachbarn abhängen, `"global"` (Standard), wenn sie vom ganzen Projekt abhängen, etwa bei doppelten Namen; ein Host, der `scope` nicht kennt, ignoriert es; `explanation` einer Prüfung sagt, was ihre Meldungen bedeuten und wie man sie behebt, gezeigt mit jeder Meldung im Bereich Meldungen und ausgegeben von den Werkzeugen `check` und `list_checks`; `notes` eines Importers ist `true`, wenn das Plugin `import_notes` beantwortet; Schemata von Kennbuchstaben und Ansichten sind nur Daten, es folgt keine Anfrage; `graphics` eines Befehls, einer Prüfung, eines Berichts, eines Exporters oder eines Prompts ist `false` für einen, der keine Zeichnung liest, siehe unten; eine Ansicht, die der Host nicht auswerten kann, etwa mit einem fehlerhaften Format, weist das Plugin ab) |
| `{"method": "command", "name", "params": {…}, "project": {…}}` | `{"result": <any JSON>, "project": {…}}` – `project` nur, wenn der Befehl es geändert hat |
| `{"method": "check", "name", "project"}` | `{"issues": [{"severity": "error" \| "warning" \| "info", "message", "page": <page index>, "item": <item id>, "objects": [<id>, …], "parts": ["<part number>", …], "discriminator", "fix": {"title", "command", "args"}}]}` – `page` / `item` / `objects` / `parts` / `discriminator` / `fix` optional; `page` allein zeigt auf die Seite, eine Seite, die das Projekt nicht hat, auf nichts. `objects` nennt weitere Objekte der Meldung und `discriminator` unterscheidet Meldungen zu denselben Objekten: Beide bilden ihren Schlüssel, an dem eine akzeptierte Meldung wiedererkannt wird (ohne `discriminator` unterscheidet sie der Text). `parts` gibt die Nummern der Projektartikel an, um die es geht: Der Artikelbaum markiert sie, und ein Klick auf eine Meldung ohne Seite öffnet den ersten. `fix` bietet eine Schnellkorrektur an: den Befehl `command` der Plugins mit seinen `args`, im Bereich Meldungen als `title` angeboten und vom Werkzeug `check` ausgegeben. Eine Prüfung, die in `describe` `"pages": true` angibt, ist lokal und wird bei einem Lauf über einige Seiten in einer Anfrage mit `"pages": [<page index>, …]` gefragt: Sie antwortet mit den Meldungen auf diesen Seiten (der Host behält nur diese) |
| `{"method": "report", "name", "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page": <page index>, "item": <item id>}]}` – `targets` optional, eines je Zeile (`null`: keines): wohin die Zeile führt, ein Link auf der Auswertungsseite und im PDF; `item` optional, eine Seite, die das Projekt nicht hat, führt nirgendwohin |
| `{"method": "list_reports", "project"}` | `{"reports": [{"name", "title", "keywords": ["…"], "reads": ["…"]}]}` – nur bei einem Plugin mit `"report_source": true` angefragt: die Berichte, die es für dieses Projekt anbietet, jeder wie ein fester mit `report` ausgeführt; ein Name, den ein fester Bericht schon hat, oder einer, der nicht snake_case ist, entfällt, und ein Fehler liefert keine |
| `{"method": "report_step", "name", "headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths": [1.0], "sum_rows": 1, "not_summed": [<column>], "tag_columns": [<column>], "device_link_columns": [<column>], "project"}` | `{"headers": ["…"], "rows": [["…"]], "targets": [{"page", "item"}], "widths", "sum_rows", "not_summed", "tag_columns", "device_link_columns"}` – nur bei einem Plugin mit `report_steps` angefragt: die Tabelle einer Auswertungsdefinition, die den Schritt nennt, übersetzte Überschriften, `targets` eines je Zeile (`null`: keines); die Antwort ist die angezeigte Tabelle, gelesen wie die Antwort auf `report`; `widths` (relative Spaltenbreiten), `sum_rows` (wie viele der letzten Zeilen Summen sind, keine Daten), `not_summed` (Spalten, deren Wert dort keine Summe ist), `tag_columns` (Spalten mit Betriebsmittelkennzeichen) und `device_link_columns` (Spalten, deren Kennzeichen zu ihren Betriebsmitteln verweisen) sind optional: Fehlen sie, gelten die der Anfrage weiter, wenn die Überschriften gleich sind |
| `{"method": "pane", "name", "project"}` | wie `report`: die Tabelle, die das Fenster zeigt |
| `{"method": "event", "event": "changed", "revision", "pages", "enclosures", "areas", "everything", "steps": [{"seq", "kind", "origin", "command"}], "objects": {"<change>": {"<object>": [<id>, …]}}}` | `{"commands": [{"command", "args"}]}` eines Plugins mit `edits`, sonst beliebige Antwort; ein `error` wird angezeigt, die Änderung bleibt |
| `{"method": "events", "event": "changed", "since", "events": [{"revision", "pages", "enclosures", "areas", "everything", "steps", "objects"}]}` | beliebige Antwort; ein `error` kommt mit dem nächsten Ereignis, und die Ereignisse werden mit der nächsten Anfrage erneut gesendet |
| `{"method": "before_removal", "name", "removed": {"<object>": [<id>, …]}, "project"}` | `{"refuse": "…"}`, wenn die Objekte nicht gelöscht werden dürfen, sonst etwas anderes |
| `{"method": "property_choices", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"choices": [{"value", "title"}]}`: die Werte zur Auswahl; `title` wird statt des Wertes angezeigt |
| `{"method": "property_form", "name", "objects": ["device:-K1"], "key", "value", "project"}` | `{"title", "fields": […]}`: der Dialog eines Editors mit `"dialog": true`; `fields` wie `params` eines Befehls |
| `{"method": "property_value", "name", "objects": ["device:-K1"], "key", "value", "project", "fields": {…}}` | `{"value": "…"}`: der Wert, den die ausgefüllten `fields` des Dialogs ergeben; ein Fehler bleibt im Dialog stehen |
| `{"method": "apply", "name", "params": {…}, "project"}` | `{"records": [{"id", "kind", "fields": {…}}], "deleted_records": [<id>, …], "project": {…}, "result": <any JSON>}` – Änderungen an Datensätzen seiner Arten und, wenn es mehr geändert hat, das Projekt; alles optional |
| `{"method": "export", "name", "params": {…}, "project"}` | `{"content": "file content", "changed": [{"from", "to"}], "left_out": ["…"]}` (Text; `changed` optional: die Namen, die das Plugin geändert hat, weil das Ziel sie nicht annimmt, wie es `accepts` von `describe` angibt (`{"extra": "_", "replacement": "_", "unicode", "max_len", "no_leading_digit", "collapse"}`); die Frontends zeigen sie an; `params` enthält, was das Frontend übergeben hat: nach Konvention `page`, der Name einer Seite, und `file`, der Dateiname; `charset`, die Zeichen eines Exportprofils, an einen Exporter mit `accepts`; `languages` an einen Exporter mit `own_languages`: er übersetzt selbst, daher kommt das Projekt, wenn hier Sprachen stehen, so wie es geschrieben ist und nicht in der Sprache des Exports; `left_out` (optional) sagt in Sätzen, was der Datei fehlt, was die Frontends ebenfalls anzeigen) |
| `{"method": "import", "name", "params": {…}, "data": "<base64>"}` | `{"project": {…}, "left_out": ["…"]}` – `data` ist der Inhalt der Datei, base64-kodiert; `left_out` (optional) sagt in Sätzen, was die Datei enthält und das Projekt nicht; ein Element einer Seite (oder eine Seite), das sich nicht lesen lässt, wird ausgelassen und ebenfalls dort genannt, ein Projekt, das sich ohne seine Seiten nicht lesen lässt, wird abgelehnt |
| `{"method": "import_notes", "name", "data": "<base64>"}` | `{"notes": ["…"]}` – nur bei einem Importer, der mit `"notes": true` beschrieben ist: was über die Datei zu wissen ist, bevor sie importiert wird, in Sätzen; auf einen Satz können Zeilen mit Einzelheiten folgen (nach `\n`), die der Editor darunter auflistet |
| `{"method": "merge", "name", "params": {…}, "data": "<base64>"}` | `{"system": "…", "records": [{"kind": "device", "foreign": "…", "key": "…", "fields": {"description": "…", "part": "…"}, "source": {"<column>": "…"}}], "left_out": ["…"]}` – nur an einen Merger gestellt, der unter `mergers` steht; `source` (optional): die Spalten des Datensatzes, wie die Datei sie nennt, von einem Importschema gelesen; `left_out` (optional) wie bei `import`; ein Datensatz, dessen `kind` nicht `device` ist, wird als mehrdeutig gelistet und nicht importiert |
| `{"method": "prompt", "name", "params": {…}, "project"}` | `{"text": "die Anfrage für das Modell"}` – nur für einen Prompt von `describe` |
| `{"method": "translate", "name", "lines": ["…"], "source", "target"}` | `{"translations": ["…", null]}` – nur für einen Übersetzer von `describe`: eine Übersetzung je Zeile, in der Reihenfolge von `lines` (`null`: keine); die Anfrage enthält die Zeilen und die Sprachcodes, nie das Projekt |

Eine Menüband-Schaltfläche von `ribbon` ist Daten: der `command` des Plugins, den sie startet
(einer, den das Plugin beschreibt, sonst wird das Plugin nicht geladen), ihr `title`
(Standard: der Name des Befehls) und ihre `group` (Standard: der Name des Plugins). Der Editor
zeigt die Schaltflächen auf der Registerkarte Plugins des Menübands; `plugins` listet sie
auf. Es folgt keine Anfrage.

Ein Fenster von `panes` ist eine Tabelle des geöffneten Projekts: sein `name`, `title`
(Standard: der Name) und `help` (was es zeigt). Der Editor zeigt es unter Ansicht › Fenster ›
Plugin-Fenster und fragt es nach jeder Änderung des Projekts erneut an (`pane`, beantwortet wie
`report`); `plugin_pane` liest es auf der Befehlszeile und im MCP. Ein eingebautes Plugin fügt
eines mit `reg.pane(name, title, help, |prj| …)` hinzu.

Ein Symbol von `symbols` ist ein Benutzersymbol, wie eine Projektdatei es speichert
(`UserSymbol`: `key`, `name`, `library`, `letter`, `prims`, …); sein Schlüssel beginnt mit
`user:`, und kein anderes Plugin hat ihn. Ein Befehl, der es als `symbol` nennt
(`place_symbol`), legt die Definition im selben Schritt in die Bibliothek des Projekts, und
Plugin-Symbole hinzufügen auf der Registerkarte Plugins fügt alle hinzu, sodass das Projekt sie
ohne das Plugin zeichnet. Das Projekt behält seine Definition: Weder eine spätere Version des
Plugins noch ein Symbol des Plugins unter einem Schlüssel, den das Projekt hat, ersetzt sie;
verwenden Sie deshalb eigene Schlüssel (`user:<plugin>_…`). `plugins` listet ihre Schlüssel.
Ein eingebautes Plugin fügt eines mit `reg.symbol(…)` hinzu.

Ein Ereignis von `events` meldet dem Plugin, dass sich das Projekt geändert hat: `changed` ist
bisher das einzige (ein anderer Name lässt das Plugin nicht laden). Es kommt, nachdem die
Änderung übernommen ist, eines für einen Schritt, einen Stapel oder ein Rückgängigmachen, aus
dem Editor, der Befehlszeile und MCP gleichermaßen, und ein geöffnetes Projekt ist keine
Änderung. Es nennt, was sich geändert hat, nie die Werte: die verborgenen IDs der `pages` und
`enclosures`, die anderen `areas` (`pages`, `layout` oder ein Feld des Projekts) oder
`everything`. Es trägt kein Projekt, damit ein Ereignis wenig kostet; das Plugin liest das
Projekt mit seinem nächsten Befehl. Ein Fehler, den das Plugin antwortet, wird angezeigt, und
die Änderung bleibt. Der Editor wartet nicht auf das Plugin: Was sich ändert, während es läuft,
ist danach ein Ereignis. Die Befehlszeile und MCP warten. Ein Programm, das ein Ereignis nach
30 Sekunden nicht beantwortet hat, wird beendet. Ein eingebautes Plugin fügt einen Handler mit
`reg.on_change(name, |prj, event| …)` hinzu, der das Projekt liest und es nicht ändern kann.

Ein Eintrag von `events` kann auch ein Objekt sein, `{"event": "changed", "areas": ["layout"]}`:
Das Plugin erfährt dann nur von diesen Bereichen, `pages` (die IDs der Seiten und die Liste der
Seiten), `layout` (die IDs der Gehäuse und der Aufbau) oder dem Namen eines Felds (`devices`,
`parts`, `structures` …), und bekommt kein Ereignis für eine Änderung ohne sie; ein Ereignis von
`everything` kommt zu jedem Plugin. `steps` listet die Schritte des Protokolls, die die Änderung
gemacht haben, die ältesten zuerst: `kind` (`do`, `undo` oder `redo`), `origin` (`editor`, `cli`,
`mcp`, `plugin` oder `import`) und `command` (leer für eine Bearbeitung im Editor). Ein
eingebautes Plugin abonniert mit `reg.on_change_of(name, Subscription::areas(&["layout"]), |prj, event| …)`. Ein Host
davor kennt die Objektform nicht und weist das ganze `describe` ab: ein Plugin, das sie nutzt,
gibt `"api": 2` in `plugin.json` an, damit ein Host vor API 2 meldet, dass es ein neueres
OpenECraft braucht. Ein Host davor sendet keine `steps`; `API_VERSION` bleibt gleich.

`objects` enthält die IDs der Objekte nach Art der Änderung, `created`, `changed`, `moved` (ein
Symbol an eine andere Stelle seiner Seite gesetzt oder ein Objekt auf eine andere Seite
verschoben) oder `deleted`, und nach Art des Objekts: `page`, `symbol`, `wire`, `text`, `shape`,
`dimension`, `image`, `ref_drawing`, `conn_def`, `cable_def`, `junction`, `structure_box`,
`macro_box`, `region`, `device` oder `record`. Ein Stapel von 1.000 Verschiebungen ist ein Ereignis mit
1.000 IDs. Haben die Schritte Objekte geändert, die sie nicht nennen (das Zusammenführen eines
gemeinsamen Projekts, eine umbenannte Ebene der Struktur), sagt das Ereignis `everything`.
`kinds` und `objects` eines Eintrags von `events` abonnieren diese Arten der Änderung und des
Objekts (jeweils leer für alle): Das Plugin erfährt nur von ihren IDs und von den `areas`, die
es daneben nennt; ein falsch geschriebener Name weist das Plugin ab. Ohne `kinds` und `objects`
behält das Ereignis alle seine `objects`. Ein eingebautes Plugin abonniert mit
`reg.on_change_of(name, Subscription::objects(&["moved"], &["symbol"]), |prj, event| …)`. Die
Objekte einer erstellten oder gelöschten Seite stehen mit ihr in der Liste.

Ein Eintrag von `events` mit `"interval": 2` (Sekunden, 1 bis 3.600) sammelt die Ereignisse: Das
Plugin bekommt höchstens einmal in dieser Zeit eine Anfrage `events` mit den Ereignissen in ihrer
Reihenfolge. Zehn schnelle Änderungen sind eine Anfrage mit zehn Ereignissen. Jeder Schritt hat
`seq`, seine Nummer im Protokoll; `since` ist der letzte Schritt, den das Plugin zuvor bekam. Eine
Anfrage, die scheitert, wird mit den nächsten Ereignissen und demselben `since` erneut gesendet,
so dass keines verloren geht; ihr Fehler wird mit dem nächsten Ereignis gezeigt. Mehr als 200
wartende Ereignisse (die Schritte, die das Protokoll behält) werden eines von `everything`. Wird
das Plugin entladen oder endet das Programm, wird das Gesammelte sofort gesendet. Ein Host davor
übergeht `interval` und sendet Anfragen `event`.

Ein Eintrag von `events` mit `"edits": true` lässt das Plugin ein `event` mit Änderungen beantworten:
`{"commands": [{"command": "set_page", "args": {…}}]}`, die Schritte von `batch`, gespeicherte Skripte
eingeschlossen. Sie laufen nach der Änderung als ein Rückgängig-Schritt mit der Herkunft `plugin`, auf dem
Projekt, wie es dann ist; ihre `steps` nennen die Ursache `cause`: das `plugin` und die `seq` des
beantworteten Schritts (bei einem Schritt eines gespeicherten Skripts ist das `plugin` dessen Befehl
`script_<name>`, mit der `seq` 0, wenn es aufgerufen wurde). Ohne `edits` hat eine Antwort keine Wirkung. Die Befehle laufen nicht, wenn das
Ereignis nur rückgängig gemachte oder wiederholte Schritte oder die Änderungen eines anderen Benutzers
oder Programms enthält (die dessen eigenes Plugin beantwortet), und nicht, wenn inzwischen etwas rückgängig gemacht wurde. Der Editor
wartet damit, bis ein Ziehen endet. Für sie gelten die Rechte des Benutzers und die Grenzen eines gespeicherten
Skripts; schlägt einer fehl, wird die ganze Antwort zurückgenommen und der Fehler angezeigt. Von Schritten, die es so
gemacht hat, erfährt das Plugin nur, wenn der Eintrag `"own": true` angibt; nach acht Antworten
aufeinander werden die Plugins mit einer Meldung angehalten. `edits` und `interval` schließen einander aus. Ein
eingebautes Plugin fügt einen solchen Handler mit
`reg.on_change_edit(name, Subscription::default(), |prj, event| Ok(vec![…]))` hinzu. Ein Host davor
übergeht `edits` und `own`.

Parameterarten: `str`, `int`, `num`, `bool`, `ids` (Liste von Element-IDs), `points`
(Liste von `[x, y]` in mm), `object` (JSON-Objekt), `list` (JSON-Array; ein Host davor kennt es
nicht). `required` ist standardmäßig `true`. Ein Parameter kann außerdem
`values` (die feste Menge, die ein Text annehmen darf), `minimum` und `maximum`
(einer Zahl) und einen `default` angeben; der Host prüft sie und zeigt sie im
JSON-Schema des Werkzeugs (`enum`, `minimum`, `maximum`, `default`). `file` sagt, ob ein
`str`-Parameter eine Datei oder einen Ordner nennt: Der MCP-Server hält eine solche Datei
in `OPENECRAFT_MCP_ROOT` und liest einen relativen Pfad von dort aus. Ohne `file` richtet
er sich nach dem Namen des Parameters (`path`, `output`, `folder`, `target`, `base`,
`template`, …); geben Sie also `"file": true` für eine Datei unter einem anderen Namen an
und `"file": false` für einen Text, der nur so heißt. Ein Host davor ignoriert `file`.

Eine Zahl außerhalb des Bereichs einer 32-Bit-Gleitkommazahl (etwa ±3.4e38) wird in jeder Tiefe
eines Parameters abgelehnt: Die meisten Felder eines Projekts könnten sie nicht aufnehmen. Ebenso,
auch in jeder Tiefe, eine unsinnig große Zahl unter einem Namen, der sagt, was sie misst: über
1.000.000 bei `count`, `columns` und `rows`, über 1.000.000.000 bei `start` und `step`, jenseits von
±10.000.000 bei Größen und Abständen (`width`, `length`, `distance`, …) und jenseits von
±10.000.000.000 bei Positionen (`x`, `y`, `z`, `points`, …). Für einen Zahlenparameter, der ein
`maximum` angibt, gilt nur dieses.

Ein Gerätemodell aus `device_models` besteht aus Daten: den `symbols` (Schlüssel), für
die es steht, der `kind` der Funktion wie in den Artikeln (`Coil`, `Signal`, `No`, …),
dem `drive` (`none`, `hand`, `sensor`, `overload`, `protection` oder `coil`: seine
Verbraucher sind die Spule, die das Betriebsmittel bewegt), `latching` für ein von Hand
betätigtes Betriebsmittel, das bleibt, wohin es gestellt wurde, und den `paths` zwischen
Anschlüssen, jeweils über Index oder Bezeichnung angegeben:
`{"type": "pole", "a": "13", "b": "14", "closes": true}` (ein Kontakt, geschlossen,
solange das Betriebsmittel ein ist, mit `"closes": false`, solange es aus ist),
`{"type": "link", "a", "b"}` (immer leitend), `{"type": "load", "a", "b"}`,
`{"type": "source", "plus", "minus"}` und `{"type": "diode", "anode", "cathode"}` (nur
von der Anode zur Kathode leitend). `power` (W) und `voltage` (V) gelten, wo das
Projekt keine Daten des Betriebsmittels hat. Ein Symbol, dessen Anschlüsse das Modell
nicht findet, bleibt den anderen Modellen überlassen; es folgt keine Anfrage.

Ein Befehl, der mit einem Fehler antwortet, lässt das Projekt unverändert, auch im
Editor und im MCP-Server.

Die Strukturkennzeichen stehen in `project.structures` in der Textform (`entries` je Aspekt, wie in einer Strukturvorlage), ohne die versteckten IDs ihrer Ebenen. Der Host überträgt die IDs auf das Projekt, mit dem ein Befehl antwortet, nach Aspekt und Kennzeichen; ein Projekt mit `segments`-Zeilen funktioniert ebenfalls. Ein Eintrag kann einen `sort_key` haben, den manuellen Platz des Kennzeichens unter denen seiner Ebene (`move_structure`): optional, Base-62-Zeichen (`0-9A-Za-z`), die nicht auf `0` enden, verglichen in einfacher Byte-Reihenfolge (`"10"` kommt vor `"2"`); Kennzeichen mit Schlüssel kommen vor denen ohne, die nach Text folgen, und eine Ebene mit einem Schlüssel, der diese Regeln verletzt, erhält bei ihrer nächsten Verschiebung neue Schlüssel. Ein Plugin, das die Schlüssel weglässt, behält die Reihenfolge des Hosts. Ein Eintrag kann auch ein `supplement` haben, das Zusatzfeld neben der Beschreibung; fehlt es oder ist es leer, bleibt es, wie der Host es hat. Dasselbe gilt für die Codes eines Seitenaspekts (`page_aspects[].entries[]`). `API_VERSION` bleibt gleich.

Betriebsmittel und Kabel sind in dem Projekt, das ein Plugin bekommt, durch ihre Kennzeichen benannt: Ein Symbol, eine Leitung, eine Verbindungs- oder Kabeldefinition, ein Gehäuse, ein Aufbauteil, ein Kabelbaumende, ein Kabelzubehör oder eine Nebentabelle hält das Kennzeichen seines Betriebsmittels oder Kabels (ein Anschluss `tag:pin`), und die Tabellen `devices`, `strips`, `plugs` und `plc_cards`, die Verlegungen der Trassen und die Fluidverbindungen sind nach Kennzeichen geschlüsselt. Die ID-Form, in der Projektdateien sie seit dem Format 2026.12.27 speichern (`{"id": 17}`, `~17`), erreicht nie ein Plugin; die versteckten IDs bleiben in `device_ids`. Der Host bindet die Texte des Projekts, mit dem ein Befehl antwortet, an die Betriebsmittel und Kabel dieser Kennzeichen. `API_VERSION` bleibt gleich.

Die Nummer einer Verbindung steht an ihren Verbindungsdefinitionspunkten, `conn_defs[].number` (und `fixed`), der Quelle. Für früher geschriebene Plugins setzt der Host sie im gesendeten Projekt auch an jede Leitung der Verbindung, `wires[].number` (und `number_fixed: true`, wo sie von Hand gesetzt ist): ein Spiegel, der nicht mit dem Projekt gespeichert wird. Eine Leitungsnummer, die ein Befehl so zurückgibt, wie er sie bekam, ändert nichts; eine geänderte wird die Nummer ihrer Verbindung, gleich an welcher ihrer Leitungen sie steht (von mehreren geänderten Leitungen einer Verbindung die letzte); eine leere nimmt keine Nummer weg. `API_VERSION` bleibt gleich.

Die Reihenfolge der Klemmen einer Klemmleiste und der Stifte eines Steckers steht an ihren Symbolen, `pages[].symbols[].sort_key` (Roadmap 2.21): ein Schlüssel wie die von `structures`; ein Symbol ohne Schlüssel reiht sich nach seiner Bezeichnung zwischen die mit Schlüssel ein. `strips[].order` und `plugs[].order` gibt es nicht mehr; ein Projekt, mit dem ein für API 1 geschriebenes Plugin antwortet, bekommt sie in Schlüssel umgewandelt. `API_VERSION` ist ab dieser Änderung 2. Die Etage einer Klemme eines Mehrstockklemmenblocks ist `pages[].symbols[].level` (2 bis 9; fehlt: 1), und `block` die versteckte ID der Klemme, auf deren Block sie steht (fehlt: keiner); `strips[].levels` gibt es ebenfalls nicht mehr und wird auf dieselbe Weise in Etagen und Blöcke umgewandelt.

Auswertungsblöcke (Roadmap 2.33): `report_blocks[].id` ist die verborgene ID eines Blocks und `pages[].report.block_id` der Block, zu dem eine Seite gehört; `pages[].report.block` enthält weiter den Namen dieses Blocks. Ein Plugin, das nur die Namen kennt, funktioniert weiter: In dem Projekt, mit dem es antwortet, geht ein `block`, den es auf den Namen eines anderen Blocks geändert (oder geleert) hat, vor `block_id`, und ein Block ohne `id` ist der dieses Namens im gesendeten Projekt. `API_VERSION` bleibt 2.

Die Brücken einer Klemmleiste sind Verbindungen zwischen ihren Klemmen, `strips[].links` (Roadmap 2.21): jede hat die Enden `a` und `b` (`symbol`, die ID des Symbols der Klemme, und `point`, die ID ihres Anschlusspunkts, weggelassen für die ganze Klemme) und `kind` (`PlugIn`, `Saddle`, `Wire` oder `Busbar`, weggelassen für `PlugIn`). Durch Verbindungen verbundene Klemmen sind eine Brücke; die Nummer, die `get_strip` zeigt, wird in der Reihenfolge der Leiste 1 … n gezählt und nicht gespeichert. `strips[].jumpers` und `strips[].jumper_kinds` (Brücken nach Nummer) werden aus älteren Projekten und aus der Antwort eines Plugins gelesen und in Verbindungen umgewandelt. `API_VERSION` bleibt 2.

Eine Revision hält das ganze Projekt ihrer Freigabe in `revisions[].project` (ohne Revisionen und Kommentierung), und ein von Hand gehaltener Stand des Projekts ist eine Revision mit dem `state` `checkpoint`, die keine Seiten sperrt und keinen Revisionsindex bekommt (#1178). `baselines` gibt es nicht mehr: Ein Projekt, mit dem ein Plugin mit `baselines` antwortet, bekommt sie in Revisionen umgewandelt. `API_VERSION` bleibt 2.

Die Nummernschemata des Revisionsindex sind `revision_marking.index_schemes` (Roadmap F19.4), Bibliothekselemente der Art `revision_index_scheme`: Jedes hat einen `name` und `elements`, ein Trennzeichen (`{"kind": "separator", "text": "Rev. "}`) oder den einen Zähler (`{"kind": "counter", "characters": "AKS", "width": 2, "filler": "0"}`, numerisch ohne `characters`). `revision_marking.index_scheme` ist die Bibliotheks-ID des Schemas, das das Projekt verwendet; leer zählt der Index wie bisher (A, B, ... Z, AA). `API_VERSION` bleibt 2.

Das Aussehen der Revisionsmarken ist `revision_marking.marker` (#1362): `hidden` (true: kein Dreieck mit dem Revisionsindex, auch wo der Revisionsstil eines setzt), `color` (`[r, g, b]`, fehlt: die Farbe der Marke des Stils) und `size` (die Höhe in mm; 0 oder fehlt: 3,8). `set_revision_marking` setzt sie mit `marker` (bool), `marker_color` (`#rrggbb`, leer löscht) und `marker_size` (1,5 bis 20, 0 die Vorgabe) und gibt sie als `marker` (`shown`, `color`, `size`) aus. `edit_revision` (`revision`, `date`, `author`, `description`) berichtigt eine Revision oder einen Zwischenstand in jedem Zustand; `delete_revision` (`revision`) löscht eine in jedem Zustand: eine freigegebene setzt `info.revision` auf die letzte verbliebene freigegebene zurück und auch `revision_marking.since`, wenn es sie nannte. Ein Deckblatt mit der Seiteneigenschaft `page.cover_layout` = `own` zeichnet Titel, Beschreibung und Rahmen nicht von selbst: `edit_cover_layout` (`page`) setzt sie als Texte und ein Rechteck auf die Seite und setzt die Eigenschaft, `copy_page_template` (`name`, `new_name`) kopiert jede Seitenvorlage, auch eine eingebaute, in das Projekt (ein Deckblatt mit dem eingebauten Aufbau erhält dieselben Elemente). Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Eigenschaftswerte sind SI (#1211): Die eingebauten Zahlen mit Einheit (`device.rated_power` in kW, Längen in mm, Zeiten in ms, Temperaturen in °C …) sind Größen, gehalten in `property_rows` in der SI-Einheit ihrer Gruppe und nicht mehr in den `values` ihres Objekts. `get_properties` gibt `value` in SI (`"5500"` für 5,5 kW) und `unit`, diese SI-Einheit (`"W"`; `null` für eine Eigenschaft, die keine Größe ist); `display` bleibt in der Einheit der Eigenschaft (`"5.5 kW"`). `set_properties`, `set_project_defaults` und die `values` einer Region nehmen eine Zahl in SI oder eine Zahl mit Einheit (`"5.5 kW"`). Eine Fläche nimmt und zeigt auch Drahtgrößen: `"14 AWG"`, `"2/0 AWG"`, `"250 kcmil"`. Auch jeder andere gespeicherte eingebaute Wert ist eine Zeile von `property_rows` (#1211, Schritt a2) und kein Eintrag von `values` mehr: Zahlen und Ja/Nein-Werte typisiert, andere Werte und ein Text, der sich nicht als sein Typ lesen lässt (`"007"`), als Text. Nur die Werte, die das Modell ohne das Projekt liest, bleiben in `values` (`page.explicit_wire_junctions`, `page.use_drawn_wire_targets`, `page.cable_per_connection`, `function.cable`, `function.connection_scope`, `function.unused_pins`, `function.plc_*`). `API_VERSION` bleibt 2.

Jede Seite von `project` hat eine Art `kind`: `"Schematic"`, `"Cover"`, `"Overview"`,
`"Graphic"` oder `"Document"`, und eine Seite, die etwas vom Projekt zeigt, dazu, was sie
zeigt: `{"Report": "terminal_diagram"}` (eine Auswertung mit ihrem Namen in
`list_reports`, auch die eines Plugins), `{"Mounting": 12}` und `{"Drilling": 12}` (die
ID des Gehäuses). Ein Projekt, das OpenECraft nicht lesen kann, wird mit der Stelle des
Fehlers abgelehnt (`pages[2].kind.Report: invalid type: unit variant, expected newtype variant`).

Eine Auswertungsseite einer Auswertung eines Plugins wird berechnet, wann immer sie
gezeichnet wird: im Editor und in jedem Export (PDF, SVG, DXF, DWG, das PDF eines
Archivs) eines Hosts, der das Plugin geladen hat. Wo das Plugin nicht geladen ist, zeigt
die Seite ihre eingefrorene Tabelle (`report.frozen` der Seite), wenn sie eine hat,
sonst einen Hinweis, dass die Auswertung nicht verfügbar ist. Eine eingefrorene Tabelle
behält in `links`, wohin ihre Zeilen führen: je Zeile `[<page id>, <item id>]` (Element
0: die Seite) oder `null`.

Ein Befehl, der eine Reihe von Seiten erstellt, füllt die Startseite eines neuen
Projekts (seine einzige Seite, eine Schaltplanseite ohne Inhalt;
`openecraft_core::ops::blank_page` in Rust) und behält ihren Namen, statt eine Seite
daneben anzulegen. Die Seiten, die er hinzufügt, bekommen Namen, die das Projekt noch
nicht hat: die Prüfung warnt vor einem doppelt vergebenen Seitennamen.

`effect` eines Befehls sagt, was er tut: `read` (er liest nur: das Projekt bleibt, wie es
ist), `add` (er fügt dem Projekt nur etwas hinzu) oder `change` (er kann ändern, ersetzen
oder entfernen, was da ist; der Standard). Der MCP-Server gibt es als Annotationen des
Werkzeugs weiter (`readOnlyHint`, `destructiveHint`), nach denen ein Client entscheidet,
ob er seinen Benutzer vor einem Aufruf fragt; ein Plugin in Rust sagt es mit
`.effect(Effect::Read)` nach `reg.command(…)`; `.scope(Scope::Local)` nach `reg.check(…)`
sagt, dass eine Prüfung nur liest, was in ihrer Nähe ist, und `Check::declared(name, title,
read, run)` macht eine Prüfung, die nur neu läuft, wenn sich ihr Ausschnitt des Projekts
(was `read` liefert) ändert; `.check_reads(areas, run)` nach `reg.check(…)` macht eine, die nur neu
läuft, wenn sich diese Bereiche ändern. Der Titel eines Werkzeugs ist sein Name
in Wörtern (`set_spares`: *Set spares*).

`needs_project` eines Befehls ist `false` für einen, der kein Projekt liest, nur eigene Daten
(die mitgelieferte Bibliothek, wie `library_items`): Editor (ohne geöffnetes Projekt), Kommandozeile und
MCP-Server führen ihn aus, bevor ein Projekt geöffnet ist, auf einem leeren Projekt, das danach
verworfen wird; der Standard ist `true`. Nur ein Befehl mit der Wirkung `read` darf das sagen: ein
Plugin, das es für einen anderen Befehl angibt, wird beim Laden abgelehnt, damit keine Änderung
wortlos verloren geht. Ein Plugin in Rust sagt es mit `.without_project()` nach `reg.command(…)` und `.effect(Effect::Read)`.

`right` eines Befehls nennt das Recht je Funktion, das er neben dem Recht braucht, das zu ändern, was er ändert
(Roadmap 4.11): `edit_library`, `edit_parts`, `generate`, `release` oder `export`; ein Plugin in Rust sagt es mit
`.right("edit_library")` nach `reg.command(…)`. Jeder Befehl läuft mit den Rechten des Benutzers am offenen Projekt
(`Plugins::set_rights`, ein geteiltes Projekt: vom Projektserver gegeben): ein fehlendes Recht, oder ein Schritt, der
eine Seite ohne `edit_pages` oder Projektdaten ohne `edit_project` ändert, wird mit der Fehlerart `refused` abgelehnt,
und das Projekt bleibt, wie es war, im Editor, in der Kommandozeile und in MCP gleich. Lesen braucht kein Recht je
Funktion, außer `export`. Prüfvermerke und Prüfergebnisse brauchen `review` oder ein Recht zum Bearbeiten, und eine
Revision zu beginnen, freizugeben oder zu entfernen (auch mit `start_revision`) braucht `release`.

Gleich welche Rechte gelten: Ein Schritt eines Plugins schließt keine Freigabe und keine sicherheitsrelevante Abnahme ab, auch wenn eine Person den Befehl im
Editor startet ([Programme und KI-Agenten](features/revisions-and-review.md#programme-und-ki-agenten)): Er wird mit der Fehlerart
`refused` abgelehnt, und was er an den Prüfeinstellungen ändert, wird unter der ID des Plugins aufgezeichnet. Der Host liest die Operationen
des Schritts (`openecraft_core::signoff`), ein Plugin deklariert dafür nichts. `agents`, `agent_changes` und `suggestions` von
`check_settings` im Projekt schreibt der Host.

`graphics` eines Befehls, einer Prüfung, eines Berichts, eines Exports oder eines Prompts von `describe` ist `false`
für einen, der keine Zeichnung liest (`document`, `shapes`, `dimensions`, `images` und `ref_drawings` einer Seite):
seine Anfragen erhalten `project` dann in der Engineering-Form, jede Seite ohne diese fünf Felder, auch die Seiten von
`revisions` und ihres `project` und die abgeschalteten von `model_options`, sodass ein Projektordner, der die Zeichnung einer
Seite erst liest, wenn sie gebraucht wird, für ihn keine liest. `"graphics": false` in `plugin.json` ist die Vorgabe
jedes Eintrags des Plugins, auch seiner Bereiche, Berichtsschritte und Berichtsquelle, die kein eigenes `graphics`
haben; ohne beides erhält ein Eintrag wie bisher das ganze Projekt. Eine Seite des Projekts, mit
dem ein Befehl antwortet, behält die Zeichnung der mit ihrer `id` gesendeten Seite (abgeschaltet oder nicht); eine unter
einer neuen `id` geantwortete Seite ist eine neue Seite und behält keine, während die Seite der alten `id` mit ihrer
Zeichnung gelöscht wird. Eine geantwortete Revision steht für die mit ihrem `name` gesendete (in ihrer
Reihenfolge, wo Namen sich wiederholen), sonst, wenn umbenannt, für die nächste gesendete, die kein Name genommen hat;
ihre Seiten und die ihres `project` behalten nur die Zeichnungen der Seiten dieser einen. Die Seiten einer Revision, die der
Befehl hinzufügt, behalten die des Projekts. Mit `"graphics": false` antwortet der Befehl seine Seiten ohne
Zeichnungen, und eine Zeichnung für eine ohne Zeichnung gesendete Seite ist ein Fehler, da sie eine Zeichnung ersetzen
würde, die das Plugin nie gesehen hat: Jede Seite wird ohne gesendet, also kann ein solcher Befehl einer vorhandenen
Seite keine Form, Bemaßung und kein Bild hinzufügen, auch einer ohne Gezeichnetes nicht, nur einer Seite, die er
hinzufügt; ein Befehl, der auf vorhandene Seiten zeichnet, sagt `"graphics": true` oder lässt das Feld weg. Sonst
behält eine Seite die gesendete Zeichnung, wo ihre Zeichnung diese ist, verglichen über den Hash ihrer Grafikdatei,
und eine für eine Seite geantwortete Zeichnung ersetzt die gesendete. Ein Befehl, der ein Feld einer Seite eines
Projektordners ändert, schreibt eine Seitendatei. `API_VERSION` bleibt gleich.

Die Listen einer Seite (`symbols`, `wires`, …) und `pages` enthalten, was gilt. Die Elemente einer abgeschalteten Option
von `model_options` stehen in `switched_off` ihrer Seite, jedes mit seinem `index` in der vollen Liste und dem `item`, und
abgeschaltete Seiten in `switched_off_pages` von `model_options`. Ein Plugin, das nicht mit Optionen arbeitet, gibt
beides so zurück, wie es sie bekommen hat.

Jeder eingebaute Befehl mit der Wirkung `change` hat den Parameter `start_revision` (`openecraft_api::START_REVISION`, in der
Beschreibung des Befehls): Würde die Änderung freigegebene Seiten bearbeiten, startet der Host die nächste Revision genau
für diese Seiten und führt den Befehl noch einmal aus, im selben Undo-Schritt; ohne ihn schlägt der Befehl mit einem Fehler
fehl, der die Seiten und den Parameter nennt. Ein Befehl weist freigegebene Seiten mit `openecraft_core::model::released::Refusal`
ab (`refuse()` ist der Fehlertext); ein Plugin in Rust oder ein externes Plugin hat den Parameter nur, wenn es ihn selbst deklariert.
Der Host weist den Schritt jedes Befehls ab, auch eines Plugins, der eine freigegebene Seite ändert und sie freigegeben lässt.

Prüfläufe mit Umfang (eine Seite, die Auswahl, ein Strukturknoten, ein Gerät, nur die akzeptierten
Meldungen; Werkzeug `check`) führen eine lokale Prüfung mit einem Einstieg für einige Seiten in einem Aufruf nur auf den Seiten des
Umfangs aus: `Check::on_pages(run)` oder `.check_pages(|prj, analysis, pages| …)` nach `reg.check(…)`
geben diesen Einstieg, `Plugins::check_run(prj, analysis, &CheckRun { … }, previous)` prüft einen Umfang.
Jede andere Prüfung läuft ganz, und nur ihre Meldungen auf den Seiten oder Objekten des Umfangs bleiben;
eine Meldung gehört zum Umfang durch ihre Seite oder durch jedes ihrer Objekte (ihr Element und `objects`),
eine Meldung ohne Seite und Objekte zu keinem Umfang außer dem ganzen Projekt.

Eine Prüfung nennt ihr Gewerk mit `Check::of_trade("fluid")` oder `.check_trade("fluid")` nach `reg.check(…)`, ein
externes Plugin mit `"trade"` in `describe` (`electrical`, `fluid`, `process`, `installation`, `mechanical`; leer, der
Standard: jedes Gewerk). Ein Prüfschema, das nur einige Gewerke behält (`set_check_scheme_trades`), führt die Prüfungen
der anderen nicht aus; eine Prüfung ohne Gewerk läuft unter jedem Schema. `list_checks` nennt das Gewerk jeder Prüfung.

`describe` wird einmal gefragt, wenn das Plugin geladen wird; Prüfungen laufen im Editor
nach jeder Änderung des Projekts, sollten also schnell antworten. Die
Prüfeinstellungen des Projekts gelten auch für die Meldungen von Plugins: Eine Prüfung
kann über ihren Namen abgeschaltet werden, und ihre einfachen Meldungen teilen sich den
Namen der Prüfung als Code (Änderungen der Stufe gelten dann für alle) und können
einzeln akzeptiert werden.

Artikel können `symbol` auf den Schlüssel einer Symboldefinition des Projekts setzen.
Die gemeinsame Logik zum Platzieren von Artikeln verwendet diese Definition in Editor,
CLI und MCP. Ein leerer Schlüssel behält die bisherige vorlagenbasierte Auswahl.
`source_data` an Artikeln und Symboldefinitionen kann Kennungen des Importers und
Herstellereigenschaften als JSON aufbewahren. `Project.import_sources` ordnet stabilen
Quell-IDs JSON-Datensätze zu, einschließlich Datensätzen, die keine eigene
Bearbeitungsoberfläche haben. Diese Felder sind für ältere Dateien optional.

Portable native Makro-Clips können `symbol_defs` tragen, ein Array von
Symboldefinitionen des Projekts. Das Einfügen eines Clips installiert fehlende
Definitionen und benennt kollidierende eingehende Schlüssel um, wobei lokale Änderungen
erhalten bleiben und die eingehenden Instanzen aktualisiert werden. Die optionale Map
`devices` und das Array `parts` tragen Betriebsmittelzuordnungen und Katalogdatensätze.
Das Einfügen benennt Betriebsmittelzuordnungen mit ihren Instanzen um und installiert
fehlende Artikel, ohne lokale Katalogdatensätze zu überschreiben. `Part.symbol` folgt
umbenannten Definitionen. Makrovorschauen lösen mitgelieferte Definitionen auf, bevor
sie das Zielprojekt befragen.
Der
Befehl `insert_macro` nimmt ein natives Makro als JSON-Zeichenkette sowie `page`, `x`
und `y` an. Ein Makro mit `autoconnect` (ein EPLAN-Fenstermakro, das keine Verbindungen
enthält) zeichnet die automatischen Verbindungen zwischen seinen eigenen Objekten, die zu
seinem Makrokasten gehören; das Ergebnis zählt sie in `wires`. Editor, CLI und MCP stellen denselben Befehl bereit. Große
CLI-Parameterobjekte können als `--json @parameters.json` übergeben werden, um die
Grenzen für Shell-Argumente zu umgehen.
Ein Makro kann `properties` tragen, die benutzerdefinierten Eigenschaftsdefinitionen,
die seine Werte verwenden (optional; ältere Makros haben keine). Beim Einfügen eines
Makros entscheidet die Projekteinstellung `accept_properties_from_macros` (`ask`,
`always`, `never`), ob Definitionen, die dem Projekt fehlen, in seine Eigenschaftsdatenbank
übernommen werden (nach ID, dann Schlüssel, wie `import_property_library`). `insert_macro`
behandelt `ask` wie `always`; nur der Editor fragt. Eine Definition, deren ID schon eine
andere Definition des Projekts hat, erhält eine neue ID. `set_accept_properties_from_macros`
(`value`: `ask`, `always` oder `never`; ohne `value` meldet es die Einstellung) ändert
die Einstellung.
Anschlüsse von Benutzersymbolen können `internal: true` für Anschlussknoten von Brücken
setzen. Sie nehmen weiterhin an lokalen Brücken teil, erscheinen aber nicht als
physische Endpunkte des Betriebsmittels. Ein Leiter, der durch einen internen Anschluss
läuft, verbindet sich mit ihm; andere Anschlüsse brauchen dort ein Leiterende.
`find_shorts` nennt die Leitungen, Symbole und Brücken, die Potenziale verbinden, deren
Kurzschluss die Prüfung meldet; `together` sagt, dass alle davon entfallen müssen, um die
Potenziale zu trennen.
`list_nets` gibt die native Zugehörigkeit nach Symbol-ID und nullbasiertem
Anschlussindex aus; sein Array `pins` enthält physische Endpunkte von Betriebsmitteln.
Das zusätzliche Array `connection_points` enthält Verbindungsknoten und interne
Anschlusspunkte von Brücken, die zu einem verdrahteten oder physischen Netz gehören,
ohne Endpunkte von Betriebsmitteln oder leere Netze hinzuzufügen. Importer können
Pfade, die an diesen Punkten enden, über denselben Befehl in Editor, CLI und MCP
prüfen.
`bridge_terminals` ist standardmäßig true und kann für einzelne Leiterzüge abgeschaltet
werden.
`list_connections` liefert physische Leiterziele von Anschluss zu Anschluss als Objekte
`from` und `to`, die eine Symbol-ID und einen nullbasierten Anschlussindex enthalten,
zusammen mit Potenzial, Leiternummer, Farbe, Querschnitt, Kabel und Ader. Interne
Brücken von Betriebsmitteln erhalten die elektrische Durchgängigkeit, ohne externe
Fertigungsleiter zu erzeugen.
Benutzersymbole für Verbindungsknoten können `directed_junction: true` setzen: Ihre
`bridges` beschreiben dann auch physische Zielpfade zwischen auseinanderliegenden
Anschlüssen. `set_symbol_junction_paths` nimmt einen Symbolschlüssel und
`paths: {"links": [[0, 1], [0, 2]], "directed": true}` an; der Symboleditor stellt
dieselben Pfade bereit. Die Seiteneigenschaft `page.use_drawn_wire_targets` erhält
explizite Abzweige an Anschlusspunkten von Betriebsmitteln und verfolgt Leiter durch die
internen Brücken von Betriebsmitteln. Auf solchen Seiten und auf Seiten mit expliziten
Verbindungsknoten zählen Anschlüsse eines Symbols an derselben Position als ein
Anschluss.
Benutzersymbole können `pin_directions` angeben, eine Map von nullbasierten
Anschlussindizes auf lokale Richtungsmasken (oben 1, rechts 2, unten 4, links 8).
Ausgelassene Einträge erlauben jede Seite; null schaltet automatische Seitenkontakte ab.
Richtungen folgen der Drehung und Spiegelung der Instanz. Gespeicherte Leiterendpunkte
verbinden immer. `set_pin_connection_directions` nimmt `symbol`, `pin` und `directions`
an (`"up,right"`, `"all"` oder `"none"`); der Symboleditor stellt dieselben Richtungen
bereit. Neue automatische Leiter verwenden diese Richtungen.
Benutzersymbole können außerdem `pin_label_sides` angeben, eine Map von nullbasierten
Anschlussindizes auf die Seite (`left`, `right`, `above`, `below`, in der eigenen
Ausrichtung des Symbols), die die automatische Platzierung für die Bezeichnung dieses
Anschlusspunkts zuerst versucht; ist sie belegt, folgen die anderen Seiten.
`set_pin_designation_side` nimmt `symbol`, `pin` und `side` an (eine davon oder `auto`);
der Symboleditor stellt dieselben Seiten bereit.
Benutzersymbole können `inputs` deklarieren, eine Liste von Parametern mit `name`, `kind` (`bool`,
`number` oder `text`), `default` und `values` (die Werte, die sie nehmen; leer: alle). Ein Anschluss
mit `when` und eine Grafik in der Form `{"When": {"when": "outlets >= 2", "draw": {…}}}` sind nur da,
solange diese Bedingung der Formatsprache für die Werte des platzierten Symbols gilt, die Teil seines
Schlüssels sind: `user:socket?outlets=3&usb=true`. Eine Bedingung, die sich nicht entscheiden lässt,
zeigt ihr Element. `set_symbol_inputs` (`id`, `values`: `{"outlets": 3, "usb": null}`) setzt Werte
eines platzierten Symbols, `define_symbol_inputs` (`symbol`, `inputs`, `pins`, `graphics`) die Eingaben
und Bedingungen eines Benutzersymbols; beide lehnen es ab, einen Anschluss mit einer Leitung
wegzunehmen. Die Prüfung `symbol_inputs` meldet fehlende und falsche Werte und Bedingungen, die nicht
funktionieren.
Ein Benutzersymbol mit `retired` (weggelassen, wenn false) wird nicht mehr angeboten: `retire_symbol_definition` (`symbol`,
`retired`, Standard true) setzt es, `list_symbols` lässt es weg, außer `query` ist genau sein Schlüssel oder Name, und
kennzeichnet es dann mit `retired`, und `list_symbol_replacements` lässt es weg wie die Symbole mit mehr Anschlüssen als die
platzierten. Jeder Befehl nimmt seinen Schlüssel weiterhin an. `same_category` in `list_symbol_replacements` nennt die
Symbole der gleichen Funktionskategorie.
Die Seiteneigenschaft `page.explicit_wire_junctions` macht Kreuzungen von Endpunkt zu
Leiterinnerem nichtleitend, sofern kein Verbindungsknoten sie verbindet, und Anschlüsse
von Betriebsmitteln verbinden nur mit gezeichneten Leiterendpunkten. Interne
Schienenanschlüsse und Anschlüsse von Verbindungsknoten behalten Seitenkontakte.
Verbindungspunkte und Prüfungen offener Enden verwenden dieselben Regeln.
`device_box_roles` fügt Geräteboxen `SymbolInst.box_role` hinzu: `extension` fügt dem
Betriebsmittel des Kennzeichens der Box Anschlusspunkte hinzu, `view` zeigt Anschlusspunkte, die es schon hat, und verbindet sie über
Seiten hinweg nach Betriebsmittel und Bezeichnung; der Standard `device` wird in der Datei ausgelassen.
`device_box_outline` fügt Geräteboxen `SymbolInst.outline` (Ecken `{"x", "y"}` relativ zu `pos`, vor der
Drehung; leer bei einem Rechteck, sonst ist `size` die Ausdehnung) und `SymbolInst.scale_texts` (ihre Texte im
Maßstab der Seite, nur auf Schaltplanseiten) hinzu; beide werden bei ihrem Standard in der Datei ausgelassen.
Eine Instanz eines Unterbrechungspunkts kann `function.connection_scope` in ihren
`values` speichern. Punkte verbinden und querverweisen nur andere mit demselben
Geltungsbereich und derselben Beschriftung; ein leerer Geltungsbereich behält das
bisherige projektweite Verhalten. Die Beschriftung bleibt der gezeigte Name. Diese
Eigenschaft ist über die Eigenschaftsdatenbank im Editor und die gemeinsamen
Eigenschaftsbefehle von CLI/MCP bearbeitbar.
Benutzersymbole können `fluid_ports` angeben, eine Map von nullbasierten
Anschlussindizes auf `supply`, `pressure`, `working`, `exhaust`, `return`, `pilot`,
`suction`, `leakage`, `measuring` oder `passage`. Ein ausgelassener Eintrag behält die
Ableitung aus der Bezeichnung. Diese Rollen überstehen Bibliothekskopien, portable
Makros und die Serialisierung des Projekts; `list_symbols` gibt sie aus und
`set_fluid_port_role` bearbeitet oder leert einen Eintrag (`role: "automatic"`) über den
Bereich Plugins des Editors, CLI und MCP. Der Symboleditor bietet die Rolle auch am
gewählten Fluidanschlusspunkt an.
`FieldKind::TagName` zeigt den Betriebsmittelnamen ohne geerbte Struktur und bleibt
dabei mit dem Kennzeichen der Instanz verknüpft. Plotrahmen können `visible: false`
setzen, wenn importierte Grafik ihren eigenen Rand und ihr eigenes Schriftfeld enthält;
die Papiergeometrie bleibt verfügbar. `ZeroBasedNumbers` wird für Spaltenbeschriftungen
von Quellzeichnungen unterstützt. PNG-Zeichnungsbilder, einschließlich Palettenbildern
und Transparenz, werden mit einer weichen Bildmaske nach PDF exportiert.
`Func::Graphic` hält dekorative Grafik aus der Betriebsmittelkennzeichnung und der
Netzlistenauswertung heraus und behält dabei bearbeitbare Symbolprimitive.

Symboldefinitionen des Projekts können ein Zeichnungsprimitiv `Image` enthalten. Es
trägt einen Datei-`name`, base64-kodierte `data` und vier `corners` in lokalen
Symbolkoordinaten, geordnet oben links, oben rechts, unten rechts, unten links.
Der Editor und die SVG-/PDF-Ausgabe wenden die Drehung und Spiegelung des Symbols auf
diese Ecken an. Bestehende Darstellungen von Zeichnungsprimitiven werden neben Bildern
unterstützt.

Benutzersymbole können eine `domain` von `Electrical`, `Fluid` oder `Process` angeben.
Ältere Symboldateien haben standardmäßig `Electrical`. Fluid- und Prozessanschlusspunkte
nehmen an Fluidnetzen teil, und ihre Verbindung mit einem elektrischen Anschluss wird
als gemischtes Netz gemeldet.

`Field`-Primitive nehmen einen optionalen `angle` in Grad an, mit derselben Konvention
wie Symboltext. Wird er ausgelassen, bleibt das bisherige Verhalten waagerechter
Beschriftungen. Ihr `kind` kann auch `{"Pin": 0}` sein (nullbasierter Anschlussindex),
das der Anschlussbezeichnung der platzierten Instanz folgt. Die gezeigte Bezeichnung
einer Klemme verwendet `Label`.

Die Funktion `Auxiliary` stellt eine zusätzliche Betriebsmittelfunktion mit elektrischen
Anschlüssen und einem Querverweis auf ihre Hauptfunktion dar, ohne einen Kontakttyp zu
erfinden. `Junction` hat kein Betriebsmittelkennzeichen und verbindet nur die in seinen
Brücken aufgeführten Pfade. Seine Anschlusspunkte sind lokale Routing-Knoten und sind
von den Endpunkten der Betriebsmittel in der Netzliste ausgenommen.

Leiter können `hide_labels: true` setzen, wenn ihre Leiternummern und
Kabel-/Aderbeschriftungen bereits als getrennte Anmerkungen gezeichnet sind. Elektrische
Eigenschaften und Berichte bleiben verfügbar. Das Feld der Leitereigenschaften und der
Befehl `update_wire` können die automatischen Beschriftungen wiederherstellen; neue
Leiter zeigen standardmäßig Beschriftungen.

Ein vollständiges Beispiel liegt in [`examples/plugins/page_notes`](../../examples/plugins/page_notes). [`examples/plugins/measuring_points`](../../examples/plugins/measuring_points) führt eigene Datensätze, fügt eine Operation hinzu und lehnt eine Löschung ab.

### WASM-Plugins

Ein Plugin kann auch ein WebAssembly-Modul sein, das in einer Sandbox läuft: Es erreicht keine Dateien, kein Netzwerk, keine Uhr und keine Zufallszahlen, nur die Anfragen, die es bekommt. Es ist eine Datei für alle Betriebssysteme. Seine `plugin.json` hat `wasm` statt `run`:

```json
{
  "id": "my_plugin",
  "name": "My plugin",
  "version": "1.0",
  "api": 2,
  "wasm": "my_plugin.wasm",
  "capabilities": ["read_project"]
}
```

`wasm` ist der Name einer Datei im Plugin-Ordner, der auf `.wasm` endet; eine Signatur des Plugins umfasst sie. Die Anfragen und Antworten sind die des Protokolls oben. Das Modul exportiert seinen Speicher `memory` und zwei Funktionen: `oec_alloc(len: i32) -> i32` gibt die Adresse, an die der Host eine Anfrage von `len` Bytes schreibt, `oec_request(address: i32, len: i32) -> i64` beantwortet sie mit der Adresse der Antwort in den oberen 32 Bits und ihrer Länge in den unteren 32 Bits. Ein Modul, das irgendetwas importiert, auch WASI, wird mit den verlangten Namen abgelehnt. Jede Anfrage bekommt eine neue Instanz, es bleibt also nichts von einer zur nächsten im Speicher.

`capabilities` nennt, was das Plugin darf:

| Fähigkeit | Nötig für |
| --- | --- |
| `read_project` | jeden Eintrag, dessen Anfrage das Projekt enthält: Prüfungen, Auswertungen, Auswertungsschritte, Exporter, Fenster, Prompts, Operationen, `before_removal`, `property_editors`, `report_source` und Befehle ohne `"needs_project": false` |
| `edit_project` | Befehle mit einem anderen `effect` als `read`, Operationen, `mergers` und Ereignisse mit `edits` |

Ein Plugin, das einen Eintrag ohne die nötige Fähigkeit beschreibt, wird nicht geladen, ebenso eines mit einer Fähigkeit, die der Host nicht kennt. Eine zu importierende Datei hat der Benutzer gewählt, sie braucht keine Fähigkeit.

- **`reads` ist Pflicht** für jede Prüfung, jede Auswertung und jeden Auswertungsschritt (`layout`, `parts`, `pages`, `rest`, `connections`, `nets`): Das Plugin bekommt nur diese Teile des Projekts und seiner Analyse, und sein Ergebnis bleibt erhalten, bis sich einer davon, die Sprache oder das Plugin ändert. In einem Projektordner bleiben die Befunde seiner Prüfungen auch von einer Sitzung zur nächsten erhalten, nach dem Inhalt des Moduls und dessen, was es bekam: Ein wieder geöffnetes Projekt fragt das Plugin nur nach dem, was sich geändert hat.
- **Grenzen:** ein Modul von 16 MB, 3 GB Speicher und 250 Milliarden Schritte je Anfrage (gezählt, nicht gestoppt: Das Ergebnis ist auf jedem Computer gleich), 30 Milliarden für ein Ereignis oder einen Eigenschaftseditor und 20 Milliarden für `before_removal`. Das Beispiel liest ein Projekt mit 5.000 Seiten und allen Zeichnungen in 110 Milliarden Schritten und 2 GB, ohne sie in 24 Milliarden und 0,4 GB. Eine Anfrage, die eine Grenze erreicht, schlägt mit einer Meldung fehl, die sie nennt, und läuft nicht noch einmal, solange sie gleich bleibt. Prüfungen enden, wenn ihr Lauf abgebrochen wird, `before_removal` nach 2 Sekunden.
- **Nicht verfügbar:** `plc_gateways` und das `interval` von Ereignissen.
- Der Web-Editor lädt nur WASM-Plugins, und zwar aus einer Datei (Plugins verwalten › WASM-Plugin laden…): ein ZIP-Archiv mit `plugin.json` und dem Modul. Er behält sie im Browser, und ihre Prüfungen laufen in einem Worker der Seite. Der Desktop-Editor lädt eine solche Datei auch. Bevor er ein Plugin lädt, das nicht oder mit einem unbestätigten Schlüssel signiert ist, nennt der Editor den Autor, die Signatur und was es darf, und fragt, ob Sie ihm vertrauen; seine Karte nennt sie auch. Ein Plugin, dem Sie vertraut haben, wird behalten, und der Editor fragt nicht noch einmal danach, wohl aber nach einer anderen Version. Ein Archiv, dessen Signatur nicht zu seinen Dateien passt, wird abgelehnt. Ein behaltenes Plugin, das sich nicht mehr laden lässt, bleibt erhalten, bis Sie es entfernen.

Ein vollständiges Beispiel mit seinem Quelltext in Rust liegt in [`examples/plugins/wasm_sample`](../../examples/plugins/wasm_sample).

### CAD-Zeichnungskoordinaten

Die CLI/MCP-Werkzeuge `import_dxf` und `import_dwg` liefern `source_bounds` (Punkte
`min` und `max` in dekodierten Zeichnungsmillimetern, Y nach oben) und `page_origin`
(die Seitenposition der oberen linken Grenze der Quelle), neben `scale`. Für einen
importierten Seitenpunkt `p` sind seine Quellkoordinaten `source_bounds.min.x +
(p.x - page_origin.x) / scale` und `source_bounds.max.y -
(p.y - page_origin.y) / scale`. Dies schließt die Einheitenumrechnung der Zeichnung ein
und erlaubt externen Importern, ein gestaltetes Ansichtsfenster anzuwenden. Die
bestehende Seitenplatzierung und die Standardwerte der Parameter bleiben unverändert.

### EPLAN-Fenstermakros

Das Zeichnungs-Plugin nimmt PXF-Fenstermakro-XML mit `import_ema` an (Parameter `xml`). Sein Ergebnis listet native Symboldefinitionen, Funktionstypen, Varianten-IDs, die Makros (`macros`: eines je Darstellungsart, mit seinen Varianten und Wertesätzen) und nicht aufgelöste Verweise. Ein erneuter Import erhält lokal bearbeitete Definitionen. Der Befehl `place_part` nimmt einen optionalen Symbolschlüssel `variant` an: eine importierte Variante des Artikels oder ein beliebiges Symbol des Projekts (gezeichnet oder aus KiCad importiert), dessen Anschlusspunkte die einer Funktion des Artikels sind. Das Dateiwerkzeug `import_eplan_symbols` von CLI und MCP liest ein EMA, ein EDZ, ein begleitendes Artikel-XML oder einen Herstellerordner mit einer gewählten Artikelnummer; ohne Artikelnummer importiert es jedes Fenstermakro unterhalb des Ordners, mit einem Bericht je Datei. Die Symbolbibliothek enthält keine 3D-Modelle: Ein 3D-Fenstermakro allein gibt sein Modell dem mit `part` genannten Projektartikel, sonst wird nur seine Größe gemeldet. Ein 2D-Fenstermakro verwendet `part` nicht.

`import_eplan_symbol_definitions` (Zeichnungs-Plugin) liest die Symboldefinitionen `user:eplan-lib:LIBRARY:NUMBER:VARIANT` eines EPLAN-Projektexports (Parameter `xml`, der PXF-Text). `symbols` nennt sie (`IEC_symbol/20/0`, `IEC_symbol/20` für alle Varianten); ohne Angabe liest der Befehl die Master, die die Makros der Artikel des Projekts nicht zuordnen konnten und die noch keine Definition haben, und mit `refresh` auch die Definitionen des Projekts. Sein Ergebnis nennt die gelesenen `keys`, die Anzahl `added`, die ersetzten Schlüssel `replaced` und die nicht gefundenen Symbole `not_found`. `import_eplan_symbols` gibt ihm eine Projektexportdatei weiter.

`product_designation_fields` gibt die Art `{"Product":N}` von `Prim::Field` bekannt. Sie zeigt die letzten N Ebenen der Produktkennzeichnung des aktuellen Instanzkennzeichens, ohne Funktions- und Ortsaspekt; null verhält sich wie eins. Das Feld aktualisiert sich nach dem Umbenennen und übersteht die Serialisierung von Symbolbibliothek und Projekt. Der Symboleditor stellt die Anzahl der Ebenen bereit; Plugins verwenden dasselbe serialisierte Primitiv über Symboldefinitionen. Hosts ohne dieses Merkmal können diese Feldvarianten nicht laden.

`function_text_fields` gibt die Art `"FunctionText"` von `Prim::Field` und den optionalen `default_function_text` von Benutzersymbolen bekannt. Das gemeinsame Platzieren initialisiert den nativen Funktionstext der Instanz aus dem Standard der Bibliothek. Felder geben den aktuellen Wert der Instanz aus, einschließlich transformiertem mehrzeiligem Text; der automatische Kennzeichenblock lässt einen doppelten Funktionstext aus, wenn ein explizites Feld existiert. `list_symbols` liefert den Standard der Bibliothek.

`function_part_selection` gibt funktionsspezifische Verweise auf zugewiesene Artikel bekannt. Die Eigenschaft `function.part_index` wählt eine einsbasierte Position in den Artikeln des Betriebsmittels und hält deren Artikelnummer in `SymbolInst.values["function.part_number"]` fest. Das Entfernen früherer Artikel ändert diesen Verweis nicht. Ein entfernter gewählter Artikel ergibt eine leere Auswahl, Position null und eine Projektmeldung; das Setzen einer vorhandenen Position repariert dies, während das Leeren der Position die automatische Auswahl des ersten Artikels zurücksetzt. Eigenschaften `part.*` an einer Funktion lesen nur ihren gewählten Artikel; Eigenschaften des Betriebsmittels behalten ihr aggregiertes Verhalten. `function.manufacturer` unterstützt eine explizite bearbeitbare Überschreibung mit Rückfall auf den gewählten Artikel, und `function.selection_text` behält gestalteten Auswahltext unabhängig von den Typnummern des Katalogs. Der registrierte Befehl `list_function_parts` liefert den gewählten Artikel und die bearbeitbaren Attributwerte jeder Funktion zur Stapelprüfung.

`part_pictures` nennt die Platzhalter für Artikelbilder (`Prim::PartPicture`): ihre `source` (`{"part": n}`, der n-te Artikel des Betriebsmittels, 1 sein Hauptartikel, oder `"function"`, der Artikel der Funktion), ihre lokalen `corners` und den Dateinamen des Bildes `fallback`, das gezeichnet wird, wenn der Artikel kein Bild hat (null: nichts). Der Renderer passt das Bild des Artikels unter Beibehaltung des Seitenverhältnisses aufrecht in sie ein.

`property_blocks` gibt `Prim::PropertyBlock` bekannt, mit geordneten Zeilen `Property(key)`, `Field(FieldKind)` und `Text(value)`, lokalen Vektoren `pos` und `step`, Schrift-`size`, waagerechtem `anchor`, Text-`angle`, `align` (`Start`, `Middle`, `End`) und optionaler RGB-`color`. Der gemeinsame Renderer von Zeichenfläche und Export löst Eigenschaften an der ursprünglichen Funktion mit vollem Kennzeichen auf, überspringt leere Werte und lässt jede Zeile fließen, bevor er Symboltransformationen anwendet. `default_values` von Benutzersymbolen initialisiert bearbeitbare Instanzeigenschaften beim gemeinsamen Platzieren; `list_symbols` gibt Standardwerte und Blöcke aus. Der Symboleditor unterstützt das Erstellen und Bearbeiten von Blöcken und Standardeigenschaften.

Das Projektmerkmal `wire_type` erhält den Leiteraufbau in `Wire.wire_type`.
`update_wire` nimmt `wire_type` an; `list_connections` liefert ihn für jede physische
Verbindung. Die bearbeitbare Verbindungstabelle hängt Leitertyp nach ihren
ursprünglichen neun Spalten an; Verbindungsberichte enthalten denselben Wert. Leer
bedeutet nicht angegeben.

Verbindungsklassen (`Project.connection_classes`: `name`, `color`, `cross_section`,
`wire_type`, `description`) geben Verbindungen gemeinsame Werte, ohne ihre Netze zu
verbinden. Eine Verbindung bezieht sich über den Namen auf eine Klasse (`Wire.class`), ein
Verbindungsdefinitionspunkt gibt seiner Verbindung die Klasse, die er trägt
(`ConnDef.class`); beide sind leer und fehlen in der Datei, solange keine Klasse verwendet
wird. Farbe und Querschnitt einer Verbindung kommen aus der Projektvorgabe, dann dem
Potenzial, dann der Klasse (der eigenen, sonst der einer mit ihr verbundenen
Verbindung), dann dem, was an der Verbindung, einer mit ihr verbundenen Verbindung oder
ihrem Definitionspunkt gesetzt ist; das Nächste gewinnt. Das Umbenennen oder Entfernen
einer Klasse, deren Verbindungen auf freigegebenen Seiten liegen, wird ohne
`start_revision` abgelehnt. `get_page` (`resulting_color`,
`resulting_cross_section`), die Verbindungsliste, die Verbindungsfarben auf den Seiten und die Farb- und Querschnittsbeschriftungen der Verbindungen lesen
sie ebenso, und `list_connections` nimmt den `wire_type` der Klasse, wo die Verbindung
keinen hat. Kabeladern behalten die Werte ihres Kabels. `list_connection_classes` listet
die Klassen mit der Zahl ihrer Verbindungen auf, `set_connection_class` legt eine an oder
ändert sie (`new_name` benennt sie samt ihren Verbindungen um), `remove_connection_class`
entfernt eine: Ihre Verbindungen und Definitionspunkte verlieren die Klasse und
übernehmen ihre Werte wieder vom Potenzial oder der Vorgabe (`wires_released`).
`update_wire` und `add_connection_definition` nehmen `class` an (leer: keine; ein
unbekannter Name wird abgelehnt).

Das Merkmal `physical_wire_routes` gibt die kontaktbewusste Leiterverfolgung bekannt.
`list_connections` enthält `route_traced`, `kind`, `administration`, `part`, `length`, `color_name`, `description`, `group` und `wires` (native Seiten-ID und Leiter-ID).
Jede Verbindung hat außerdem einen `key`, ihre beiden Anschlüsse sortiert, geschrieben
`<Symbol-ID>:<Anschluss>-<Symbol-ID>:<Anschluss>` (Anschlussindex ab 0): Das Tauschen der
Enden, ein Umbenennen und ein Verschieben behalten ihn, das Umklemmen eines Endes ändert ihn.
Die Anschlüsse eines Netzes mit drei oder mehr Anschlüssen ohne gezeichnete Wege
(`route_traced` ist false) werden in ihrer Reihenfolge auf den Seiten und in den Schränken
verkettet: Ein weiteres Betriebsmittel im Netz, eine andere Reihenfolge der Seiten oder ein
anderer Platz kann andere Paare und damit andere Schlüssel ergeben. Parallele Kabeladern
zwischen denselben zwei Anschlüssen sind Verbindungen mit demselben `key`. Das Objekt
`connection:<key>` benennt das Paar der Anschlüsse; es hat nur in einer
Auswertungsdefinition mit `"root": "connection"` Eigenschaften (`from`, `connection.from`, …).
Ein Verbindungsdefinitionspunkt (`ConnDef`) ist an seine Linie gebunden: `line` ist die ID
seines Leiters und `t` der Anteil der gezeichneten Länge des Leiters ab seinem Ende `a` (0 bis 1);
`pos` bleibt daneben für Versionen, die die Bindung nicht kennen, und ein Punkt ohne Linie
wird beim Öffnen des Projekts über seine Lage gebunden. Verschieben, Strecken, Biegen oder
Neuverlegen des Leiters, sein Auftrennen durch ein eingefügtes Symbol und das
Zusammenfassen mit einem Leiter in einer Flucht halten den Punkt auf seinem Stück der
Linie; einen Punkt auf keiner Linie meldet die Prüfung `orphan_definition_point`.
`targets` bleibt in der Datei erhalten, `fixed` hält eine von Hand gesetzte Nummer; `targets` wertet noch
nichts aus.
`place_definition_point` setzt einen Punkt über `line` und `t` (abgelehnt außerhalb von 0
bis 1 oder für einen Leiter, der nicht auf der Seite liegt); es nimmt die Werte von
`add_connection_definition`. Mit `line` 0 setzt es einen Punkt auf keiner Linie, der die
Verbindung zwischen `from` und `to` vorplant, zwei Anschlüssen in der Form
`<Symbol-ID>:<Anschluss>` (abgelehnt für einen unbekannten oder zweimal denselben):
`list_connections` führt diese Verbindung mit den Werten des Punkts und ohne `wires`, solange
keine gezeichnete Verbindung ihren Schlüssel hat, und einen Punkt, dessen Anschluss fehlt,
meldet `orphan_definition_point`. Dieselbe Verbindung erneut zu planen ändert ihren
Punkt; einen geplanten Punkt, dessen Verbindung gezeichnet ist, meldet
`conflicting_definition_points`. Die automatische Nummerierung vergibt seine Nummer an
keine andere Verbindung.
`place_definition_points` (`page`, eine Linie aus zwei `points`, nicht am Raster gefangen) setzt einen Punkt auf jeden Leiter,
den die Linie kreuzt, und antwortet mit `ids`, `points` (`id`, `line`, `x`, `y`) und `wires_changed`; ein Punkt,
der dort schon liegt, wird wieder verwendet. `update_definition_points` (`page`, `ids`) ändert nur die angegebenen Werte.
Mit `number_only` gibt ein Punkt nur die Nummer seiner Verbindung an (`ConnDef.number_only`): Die Befehle, die ihn setzen oder ändern, nehmen ihm
seine anderen Werte und lehnen neue ab; die Leiter behalten ihre.
Die Adern eines Kabels führen Verbindungen über deren Schlüssel (Roadmap 2.29): `assign_core`
(`cable`, `core`, `connection` als `key` aus `list_connections`; ohne ihn wird die Ader
freigegeben) lehnt eine Verbindung ab, die eine andere Ader führt, `set_core_spare` markiert
eine Reserveader, `add_shield` (`extent` `all`, `group` mit den `cores`, die er umfasst,
`external` oder `none` für ein Kabel ohne Schirm) und `remove_shield` bearbeiten die Schirme, und
`list_cable_cores` listet Adern und Schirme mit ihren IDs und Enden und die Definitionslinien des Kabels (`lines`). `in_part` jeder Ader und `missing` vergleichen die Adern mit denen des Artikels (`null`: der Artikel nennt keine).
`show_shield` (`page`, `id` einer
Definitionslinie, `name`) zeichnet den Schirm dieses Namens an der Linie, `shown` false nimmt ihn ab. Der Schirm über alle Adern
oder einer mit dem Umfang `none` sagt, ob das Kabel geschirmt ist und wo sein Schirm aufgelegt
ist (`set_cable_shield` schreibt ihn); ohne ihn sagen es Typ und Bus des Kabels. `add_shield` mit dem Gegenteil dieses Schirms stellt ihn um, statt einen weiteren anzulegen. `set_shield_point` (`id`, `cable`, optional `shield`) bindet ein platziertes Symbol `cable_shield` an einen Schirm, dessen Anschluss es dann zeichnet. `shielded` und
`shield_ends` einer älteren Datei werden zu diesem Schirm. Ein eingefügtes Kabel führt keine Verbindung. Die Prüfung `cable_cores`
meldet eine Ader, deren Verbindung nicht gezeichnet ist, eine Verbindung, die zwei Adern führen,
und Daten oder einen Gruppenschirm an einer Ader, die das Kabel nicht hat. Leiter behalten
`cable` und `core`, bis stattdessen die Adern gelesen werden.
`set_core_values` gibt einer Ader eigene `color` und `cross_section`, die die Verbindung liest, die
sie führt, wo deren Leiter keine setzen (leer: die Farbe, die ihre Bezeichnung nennt, und der
Querschnitt des Kabels). `set_core_pairs` legt fest, welche Adern miteinander verseilt sind: `pairs` gibt den Paarindex jeder
Ader in ihrer Reihenfolge (`1 1 2 2`, `-` für keinen), `size` gruppiert sie (2 für Paare, 4 für Sternvierer; Schutzleiter und
übrige Adern sind in keinem). `list_cable_cores` und `list_connections` geben ihn als `pair` aus, und `cable_cores` meldet ein
Paar aus einer Ader. Ein Verbindungsdefinitionspunkt verlangt ein Paar mit `pair` (`ConnDef.pair`): `reassign_cores` gibt `pair` als
`reason` an, wo keine Ader davon da ist, und `list_connections` gibt das Verlangte als `pair_asked` aus. `unused_cores` listet die Adern eines Kabels, die keine Verbindung führen.
`select_line` wählt den Artikel eines Kabels aus einer Vorauswahlliste (`parts`, in ihrer
Reihenfolge; ohne sie die Kabelartikel mit mindestens dem Querschnitt des Kabels, der nächstliegende
und dann die wenigsten Adern zuerst): den ersten mit genug Adern
für die benutzten Adern und `spares`; eine Ader, deren Bezeichnung der Artikel nicht hat, nimmt
eine freie. `reassign_cores` legt die Verbindungen eines Kabels auf Adern ihrer Art, Farbe und ihres Querschnitts
(`all`, `dry_run`) und nennt in `not_fitting` die, zu denen keine Ader passt. `standard_cable` (`part`; leer: keines) zeigt und setzt das Kabel, dessen Adern `add_cable_definition` den gekreuzten
Verbindungen gibt, ohne seinen Artikel und Typ.
`generate_lines` erzeugt für jedes
Gerätepaar, dessen Verbindungen kein Kabel haben,
ein Kabel mit dem nächsten freien BMK und einer Ader je Verbindung (die angegebenen
`connections`, sonst die zwischen Geräten verschiedener Einbauorte, die in keinem Kabelbaum sind), mit `dry_run`; der
Schutzleiter nimmt die Ader `GNYE`, und quer über die Leitungen wird eine Kabeldefinitionslinie gezeichnet, außer
`draw` ist `false`. `pages` beschränkt es auf Verbindungen dieser Seiten, `devices` nimmt alle Verbindungen dieser
Geräte, `per_function` erzeugt ein Kabel je Symbol eines Geräts. Ein weiterer Lauf ersetzt, was der Lauf davor
erzeugt hat (`generated` in `list_cables`), und behält dessen BMK, Artikel und Länge; `delete_generated_cables`
entfernt es, und `keep_generated_cables` macht es zu einem manuellen Kabel, das kein Lauf anfasst.
Kabel auf freigegebenen Seiten bleiben (`released`), und Verbindungen, die auf einer enden, werden nur gezählt
(`connections_on_released_pages`).
`number_cables` gibt den Kabeln neue BMK in der Reihenfolge der Zeichnung, je Struktur und Kennbuchstaben
(`start`, `step`, `keep_existing`: nur BMK mit Fragezeichen, `keep_letters`: an, außer `false`, `manual_first`, `by_ends`, `cables`,
`dry_run`); Kabel freigegebener Seiten behalten ihres (`released`). `cable_selection` zeigt und setzt die Vorauswahlliste des Projekts (`list` aus Objekten mit `part` und
`max_voltage`, `spares`, `spares_from`), die auch `select_line` nimmt; `select_cable_parts` wählt daraus die Artikel
der erzeugten Kabel (`cables`, `manual`: auch von Hand angelegte, `dry_run`) und nennt in `not_verified`, was wegen
fehlender Daten nicht verglichen wurde. Ein Kabel mit `manual_part` (`set_cable`) bleibt unberührt.
`cable_end_rules` zeigt und setzt die Regeln, die sagen, welches Ende eines Kabels seine Quelle ist (`rules`:
Objekte mit `by`, einem von `terminal`, `structure`, `letters` und `tag`, `letters` und `end`; `default`);
`set_cable` mit `exchange_ends` dreht ein Kabel um, und `list_cables` nennt die Betriebsmittel an `source` und `target`.
`generate_lines` nummeriert und wählt im selben Schritt mit `number` und `select`. Die Prüfung
`core_count_mismatch` meldet ein Kabel, dessen Aderzahl von den Adern seines Artikels abweicht.
`cable_length_unit` (`unit`: `m` oder `ft`) zeigt und setzt die Einheit, in der das Fenster *Kabel* und die Kabelauswertungen Längen zeigen; die Befehle nehmen und liefern Meter.
`voltage` von `add_cable` und `set_cable` ist die Bemessungsspannung eines Kabels; `list_cable_voltages` vergleicht sie mit den Potenzialen seiner Verbindungen (`status`: `pass`, `fail`, `not_verified`), ebenso die Prüfung `cable_voltage`.
Eine Leitung bündelt ein Medium (`media` von `add_cable` und `set_cable`: `cable`, `conduit`, `pipe`, `hose`
oder `busbar`). Die Adern einer Rohr- oder Schlauchleitung führen Schläuche, über den `key` von `list_hoses`,
und lehnen eine elektrische Verbindung ab, wie ein Kabel einen Schlauch ablehnt; ein Schlauch auf einer Ader
nimmt die Kennzeichnung der Leitung als Nummer (`-H1`, mit der Ader, `-H1:2`, wo die Leitung mehrere hat).
`cable_cores` meldet eine Ader auf einer Verbindung des anderen Mediums.
Ein Kabelbaum besitzt Leitungen (D-AG26): seine `lines` (IDs von Leitungen) und seine einzelnen `wires` (Schlüssel von
Verbindungen, die keine Leitung führt) ersetzen die `connections` einer älteren Datei, die beim Öffnen auf sie verschoben
werden. `set_harness_line` (`harness`, `line`, `remove`) macht eine Leitung zum Mitglied, sodass die Verbindungen ihrer
Adern Leitungen des Kabelbaums sind; `list_harnesses` listet seine `lines`. Eine Verbindung, die eine Ader führt, kommt
mit ihrer ganzen Leitung in einen Kabelbaum. `create_harness` (`tag`, sonst das nächste freie Kennzeichen in `structure`),
`edit_harness` (`tag`, `description`, `part`, `length`) und `delete_harness` legen einen Kabelbaum an, ändern und löschen
ihn; `assign_harness` (`harness`, `connections`) nimmt Verbindungen in ihn auf, jede mit ihren beiden Enden
(`-S1:13|-K1:A1`) oder ihrem Schlüssel und durch Semikolon getrennt, und nimmt sie mit leerem `harness` heraus.
`place_harness` (`harness`, `enclosure`) legt einen Kabelbaum in ein Gehäuse, sodass seine gespeicherte Topologie sich
mit ihm bewegt und die Knoten seiner Steckverbinder auf ihren Geräten stehen, und `release_harness` nimmt ihn wieder heraus.
Die Nummer einer Verbindung steht auf ihren Definitionspunkten (gesetzte Punkte zuerst: auf
einer Verbindung zwischen zwei Anschlüssen der entlang der Leiter näher an ihrer Quelle,
sonst die kleinste ID); die Prüfung `conflicting_definition_points` meldet eine Verbindung,
deren gesetzte Punkte verschiedene Werte geben (sie ersetzt die Prüfung
`connection_definitions`). Auf ihren Leitern steht keine Nummer: Setzen oder Ändern eines Punkts schreibt seine
übrigen Werte auf die Leiter (`wires_changed` zählt sie), nicht aber seine Nummer.
`update_wire number=` und die Leiternummerierung schreiben die Nummer auf die Punkte der
Verbindung; eine Verbindung ohne Punkt erhält einen Punkt für ihre Nummer (`hidden: true`,
nur als Leiternummer gezeichnet). Die Leiternummern einer älteren Datei gehen beim Öffnen
auf solche Punkte über.
`get_page`, `trace_wire_routes` und `update_wire` antworten mit der Nummer der Punkte.
Wenn `route_traced` false ist, ist die Leiterliste der bisherige netzweite
Geltungsbereich der Eigenschaften, kein nachgewiesener Pfad von Punkt zu Punkt. Seiten
mit expliziten Verbindungsknoten halten leiterlokale Eckpunkte getrennt, bis ein
gültiger Endpunkt, Verbindungsknoten oder gerichteter Anschlusskontakt sie verbindet.
Diese Regeln gelten auch, wenn eine Kreuzung über einen anderen Weg zu einem Netz
gehört.

`trace_wire_routes` nimmt `routes: {"pairs": [{"from": {"symbol": 12, "pin": 0},
"to": {"symbol": 34, "pin": 0}}]}` an und liefert ein geordnetes Ergebnis für jedes
Paar. Es verfolgt exakte lokale gezeichnete Endpunkte, einschließlich virtueller
Unterbrechungspunkte, ohne zwischen gleichen Potenzial- oder Unterbrechungsnamen zu
springen. Jedes Ergebnis hat `route_traced` und `wires` mit nativen Seiten-/Segment-IDs
und ihren Leitereigenschaften. Dies prüft einen bestimmten Abzweig, auch wenn die
physische Verdrahtungsliste einen anderen gültigen Pfad durch ein benanntes Netz wählt.
Ein ungültiger oder nicht verbundener Endpunkt hat keinen verfolgten Weg.

### Vollständige SPS-Modulkanäle

Das Projektmerkmal `multi_channel_plc` gibt `UserSymbol.plc_channels` bekannt, das auch `list_symbols` ausgibt. Jede Kanaldefinition enthält einen stabilen `key`, einen nullbasierten richtungsbezogenen `index`, eine optionale Richtung `input`, `analog`, `data_type`, `designation`, nullbasierte physische `pins` und einen optionalen `signal_pin`. Bestehende einkanalige Metadaten `plc_channel` werden weiter unterstützt. Ein einzelner SPS-Anschlusspunkt ohne Kanäle (`plc_in`, `plc_out`, `plc_ai`, `plc_ao` und ihre Kopien) gibt Richtung und Signal in `UserSymbol.plc_point` an: `digital_input`, `digital_output`, `analog_input` oder `analog_output`, das auch `list_symbols` ausgibt.

Instanzwerte von Kanälen verwenden die einsbasierten Eigenschaftsschlüssel `function.plc_address[1]`, `function.plc_symbol[1]`, `function.plc_comment[1]` und `function.plc_data_type[1]`. Bibliotheksdefinitionen sollten konfigurierte Adressen und Signalnamen leer lassen. Eigenschaftsblöcke können auf diese Schlüssel verweisen, um die aktuelle Konfiguration zu zeigen. `get_plc_points` liefert eine Zeile je Kanal mit seinen physischen Anschlussindizes; `set_plc_channel` bearbeitet einen Kanal über eine Symbol-ID und einen nullbasierten Kanalindex. Zeilenschlüssel der SPS-Tabelle verwenden `symbol_id:channel_index` für vollständige Module und behalten numerische Symbol-IDs für einzelne Punkte alter Art. Leere und richtungslose Kanäle sind von SPS-Variablenexporten ausgenommen.

### Verknüpfte Darstellungen von SPS-Kanälen

Das Merkmal `linked_plc_channels` fügt `SymbolInst.plc_bindings` hinzu, eine Map von nullbasierten Kanalindizes auf `{group, primary}`. Eine nicht leere Gruppe kennzeichnet denselben logischen Kanal über Darstellungen mit demselben vollen Betriebsmittelkennzeichen hinweg. Setzen Sie `primary` an der elektrischen Darstellung, deren physische Anschlüsse und Ort für die E/A-Navigation verwendet werden sollen. Verschiedene volle Betriebsmittelkennzeichen halten kopierte Betriebsmittel unabhängig.

Die SPS-Übersicht, Hardwarezählungen, Tabellen und Variablenexporte verwenden logische Kanäle. Kanalbearbeitungen, Bearbeitungen indizierter Kanaleigenschaften, die Neuadressierung von Karten und der Import von Symboltabellen aktualisieren alle verknüpften Ansichten; eine freigegebene Ansicht weist die ganze Kanalbearbeitung zurück. Bestehende gestaltete Werte bleiben an jeder Ansicht gespeichert. Leere gezeigte Felder können auf eine andere verknüpfte Ansicht zurückfallen. `get_plc_points` liefert standardmäßig logische E/A-Zeilen; `representations:true` liefert alle Schaltplandarstellungen mit ihren eigenen gespeicherten Werten, physischen Anschlussindizes und Bindungsmetadaten zur verlustfreien Importprüfung.

Das Merkmal `plc_channel_indices` fügt den optionalen `ChannelBinding.index` hinzu, die kartenbezogene Hardware-Kanalnummer. Speichern Sie die Hardwarenummer der Modulübersicht an jeder verknüpften Ansicht, auch wenn eine elektrische Ansicht nur einen lokalen Kanal enthält. `get_plc_points.hardware_index` gibt diese Nummer getrennt vom symbollokalen Index `channel` aus, den `set_plc_channel` verwendet. Die Neuadressierung und die logische Kanalbezeichnung verwenden die Hardwarenummer. Ältere Bindungen ohne explizite Nummer fallen auf die vollständigste verknüpfte Moduldefinition zurück, sodass fortgeführte Projekte nach dem Umordnen von Blättern nutzbar bleiben.

Artikel, die vollständige SPS-Module darstellen, verwenden ein `FunctionTemplate` je Kanal, mit `PlcInput`, `PlcOutput`, `PlcAnalogInput` oder `PlcAnalogOutput` und den physischen Anschlussbezeichnungen dieses Kanals. Lassen Sie wiederverwendbare Signalbeschreibungen leer. Die native Funktionsverwendung und Reserveberechnungen zählen verknüpfte Schaltplankanäle einmal und schließen Schaltschrankgrafik aus. `list_device_descriptions` enthält analoge Funktionskapazitäten; `list_unplaced` erkennt belegte Modulkanäle über die Hardware-Identität, unabhängig vom konfigurierten Adresstext.

`set_plc_card` erhält gestaltete Kanaladressen bei Änderungen, die nur Metadaten betreffen. Die Angabe von `start_byte`, `output_byte`, `readdress:true` oder eines Rockwell-`slot` baut die Adressen aus der Konfiguration neu auf. Eine importierte Kopfbeschreibung mit leeren Ports und ohne konfigurierten Bus behält eine leere Portliste; sie erhält keine abgeleitete PROFINET-Schnittstelle.

Baugruppenträger sind Zeilen ihrer Station (`racks` einer Station in `get_plc_hardware`: Nummer, Steckplätze, Teil). `set_rack` legt einen an oder ändert ihn, `remove_rack` entfernt ihn und lässt seine Karten ohne Baugruppenträger an der Station. Eine Karte verweist über eine verborgene ID auf ihren Baugruppenträger; `set_plc_card` nimmt die Nummer des Baugruppenträgers der Station der Karte und legt ihn an, wenn die Station keinen mit dieser Nummer hat. `plc_hardware` meldet eine Karte auf einem Baugruppenträger, den ihre Station nicht hat, und einen Steckplatz jenseits der Steckplätze ihres Baugruppenträgers.

Die SPS-Struktur (F10.1): `set_configuration_project` legt ein Konfigurationsprojekt an, benennt es um oder entfernt es; es fasst Stationen für einen Austausch zusammen (`configurations` in `get_plc_hardware`). `set_station` nimmt es als `configuration` beim Namen, und eine Station verweist über eine verborgene ID darauf. `set_plc_card` setzt die Strukturdaten einer Karte: `cpu` mit ihrem `cpu_name`, `bus_coupler`, `power_supply`, `bus_distributor` und `on_head` (auf der Kopfstation ihres Baugruppenträgers; eine Kopfstation ist eine Karte mit der CPU oder dem Buskoppler), und weist eine Kennzeichnung zurück, die kein SPS-Gerät ist (ein SPS-Kasten des Schaltplans, eine eingerichtete Karte oder ein Betriebsmittel mit einem SPS-Artikel). `set_plc_subdevice` bearbeitet bis zu 12 Untergeräte einer Karte über ihren Index (Name, Position, Startbytes, Datenlängen, Sicherheitsadressen, Typbezeichnung, Index in der Datei mit seinem Präfix `D/`, `R/`, `DAP/` oder `M/`). Die Karten eines Baugruppenträgers stehen in der Reihenfolge seiner Tabelle (`cards` eines Baugruppenträgers): `move_plc_card` setzt eine vor eine andere, `number_rack` nummeriert ihre Steckplätze in dieser Reihenfolge ab `start` mit `step`; der Bericht `plc_racks` listet die Karten jedes Baugruppenträgers in dieser Reihenfolge mit Steckplatz, Typbezeichnung, Kartenname (`description` von `set_plc_card`) und Rollen. Namen von Konfigurationsprojekten und CPUs enthalten keinen Punkt. `plc_hardware` meldet ein Konfigurationsprojekt ohne CPU auf einem Hauptbaugruppenträger, eine CPU ohne Namen, einen doppelt verwendeten CPU-Namen, eine Karte auf einer Kopfstation, die ihr Baugruppenträger nicht hat, und Untergeräte ohne Name oder Position oder mit doppeltem Index oder doppelter Position.

SPS-Anschlüsse und Antriebe (F10.1): `set_plc_point` setzt die Funktionsdefinitionsgruppe eines SPS-Anschlusses (`group`: `io`, `power_supply`, `card_supply` oder `variable`, die Eigenschaft `plc.function_group`) und das Untergerät seiner Karte, zu dem er gehört (`subdevice`, 1 bis 12, `plc.subdevice`). Ein Versorgungsanschluss (`power_supply`, `card_supply`) hat keine Richtung und erhält keine Adresse: `get_plc_points` listet ihn mit der Art `PS` oder `CS`, und mehrere davon dürfen eine Beschreibung teilen. Eine Karte wird ab ihrem Startbyte adressiert, die Anschlüsse eines Untergeräts ab den Startbytes des Untergeräts; die eines Untergeräts ohne Startbytes zählen mit der Karte (`readdress`). `set_drive` nimmt eine Funktion über einen Namen in einen Antrieb auf (`function.drive[1]` bis `function.drive[64]`) oder aus einem heraus und setzt ihren Gerätetyp (`function.drive_device_type`; eine Funktion ohne eigenen zeigt den ihres Artikels, `part.drive_device_type`); `get_drives` listet die Antriebe mit ihren Funktionen. `plc_hardware` meldet einen Anschluss, der ein Untergerät nennt, das seine Karte nicht hat.

SPS-Kanäle (F10.2): `set_plc_point` setzt auch die Kanalbezeichnung eines Anschlusses (`channel`, die Eigenschaft `plc.channel_designation`), seinen Signaltyp (`signal_type`: `DI`, `DO`, `AI`, `AO`, `F-DI`, `F-DO` oder zwei davon wie `DI/DO` für einen Multifunktionsanschluss, `plc.signal_type`), seinen Signalbereich (`signal_range`, `plc.signal_range`) und seinen Datentyp (`data_type`, `plc.data_type`). Ein Anschluss ohne eigenen Wert zeigt den des Anschlusses, den seine Karte mit seiner Bezeichnung behält, dann den der Funktionsschablone des Artikels der Karte, die er füllt: Eine Schablone hat die optionalen Felder `channel`, `signal_type`, `signal_range` und `data_type`. `get_plc_points` gibt `signal_type`, `signal_range` und `placed` aus; ein Anschluss mit zwei Funktionen hat die Art beider (`DI/DO`), Richtung und Adresse bleiben die seines Symbols. `set_plc_card_point` behält einen Anschluss auf einer Karte ohne platziertes Symbol (`card`, `designation` eindeutig auf der Karte, Kanaldaten, `address`, `symbolic`, `comment`; `remove`): `get_plc_points` führt ihn mit `placed: false` auf, und die unplatzierten Funktionen bieten ihn an, bis ein Anschluss der Karte mit seiner Bezeichnung platziert ist. Die offenen SPS-Funktionen des Artikels einer Karte ohne Gerätebeschreibung werden dort ebenfalls angeboten, mit Kanal und Signalbereich. `set_plc_free_address` behält eine freie symbolische Adresse auf einer Karte (F10.6): einen Zustand ohne Kanal oder Anschluss (`symbolic`, `address` wie `M10.0` oder `MW20`, `data_type`, `comment`; `new_symbolic`, `remove`). `get_plc_hardware` führt sie als `free_addresses` der Baugruppe auf; die Exporte Symboltabelle, IEC 61131-3, TIA Portal, STEP 7 und PLCnext schreiben sie, und der Import einer Symboltabelle übernimmt ihren Namen und Kommentar.

Sicherheitskanäle, Versorgungsanschlüsse und Übernahme des Kennzeichens (F10.2): Die fehlersicheren Anschlüsse einer Karte (Signaltyp `F-DI` oder `F-DO` oder die Eigenschaft `plc.fail_safe`) mit gleicher Kanalbezeichnung sind ein Sicherheitskanalpaar, dessen einer Anschluss der aktive ist (`set_plc_point` `active`, die Eigenschaft `plc.active_channel`); `get_plc_points` gibt `fail_safe` und `active` aus. `terminal_strips_and_plc` meldet ein Paar ohne aktiven Anschluss oder mit mehreren; die Anschlüsse eines Paars teilen ihre symbolische Adresse, die kein anderer Anschluss und kein anderes Paar verwenden darf. Ein Versorgungsanschluss (`power_supply`) ohne eigene Kanalbezeichnung zeigt den Kanal des nächsten E/A-Anschlusses seiner Karte über ihm auf seiner Seite. Ein einzelner SPS-Anschluss übernimmt beim Platzieren die Karte der Gerätebox, in der er liegt, dann die des SPS-Symbols in der Suchrichtung der Seite (`page.search_direction`, `project.search_direction`), dann die zuletzt platzierte Karte.

Symbolische Adressen (F10.6): Ein SPS-Anschluss hat drei symbolische Adressen. Die eingegebene (`symbolic` von `set_plc_point`, die Eigenschaft `plc.symbolic`) geht der ermittelten vor; angezeigt wird die eingegebene, sonst die ermittelte, und die Exporte der Symboltabelle, die SPS-Auswertungen und die Prüfung doppelt verwendeter symbolischer Adressen nehmen die angezeigte. Mit der Projekteinstellung `project.plc_symbolic_automatic` (`set_setting`) ermittelt die Zielverfolgung sie: das Kennzeichen des Geräts, zu dem die Verbindung des Anschlusses über Klemmen und Stecker führt, sonst die zuletzt erreichte Klemme oder den Stecker. Mit `project.plc_symbolic_fallback` erhält ein Anschluss, dessen Suche nichts findet, seine Adresse. `target_search: false` (die Eigenschaft `plc.no_target_search`) überspringt die Suche, sodass der Ersatz gilt. `get_plc_points` gibt `symbolic` (die angezeigte), `symbolic_entered` und `symbolic_determined` aus. Ein Eingang sucht einen Sensor, Schalter oder Kontakt und übergeht Aktoren, ein Ausgang umgekehrt, außer `project.plc_targets_alike` ist eingeschaltet. Eine neue Station erhält das Adressschema aus `project.plc_scheme` (`siemens`, `iec` oder `rockwell`), wenn keines angegeben ist (F10.9). Der Editor zeigt diese Einstellungen unter *Einstellungen › SPS*. Eine symbolische Adresse kann in einem benutzerdefinierten Datentyp des SPS-Programms liegen: `udt_name` und `udt_type` von `set_plc_point` (die Eigenschaften `plc.udt_name` und `plc.udt_type`, ohne Punkt). `get_plc_points` gibt die ganze Adresse als `symbolic_full` aus (`Motor1.Start`); sie muss in ihrem Adressraum eindeutig sein und benennt die Variablen der Exporte.

Adressbereiche (`areas` eines Moduls in `get_plc_hardware`, als `I0:16`: Eingänge oder Ausgänge, Anfangsbyte, Größe in Bit) werden aus den Anfangsbytes und der Beschreibung einer Karte abgeleitet. `set_plc_card` nimmt `areas`, um sie zu speichern, was auch die Anfangsbytes setzt; ein neues Anfangsbyte verschiebt gespeicherte Bereiche mit, und ein leerer Text kehrt zu den abgeleiteten zurück. `plc_hardware` meldet zwei Karten eines Adressraums, deren Bereiche ein Bit teilen. `terminal_strips_and_plc` meldet eine symbolische Adresse, die von mehr als einem Punkt eines Adressraums verwendet wird, ohne Rücksicht auf Groß- und Kleinschreibung.

Ein Antrieb, eine Ventilinsel oder ein Umrichter an einem Bus, der keine Station ist, hat eigene Busports (`bus_ports` in `get_plc_hardware`: Betriebsmittel, Port, Art, Bussystem, Adresse). `set_bus_port` legt einen an oder ändert ihn, `remove_bus_port` entfernt ihn mit seinen Verbindungen. `connect_ports` und `disconnect_port` nehmen einen Port als `station:port` oder `device:port`; ein Port ohne Bussystem kommt zu dem seiner Verbindung. `plc_hardware` prüft diese Betriebsmittel wie Stationen: eine doppelt verwendete Adresse, ein nicht verbundenes Betriebsmittel, ein Port einer anderen Busart. AutomationML-Dateien enthalten nur Stationen.

Die Umwandlung des Stationsschemas schließt digitale Kanäle vollständiger Module und ihre verknüpften Darstellungen ein. Sie behält jeden konfigurierten Adressversatz und Signalnamen. Eigener Adresstext, der keine unterstützte digitale Adresse ist, bleibt unverändert.

Das Merkmal `explicit_panel_mounts` unterstützt `EnclosureKind::Assembly`, eine offene Montagefläche ohne implizite Hüllen- oder Plattengeometrie, und `ItemKind::MountingPlate`, ein explizites Element mit gestalteter Position, Größe und Dicke. Explizite Plattenelemente unterdrücken auch die Standardplatte eines Schaltschranks. Koordinaten bleiben im gemeinsamen Bezugssystem des Gehäuses. `PanelItem.mounted_on` verweist auf ein anderes Element im selben Gehäuse; `mounting_explicit:true` unterscheidet ein explizit freies Element von der abgeleiteten Schienenplatzierung alter Art. `rail_mount_override:true` behält den Bezugspunkt der Instanz über das native Laden und die Artikelaktualisierung hinweg. `rail_vertical:true` misst den Bezugspunkt quer zur Schiene entlang x statt y.

Verwenden Sie `add_enclosure` / `set_enclosure` mit `assembly:true`, `place_mounting_plate` und `set_panel_item` mit `mounted_on`, Abmessungen, `rail_offset`, `clip_on`, `rail_vertical` und `rail_mount_override`. Verschiebungen und Tiefenänderungen des Trägers nehmen Nachkommen einmal mit, einschließlich verschachtelter Träger. Explizit gelöste Elemente behalten ihre Position. Elementlisten geben die Montagefelder aus. Portable Kopien und Musterkopien ordnen interne Montageverweise neu zu; das Löschen eines Trägers löst überlebende Kinder. Sowohl waagerechte als auch senkrechte Schienen unterstützen Fangen und Anordnen. Ursprüngliche Projektdaten ohne diese optionalen Felder behalten das Verhalten alter Art.

`list_mounting_points` listet die Montagepunkte eines Gehäuses mit ihrer Lage auf der Fläche: die der Schienen (`line`, `start`, `center`, `end`) und die neun Punkte (`top_left`, `top`, `top_right`, `left`, `middle`, `right`, `bottom_left`, `bottom`, `bottom_right`) der Montageplatten und, als `id` 0 mit ihrer `face`, der Flächen innerhalb ihrer Kantung. Dazu kommen die Anfasspunkte der Betriebsmittel an der Rastung (`start`, `center`, `end`). Mit einer `id` gibt es alle Anfasspunkte und Montagepunkte dieses Elements: die neun Punkte seiner Rückseite und seiner Vorderseite und die Bohrungen seines Artikels (`hole1`, `hole2`, …). `mount_panel_item` legt einen Anfasspunkt (`handle`) auf einen Montagepunkt (`receiver`) des Elements `support` oder mit `support` 0 der Fläche. `start`, `center` und `end` rasten ein Betriebsmittel auf eine Schiene (standardmäßig die nächste; auch `rail` nennt sie) oder auf ihre Linie (`line`) im Abstand `offset` in mm. Jeder andere Anfasspunkt kommt auf einen Punkt einer Fläche, einer Montageplatte, eines Betriebsmittels oder eines Zubehörs; die Mitte des Elements muss dabei auf diesem Träger liegen. Das Element behält das Paar (`handle`, `receiver`), wenn sein Träger verschoben wird, und verliert es, wenn es selbst vom Punkt weg verschoben wird; `holds` sagt, ob die beiden Punkte noch aufeinander liegen.

`set_part_mounting` gibt einem Artikel des Projekts die Montagepunkte seines Herstellers: `points` ist eine Liste wie `handle foot 10/95/0; receiver front 0/0/60 45 x 90`, jeweils `handle` (Anfasspunkt) oder `receiver` (Montagepunkt) mit einem Namen und dem Ort `x/y/z` in mm von der linken oberen Kante der Rückseite des Artikels (`y` nach unten, `z` nach vorn). Einer mit einer Größe ist eine Platzierungsfläche. Die Antwort enthält die Schlüssel: `point:foot` für einen Punkt, `area:front:top_left` und so weiter für die neun Punkte einer Fläche. Jedes Element des Artikels hat sie neben den eingebauten Punkten, mit ihm gedreht. Auf einem Punkt seines Artikels darf ein Element auch stehen, wenn seine Mitte nicht auf dem Träger liegt. Ein Anfasspunkt vor der Rückseite des Elements lässt das Element um diese Tiefe in den Träger ein. In den Artikeldaten steht die Liste als `mounting_data.points`, die CSV-Spalte heißt `Mounting points`.

`add_constraint` legt fest, wie Punkte zweier Elemente eines Gehäuses zueinander liegen: `coincide`, `align`, `distance`, `offset`, `angle` oder `fix` für ein Element, das bleibt, wo es ist. Ein `point` ist `origin` (die linke obere Ecke auf der Montagefläche), `start`, `center` oder `end` einer Schiene oder einer Schienenrastung oder einer der neun Punkte oder eine Bohrung der Rückseite des Elements; eine `axis` ist eine Richtung im Gehäuse. Ohne `value` gilt der jetzige Wert. `list_constraints` gibt den gemessenen Wert und den Zustand `state` (`satisfied`, `broken`). Kein Element folgt einer Bedingung: Die Prüfung `layout_constraints` warnt vor einer nicht erfüllten, außer `driving` ist false, und vor einer, deren Element gelöscht wurde. `edit_constraint` und `delete_constraint` ändern und entfernen sie.

`add_panel_dimension` zeichnet eine Bemaßung (`kind`: `horizontal`, `vertical` oder `aligned`) auf eine Fläche (`face`) eines Gehäuses. Jedes Ende ist eine Lage in mm (`x1`, `y1` und `x2`, `y2`) oder ein Punkt eines Elements (`item`, `point` und `other`, `other_point`; Element 0 ist die Fläche), dem es dann folgt. `offset` ist der Abstand der Linie vom ersten Punkt. `list_panel_dimensions` gibt die `length` in mm und den `text` in den Einheiten des Aufbaus aus, die `set_layout_units` festlegt: `mm`, `in` oder `fraction`. Alle anderen Befehle bleiben bei mm.

`save_layout_view` legt eine Ansicht der 3D-Ansicht unter dem Namen `view` ab: ihr Gehäuse (`enclosure`), die Blickrichtung (`yaw` und `pitch` in Grad), den Abstand `distance` in mm vom betrachteten Punkt (`x`, `y`, `z`) und die eingeschalteten Ansichtseinstellungen (`shown`). Ohne `distance` wird alles Gezeigte eingepasst. `section_axis`, `section_at` und `section_flip` schneiden sie an einer Ebene auf. Eine Ansicht gleichen Namens wird ersetzt. `set_layout_view` gibt ihr einen neuen Namen (`new_name`) oder macht sie zur Startansicht (`home`) ihres Gehäuses, `delete_layout_view` löscht sie und `list_layout_views` listet alle auf. Nur der Editor zeigt eine Ansicht.

Ein Element eines Betriebsmittels im Schaltschrankaufbau steht in `list_placements` zweimal (Roadmap 2.26), als `panel_2d` und als `layout_3d`, beide mit derselben `id`: Es ist ein Element, und eine Änderung daran zeigt sich in beiden. Die Zeile `layout_3d` hat zusätzlich seine Lage `pose` im Gehäuse, seine Größe `size` entlang der eigenen Achsen, `support` mit der `id` der Schiene, der Platte oder des Betriebsmittels, worauf es montiert ist, und der Lage dazu, und `room` mit dem Namen `name` des Raums, in dem das Gehäuse steht, und der Lage darin; `support` und `room` sind sonst `null`. Eine Lage ist ein Ort `at` in mm und eine Drehung `rotation` als Quaternion `[x, y, z, w]`, in den Koordinaten der 3D-Ansicht: x nach rechts, y vom Boden des Gehäuses nach oben, z nach vorne. Die eigenen Achsen beginnen an der linken unteren hinteren Ecke; bei einer Schiene läuft x an ihr entlang. Ein Client, der Elemente zählt, zählt jede `id` einmal.

Das Merkmal `individual_panel_terminals` fügt `PanelItem.terminal` hinzu: Eine nicht leere Bezeichnung bindet eine Grundfläche und ihren eigenen Artikel an eine Klemme einer Leiste. Leer behält das Layout der ganzen Leiste. Physische Punkte, 3D-Netze, virtuelle Verdrahtung und 3D-Kabelendpunkte lösen jede Klemme getrennt auf; mehrdeutige wiederholte Platzierungen wählen kein beliebiges Element. Funktionsspezifisch gewählte Artikel bestimmen auch das Layout der Klemmenleiste. `place_panel_device` erstellt ein explizit bemaßtes Betriebsmittel oder eine Klemme; `set_panel_item` kann seine Klemmenbezeichnung bearbeiten. `place_panel_device` weist ein ganzes Betriebsmittel oder eine Klemme ab, die bereits platziert sind; Grundflächen mit `single_part` oder ohne Kennzeichen dürfen sich wiederholen. `get_panel_points` gibt erzeugte oder exakte physische Punkte über die gemeinsame API aus.

Das Merkmal `explicit_panel_geometry` behält `PanelItem.single_part`: Die Grundfläche stellt nur ihren eigenen Katalogartikel dar, auch ohne Klemmenbezeichnung. Fehlende Katalogabmessungen können mit der Grundfläche der Instanz nicht exakte Anschlusspunkte erzeugen, ohne den Katalog umzuschreiben. Mehrere physische Ansichten werden nur dann über den gewählten Artikel aufgelöst, wenn er eindeutig ist. `Enclosure.no_implicit_plate` unterdrückt die Standardplatte, während `mounting_origin: [x,y,z]` einen expliziten Bezugspunkt der Montagefläche in Gehäusekoordinaten angibt. Offene Baugruppen haben standardmäßig den Bezugspunkt null und die volle Ausdehnung der Fläche; ihre Verlegeräume haben keine Schaltschrankwände. Die Befehle zum Hinzufügen/Setzen von Gehäusen stellen `implicit_plate`, `mounting_origin` (Objekt mit x/y/z; leer setzt zurück), `mounting_size` (Objekt mit width/height für eine Platte, die nicht zentriert ist; leer setzt zurück) und `door_hinge` (`left` oder `right`, die Kante, an der die Tür von vorn gesehen angeschlagen ist) bereit, und die Befehle zum Platzieren/Bearbeiten von Betriebsmitteln stellen `single_part` bereit. Explizite Platten tragen ihren eigenen Artikel zur Materialliste bei.

`similar_enclosures` listet die zehn Schränke des Projekts, die einem Schrank `enclosure` am ähnlichsten sind, jeden mit seiner `id`, seinem `percent`, den `pairs` zusammengehöriger Elemente und der Anzahl seiner `items`. `take_over_enclosure` gibt einem Schrank die Montageebenen, die Plattenfläche und die Einstellungen von Elementen einer Vorlage `template` (der Name oder die `id` eines Schranks), die ihm fehlen. Die Antwort nennt die neuen `planes`, ob die `plate` gesetzt wurde, die `items_changed` und in `open`, was von Hand zu tun bleibt, jeweils mit einem Grund `reason` und den IDs seiner `items`.

Das Merkmal `mounting_planes` behält `Enclosure.planes`, die Montageebenen eines Schaltschranks (`id`, `name`, `kind` `plate`, `partition` oder `swing_frame`, die Fläche `base`, zu der sie parallel liegen, `x`, `y`, `w`, `h`, `distance`, `thickness`, `part`, `standoff` (leer: der Katalog-Abstandsbolzen in der Länge von `distance`), `hinge`), und den Flächenwert `{"Plane":[id, side]}` der Elemente auf Seite 0 oder 1 einer solchen Ebene; ihre Koordinaten werden auf dem Blech gemessen, wie diese Seite gesehen wird. Verwenden Sie `add_mounting_plane`, `set_mounting_plane`, `remove_mounting_plane` und `list_mounting_planes` sowie die Flächenschlüssel `plane1a`, `plane1b`, … überall, wo ein Befehl eine `face` annimmt; `mount_in_rack` nimmt `side` `rear` für die hinteren Schienen eines 19-Zoll-Racks an. Ein Host ohne das Merkmal kann ein Projekt mit Montageebenen nicht lesen.

Das Merkmal `internal_separation` ergänzt die Ebenenart `barrier` (eine Abdeckung aus Isolierstoff, die den Schrank wie eine `partition` unterteilt) und `Enclosure.separation`, die Form der inneren Unterteilung eines Schranks nach IEC 61439-2 (`Form1`, `Form2a`, `Form2b`, `Form3a`, `Form3b`, `Form4a`, `Form4b`; fehlt: nicht angegeben). Dazu dienen `set_enclosure` mit `separation` (`2b`, leer zum Entfernen) und `list_compartments`; die Prüfung `separation` meldet, was die Form nicht zulässt. Ein Host ohne das Merkmal kann ein Projekt mit Abdeckungen nicht lesen.


Das Merkmal `cached_impossible_routes` fügt `layout.routing.reuse_failed_searches` hinzu (Standard false), das auch der Befehl `routing_rules` bereitstellt. Ein Projekt kann unmögliche Ergebnisse der Vorabsuche nach Änderungen der Kanalfüllung ausdrücklich behalten, statt erschöpfende Suchen zu wiederholen. Gewöhnliche Projekte behalten das bisherige Wiederholungsverhalten. Erfolgreiche zwischengespeicherte Wege erfordern weiterhin Kapazitäts- und Abstandsprüfungen.

Das Merkmal `literal_part_quantities` fügt `PartRef.total` hinzu. Ein Wert true macht
`count` zur wörtlichen Menge für das ganze Betriebsmittel bzw. die ganze Leiste
(einschließlich einer expliziten Null), statt Klemmenartikel mit den Positionen der
Leiste zu multiplizieren. Der Standard false erhält die Zählung alter Art,
einschließlich des alten Standards, null als eins zu werten. Primäre automatische und
zusätzliche wörtliche Verweise können dieselbe Artikelnummer verwenden; ihre Mengen
addieren sich, sodass neu gezeichnete Klemmen weiterhin das primäre Material erhöhen,
ohne Reserven zu multiplizieren. Wörtliche reine Materialbetriebsmittel erscheinen auch
in `list_devices` und der Stückliste. Die gemeinsamen Befehle `add_device_part` und
`set_device_part_quantity` stellen sowohl Anzahl als auch Modus bereit; letzterer
verwendet einen 1-basierten Zuordnungsindex. Der Editor der Betriebsmittelartikel stellt
auch das Kennzeichen Gesamtmenge bereit. Wörtliche Verweise mit null tragen keine
Funktionskapazität, Stücke, Gewicht, Verlustleistung oder Materialmenge bei.

Jeder `PartRef` ist eine Zeile seines Geräts mit einer eigenen `id` (Roadmap 2.22), einer
`role` (`main`, `further` oder `accessory`; höchstens ein `main` je Gerät) und, bei Zubehör,
`accessory_of`, der ID der Zeile, zu der es gehört. Eine Zeile ohne ID erhält eine, wenn das
Projekt seine IDs abgleicht, mit ihrer Rolle aus den Artikeldaten. `list_devices` gibt `id`
und `role` jeder Zeile aus. `replace_device_part` gibt einer Zeile einen anderen Artikel und
behält ihre ID; `remove_device_part` entfernt eine Zeile mit ihrem Zubehör. Ein Projekt mit
Artikelreferenzen wird im neuesten Dateiformat geschrieben. Die `required_accessories` eines
Artikels (eine Teilmenge seiner `accessories`) kommen mit ihm: `select_part` fügt die, die
seiner Hauptzeile fehlen, als ihre Zubehörzeilen hinzu, außer die Einstellung
`project.skip_required_accessories` ist an, und gibt sie als `accessories` aus;
`add_accessories` fügt die hinzu, die einem Gerät noch fehlen; die Prüfung
`required_accessories` meldet einen Artikel ohne eines davon. `replace_part` und
`replace_device_part` fügen die des neuen Artikels ebenso hinzu.

`select_part` und `assign_part` eines Basisartikels nehmen seine Variante, deren `variant_rule` am
Gerät zutrifft (Roadmap 4.4); `part` der Antwort von `select_part` ist der genommene Artikel. `select_variants`
folgt den Regeln erneut für ein `tag` oder jedes Gerät und listet `changed` (`tag`, `old`, `part`) und
`problems`. `set_part_data` setzt `description` und `note` eines Projektartikels je `language`, seinen
`price` und `price_unit` je `currency` und seine `variant_rule`. Die Artikeldaten haben sie als
`descriptions`, `notes` (nach Sprachcode) und `prices` (nach Währung, je `price` und `price_unit`) neben
`description`, `note` und `price`; die Einstellung `project.part_currency` wählt die Währung, die Auswertungen und
Exporte zeigen.

`paste_part_data` überträgt `areas` der Daten des Artikels `from` in einem Schritt auf viele `parts` des Projekts:
`texts`, `classification`, `purchasing`, `technical`, `documents`, `mounting`, `functions`, `macros`, `accessories`,
`components`, `graphics` und `lifecycle`. Ein Bereich wird als Ganzes übernommen; Nummern und Hersteller bleiben. Die
Antwort nennt `changed` (`part`, `areas`). `compare_parts` gibt 2 bis 10 `parts` Wert für Wert als `rows` (`field`,
`area`, `key` eines technischen Werts, `values` in der Reihenfolge der Artikel, `differs`), mit `differences` nur die, die sich unterscheiden.
`copy_project_part` macht aus dem Artikel `part` einen neuen Artikel `to` und kopiert seine `variants` (oder
`all_variants`) mit: Sie gehören zur Kopie, und die Antwort hat ihre neuen Nummern.

`set_part_macro` gibt einem Artikel des Projekts die Makros seines Herstellers (`native_macro` der
Artikeldaten): `macro` ist ein Fenstermakro als JSON, `panel_macro` der Name eines 3D-Makros des Projekts mit
einem Element des Artikels; ohne beide hat der Artikel keines. `place_part` ohne `variant` und `tag` zeichnet
dann das Fenstermakro, und die Antwort enthält seine `ids`, `macro_box` und das `tag` des Geräts, dazu
`note`, wenn eine Norm des Projekts ein anderes Makro dieses Namens hat: `update_macro` würde jenes
an seiner Stelle zeichnen.
`place_cabinet_device` und `place_accessory` bringen die übrigen Elemente des 3D-Makros mit, in einer Gruppe mit dem
platzierten Element, und geben sie als `macro_items` aus; ein erneut platziertes Gerät wird nur
verschoben, auf derselben Fläche mit dem, was darauf montiert ist.

`list_part_functions` gibt die Funktionen eines Artikels des Projekts aus: `function` (ihre Nummer), `kind`, `pins`,
`description`, `symbol`, `default` und `sizes` (der Anschlüsse eines Fluidartikels; auch sie setzt `set_part_function`). `set_part_function` setzt das `symbol`, mit dem die `function` platziert wird
(der Schlüssel eines eingebauten Symbols, eines des Projekts oder einer Symbolvariante des Artikels, mit so vielen
Anschlüssen; leer für das eingebaute ihrer Art), und mit `default` die Funktion, die `place_part` platziert; die Antwort
ist die Liste. `open_templates` zeigt das `symbol` einer Vorlage, die eines nennt, und `place_open_template` platziert es.

`copy_part_symbols` legt Kopien der Projektsymbole, die ein Artikel nennt, mit dem angegebenen `date` in die Artikeldaten
(`symbols`); `list_part_functions` führt sie als `symbols` auf (`key`, `name`, `from_key`, `from_name`, `date`).
`save_project_part` bringt die Kopien seines Artikels ins Projekt. Wo das Projekt unter dem Schlüssel eine andere Zeichnung
hat, entscheidet `clash`: `rename` (die Kopie kommt unter einem neuen Schlüssel dazu, den der Artikel dann nennt; die
Vorgabe, außer für einen Artikel, den das Projekt schon mit seinem eigenen Symbol hat), `keep` oder `replace`.
`use_part_symbols` ändert diese Antwort später. `parts_save` speichert die Artikeldaten, wie sie sind: Rufen Sie vorher
`copy_part_symbols` auf, wenn ein Artikel des Projekts so auf den Artikelserver kommt.

`list_part_variants` gibt die Symbolvarianten aus, die ein EPLAN-Import einem Artikel des Projekts gegeben hat
(`eplan_variants` der Artikeldaten): `key`, `name`, `description`, `function_type`, `plc_channel`, `default`,
`placeable`, `warnings`, `unresolved` und den `error` eines Makros, das nicht gelesen werden konnte.
`set_part_variant_default` macht die `variant` mit diesem Schlüssel zu der, die `place_part` ohne `variant` platziert,
`remove_part_variant` nimmt sie weg; beide antworten mit der Liste. Die Artikeldaten behalten die Wahl als
`eplan_choices` (`default`, `removed`), damit ein weiterer Import sie nicht rückgängig macht. Die Funktionstypen der
Varianten bleiben wie importiert. Fehlen dem importierten Symbol, das `place_part` platziert, Pole eines
Leitungsschutzschalters, Motorschutzschalters oder Hauptschalters, nennt die Antwort sie in `missing_poles`, dazu eine
`note` und in `built_in_symbol` den Schlüssel, der als `variant` das integrierte Symbol platziert; der Editor fragt
stattdessen den Benutzer.

`place_part` und `assign_part` fügen das erforderliche Zubehör eines Artikels hinzu, den das Gerät
noch nicht hatte, und geben das hinzugefügte als `accessories` und das noch wählbare als
`offered_accessories` aus (ebenso `select_part`). Eine gemeinsame Zubehörliste ist ein
Artikeldatensatz mit `accessory_list` (`choice`: eines ihrer Zubehörteile muss gewählt werden, wenn
die Liste erforderlich ist, `complete`: alle kommen mit dem Artikel): Ihre `number` ist der Schlüssel,
auf den `accessories` und `required_accessories` der Artikel verweisen, ihre `description` der Name,
ihre `components` das Zubehör mit den Mengen. `list_accessory_lists` gibt die Listen aus,
`set_accessory_list` legt eine an oder ändert sie, `set_part_accessory` und `remove_part_accessory`
bearbeiten das Zubehör eines Projektartikels, und `add_accessory` mit dem Schlüssel einer Liste fügt
ihr gesamtes Zubehör hinzu.

Eine Funktion behält die Funktionsschablone, mit der sie gepaart wurde: `template` ihres
Symbols, die Nummer der Schablone unter den Schablonen der Artikel des Geräts (ab 1; 0 oder
fehlend heißt keine). Die Paarung nimmt sie vor den Anschlussbezeichnungen, und `select_part`
setzt sie an den Funktionen, die es paart. `open_templates` listet die Schablonen, die keine
Funktion füllt, jeweils mit ihrer `template`-Nummer; `unpaired_functions` listet die
Funktionen, die keine Schablone bereitstellt; `place_open_template` platziert eine Funktion aus
einer offenen Schablone (ohne `template` die erste) an `page`, `x` und `y`, mit den
Bezeichnungen der Schablone, und setzt ihr `template`; `place_open_functions`
platziert alle offenen in einem Schritt, jede um `dx` und `dy` weiter als die vorige. Ein Projekt mit einer solchen Funktion
wird im neuesten Dateiformat geschrieben.

`Enclosure.device_tag` bindet einen physischen Körper an seine primäre
Betriebsmittelzuordnung, wie das `tag` an einem strukturellen Element des
Schaltschrankaufbaus. Ihr primärer automatischer Artikel wird vom physischen Layout
gezählt, zusätzliche wörtliche Artikel werden getrennt gezählt. Das Ändern des
physischen Artikels über `set_enclosure`, `set_panel_item` oder den Profilaustausch
aktualisiert seine primäre Zuordnung und die Artikelbindungen der Funktionen und behält
dabei wörtliche Reserven. Die Befehle zum Hinzufügen/Setzen von Gehäusen stellen
`device_tag` bereit; Elementbearbeitungen stellen `part` bereit.

Das Merkmal `material_ownership` fügt Elementen des Schaltschrankaufbaus und Gehäusen
`owner_device` und `bom_excluded` hinzu, bereitgestellt von den Abfrage- und
Bearbeitungsbefehlen des Schaltschrankaufbaus. Die Eigentümerschaft hält das
Betriebsmittel fest, das einen Artikel verbucht, und ändert nie `mounted_on`. Ein
Ausschluss einer Platzierung unterdrückt nur ihren physischen Materialeintrag; die
bearbeitbaren Betriebsmitteleigenschaften `device.material_owner` und
`device.exclude_from_bom` behalten reine Materialbetriebsmittel und können alles einem
Betriebsmittel zugewiesene Material unterdrücken. Eigentümerverweise folgen dem
Umbenennen von Betriebsmitteln. Wiederverwendbare Schaltschrankmakros leeren externe
Eigentümerkennzeichen und behalten den expliziten Ausschluss der Platzierung. Abfragen
des Schaltschrankaufbaus geben `mounting_height` über dem expliziten Träger aus (null,
wenn unbekannt); erzeugte Abstandshalter von Schienen auf einem expliziten Träger
verwenden diese Höhe und erfordern
`layout.hardware`, statt die Dicke des Trägers als Abstandshalter zu behandeln.

Betriebsmittelbindungen des Schaltschranks nehmen auch an `list_devices` und der
Materialliste teil, wenn keine Schaltplanfunktion gezeichnet ist, unabhängig von
zusätzlichen Artikeln. Eine einzeln platzierte Klemme, die noch nicht im Schaltplan
dargestellt ist, trägt ihren primären Artikel einmal je Klemmenbezeichnung bei.
Wiederholte physische Ansichten und das neue Zeichnen derselben Klemme fügen kein
weiteres Stück hinzu. Die bestehende Platzierung ganzer Leisten behält ihre Erweiterung
um die Schaltplanklemmen.

Das Merkmal `portable_macro_materials` garantiert, dass das Einfügen portabler Makros
Eigenschaftswerte von Betriebsmitteln und getrennte automatische
und wörtliche Verweise auf denselben Artikel erhält, einschließlich null. Beim Erweitern
eines vorhandenen Betriebsmittels werden fehlende Verweismodi und Eigenschaften
aufgefüllt, während lokale Mengen und Eigenschaftswerte unverändert bleiben. Artikel,
die das Betriebsmittel nicht verwendet, werden
nur hinzugefügt, wenn es noch keine hat oder wenn eine Funktion des Clips sie wählt, sofern unten nicht ausdrücklich zugestimmt wird. Materialeigentümer innerhalb eines Clips
folgen der Seitenstruktur des Ziels und dem Umbenennen bei Kollisionen; externe
Eigentümer werden geleert. Eingehende Betriebsmittelkennzeichen werden reserviert, bevor
Ersatz vergeben wird, einschließlich vorhandener reiner Materialkennzeichen. Leitende
Hilfsansichten folgen ihrem Hauptkennzeichen. Platzhalter für
Betriebsmitteleigenschaften werden zusammen mit Makrokennzeichen und Artikelnummern
aufgelöst.

Das Merkmal `explicit_macro_part_additions` fügt die optionalen `Clip.device_part_additions` hinzu, eine Map von Betriebsmittelkennzeichen auf Arrays von Artikelnummern. Sie fordert ausdrücklich an, fehlende **wörtliche** Zubehörverweise hinzuzufügen, die in den passenden `devices[tag].parts` des Clips bereits vorhanden sind. Sie kann keinen nicht zugewiesenen Artikel und keinen automatischen Verweis hinzufügen, keinen vorhandenen Artikel ersetzen und keine lokale Menge überschreiben. Ohne diese Map behalten Einfügen und Makroeinfügung die obigen Regeln für vorhandene Betriebsmittel. Kennzeichen und Nummern unterstützen Makroparameter, Zielstruktur und Umbenennen bei Kollisionen. Dies ist eine Einfügeabsicht, keine Anweisung, die gewöhnlichen Standardwerte des Projekts für Kopieren/Einfügen zu ändern.

Das Merkmal `per_wire_junctions` fügt die optionalen `Wire.explicit_junctions` hinzu:
ausgelassen erbt `page.explicit_wire_junctions`, true erfordert gezeichnete
Verbindungsknotenkontakte, und false erlaubt implizite T-Kontakte. Implizite
Verbindungen von Leiter zu Leiterinnerem erfordern, dass beide Leiter sie erlauben;
explizite Verbindungsknoten und gespeicherte Endpunkte verbinden weiterhin. Anschlüsse
an der Anschlussseite verwenden die Regel des einzelnen Leiters. Ein expliziter Leiter
aktiviert außerdem gezeichnete physische Ziele in seinem elektrischen Netz.
Die gemeinsamen Befehle add_wire, connect, route und update_wire nehmen
`junction_policy: inherit|explicit|implicit` an. update_wire liefert diese Regel;
Seitenabfragen und portable Clips behalten das optionale native Feld. Der Editor bietet
dieselben Wahlmöglichkeiten in den Leitereigenschaften. Das Einfügen eines expliziten
Makros ändert nie die Seiteneinstellung oder andere Leiter. Das Zwischenspeichern der
Abtastung verfolgt Regeländerungen, und das Bereinigen von Leitern sowie das
Zusammenführen kollinearer Leiter erhalten unterschiedliche Regeln und Eigenschaften.

`apply_cable_part` (`cable`, `part`) wendet einen Artikel des Projekts oder des
eingebauten Katalogs auf ein vorhandenes Kabel an. Es verwendet dieselbe Operation wie
der Editor, einschließlich Typ, gelieferter Adernamen und Querschnitt, und
`Outer diameter` aus den technischen Daten in Millimetern. Fehlende oder ungültige
Durchmesser setzen die Überschreibung auf null zurück, sodass die Verlegung ihre
Schätzung verwendet. Es liefert die konfigurierten Kabelfelder und `diameter_mm` (null
bedeutet geschätzt) und weist unbekannte Kabel- oder Artikelnamen zurück, ohne den
Zustand zu ändern.

`list_cable_parts` nimmt keine Parameter und liefert die verfügbaren Kabelartikel aus
den Projektartikeln und dem eingebauten Katalog, nach Nummer sortiert und ohne
Duplikate. Projektdefinitionen haben Vorrang, einschließlich einer lokalen Änderung der
Produktgruppe. Zeilen enthalten Nummer, Typ, Beschreibung, Hersteller, gelieferte Adern
und Querschnitt sowie einen positiven angegebenen `diameter_mm` oder null. Der Editor
verwendet denselben Vorrang mit seiner konfigurierten Artikeldatenbank.

Das Merkmal `portable_cables` trägt Kabelbestände und ihre referenzierten lokalen
Artikel in `Clip.cables`. Kopieren/Einfügen und Makroeinfügung vergeben frische
Kabel-IDs und kollisionsfreie Kennzeichen in der Zielstruktur und ordnen
Markierungssymbole, Leiter, Verbindungsdefinitionen und Kabeldefinitionslinien
einheitlich neu zu. Aderzuordnungen werden nur für Kabel behalten, die dem Clip
gehören. Clips alter Art ohne Kabeldefinitionen leeren weiterhin Leiter-/Aderverweise.
Kabeltextfelder unterstützen auch native Makroplatzhalter. Dieses Verhalten teilen sich
alle Frontends.

Ein expliziter Verweis auf einen Funktionsartikel kann den passenden Kabelartikel
auflösen, wenn dasselbe Kennzeichen auch einen gewöhnlichen Materialdatensatz eines
Betriebsmittels hat. Der gewählte Artikel muss zu einer tatsächlichen Zuordnung passen;
unbekannte Verweise bleiben ungültig. Kabelmaterial bleibt im Kabelbestand, statt in der
gewöhnlichen Stückliste der Betriebsmittel doppelt geführt zu werden.

Ergebnisse physischer Verbindungen können dasselbe Endpunktpaar mehr als einmal
enthalten, wenn getrennte Kabeladern unterschiedliche einfache gezeichnete Wege haben.
Jede Verbindung behält ihre eigenen Leiter-IDs und Kabel-/Adereigenschaften für Berichte
und Verlegung. Ein loser Stich wird nicht als zusätzliche vollständige Verbindung
behandelt. Die bestehenden Verbindungsbefehle und die Berichts-Registry stellen dieses
Verhalten in jedem Frontend bereit.

Der gemeinsame Befehl `apply_cable_part` aktualisiert explizite Verweise platzierter
Funktionen, die nur zum vorherigen Kabelartikel gehörten. Verweise auf einen
gewöhnlichen Betriebsmittelartikel unter demselben Kennzeichen sowie ungültige oder
nicht zugehörige explizite Verweise bleiben erhalten. Der Kabeleditor verwendet dieselbe
Kernoperation für Verweise bei der Katalogauswahl und bei direkten Bearbeitungen der
Artikelnummer. Länge und Leiterzuordnungen bleiben beim Anwenden von Katalogkabeldaten
erhalten.

Das Host-Merkmal `macro_definition_parameters` erweitert native Makroplatzhalter auf
Buchstaben portabler Symboldefinitionen, Standardbeschriftungen, Standardfunktionstexte
und Standardeigenschaften, Anschlussbeschriftungen, Textprimitive und wörtliche Zeilen von
Attributblöcken. Symbolschlüssel, Eigenschaftsschlüssel, kodierte Bilder und rohe
Quellmetadaten behalten ihre Identität. Die Auflösung arbeitet vor der Installation auf
einer Kopie des Clips und wird von Desktop, CLI und MCP geteilt. Importer, die
Parameter von Quellvorlagen umwandeln, sollten dieses Merkmal verlangen, damit ältere
Hosts keine statische Grafik hinterlassen, die nicht zu den aufgelösten Instanzen passt.

`insert_macro` nimmt optionale `values` an, ein Objekt, das Platzhalternamen auf
Zeichenketten abbildet. Es löst Instanzfelder und Felder portabler Definitionen vor dem
Einfügen zusammen auf; unbekannte Platzhalter bleiben wörtlich. Ungültige Werte, die
keine Zeichenketten sind, schlagen vor jeder Bearbeitung fehl. Wird der Parameter
ausgelassen, bleibt bestehender nicht aufgelöster Vorlagentext erhalten. Diese Option
ist über die gemeinsame Registry in jedem Frontend verfügbar.

`macro` kann entfallen: `insert_macro` und `update_macro` nehmen dann das Makro `name`, das
das Projekt hat, das der ersten seiner Normen, die eines enthält, sonst die Kopie, die
General behält (Art `component_class`). Ein Makro dieses Namens in einer Norm vor General
oder ein angeheftetes kommt auch vor dem in `macro` angegebenen; die Antworten beider
nennen die Norm (`standard`), aus der das Makro kam, `null` beim angegebenen (`update_macro`
auch bei der Kopie eines Projekts, für die es weder Norm noch Anheftung gibt).

`macro` kann auch eine Makrobibliothek sein (der JSON-Export des Editors): `name` wählt
das Makro, das entfallen kann, wenn die Bibliothek nur eines enthält, und `variant` eine
seiner Varianten (Standard die erste). Es wird bei `x` / `y` eingefügt und
als Makrokasten festgehalten (`macro_box` der Antwort), wie beim Platzieren im Editor;
ein Makro einer ganzen Seite wird als neue Seite nach `page` eingefügt (`page` der Antwort).
`make_macro` gibt das Makro aus Elementen einer Seite (`ids`) oder der ganzen Seite mit
den Symboldefinitionen, Betriebsmitteln, Kabeln und Artikeln zurück, die es verwendet,
ohne das Projekt zu ändern. `handle_x` und `handle_y` (mm auf dieser Seite, beide oder keiner) setzen seinen Einfügegriff, den Punkt, der
auf `x` / `y` kommt; das Makro hält ihn als `clip.anchor`, ohne Griff fehlt das Feld. `pages` (Seitennamen durch Kommas getrennt, nicht mit
`ids`) macht aus `page` und diesen Seiten ein Makro: Sein `kind` ist `Pages`, und `pages` enthält die weiteren (`clip`, `page_description`,
`representation`), deren Projektdaten im `clip` der ersten stehen. `insert_macro` fügt alle ein und nennt sie in `pages`, ohne Makrokasten.

Ein Makro kann mehrere Darstellungsarten enthalten (`representations`): mehrpolig
(seine eigenen Elemente, wenn `representation` keine andere Art nennt), einpolig,
Montageplan (`panel_2d`) und Vorplanung. `insert_macro` platziert die der Seite: die
einpoligen Elemente auf einer Übersichtsseite, die Elemente des Montageplans auf einem
Montageplan (in den Schaltschrank, den er zeigt, `items` der Antwort), die mehrpoligen
Elemente auf jeder anderen Seite; mit `segment` statt `page` fügt es die geplanten
Betriebsmittel diesem Vorplanungssegment hinzu (`planned` der Antwort). Eine Seite,
deren Art das Makro nicht hat, erhält die eigenen Elemente des Makros; ein Montageplan
oder ein Segment lehnt es ab. `representation` der Antwort nennt die platzierte Art.
`set_macro_representation` gibt das Makro mit einer hinzugefügten Art aus Elementen
einer Seite (`ids`), Elementen eines Montageplans oder den geplanten Betriebsmitteln
eines `segment` zurück, ohne das Projekt zu ändern.

In einem Makroprojekt (Projekteigenschaft `project.macro_project` auf `true`) macht
`define_macro_box` Elemente einer Zeichnungsseite (`ids`) zu einem Makrokasten mit
`name`, `variant` und `representation` (`multi_line` oder `single_line`, Standard die der
Seite), und `generate_macros` gibt die Makros des Projekts zurück, ohne es zu ändern:
jeder Makrokasten ein Fenstermakro, jede Seite mit `page.macro_name` ein Seitenmakro,
Makrokästen eines Namens seine Varianten und Darstellungsarten (`macros`, `files`,
`library`). Reihenfolge und Inhalt sind für dasselbe Projekt gleich. Das
Kommandozeilenwerkzeug `generate_macro_files` schreibt die Dateien in `folder`.

Ein Makro mit Parametern nimmt auch sie in `values` an, als Zeichenketten, Zahlen oder
Wahrheitswerte, und `preset` nennt einen seiner Wertesätze. Werte, die keine Kombination des
Makros hat, schlagen vor jeder Bearbeitung fehl, ebenso Namen, die es nicht kennt.
`define_macro` gibt einem Makro seine `parameters`, `combinations`, `bindings`, `presets`
und die Schlüssel seiner `children`, prüft sie und gibt das Makro zurück; ohne diese Angaben
listet es auf, was das Makro hat.
Eine weitere Darstellungsart eines Makros mit Parametern nimmt deren Werte in ihre
Platzhalter und in die Eingänge ihrer Symbole; seine Bindungen erreichen nur seine eigenen
Zeichnungen.

`set_macro_values` (`macro_box`: die Kennung aus `insert_macro` oder `list_macro_boxes`,
`values`: `{"outlets": 3, "usb": null}`) ändert die Werte eines platzierten Makros
an Ort und Stelle, in einem Schritt; null nimmt einen Wert zurück, nicht genannte
bleiben. `preset` nennt einen Wertesatz des Makros, dem `values` vorgehen; eines von beiden ist nötig. `macro` (das Makro
oder eine Bibliothek, JSON) braucht ein Makro ohne Parameter, das das Projekt nicht behält. Die Antwort enthält die Kennungen `added` und `removed`, `removed_devices`,
`overwritten` (von Hand gesetzte Werte, die das Makro überschrieb, mit `id` oder `device`,
`property` und dem früheren `value`) und `left` (von Hand geänderte Drähte und Grafiken, die
bleiben, wie sie sind; Klemmen, Steckerstifte und SPS-Punkte, die ihre Nummer oder Adresse
behalten, wo das Makro nun eine andere hat). `set_symbol_inputs` lehnt eine Eingabe ab, die ein Makro vorgibt.

`set_macro_box_items` (`macro_box`, `add`, `release`: Kennungen von Elementen seiner Seite) nimmt Elemente in einen Makrokasten auf,
aus einem anderen heraus, in dem sie sind (außer er liegt um den Kasten herum), oder gibt sie frei, und gibt die `ids` zurück, die er dann hat, und wie viele sich
geändert haben (`changed`). `remove_macro_boxes` (`macro_box`, `name` oder `all`) entfernt Kästen und lässt ihre Elemente; die Antwort
nennt die Kennungen `removed` und wie viele auf freigegebenen oder von einem Arbeitsabschnitt gehaltenen Seiten bleiben (`locked`).

`set_macro_box_data` (`macro_box`, `version`, `source_project`, `reference`, `description`) ändert die Daten eines Makrokastens; was nicht
angegeben ist, bleibt, ein leerer Wert wird entfernt. `define_macro_box`, `make_macro` und `define_macro` nehmen dieselben,
`list_macro_boxes` gibt sie aus. Im JSON eines Makros stehen sie in `data` (`version`, `source_project`, `reference`), leer weggelassen. Ein Kasten
ist veraltet, wenn sein Makro eine andere `version` hat, sofern beide eine haben. `update_macro` nennt in `data_replaced`, was an den
Kästen eingegeben war (`macro_box` mit den früheren Werten) und nun das des Makros ist.

`set_macro_update_scheme` hält ein Schema der Makrokästen fest, die eine Aktualisierung nimmt (`macros`, `pages`: Listen von Namen mit `*` und
`?`, leer: alle; `new_version`: nur Makros, die eine andere Version angeben als der Kasten), ein Bibliothekselement der Art
`macro_update_scheme`; `list_macro_update_schemes` listet sie mit `boxes` auf, der Zahl der Kästen, auf die ihre Namen passen, und mit
`unmatched`, den Namen, die nichts im Projekt hat. `update_macro` mit `scheme` aktualisiert nur die seiner Kästen, die das Schema nimmt.
Das Projekt behält ein Makro mit Parametern je Namen: Nimmt das Schema nur einige seiner Kästen, wird keiner aktualisiert, und `refused`
sagt es.

`define_macro` nimmt auch `components` an, die Makros, die ein Makro enthält, in einem
`items`-Array mit `key`, `macro`, `count`, `enable`, `values` und `structure`; `macro` muss
dann die Bibliothek mit deren Makros sein, wenn das Projekt sie nicht behält.
`show_component_tree` löst sie für die angegebenen `values` auf und gibt `components` zurück,
eine Liste von oben mit `path`, `macro`, `values`, `structure`, `page`, `state` (`on`, `off`
oder `error`), `error` und `pin`. Es ändert nichts.

`create_config_instance` (`name`, `macro`: der Name eines Makros, `library`: die Makrobibliothek
mit ihm und denen, die es enthält, nicht nötig, wenn das Projekt sie behält, `values`,
`structure`, `section`) legt eine Konfiguration an. `set_config_values` (`instance`: Name oder
Kennung, `values`, `structure`, `section`) ändert sie; null nimmt einen Wert zurück, nicht
genannte bleiben. `pin_component` (`instance`, `path`, `pin`: `on`, `off`, `detached` oder `none`)
entscheidet für eine Komponente. Diese Befehle und `list_config_instances` antworten mit `id`,
`name`, `macro`, `values`, `structure`, `section`, `pins`, `components` (wie viele eingeschaltet
sind) und `errors` (`path` und `error`); `show_component_tree` mit `instance` anstelle des Makros
gibt den ganzen Baum. `generate_configuration` (`instance`, `replace`, `dry_run`) lässt die Seiten der Konfiguration
folgen und antwortet mit `inserted`, `changed` und `deleted` (`path`, `page` und `id`),
`conflicts` (dasselbe mit `reason`, dem Grund: Seiten, die bleiben, wie sie sind, und von Hand
geänderte Symbole, Texte und Seitenbeschreibungen auf Seiten, die folgen, mit `child`, dem
Schlüssel im Makro, `item`, der ID, und `name`), `replaced` (was `replace` überschrieben hat, siehe unten), `kept_devices`
(Kennzeichen der Betriebsmittel und Kabel gelöschter Seiten, deren Daten von Hand geändert wurden
und bleiben) und `errors`. Mit `dry_run` ist die Antwort dieselbe, und nichts wird geändert;
`batch` mit `dry_run` listet die Änderungen jedes Objekts auf. `made_by`
antwortet für eine solche Seite mit `instance`, `configuration` (ihrem Namen) und `path` anstelle
von `rule` und `number`. `delete_config_instance` (`instance`, `pages`: `keep` oder `delete`,
nötig, wenn es erzeugte Seiten gibt) löscht die Konfiguration und antwortet mit deren Namen. Jeder
ist ein Schritt.

`replace` ist eine Liste dessen, was wieder wie erzeugt sein soll, obwohl es von Hand geändert
wurde: IDs von Seiten, Symbolen und Texten oder Einträge aus `conflicts`, wie sie sind (`id`, die
Seite, und `child`; ein leeres `child` ist die Beschreibung, keines die Seite als Ganzes). Jeder
Eintrag von `replaced` hat `path`, `page`, `id`, `kind` (`page`: gelöscht mit dem, was darauf war;
`child`: ein Symbol, ein Text oder die Beschreibung; `item`: ein anderes Element; `data`: die Daten
eines Betriebsmittels oder Kabels), `child`, `item`, `name` und `was`, die früheren Werte der
Felder und Eigenschaften, die anders waren (leer bei Gelöschtem). Was sich nicht ersetzen lässt, bleibt mit dem Grund in
`conflicts`. `detach_generated` (`objects`: eine solche Liste) nimmt es in einem Schritt aus dem
Erzeugten heraus und antwortet mit `detached`: `path`, `page`, `id` und `children`, die
herausgenommenen Schlüssel, oder null für die Seite, deren Komponente dann auf `detached`
festgelegt ist.

`convert_configurator` (`library`: die Makrobibliothek mit den Makros der Regeln, entbehrlich,
wenn das Projekt sie behält, `name`) macht aus den Optionen und Regeln des Konfigurators ein
Makro und eine Konfiguration und antwortet mit `instance`, `name`, `renamed` (`option` und
`parameter`: Optionen mit neuem Namen), `kept_options` (jene, die die Bedingung einer
Projektoption liest), `pages` und `outdated` (`path`, `page` und `id`; Letztere ändert oder
löscht der nächste Lauf). Eine Ablehnung nennt die Gründe, einen je Zeile.

Das Host-Merkmal `parallel_cable_cores` bestätigt, dass Verbraucher physischer
Verbindungen getrennte gestaltete parallele Aderwege behalten. Importer müssen den
laufenden Host ebenso prüfen wie eine getrennte Prüf-CLI, bevor sie Stromkreise mit
zugewiesenen Kabeladern annehmen; ein neuerer Prüfer kann die Berichts-Engine eines
älteren Editors nicht aktualisieren.

Das Merkmal `page_property_blocks` löst Projekt-/Seiteneigenschaften in
Attributblöcken von Symbolen über ihren platzierten Zeichnungskontext auf. Andere Felder
behalten die Funktionsauswahl, einschließlich des gewählten Artikels. Das
schreibgeschützte `page.local_name` liefert die Seitennummer ohne ihr Abschnittspräfix;
`page.section_pages` zählt die Seiten im selben Abschnitt (Seiten der obersten Ebene
bilden Abschnitt null). Beide aktualisieren sich nach Bearbeitungen.

Das Merkmal `page_template_values` behält die Map `values` einer Seitenvorlage beim
Speichern, Austauschen und Einfügen. Leere Maps alter Art bleiben kompatibel. Der
gemeinsame Befehl list_page_templates liefert diese Standardwerte, und jedes Frontend
wendet sie über dieselbe Einfügeoperation an. Importer sollten beide Merkmale prüfen,
bevor sie wiederverwendbare Quellrahmen mit bearbeitbaren Kontextfeldern liefern.

Das Merkmal `page_frame_fields` fügt die berechneten Eigenschaften
`page.section_last_number`, `page.previous_local_name` und `page.next_local_name` hinzu.
Die letzte Nummer verwendet die natürliche Sortierung; benachbarte Seiten folgen der
bearbeitbaren Reihenfolge ihres Abschnitts, mit leeren Werten an beiden Enden. Für die
Blätter 11 bis 23 ist die Seitenzahl 13, während die letzte Nummer 23 ist. Einfügungen,
Löschungen und Neunummerierung aktualisieren diese Felder. `page.function_designation`
und `page.location_designation` enthalten die Aspektzeichen `=` und `+`, einschließlich
bloßer Zeichen für einen nicht konfigurierten Aspekt.
Diese schreibgeschützten Eigenschaften sind über die gemeinsame Eigenschafts-Registry,
Attributblöcke von Symbolen, Freitext-Platzhalter und Schriftfeldformulare verfügbar.


Das Host-Merkmal `function_cable_references` stellt die bearbeitbare Eigenschaft
`function.cable` der Klasse Funktion bereit, die das volle Kabelkennzeichen für eine
platzierte Markierung enthält. Das Umbenennen des Kabels über die Kabeltabelle oder den
Editor aktualisiert diese Verweise, passende Markierungskennzeichen, Leiterzuordnungen,
Anschlusspunkte und Definitionslinien, einschließlich inaktiver Modelloptionen.
Gewöhnliche Betriebsmittelsymbole mit demselben Kennzeichen bleiben getrennt. Das
Löschen des Bestandseintrags leert seine explizite Markierungszuordnung und seine
Aderzuordnungen, entfernt seine eigenen Weg- und Zubehördefinitionen und behält
gewöhnliche Endpunktstellen von Betriebsmitteln. Portabler Makro-/Zwischenablageinhalt trägt das referenzierte Kabel
und bildet die Zuordnung auf das frisch eingefügte Kabelkennzeichen ab. Verwenden Sie
`set_properties` auf `function:<symbol id>`, um die Zuordnung zu bearbeiten; bestehende
Registry-Operationen gelten gleichermaßen für Desktop, CLI und MCP.


Zellen mit Kabelkennzeichen (`table_set`, Tabelle `cables`, Spalte `Cable`) und die
Kabelverwaltung verwenden dieselbe atomare Operation `ops::rename_project_cable`. Sie
kürzt das eingegebene Kennzeichen, prüft seine Bezeichnung, lehnt Duplikate und
Änderungen an freigegebenen Zeichnungen ab und aktualisiert Verweise erst nach der
Prüfung. Die Kabelverwaltung hält Entwurfstext außerhalb des Projekts bis zur
Eingabetaste oder zum Verlust des Fokus; Esc verwirft den Entwurf.

Eine Funktion mit einem expliziten Verweis `function.cable` löst ihren gewählten und
zugewiesenen primären Artikel über diesen Eintrag des Kabelbestands auf. Ein geänderter,
geleerter oder fehlender Kabelartikel wird sofort wiedergegeben, einschließlich direkter
Bearbeitungen von Kabeleigenschaften und Tabellen. Zwischengespeicherte Artikelauswahlen
von Funktionen verdecken diese Zuordnung nicht. Die gewöhnliche Artikelauswahl von
Funktionen behält ihre bestehenden Regeln für explizite Verweise.


Das Merkmal `cable_property_blocks` löst Zeilen der Klasse Kabel in Attributblöcken von
Symbolen gegen den expliziten Verweis `function.cable` des Symbols auf. Ein fehlendes
explizites Ziel bleibt unaufgelöst; Symbole ohne diesen Verweis behalten den
Kabelkontext alter Art über dasselbe Kennzeichen. Dieser Kontext gilt auch für
platzierte Kabeleigenschaften und wird von Zeichenfläche und Exporten geteilt. Der
Symboleditor bietet Eigenschaften der Klasse Kabel an. Platzierte Eigenschaften der
Klasse Artikel lösen den gewählten Katalogartikel der Funktion auf, einschließlich des
aktuell verknüpften Kabelartikels und nicht primärer Betriebsmittelzuordnungen.

Hosts, die `placed_wire_labels` bekannt geben, behalten `Wire.labels`, auch wenn
`hide_labels` automatische Beschriftungen unterdrückt. Jedes Layout enthält `kind`
(`Core`, `Cable`, `Number`, `Color` oder `CrossSection`), den Befestigungsanteil `along` (0..1 von a
nach b), `offset` in Zeichnungs-mm, `size`, `anchor`, `angle` und optionale RGB-`color`.
Der Text kommt vom aktuell besitzenden Leiter; `Color` und `CrossSection` zeigen den
resultierenden Wert, `resulting_color` und `resulting_cross_section` von `get_page`:
den des Leiters selbst, sonst einen an einem anderen Leiter seines Zugs gesetzten, sonst
bei einer Kabelader den aus Kabel und Aderbezeichnung, sonst den des Potentials, sonst
die Leitervorgaben (PE nimmt nie die Vorgabefarbe, und ein definiertes Potential ohne
Farbe fällt nicht auf die Vorgaben zurück). Hosts, die `wire_cross_section_labels`
bekannt geben, kennen die Art `CrossSection` und zeichnen diese resultierenden Werte;
Hosts ohne diese Funktion können ein Projekt mit dieser Art nicht laden. Eine sonst
unbekannte Art wird als `Unknown` geladen und zeichnet nichts. `update_wire` nimmt
`labels: {"items": [...]}` an, um die Layouts zu ersetzen, oder ein leeres Array items,
um sie zu entfernen. Ungültige Layouts weisen den ganzen Befehl zurück. Beschriftungen
folgen ihrem Leiter beim Bearbeiten und werden einmal neu verteilt, wenn die Verlegung
neue Abschnitte erzeugt.

Nicht angehängte Adermarkierungen können unabhängigen bearbeitbaren Text in den
indizierten Eigenschaften `function.cable_core[1]` bis `[64]` behalten. Importer sollten
platzierte Leiterbeschriftungen für Markierungen verwenden, die auf einen tatsächlichen
physischen Leiter verweisen, sodass Bearbeitungen der Leiterader den gezeigten Text
automatisch ändern.

`rename_symbol_device` nimmt die `id` eines platzierten Symbols und `new_tag` an. Ein
expliziter Verweis `function.cable`, der zu seinem gezeigten Kennzeichen passt, wählt
den Kabelbestand; gewöhnliche Betriebsmittel mit geteiltem Kennzeichen bleiben
unabhängig. Fehlende Kabelziele, doppelte Kabelkennzeichen und Verweise auf freigegebene
Zeichnungen weisen die Operation zurück. Das Umbenennen der gewählten Funktion im Editor
verwendet dieselbe Operation. `rename_device` folgt dem Kabelbestand, wenn keine
gewöhnliche Betriebsmittelidentität dieses Kennzeichen teilt. Verweise auf
Materialeigentümer folgen Kabelbearbeitungen nur, solange das alte Kennzeichen keine
gewöhnliche Betriebsmittelidentität hat.
Das Umbenennen eines Betriebsmittels oder Kabels kann ein unverändertes importiertes
Präfix mit Leerzeichen behalten; der neue endgültige Betriebsmittelname folgt weiterhin
den normalen Prüfregeln für Kennzeichen.

Eine Änderung des Kennzeichens hat zwei Bereiche (Issue #1132). `update_symbol` mit
`tag` ändert das Betriebsmittel nur dieser Funktion: sie verlässt ihr Betriebsmittel
und tritt dem Betriebsmittel des neuen Kennzeichens bei, das bei Bedarf angelegt wird,
mit dem, was an ihr gesetzt ist (Eigenschaften, Anschlüsse, weitere Platzierungen und,
als Hauptfunktion, die Artikel des Betriebsmittels und sein Platz im Aufbau). Ein
Betriebsmittel ohne Funktionen wird im selben Rückgängig-Schritt gelöscht; ein
Betriebsmittel, dessen einzige Funktion zu einem freien Kennzeichen wechselt, wird
umbenannt und behält seine ID. Der Beitritt zu einem vorhandenen Betriebsmittel ist ein
Rückgängig-Schritt, und die Prüfungen melden, was nicht passt (zwei Hauptfunktionen,
Hilfsfunktionen ohne Hauptfunktion). `rename_device` und `rename_symbol_device` benennen
das Betriebsmittel um: jede Funktion, jeder Artikel, jeder Platz im Aufbau und jedes
Kabelende folgt ihm. `rename_device` mit `merge` führt es mit dem Betriebsmittel zusammen, das
das neue Kennzeichen schon hat: dieses behält ID, Hauptartikel, Beschreibung und Werte, das andere
füllt, was fehlt. Zwei Hauptfunktionen melden die Prüfungen. Zwei Klemmleisten, Stecker,
SPS-Karten oder Köpfe von SPS-Stationen werden nicht zusammengeführt, ebenso wenig zwei
Betriebsmittel, die beide Ergebnisse im Prüfprotokoll haben. Ohne `merge` wird ein vorhandenes
Kennzeichen abgelehnt.

`list_merge_conflicts` (`tag`, `into`) sagt vorher, was nicht zusammenpasst: `problem` (warum nicht zusammengeführt werden
kann) und `conflicts` der Arten `value`, `main_part`, `main_functions` und `connection_points`. `take` von `rename_device`
nennt die Eigenschaften, deren Wert vom hinzukommenden Betriebsmittel kommt.

`exchange_device_tags` tauscht die Kennzeichen zweier Betriebsmittel (`tag`, `other`) in einem Schritt: jedes
behält ID, Funktionen, Artikel, Daten, Plätze und Verbindungen. Kabel und Kabelbäume sowie Betriebsmittel mit
Funktionen auf freigegebenen Seiten werden abgelehnt.

`create_devices` legt Betriebsmittel ohne Symbol an, die später platziert werden: `count` Stück (Standard 1)
ab `tag`, dessen letzte Nummer weitergezählt wird und ihre führenden Nullen behält, jedes mit
`description` und dem Hauptartikel `part`. Ohne `tag` gilt das nächste freie Kennzeichen, mit den
Buchstaben des Artikels und in `structure`. Existiert eines der Kennzeichen schon, wird nichts angelegt.
`list_unplaced_devices` listet die Betriebsmittel mit Daten, ohne Symbol und ohne Platz im Schaltschrankaufbau
(`tag`, `description`, `parts`).

`delete_device` nimmt das Kennzeichen `tag` eines Betriebsmittels an und löscht es aus
dem ganzen Projekt: seine Funktionen auf allen Seiten, seine Plätze im Aufbau und seine
Betriebsmitteldaten. Seiten, die nicht bearbeitet werden können, behalten ihre Funktionen
(`kept`). Vollständig löschen im Editor (Ctrl+Delete) verwendet dieselbe Operation; eine
dort gewählte Klemme wird allein gelöscht.

`list_function_texts` listet die Funktionen eines Betriebsmittels (`tag`) auf den Seiten mit ihren
Funktionstexten; `set_function_texts` gibt allen einen `text` oder einzelnen die `texts` (`[{id, text}]`), in einem
Schritt. Mit `text` behalten Funktionen auf freigegebenen Seiten ihren und stehen in `released`; in `texts` wird eine
solche Funktion abgelehnt.

### Explizite Ausrichtung im Schaltschrank

Hosts, die `explicit_panel_rotations` bekannt geben, erhalten optionale numerische Werte
`PanelItem.rotation` von 0, 90, 180 und 270 (im Uhrzeigersinn in der Ebene der Fläche).
Negative Vielfache von 90 werden angenommen und normalisiert. Fehlende Werte erhalten
die Ableitung aus den Abmessungen alter Art; eine explizite Null unterdrückt diese
Ableitung. Die gespeicherten `x`, `y`, `w`, `h` bleiben die bereits ausgerichtete
Grundfläche. Importer dürfen diese Abmessungen nicht ein zweites Mal drehen. Grafik,
3D-Netze, Positionen und Austrittsrichtungen von Anschlusspunkten, Montagezubehör und
exakte Bohrbilder folgen dem Winkel.

`set_panel_item(rotation: ...)` ändert die Ausrichtung, ohne die Grundfläche zu
verschieben oder in der Größe zu ändern. `infer_rotation: true` leert den expliziten
Winkel; beides anzugeben ist ein Fehler. Elementabfragen liefern `rotation` und
`effective_rotation`.
`arrange_panel_items(action: "rotate")` dreht gewählte Elemente um 90 Grad um ihre
Mittelpunkte und tauscht Breite und Höhe, passend zur Aktion Drehen des Editors.
Die Aktionen `pack_left`, `pack_right`, `pack_top`, `pack_bottom` schieben
Elemente im Abstand `gap` mm zusammen, `fit` (oder ein Ende:
`fit_left`, `fit_right`, `fit_top`, `fit_bottom`) passt Schienen, Kanäle und Sammelschienen
bis zum nächsten Kanal oder zum Rand ein, und `length` gibt ihnen die Länge `length`. Bei
`fit` und `length` enthält die Antwort `refused`, die IDs der unveränderten Elemente.
Zusammenschieben ohne Platz ist ein Fehler und ändert nichts. Die Ergänzungen sind
abwärtskompatibel.

Optionale boolesche Parameter im Editor bieten Plugin-Standard verwenden, Aktiviert und
Deaktiviert an. Das erste lässt das Argument aus, sodass externe Plugins ihre
dokumentierten Standardwerte behalten; ein explizites false bleibt in jedem Frontend von
der Auslassung verschieden.

### Revisionen von Symboldefinitionen

`merge_symbol_definitions` nimmt `definitions: {"items": [<UserSymbol>, ...]}` an.
Der vollständige Stapel wird vor jeder Änderung deserialisiert und geprüft. Es liefert
`keys`, einen aufgelösten Schlüssel je Eingabe in Quellreihenfolge, und `added`, die
Anzahl neuer Definitionen. Identische typisierte Definitionen verwenden ihren
vorhandenen Schlüssel wieder. Konflikte versuchen `<original>_import_1`, `_import_2`
und so weiter und verwenden eine gleiche vorhandene Revision wieder. Vorhandene
Definitionen und Seiteninstanzen bleiben unverändert. Zwei Eingaben mit demselben
ursprünglichen Schlüssel können verschiedene Revisionsschlüssel liefern, daher sollten
Importer Verweise innerhalb jedes eingehenden Clips abbilden, statt eine globale Map der
ursprünglichen Schlüssel aufzubauen.

Editor, CLI, MCP und externe Plugins verwenden alle denselben registrierten Befehl.
Die native Typisierung normalisiert Standardfelder und numerische Genauigkeit vor dem
Vergleich; Importer sollten diese Operation verwenden, statt rohe gespeicherte
JSON-Objekte zu vergleichen. Dies ist dieselbe Kernoperation, die beim Einfügen
portabler Makrodefinitionen verwendet wird.

### Selbst gestaltete Plotrahmen

Hosts, die `plot_frame_artwork` bekannt geben, nehmen `forms.frames[].artwork` an, ein
Array von Symbol-Zeichnungsprimitiven in Papiermillimetern. Nicht leere Grafik ersetzt
den erzeugten Rand und das erzeugte Schriftfeld; `visible` steuert die gesamte
Rahmenzeichnung. Eigenschaftsblöcke lösen aktuelle Projekt- und Seiteneigenschaften für
jede Seite auf, die ihn verwendet. Die Grafik gehört zum wiederverwendbaren Rahmen und
ist kein auswählbarer Schaltungsinhalt. Primitive mit einer `color` (Pfade, Kreise, Texte, Eigenschaftsblöcke: ein farbiges Logo) behalten sie; die anderen werden in der Rahmenfarbe gezeichnet.
Der gemeinsame Befehl `set_frame` nimmt optionales JSON `artwork: {"items": [...]}` an; ein leeres Array items
stellt den erzeugten Rahmen wieder her. `list_frames` enthält die Grafik. Zeichenfläche,
Rahmenvorschau und Exporte verwenden denselben Renderer. Ältere Projektdateien behalten
erzeugte Rahmen.
Texte der Grafik füllen die Platzhalter der Schriftfelder und `{frame.column}` /
`{frame.row}` (Spalte und Zeile am Text). Hosts, die `plot_frame_numbering` bekannt geben,
nehmen `forms.frames[].column_numbering` an: `"page"`
(weggelassen), `"project"` oder `{"structure": "Function"}` (ein Aspekt: Die Spalten zählen
über die Seiten mit denselben Kennzeichen dieses Aspekts und der Aspekte darüber weiter);
`set_frame` und `list_frames` nehmen und geben es als `page`, `project` oder den Schlüssel
eines Aspekts (`function`, `location` …). Das Feld ist optional; `API_VERSION` bleibt
unverändert.

### Schriftfeldbilder und Textstile

Hosts, die `title_block_images` bekannt geben, nehmen Elemente `Image` in Schriftfeldern
(`forms.title_blocks[].items`) und in gezeichneten Auswertungsformularen
(`layout.header`, `layout.row`) an:
`{"type": "Image", "a": {…}, "b": {…}, "picture": {"file": {"name", "data"}, "px": [w, h]}}`
mit einem base64-kodierten PNG oder JPEG, das unter Beibehaltung seines
Seitenverhältnisses in das Rechteck `a`..`b` eingepasst wird. Ohne `picture` zeigt das
Element `info.logo` (gleiche Form wie `picture`), das Projektlogo, das auch das
Deckblatt zeigt: über dem Projektnamen oder eingepasst in `info.cover_logo` (`x`, `y`,
`width`, `height` in mm von der oberen linken Ecke der Zeichenfläche; Befehl
`set_cover_logo`). Elemente `Text` nehmen optional `bold`, `italic`, `angle` (Grad,
gegen den Uhrzeigersinn) und `width_factor` an (0,1 … 10, weggelassen: 1). Die Platzhalter `{page.previous}`, `{page.next}` und
`{rev.N.name|date|author|description}` (N-letzte freigegebene Revision) werden wie die
anderen gefüllt. Die gemeinsamen Befehle `list_title_blocks`, `set_title_block`
(Elemente als `items: {"items": [...]}`), `rename_title_block` (die Seiten, Seitenvorlagen, Plotrahmen und Seitentypen, die
das Schriftfeld gewählt haben, folgen), `delete_title_block` (sie erhalten den
Standard), `set_default_title_block`, `title_block_from_dxf` (gelesen aus dem `content` einer
DXF-Zeichnung) und `set_page` (`title_block`) bearbeiten sie; die Kommandozeile fügt
`add_title_block_image` und `set_project_info` (`logo`) für Bilddateien und
`title_block_from_file` für ein aus einer DXF- oder DWG-Datei gelesenes Schriftfeld
hinzu, dazu `title_block_to_file`, das eines als solche Datei schreibt.

Ein Schriftfeldelement `Area` ist eine gefüllte Fläche: `pts` (ihre Ecken), `holes` (Listen von Ecken, darf
fehlen) und `color`. Ältere Versionen können ein Projekt mit einer solchen nicht lesen.

### Formularbedingungen, Stile, QR-Codes und Stempel

Hosts, die `form_customization` bekannt geben, nehmen diese weiteren Felder von
`forms` an (alle optional, ältere Dateien und Plugins lassen sie aus):

- Jedes Element eines Schriftfelds oder gezeichneten Formulars nimmt
  `show: {"filled": "…", "page_types": [...]}` an: Es wird nur gezeichnet, wenn `filled`
  (mit Platzhaltern) nicht leer ist, und nur auf Seiten der angegebenen Typen
  (`schematic`, `cover`, `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`).
  `Line`, `Rect` und `Text` nehmen `color: [r, g, b]` an, `Line` und `Rect` `dashed`.
  `{"type": "Qr", "a": {…}, "size": mm, "text": "…"}` zeichnet einen QR-Code
  (Byte-Modus, Stufe M) des gefüllten Texts.
- `forms.page_type_title_blocks` ordnet Seitentypen Schriftfeldnamen zu, und
  `forms.frames[].title_block` nennt das Schriftfeld eines Plotrahmens. Eine Seite
  verwendet ihr eigenes Schriftfeld, sonst das ihres Typs, ihres Rahmens, den
  Projektstandard, Standard.
  `forms.frames[].title_height` ist die Höhe, die der Rahmen für sein Schriftfeld
  freihält, in mm bei 400 mm Rahmenbreite (fehlt oder 0: 32 mm), z. B. 16 für ein
  einzeiliges Schriftfeld.
  `forms.frames[].margin_y` ist der Abstand des Rahmens vom oberen und unteren
  Papierrand (fehlt: `margin`, dann der Abstand auf allen Seiten); `right_strip` und
  `bottom_strip` wiederholen die Zeilenbeschriftung rechts der Zeichenfläche und die
  Spaltenbeschriftung darunter (fehlt: false). `set_frame` speichert für null oder den
  Wert von `margin` kein `margin_y`, und `list_frames` gibt für einen Rahmen ohne es null an.
  `strip` ist die Höhe der Spaltenleiste und `row_strip` die Breite der Zeilenleiste in mm
  (fehlt: `strip`, dann das Maß beider), ebenso gespeichert und aufgeführt.
- `forms.stamp` (`draft`, `review`, `approved`, `released`, `size`, `angle`, `color`)
  ist ein Text, der je nach Zustand des Revisionsablaufs quer über jede Seite gezeichnet
  wird; die Platzhalter `{rev.status}`, `{rev.approved_by}`, `{rev.approved_date}` und
  `{rev.N.approved_by|approved_date}` geben den Zustand an und wer eine Revision
  freigegeben hat.
- Auswertungsformulare nehmen `totals` (unter der letzten Zeile summierte Spalten),
  `hide_sums` (lässt die Summen weg, die die Auswertung selbst bildet, die Preise der
  Stückliste je Währung; sonst nimmt ein Formular sie anstelle der eigenen Summenzeilen
  der Auswertung in seine Summenzeile auf), `new_page` (Spalten, deren Wert eine neue Seite beginnt, wenn er sich ändert), `shade_rows` und `align` (`{column: "Left" | "Center" | "Right"}`) an; eingefrorene
  Berichtsseiten behalten sie in `totals`, `shade_rows` und `align` ihrer Tabelle.

Befehle: `set_stamp`, `set_default_title_block` (`page_type`), `set_frame`
(`title_block`, `title_height`, `margin_y`, `strip`, `row_strip`, `right_strip`, `bottom_strip`, `ladder`, `first_rung`,
`rungs_after_page`: Die Zeilen eines Leiterrahmens sind nummerierte Strompfade, eine Leiter je Spalte, nach NFPA 79;
`list_frames` gibt `ladder` als null oder `{first_rung, rungs_after_page}` an); `set_title_block` nimmt die neuen Elementfelder an. Die
Formularbibliothek (Datei und die Bibliothek `forms` des Artikelservers, `GET` /
`PUT /api/v1/libraries/forms`) trägt auch `frames`; die Kommandozeile lädt und
veröffentlicht sie mit `parts_company_forms` (mit `publish`).

### Live-Felder für Funktionsverweise

Hosts, die `function_cross_references` bekannt geben, lösen die schreibgeschützte
Eigenschaft `function.cross_references` aus dem aktuellen nativen Index der
Betriebsmittel und Unterbrechungspunkte und den Verweiseinstellungen auf. Zeilen von
Eigenschaftsblöcken behalten die gestaltete Platzierung und den Fluss, während ihr Text
umbenannten Seiten, Abschnitten und geänderten Betriebsmittelzielen folgt.
Ihre Links auf die Zielseite je Zeile überstehen den PDF-Export; Text auf der
Zeichenfläche und im SVG verwendet denselben Resolver. Ein explizites Feld ersetzt
den automatischen Verweistext; gewöhnliche Symbole behalten automatische Anmerkungen.
Bibliotheks-/Geistervorschauen ohne Projektkontext lassen die Verweiszeile leer.

Der gemeinsame Befehl `list_cross_references` liefert für jede Funktion `id`, `page`,
`tag`, mehrzeiligen `text` und `references` (`text`, Zielseite `page`, null für fehlende
Ziele, und `id`, das Symbol, zu dem er führt, null bei einem verknüpften Fluidgerät). Eine
mehrfach gezeichnete Funktion listet ihre weiteren Platzierungen nach den anderen Funktionen,
nach Darstellungsart (je eine mit `first_only`); eine Platzierung verweist auf ihre Funktion. Auch eine Kabeldefinitionslinie hat eine Zeile: ihre `id`, das `tag` ihres Kabels und die Linien des Kabels auf anderen Seiten. Die optionalen Filter `id` und `page` verwenden native Symbol-IDs und
Seitennamen. Die Eigenschaft ist auch über `get_properties` und Eigenschaftsauswahlen
verfügbar; `set_properties` weist Versuche zurück, ihren berechneten Wert einzufrieren.

Hosts, die `function_io_points` bekannt geben, lösen auch `function.io_address[n]`, `function.io_description[n]` und
`function.io_location[n]` (`n` von 1 bis 128) an der Hauptfunktion und den Übersichten eines Betriebsmittels auf: die
Adresse, den Funktionstext und den Querverweis seines n-ten E/A-Punkts nach Adresse. Sie sind schreibgeschützt und
ohne einen solchen Punkt leer; `function.io_location[n]` behält seinen Link zum Punkt. Ein Symbol mit allen Kanälen
einer Karte zeigt stattdessen die Adresse und den Kommentar seines n-ten Kanals, ohne Position.

### Eigenschaftspfade und Abfragen

Ein Eigenschaftspfad benennt eine Eigenschaft eines Objekts: `device.rated_power` (vollständiger Name), `rated_power` (Kurzname innerhalb der Objektart), `device.supplementary[2]` (Index) oder `device.part.manufacturer` (Sprünge `.part.` und `.device.` zum zugehörigen Artikel oder Gerät). Eine fehlende Beziehung hat keinen Wert; ein Name, den keine Eigenschaft hat, ist ein Fehler.

`query_property` liefert die Objekte einer `kind` (Vorgabe: der erste Name des `path`), deren Eigenschaft einen Wert hat oder `compare` erfüllt: ein Operator (`=`, `!=`, `<`, `<=`, `>`, `>=`, `~` für enthält) und ein Wert, der im Typ der Eigenschaft gelesen wird. Eine Größe nimmt eine Einheit ihrer Gruppe (`> 5 kW`; ohne Einheit die SI-Basiseinheit) und wird in SI verglichen; eine Einheit einer anderen Gruppe ist ein Fehler.

```json
{"path": "device.drive_power", "compare": "> 5 kW", "kind": "device"}
```

Jedes Ergebnis hat `object` (wie `get_properties` es liest), `title` und `value`. `define_property` nimmt auch `id` (diese Eigenschaft ändern), `kinds` (Objektklassen durch Kommas getrennt), `unit_group` (z. B. `power`), `bounds` (`min..max`) und `pattern` sowie den Typ `quantity`; `list_property_definitions` zeigt `id`, `kinds` und `unit_group`; `rename_property` gibt einer Benutzereigenschaft einen neuen Schlüssel und behält `id`, Werte und Platzierungen; die Eigenschaftsanordnungen, Schriftfelder, Zeichnungsrahmen, Seitenvorlagen, Symbole und Berichtsdefinitionen des Projekts und jeder Norm nennen dann den neuen Schlüssel. IDs von Eigenschaften werden als `"client.counter"` geschrieben (Format 2026.12.27): `list_property_definitions` zeigt auch `id_text`, die ID in dieser Form (`"0.65536"`), und `rename_property` nimmt sie als `property`; `id` bleibt die ganze Zahl der ID (eine eigene Eigenschaft des Clients `c` mit der Nummer `(c + 1) × 65536 + k` hat jetzt die von `"c.(65536 + k)"`, für Client 0 dieselbe Zahl). Die Erweiterungen sind abwärtskompatibel; `API_VERSION` bleibt gleich. Später ergänzt: `define_property` nimmt `overrides` (die Ebenen, auf denen ein Wert gesetzt werden darf, durch Kommas getrennt: `project`, `function`, `object`; standardmäßig alle, `library` für keine), `set_properties` und `define_function` weisen einen Wert auf einer nicht erlaubten Ebene zurück, `set_project_defaults` setzt Werte für das ganze Projekt (die Ebene zwischen Teil und Vorgabe der Definition; `get_properties` zeigt `origin` `project` und `overridden`), und `reset_property` entfernt den Wert eines Objekts, sodass wieder der geerbte angezeigt wird. Ein Wert auf einer Ebene, die die Definition nicht mehr erlaubt, bleibt im Projekt, gilt aber nicht mehr, bis die Ebene wieder erlaubt ist; `get_properties` zeigt die erlaubten Ebenen `levels` und den geerbten Wert `inherited` (der ohne den eigenen Wert des Objekts angezeigt würde) jeder Eigenschaft, sowie mit `unapplied` den eigenen Wert des Objekts, der auf einer Ebene gespeichert ist, die die Definition nicht mehr erlaubt (`reset_property` entfernt ihn). Blockeigenschaften: `define_property` nimmt `format` (den Text eines Formats, das den Wert berechnet, in der Formatsprache; eine neue Definition ohne `format` behält das Format, ein leerer Text entfernt es), `list_property_definitions` zeigt es, `get_properties` zeigt `error`, wo ein Format fehlschlägt (der Wert ist dann `#ERR`), und der Befehl `eval_format` (`object`, `text`) liefert den Wert als `text`, seinen `type`, die benötigten `steps`, die gelesenen Eigenschaften `reads` und die `errors`. Der Befehl `check_format` (`text`, `class` der Eigenschaft, standardmäßig `device`) prüft den Text eines Formats, ohne es auszuwerten: `ok`, die `errors` (ein Syntaxfehler mit seiner Stelle, ein Name, den keine Eigenschaft hat), die gelesenen Eigenschaften `reads` und seine `cost`, die geschätzten Schritte (der aufwendigste Weg durch das übersetzte Format, ein Pfad durch eine Menge zählt mit der Größe, die die Menge im Projekt haben kann); `expensive` sagt, dass die Kosten über dem `limit` von 2000 Schritten liegen, was die Prüfung `expensive_formats` für die Formate der Eigenschaftsdefinitionen meldet. Jedes Format läuft übersetzt, und sein Programm wird nach dem gebundenen Text aufbewahrt. Ein Wert auf einer Überschreibungsebene, die die Definition erlaubt, gilt vor dem Format; ohne eine solche (`overrides` `library`) lehnt `set_properties` ihn ab. Formate, die einander lesen, teilen ein Budget von 10000 Schritten und schachteln höchstens 16 tief; ein Zyklus gibt jeder Eigenschaft darin einen Fehler. Reguläre Ausdrücke und Ersetzungstabellen: Formate haben `regex_match`, `regex_find`, `regex_find_all`, `regex_replace`, `regex_split` und `regex_captures` (auch Muster mit Rückverweisen und Look-arounds; ein Muster, das über die verbleibenden Schritte hinaus zurückläuft, gibt den Fehler eines Formats über seinem Budget) und `replace(value, table)`. Die Befehle `define_replacement_table` (`name`, `entries` als Objekt aus Werten und den Texten, die sie ersetzen, `level` `project` oder `global`, `fallback`) und `remove_replacement_table` (`name`, `level`) verwalten die Tabellen: die globalen werden mit der Eigenschaftsbibliothek exportiert und importiert, die des Projekts nicht. Eine Tabelle, die ein Format nennt, lässt sich nicht entfernen, solange sie die letzte ihres Namens ist, und `check_format` meldet ein Format, das eine Tabelle nennt, die keine Ebene hat. Die Ergänzungen sind abwärtskompatibel. Formaterweiterungen: Die Adressfunktionen `address_byte`, `address_bit`, `address_add(a, bits[, startbit, bitsize])`, `address_byte_add`, `address_word_add` und `address_next_even_byte` arbeiten mit SPS-Adressen der Form `byte.bit` (`2.3`, auch nach einem Operanden wie `I0.6` oder `%IX1.7`, den das Ergebnis behält; eine Zahl nur, wenn sie ganz ist; das Ergebnis ist eine Adresse als Text), `error(text)` beendet ein Format mit einem Fehlerwert (`#ERR`, der Text als Fehler der Eigenschaft: ihr Tooltip im Eigenschaftenfenster und `error` in `get_properties`; `on_error` fängt ihn ab), und der Befehl `freeze_property` (`object`, `keys`) schreibt den Wert, den das Format einer Eigenschaft berechnet, in einem Rückgängig-Schritt als eigenen Wert des Objekts, wo die Definition einen eigenen Wert an einem Objekt erlaubt und kein Wert des Objekts oder des Projekts Vorrang vor dem Format hat (`reset_property` lässt das Format wieder gelten). Die Ergänzungen sind abwärtskompatibel. `define_function` nimmt `through`, die Paare von Anschlusspunkten, durch die der Strom fließt (`1:2 3:4 5:6 N:N'`, getrennt durch Leerzeichen, Kommas oder Semikolons; ein Paar, das nicht aus zwei durch genau einen `:` verbundenen Bezeichnungen besteht, wird abgelehnt), und die Funktionsdefinitionen, die `list_function_definitions` auflistet und `define_function` zurückgibt, zeigen es; ein leerer Wert gibt keine an. Ein Paar, das einen Anschlusspunkt nennt, den die Bezeichnungen der Definition, sonst ihr Symbol, nicht haben, wird abgelehnt (ein Anschlusspunkt ohne Bezeichnung lässt sich nicht nennen: Die Definition braucht dann eigene Bezeichnungen), ebenso ein Paar aus einem Punkt, ein Punkt in zwei Paaren und Paare einer Definition, deren Funktionsvorlage kein Messgerät und keine generische Funktion ist (Paare, die sie schon hat, bleiben ungenutzt, bis ihre Vorlage den Strom wieder durchlässt). Ohne `through` behält eine Definition die Paare ihrer Grundlage, auch Paare, die nicht mehr passen; ein Aufruf, der `symbol` oder `pins` setzt, verwirft diese (gibt keine an) und lehnt in `through` angegebene Paare ab, die nicht passen; Paare, die die eingebauten des Symbols der Grundlage sind, folgen einem neuen Symbol mit eigenen eingebauten Paaren oder neuen Anschlusspunkten. `through_inherited` ist `true` für eine Zähler- oder generische Definition ohne eigene Paare (eine eingebaute außer den Energiezählern `fn.energy_meter` und `fn.energy_meter_ct`, die eigene Paare haben, eine Kopie davon oder eine, die gespeichert wurde, bevor sie Paare angab; sie erbt weiter, wenn sich ihr Symbol oder ihre Anschlusspunkte ändern): Sie übernimmt die der eingebauten Definition des Symbols, auf dem sie platziert ist, die die Anschlusspunkte nach den Beschriftungen dieses Symbols benennen, welche Bezeichnungen die Definition auch hat, und `through` zeigt die ihres eigenen Symbols. Eigene Paare benennen die Bezeichnungen der Definition: Werden die Bezeichnungen in anderer Reihenfolge geschrieben, müssen die Paare neu geschrieben werden. Wandlerzähler (`kwh3_ct`) haben eine eigene eingebaute Definition, `fn.energy_meter_ct`. Die Ergänzungen sind abwärtskompatibel. Prüfung: `set_properties` und `set_project_defaults` weisen einen Wert außerhalb der `bounds` seiner Definition zurück (eine Größe in SI verglichen) und einen, der nicht ganz zu ihrem `pattern` passt; `define_property` weist ein `pattern` zurück, das kein regulärer Ausdruck ist, und nimmt `protection` (`none`, `read_only`: nur Importe, Skripte und Plugins ändern die Werte, der Editor zeigt sie als nicht bearbeitbar; `locked`: jede Änderung eines Werts wird abgewiesen; eine neue Definition ohne diesen Parameter behält den Schutz), das `list_property_definitions` zeigt. Die Ergänzungen sind abwärtskompatibel. Schutz: Der Befehl `set_protection` (`object`: `page:<name>`, `function:<id>` oder `device:<tag>`; `off`; `source` `manual` oder `automatic`) schützt eine Seite, eine Funktion oder ein Betriebsmittel oder hebt den Schutz auf; ein Befehl oder eine Bearbeitung, die eine geschützte Seite (mit allem darauf) oder Funktion ändert oder löscht, die Artikel eines geschützten Betriebsmittels ändert oder eine seiner Funktionen löscht, wird mit dem Grund abgelehnt und ändert nichts; nur `set_protection` ändert den Schutz, und ein `automatic` hebt nie einen `manual` Schutz auf. Die Erweiterung ist abwärtskompatibel. `define_function` nimmt `residual_release` (ein Leitungsschutzschalter mit Fehlerstromauslöser, ein FI/LS-Schalter; abgelehnt für eine Definition, die kein Leitungsschutzschalter ist; ohne Angabe wie es die eingebaute Definition seines Symbols vorsieht), und die Funktionsdefinitionen, die `list_function_definitions` auflistet und `define_function` zurückgibt, zeigen es. Die Erweiterung ist abwärtskompatibel. Die Prüfung `values_at_disallowed_levels` listet je Eigenschaft und Ebene die Werte, die auf einer Ebene stehen, die die Definition einer Benutzereigenschaft nicht mehr erlaubt (Roadmap 2.14); ihre Schnellkorrektur, der Befehl `remove_disallowed_values`, entfernt sie in einem Rückgängig-Schritt und gibt `removed` und `values` (`key`, `level`, `count`) zurück. Die Erweiterung ist abwärtskompatibel. Lebenszyklus der Benutzereigenschaften: `deprecate_property` (`key`, `deprecated`, standardmäßig `true`) markiert eine Eigenschaft als nicht mehr für neue Verwendung angeboten; ihre Werte bleiben, `get_properties` mit `all` listet sie nur an Objekten, an denen sie einen Wert hat, und `define_property` behält die Markierung. `find_property_uses` (`key`) gibt `count` und `uses`, jeweils mit `kind`, `name` und bei einem Objekt dem `object`, das andere Befehle nehmen; ein Objekt zählt einmal, was immer es von der Eigenschaft enthält, ebenso ein Bibliothekselement, eine Einstellung oder eine Revision, die sie nennt. `list_property_definitions` nimmt `usage` (`used`, `unused` oder `deprecated`) und listet dann nur diese Benutzereigenschaften, jede mit der Anzahl ihrer `uses`; `deprecated` zeigt der Befehl immer. `remove_unused_properties` entfernt die Benutzereigenschaften, die nichts verwendet, in einem Rückgängig-Schritt (listet sie nur, solange `dry_run` nicht `false` ist), und `remove_property_definition` lehnt jetzt eine verwendete Eigenschaft ab und nennt die ersten Stellen. `API_VERSION` bleibt gleich.

Regionen (Roadmap 2.37): Das eingebaute Plugin `regions` hat die Befehle `add_region` (`page`, `points`, `name`, `kind`, die sechs Aspekte, `values`), `update_region`, `delete_region`, `list_regions` und `get_regions_at` (`x` und `y` oder `symbol`). `define_property` nimmt `inherit_from_region`: Ein Objekt ohne eigenen Wert erhält den Wert der innersten umgebenden Region, die einen hat. Weggelassen behält eine Neudefinition das Merkmal; verlangt wird es abgelehnt für andere Klassen als Betriebsmittel, Funktion, Klemme und SPS-Anschluss, für ein Format und für eine Definition, die keinen Wert je Objekt erlaubt, und eine Neudefinition, die es behält, wo es nicht mehr gelten kann, lässt es fallen. `list_property_definitions` zeigt `inherit_from_region`, `get_properties` zeigt `origin` `region`, und `get_page` listet die `regions` der Seite. Ein leerer Wert in `values` entfernt den Wert immer; ein Array oder Objekt als Wert wird abgelehnt. `points` darf die erste Ecke am Ende wiederholen (sie wird weggelassen); eine Ecke mehr als 1000000 mm vom Ursprung wird abgelehnt. `assign_model_option` lässt Regionen aus (sie folgen ihrer Seite) und antwortet mit `skipped_regions` und einer `note`. Die Erweiterungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Fehlende Wörter (Roadmap 2.35): Das eingebaute Plugin `languages` hat den Befehl `missing_words` (optional `language`): je Zielsprache des Projekts (oder der angegebenen) `language` und `words`, die verschiedenen Zeilen der Projekttexte ohne Übersetzung, jede mit ihren `places` (`kind`: `project`, `page`, `symbol`, `text`, `device`, `cable`, `plc_card`, `harness`, `potential`, `pct_loop` oder `revision`; `page`; `object`, ihre ID oder ihr Kennzeichen; `field`). `define_property` nimmt `translate`: Die Werte einer Text- oder mehrzeiligen Texteigenschaft sind Texte in der Quellsprache, die das Wörterbuch in Ausgaben einer anderen Sprache übersetzt und `missing_words` auflistet. Für einen anderen Typ wird es abgelehnt, eine Neudefinition ohne es behält die Markierung, und eine Definition, die einen anderen Typ bekommt, verliert sie. `list_property_definitions` zeigt `translate`. Die Prüfung `translations` gibt an, was sie liest. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Systemwörterbuch (Roadmap 3.11): ein Wörterbuch, das alle Projekte eines Rechners teilen, im CSV des Wörterbuchexports (erste Spalte die Quellzeile, eine Spalte je Sprachcode, Semikolons oder Tabulatoren) in der Datei, die `OPENECRAFT_DICTIONARY` nennt, sonst `dictionary.csv` im Datenordner des Editors; Editor und Befehlszeile lesen es beim Start. `OPENECRAFT_DICTIONARY` muss einen absoluten Pfad nennen; ein Schreiben ersetzt die Datei als Ganzes durch Umbenennen, sodass ein Programm, das sie währenddessen liest, das alte oder das neue Wörterbuch sieht. Der Sprachcode über der ersten Spalte bleibt bei jeder Zeile (`import_system_dictionary` zählt Zeilen als `imported`): eine Zeile, die das Wörterbuch in einer anderen Sprache und nicht in der Quellsprache des Projekts hat, bekommt keine Übersetzung. Es ändert kein Projekt von sich aus: `missing_words` gibt jeder Zeile die Übersetzung, die es hat, als `system` (ein Code mit Region, `de-de`, dient `de` und umgekehrt), und der Befehl `take_system_translations` von `languages` übernimmt diese als ein Rückgängig-Schritt in das Projektwörterbuch (`taken`). Die Befehlszeilenwerkzeuge `import_system_dictionary` (`path` oder `csv`, optional `file`) fügen ihm die Übersetzungen eines CSV hinzu, wobei die neuen gewinnen, und `system_dictionary` (optional `file`) zeigt seine `file`, `entries` und `languages`; der MCP-Server des Editors überlässt beide dem kopflosen. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Anzeigesprachen (Roadmap F22.3): `set_project_languages` nimmt `display`, die Sprachen des Projekts, die die Seiten zusammen in dieser Reihenfolge zeigen (leer: nur die Quellsprache), und `separator`, den Text zwischen ihnen in einer Zeile (leer: untereinander); jeder Befehl, der mit den Sprachen antwortet, gibt beide. `add_text` und `update_text` nehmen `languages`: `source` (wie im Projekt), `stacked`, `side_by_side`, `neutral`, einen Sprachcode, `dialog` (die Sprache der Bedienoberfläche) oder `display1` bis `display5`; die platzierten Eigenschaften nehmen dieselben Werte. `export` ohne `language` zeigt die Anzeigesprachen, damit nur diese Sprache.

Maschinelle Übersetzung (Roadmap 4.13): Der Befehl `fill_translations` von `languages` (`language`, `translations`: ein Objekt aus Quellzeile und Übersetzung) übernimmt die Übersetzungen einer Maschine, eines MCP-Agenten, der `missing_words` gelesen hat, oder eines Übersetzungsdienstes, als ein Rückgängig-Schritt in das Projektwörterbuch (`filled`, `skipped`). Er füllt nur Zeilen ohne Übersetzung in diese Sprache: Eine Übersetzung, die eine Person gemacht hat, bleibt. Die gefüllten Übersetzungen sind als maschinell markiert, bis eine Person sie wieder setzt (`set_translation`, ein CSV-Import, das Systemwörterbuch oder der Bereich Sprachen, der sie in der Warnfarbe zeigt). `list_dictionary` gibt jeder Zeile die Sprachen ihrer maschinellen Übersetzungen als `machine` und nimmt `machine` (einen Sprachcode), um nur diese Zeilen zu listen. Die Projektdatei hält die Markierungen als `machine` in `data/languages.json`, ausgelassen, wenn es keine gibt. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Übersetzer (Roadmap 4.13): `reg.translator(name, title, help, |lines, source, target| …)` fügt eine maschinelle Übersetzung der Projekttexte hinzu, die je Zeile eine Übersetzung antwortet (`None`: keine); ein externes Plugin listet sie unter `translators` von `describe` und beantwortet die Anfrage `translate`. Der Befehl `machine_translate` von `languages` (`language`, optional `translator`: leer der erste) sendet ihr die Zeilen ohne Übersetzung in diese Sprache und füllt ihre Antworten wie `fill_translations` ein, als ein Rückgängig-Schritt (`filled`, `skipped`, `translator`). Der Bereich Sprachen des Editors hat für jede Zielsprache eine Schaltfläche *Maschinelle Übersetzung*, wenn ein Plugin einen Übersetzer anbietet, und führt ihn neben dem Fenster aus. Ein Übersetzer bekommt nur die Zeilen und die Sprachcodes und läuft nur auf einen solchen Befehl oder Klick; ein Dienst, den er aufruft, hält seine Adresse und seinen Schlüssel in den Einstellungen seines Plugins, nie im Projekt. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Platzhalter im Wörterbuch (Roadmap F22.1): `%0` bis `%99` in einer Quellzeile stehen für je eine ganze Folge der Ziffern 0 bis 9, und die Übersetzung setzt sie dort ein, wo sie sie nennt: `Motor %0` übersetzt „Motor 1“, und „1.3kw“ ist `%0.%1kw`. Dieselbe Nummer zweimal steht für dieselben Ziffern; `%05`, `%100` und ein Prozentzeichen ohne Ziffern sind Text. Der Eintrag der Zeile selbst gewinnt, dann der mit den wenigsten Platzhaltern, dann der mit den wenigsten verschiedenen. `set_translation`, `fill_translations`, `import_dictionary`, `import_system_dictionary` und `sync_library` lehnen eine neue Übersetzung ab, die einen Platzhalter nennt, den ihre Zeile nicht hat; `machine_translate` zählt sie als `skipped`. `missing_words` lässt die Zeilen weg, die ein solcher Eintrag übersetzt, `collect_texts` die, die in jede Zielsprache übersetzt sind, `take_system_translations` kopiert den Eintrag selbst, und `suggest_translations` bietet ihn für einen getippten Text an, auf den er passt. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Nummerierte Texte (Roadmap F22.1): Zeilen der Projekttexte, die sich nur in ihren Zahlen unterscheiden, sind eine zu übersetzende Zeile. `missing_words` gibt „Motor 1“ bis „Motor 40“ als ein Wort `Motor %0` mit den Stellen von allen, `collect_texts` macht einen Eintrag daraus (ihre eigenen Einträge ohne jede Übersetzung entfallen), ein Übersetzer bekommt die eine Zeile, und `untranslated` von `list_project_languages` und die Prüfung `translations` zählen sie einmal. Eine Übersetzung für diese Zeile, durch `set_translation`, `fill_translations`, `machine_translate`, eine CSV oder den Bereich Sprachen, ist der Eintrag mit Platzhaltern. Mindestens zwei verschiedene Zeilen des Projekts müssen die Form teilen, übersetzt oder nicht: Eine Zeile allein bleibt, wie sie ist („24 V DC“). Ein Übersetzer muss `%0` zurückgeben: `fill_translations` und `machine_translate` zählen eine Antwort, die einen Platzhalter verloren hat, als `skipped`. `API_VERSION` bleibt unverändert.

Einige Seiten übersetzen (Roadmap F22.5): `missing_words`, `collect_texts` und der Befehl `run_translation` von `languages` nehmen `pages` (Namen und Bereiche) und `working_section`; zusammen bedeuten sie die Seiten, die in beiden sind. Die Texte eines solchen Umfangs sind die auf seinen Seiten und die der Betriebsmittel, SPS-Karten und Kabel, die dort gezeichnet sind; Texte des ganzen Projekts wie seine Beschreibung gehören zu keiner Seite. `missing_words` gibt dann zu jedem Wort `elsewhere` an: die Stellen außerhalb des Umfangs, die es auch verwenden. `run_translation` (`language`, ohne Angabe jede Zielsprache) übersetzt die offenen Texte des Umfangs mit dem Systemwörterbuch und, nur wenn `translator` einen nennt, mit einem Übersetzer, dessen Antworten als maschinell markiert werden; `dry_run` listet die `translations` (`language`, `text`, `translation`, `machine`, `elsewhere`), ohne das Projekt zu ändern, ein Lauf ohne `dry_run` übernimmt sie als einen Rückgängig-Schritt, und `open` zählt je Sprache die Texte, die noch keine Übersetzung haben. Ein Skript und die Agenten des Editors dürfen keinen Übersetzer nennen. `remove_project_language` (`language`) entfernt eine Zielsprache mit allen ihren Übersetzungen (`removed`: deren Anzahl); die Quellsprache wird abgelehnt.

Die Exporte `missing_words` (CSV) und `missing_words_xlsx` (Excel) schreiben die offenen Texte eines Umfangs für einen Übersetzer: den Quelltext, `used_in` und eine Spalte je Zielsprache (`target`: nur eine). Eine CSV-Zelle, die eine Tabellenkalkulation als Formel läse, beginnt mit einem Apostroph, den der Import wieder entfernt. Der Merger `missing_words` liest die Liste über `import_into` zurück, also mit Probelauf, `only`, `overwrite` und einem Rückgängig-Schritt: Texte, die das Projekt nicht hat, werden gelistet und nicht übernommen, eine leere Zelle ändert nichts, eine Übersetzung, die einen falschen Platzhalter nennt oder der einer fehlt, und eine Formel ohne Text werden mit dem Grund ausgelassen, und eine Übersetzung eines Menschen bleibt, wenn sie nicht überschrieben wird. Ein Exporter, dessen Texte in der Quellsprache bleiben müssen, ruft nach seiner Registrierung `Registry::source_texts` auf. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt gleich.

Mengen der Stückliste (Roadmap F13.13): Die Exporte `bill_quantities_csv` und `bill_quantities_xlsx` des eingebauten Plugins `devices` schreiben eine Zeile je Artikelverweis eines Betriebsmittels mit den Spalten `id`, `device`, `part_number`, `description`, `manufacturer`, `position`, `quantity`, `counted` und `editable` und eine Zeile mit `editable` `no` für das, was das Programm daneben zählt. Der Merger `bill_quantities` liest `id`, `part_number`, `quantity` und, falls vorhanden, `position` über `import_into` zurück; eine `.xlsx`-Datei hat mehr als einen Merger, nennen Sie ihn also mit `merger`. Der Befehl `import_bill_quantities` (`text`: das CSV, `dry_run`: ohne Angabe true) antwortet wie `import_into`: `applied`, `changed`, `unchanged`, `ambiguous`, `rows` mit den Änderungen oder dem Grund und `ignored_fields`. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt gleich.

Texte, die nicht übersetzt werden (Roadmap F22.1): Die Befehle `add_do_not_translate` und `remove_do_not_translate` von `languages` (`text`: eine Zeile oder mehrere) setzen eine Zeile der Projekttexte auf die Liste des Projekts mit den Texten, die bleiben, wie sie sind, und nehmen sie wieder herunter, je ein Rückgängig-Schritt (`added`, `removed`); `list_do_not_translate` gibt die Liste. Ein Eintrag darf Platzhalter haben (`OEC-%0`). Ein Text der Liste bleibt in der Ausgabe jeder Sprache unverändert, auch wenn das Wörterbuch einen Eintrag für ihn hat; `missing_words`, die Prüfung `translations`, `collect_texts`, `suggest_translations`, die CSV des Wörterbuchs und die Zeilen für einen Übersetzer lassen ihn weg, und `fill_translations` zählt ihn als `skipped`. Sein Eintrag im Wörterbuch bleibt und gilt wieder, sobald der Text nicht mehr auf der Liste steht. Die Projektdatei hält die Liste als `keep` in `data/languages.json`, weggelassen, wenn sie leer ist. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt gleich.

Was übersetzt wird (Roadmap F22.4): `translation_extent` von `languages` listet die Textarten auf (`text_kinds`: `kind` und `field` der Stellen, die `missing_words` gibt, etwa `symbol.function_text`, `text.text` oder `device.` mit dem Schlüssel einer Eigenschaft mit dem Kennzeichen Übersetzen) und die Seitentypen (`page_types`), jeweils mit `key`, `title` und `translated`. `set_translation_extent` (`text_kinds`, `page_types`: Schlüssel, durch Kommas oder Leerzeichen getrennt; `translate`) schaltet sie in einem Rückgängig-Schritt ein oder aus. Ein ausgeschalteter Text bleibt in der Ausgabe jeder Sprache und in den Anzeigesprachen der Seiten unverändert, und `missing_words`, `collect_texts`, die Prüfung `translations` und die Zeilen für einen Übersetzer lassen ihn aus. Sein Eintrag im Wörterbuch bleibt und übersetzt dieselben Wörter an anderen Stellen weiter. Die Projektdatei hält das Ausgeschaltete als `skip_texts` und `skip_pages` in `data/languages.json`, weggelassen, wenn alles übersetzt wird. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` ist unverändert.

Vorschläge beim Tippen (Roadmap 4.13): Der Befehl `suggest_translations` von `languages` (`text`, optional `limit`, ohne Angabe 10) listet die Zeilen des Projekt- und des Systemwörterbuchs, die den Text enthalten, ohne Beachtung der Groß- und Kleinschreibung, und eine Übersetzung in eine Zielsprache haben: die, die mit ihm beginnen, zuerst. Jede hat `text`, `translations` (Sprachcode zu Übersetzung, die des Projekts vor der des Systems) und `system` (wahr für eine Zeile, die nur das Systemwörterbuch hat). Der Funktionstext, die Seitenbeschreibung und die freien Texte des Editors bieten sie beim Tippen in einem Popup unter dem Feld an; die Wahl eines Vorschlags setzt den Text und kopiert die Übersetzungen, die das Projektwörterbuch nicht hat, hinein, als ein Rückgängig-Schritt. Nur die Wörterbücher werden gelesen: Beim Tippen verlässt nichts den Computer. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Platzierte Eigenschaftstexte: Der Befehl `remove_placed_property` (`id`, `key`) des eingebauten Plugins `properties` entfernt den Text des Schlüssels, jede Kopie davon, und antwortet mit `removed` und `placed`; ein Schlüssel, der am Symbol nicht platziert ist, und ein Schlüssel, an den ein anderer Text des Symbols angedockt ist, werden abgelehnt. `get_page` listet die `placed_properties` jedes Symbols: `key`, `dx`, `dy`, `size`, `hidden` und `dock_to`. `place_property` und `remove_placed_property` ignorieren Leerzeichen um `key`. Die Erweiterungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Listeneigenschaften: Ein `format` von `define_property`, das mit `each` beginnt, definiert eine Liste (`each point in connection_points`, danach `name: point.name` und weitere Teile, einer je Zeile). `list_property_definitions` liefert ihre `parts` (`null` bei jeder anderen Eigenschaft) und `get_properties` einen Wert für jeden Teil jedes Eintrags, `user.io[2].address`; diese Schlüssel gelten auch in `place_property`. Der Befehl `place_list_property` (`id`, `key`, optional `parts` und `distance` in mm, ohne Angabe 5) platziert die Texte aller Einträge neben einem Symbol, eine Zeile je Eintrag und eine Spalte je Teil; er antwortet mit `added`, den Schlüsseln der neuen Texte, und `placed`. Ein bereits platzierter Text bleibt, wo er ist. `eval_format` gibt eine Liste als Zeilen aus Schlüssel und Wert. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Eigenschaftsgalerie: `list_property_gallery` (optional `filter` und `object`) listet die mitgelieferten vorgefertigten Eigenschaften: `entry`, `name`, `description`, `class`, `format` und `preview` (`object` und `text`: was sie an dem Objekt ergibt, oder am ersten des Projekts, an dem sie einen Text ergibt; `null`, wenn es keines gibt). Sie stehen in keiner Liste des Projekts und werden dort nie berechnet, bis `add_gallery_property` (`entry`, optional `key`) eine als benutzerdefinierte Eigenschaft hinzufügt; die Antwort ist die von `define_property`. Ein Plugin ergänzt eigene Einträge mit `reg.gallery_property(Entry { … })`, ein externes listet sie als reine Daten unter `gallery` von `describe`: `key` (snake_case, eindeutig), `name`, `description`, `class` (`device`, `function`, …) und `format`; ein Format, das sich nicht lesen lässt, führt zur Ablehnung des Plugins. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Automatischer Funktionstext: Die Eigenschaft `function.automatic_text` ist der eingetragene Funktionstext, sonst das, was das Format `function.automatic_text_format` an der Funktion ergibt; ohne Format ist es der Pfadfunktionstext der Spalte. Das Format ist ein gewöhnlicher Wert: `set_project_defaults` setzt es für das Projekt, `defaults` von `define_function` für eine Funktionsdefinition, `set_properties` für eine einzelne Funktion; ein Text, der kein Format ist, wird abgelehnt. Die Beziehung `signal_target` eines Anschlusspunkts führt zu den ersten Funktionen, die sein Signal unterbrechen, durch Klemmen, Stecker und Abbruchstellen und auf andere Seiten. `enter_automatic_function_texts` (optional `ids`) trägt den automatischen Text der Funktionen ohne eigenen als einen Rückgängig-Schritt ein und antwortet mit `changed`, ihren IDs; ohne `ids` bleiben freigegebene Seiten, wie sie sind, eine der `ids` auf einer freigegebenen Seite wird abgelehnt. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Lokale Änderungen an Platzierungsschemas: Ein Text, der an einem Symbol mit Schema geändert wird (`place_property` oder im Textmodus des Editors verschoben oder formatiert), wird als benutzerdefiniert markiert, und erneutes Platzieren des Schemas (`apply_property_scheme` ohne `ids`, `edit_property_schemes`) behält ihn. `apply_property_scheme` mit `ids` ersetzt jeden Text. Der Befehl `reset_placed_property` (`id`, `key`) übernimmt den Text des Schlüssels wieder aus dem Schema; ein Schlüssel, den das Schema nicht platziert, wird wie mit `remove_placed_property` entfernt. Er antwortet mit `scheme`, `placed` und `user_defined`. `get_page` gibt jedem Symbol mit Schema `scheme` und `user_defined` und jedem Eintrag von `placed_properties` `user_defined`. Ein Projekt mit einem solchen Text wird im Format 2026.12.27 geschrieben. Die Erweiterungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Weitere Platzierungen: ein Symbol, das eine anderswo gezeichnete Funktion zeigt (Roadmap 2.19), hat in `get_page` `placement_of`, die Element-ID des Symbols dieser Funktion; `label` und `function_text` sind die der Funktion. `update_symbol` mit `label` oder `function_text` und die Befehle für Eigenschaften ändern die Funktion und werden abgelehnt, wo sie auf einer freigegebenen Seite gezeichnet ist.

Operationen für Platzierungen (Roadmap 2.19): Das eingebaute Plugin `drawing` hat fünf Befehle für die Symbole eines Betriebsmittels. `id` ist die Element-ID eines Symbols; `list_placements` gibt zu jedem Symbol auch `function` an, die ID des Symbols, das seine Funktion hält, und `main`, ob diese Funktion die Hauptfunktion des Betriebsmittels ist oder sein könnte. `place_function` (`id`, `page`, `symbol`, `x`, `y`, optional `rotation`, `mirror` und `exact`) zeichnet die Funktion von `id`, einer Funktion oder einer ihrer Platzierungen, noch einmal. `x` und `y` werden auf 4 mm gerundet; mit `exact` bleiben sie wie angegeben. Das neue Symbol ist eine weitere Platzierung und muss ein einpoliges Symbol oder ein Übersichtssymbol sein; auf einer Übersichtsseite geht jedes Symbol außer einem R&I-Symbol. Eine nur einpolig gezeichnete Funktion nimmt auf einer Schaltplanseite ihr mehrpoliges Symbol an: Dann ist das neue Symbol die Funktion und das alte ihre Platzierung, und die Antwort nennt dies in `function_moved` (`from`, `to`). Das lehnt der Befehl ab, wenn ein anderes Symbol die Hauptfunktion des Betriebsmittels hat (eine Hilfsfunktion bleibt daneben Hilfsfunktion), wenn die einzige Hauptfunktion zu einem Kontakt würde, und bei einem R&I-Symbol. `move_placement` (`id`, `x`, `y`, optional `page`) verschiebt ein Symbol, auch auf eine andere Seite; es behält seine ID, sein Kennzeichen und seine Verknüpfungen, und die Leitungen der Seite, die es verlässt, bleiben dort. Beide lehnen eine Grafikseite, eine nicht aktive Darstellungsart und eine zweite Platzierung einer anderen Art als `overview` ab; `move_placement` hält auch die Funktion selbst von einer Übersichtsseite fern, außer ihr Symbol ist ein Übersichtssymbol, ebenso die einzige Hauptfunktion eines Betriebsmittels, die einpolig gezeichnet ist. `replace_symbol` (`id`, `symbol`) tauscht das Symbol gegen eines mit derselben Anzahl von Anschlusspunkten und lehnt eine andere Anzahl ab, die `update_symbol` annimmt; eine weitere Platzierung bleibt bei beiden eine. Ein Tausch, der die Darstellungsart ändert, wird wie ein Verschieben geprüft und abgelehnt, wenn das Betriebsmittel danach keine Hauptfunktion hätte. Diese drei antworten mit dem Symbol, seiner `page` und seiner Darstellungsart (`type`), die ersten beiden auch mit `wires_cut`, wenn das Symbol in Leitungen eingefügt wurde. `remove_placement` (`id`) entfernt ein Symbol und antwortet mit `removed`, `tag` und `function`, dem Symbol, das die Funktion jetzt hält, oder `null`, wenn die Funktion mit ihrem einzigen Symbol entfallen ist. Es lehnt die einzige Platzierung der Hauptfunktion ab; eine Übersicht oder ein Element des Schaltschrankaufbaus zählt nicht als weitere. `set_main_function` (`id`) macht die Funktion zur Hauptfunktion ihres Betriebsmittels: Dessen andere Symbole einer Hauptfunktion werden Hilfsfunktionen. Es antwortet mit `tag`, `main` und `auxiliary` (deren IDs) und lehnt eine Funktion ab, die in keiner Darstellung steht, die die Hauptfunktion halten kann, und neben anderen Funktionen ein Symbol, das keine Hauptfunktion zeichnet, etwa einen Kontakt. Ein Betriebsmittel, dem nur Hilfsfunktionen bleiben (seine Hauptfunktion gelöscht oder mit anderem Kennzeichen, eine Kopie), erhält die erste davon als Hauptfunktion. Alle fünf lehnen ein Symbol ab, das zu keinem Betriebsmittel gehört, eine Tragschiene, einen Kanal oder ein anderes Element des Schaltschrankaufbaus, das kein Betriebsmittel ist, und eine Änderung auf einer freigegebenen Seite. Die Darstellungsart ergibt sich aus der Seite und dem Symbol. Die Projekteinstellung `project.active_representation_types` nennt die aktiven Arten, ihre Schlüssel durch Kommas getrennt (`multi_line`, `single_line`, `overview`, `pid`, `fluid`, …; leer: alle), und lehnt einen unbekannten Schlüssel ab; die Prüfung `representation_types` warnt vor Symbolen von Betriebsmitteln, die in einer anderen Art gezeichnet sind. Geht eine Funktion auf ein anderes Symbol über, durch `remove_placement`, `place_function` oder das Löschen ihres Symbols, ist von da an dieses Symbol mit seiner eigenen Element-ID die Funktion: Lesen Sie die ID aus der Antwort oder erneut aus `list_placements`. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert. `link_placement` (`id`, `function`) macht das Symbol `id` zu einer weiteren Platzierung der anderswo gezeichneten Funktion `function` seines Geräts: ein einpoliges oder Übersichtssymbol, oder eine mehrpolige Darstellung auf einer Schaltplanseite mit derselben Art von Funktion und denselben Anschlussbezeichnungen, die ihr Paarverweis wird (Typ `pair_cross_reference`, wie in EPLAN). Ein Paarverweis hat keine Verbindungen: `link_placement` lehnt eine Darstellung mit Verbindungen ab und nennt ihre verbundenen Anschlüsse. Die verbundene Funktion und ihr Paarverweis verweisen aufeinander, und die Hauptfunktion des Geräts führt diese Funktion nicht mehr auf. Mit `function` 0 ist das Symbol wieder eine eigene Funktion. Es antwortet mit `id`, `function` und dem Darstellungstyp (`type`). Die Projektprüfung meldet Anschlussbezeichnungen eines Geräts, die zwei seiner gleich dargestellten Funktionen verwenden, und bietet `link_placement` als Schnellkorrektur an. Eine mit `place_function` auf einer Schaltplanseite noch einmal gezeichnete Klemme ist ein Teil von ihr: dort verdrahtet und mit der Klemme verbunden, mit den nächsten freien Anschlüssen ihres Artikels. `distribute_terminal` (`id`, `page`, `x`, `y`, optional `dx`, `dy` und `count`) zeichnet Teile in einer Reihe, bis alle Anschlüsse des Artikels gezeichnet sind, oder `count` davon, und antwortet mit `terminal`, `pieces` und `wires_cut`; `get_strip` nennt die `pieces` jeder Klemme. `optimize_terminals` (`strip`, optional `ids`, `part`, `part_n`, `part_pe`, `part_shield`, `points`, `keep_designations`, `keep_point_designations`, `sort_connected`, `sort_pe` und `scheme`) sammelt verbundene Teile zu vollständigen Klemmen; es antwortet wie `get_strip` mit `optimized` (je Klemme `id`, `key`, `was`, `drawings`, `points`, `part` und `changed`), `jumpers_made`, `order_changed` und `left_out` (`id`, `key`, `reason`). Mit `dry_run` nennt es nur diese und ändert nichts.

Platzierungen im Schaltschrankaufbau (Roadmap 2.19): ein Element eines ganzen Betriebsmittels ist die Platzierung `panel_2d` der Hauptfunktion seines Betriebsmittels. `list_placements` gibt auch dafür `function` und `main` an; `function` ist `null` bei einer einzeln platzierten Klemme oder einem einzeln platzierten Artikel und bei einem Betriebsmittel ohne Hauptfunktion. Gespeichert wird dafür nichts: nach `set_main_function` gehört das Element zur neuen Hauptfunktion, und `rename_device` benennt das Element mit dem Betriebsmittel um. `place_function` mit `enclosure` (optional `face`) statt `page` und `symbol` platziert dort das Betriebsmittel der Hauptfunktion `id` (`id` darf auch das Element eines ganzen Betriebsmittels im Schaltschrankaufbau sein: es steht für seine Funktion), mit Artikel und Größe aus seinen Artikeln, und antwortet mit dem Element, seinem `enclosure`, `type` und `function`. Es lehnt eine Funktion ab, die nicht die Hauptfunktion ist, ein Betriebsmittel, das schon im Schaltschrankaufbau steht (auch mit seiner Gerätegruppe oder seinem Ventil), einen Raum sowie `page`, `symbol`, `rotation`, `mirror` oder `exact` neben `enclosure`. `remove_placement` nimmt das Element `id` eines Betriebsmittels aus dem Schaltschrankaufbau; was darauf montiert ist, bleibt. Sein `function` ist die Funktion, die das Element gezeigt hat und die im Stromlaufplan bleibt, oder `null`, wo `list_placements` `null` angibt. `move_placement`, `set_main_function` und `replace_symbol` lehnen ein Element des Schaltschrankaufbaus ab: `set_panel_item` verschiebt es. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Gegenstecker (Roadmap 2.21): eine Zeile von `project.plugs` kann `mate` haben, die verborgene ID des Betriebsmittels ihres Gegensteckers (sein Kennzeichen ist der Schlüssel dieser ID in `device_ids`); die Pins eines Steckers und seines Gegensteckers mit derselben Bezeichnung sind gesteckt, wenn beide Zeilen einander nennen. Das eingebaute Plugin `plugs` hat die Befehle `couple_plugs` (`plug`, `counterpart`; ein zuvor gekoppelter Stecker wird von seinem bisherigen Gegenstecker gelöst, ein Kennzeichen, das kein Stecker ist, wird abgelehnt) und `uncouple_plugs` (`plug`), jeder ein Rückgängig-Schritt für beide Stecker, und `get_plug` zeigt `counterpart` (`id` und `plug`, `null` ohne Gegenstecker). Die Steckerzeilen haben sich geändert, daher ist `API_VERSION` 2; ein für 1 geschriebenes Plugin läuft weiter, und ein Projekt, mit dem es antwortet, behält `mate`, wie es es bekam.

Steckerdefinitionen (Roadmap F08.15): eine Zeile von `project.plugs` kann `definition` haben mit `kind` (`plug`, `coupling`, `receptacle`), `side` (`Pair`, `Male`, `Female`), `function_text` und `pins`, den Bezeichnungen mit der Seite jedes Pins; der Stecker besteht dann ohne platzierten Pin. Eine Zeile der Artikel eines Betriebsmittels kann `pins` haben, die Bezeichnungen der Steckerpins, an denen sie sitzt: Sie zählt für jeden einmal. Das Plugin `plugs` hat die Befehle `define_plug` (`plug`, optional `kind`, `side`, `function_text`, `part`), `add_plug_pins` (`plug`, optional `pins`, `side`; ohne `pins` die der Gehäuse), `remove_plug_pins` (`plug`, `pins`), `rename_plug_pin` (`plug`, `pin`, `new`) und `set_plug_contacts` (`plug`, `pins`, optional `parts`, optional `side`: `male` oder `female`, deren Kontakte ersetzt werden, während die der anderen Seite bleiben; `list_devices` zeigt sie als `side` des Artikels). Für einen definierten Stecker zeigt `get_plug` auch `definition` und an seinen Pins `defined`, `not_placed` und `contacts`; `list_plugs` zeigt `definition` und `pins_defined`, `list_devices` die `pins` eines Artikels. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt gleich.

### Geordnete Normen

Hosts, die `library_standards` bekannt geben, halten `standards` im Projekt: `order` (die Normen vor General, die erste mit einem Schlüssel gewinnt), `kinds` (Listen einzelner Arten), `pins` (nach Art und Schlüssel die Norm, bei der ein Element bleibt) und `libraries` (nach Norm ihre `plot_frame`, `macro`, `page_template`, `plot_style_table`, `title_block`, `report_form` (ein Objekt nach dem Namen der Auswertung), `report_scheme`, `report_definition`, `table`, `labeling_scheme`, `import_scheme`, `export_profile`, `numbering_scheme`, `property_scheme`, `check_scheme`, `revision_style`, `revision_index_scheme`, `comparison_scheme`, `workflow_bundle`, `symbol` und `component_class` (Fenster- und Seitenmakros)). Ein Plotrahmen, ein 3D-Makro, eine Seitenvorlage, ein Schriftfeld, ein Berichtsformular (Schlüssel: der Name der Auswertung), ein Auswertungsschema (Schlüssel: `<report>/<name>`), eine Auswertungsdefinition, eine globale Ersetzungstabelle (`table`), ein Beschriftungsschema, ein Importschema, ein Exportprofil, ein Nummerierungsschema (Schlüssel: die Art, die es nummeriert), ein Vergleichsschema, ein Fenster- oder Seitenmakro oder die Plotstiltabelle wird über seinen Schlüssel in den Normen der Liste bis hinunter zu General, den eigenen Elementen des Projekts, gesucht. Ein Projekt, dessen Normen Elemente enthielten, wurde im Dateiformat 9 geschrieben, eines ohne im Format 8; seit dem Format 2026.12.27 wird jedes Projekt im neuesten Format geschrieben. Ein Plugin, das mit einem Projekt antwortet, behält `standards`, wie es sie bekommen hat; Felder und Arten, die der Host nicht kennt, bleiben ebenfalls erhalten.

Eigenschaftsanordnungen, Prüfschemas, Revisionsstile und die Nummernschemas des Revisionsindex werden über die Bibliotheks-ID eines Elements genannt: `scheme` eines Symbols, `scheme_id` von `check_settings`, `style` und `index_scheme` von `revision_marking`. Ein solcher Verweis steht für den Schlüssel des Elements mit dieser ID, in General oder in einer anderen Norm, und der Schlüssel wird in der Liste gesucht: Eine Änderung der Liste ändert also das Element und lässt den Verweis, wie er ist. Ein bei einem Abgleich umbenanntes Element behält seine ID, der Verweis folgt ihm also. Nimmt eine Änderung das Element weg und eine andere Norm hat eines mit seinem Namen, bekommt der Verweis dessen ID; müssten sich dafür Symbole einer freigegebenen Seite ändern, wird die Änderung abgelehnt und die Seite genannt. Wird eine Elementdatei von Hand gelöscht, kann nichts es ablehnen: Die Prüfung `standards` warnt dann vor der Wahl, deren Element keine Norm mehr hat. Kommt eine Anordnung nach `set_standards`, `pin_library_item`, `copy_library_item`, `remove_library_item` oder `sync_library` aus einer anderen Norm, werden ihre Symbole auf den änderbaren Seiten wieder nach ihr platziert. Eine Änderung, nach der keine Norm mehr eine von Symbolen verwendete Anordnung oder das gewählte Prüfschema, den gewählten Revisionsstil oder das gewählte Nummernschema des Revisionsindex hätte, wird abgelehnt. Solange eine Norm sie verdeckt, lehnen die Befehle, die diese Elemente ändern, dies ab, auch `set_check`, `set_message_level`, `set_message_type` und `import_check_scheme`, die das verwendete Prüfschema ändern. `list_property_schemes` und `list_check_schemes` geben `standard` aus.

Eine Norm des Projekts kann auch Symbole enthalten: unter ihrem eigenen Schlüssel `user:` oder unter dem Schlüssel eines mitgelieferten Symbols, an dessen Stelle sie dann gezeichnet werden. `copy_library_item` mit `kind` `symbol` kopiert ein Symbol des Projekts in eine Norm, mit `as` (`coil`) unter dem Schlüssel des mitgelieferten Symbols. Unterscheidet sich ein Symbol, das anstelle eines mitgelieferten gezeichnet wird, in mehr als der Zeichnung, haben die Antworten von `set_standards`, `copy_library_item`, `remove_library_item` und `pin_library_item` `symbol_differences`, eine Liste aus `key`, `standard` und `differs` (`points`, `function`, `connections`: Brücken, innere Punkte, Fluidanschlüsse und Richtungen), und die Prüfung `standards` meldet es: Die Netze der Seiten können dann andere sein. In Berechnungen und der Simulation bleibt es, was der mitgelieferte Schlüssel ist. Die Symbole, die das Projekt für eine Norm enthält, werden vor den mitgelieferten desselben Namens gesucht: `nfpa` des Projekts kommt also vor der mitgelieferten `nfpa`. Kein platziertes Symbol ändert sich: Jede Seite mit dem Schlüssel zeichnet das zuerst gefundene Symbol, Exporte ebenso. Eine Änderung, nach der ein Symbol andere Anschlusspunkte (Bezeichnung und Position) hätte als vorher, wird abgelehnt und nennt sie, weil dort Verbindungen enden; ebenso eine, nach der keine Norm mehr ein platziertes Symbol hätte. Die mitgelieferten Symbole können nicht in eine Norm kopiert oder aus ihr entfernt werden.

`adopt_us_conventions` (Plugin `standards`) übernimmt die US-Konventionen in einem Schritt: Die Projekteigenschaft `project.units` wird `in` (Längen, Koordinaten und neue Bemaßungen in Zoll), `nfpa` kommt vor die Normen, und `Tabloid ladder (NFPA)` wird der Standardrahmen der Seiten, die keinen wählen; die Antwort hat `units`, `default_frame` und `standards`.

Das eingebaute Plugin `standards` hat die Befehle `list_standards`, `set_standards` (`order`, `kind`), `copy_library_item`, `remove_library_item`, `pin_library_item` (ein leeres `standard` nimmt das Anheften zurück; abgelehnt, wenn es keines gibt) und `resolve_library_item` (`kind`, `key`). `set_library_master` (`folder`; leer nimmt sie zurück) legt die Stammbibliothek von General fest, einen Ordner des Unternehmens, den `sync_library` als `source` nimmt, wenn keine genannt ist, und mit dem der Editor beim Öffnen des Projekts vergleicht (`masters` von `list_standards`). `set_library_follow` (`mode`: `offer` oder `apply`; `followed` von `list_standards`) legt fest, wie das Projekt dieser Stammbibliothek folgt: Mit `apply` übernimmt der Editor die in der Stammbibliothek neueren Elemente ohne Rückfrage als ein Rückgängig-Schritt, wenn das Projekt geöffnet wird und bei *Bibliothek abgleichen…*, und bietet nur den Rest an (nie ein neues Element, ein auf beiden Seiten geändertes, eine neuere Kopie des Projekts oder ein angeheftetes Element); ohne Stammbibliothek abgelehnt, und das Zurücknehmen der Stammbibliothek nimmt den Modus mit. `list_standards` nennt die Arten, die eine Norm enthalten kann, in `can_hold` und die, die bei General bleiben, in `general_only` (`kinds` und `reason`). `set_standards`, `pin_library_item`, `copy_library_item` und `remove_library_item` antworten mit `changed`: den Plotrahmen, Schriftfeldern, Berichtsformularen, Auswertungsschemata und Auswertungsdefinitionen, den globalen Ersetzungstabellen, die die Formate nennen, dem gewählten Beschriftungsschema und den Nummerierungsschemata der Arten, deren Elemente eine Nummer haben, die sich nach der Änderung unterscheiden (`kind`, `key`, `from` und `to`: die Normen, null für ein eingebautes Element), ihren Seiten (`pages`), welche davon freigegeben sind (`released`) und ihren Berichtsblöcken (`report_blocks`); auch freigegebene Seiten ändern sich. Bei einer Eigenschaftsanordnung sind `pages` die Seiten, deren Symbole nach ihr platziert sind, und die freigegebenen (`released`) behalten ihre Texte. `set_standards` und `remove_library_item` werden unter Nennung der Seiten abgelehnt, wenn ein Plotrahmen, ein Schriftfeld, ein Auswertungsschema oder eine Auswertungsdefinition, die die Seiten (oder Berichtsblöcke) verwenden, nicht mehr gefunden würde (ein Schriftfeld mit dem Namen eines eingebauten fällt auf dieses zurück; eine Auswertung ohne eigenes Formular zeigt alle ihre Spalten), und wenn ein Format seine Ersetzungstabelle oder die Beschriftung das gewählte Beschriftungsschema verlöre. Das Bearbeiten oder Löschen eines Elements, das eine Norm verdeckt, lehnen `set_frame`, `delete_frame`, `set_title_block`, `title_block_from_dxf`, `add_title_block_image`, `rename_title_block`, `delete_title_block`, `set_report_scheme`, `move_report_column`, `define_report`, `delete_report`, `save_page_template`, `delete_page_template`, `save_panel_macro`, `import_plot_styles`, `define_replacement_table` und `remove_replacement_table` (Ebene `global`), `set_marking_scheme` (die Auswahl wird nicht abgelehnt), `move_marking_column`, `set_import_scheme`, `remove_import_scheme`, `set_export_profile`, `remove_export_profile` und `set_numbering_scheme` ab; `list_page_templates` und `list_title_blocks` geben `standard` an (die Norm, aus der ein Element kommt, null für ein eingebautes) und zählen ein Element nur als `builtin`, solange keine Norm es hat; auch `list_report_schemes`, `list_report_definitions`, `marking_schemes`, `list_import_schemes`, `list_export_profiles` und `list_numbering_schemes` geben `standard` an; eine geladene Eigenschaftsbibliothek lässt die Ersetzungstabellen aus, die eine Norm verdeckt; `parts_company_forms` lässt die Plotrahmen, Schriftfelder, Auswertungsschemata und Auswertungsdefinitionen aus, die eine Norm verdeckt, und nennt sie in `shadowed`. Die Prüfung `standards` listet die Plotrahmen, Schriftfelder, Berichtsformulare, Auswertungsschemata und Auswertungsdefinitionen der Seiten, die Ersetzungstabellen der Formate, das gewählte Beschriftungsschema und die Nummerierungsschemata der Arten, deren Elemente eine Nummer haben, die aus einer Norm weiter unten in der Liste kommen als die erste, die ihre Art hat. Namen von Normen werden kleingeschrieben und enthalten nur Buchstaben, Ziffern, `_`, `-` und `.`; Namen in einer Projektdatei werden beim Lesen ebenso vereinheitlicht (`general` ist General: seine Elemente in `libraries` entfallen). `copy_library_item` kopiert nur in eine Norm der Liste der Art. Ein geteiltes Projekt geht auf dem Projektserver nur in das Format 9 über, solange keine andere Sitzung es geöffnet hat (das Speichern wird abgelehnt, bis sie schließen), da Sitzungen älterer Versionen die Änderung nicht bemerken würden. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Elementnummern des Projekts

Die Symbole und Funktionsdefinitionen des Projekts haben eine eigene Elementnummer (Roadmap 3.7) nach dem Nummerierungsschema ihrer Art (`list_numbering_schemes`): `number` eines Symbols und einer Funktionsdefinition in der Projektdatei, weggelassen, wenn leer (ein Projekt mit einer solchen Nummer wird im Format 2026.12.27 geschrieben). `set_item_number` (Plugin `numbering`; `kind` `symbol` oder `function_definition`, `key`, `number`, leer nimmt sie zurück) vergibt sie in einem Rückgängig-Schritt und lehnt eine Nummer ab, die nicht zum Schema passt, die ein anderes Element der Art hat (bei einer Funktionsdefinition auch ein mitgeliefertes) oder deren Segment der Anschlusspunkte (das fünfte; `n` für eine beliebige Zahl) von den Anschlusspunkten des Elements abweicht; `set_numbering_scheme` (`kind`, `segments`: Objekte mit `key`, `name` und `step`, oder `remove`) gibt dem Projekt ein eigenes Schema für eine der beiden Arten (`numbering_schemes` in der Projektdatei, weggelassen, wenn leer; die Bibliotheksart `numbering_scheme`, die auch eine Norm halten kann), ändert keine Nummer und nennt in der Antwort die Elemente, deren Nummer nicht passt (`misfits`), und verglichen wird das Segment `points` eines solchen Schemas; `list_numbering_schemes` gibt die Schemata, die im offenen Projekt gelten, mit der Norm an, aus der sie kommen (`standard`; `null`: mitgeliefert); `list_item_numbers` (`kind`, optional) listet die Elemente mit ihrer `number` (`null`: keine). `list_function_definitions` und `define_function` zeigen `number` (eine mitgelieferte Definition ihre abgeleitete); eine Kopie unter einem anderen Schlüssel (`from`) übernimmt die Nummer ihrer Vorlage nicht. Die Prüfung `item_numbers` meldet solche Nummern, die von Hand in die Dateien geschrieben wurden. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Hosts, die `item_numbers` in `project_features` nennen, behalten diese Nummern, die Schemata und die folgende Reihenfolge im Projekt. Die Reihenfolge des Symbolbaums im Einfügezentrum (Roadmap 3.7) ist `order` des Nummerierungsschemas des Projekts für die Art `symbol`: die Nummer eines Symbols oder die, für die eine Gruppe steht, und ihr Sortierschlüssel; leer wird sie weggelassen, und ein Schema ohne `segments` hat die mitgelieferten. `move_symbol_tree_entry` (Plugin `numbering`; `number` und `before`, `after` oder `reset`) verschiebt einen Eintrag unter denen seiner Gruppe in einem Rückgängig-Schritt, ändert nur Sortierschlüssel und antwortet mit den Nummern der Gruppe in ihrer `order`. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Der Befehl `edit_routing_path` (Plugin `routing`; `enclosure`, `id` und wahlweise `points`, `height`, `width`, `kind`, `classes`, `reserve`, `name`, `closed`, `length`) ändert einen Verlegeweg in einem Rückgängig-Schritt (Roadmap 2.27); was nicht angegeben ist, bleibt, leere `classes` erlauben alle. `closed` und `length` sind neue Felder eines Wegs in der Projektdatei, weggelassen, wenn sie nichts sagen (sie brauchen das Format 2026.12.27, in dem jedes Projekt geschrieben wird). Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

`preferred` von `edit_routing_path` sowie `closed` und `preferred` von `set_panel_item` (nur Kabelkanäle) legen fest, welche Wege die Verlegung meidet oder für welche sie einen Umweg nimmt; `add_routing_path` und `edit_routing_path` nehmen eine `face` (etwa `door`, `left` oder `plane1a`), auf der `points` und `height` angegeben sind, sonst die Montageplatte. Die drei Felder `RoutingPath::preferred`, `PanelItem::closed` und `PanelItem::preferred` fehlen in der Projektdatei, wenn sie falsch sind (Format 2026.12.27).

Die Befehle `add_route_rule` (Plugin `routing`; `wire` als `from|to`, `through` und `avoid` mit IDs von Kabelkanälen, Verlegewegen und Türübergängen, wahlweise `position`), `edit_route_rule` (`id`), `move_route_rule` (`id`, `position`) und `remove_route_rule` (`id`) ändern die geordnete Liste der Verlegeregeln, je ein Rückgängig-Schritt; `list_route_rules` gibt die Regeln mit ihren Schritten und Problemen (Roadmap 2.27). Die erste Regel hat den höchsten Vorrang. Die Prüfung `route_rules` meldet jeden übersprungenen Schritt. `route_rules` ist ein neues Feld des Layouts in der Projektdatei, weggelassen, wenn es leer ist (es braucht das Format 2026.12.27, in dem jedes Projekt geschrieben wird): `{"id": 7, "applies_to": {"Route": "-K1:2|-X1:1"}, "steps": [{"take": "Through", "object": 12}]}`. Statt `wire` hat eine allgemeine Regel `potential` (ein Name), `class` (`power`, `control` oder `signal`) oder `all` (`cables` oder `wires`), genau eines davon; `list_route_rules` gibt denselben Schlüssel zurück, und in der Projektdatei steht `{"Potential": "24V"}`, `{"Class": "Signal"}`, `"Cables"` oder `"Wires"` in `applies_to`. Seit dem Format 2026.12.27 steht in der Liste auch, wie ein Weg von Hand verlegt ist: eine Regel mit dem Ziel `{"Route": "<route>"}` (als das `{"Wire": …}` weiterhin gelesen wird), deren Schritte `{"point": {…}}` und `{"beside": {"route": …, "from": {…}, "to": {…}}}` sind. Das Feld `controls` des Layouts behält nur die Lage und die abgesetzten Enden eines Wegs; seine älteren `points`, `slant_end` und `follow` werden gelesen und zu solchen Regeln. Die Befehle für Wege behalten Namen, Parameter und Antworten; `list_route_rules` gibt diese Regeln unter dem Schlüssel `route`, und `edit_route_rule` lehnt sie ab. Eine solche Regel kann mehrere Schritte `beside` haben, in ihrer Reihenfolge: Die Verlegung verläuft neben jeder zwischen deren `from` und `to`, und die automatische Verlegung legt den Weg zwischen zweien; `follow_route` nimmt `stretch` (ab 1) für einen weiteren und gibt die Verlegungen, denen sie weiter folgt, unter `further` zurück. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert. `through` und `avoid` nehmen auch Segmente eines Kabelbaums mit gespeicherter Topologie, als `-WH1:S1` (Roadmap 2.42): Der Schritt ist `{"take": "Through", "segment": 31}` und führt die Drähte, die im Kabelbaum laufen; `closed` von `set_harness_segment` hält alle Drähte aus einem Segment heraus (Format 2026.12.28).

Die Befehle `add_door_crossing` (Plugin `routing`; `enclosure`, `y` und wahlweise `leaf`, `width`, `length`, `kind`, `classes`, `name`), `edit_door_crossing` (`enclosure`, `id` und was sich ändert) und `remove_door_crossing` (`enclosure`, `id`) ändern die Übergänge der Türflügel, je ein Rückgängig-Schritt; `list_door_crossings` gibt sie mit ihren Problemen, die auch die Prüfung `door_crossings` meldet (Roadmap 2.27). Drähte, Kabel und die berechnete Länge der Schläuche gehen durch sie: zuerst durch einen für ihre Art oder Klasse, dann durch den nächsten. `leaf` zählt in den Befehlen ab 1. `door_crossings` ist ein neues Feld eines Schranks in der Projektdatei, weggelassen, wenn es leer ist (es braucht das Format 2026.12.27, in dem jedes Projekt geschrieben wird); dort zählt `leaf` ab 0: `{"id": 7, "name": "C1", "leaf": 0, "y": 700, "width": 50, "kind": "Wires"}`. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

Der Befehl `field_edit_segment` (Plugin `field`; `segment` und wahlweise `a`, `b`, `kind`, `width`, `height`, `classes`, `divider`, `reserve`, `part`, `length`, `bend_radius`, `closed`, `name`) ändert einen Abschnitt des Trassennetzes der Anlage in einem Rückgängig-Schritt (Roadmap 2.27); was nicht angegeben ist, bleibt, leere `classes` erlauben alle. In einem Abschnitt mit `closed` wird kein Kabel verlegt; auch `field_add_segment` nimmt `closed`, und `field_plan` zeigt es. `closed` ist ein neues Feld eines Abschnitts in der Projektdatei, weggelassen, wenn es nicht gesetzt ist (es braucht das Format 2026.12.27, in dem jedes Projekt geschrieben wird). Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Hashes der Bibliothekselemente

`list_library_items` (Plugin `library`, nur lesend) listet die Bibliothekselemente des
Projekts (Artikel, Symbole, Schriftfelder, Plotrahmen, Makros, Auswertungsschemata und die
übrigen Arten, die ein Projektordner als Dateien von `library/` schreibt), jedes mit
`standard` (`general` oder die Norm des Projekts, die es enthält), `kind`,
`key`, `id` und `hash`. `kind` listet nur die Elemente einer Art: `part`, `symbol`, `title_block`, `plot_frame`, `macro`, `report_scheme`, `property_scheme`, `function_definition`, `property`, `table`, `page_template`, `layer`, `report_form`, `rule_set`, `plot_style_table`, `dictionary`, `labeling_scheme`, `page_type`, `report_definition`, `check_scheme`, `view_definition`, `revision_style`, `revision_index_scheme`, `segment_definition`, `script`, `numbering_scheme`, `comparison_scheme`, `component_class`, `workflow_bundle`, `macro_update_scheme`, `member_numbering`, `designation_scheme`, `parts_import_scheme`; ein
anderer Name ist ein Fehler, der diese aufzählt.

`pin_library_revision` (`kind`, `key`; `unpin` nimmt es zurück) heftet ein Bibliothekselement
auf dem Stand des Projekts an: `sync_library` und der Dialog *Bibliothek abgleichen* führen es
mit dem Fall `pinned` auf und ersetzen oder entfernen es nicht, auch wenn die Quelle neuer ist,
und ein `take` davon wird abgelehnt. Die Anheftungen stehen in `standards.revision_pins` (je Art
die IDs der Elemente, sodass eine Anheftung einer Umbenennung folgt); `list_library_items` gibt
sie als `revision_pins` aus. `unpin` nimmt eine solche ID auch als `key`: die Anheftung eines
Elements, das es nicht mehr gibt, findet kein Schlüssel.

Eine Synchronisierung übernimmt ein in der Quelle neueres Element nur dann ungefragt, wenn die Historien zeigen, dass der Stand der
Quelle aus dem des Projekts entstanden ist. Kehrte das Projekt von einem Stand, von dem die Quelle weiterging, zu seinem zurück (eine
rückgängig gemachte Synchronisierung, eine Änderung zurück), ist das Element `both_changed`, und das Projekt wird vorgeschlagen, auch mit
älterem Datum. Ist der Stand des Projekts nicht der seiner letzten Revision oder ging die Quelle über ihn hinaus und zurück, bleibt es
`source_newer`, wird aber nicht übernommen. Beide Zeilen haben `uncertain` (Datum und Autor des Stands im Projekt), ein Hinweis
sagt es, und `take` mit dem Namen übernimmt das Element. Eine eigene Änderung, die das Projekt zurücknahm, zählt nicht, ebenso wenig ein
Element ohne Revisionen. Solange die Historie des Projekts nicht vollständig lesbar ist, wird jedes Element nur mit seinem Namen übernommen; die Hinweise sagen, was fehlt.
Beschädigte Zeilen repariert kein Befehl: Stellen Sie die Dateien in `history/` aus git oder einer Sicherung wieder her.

`publish_library` (Kommandozeile, MCP und der Assistent des Editors) sendet Elemente in die andere Richtung, an die
Stammbibliothek oder den Ordner `target`. Es listet auf, was gesendet würde, außer `dry_run` ist `false`, denn Rückgängig
reicht nicht bis in diesen Ordner. Gesendet werden die im Projekt neueren Elemente (`newer`); eines, das die Stammbibliothek nicht
hat (`new`), nur mit `items` (`<kind>:<key>`, durch Kommas getrennt: nur diese) oder `new`. Eines mit `uncertain` (Datum und Autor des Stands der
Stammbibliothek) geht nur, wenn es genannt ist: Die Historien zeigen nicht, dass der Stand des Projekts aus dem jetzigen der Stammbibliothek
entstanden ist, etwa nach einer rückgängig gemachten Synchronisierung, auch mit einer Änderung danach, oder wenn die Stammbibliothek
keine Historie des Elements hat. Das Senden überschreibt diesen Stand für alle, und die Antwort warnt davor. Die anderen werden mit ihrem
Fall aufgelistet und nie geschrieben, auch wenn sie genannt werden: `newer_in_master`, `both_changed`, `no_history`,
`removed_in_master` und `removed_in_project`. Um ein auf beiden Seiten geändertes Element zu senden, übernehmen Sie das der
Stammbibliothek mit `sync_library` und ändern das Element dann erneut, oder machen den Schritt rückgängig und nennen das Element: Das Element des Projekts folgt dann auf
das der Stammbibliothek. Die Revisionen kommen in `history/` der Stammbibliothek, mit einem Eintrag `publish_library` im
Namen des Absenders. Das Senden hält die Sperrdatei `journal/library.lock` im Ordner der Stammbibliothek und vergleicht unter ihr
noch einmal: Senden zwei zugleich, wird der zweite an dem gemessen, was der erste gesendet hat. Nichts wird gesendet, solange die Historie oder die Bibliothek nicht vollständig lesbar ist oder wenn die Stammbibliothek ein
Projekt eines anderen Dateiformats ist: Öffnen und speichern Sie sie zuerst mit dieser Version. Ein Element, das dort keinen Platz hat, wird mit dem Grund
aufgelistet und hält die anderen nicht auf. Ein gesperrter Ordner, einer, der
nicht geschrieben werden kann, und eine inzwischen geänderte Datei sind Fehler, und nichts wird geschrieben. Im Editor sendet ein
Agent nur an die Stammbibliothek, die das Projekt nennt.

Eine andere Norm als General hat eine eigene Stammbibliothek: `set_library_master`, `set_library_follow`,
`sync_library`, `publish_library` und `pin_library_revision` nehmen `standard` (eine Norm, die das Projekt nennt; General, wenn es
fehlt). Ein Abgleich gilt für eine Norm: Er liest die Dateien in `library/<Norm>/` ihrer Stammbibliothek, kennt
dieselben Fälle wie der von General und ändert weder die Liste noch die Anheftungen noch die Elemente einer
anderen Norm. Seine Zeilen tragen `standard` und heißen `<Norm>:<Art>:<Schlüssel>` (`acme:title_block:Client`),
auch in `take`; die Namen von General bleiben, wie sie sind. Ein neues oder umbenanntes Element, nach dem das
Projekt ein verwendetes Element in einer anderen Norm fände, wird nicht von selbst übernommen: Seine Zeile hat
`moves` (`from`, `to`: die Normen, null für ein eingebautes Element; `used_by`: die Seiten und Berichtsblöcke,
leer, wenn das Projekt als Ganzes es verwendet), und `take` mit seinem Namen übernimmt es. Die Antwort hat
`changed` wie die von `set_standards`, und eine Übernahme, nach der eine Seite ihr Element nicht mehr fände, wird
abgelehnt und nennt die Seiten.

Der Hash ist der BLAKE3-Hash, in 64 Hexadezimalziffern, des Inhalts des Elements in einer
Normalform: das `item` seiner Datei als JSON ohne Leerraum, die Schlüssel jedes Objekts nach
ihren UTF-8-Bytes sortiert. In Zeichenketten werden nur `"` und `\` maskiert (`\"`, `\\`)
und die Steuerzeichen U+0000 bis U+001F als `\b`, `\f`, `\n`, `\r`, `\t` oder sonst
`\u00xx` mit kleinen Hexadezimalziffern; jedes andere Zeichen bleibt UTF-8. Eine ganze Zahl
von 64 Bit (eine Zahl ohne `.` und Exponent, von -2^63 bis 2^64-1) wird genau mit ihren
Ziffern geschrieben, auch über 2^53. Eine ganze Gleitkommazahl innerhalb von 2^53 wird als
ganze Zahl geschrieben (`60.0` als `60`), außer -0.0, die ihr Vorzeichen behält und als
`-0.0` geschrieben wird. Jede andere Gleitkommazahl wird in der kürzesten Form geschrieben,
die als derselbe Wert zurückgelesen wird, wie serde_json 1.0.154 sie schreibt (mit zmij):
mit Dezimalpunkt, wenn ihre erste Ziffer zwischen 10^-5 und 10^15 liegt (`0.00001`,
`123.456`), sonst mit einem Exponenten mit Vorzeichen und ohne führende Nullen (`1e-7`,
`1e+21`, `1.5e+300`).

ID, Schlüssel und Name der Hülle werden nicht gehasht. Wo das Element seinen Namen enthält
(`key` eines Symbols, `number` eines Artikels, `name` eines Schriftfelds), ändert ein
Umbenennen dieses Feld und damit den Hash; das Formular einer Auswertungsart (`report_form`)
enthält die Auswertung nicht, für die es gilt, daher behält es beim Umbenennen seinen Hash.
Die ID sagt, dass zwei Elemente dasselbe sind. Der Hash ist der des Elements in seiner Datei,
und ein Speichern, das nichts ändert, behält ihn.

Ein Eintrag wird nicht gelistet, wenn sein Schlüssel leer ist, wenn ein anderer Eintrag seiner
Art denselben Schlüssel hat oder wenn sein Schlüssel den Dateinamen eines anderen Eintrags
ergibt; jeder solche Eintrag steht unter `skipped` mit `kind`, `key` und `reason`
(`empty_key`, `repeated_key`, `same_file`), ein wiederholter Schlüssel also einmal für jeden
Eintrag, der ihn teilt. Ein wiederholter Schlüssel oder ein geteilter Dateiname behält die
ganze Art in ihrer Datendatei statt einer Datei je Element, ebenso ein leerer Schlüssel bei
den Arten, die in einer Datendatei stehen; Artikel und Symbole schreiben einen Eintrag mit
leerem Schlüssel in eine eigene Datei. Die übrigen Einträge einer Art in ihrer Datendatei
werden trotzdem gelistet, mit dem Hash, den ihre eigene Datei hätte. Die Erweiterung ist
abwärtskompatibel; `API_VERSION` bleibt unverändert.

```json
{"items": [{"standard": "general", "kind": "symbol", "key": "user:x", "id": "0193a4c2-…", "hash": "9f2c…"}], "skipped": [{"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}, {"standard": "general", "kind": "title_block", "key": "A3", "reason": "repeated_key"}]}
```

### Gespeicherte Skripte

Ein Projekt speichert Skripte: Folgen von Befehlen, die als eine Änderung mit einem Rückgängig-Schritt laufen. `define_script` (`definition`) speichert eines, nachdem es geprüft wurde, `list_scripts` listet sie auf und `delete_script` (`name`) entfernt eines. Jedes Skript ist ein eigener Befehl, `script_<name>`, mit den Parametern, die es angibt: Die Kommandozeile, der MCP-Server und `batch` bieten es wie jeden anderen Befehl an, und `batch` mit `dry_run` zeigt, was es ändern würde. Der Editor führt sie bei den Befehlen der Plugins auf (Register Plugins, Befehlssuche), unter Gespeicherte Skripte; sein Assistent und KI-Agenten rufen sie als Werkzeuge auf, und wer ein Skript erlaubt, erlaubt die Befehle, die es aufruft, nicht seinen Namen. Ein Skript, das sich seit der Auswahl geändert hat, läuft nicht: Ein `batch` kann ein Skript nicht neu definieren und aufrufen.

```json
{
  "name": "describe_pages",
  "help": "Describes the pages of a list",
  "params": [{ "name": "prefix", "kind": "str", "help": "Text before the page name" }],
  "steps": [
    { "command": "list_pages", "result": "pages" },
    {
      "command": "set_page",
      "for_each": "pages",
      "as": "page",
      "if": "page.symbols > 0",
      "args": { "page": { "=": "page.name" }, "description": { "=": "prefix & \" \" & page.name" } }
    }
  ]
}
```

- Ein Argument ist ein fester Wert oder ein Ausdruck der Formatsprache, geschrieben als `{"=": "…"}`. Ausdrücke lesen die Parameter, das Element eines `for_each` (`item` oder den Namen in `as`) und die mit `result` behaltenen Antworten; Listen zählen ab 1, und ein Objekt einer Liste wird mit seiner Position genannt (`pages[1].name`), nicht mit einem Filter. Ein Feld, das eine Antwort nicht hat, ist leer.
- Ein Parameter mit einem `default` kann beim Aufruf wegfallen.
- `for_each` nennt eine Liste eines Parameters oder einer früheren Antwort, `if` lässt einen Lauf aus, dessen Ausdruck nicht wahr ist. Ein Lauf eines Skripts ruft höchstens 10.000 Befehle auf, geht höchstens 100.000 Elemente seiner Listen durch und behält höchstens 32 MB an Antworten.
- Ein Schritt, der fehlschlägt, nimmt das ganze Skript zurück. Jeder Befehl wird geprüft, als würde er allein aufgerufen: die Rechte des Benutzers sowie der Ordner und die Werkzeuge, auf die ein MCP-Server beschränkt ist.
- Ein Skript ruft nur Befehle von Plugins auf: kein anderes Skript, kein Werkzeug der Sitzung wie `save_project`, nicht `machine_translate` und kein `simulate` mit einer SPS außerhalb der Simulation.
- Mit `on` läuft ein Skript nach einer Änderung des Projekts von selbst: `"on": {"kinds": ["created"], "objects": ["symbol"]}`, die `areas`, `kinds` und `objects` eines Eintrags von `events`, `{}` für jede Änderung. Seine Parameter erhalten nach ihrem Namen, was sich geändert hat: `created`, `changed`, `moved`, `deleted`, `objects` (alle vier), `pages` und `enclosures` die Ids, `areas` die Namen, `everything`, ob sich alles geändert haben kann; jeder andere braucht einen Standardwert. Bei einem nicht leeren `on` enthalten `pages`, `enclosures` und `areas` nur, was dessen `areas` nennen (`pages`, `layout`, …). Es läuft wie die Änderung eines Ereignis-Handlers: als eigener Rückgängig-Schritt, nicht nach dem Rückgängigmachen oder der Änderung eines anderen Benutzers, nicht nach seiner eigenen Änderung, und höchstens acht Skripte und Plugins nacheinander.
- Ein Skript kommt mit dem Projekt, vielleicht von jemand anderem. Von selbst läuft es nur, wo der Benutzer es erlaubt: Befehlszeile und MCP-Server nehmen die Namen aus der Umgebungsvariablen `OPENECRAFT_SCRIPT_TRIGGERS` (durch Kommas getrennt, `*` für alle). Der Editor fragt, wenn ein Skript zum ersten Mal laufen soll, und merkt sich auf diesem Computer das Skript, wie es ist: Nach einem geänderten fragt er wieder. Wo es nicht erlaubt ist, sagt eine Meldung auf der Befehlszeile einmal, dass es nicht lief. Mit seinem Namen aufgerufen läuft es wie bisher.

### Datensätze von Plugins

Ein Plugin kann eigene Daten im Projekt halten: Datensätze einer Art, die es festlegt, in Rust mit `reg.record_kind(name, kind)`, als externes Plugin unter `record_kinds` von `describe` (nur Daten, es folgt keine Anfrage). Der Schlüssel einer Art im Projekt ist `<plugin>.<name>`.

```json
{"record_kinds": [{"name": "point", "title": "Measuring point", "version": 1, "fields": {
  "name": {"title": "Name"},
  "limit": {"title": "Limit", "type": "number", "merge": "max"},
  "tags": {"title": "Tags", "type": "list", "merge": "union"},
  "device": {"title": "Device", "type": "object"}}}]}
```

Der `type` eines Feldes ist `text` (Vorgabe), `number`, `flag`, `list` (von Texten) oder `object` (die ID eines Objekts des Projekts). `merge` sagt, was beim Zusammenführen zweier Zweige oder beim Nachspielen von Änderungen gilt, wenn beide Seiten das Feld verschieden geändert haben: `conflict` (Vorgabe: es wird gemeldet), `ours`, `max`, `min` oder `union` (eine Liste mit dem, was jede Seite hinzugefügt hat). Erhöhen Sie `version` mit jeder Änderung der Felder: Ein Projekt behält die Festlegung der höchsten Version, die es gesehen hat.

`list_record_kinds` listet die Arten, `list_records` (`kind`) die Datensätze, `set_record` (`id` oder `kind`, `fields`) legt einen an oder ändert die angegebenen Felder, und `delete_record` (`id`) löscht einen. Ein Befehl des Plugins darf auch `records` des Projekts ändern, das er zurückgibt. Jede Änderung ist ein Rückgängig-Schritt, und Rückgängig nimmt nur die Felder zurück, die er gesetzt hat. Die Festlegung wird mit dem ersten Datensatz im Projekt gespeichert, daher funktionieren Rückgängig, Vergleich und Zusammenführen ohne das Plugin; nur das Bearbeiten braucht es. Die Ergänzung ist abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Operationen von Plugins

Ein Plugin kann benennen, was es mit dem Projekt tut: Eine Operation einer Art, die es festlegt, ist ein Befehl, dessen Schritte die Art (`<plugin>.<name>`) und die Parameter tragen, im Protokoll, in den Zeilen des Journals und der Historie (`operation`) und in den `steps` eines Ereignisses. In Rust ist das `reg.operation_kind(name, (title, help), params, changes, run)`, als externes Plugin ein Eintrag unter `operations` in `describe`, beantwortet mit der Anfrage `apply`. Die Oberflächen bieten sie wie jeden Befehl des Plugins an.

`changes` nennt, was die Operation ändern darf: Datensatzarten des Plugins mit ihrem Namen und Teile des Projekts mit dem Namen ihres Felds (`pages`, `layout`, `devices`, …). Eine Operation, die etwas anderes ändert, schlägt fehl und ändert nichts. Die Schritte enthalten, was geändert wurde; Rückgängig, Wiederholen, ein Merge und das erneute Abspielen eines Journals fragen das Plugin daher nicht noch einmal und gelingen auch ohne es.

In der Antwort legt `records` Datensätze an (`kind`, `fields`) oder ändert sie (`id`, `fields`), wie `set_record`, und `deleted_records` löscht sie über ihre IDs. Ein `kind` ohne Punkt ist eine Art des Plugins selbst. Ein geändertes `project` wird zuerst übernommen. Die Ergänzung ist abwärtskompatibel; `API_VERSION` bleibt gleich.

### Vor einer Löschung

Ein Plugin kann eine Löschung ansehen, bevor sie erfolgt, und sie ablehnen: in Rust mit `reg.before_removal(name, title, kinds, |prj, removed| …)`, als externes Plugin unter `before_removal` von `describe`, beantwortet mit der Anfrage `before_removal`. `kinds` nennt die Objektarten, zu denen es gefragt wird (wie in `objects` eines Ereignisses, leer: alle).

Die Prüfung wird einmal je Schritt gefragt, mit den IDs von allem, was der Schritt löscht, nach Art und dem Projekt davor. Ein Befehl, der Editor und die Werkzeuge der Kommandozeile nehmen einen abgelehnten Schritt zurück und zeigen die Meldung. Ein externes Programm hat 2 Sekunden, weil der Benutzer wartet; eines, das fehlschlägt oder länger braucht, lehnt nichts ab, und sein Fehler wird gezeigt (`removal_checks_failed` in der Antwort eines Befehls). Rückgängig, Wiederherstellen und Zusammenführen fragen nicht. Die Ergänzung ist abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Eigenschaftseditoren

Ein Plugin kann beim Ausfüllen einer Eigenschaft helfen: mit einer Liste von Werten zur Auswahl oder mit einem eigenen Dialog. In Rust: `reg.property_choices(name, title, &["device.mounting_site"], |ask| …)` antwortet mit einer Liste von `PropertyChoice` (`value`, `title`), und `reg.property_dialog(name, title, keys, form, value)` antwortet mit einem `PropertyForm` (`title` und `fields`, wie die Parameter eines Befehls) und macht danach aus den ausgefüllten Feldern den Wert. `ask` enthält das Projekt, die `objects`, den `key` und den `value`, den sie haben. Ein externes Plugin listet seine Editoren unter `property_editors` von `describe` und beantwortet `property_choices` oder mit `"dialog": true` die Anfragen `property_form` und `property_value`. `objects` nennt sie wie `set_properties` (`device:-K1`).

Das Fenster Eigenschaften, die Werte in der Eigenschaftsdatenbank und die gemeinsamen Eigenschaften mehrerer Symbole zeigen neben dem Feld eine Schaltfläche: einen Pfeil für eine Liste, drei Punkte für einen Dialog. Ebenso die Zellen von *In Tabelle bearbeiten*, deren Spalte die Eigenschaft zeigt, außer auf einer freigegebenen Seite oder wo ein Arbeitsabschnitt sie sperrt. Freie Eingabe bleibt möglich wie bisher. Der Editor wird einmal gefragt, wenn der Benutzer ihn öffnet, neben dem Fenster; ein externes Programm hat 30 Sekunden, und sein Fehler steht in der Liste oder im Dialog. Ein Editor schreibt nie: Der Wert geht den Weg eines eingetippten, als ein Rückgängig-Schritt, und wird wie ein solcher abgelehnt.

`list_property_editors` (optional `key`) listet die Editoren: `name`, `title`, `keys` und `dialog`. `get_property_editor` (`editor`, `object`, `key`, optional `fields`) fragt einen und antwortet mit `choices`, oder mit `title` und `fields` seines Dialogs, oder mit `fields` mit dem `value`; `set_properties` schreibt ihn. Der eingebaute Editor `used_mounting_sites` bietet die Montageorte an, die das Projekt schon verwendet. Die Ergänzungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Seitentypen

Jede Seite hat einen Seitentyp, ein Bibliothekselement (Art `page_type`), das bestimmt, wie sich die Seite verhält: `list_page_types` listet die eingebauten Typen (einer je Seitenart: `schematic`, `cover`, `report`, `mounting`, `drilling`, `overview`, `graphic`, `document`, `installation_plan`, `model_view`) und die des Projekts mit `key`, `name`, `base`, `flags` (`analysed`, `autoconnect`, `report`, `graphic`, `planning`, `topology`), `origin` und `document_kind`. `define_page_type` (`key`, `name`, `base`, `flags`, `remove`) fügt einen Typ des Projekts auf Basis eines eingebauten hinzu oder ändert ihn (ein neuer Typ beginnt mit den Merkmalen seiner Basis; ein Typ mit dem Schlüssel eines eingebauten tritt an dessen Stelle; eine Änderung, mit der die Seiten des Typs ihn nicht annehmen könnten, wird abgelehnt); `set_page_type` (`page`, `type`) gibt einer Seite einen Typ auf Basis des eingebauten Typs ihrer Art und lehnt einen Grafiktyp für eine Seite mit Funktionen ab. `set_page_template_type` (`name`, `type`) tut dasselbe für eine Seitenvorlage des Projekts, deren Seiten dann den Typ erhalten; `list_page_templates` und `list_pages` geben den `type` an, `list_pages` auch `analysed` (ob die Seite ausgewertet wird). `set_page_tree` nimmt `page_type` als Ebene. Die Netzliste, der Geräteindex, die Querverweise und die Nummerierung nehmen nur die Seiten eines Typs mit `analysed`; auf anderen Schaltplan- und Übersichtsseiten gehören nur die einpoligen Symbole und die Übersichtssymbole zu ihren Geräten. Die Erweiterungen sind abwärtskompatibel; `API_VERSION` bleibt unverändert.

### Verbindungen und Netze in Anfragen

Hosts, die `analysis_reads` bekannt geben, kennen in `reads` zwei weitere Namen: `connections` und `nets`. Die Anfragen
`check`, `report` und `report_step` eines solchen Eintrags enthalten in `analysis` die Ergebnisse der Analyse, damit ein
Plugin sie nicht aus den Seiten ableiten muss:

```json
{ "method": "check", "name": "loose_ends", "project": { },
  "analysis": {
    "connections": [{
      "key": "12:0-34:1",
      "from": { "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" },
      "to": { "page": 0, "symbol": 34, "pin": 1, "device": "-X1", "designation": "-X1:3" },
      "net": "L1", "potential": "L1", "number": "17", "color": "BK", "cross_section": "1.5", "wire_type": "", "part": "", "length": 0.0, "description": "",
      "cable": "", "core": "", "harness": "", "joint": "", "route_traced": true,
      "wires": [{ "page": 0, "id": 56 }] }],
    "nets": [{
      "name": "L1", "named": true, "fluid": false, "mixed": false,
      "points": [{ "page": 0, "symbol": 12, "pin": 0, "device": "-K1", "designation": "-K1:A1" }],
      "wires": [{ "page": 0, "id": 56 }] }] } }
```

`connections` sind die Punkt-zu-Punkt-Verbindungen, `nets` die Netze mit gebrückten Klemmen. Eine `page` ist der Index der
Seite wie in den Antworten eines Plugins (`list_connections` gibt stattdessen die ID), und `symbol` dient als deren `item`:
Auch ein Eintrag, der keine Seiten liest, kann dorthin zeigen. `joint` ist der Code der Brücke, die die Enden verbindet,
leer bei einem Draht. Ein Netz, das nicht `named` ist, hat einen erzeugten Namen (`N14`), der sich mit den Netzen davor
ändert. Schläuche und Rohre stehen nicht in `connections`; `nets` enthält sie mit `fluid`.

Das Ergebnis bleibt erhalten, bis sich eine der gesendeten Zeilen ändert: Ein umbenanntes Betriebsmittel oder ein
gelöschter Draht fragt das Plugin erneut, ein verschobenes Symbol ohne Änderung der Verdrahtung nicht. Eine vor anderen
eingefügte Seite ändert die Indizes und fragt erneut. `analysis` enthält nur, was der Eintrag nennt, und fehlt sonst. Es
fehlt auch, wenn `reads` einen weiteren Namen enthält, den der Host nicht kennt: Der Eintrag bekommt dann das ganze
Projekt, ein fehlendes `analysis` heißt also nicht, dass es keine Verbindungen gibt. Ein
Host ohne `analysis_reads` sendet einem solchen Plugin das ganze Projekt und kein `analysis` und lehnt ein WASM-Plugin mit
diesen Namen ab.

### Quelle und Ziel von Verbindungen

Hosts, die `connection_source_target` bekannt geben, geben jeder Verbindung von
`list_connections` ihre Quelle als `from` und ihr Ziel als `to`. Die erste Regel, die
entscheidet, gewinnt: ein Vertauschen der Enden (`layout.connection_sources`, Paare aus
`source` und `target` als Anschlüsse wie `-K1:13`), eine Vorgabe an einem Anschluss einer
platzierten Funktion (`pin_ends` des Symbols, Anschlussindex auf `Source` oder `Target`; zwei
Enden mit derselben Vorgabe entscheiden nichts), die Quelle, die eine Zeichnung angibt
(gerichtete T-Verbindungen, gezeichnete Leitungsziele, die Kabel einer Seite mit einem Kabel
je Verbindung), danach die Projekteinstellung `wire_settings.source_by`: `Placement`
(Standard, das zuerst platzierte Ende: Seite, dann von links nach rechts, von oben nach
unten) oder `TagOrder` (das Ende, dessen BMK mit seinen Strukturkennzeichen zuerst kommt,
danach der Anschluss; Enden ohne BMK behalten die Platzierung). `wire_settings` nimmt
`source_by` (`placement` oder `tag_order`). `exchange_connection_ends` (Plugin `wiring`,
`from`, `to`) vertauscht die Enden einer Verbindung als ein Schritt; Abschlüsse und die
übrigen Daten jedes Endes werden je Anschluss gespeichert und wechseln so mit ihm die Rolle.
`set_connection_point_end` (`id`, `pin`, `end`: `source`, `target` oder `none`) setzt die
Vorgabe. Alte Dateien laden unverändert; die Erweiterungen sind abwärtskompatibel und
`API_VERSION` bleibt unverändert.

```json
{"source": "-K2:A1", "target": "-K1:A1"}
```

### SPS-Gateways

Ein Plugin kann die Simulation mit einer SPS außerhalb von ihr verbinden: TwinCAT, PLCSIM Advanced, eine Soft-SPS auf
einem anderen Rechner. Es führt **SPS-Gateways** unter `plc_gateways` von `describe` auf: `name`, `title`, `run` (das
Programm, gestartet im Ordner des Plugins wie dessen `run`) und `params` (seine Einstellungen, etwa eine AMS Net ID).
Der Host macht aus jedem ein SPS-Backend neben dem eingebauten Programm (`list_plc_backends`; ein Rust-Plugin fügt eines
mit `reg.plc_backend(PlcBackend { … })` und `PlcKind::Link` hinzu) und startet sein Programm einmal je Simulationslauf,
mit der Umgebungsvariablen `OPENECRAFT_PLC_GATEWAY` auf dem Namen des Gateways. Programm und Host tauschen dann ein
JSON-Objekt je Zeile über seine Standardeingabe und -ausgabe aus; Zeilen der Ausgabe, die kein JSON-Objekt sind,
werden übergangen, und das Ende dessen, was es auf stderr schreibt, steht beim Fehler, der den Lauf anhält.

```jsonc
// host -> gateway, once
{"hello": {"api": 1, "cycle": 0.01, "mode": "lockstep", "args": {"ams_net_id": "5.1.2.3.1.1"},
           "points": [{"name": "Start", "address": "%I0.0", "type": "BOOL", "input": true},
                      {"name": "Valve", "address": "%Q0.0", "type": "BOOL", "input": false}],
           "program": "Valve := Start;"}}
// gateway -> host, within 10 s
{"ready": {"modes": ["lockstep", "free"], "missing": []}}
// each cycle of the PLC, answered within 2 s
{"scan": {"time": 1.23, "inputs": {"Start": true}}}
{"outputs": {"Valve": true}}
// at the end; a program still running shortly after is stopped
{"stop": {}}
// instead of an answer: stops the run with the message
{"error": "ADS error 1861"}
```

- Werte: `BOOL` als `true` / `false`, `INT` als Rohwert (analog 0 bis 27648), `REAL` als Zahl (Volt). Die Namen sind
  die der Punkte; das Gateway qualifiziert sie, wie seine SPS es braucht (`GVL_IO.Start`, wie der Export
  `plc_twincat`). Ein Ausgang, den die Antwort auslässt, behält seinen Wert.
- `program` ist das SPS-Programm des Projekts in Strukturiertem Text, für ein Gateway, das es ausführt (eine Soft-SPS);
  eines, das eine SPS mit eigenem Programm anbindet, lässt es beiseite.
- `mode`: `lockstep` (die Vorgabe) ist ein Zyklus der SPS je `scan`: das Gateway schreibt die Eingänge, lässt die SPS
  einen Zyklus laufen und liest die Ausgänge (TwinCAT mit TC1701 External Control, PLCSIM Advanced). `free`: die SPS
  läuft mit ihrer eigenen Uhr, das Gateway schreibt die Eingänge und liest die Ausgänge, und die Simulation folgt der
  Uhr des Computers mit Geschwindigkeit 1. `ready.modes` sagt, was das Gateway kann; der Host lehnt einen Lauf in
  einer Betriebsart ab, die es nicht aufführt.
- `ready.missing`: Namen, die die SPS nicht kennt; der Lauf startet ohne sie und führt sie auf.
- Der Editor spricht auf einem Thread neben seinem Fenster mit dem Gateway, sodass eine SPS, die langsam oder gar nicht
  antwortet, ihn nie aufhält; die Kommandozeile wartet auf sie. `simulate` nimmt `plc`, `plc_args`, `plc_mode` und
  `all_scenarios`; der MCP-Server startet ein Gateway nur, wenn er mit `--allow-plc <names>` gestartet wurde. Die
  Projektprüfung spielt die Szenarien mit dem eingebauten Programm. Gateways gibt es im Browser nicht. Die Ergänzung
  ist abwärtskompatibel; `API_VERSION` bleibt unverändert.
