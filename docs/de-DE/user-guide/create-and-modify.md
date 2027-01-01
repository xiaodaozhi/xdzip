# Archive erstellen und ändern

[English](../../user-guide/create-and-modify.md) | [简体中文](../../zh-CN/user-guide/create-and-modify.md) | [繁體中文](../../zh-TW/user-guide/create-and-modify.md) | [日本語](../../ja-JP/user-guide/create-and-modify.md) | [한국어](../../ko-KR/user-guide/create-and-modify.md) | [Français](../../fr-FR/user-guide/create-and-modify.md) | Deutsch | [Español](../../es-ES/user-guide/create-and-modify.md) | [Português (Brasil)](../../pt-BR/user-guide/create-and-modify.md) | [Русский](../../ru-RU/user-guide/create-and-modify.md)

<a name="xdzip-create-an-archive"></a>

## Dateien und Ordner zwischen Archiven kopieren

Öffnen Sie beide Archive in derselben XDZip-Instanz. Kopieren Sie die Auswahl, wechseln Sie zum anderen Tab oder Fenster und fügen Sie sie im Zielordner ein. Ziehen Sie die Auswahl alternativ auf einen Tab oder in die Dateiliste, einen Ordner oder den Verzeichnisbaum eines anderen Fensters. Prüfen Sie Ziel und Namenskonflikte und klicken Sie auf **Kopieren**. Gleichnamige Ordner werden zusammengeführt. Für Dateien können Sie nachfragen, überspringen, umbenennen oder überschreiben lassen. Die Quelle bleibt erhalten. Geben Sie bei Bedarf das Passwort ein.

## Ein Archiv erstellen

1. Öffnen Sie das Erstellungsfenster auf der Startseite oder über **Neu**. Fügen Sie Dateien oder Ordner hinzu und prüfen Sie die Liste.
2. Legen Sie Name und Speicherort fest. Wählen Sie ein Format und eine verfügbare Kompressionseinstellung. ZIP ist für die Weitergabe weit verbreitet. Die [Formattabelle](../../../README.de-DE.md#xdzip-format-support) zeigt die Erstellungsoptionen. Ein Ein-Datei-Datenstrom wie GZIP nimmt eine reguläre Datei auf.
3. ZIP und 7z bieten je nach gewählten Optionen Verschlüsselung und mehrteilige Archive. Wählen Sie ISO für ein Datenabbild oder das SFX-Profil für Windows x64 für ein selbstentpackendes ZIP. Starten Sie den Vorgang und prüfen Sie im Ergebnis, welche Dateien tatsächlich gespeichert wurden. [Passwörter und mehrteilige Archive](passwords-and-volumes.md)
4. Prüfen Sie vor einem Abbruch oder erneuten Versuch zuerst das Ergebnis. Das Archiv wird vor der Freigabe des fertigen Ergebnisses in einer temporären Datei erstellt.

<a name="xdzip-add-replace-or-move-files"></a>

## Konvertieren oder Auswahl speichern

Wählen Sie im Menü **Mehr** die Option **Archiv konvertieren** oder konvertieren Sie die Archive im Fenster zusammen. Für einzelne Dateien oder Ordner wählen Sie im Kontextmenü **Auswahl als Archiv speichern**. Legen Sie Ziel, Format, Komprimierung, Passwort und Teilgröße neu fest. Originale und leere Ordner bleiben erhalten. Kommentare, Rechte und Zeitgenauigkeit können verloren gehen.

## Vorlagen und Ausschlüsse

Wählen Sie in den Komprimierungsoptionen **Verwalten**, vergeben Sie einen Namen und speichern Sie die Vorlage. Nach einem Neustart können Sie sie auswählen, unter demselben Namen ändern oder löschen. Gespeichert werden Format, Stufe, Teilgröße, Verschlüsselungsoptionen, solide Komprimierung, Benennung und Ausschlüsse. Geben Sie einen Namen ein oder verwenden Sie den ersten Eintrag mit oder ohne Datum. Geben Sie das Passwort jedes Mal ein. Passwörter, Quellpfade, Zielordner und tatsächliche Dateinamen werden nicht gespeichert.

Trennen Sie Regeln durch Semikolon, etwa `*.tmp; cache/; **/build/*.o`. Prüfen Sie den Inhalt im fertigen Archiv.

Die **Vorschau** zeigt enthaltene und ausgeschlossene Einträge, Regeln und möglicherweise vertrauliche Namen. Die Prüfung erfolgt lokal anhand der Namen. Nach einem Ausschluss wird neu geprüft. Einträge lassen sich aus der Ausschlussliste wiederherstellen. Prüfen Sie Änderungen erneut. Neben manuellen Regeln können Sie verschachtelte `.gitignore`-Dateien oder einen Regelnamen je Stammordner wählen.

Die Einzelkomprimierung erzeugt eine Datei pro Quelle. `{name}`, `{dir}`, `{date}`, `{time}` und `{n:03}` stehen für Quellname, übergeordneten Ordner, Datum, Zeit und dreistellige Nummer. Speichern Sie die Vorlage als Vorgabe und vermeiden Sie Duplikate durch Nummern. Bei Abbruch bleiben fertige Dateien erhalten und werden beim Wiederholen übersprungen. Bei ZIP und 7z basiert die Schätzung auf der Eingabegröße, beim erneuten Teilen auf dem vorhandenen Datenstrom.

Prüfen Sie Dateien, Ziel, Format und Stufe. Erweiterte Optionen enthalten Aufteilung, Benennung, Ausschlüsse und Verschlüsselung. Zum Umbenennen oder Kopieren wählen Sie eine Vorgabe und geben einen neuen Namen ein. Reihenfolge und Standard sind einstellbar. Nach Löschen des Standards gilt die integrierte Vorgabe.

Suchen Sie Pfade oder öffnen Sie einen Ordner in der Vorschau. Markierte Einträge lassen sich gemeinsam ausschließen und unter „Manuell ausgeschlossen“ wiederherstellen. Bei Regeln ändern Sie die passende Regel. Bei getrennten Archiven unterscheidet der Ausgabename die Quellen. Das Ergebnis zeigt beide Größen, Differenz, Verhältnis und Dauer.

## Dateien hinzufügen, ersetzen oder verschieben

Öffnen Sie ein geeignetes Archiv im Format ZIP/ZIPX, 7z, LHA/LZH, TAR oder komprimiertes TAR und wechseln Sie darin zum Zielordner. Ziehen Sie lokale Dateien oder Ordner auf die Liste oder das Raster und prüfen und bestätigen Sie das Hinzufügen. Ein identischer Archivpfad bricht das Hinzufügen ab und erhält das ursprüngliche Archiv. Ziehen Sie einen vorhandenen Eintrag zum Verschieben in einen anderen Ordner desselben Archivs und bestätigen Sie. Beim Ziehen aus dem Fenster wird eine Kopie exportiert. [Ziehen und Ablegen je nach Plattform](../engineering/archive-transfers.md)

Prüfen Sie vor dem Hinzufügen die Quellpfade unter „Namenskonflikte“. Die Liste zeigt bereits vergebene Namen am Ziel, gleiche Namen in der Auswahl und durch Ordner belegte Pfade. Entfernen Sie betroffene Einträge oder benennen Sie sie lokal um und wählen Sie sie neu aus. Sobald eine Quelle wieder verfügbar ist, wählen Sie „Erneut prüfen“. Je nach Format können sich Namen nur in der Großschreibung oder Unicode-Schreibweise unterscheiden.

Beim Erstellen und Hinzufügen werden `.DS_Store`-Dateien und die Verzeichnisse `__MACOSX` und `_MACOSX` ausgelassen. Ob ein Archiv geändert werden kann, hängt von Format, Inhalt und Quelle ab. Verschlüsselte, mehrteilige und auf der Festplatte indizierte Archive lassen sich auf diesem Weg nicht bearbeiten. Ist die Bearbeitung nicht möglich, entpacken Sie in einen neuen Ordner und erstellen Sie ein neues Archiv. [Regeln für Änderungen und Ziehen und Ablegen](../engineering/archive-transfers.md)

Öffnen Sie einen vollständigen nummerierten ZIP- oder 7z-Satz und wählen Sie **Teile verwalten** unter **Mehr**. Fügen Sie Dateien im Stammordner hinzu und ersetzen Sie auf Wunsch gleichnamige Dateien. Zum Löschen wählen Sie die Einträge vor dem Öffnen des Dialogs aus. Prüfen Sie Aktion und Namen und wählen Sie **Kopie speichern**. Geeignete nummerierte Archive lassen sich als neuer Satz bearbeiten. Die Originale bleiben schreibgeschützt.

<a name="xdzip-rename-or-delete-entries"></a>

## Einträge umbenennen oder löschen

Klicken Sie in einem normalen Ordner eines bearbeitbaren Archivs mit der rechten Maustaste auf eine Datei oder einen Ordner in der Listen- oder Rasteransicht. Bei einem bereits ausgewählten Eintrag bleibt die Auswahl bestehen. Andernfalls wird nur der angeklickte Eintrag ausgewählt.

- Klicken Sie mit der rechten Maustaste auf eine freie Stelle, um einen Ordner oder eine leere Textdatei anzulegen. Bei Mehrfachauswahl sehen Sie eine Vorschau für Textersetzung, reguläre Ausdrücke, Präfix und Suffix, Nummerierung in Anzeigereihenfolge oder Groß- und Kleinschreibung. Ordneränderungen gelten auch für untergeordnete Pfade.
- **Löschen** ist für einen oder mehrere ausgewählte Einträge verfügbar. Prüfen Sie vor der Bestätigung den Namen oder die Anzahl der Einträge. Beim Löschen eines Ordners wird auch sein gesamter Inhalt gelöscht. Wenn Sie alle Einträge im Stammverzeichnis löschen, bleibt ein leeres Archiv erhalten. Verwenden Sie eine zusammengesetzte TAR-Endung wie `.tar.xz`, wenn das leere Archiv sonst als eigenständiger komprimierter Datenstrom geöffnet würde.

Suchtreffer lassen sich direkt umbenennen, löschen, kopieren oder unter neuem Namen speichern. [Regeln für Änderungen am Archiv](../engineering/archive-transfers.md)

## Dateien verwalten

Unter **Mehr** öffnen Sie **Dateien verwalten**. Kehren Sie die Auswahl in Liste oder Suchergebnissen um oder nutzen Sie `*.txt`, `type:dir` oder `ext:jpg,png`. Rückgängig und Wiederholen mit Ctrl+Z und Ctrl+Y (macOS Command+Z und Shift+Command+Z).

Nach Inhaltsprüfung bleibt je Gruppe mindestens eine Kopie nach Pfad oder Datum. Beim Abgleich mit dem lokalen Ordner bleiben reine Archiveinträge erhalten. Löschen beim Spiegeln separat bestätigen. Änderungen erfordern einen kompletten Neuaufbau.

Pro Tab bleiben bis zu 10 Schritte im Speicher. Kein Rückgängigmachen über 128 MiB für beide Versionen, nach externen Änderungen oder Löschen des Verlaufs. Neue Änderungen verwerfen Wiederholungen. Nur geprüfte, unbenutzte Cachedateien älter als 7 Tage werden entfernt.

Mit **Kopie speichern** sichern Sie vor dem Löschen die Auswahl in einem neuen Archiv. Das Original bleibt unverändert. Auch vor dem Speichern von Text oder dem Übernehmen externer Änderungen können Sie eine Kopie exportieren. Prüfen Sie im Dialog, wann eine Änderung rückgängig gemacht werden kann. Die Spiegelung zählt Löschungen, Ersetzungen und Ergänzungen getrennt. Prüfen Sie vor dem Leeren die Anzahl der Aufgaben und Verlaufseinträge. Schließen Sie das Menü zum Abbrechen.

Die Statusleiste des aktuellen Tabs zeigt kurz das Ergebnis und bei gültigem Verlauf die Funktion Rückgängig. Nach externen Änderungen können Sie das Neuladen verschieben. Prüfen Sie vor dem Neuladen ungespeicherte Änderungen. Schlägt das Erstellen, Entpacken oder Umbenennen fehl, wählen Sie bei gültiger Auswahl **Einstellungen prüfen**. Geben Sie das Passwort erneut ein und prüfen Sie das Ziel. Wiederholen Sie bei teilweisem Erfolg nur die offenen Einträge im Ergebnis.
