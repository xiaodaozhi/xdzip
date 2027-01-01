# Extraire tous les fichiers ou seulement la sélection

[English](../../user-guide/extract.md) | [简体中文](../../zh-CN/user-guide/extract.md) | [繁體中文](../../zh-TW/user-guide/extract.md) | [日本語](../../ja-JP/user-guide/extract.md) | [한국어](../../ko-KR/user-guide/extract.md) | Français | [Deutsch](../../de-DE/user-guide/extract.md) | [Español](../../es-ES/user-guide/extract.md) | [Português (Brasil)](../../pt-BR/user-guide/extract.md) | [Русский](../../ru-RU/user-guide/extract.md)

<a name="xdzip-from-the-archive-window"></a>

## Depuis la fenêtre de l’archive

1. Ouvrez l’archive. Le bouton principal de la barre d’outils extrait la sélection si elle existe, ou toute l’archive si aucun élément n’est sélectionné. La flèche à côté du bouton permet de choisir **Tout extraire** ou **Extraire la sélection**.
2. Vérifiez les éléments à extraire et choisissez une destination accessible en écriture. Vous pouvez activer la création d’un dossier portant le nom de l’archive si cette option est disponible.
3. Choisissez comment traiter les conflits. **Demander quoi faire** met l’opération en pause dans l’attente d’une décision. **Ignorer les fichiers existants** conserve le fichier existant. **Renommer et conserver les deux versions** enregistre un fichier distinct. **Écraser les fichiers existants** écrase le fichier existant si les conditions le permettent, après vérification.
4. Lancez l’extraction et consultez le résultat. En cas d’échec ou d’annulation, les fichiers extraits auparavant peuvent rester sur place. Consultez les détails pour savoir ce qu’il reste à traiter avant de réessayer. [Vérifications, tâches et résultats](checks-and-tasks.md)

Dans la fenêtre d’extraction, utilisez Gérer pour enregistrer, mettre à jour ou supprimer jusqu’à 24 préréglages. Incluez ou excluez des extensions et relancez l’aperçu après chaque changement. Les chemins, mots de passe et autorisations de capacité sont exclus. L’ouverture du dossier, la localisation du fichier, le son et la fermeture de l’onglet source non modifié exigent une sortie réussie sans fichier ignoré. Ces actions ne se déclenchent qu’une fois par lot.

Sans sélection, l’aperçu couvre toute l’archive. Vous pouvez choisir des fichiers et des dossiers, y compris les dossiers implicites. La limite après développement est de 100 000 entrées. Choisissez la destination et les règles, puis utilisez **Aperçu** pour consulter les chemins, les conflits et les éléments ignorés ou bloqués. L’aperçu ne crée aucun fichier ni dossier.

Excluez des extensions, remplacez uniquement les fichiers existants ou ajoutez uniquement les nouveaux. Retirez les premiers niveaux ou regroupez les fichiers dans un dossier. Les chemins devenus vides sont ignorés. Le regroupement omet les dossiers vides. L’estimation inclut les remplacements complets et exclut les frais du système de fichiers. Une valeur indisponible est indiquée comme inconnue. L’extraction revérifie la source, la destination et les conflits. Les modifications et vos choix peuvent changer les chemins finaux. Les règles personnalisées ne restaurent pas les liens. [Vérification préalable et limites](../engineering/extraction-preflight.md)

Les grandes archives ZIP indexées sur disque permettent d’extraire une sélection de fichiers ordinaires dans les limites de la tâche. Si l’archive entière dépasse la limite d’extraction, réduisez la sélection. Si la source est modifiée ou remplacée, rouvrez-la et refaites la sélection. [Limites des grandes archives](../engineering/large-index.md)

<a name="xdzip-from-the-file-manager"></a>

Dans la fenêtre d’extraction, choisissez **Aperçu** ou lancez l’extraction. Pour les ZIP et ZIP64 sans liens sélectionnés, une confirmation est nécessaire au-delà de 8 Gio par fichier ou 20 Gio au total. Vérifiez le plus gros fichier, le total et l’espace libre. Prévoyez de la place même pour les fichiers susceptibles d’être ignorés. Si l’espace est insuffisant ou inconnu, changez de destination. Revenez en arrière pour annuler.

La confirmation vaut une fois, pour 32 Gio par fichier et 64 Gio au total. Pour réessayer, rouvrez la fenêtre. Les autres formats, l’extraction rapide, la CLI, l’ouverture temporaire, la vérification et la conversion gardent les limites habituelles.
Choisissez un dossier usuel ou récent. Sélectionnez un dossier récent pour le retirer de l’historique. Le mode privé ne lit ni ne stocke les destinations récentes. Filtrez l’aperçu par résultat, excluez ou rétablissez des fichiers et modifiez les règles d’écriture et de conflit. L’aperçu par lots affiche seulement les totaux. Dans les détails, recherchez une cause ou un chemin, localisez les fichiers ou copiez les erreurs. Les filtres ne changent pas la portée de la nouvelle tentative.

## Depuis le gestionnaire de fichiers

Sous Windows 11, choisissez **Afficher plus d’options** pour accéder au menu classique. L’édition du Microsoft Store peut aussi afficher les actions dans le menu moderne. Sous Ubuntu, utilisez l’extension Nautilus. Sous macOS, activez l’extension Finder dans les réglages système ou utilisez le service Finder enregistré. Si le menu est indisponible, ouvrez l’archive dans xdzip et lancez l’extraction depuis sa fenêtre.

Depuis le gestionnaire de fichiers, vous pouvez extraire chaque archive dans son dossier actuel, créer un dossier distinct pour chacune, laisser xdzip déterminer le dossier ou choisir vous-même une destination. Le mode automatique évite d’ajouter un dossier parent uniquement si le résultat validé contient déjà exactement un dossier de premier niveau. Le traitement par lot affiche un résultat pour chaque archive et se poursuit après un échec individuel. L’annulation interrompt les opérations suivantes et demande l’arrêt de celle en cours. [Actions et réglages du gestionnaire de fichiers](../engineering/shell-actions.md)
