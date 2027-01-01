<a name="xdzip-extraction-preflight-metadata-phase"></a>

# Entpackvorschau

[English](../../engineering/extraction-preflight.md) | [简体中文](../../zh-CN/engineering/extraction-preflight.md) | [繁體中文](../../zh-TW/engineering/extraction-preflight.md) | [日本語](../../ja-JP/engineering/extraction-preflight.md) | [한국어](../../ko-KR/engineering/extraction-preflight.md) | [Français](../../fr-FR/engineering/extraction-preflight.md) | Deutsch | [Español](../../es-ES/engineering/extraction-preflight.md) | [Português (Brasil)](../../pt-BR/engineering/extraction-preflight.md) | [Русский](../../ru-RU/engineering/extraction-preflight.md)

Schließen Sie Endungen aus, ersetzen Sie nur vorhandene Dateien oder fügen Sie nur neue hinzu. Entfernen Sie erste Ordnerebenen oder verwenden Sie einen einzigen Ordner. Leere Pfade werden übersprungen. Im Einzelordner entfallen leere Ordner.

<a name="xdzip-implementation-and-boundaries"></a>

## Implementierung und Grenzen

Vorschau und Entpacken verwenden dieselben Endungsregeln. Die Auswahl erfordert mindestens eine gültige Endung und lässt andere Dateien sowie leere Ordner aus. Beim Vorgabenwechsel verfällt die Freigabe für hohe Kompressionsraten. Das Ziel wird beim Start erneut geprüft. Intelligente Ordner unterstützen keine eigenen Regeln.

`xdzip-extract-plan` hängt nur von Domänen- und Metadatenschnittstellen ab, ohne Qt, Formatparser oder zusätzliche Drittanbieterabhängigkeiten. Eingabe sind ein Session-Snapshot, eine Menge physischer EntryIds und Abbruch; Ausgabe ist nur ein begrenzter Bericht, keine zum Schreiben nutzbaren Pfade oder ein Sicherheitsfreigabe-Flag. `xdzip-runtime` hält den Snapshot; Qt ruft es über die Worker-Thread-Brücke auf.

Ohne Auswahl gilt die Vorschau für das ganze Archiv. Sie können auch Dateien und implizite Ordner auswählen. Nach dem Erweitern gilt eine Grenze von 100.000 Einträgen.

Die Vorprüfung läuft über den Befehls- und Ereignisdienst mit begrenzter Zulassung und unabhängigem Abbruch. Die Laufzeit prüft die Identität der geöffneten Quelle vor und nach der Untersuchung. Bei plattenindiziertem ZIP lädt sie gewählte physische Datensätze und benötigte Nachfahren aus dem Index. Änderungen von Auswahl, Abfrage oder Session löschen den Bericht. Ergebnisse sind Schätzungen aus erfassten Metadaten. Die Vorprüfung dekodiert niemals Mitgliedsinhalte, reserviert keine Zielpfade und autorisiert keine Schreibvorgänge.

<a name="xdzip-rules-performed"></a>

Bei großen ZIP-Aufträgen wird die Größe nach den Ausgaberegeln ermittelt. Vor der Ausgabe werden Zielidentität und freier Platz erneut geprüft. Dekodieraufwand und Ausgabe sind jeweils auf 64 GiB begrenzt, einzelne Dateien auf 32 GiB. Alle Versuche teilen sich 65 GiB ZIP-Lesevolumen. Falsche Passwörter setzen es nicht zurück. Prüfungen für Pfade, Kompressionsrate, Metadaten, Speicher, Abbruch und Integrität bleiben aktiv.
Einzelausschlüsse verwenden physische Eintrags-IDs der Sitzung und gelten wie eigene Konfliktregeln nur für diese Aufgabe. Bestätigen Sie nach der Aktualisierung erneut. Ordner lassen sich zusammenführen oder umbenennen, geschützte Elemente überspringen oder umbenennen. Der Inhaltsvergleich prüft verifizierte temporäre Daten blockweise, überspringt gleiche Dateien und ersetzt abweichende sicher. Der Datumsvergleich ersetzt nur, wenn die Quelle auch nach Abzug von 14 Stunden Zeitzonenreserve neuer ist. Unbekannte Daten werden übersprungen.

## Ausgeführte Regeln

- Namen müssen als UTF-8 auflösbar sein, höchstens 4 KiB, 64 Komponenten und 255 Bytes je Komponente; Originalnamen werden weder repariert noch umgeschrieben.
- Absolute Pfade, leere Komponenten, `.`, `..`, Backslashes, Doppelpunkte, Steuer- und bidirektionale Steuerzeichen sowie abschließende Leerzeichen oder Punkte in Komponenten ablehnen.
- Übliche Windows-Gerätenamen einschließlich Formen mit Erweiterung und hochgestellten COM/LPT-Ziffern ablehnen; dabei vorsichtig eine plattformübergreifende portable Namensmenge anwenden.
- Vorhandene Metadatenwarnungen melden und Nutzdaten- und Passwortfähigkeitsflags des Datensatzes verwenden. Ein verschlüsselter Datensatz kann einen unterstützten Passwortbedarf oder nicht unterstützte Verschlüsselung melden. Ein Datensatz mit bekannter Größe und nicht unterstützten Nutzdaten meldet zusätzlich einen Methodenbefund. Die Vorprüfung nutzt vom Leser projizierte Metadaten und Fähigkeiten; sie entschlüsselt, authentifiziert oder dekodiert keine Nutzdaten.
- Exakte Namensduplikate, Kollisionen durch Unicode-Kleinschreibvergleich, sich in Großschreibung unterscheidende Elternverzeichnis-Aliasse und Datei-/Verzeichniskonflikte in beiden Einfügereihenfolgen prüfen. Ein implizites Elternverzeichnis darf durch ein explizites gleichen Namens ergänzt werden; doppelte explizite Verzeichnisdatensätze bleiben Konflikte.
- Deklarierte Dateigrößen über 8 GiB, Gesamtsummen über 20 GiB und Ganzzahlüberlauf melden. Bei ZIP-Datensätzen fordert ein deklariertes Kompressionsverhältnis über 1000:1 eine Prüfung. Verzeichnisgrößen zählen nicht zu Ausgabebytes.

Unicode-Kleinschreibvergleich ist weder vollständiges Casefolding noch NFC/NFD-Dateisystemäquivalenz. Jede Nicht-ASCII-Komponente ergänzt einen Hinweis, dass Äquivalenz und Kollisionen auf dem Zieldateisystem noch zu prüfen sind. Auch ein Bericht ohne Befunde autorisiert keine Ausgabe.

<a name="xdzip-resources-and-failures"></a>

## Ressourcen und Fehler

Höchstens 100.000 Snapshot-Datensätze prüfen; ausgewählte oder erweiterte Namen umfassen zusammen höchstens 4 MiB. Im Kollisionsindex gespeicherte Vergleichsschlüssel und Originalschreibweisen umfassen höchstens 8 MiB, ohne Container-Overhead. Die Traversierungstiefe ist begrenzt, und bei jedem äußeren Datensatz wird Abbruch geprüft. Berichte zählen alle Befunde, aber höchstens 64 repräsentative Probleme passieren die Brücke; sie enthalten nur physische Datensatz-IDs und stabile Gründe, keinen beliebigen Archivfehlertext.

Veraltete Auswahlen, fremde IDs, Indexlimits oder Abbruch liefern Fehler statt teilweise erfolgreicher Berichte. Überlaufende Summen zeigen „Nicht verfügbar“ statt auf null abgeschnitten zu werden. Grundbefunde werden nur gemeldet; sie überschreiben, benennen, ignorieren oder überspringen nichts automatisch.

Unbekannte unkomprimierte Größen melden den stabilen Grund `unknown_size`. `declared_bytes=None` bedeutet unbekannte Gesamtsumme und unterscheidet sich von `Some(0)` für eine bekannte leere Datei. Unbekannte Werte erfinden weder Gesamtsummen- noch unbekannte Methodenbefunde; tatsächlicher Ganzzahlüberlauf erzeugt weiterhin einen Gesamtlimitbefund. Ausgabeaufgaben lehnen Datensätze mit unbekannter Größe separat vor Dekodierung, Staging oder Passwortinteraktion ab.

<a name="xdzip-desktop-entry-point"></a>

## Desktop-Einstieg

[Entpackvorschau](../user-guide/extract.md)  Wählen Sie Ziel und Regeln. **Vorschau** zeigt geplante Pfade, Konflikte sowie übersprungene oder blockierte Einträge. Sie erstellt weder Dateien noch Ordner.

<a name="xdzip-boundary-with-actual-extraction"></a>

## Grenze zur tatsächlichen Extraktion

Die Schätzung umfasst vollständige Ersatzdateien ohne Dateisystemaufwand. Nicht verfügbare Werte erscheinen als unbekannt. Beim Entpacken werden Quelle, Ziel und Konflikte erneut geprüft. Änderungen und Entscheidungen können die Pfade beeinflussen. Eigene Regeln stellen keine Links wieder her. [Tatsächliche sichere Extraktion](zip-safe-extraction.md)

<a name="xdzip-window-and-result-presentation"></a>

## Fenster und Ergebnisdarstellung

Die Vorprüfung verwendet ein gemeinsames Operationsfenster von 491 logischen Pixeln Breite mit inhaltsangepasstem Körper, maximaler Clientbereichshöhe 600, scrollbarer langer Problemliste und zugänglicher fester Fußleiste. Berechtigungsgrenzen der Daten- und Metadatenphase bleiben unverändert. Parameter und Designquelle stehen in den [Vorprüfungsparametern](../../../specs/visual/preflight-reference.json).

Die Platzierung der Vorprüfungserklärung wurde am 2026-10-15 geändert: „Dieser Bericht prüft nur Metadaten…“ steht am Ende des scrollbaren Körpers in 12-Punkt-Erklärungstext. Die Fußleiste enthält diese Erklärung nicht mehr; sie behält nur Zurück und entspricht bei gleicher Schriftgröße unabhängig von der Berichtslänge der Höhe einer gemeinsamen reinen Aktionsfußleiste.
