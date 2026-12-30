<a name="xdzip-split-volume-reading-and-temporary-opening"></a>

# Lesen von Archivteilen und temporäres Öffnen

[English](../../engineering/archive-opening.md) | [简体中文](../../zh-CN/engineering/archive-opening.md) | [繁體中文](../../zh-TW/engineering/archive-opening.md) | [日本語](../../ja-JP/engineering/archive-opening.md) | [한국어](../../ko-KR/engineering/archive-opening.md) | [Français](../../fr-FR/engineering/archive-opening.md) | Deutsch | [Español](../../es-ES/engineering/archive-opening.md) | [Português (Brasil)](../../pt-BR/engineering/archive-opening.md) | [Русский](../../ru-RU/engineering/archive-opening.md)

Dateiauswahl auf dem Desktop, Anfragen der Dateiverwaltung und die CLI verwenden dieselben Rust-Regeln zum Öffnen von Quellen. Der Host löst zulässige Teilmengen auf, erfasst die Identität der Quelle und prüft die zugelassenen Bytes. Das gewählte Backend liefert [Metadaten zum Durchsuchen](readonly-browser.md), gegebenenfalls über den [isolierten Formatprozess](native-codecs.md). Beim ausdrücklichen Öffnen eines Eintrags entsteht eine geprüfte temporäre Kopie für die zugeordnete Anwendung. Zur Prüfung des gesamten Archivs dient eine gesonderte [Integritätsprüfung](archive-checking.md).

Beim Öffnen einer `.zip`-Datei bietet die Desktop-App eine Reparatur nur für erkannte einteilige ZIP-Archive bis 4 GiB mit ungültigem Verzeichnis an. Nach der Bestätigung wird dieselbe Datei schreibgeschützt geprüft. Zum Speichern ist eine Zielauswahl nötig. Fehlende Rechte, Passwortprobleme, fehlende Teile, überschrittene Grenzen und nicht unterstützte Formate werden wie bisher behandelt. Beim Öffnen verschachtelter Archive und in der Befehlszeile erscheint keine Rückfrage.

Scheitert die vollständige Strukturprüfung eines vermeintlichen TAR-Headers, verwendet die Formaterkennung dieselbe Kandidatenreihenfolge und dasselbe gemeinsame Eingabelimit wie bei einer nicht erkannten Quelle. Eigenständiges LZMA wird erst zuletzt geprüft, wenn weder ein TAR-Header noch ein gültiges selbstentpackendes ZIP-Archiv erkannt wurde.

<a name="xdzip-split-zip"></a>

Unter Windows bleiben beim Entpacken und temporären Öffnen die Windows-Herkunftszone des Archivs (Mark of the Web) erhalten. Bei mehrteiligen Archiven gilt die höchste Zone aller autorisierten Teile. XDZip schreibt die Zone vor der Bereitstellung in die private temporäre Datei. Kann das Ziel die erforderliche Markierung nicht speichern, wird die Datei nicht bereitgestellt.

## Verschachtelte Archive durchsuchen

Die Desktop-App prüft den Eintrag, bevor sie die private Kopie öffnet. Pro Pfad sind acht innere Archive mit insgesamt 8 GiB zulässig. Temporäre Pfade erscheinen nicht im Verlauf. Standardziel ist der Ordner des äußersten Archivs. Alle übergeordneten Volumes sind geschützt. Bei einem Fehler bleibt die vorige Ansicht erhalten. Es gelten die üblichen Regeln für temporäre Dateien.

Zum Bearbeiten in diesem Tab müssen alle Ebenen bearbeitbar sein. Jedes innere Archiv darf vor und nach der Änderung höchstens 64 MiB groß sein. Nach Prüfung aller Ebenen ersetzt XDZip die äußere Datei und kehrt zum äußeren Ordner zurück.

Der schreibgeschützte Betrachter berücksichtigt die EXIF-Ausrichtung und lädt Nachbarseiten bei Bedarf, verschlüsselte Einträge nie vorab. Die Folge überspringt Bilder über 16 MiB. Bei mehr als 100.000 Einträgen, 4.096 geeigneten Bildern oder 1 MiB Bildpfaden öffnet sich nur das gewählte Bild.

Der Editor unterstützt UTF-8 und UTF-16 mit oder ohne BOM, GB18030, Big5, Shift_JIS und Windows-1252. Er verhindert verlustbehaftetes Speichern. Über 16 MiB bleibt Text schreibgeschützt. Die einfache Suche läuft über Seitengrenzen hinweg, reguläre Ausdrücke gelten pro 512-KiB-Seite. Die JSON-Formatierung ändert nur Leerraum bei höchstens 1 MiB UTF-8-Eingabe. Die Vorschau zeigt den geänderten Bereich mit bis zu 256 Zeilen je Fassung und 512 Zeichen je Zeile. Die Hexadezimalansicht liest je 4 KiB.

Die Zeitsuche speichert Sekundenbereiche pro Seite. Die Bytesuche akzeptiert bis zu 4096 Bytes. Beide sind abbrechbar. EXIF umfasst Ausrichtung, Hersteller, Modell und Datum. Der standardmäßig deaktivierte Verlauf speichert nur Quell- und Seitenprüfwerte, Position und Einstellungen für 100 Comics. Bei Änderungen bleibt die aufgerufene Seite geöffnet.

## Geteilte ZIP-Archive

Die Leseschicht unterstützt fortlaufende nummerierte Bytefolgen wie `name.zip.001`, `.002` sowie PKZIP-Teile wie `name.z01`, `.z02` und die abschließende `name.zip`. Jeder Teil kann als Einstieg zum Öffnen dienen. Die Teile müssen im selben Verzeichnis liegen und fortlaufend benannt sein; höchstens 1.024 Teile sind zulässig. Fehlende Teile, Links und Spezialdateien werden abgelehnt. Erweiterungen dienen nur zum Auffinden benachbarter Teile. Der tatsächliche Container wird anhand der Quellbytes erkannt und vom Backend vollständig geprüft.

Hat die klassische ZIP64-Datenträgernummer den Wert 0xFFFF, wird zuerst anhand der begrenzten Gesamtzahl im benachbarten Locator die tatsächliche Teilmenge ermittelt. Der Platzhalter bedeutet nicht, dass 65.535 Teile fehlen. Diese Ermittlung ersetzt nicht die vollständige Prüfung der Enddatensätze und des Verzeichnisses.

Der Rust-Host hält Identität, Länge und Änderungszeit jedes Teils fest. Die logische Eingabe liest bei Bedarf über Teilgrenzen hinweg, ohne das gesamte Archiv zusammenzufügen. PKZIP-Datenträger-relative Offsets werden in eine begrenzte Ansicht des zentralen Verzeichnisses auf einem Teil umgesetzt. Der vorhandene Codec prüft weiterhin Verzeichnis, lokale Header, CRC, Passwortauthentifizierung und Entpackkontingente. Alle Quellteile werden bei jeder Verwendung und vor dem Abschluss erneut geprüft; jede Änderung stoppt die Aufgabe. Die Identitäten aller Quellteile sind vor Überschreiben durch die Ausgabe geschützt.

Die PKZIP-Normalisierung verarbeitet nur zugelassene zentrale Einträge und unterstützt den Enddatensatz der digitalen Signatur des zentralen Verzeichnisses nicht. Diese Ablehnung bedeutet keinen Fehler bei einer Signaturprüfung. Ein gewöhnliches Archiv mit einem Teil kann den Datensatz innerhalb der Grenzen lesen, prüft seine kryptografische Signatur aber nicht und verweigert Änderungen, damit unbekannte Metadaten beim Verschieben weder verloren gehen noch beschädigt werden.

Die Abnahme umfasst nummerierte Teile, PKZIP, ZIP64, teilübergreifende Header und Inhalte, fehlende oder nicht aufeinanderfolgende Teile, Quellaustausch, ungültige Datenträgernummern, chinesische Namen und Regressionen bei gewöhnlichen Archiven mit einem Teil.

<a name="xdzip-7z-and-rar-volumes"></a>

## 7z- und RAR-Teile

Nummerierte 7z-Teile bilden fortlaufende Bytefolgen wie name.7z.001 und .002. RAR verwendet name.partN.rar oder ältere Namen wie name.rar und name.r00. Bei der Übergabe an den isolierten Rust-RAR-Leser bleiben die physischen Grenzen jedes Teils erhalten. Beide Formate finden die Teilmenge im selben Verzeichnis ausgehend von jedem vorhandenen Teil. Die Grenzen liegen bei 1.024 Teilen und 100.000 Einträgen bei der Verzeichnissuche. Fehlende Teile, widersprüchliche Namensnummern, Links und Reparse Points werden ausdrücklich abgelehnt.

Rust hält Identität, Länge und Zeitstempel des Handles jedes Teils fest und meldet die zugelassenen Grenzen über ReadSource::volume_lengths() an den nativen Adapter. Der native Prozess kann den Host nur zum Lesen zugelassener Bereiche auffordern; beim Teilwechsel werden keine beliebigen, vom Archiv gelieferten Hostpfade akzeptiert. Alle Teile werden erneut geprüft und vor Überschreiben durch die Ausgabe geschützt. Eine Änderung am ersten oder einem späteren Teil stoppt die Aufgabe.

Verschlüsselte Dateinamen in 7z und RAR können bereits beim Öffnen ein Passwort erfordern. Liefert Open password_required, wird kein Index veröffentlicht. Qt verwendet das vorhandene Passwortfenster erneut und sendet die ursprünglich gewählte Datei und das begrenzte Geheimnis mit OpenWithPassword; ein falscher Prüfwert ergibt wrong_password. Nach Erfolg halten nur die Sitzung und ihre zugelassenen Aufgaben das Passwort. Beim Schließen gibt die Sitzung ihre Kopie frei; das Passwort wird weder in Einstellungen noch in Wiederherstellungsdaten geschrieben.

<a name="xdzip-cab-volumes"></a>

## CAB-Teile

CAB-Teilnamen stammen aus Headern und können beliebige gültige Dateinamen sein; die Regeln zum Zusammenfügen nummerierter Bytefolgen gelten nicht. Die Referenz auf den nächsten Teil geht jeweils einen Teil weiter. Eine logische Referenz auf den vorherigen Teil kann statt auf den unmittelbar vorigen auf einen früheren Teil zeigen, in dem eine fortgesetzte Datei begonnen hat; vorhandene Beispiele können auch benachbarte Vorgänger referenzieren. Vom gewählten Teil aus folgt Rust den logischen Vorgängern rückwärts und ermittelt anschließend die vollständige Menge im selben Verzeichnis vorwärts. Nach Prüfung von Mengenidentität, lückenloser Reihenfolge und Identitäten werden Länge und ursprünglicher Name jedes Teils festgehalten. Der Decoder prüft alle Dateifragmente; ein nicht benachbarter Vorgänger muss der tatsächliche Anfangsteil einer fortgesetzten Datei sein. Die Grenzen liegen bei 1.024 Teilen und 100.000 Suchtreffern im selben Verzeichnis. Fehlende oder falsche Teile, Zyklen, doppelte Identitäten, absolute Pfade, Verzeichnistrenner, Ausbrüche in übergeordnete Verzeichnisse, Links und Reparse Points werden abgelehnt. Eine geöffnete Teilmenge wird nicht als vollständiges Archiv veröffentlicht.

Rückrufe zum Teilwechsel des Workers dürfen nur Namen aus dieser zugelassenen Menge wählen; jeder Teil liefert seinen eigenen begrenzten Stream. Alle Teile werden vor Aufgaben und Dateiabschlüssen erneut geprüft und vor Überschreiben geschützt. Warnungen des nativen Handlers oder Ergebnisse über fehlende Teile dürfen nicht zu einem erfolgreichen Index werden. CAB-Archive mit einem oder mehreren Teilen sind schreibgeschützt.

<a name="xdzip-double-clicking-regular-files"></a>

## Doppelklick auf gewöhnliche Dateien

Doppelklick, Eingabetaste und der Kontextmenübefehl **Öffnen** prüfen den Dateityp nach denselben Regeln wie das Öffnen mit der integrierten Anwendung. Bekannte, nicht unterstützte Typen werden direkt mit der zugeordneten Anwendung geöffnet. Bei Dateien ohne Erweiterung oder mit unbekanntem Typ kann weiterhin geprüft werden, ob sie Text enthalten.

Der integrierte Texteditor und der Bildbetrachter laufen jeweils in einem eigenen Prozess. Fenster desselben Typs teilen sich diesen Prozess über alle Tabs hinweg. Das Hauptprogramm verwaltet Passwörter, liest Archive und speichert Änderungen. Beide Prozesse können im Hintergrund starten und werden nach zwei Minuten ohne geöffnetes Dokument beendet.

Der integrierte Editor und Betrachter lesen eine geprüfte temporäre Kopie. Text wird am Inhalt erkannt, auch bei UTF-8 ohne Erweiterung und UTF-16 mit BOM. Text über 16 MiB lässt sich seitenweise lesen und durchsuchen. Eine zulässige Änderung ersetzt einen geprüften Archiveintrag. Der Export schützt die Quellvolumes, und die zugeordnete Anwendung erhält den letzten gespeicherten Inhalt. Der Editor erhält geschützte Leerzeichen und Unicode-Zeilentrennzeichen. Dateien mit dem Unicode-Absatztrennzeichen U+2029 werden schreibgeschützt geöffnet und können mit ihren ursprünglichen Bytes exportiert werden.

Ein Doppelklick auf ein Verzeichnis öffnet es weiterhin. Bei einer gewöhnlichen Datei startet er eine Hintergrundextraktion nur dieses physischen Eintrags in ein zufällig benanntes Verzeichnis im privaten Cache des Benutzers. Links und Spezialobjekte lassen sich auf diesem Weg nicht öffnen. Passwort-, CRC- und Authentifizierungsprüfungen, Abbruch sowie die anwendungsweite serielle Zulassung schwerer Aufgaben gelten weiterhin; ein Ziel muss nicht gewählt werden.

Nach erfolgreicher Ausgabe wird die Systemzuordnung über eine lokale Datei-URL ohne Befehlsinterpreter aufgerufen. Das zugehörige Fortschrittsfenster wird nur automatisch ausgeblendet, wenn das System die Öffnungsanfrage annimmt. Bei Extraktionsfehler, Abbruch oder Ablehnung durch das System bleibt es mit einer lesbaren Fehlermeldung sichtbar. Die Annahme beweist nicht, dass die externe Anwendung das Lesen abgeschlossen hat; die temporäre Datei darf beim Absenden der Anfrage nicht gelöscht werden.

Temporäre Verzeichnisse verwenden unvorhersehbare 128-Bit-Zufallsnamen; Inhalt und Identitätsmarker sind getrennt. Das Ausgabeverzeichnis erlaubt nur dem aktuellen Benutzer und vertrauenswürdigen Systemkonten Zugriff. Unter Windows wird eine geschützte DACL über das gehaltene Handle nur für ein leeres, ausschließlich für diesen Vorgang erstelltes Verzeichnis gesetzt und vor dem Schreiben von Klartext erneut geprüft; gemeinsame Berechtigungen eines vom Benutzer gewählten Verzeichnisses werden nicht geändert. POSIX verwendet 0700 und prüft geerbte macOS-ACLs. Kann die Berechtigung nicht gewährleistet werden, wird die Ausgabe abgelehnt; siehe [Win32-DACL-API](https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-setsecurityinfo).

Solange eine Sperre gehalten wird, erfolgt keine Bereinigung. Abgeschlossene Ausgaben bleiben mindestens sieben Tage erhalten; abgelaufene, nicht gesperrte Verzeichnisse werden bei einem späteren temporären Öffnen bereinigt. Der Cache hält höchstens 256 Einträge und lehnt am Limit ausdrücklich ab; jede Suche ist auf 4.096 Einträge begrenzt. Die Bereinigung prüft private Berechtigungen, Marker und Namen und folgt keinen Links.

Lassen Sie den ursprünglichen Tab geöffnet. Ändert die zugeordnete App die temporäre Kopie (bis 64 MiB), können Sie aktualisieren, ignorieren oder exportieren. Das Aktualisieren erfordert Ihre Bestätigung und eine unveränderte Quelle.

Die Bereinigung beschränkt sich auf den von der Anwendung erstellten privaten Cache; sie durchsucht oder löscht keine Entpackverzeichnisse des Benutzers. Die Abnahme umfasst automatisches Ausblenden bei Erfolg, sichtbare Fenster bei Fehlern, Abbruch, erneute Passworteingabe, doppelte Dateinamen, Unicode und Sonderzeichen, Aufgabenzuordnung nach Schließen der Seite, Sicherheit temporärer Verzeichnisse und die Bereinigungsregel beim Beenden.

Die schreibgeschützte Zulassung von [Brotli/TAR.BR](brotli-streams.md) prüft Kandidaten ohne Header vor der Veröffentlichung von Zeilen vollständig, teilt das Lesekonto für Brotli/LZMA-Kandidaten, erhält den Vorrang starker Quellen und gültiger TAR/ZIP-Erkennung und stuft beschädigtes decodiertes TAR nie zu einem gewöhnlichen Stream herab.

[LHA/LZH](lha-containers.md)-Vorschläge erfordern vor Veröffentlichung die vollständige begrenzte Prüfung von Headern und Namen, auch bei einem leeren Archiv aus einem einzelnen Nullbyte. Schwache LHA-, Brotli- und LZMA-Vorschläge teilen ein Konto tatsächlich gelesener Daten. Starke gültige Container behalten Vorrang; eine vollständige LHA-Zulassung kann einen ungültigen rohen TAR-Marker eindeutig zuordnen. Passwort-, Teilarchiv- und Reparaturprofile sind nicht zugelassen.

[PMA](pma-streams.md) nutzt dasselbe gemeinsame Konto schwacher Prüfungen und die vollständige Metadatenzulassung mit exakt einem Nullterminator und optionaler begrenzter CP/M-Füllung. PM0/PM1/PM2-Inhalte der Stufe 0 werden unterstützt; unbekannte Methoden bleiben sichtbar, aber nicht unterstützt. Ein gefüllter leerer CP/M-Container erkennt PMA; ein nicht unterscheidbarer Ein-Byte-Nullterminator behält die frühere LZH-Auswahl bei. Erstellen, Passwort, Teile, Ändern und Reparieren sind nicht zugelassen.

Öffnen Sie einen Teil eines vollständigen ZIP- oder 7z-Satzes (ab .001) oder eines unterstützten PKZIP-Satzes (.z01 bis .zip). Wählen Sie unter „Mehr“ die Option „Teile verbinden oder neu aufteilen“. XDZip prüft alle Einträge und korrigiert PKZIP-Offsets. Komprimierte Daten und Verschlüsselung bleiben erhalten. Für RAR und CAB nutzen Sie nach Möglichkeit die Formatkonvertierung.

Bestätigen Sie die vorgeschlagene Endung, um ein lokales Archiv ohne Überschreiben umzubenennen und erneut zu öffnen. Mehrteilige, verschachtelte und uneindeutige Dateien sind ausgeschlossen. Typen und Risiken in der Speicheranalyse oder im Dateimenü vergleicht Namen und bis zu 512 Kopfbytes ohne Schreibzugriff. Bis zu 64 Dateien, 16 MiB Quelldaten und 128 Ergebnisse mit Hinweisen zuerst. Verschlüsselte oder unlesbare Inhalte bleiben ungeprüft. Keine Garantie für Integrität oder Sicherheit.

## Diagnose und Wiederaufnahme

Nach einem Öffnungsfehler zeigt die Liste nur sichere Lücken an. Das letzte Teilarchiv kann unbekannt sein. Eine erneute Prüfung öffnet die ursprüngliche Datei ohne Umbenennung. Die kopierte Diagnose enthält nur Code und Hinweise, keine Namen, Pfade oder Passwörter. Bei wenig Platz für Ausgabe und temporäre Dateien pausieren geeignete Vorgänge vor dem Schreiben. Platz schaffen und erneut prüfen, um fortzufahren. Bei unbekanntem Platz kann das Schreiben scheitern. Nicht pausierbare Schritte stoppen bei Platzmangel sicher. Falls angeboten, lassen sich nur offene Einträge erneut entpacken.
