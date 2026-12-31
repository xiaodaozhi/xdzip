# Archive prüfen und Aufgaben verwalten

[English](../../user-guide/checks-and-tasks.md) | [简体中文](../../zh-CN/user-guide/checks-and-tasks.md) | [繁體中文](../../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../../ko-KR/user-guide/checks-and-tasks.md) | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | Deutsch | [Español](../../es-ES/user-guide/checks-and-tasks.md) | [Português (Brasil)](../../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

<a name="xdzip-test-an-archive"></a>

## Ein Archiv prüfen

1. Öffnen Sie das Archiv und wählen Sie in der Symbolleiste **Prüfen**.
2. Geben Sie bei Aufforderung das Passwort ein und warten Sie auf das Ergebnis. Die Aufgabe prüft unterstützte Inhalte, ohne entpackte Dateien zu schreiben.
3. Lesen Sie bei einem Fehler die angezeigte Ursache und prüfen Sie gegebenenfalls den betroffenen Eintrag. Manche Formate bieten Prüfsummen oder Authentifizierung, während andere die Struktur und Lesbarkeit prüfen. Eine erfolgreiche Prüfung gilt nur für die vom Format vorgesehenen Kontrollen. [Integritätsprüfung](../engineering/archive-checking.md)

ZIP-Archive mit Festplattenindex lassen sich vollständig prüfen. Sie können ausgewählte reguläre Dateien innerhalb der Auftragsgrenzen entpacken. Änderungen sind weiterhin nicht möglich. [Grenzen für große Archive](../engineering/large-index.md) und [unterstützte Formate](../../../README.de-DE.md#xdzip-format-support).

Verwenden Sie die Dateiauswahl oder die Befehlszeile. Normale Dateien in unterstützten NSIS-3-Unicode-Installern anzeigen, prüfen und entpacken. XDZip überprüft die CRC des Installationsprogramms, sofern vorhanden, ohne es auszuführen. Erscheint nur [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#xdzip-nsis-and-other-sfx), wurde lediglich der Kopf erkannt und die Dateien lassen sich nicht entpacken.

<a name="xdzip-progress-cancellation-and-results"></a>

## Fortschritt, Abbruch und Ergebnisse

Öffnen Sie das Aufgabenmenü, um laufende Aufgaben oder Ergebnisse aufzurufen. Wenn Sie einen Archiv-Tab schließen, läuft seine Hintergrundaufgabe weiter. Passwort- oder Konfliktdialoge können eine Antwort erfordern, bevor die Verarbeitung fortgesetzt wird.

Wählen Sie im Aufgabenfenster **Abbrechen**, um einen Stopp anzufordern, und warten Sie auf den Endstatus. Bereits endgültig gespeicherte Dateien können erhalten bleiben. Klappen Sie die Ergebnisdetails auf, um abgeschlossene, übersprungene und noch nicht fertiggestellte Einträge zu unterscheiden. Entscheiden Sie anhand der Anzahlen und Ursachen, was Sie erneut ausführen möchten. Das Löschen des Verlaufs abgeschlossener Aufgaben entfernt deren Aufgabeneinträge. Die Dateien bleiben auf der Festplatte. [Aufgabenfenster](../ux/task-windows.md)

Öffnen Sie das **Aufgabencenter** unten im Aufgabenmenü. Es zeigt Aufgaben aller Fenster. Schließen beendet keine Aufgabe. Wählen Sie 1 bis 4 parallele Aufgaben, standardmäßig eine. Konflikte und Ressourcenmangel führen zum Warten.

Wählen Sie im Aufgabenverlauf die Einträge zum Exportieren oder Löschen aus. Ohne Auswahl gilt der aktuelle Filter. Zeigen Sie zum Löschen des gesamten Verlaufs alle Ergebnisse und Zeiträume an. Prüfen Sie Umfang und Anzahl vor dem Bestätigen. Inzwischen abgeschlossene Aufgaben bleiben erhalten.

Prüfen Sie nach einem Abbruch Quelle und Ziel im unterbrochenen Eintrag. Fortsetzen vergleicht vorhandene Dateien beim Entpacken byteweise, schreibt nur fehlende und stoppt bei Abweichungen. Erneutes Ausführen fragt nach Konflikten und Passwörtern. Geteilte oder verschachtelte Archive, Links, Zusatzfreigaben, besondere Pfadregeln und temporäre Exporte sind ausgenommen. Dateien werden von Anfang an gelesen.

Filtern Sie den Verlauf nach Zeit und Ergebnis und exportieren Sie JSON. Standard ist die aktuelle Sitzung, alternativ 1, 7, 30 oder 90 Tage. Mit vollständigen Parametern lassen sich Entpacken, Prüfen und einfaches unverschlüsseltes Erstellen aus Dateien wiederholen. Beginnen Sie bei Änderungen neu. Das Löschen des Verlaufs erhält Dateien und unterbrochene Aufgaben.

Öffnen Sie eine wartende Aufgabe im Aufgabenmenü, um Position und Grund zu sehen. Verschieben Sie sie nach oben oder unten oder brechen Sie sie vor dem Start ab. Eine Pause greift am nächsten sicheren Punkt. Weitere Aufgaben warten, bis Sie fortsetzen oder abbrechen. Eine Restzeit erscheint erst bei bekannter Gesamtmenge und ausreichendem Fortschritt.

## Entpacken wiederholen

Lassen Sie das Archiv nach einem Fehler oder Abbruch geöffnet. Wählen Sie im Ergebnisfenster **Wiederholen** oder zuerst **Ordner ändern**. Nur offene Einträge werden erneut verarbeitet. Bereits gespeicherte Dateien bleiben am bisherigen Ort, übersprungene Einträge bleiben ausgelassen. Bei Stapeln werden nur fehlgeschlagene Archive wiederholt.
