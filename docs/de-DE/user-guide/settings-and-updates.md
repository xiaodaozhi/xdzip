# Einstellungen und Updates

[English](../../user-guide/settings-and-updates.md) | [简体中文](../../zh-CN/user-guide/settings-and-updates.md) | [繁體中文](../../zh-TW/user-guide/settings-and-updates.md) | [日本語](../../ja-JP/user-guide/settings-and-updates.md) | [한국어](../../ko-KR/user-guide/settings-and-updates.md) | [Français](../../fr-FR/user-guide/settings-and-updates.md) | Deutsch | [Español](../../es-ES/user-guide/settings-and-updates.md) | [Português (Brasil)](../../pt-BR/user-guide/settings-and-updates.md) | [Русский](../../ru-RU/user-guide/settings-and-updates.md)

<a name="xdzip-set-up-your-workspace"></a>

## Arbeitsumgebung einrichten

Unter **Einstellungen / Erscheinungsbild / Akzentfarbe** stehen Standardblau, Blaugrün, Kieferngrün, Violett, Graphit, Orange, Rot und Goldgelb zur Wahl. Die Farbe gilt sofort für alle geöffneten XDZip-Fenster und wird beim nächsten Start wiederhergestellt. Sie passt sich an das aktive helle oder dunkle Erscheinungsbild an.

Wählen Sie eine von sieben Landschaften für alle Hauptfenster. Beim Wechsel zu einer Landschaft oder zur **Designfarbe** bleibt Ihr Bild gespeichert. Mit **Eigenes Bild** verwenden Sie es erneut. **Entfernen** löscht die lokale Kopie.

XDZip zeichnet die Landschaften bei Bedarf im Hintergrund und speichert sie für den nächsten Start lokal zwischen. Dauert das Zeichnen länger, erscheint am unteren Rand der Vorschau ein Fortschrittsbalken. Sie können jederzeit ein anderes Bild wählen.

Wählen Sie unter **Einstellungen / Erscheinungsbild / Hintergrundbild des Hauptfensters** eine PNG-, JPEG-, WebP- oder BMP-Datei. XDZip speichert eine lokale Kopie und wendet sie auf alle Hauptfenster an. Wählen Sie Ausfüllen oder Einpassen und legen Sie die Bildsichtbarkeit in Archiven fest. Die Startseite zeigt die Originalfarben.

Öffnen Sie die **Einstellungen** über das App-Menü oder die Symbolleiste. Wählen Sie Sprache, Farbschema, Schriftgröße und Oberflächendichte in den jeweiligen Einstellungen. Die automatische Sprachauswahl verwendet die Systemsprache, sofern sie unterstützt wird. Legen Sie fest, ob Archive in Tabs oder Fenstern geöffnet werden. Wenn die Plattform dies unterstützt, können Sie zuletzt geöffnete Dateien und das Symbol im Infobereich konfigurieren. Änderungen werden sofort angewendet. Kann eine Einstellung nicht gespeichert werden, lesen Sie die Fehlermeldung auf der Seite. [Verhalten der Einstellungen](../ux/settings-localization.md)

Ändern Sie Dateizuordnungen in den Systemeinstellungen. Kontextmenüaktionen werden separat eingerichtet. Unter macOS aktiviert das System die Finder-Erweiterung. Registrierte Finder-Dienste sind ebenfalls verfügbar. [Aktionen des Dateimanagers](../engineering/shell-actions.md)

<a name="xdzip-update-the-app"></a>

## App aktualisieren

- **Version aus dem Microsoft Store.** Aktualisieren Sie die App über den Microsoft Store. Wenn sie als MSIX-Paket ausgeführt wird, bietet der Info-Bereich keine GitHub-Updatefunktion.
- **Installationen von GitHub.** Öffnen Sie **Über xdzip** und suchen Sie nach Updates. Ein Update aus der App setzt eine geeignete Windows-Installation im Benutzerkonto, eine geeignete macOS-Kopie in Programme oder eine DEB-Installation unter Ubuntu voraus. Außerdem wird ein geprüftes Paket benötigt. Windows kann eine Bestätigung des Installationsprogramms anfordern. Ubuntu verwendet die Systemautorisierung. Wenn laufende Aufgaben die Installation verzögern, warten Sie, bis sie abgeschlossen sind, oder brechen Sie das Warten ab.
- **Portable Versionen oder Entwicklungsbuilds.** Laden Sie das passende Paket herunter. Entpacken Sie unter Windows und Linux das vollständige neue ZIP- oder TAR.GZ-Paket in einen eigenen Ordner. Beenden Sie unter macOS die alte App, bevor Sie sie in Programme ersetzen. Siehe [Installationsschritte](install.md).

Sie starten die Suche nach GitHub-Updates selbst. Sie verwendet die unterstützte Proxy-Einstellung. Bietet die App nur den manuellen Download an, folgen Sie dem Link zur Version und prüfen Sie das Paket. Nach dem Herunterladen müssen Sie das Update noch installieren. Öffnen Sie danach **Über xdzip** erneut und prüfen Sie die laufende Version. Microsoft Store und GitHub veröffentlichen unabhängig voneinander. [Updates und Wiederherstellung](../engineering/software-update.md)
