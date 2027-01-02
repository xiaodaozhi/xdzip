# Dateien durchsuchen, auswählen und in der Vorschau anzeigen

[English](../../user-guide/browse.md) | [简体中文](../../zh-CN/user-guide/browse.md) | [繁體中文](../../zh-TW/user-guide/browse.md) | [日本語](../../ja-JP/user-guide/browse.md) | [한국어](../../ko-KR/user-guide/browse.md) | [Français](../../fr-FR/user-guide/browse.md) | Deutsch | [Español](../../es-ES/user-guide/browse.md) | [Português (Brasil)](../../pt-BR/user-guide/browse.md) | [Русский](../../ru-RU/user-guide/browse.md)

1. Öffnen Sie ein Archiv. Öffnen Sie einen Ordner über den Verzeichnisbaum oder per Doppelklick auf seine Zeile. Über die Pfadleiste gelangen Sie zurück zu einem übergeordneten Ordner.
2. Geben Sie einen Teil des Dateinamens ein und drücken Sie die Eingabetaste. Die Suche umfasst den aktuellen Ordner und seine Unterordner. Wählen Sie Listen- oder Rasteransicht und eine Sortierung. Ordner stehen in beiden Sortierrichtungen vor Dateien.
3. Wählen Sie Einträge über die Kontrollkästchen oder die Auswahltasten Ihres Systems. **Alles auswählen** gilt für die aktuelle Suche und schließt nicht sichtbare Zeilen ein. Prüfen Sie vor dem Entpacken die Anzahl der ausgewählten Einträge.
4. Wenn die Dateieigenschaften sichtbar sind, wählen Sie eine einzelne Datei für die Vorschau aus. Zeigen Sie mit dem Mauszeiger auf die Vorschau und klicken Sie oben rechts auf das Symbol zum Neuladen. Wenn Sie mehrere Einträge auswählen, zeigt die Karte einen entsprechenden Hinweis an. Texte müssen in UTF-8 oder UTF-16 mit BOM vorliegen und dürfen höchstens 256 KiB groß sein. Für Bilder gelten eigene Größenlimits. Statische SVG-Dateien sind auf den unterstützten Funktionsumfang begrenzt. HEIC/HEIF ist unter macOS verfügbar. Ist keine Vorschau verfügbar, können Sie die Datei entpacken, sofern ihr Archiveintrag das zulässt. [Vorschauformate und Grenzen](../engineering/content-preview.md)

Bei TTF und OTF lassen sich Beispieltext und Schriftgröße in den Eigenschaften ändern. Durchgestrichene Kästchen zeigen fehlende Zeichen. „Medieninfo anzeigen“ zeigt je nach Datei Dauer, Codecs, Auflösung, Bildrate, Abtastrate und Kanäle der Spuren ohne Wiedergabe.

Doppelklicken Sie auf eine Datei, drücken Sie die Eingabetaste oder wählen Sie **Öffnen** im Dateimenü. Unterstützte Texte, Bilder und PDF-Dateien öffnen sich standardmäßig in den integrierten Werkzeugen. Unter **Einstellungen / Allgemein** wählen Sie die Öffnungsart für Text, Bilder und PDF-Dateien getrennt. Alle drei Fenster bieten **Exportieren** und **Weitere Aktionen / Mit zugeordneter Anwendung öffnen**. Die zugeordnete Anwendung erhält eine temporäre Kopie des gespeicherten Eintrags. **Speichern** im integrierten Editor ersetzt den Archiveintrag. Texte über 16 MiB und Texte in schreibgeschützten Archiven lassen sich anzeigen und exportieren. [Temporäres Öffnen](../engineering/archive-opening.md)

Mit Ctrl+G springen Sie im Editor zu einer Zeile. Die Fußleiste zeigt Zeile, Spalte, Codierung und Zeilenende. Unter **Mehr** finden Sie Zeilenumbruch, Syntaxhervorhebung und JSON-Formatierung. `.*` aktiviert reguläre Ausdrücke. Beim Ersetzen steht `$1` für die erste Gruppe und `$$` für ein Dollarzeichen.

Im Menü „Mehr“ führt `12:34:56` oder `2026-03-21 12:34:56` zum ersten Treffer. Eine Rückkehr zur Leseposition ist möglich. Bis zu acht Schlüsselwörter mit je 64 Zeichen durch Semikolon trennen. Zum Zurücksetzen das leere Feld anwenden. Die Hexansicht findet `50 4B` über Seitengrenzen und akzeptiert Offsets ab null wie `16` oder `0x10`. Für ein bis acht Bytes erscheinen vorzeichenlose LE- und BE-Werte. Kopieren erhält die Bytefolge.

Bei falsch angezeigtem Text öffnen Sie die Datei vor dem Bearbeiten mit einer anderen Codierung. Wählen Sie die Codierung zum Speichern und prüfen Sie die Änderungen. Die Hexadezimalansicht zeigt die gespeicherten Bytes. Bei Datenverlust wählen Sie UTF-8. Für nicht unterstützte Dateien ist die Hexadezimalansicht im Kontextmenü verfügbar.

Klicken Sie auf eine Zeilennummer, um die gesamte logische Zeile einschließlich umgebrochener Abschnitte hervorzuheben. Ein weiterer Klick hebt die Markierung auf. Auch in schreibgeschützten Dateien lassen sich mehrere Zeilen markieren. Die Zeilenmarkierungen bleiben neben Suchtreffern sichtbar und werden beim Schließen des Editorfensters gelöscht.

Für einen einzelnen Vorgang wählen Sie im Kontextmenü der Datei **Öffnen mit / Mit integriertem Programm öffnen** oder **Öffnen mit / Mit zugeordneter Anwendung öffnen**.

Archive öffnen sich standardmäßig in Tabs. In den Einstellungen können Sie separate Fenster wählen. Ein gewöhnliches ZIP/ZIP64 in einer einzelnen Datei kann bis zu eine Million tatsächliche Einträge indizieren. Bei großen Indizes werden Zeilen nach Bedarf geladen. ZIP-Archive mit Festplattenindex lassen sich vollständig prüfen. Sie können ausgewählte reguläre Dateien innerhalb der Auftragsgrenzen entpacken. Änderungen sind weiterhin nicht möglich. [Grenzen für große Archive](../engineering/large-index.md)

Mit Alt+Left oder Alt+Right wechseln Sie in der aktuellen Listenreihenfolge zwischen Dateien desselben Typs. Speichern Sie Änderungen vorher. Unter Mehr können Sie das Speichern von Cursorposition, Leseposition und Zeilenumbruch ein- und ausschalten sowie den Verlauf löschen. Standardmäßig und im privaten Modus ist es deaktiviert. Bei geänderter Quelle beginnt die Anzeige am Anfang. Suchtreffer haben Vorrang.

In der Bild-, PDF- und Dokumentvorschau zoomen Sie mit Ctrl++ und Ctrl+-. Ctrl+1 zeigt die tatsächliche Größe, Ctrl+2 passt die Breite an und Ctrl+0 setzt den Zoom zurück. Text wird neu umbrochen. Die PDF-Grenzen bleiben bestehen.

Nach externer Bearbeitung kann das beschreibbare Original nur aktualisiert werden, wenn sich ausschließlich die temporäre Kopie geändert hat. Bei geändertem Original exportieren Sie diese an einen anderen Ort.

## Dokumentvorschau

Wählen Sie unter Einstellungen, Allgemein, **PDF-Dateien öffnen** den internen PDF-Viewer oder die Systemanwendung. Beim Upgrade wird die bisherige Einstellung für Textdateien übernommen. Danach bleiben beide Einstellungen unabhängig. Unten finden Sie Blättern, Zoom, Drehen und Aktualisieren. Im Menü der Titelleiste wechseln Sie zwischen Einzelseiten, fortlaufender Ansicht und reinem Text. Die Suche unterstützt Groß- und Kleinschreibung, ganze Wörter und reguläre Ausdrücke. PDFs sind schreibgeschützt.

Im integrierten Betrachter können Sie statische PDF-Seiten durchblättern, zoomen, drehen und die Textebene durchsuchen. Scans ohne Textebene sind nicht durchsuchbar. PDF-Aktionen und Skripte werden nicht ausgeführt. Exportiert wird das Original.

Die Vorschau im Texteditor bietet Markdown-Überschriften, Filter für CSV und TSV sowie aufklappbare JSON- und XML-Knoten mit kopierbaren Pfaden. Im Quelltext bleibt der Entwurf erhalten. Markdown-Bilder benötigen relative Pfade im selben Archiv.

## Suche und Schnellfilter

Öffnen Sie den Pfeil neben der Lupe. Wählen Sie einen Filter oder **Bedingung hinzufügen**, bearbeiten Sie den markierten Wert und drücken Sie die Eingabetaste. Sie können 12 angewendete Filter lokal speichern. Zum Löschen den Filter anwenden und **Filter entfernen** wählen.

Die Suche prüft Pfadteile im aktuellen Ordner und seinen Unterordnern ohne Beachtung der Großschreibung. `*` steht für beliebig viele Zeichen, `?` für eines. Muster mit `/` prüfen den ganzen Pfad. Trennen Sie Bedingungen mit Leerzeichen, setzen Sie Phrasen in Anführungszeichen und verwenden Sie `-` zum Ausschließen. `literal:` sucht wörtlich.

```text
ext:jpg,png size:>=1M -draft
*.txt date:2025-01-01..2025-12-31
type:file encrypted:yes -warning:yes
method:store size:1K..10M
```

Größen sind ganze Bytes oder binäre `K`, `M`, `G`. Für Datumswerte zählt der angezeigte Tag. Grenzen sind eingeschlossen. Unbekannte Werte treffen nicht zu. `method:store` wählt die effektive Methode 0.

Im Kontextmenü öffnet **Ordner öffnen** den übergeordneten Ordner. **Zurück zu Treffern** stellt Suche, Sortierung und die genaue Datei auch bei Namensgleichheit wieder her. Ohne Auswahl entpacken Schnellaktion und **Treffer entpacken** nur passende Dateien. Ordnertreffer fügen keine weiteren Dateien hinzu.

Eine Eingabepause filtert Namen, Enter sucht sofort. Im Menü neben der Lupe stehen die aktiven Bedingungen oben. Eine Bedingung anklicken, um den Originaltext zu bearbeiten, oder daneben auf Schließen klicken, um sie zu entfernen.

Im Suchmenü kombiniert die **Volltextsuche** Text mit Beachtung der Großschreibung und Filter. Wählen Sie den aktuellen Ordner, offene Tabs, Archive direkt in einem Ordner oder die Auswahl und bei Bedarf die Tiefe. Die Beachtung der Großschreibung ist voreingestellt. Ganze Wörter und reguläre Ausdrücke sind optional. Während der Suche die Trefferzahl aufklappen und eine Textstelle doppelt anklicken. Beim Zurückkehren bleiben Filter und Position im Tab erhalten. Ohne Text werden nur Eigenschaften geprüft. **Dateiliste exportieren** sucht erneut. Wählen Sie Quelle, Pfade, Größe und SHA-256 und speichern Sie als CSV, JSON, TXT oder HTML unter neuem Namen.

## Verschachtelte Archive durchsuchen

Wählen Sie unter **Einstellungen / Allgemein** das Öffnungsverhalten. Per Rechtsklick ändern Sie es einmalig. Standardmäßig bleiben Sie im aktuellen Tab. **Mit xdzip öffnen** öffnet eine geprüfte Kopie gemäß Ihren Tab- oder Fenstereinstellungen. Die Systemzuordnung kann ebenfalls auf xdzip verweisen.

Über die Pfadleiste gelangen Sie zurück, mit Alt+Up (unter macOS Command+Up) eine Ebene höher. Sie können Dateien suchen, in der Vorschau ansehen und entpacken. Zum Bearbeiten in diesem Tab müssen alle Ebenen bearbeitbar sein. Jedes innere Archiv darf vor und nach der Änderung höchstens 64 MiB groß sein. Nach Prüfung aller Ebenen ersetzt XDZip die äußere Datei und kehrt zum äußeren Ordner zurück.

Lassen Sie den ursprünglichen Tab geöffnet. Ändert die zugeordnete App die temporäre Kopie (bis 64 MiB), können Sie aktualisieren, ignorieren oder exportieren. Das Aktualisieren erfordert Ihre Bestätigung und eine unveränderte Quelle.

## Bilder und CBZ-Comics lesen

Öffnen Sie ein Bild im integrierten Betrachter. Die natürliche Reihenfolge (2 vor 10) gilt im Ordner oder für die gesamte CBZ-Datei. Blättern Sie mit den Pfeiltasten links und rechts oder dem Mausrad, zoomen Sie auf Einzelseiten mit Strg und Mausrad. Pos1/Ende springen zur ersten oder letzten Seite. Die Leertaste schaltet die Diashow im Viersekundentakt um. F11 schaltet das Vollbild um, Esc beendet es. Unten finden Sie die Miniaturansichten. **Mehr / Lesemodus** bietet Einzelseiten, fortlaufendes Scrollen, Doppelseiten und die Leserichtung von rechts nach links.

Unter „Mehr“ horizontal spiegeln, JPEG-EXIF lesen oder Bilder vergleichen. Links bleibt das Bild fixiert, rechts kann geblättert werden. Zoom ist gekoppelt, der Export bleibt unverändert. Im Lesemodus lässt sich der CBZ-Fortschritt speichern. Beim Öffnen der ersten Seite werden Seite, Zoom, Layout und Richtung wiederhergestellt. Ein deaktivierter Verlauf stoppt die Speicherung, das Löschen entfernt auch den Fortschritt.

## Archivkommentar anzeigen

Öffnen Sie ein ZIP- oder RAR-Archiv und wählen Sie in der Symbolleiste **Mehr / Archivkommentar anzeigen**. Sie können den Text auswählen und kopieren. Bearbeiten Sie den Text bei einem gewöhnlichen, beschreibbaren ZIP-, ZIP64- oder ZIPX-Archiv und wählen Sie **Speichern**. Zum Löschen leeren Sie das Feld und speichern es. Die Grenze beträgt 65.535 Bytes in UTF-8. Geteilte, selbstentpackende, verschlüsselte und auf dem Datenträger indizierte ZIPs, signierte oder abgeleitete Pakete und RAR-Kommentare sind schreibgeschützt.

## Speicheranalyse

Wählen Sie **Mehr / Speicheranalyse**. Die Baumkarte zeigt bekannte Originalgrößen nach direktem Ordner oder Dateiendung. Eine Kachel führt zur größten Datei der Gruppe, eine Zeile zur jeweiligen Datei. Der Bericht lässt sich als JSON exportieren. Ab 90 % der Originalgröße gilt die Ersparnis als gering. Bei gleicher Größe über null und gleicher hinterlegter CRC32 erscheinen zwei Beispiele pro Gruppe als mögliche Duplikate. Vergleichen Sie vor dem Löschen die Inhalte.

## Dateien vergleichen

Wählen Sie unter **Mehr / Dateien vergleichen** ein Basisarchiv oder einen lokalen Ordner. Das geöffnete Archiv ist die aktuelle Version. Gleiche relative Pfade werden in Reihenfolge gepaart. Der Schnellvergleich erkennt Änderungen an Größe oder vergleichbaren Prüfsummen. Gleiche Prüfsummen oder abweichende Zeiten allein lassen den Inhalt ungeprüft. Mit **Inhalt vergleichen** prüfen Sie die Bytes und sehen bei Auswahl verfügbare Textänderungen. Wählen Sie neue und geänderte Dateien, den aktuellen Filter oder Markierungen, die beim Filtern erhalten bleiben. Prüfen Sie vor dem Entpacken, Kopieren in einen Tab, Aktualisieren der Basis, Speichern als Archiv oder JSON-Export die Anzahl. Nur neue und geänderte Dateien werden geschrieben.

## Zwei Bereiche und Navigation

Öffnen Sie ein Archiv und klicken Sie neben Liste und Raster auf die Zweibereichsansicht oder drücken Sie Ctrl+Shift+D. Standard ist ein Bereich. Rechts erscheint der Ort eines anderen Tabs oder der Ordner des Archivs. Beide Adressmenüs öffnen Archive, lokale Ordner oder Tab-Positionen unabhängig, auch verschachtelte Archive und zwei Ordner desselben Archivs. Ziehen Sie den Trenner zum Anpassen. Schmale Fenster zeigen vorübergehend einen Bereich. Wähle im Stammverzeichnis des äußersten Archivs „Nach oben“, um im selben Bereich den lokalen Ordner anzuzeigen, der das Archiv enthält.

Beim Zurückkehren bleiben Position und gültige Auswahl erhalten. Tippen Sie in Liste oder Raster einen Namensanfang oder wiederholen Sie einen Buchstaben, um Treffer zu wechseln. Klicken Sie auf die Anzahl, um die Auswahl zu prüfen, oder rechts auf eine freie Fläche, um sie aufzuheben. Zeigen Sie auf gekürzte Namen, um sie zu lesen.

Ctrl+L bearbeitet den aktiven Pfad, Tab ergänzt ihn, Eingabe öffnet und Esc bricht ab. Pfade beginnen im Archivstamm oder sind absolute Systempfade. Rechtsklick kopiert den Pfad oder einen übergeordneten Ordner. Der aktive Bereich ist markiert. Die Ordnertaste wechselt zum Übertragungsziel.

Rechtsklick heftet Tabs im Fenster an. Beim Schließen anderer oder rechts liegender Tabs bleiben sie erhalten. Ctrl+Shift+A sucht Tabs, Eingabe öffnet den ersten Treffer.

Doppelklicke in einem lokalen Bereich auf einen Eintrag oder drücke die Eingabetaste. Ordner und Dateien mit erkannter Archivendung werden im aktuellen Bereich geöffnet. Andere Dateien werden in der vom System zugeordneten App geöffnet.

Nutzen Sie die beschrifteten Richtungstasten, ziehen Sie die Auswahl auf die andere Seite oder drücken Sie F5. Prüfen Sie das Ziel vor der Bestätigung. Die Quelle bleibt erhalten. Bei Namenskonflikten stoppt die lokale Kopie, bereits kopierte Dateien bleiben erhalten. Direktes Kopieren im selben Archiv ist gesperrt. Der Vergleich umfasst beide aktuellen Ordner samt Unterordnern. Bei zwei lokalen Ordnern können Sie den Bericht filtern und exportieren.

Unter **Mehr** finden Sie Navigation und Lesezeichen. Alt+Links und Alt+Rechts wechseln zwischen Ordnern und Suchergebnissen. Speichern Sie auch verschachtelte Orte und benennen oder löschen Sie Lesezeichen im Menü. Strg+Umschalt+T öffnet einen geschlossenen Tab. Die optionale Wiederherstellung erfordert den Verlauf. Passwörter werden nicht gespeichert.

Ziehen Sie Spaltenköpfe oder Ränder für Reihenfolge und Breite. Das Kontextmenü blendet Spalten aus oder stellt das Layout wieder her. Rechtsklick oder Eingabetaste auf einem schreibgeschützten Pfad bietet Kopieren und bei vorhandenen lokalen Pfaden das Öffnen des Ordners.

## Prüfsummen und Listen

Auf der Startseite unter Prüfsummen lokale Dateien wählen. Im Archiv die Auswahl rechts anklicken oder über Mehr das ganze Archiv prüfen. Einen Algorithmus wählen, Werte kopieren oder eine Liste speichern. Die Prüfung beginnt im Ordner der Liste oder im Archivstamm. Beim Erstellen kann eine SHA-256-Liste mit einem Eintrag je Teil angelegt werden.

## Zuletzt geöffnete Archive und Statusleiste

Der Stern markiert Favoriten, die Stecknadel heftet Archive oben an. Angeheftete Einträge stehen vor Favoriten. Jede Gruppe ist nach dem letzten Öffnen sortiert. Aktivieren Sie **Letzten Ordner merken** unter **Einstellungen / Datenschutz**. Fehlt der Ordner beim erneuten Öffnen, erscheint das Stammverzeichnis. Verschachtelte Archive ändern den gespeicherten Ordner des äußeren Archivs nicht.

Die Statusleiste zeigt Anzahl und Größe der Auswahl, die Anzahl der Listeneinträge, den Anteil der komprimierten an der ursprünglichen Größe, die komprimierte Größe und den freien Speicher auf dem Laufwerk des äußeren Archivs beim Öffnen. Zeigen Sie für Details auf die Werte. Bei fehlenden Größen oder einer Ausgangsgröße von null bleibt der Prozentsatz unbekannt.
