<a name="xdzip-wim-msi-and-installer-format-sources-and-licenses"></a>

# Sources et licences des formats WIM, MSI et des programmes d’installation

[English](../../engineering/wim-msi-installer-format-sources.md) | [简体中文](../../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | Français | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

Cette page décrit les références techniques, les restrictions de licence et les exigences liées à la prise en charge des formats WIM, MSI et des programmes d’installation. Les références restent dans `build/toolchain/references` ou renvoient à des spécifications publiques ; aucune ne constitue une dépendance du produit.

<a name="xdzip-wim"></a>

## WIM

- Implémentation de référence : `ebiggers/wimlib`, commit `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- Le projet propose la licence GPLv3+ et, sous conditions, la licence LGPL-2.1+ pour sa bibliothèque. Le choix de LGPL suppose notamment que des dépendances tierces telles que `libntfs-3g` n’imposent pas les conditions GPL.

WIM et SWM sans compression, XPRESS/LZX par blocs de 32 Kio ou LZMS et ESD avec un ou plusieurs groupes solides LZMS. Le nom, l’architecture et la version peuvent être affichés. L’application de bureau affiche les images puis charge les dossiers de celle que vous choisissez. La recherche à la racine et la vérification utilisent un index paginé limité à 8 388 608 entrées. Les grands index nécessitent un espace temporaire privé.

**VHD, VHDX, GHO**

VHD/VHDX fixes, dynamiques et différentiels avec FAT, exFAT, NTFS (LZNT1) ou ext2, ext3 ou ext4 démonté proprement. Flux de secteurs GHO/GHS expérimentaux. Lecture des fichiers FAT et NTFS d’une ou plusieurs partitions Ghost 11.5.1 sans compression ou avec compression rapide ou élevée, y compris les volumes GHS. La lecture des enregistrements de fichiers NTFS non chiffrés est également possible pour la structure testée de Norton Ghost 2003.

Ouvrez `disk.gho` à côté de `disk001.ghs` ou `disk0001.ghs`. Les noms courts FAT utilisent GBK puis CP437 en cas d’échec. La colonne des attributs indique les détails de l’image. Utilisez `disk.parent.vhdx` ou indiquez dans `XDZIP_VHD_PARENT` le nom du fichier parent du même dossier. Sinon, XDZip cherche un identifiant unique parmi 1024 fichiers au maximum dans ce dossier. Même règle pour VHD, avec 1024 niveaux au maximum. La relecture du journal VHDX peut étendre uniquement la vue en mémoire. Le diagnostic permet de choisir un disque parent externe par chemin absolu. La recherche automatique reste locale et chaque identifiant est vérifié. Pour plusieurs niveaux, utilisez `XDZIP_VHD_PARENTS` dans l’ordre avec le séparateur de chemins du système. VHD et VHDX chargent les dossiers à la demande. Si un système de fichiers est endommagé, les autres partitions peuvent rester lisibles. Testez toute l’image.

Vous pouvez ouvrir une partie GHS ou SWM numérotée à côté de la première. Pour des parties renommées ou réparties entre plusieurs dossiers, indiquez tous les chemins absolus dans l’ordre dans `XDZIP_IMAGE_PARTS`, avec le séparateur de liste du système. Ouvrez le premier chemin. Les en-têtes et l’ordre sont vérifiés. Les attributs indiquent les étiquettes disponibles et le nombre de disques parents. Une entrée FAT ou NTFS endommagée peut afficher un avertissement sans bloquer les fichiers indépendants. Pour les fichiers Ghost NTFS pris en charge, tous les flux alloués sont vérifiés et seul le flux sans nom est extrait.

Le bon mot de passe permet de lire directement les enregistrements FAT et NTFS pris en charge de Ghost 11.5.1 et les volumes GHS, sans Ghost, WSL2 ni VHD intermédiaire.

Pour les autres variantes, utilisez une licence Ghost pour DOS et FreeDOS 1.3 depuis le diagnostic ou le script sous Linux ou Windows avec WSL2. Protégez le VHD non chiffré. À partir de 4 Gio au total, NTFS-3G est requis. Le disque temporaire avec sa réserve doit rester sous 2 Tio.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

Indiquez la capacité du disque ou de la partition en Mio avec `--size-mib`. Pour la deuxième partition au format NTFS, ajoutez `--partition 2 --partition-type ntfs`. Ajoutez les volumes dans l’ordre avec `--span`. Prévoyez un espace temporaire privé et un dossier de sortie fiable acceptant les liens physiques.

VHD, VHDX et GHO acceptent jusqu’à 8 388 608 entrées. L’index temporaire est limité à 4 Gio et chaque analyse lit au plus 8 Gio de métadonnées. NTFS lit la table principale par pages et limite la mémoire des enregistrements actifs. Une image complexe peut atteindre ces limites plus tôt. Les limites de sélection restent en vigueur. Les ressources WIM sont vérifiées par SHA-1. Sans montage ni écriture.

<a name="xdzip-compound-file-and-msi"></a>

## Compound File et MSI

- Microsoft [MS-CFB] est la principale spécification publique : https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . Elle publie des révisions PDF/DOCX et une déclaration de droits de propriété intellectuelle autorisant l’implémentation de la technologie décrite. Les licences de brevets restent régies par les programmes Microsoft applicables.
- Avant toute interprétation propre à MSI, un lecteur CFB doit gérer l’allocation des secteurs et FAT/DIFAT, le parcours de l’arbre rouge-noir des répertoires, l’allocation des mini-flux, les limites de taille des flux et la détection des cycles.

Un lecteur autonome des métadonnées CFB est techniquement réalisable et existe désormais dans la partie en lecture seule `xdzip-codec-cfb`. Il vérifie les en-têtes CFB 3.0/4.0, notamment les tailles de secteur de 512 et 4096 octets, les chaînes FAT/DIFAT, l’arbre des répertoires, l’allocation des mini-flux, les limites de taille des flux et les cycles avant d’exposer les lignes des stockages et des flux. La copie brute d’un flux n’est possible qu’après correspondance avec l’instantané immuable des métadonnées. Les tables MSI, cabinets incorporés, actions personnalisées et transformations restent hors contrat : aucun programme d’installation n’est exécuté, aucune action personnalisée n’est interprétée, aucun paquet n’est installé et aucune écriture en retour n’a lieu. Le suffixe `.msi` ne confère aucun droit d’exécution. Les échantillons et les preuves d’exécution sont automatisés dans les tests du codec et de l’environnement d’exécution.

<a name="xdzip-nsis-and-other-sfx"></a>

## NSIS et autres SFX

- Source de référence NSIS : `kichik/nsis`, commit `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- Son fichier `COPYRIGHT` indique zlib/libpng pour la majeure partie des sources et le compresseur zlib, la licence bzip2 pour le module bzip2 et la Common Public License 1.0 pour le module LZMA.
- Les fichiers NSIS sont des programmes d’installation exécutables, avec des scripts et des données incorporées. Un analyseur doit rester en dehors de l’exécution, borner les plages d’en-tête et de données, et distinguer les méthodes de compression du comportement d’installation.
- La source publique définit l’enregistrement fixe `firstheader` : `flags`, `0xDEADBEEF`, les mots de signature `NullsoftInstallSystem`, `length_of_header` et `length_of_all_following_data`. XDZip vérifie cet enregistrement et analyse les en-têtes et les entrées de fichiers pris en charge sans exécuter le code de démarrage PE.

XDZip lit les fichiers ordinaires des installateurs NSIS 3 Unicode standard. Store, Deflate, NSIS BZip2 et LZMA sont pris en charge, y compris en mode solide pour les trois dernières méthodes. Le lecteur vérifie l’étendue physique et le CRC de l’installateur s’il est présent. NSIS Deflate accepte les blocs non compressés avec ou sans `NLEN`. `$INSTDIR` correspond à la racine de l’archive. `$EXEDIR`, `$TEMP` et `$PLUGINSDIR` désignent des dossiers dans l’archive et ne sont jamais convertis en chemins système. Les chemins indéterminés reçoivent des noms numérotés sous `NSIS/entries`. Les instructions de fichier répétées restent des entrées distinctes. Les autres variantes peuvent afficher la ligne de métadonnées bornée `NSIS/firstheader`. L’extraction statique traite jusqu’à 64 Mio en entrée et 128 Mio de données décodées. Le code et les fichiers de l’installateur sont traités comme des données. Ouvrez l’installateur avec le sélecteur de fichiers ou la ligne de commande.

<a name="xdzip-admission-gates"></a>

## Conditions d’admission

1. Figer les révisions des sources et les empreintes des textes de licence avant d’utiliser un outil de référence.
2. Créer des échantillons complets et redistribuables pour chaque conteneur et méthode de compression admis ; un échantillon limité à l’en-tête est insuffisant.
3. Garder l’analyse de CFB/WIM/NSIS indépendante de Qt et des API d’installation, de montage, de registre ou d’exécution de scripts.
4. Ajouter des entrées à l’environnement d’exécution, à la CLI et au bureau seulement après réussite des tests portant sur l’identité physique exacte, les entrées en double, les limites des cycles, les limites cumulées d’entrée, de travail et de sortie, l’annulation, la modification de la source et les échecs terminaux.
5. Conserver les composants de référence GPL/LGPL/CPL dans build/toolchain, sauf si une décision distincte sur les dépendances et les licences modifie explicitement la politique du produit.
