<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# Quellen und Lizenzen für WIM, MSI und Installationsformate

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | Deutsch | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

Diese Seite beschreibt technische Referenzen, Lizenzbeschränkungen und Voraussetzungen für die Unterstützung von WIM, MSI und Installationsformaten. Referenzen bleiben in `build/toolchain/references` oder verweisen auf öffentliche Spezifikationen; keine davon ist eine Produktabhängigkeit.

<a name="xdzip-wim"></a>

## WIM

- Referenzimplementierung: `ebiggers/wimlib`, Commit `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- Das Repository bietet GPLv3+ für das Projekt und eine bedingte LGPL-2.1+-Option für den Bibliotheksteil. Die LGPL-Option setzt unter anderem voraus, dass Abhängigkeiten Dritter wie `libntfs-3g` keine GPL-Bedingungen erzwingen.

WIM und SWM ohne Komprimierung, mit XPRESS/LZX in 32-KiB-Blöcken oder LZMS sowie ESD mit einem oder mehreren soliden LZMS-Blockverbünden. Name, Architektur und Version können angezeigt werden. Die Desktop-App listet zuerst die Abbilder auf und lädt Verzeichnisse nach Auswahl. Suche ab der Wurzel und Prüfung verwenden einen seitenweisen Index für bis zu 8.388.608 Einträge. Große Indizes benötigen privaten temporären Speicher.

**VHD, VHDX, GHO**

Feste, dynamische und differenzierende VHD/VHDX mit FAT, exFAT, NTFS (LZNT1) oder sauber ausgehängtem ext2, ext3 oder ext4. Experimentelle GHO/GHS-Sektorströme. Liest FAT- und NTFS-Dateieinträge einer oder mehrerer Partitionen aus Ghost 11.5.1, unkomprimiert, schnell oder hoch komprimiert, einschließlich GHS-Teilen. Auch unverschlüsselte NTFS-Dateieinträge im getesteten Format von Norton Ghost 2003 werden unterstützt.

Öffnen Sie `disk.gho` neben `disk001.ghs` oder `disk0001.ghs`. FAT-Kurznamen verwenden GBK, ersatzweise CP437. Die Attributspalte zeigt Imagedetails. Verwenden Sie `disk.parent.vhdx` oder geben Sie mit `XDZIP_VHD_PARENT` einen Dateinamen im selben Ordner an. Sonst werden bis zu 1024 Dateien dort auf eine eindeutige übergeordnete ID geprüft. Auch für VHD gelten maximal 1024 Ebenen. Die VHDX-Protokollwiedergabe kann nur die Ansicht im Speicher erweitern. Die Diagnose erlaubt eine externe Basisdatei mit absolutem Pfad. Die automatische Suche bleibt lokal und jede ID wird geprüft. Für mehrere Ebenen dient `XDZIP_VHD_PARENTS` in Kettenreihenfolge mit dem Pfadlistentrenner des Systems. VHD und VHDX laden Ordner bei Bedarf. Bei einem defekten Dateisystem können andere Partitionen lesbar bleiben. Prüfen Sie das ganze Abbild.

Nummerierte GHS- und SWM-Teile lassen sich neben dem ersten Teil öffnen. Bei umbenannten oder verteilten Teilen tragen Sie alle absoluten Pfade der Reihe nach in `XDZIP_IMAGE_PARTS` ein. Verwenden Sie das Pfadlistentrennzeichen des Systems und öffnen Sie den ersten Pfad. Kopfzeilen und Reihenfolge werden erneut geprüft. Die Attribute zeigen verfügbare Volumenbezeichnungen und die Anzahl der übergeordneten Datenträger. Bei einzelnen beschädigten FAT- oder NTFS-Einträgen bleiben unabhängige Dateien lesbar. Für unterstützte Ghost-NTFS-Dateien werden alle belegten Datenströme geprüft und nur der unbenannte Strom extrahiert.

Mit dem richtigen Passwort lassen sich unterstützte FAT- und NTFS-Dateieinträge aus Ghost 11.5.1 und GHS-Teile direkt lesen. Ghost, WSL2 und eine temporäre VHD sind dafür nicht erforderlich.

Bei anderen Varianten können Sie unter Linux oder Windows mit WSL2 über die Diagnose oder das Skript eine lizenzierte DOS-Version von Ghost und FreeDOS 1.3 verwenden. Schützen Sie die unverschlüsselte VHD. Ab insgesamt 4 GiB ist NTFS-3G erforderlich. Das temporäre Laufwerk muss mit Reserve kleiner als 2 TiB sein.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

Geben Sie die Kapazität des Datenträgers oder der Partition in MiB mit `--size-mib` an. Für Partition 2 im NTFS-Format ergänzen Sie `--partition 2 --partition-type ntfs`. Geben Sie Folgeteile der Reihe nach mit `--span` an. Reservieren Sie privaten temporären Speicher und verwenden Sie einen vertrauenswürdigen Zielordner mit Unterstützung für Hardlinks.

VHD, VHDX und GHO unterstützen bis zu 8.388.608 Einträge. Der temporäre Index ist auf 4 GiB begrenzt, das Lesen von Metadaten auf 8 GiB pro Scan. NTFS liest die Masterdateitabelle seitenweise und begrenzt den Speicher für aktive Datensätze. Komplexe Abbilder können diese Grenzen früher erreichen. Auswahlgrenzen gelten weiterhin. WIM-Ressourcen werden mit SHA-1 geprüft. Kein Einhängen oder Zurückschreiben.

<a name="xdzip-compound-file-and-msi"></a>

## Compound File und MSI

- Microsoft [MS-CFB] ist die wichtigste öffentliche Spezifikation: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . Die Seite veröffentlicht PDF/DOCX-Fassungen und einen Hinweis zu geistigen Eigentumsrechten, der die Implementierung der beschriebenen Technologie erlaubt. Patentlizenzen unterliegen weiterhin den anwendbaren Microsoft-Programmen.
- Vor jeder MSI-spezifischen Interpretation muss ein CFB-Leser die Sektor- und FAT/DIFAT-Zuordnung, das Durchlaufen des Rot-Schwarz-Baums der Verzeichnisse, die Mini-Stream-Zuordnung, Grenzen für Stromgrößen und die Erkennung von Zyklen behandeln.

Ein eigenständiger CFB-Metadatenleser ist technisch möglich und als schreibgeschützter Teil `xdzip-codec-cfb` implementiert. Bevor er Speicher- und Stromzeilen bereitstellt, prüft er CFB-3.0/4.0-Header einschließlich der Sektorgrundlagen von 512 und 4096 Byte, FAT/DIFAT-Ketten, Verzeichnisbaum, Mini-Stream-Zuordnung, Stromgrößengrenzen und Zyklen. Das Kopieren roher Ströme ist nur nach Abgleich mit dem unveränderlichen Metadaten-Snapshot möglich. MSI-Tabellen, eingebettete Cabinets, benutzerdefinierte Aktionen und Transformationen bleiben außerhalb des Vertrags: Es werden weder Installationsprogramme ausgeführt noch benutzerdefinierte Aktionen interpretiert, Pakete installiert oder Änderungen zurückgeschrieben. Die Endung `.msi` verleiht keine Ausführungsberechtigung. Testdaten und Laufzeitnachweise sind in den Codec- und Laufzeittests automatisiert.

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS und andere SFX

- NSIS-Referenzquelle: `kichik/nsis`, Commit `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- Die Datei `COPYRIGHT` nennt zlib/libpng für den größten Teil des Quellcodes und den zlib-Kompressor, bzip2 für das bzip2-Modul und Common Public License 1.0 für das LZMA-Modul.
- NSIS-Dateien sind ausführbare Installationsprogramme mit Skripten und eingebetteten Nutzdaten. Ein Parser muss unterhalb der Ausführungsgrenze bleiben, Header- und Nutzdatenbereiche begrenzen und Kompressionsmethoden vom Verhalten des Installationsprogramms trennen.
- Die öffentliche Quelle definiert den festen Datensatz `firstheader`: `flags`, `0xDEADBEEF`, die Signaturwörter `NullsoftInstallSystem`, `length_of_header` und `length_of_all_following_data`. XDZip prüft diesen Datensatz und liest unterstützte Header und Dateieinträge, ohne den PE-Startcode auszuführen.

XDZip liest reguläre Dateien aus standardkonformen NSIS-3-Unicode-Installern. Unterstützt werden Store, Deflate, NSIS BZip2 und LZMA, einschließlich Solid-Archiven mit den letzten drei Verfahren. Geprüft werden der physische Bereich und eine vorhandene Installer-CRC. NSIS Deflate unterstützt unkomprimierte Blöcke mit und ohne `NLEN`. `$INSTDIR` entspricht dem Stammverzeichnis des Archivs. `$EXEDIR`, `$TEMP` und `$PLUGINSDIR` bleiben Ordnernamen im Archiv und werden nie in Systempfade aufgelöst. Nicht auflösbare Pfade erhalten nummerierte Namen unter `NSIS/entries`. Wiederholte Dateianweisungen bleiben getrennte Einträge. Andere Layouts können den begrenzten Metadateneintrag `NSIS/firstheader` anzeigen. Die statische Extraktion verarbeitet bis zu 64 MiB Eingabe und 128 MiB dekodierte Daten. Installercode und eingebettete Dateien werden als Daten behandelt. Verwenden Sie die Dateiauswahl oder die Befehlszeile.

<a name="xdzip-admission-gates"></a>

## Zulassungsvoraussetzungen

1. Quellrevisionen und Hashwerte der Lizenztexte vor Verwendung eines Referenzwerkzeugs festlegen.
2. Vollständige, weiterverteilbare Testdaten für jeden zugelassenen Container und jede Kompressionsmethode erstellen; ein Beispiel nur mit Header reicht nicht aus.
3. Die CFB/WIM/NSIS-Analyse unabhängig von Qt sowie von APIs für Installation, Einhängen, Registry oder Skriptausführung halten.
4. Laufzeit-, CLI- und Desktop-Einträge erst nach bestandenen Tests für genaue physische Identität, doppelte Einträge, Zyklusgrenzen, kumulative Eingabe-, Arbeits- und Ausgabegrenzen, Abbruch, Quelländerung und endgültiges Fehlschlagen hinzufügen.
5. GPL/LGPL/CPL-Referenzkomponenten in build/toolchain belassen, sofern nicht eine gesonderte Abhängigkeits- und Lizenzentscheidung die Produktrichtlinie ausdrücklich ändert.
