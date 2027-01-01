# Alle oder ausgewählte Dateien entpacken

[English](../../user-guide/extract.md) | [简体中文](../../zh-CN/user-guide/extract.md) | [繁體中文](../../zh-TW/user-guide/extract.md) | [日本語](../../ja-JP/user-guide/extract.md) | [한국어](../../ko-KR/user-guide/extract.md) | [Français](../../fr-FR/user-guide/extract.md) | Deutsch | [Español](../../es-ES/user-guide/extract.md) | [Português (Brasil)](../../pt-BR/user-guide/extract.md) | [Русский](../../ru-RU/user-guide/extract.md)

<a name="xdzip-from-the-archive-window"></a>

## Aus dem Archivfenster

1. Öffnen Sie das Archiv. Die Hauptschaltfläche in der Symbolleiste entpackt die aktuelle Auswahl. Ohne Auswahl entpackt sie das ganze Archiv. Über den Pfeil neben der Schaltfläche können Sie ausdrücklich **Alles entpacken** oder **Auswahl entpacken** wählen.
2. Prüfen Sie den Umfang und wählen Sie einen Zielordner mit Schreibzugriff. Falls verfügbar, können Sie einen Ordner mit dem Namen des Archivs anlegen lassen.
3. Entscheiden Sie, wie Namenskonflikte verarbeitet werden. **Nachfragen** wartet auf Ihre Entscheidung. **Vorhandene Dateien überspringen** behält die vorhandene Datei. **Umbenennen und beide Versionen behalten** speichert die neue Datei separat. **Vorhandene Dateien überschreiben** ersetzt nach der Prüfung eine Datei, sofern dies möglich ist.
4. Starten Sie den Vorgang und prüfen Sie das Ergebnis. Bei Fehlern oder einem Abbruch können bereits entpackte Dateien erhalten bleiben. Lesen Sie vor einem erneuten Versuch in den Ergebnisdetails nach, was noch aussteht. [Prüfungen, Aufgaben und Ergebnisse](checks-and-tasks.md)

Unter Verwalten im Entpackfenster können Sie bis zu 24 Vorgaben speichern, aktualisieren oder löschen. Schließen Sie Endungen ein oder aus und prüfen Sie die Vorschau erneut. Pfade, Kennwörter und Größenfreigaben werden nicht gespeichert. Ordner öffnen, Datei anzeigen, Ton abspielen und den unveränderten Quelltab schließen setzt eine erfolgreiche Ausgabe ohne übersprungene Dateien voraus. Pro Stapel werden die Aktionen einmal ausgeführt.

Ohne Auswahl gilt die Vorschau für das ganze Archiv. Sie können auch Dateien und implizite Ordner auswählen. Nach dem Erweitern gilt eine Grenze von 100.000 Einträgen. Wählen Sie Ziel und Regeln. **Vorschau** zeigt geplante Pfade, Konflikte sowie übersprungene oder blockierte Einträge. Sie erstellt weder Dateien noch Ordner.

Schließen Sie Endungen aus, ersetzen Sie nur vorhandene Dateien oder fügen Sie nur neue hinzu. Entfernen Sie erste Ordnerebenen oder verwenden Sie einen einzigen Ordner. Leere Pfade werden übersprungen. Im Einzelordner entfallen leere Ordner. Die Schätzung umfasst vollständige Ersatzdateien ohne Dateisystemaufwand. Nicht verfügbare Werte erscheinen als unbekannt. Beim Entpacken werden Quelle, Ziel und Konflikte erneut geprüft. Änderungen und Entscheidungen können die Pfade beeinflussen. Eigene Regeln stellen keine Links wieder her. [Vorprüfung und Grenzen beim Entpacken](../engineering/extraction-preflight.md)

Aus großen ZIP-Archiven mit Index auf der Festplatte lassen sich innerhalb der Aufgabengrenzen ausgewählte reguläre Dateien entpacken. Überschreitet das gesamte Archiv das Limit, wählen Sie eine kleinere Gruppe. Wurde die Quelle geändert oder ersetzt, öffnen Sie sie erneut und treffen Sie eine neue Auswahl. [Grenzen für große Archive](../engineering/large-index.md)

<a name="xdzip-from-the-file-manager"></a>

Im Entpackdialog der Desktop-App die **Vorschau** wählen oder das Entpacken starten. Bei ZIP und ZIP64 ohne ausgewählte Verknüpfungen ist über 8 GiB pro Datei oder 20 GiB insgesamt eine Bestätigung erforderlich. Größte Datei, Gesamtgröße und freien Platz prüfen. Auch potenziell übersprungene Dateien einrechnen. Bei zu wenig oder unbekanntem Speicherplatz ein anderes Ziel wählen. Zurück bricht ab.

Die Bestätigung gilt einmal für bis zu 32 GiB pro Datei und 64 GiB pro Auftrag. Für einen neuen Versuch den Dialog erneut öffnen. Andere Formate, Schnellentpacken, CLI, temporäres Öffnen, Integritätsprüfung und Konvertierung behalten die üblichen Grenzen.
Wählen Sie einen häufigen oder zuletzt verwendeten Ordner. Gewählte Einträge können Sie aus dem Verlauf entfernen. Der private Modus liest und speichert keine letzten Ziele. Filtern Sie die Vorschau nach Ergebnis, schließen Sie einzelne Dateien aus oder nehmen Sie diese wieder auf und ändern Sie die Schreib- und Konfliktregeln. Die Stapelvorschau zeigt nur Summen. In den Details können Sie nach Ursache und Pfad suchen, gespeicherte Dateien anzeigen oder Fehler kopieren. Der Wiederholungsumfang bleibt gleich.

## Aus dem Dateimanager

Unter Windows 11 öffnen Sie das klassische Menü mit **Weitere Optionen anzeigen**. Die Store-Version kann die Aktionen auch im modernen Menü anzeigen. Ubuntu verwendet die Nautilus-Erweiterung. Unter macOS aktivieren Sie die Finder-Erweiterung in den Systemeinstellungen oder verwenden den registrierten Finder-Dienst. Ist das Menü nicht verfügbar, öffnen Sie das Archiv in xdzip und entpacken Sie es dort.

Über das Menü des Dateimanagers können Sie jedes Archiv im bisherigen Verzeichnis entpacken, einen eigenen Ordner pro Archiv anlegen, den Zielordner automatisch bestimmen lassen oder selbst einen Ordner wählen. Die Automatik verzichtet nur dann auf einen zusätzlichen Ordner, wenn das geprüfte Ergebnis bereits genau einen Ordner auf der obersten Ebene enthält. Bei einer Stapelverarbeitung erscheint ein Ergebnis pro Archiv. Nach einem einzelnen Fehler wird die Verarbeitung fortgesetzt. Ein Abbruch verhindert weitere Vorgänge und fordert an, den laufenden Vorgang zu stoppen. [Aktionen und Einstellungen des Dateimanagers](../engineering/shell-actions.md)
