# Parcourir, sélectionner et prévisualiser des fichiers

[English](../../user-guide/browse.md) | [简体中文](../../zh-CN/user-guide/browse.md) | [繁體中文](../../zh-TW/user-guide/browse.md) | [日本語](../../ja-JP/user-guide/browse.md) | [한국어](../../ko-KR/user-guide/browse.md) | Français | [Deutsch](../../de-DE/user-guide/browse.md) | [Español](../../es-ES/user-guide/browse.md) | [Português (Brasil)](../../pt-BR/user-guide/browse.md) | [Русский](../../ru-RU/user-guide/browse.md)

1. Ouvrez une archive. Pour entrer dans un dossier, utilisez l’arborescence ou double-cliquez sur sa ligne. Le fil d’Ariane permet de remonter dans un dossier parent.
2. Saisissez une partie du nom de fichier et appuyez sur Entrée. La recherche couvre le dossier actuel et ses sous-dossiers. Choisissez le mode liste ou grille et un ordre de tri. Les dossiers restent avant les fichiers dans les deux sens de tri.
3. Sélectionnez les entrées à l’aide des cases à cocher ou des touches de sélection de votre système. **Tout sélectionner** s’applique à la recherche en cours et inclut les lignes qui ne sont pas affichées. Vérifiez le nombre d’éléments sélectionnés avant d’extraire.
4. Lorsque les propriétés sont visibles, sélectionnez un seul fichier pour afficher son aperçu. Survolez l’aperçu et cliquez sur l’icône de rechargement en haut à droite pour l’actualiser. Si vous sélectionnez plusieurs éléments, la fiche l’indique. Le texte doit être en UTF-8 ou UTF-16 avec BOM et ne peut pas dépasser 256 KiB. Les images ont leurs propres limites de taille. Seul un sous-ensemble des SVG statiques est pris en charge. HEIC/HEIF est disponible sous macOS. Si l’aperçu est indisponible, vous pouvez extraire le fichier si son entrée le permet. [Formats et limites de l’aperçu](../engineering/content-preview.md)

Dans les propriétés des fichiers TTF et OTF, modifiez le texte et la taille de l’exemple. Les cases barrées signalent les glyphes manquants. « Détails du média » affiche les données disponibles par piste, notamment la durée, les codecs, la résolution, la cadence, la fréquence et les canaux, sans lecture.

Double-cliquez sur un fichier, appuyez sur Entrée ou choisissez **Ouvrir** dans son menu. Les textes, images et PDF pris en charge s’ouvrent par défaut dans les outils intégrés. Dans **Paramètres / Général**, choisissez séparément le mode d’ouverture du texte, des images et des PDF. Les trois fenêtres proposent **Exporter** et **Autres actions / Ouvrir avec l’application associée**. L’application associée reçoit une copie temporaire de l’entrée enregistrée. **Enregistrer** dans l’éditeur intégré remplace l’entrée dans l’archive. Les textes dépassant 16 Mio ou appartenant à une archive en lecture seule peuvent être consultés et exportés. [Ouverture temporaire](../engineering/archive-opening.md)

Dans l’éditeur intégré, Ctrl+G atteint une ligne. La barre inférieure indique ligne, colonne, encodage et fin de ligne. **Plus** permet de régler le retour à la ligne, la coloration syntaxique et de formater le JSON. Activez `.*` pour les expressions régulières. En remplacement, `$1` reprend le premier groupe et `$$` insère un dollar.

Dans le menu Plus, recherchez `12:34:56` ou `2026-03-21 12:34:56` pour atteindre la première occurrence puis revenir à la position précédente. Séparez jusqu’à huit mots de 64 caractères par des points-virgules. Appliquez un champ vide pour effacer. La vue hexadécimale recherche `50 4B` entre les pages et accepte les positions à partir de zéro comme `16` ou `0x10`. Sélectionnez un à huit octets pour les entiers non signés LE et BE. La copie conserve l’ordre.

Si le texte est illisible, rouvrez-le avec un autre encodage avant de le modifier. Choisissez l’encodage de sortie et vérifiez les modifications. La vue hexadécimale affiche les octets enregistrés. En cas de perte, choisissez UTF-8. Le menu contextuel donne aussi accès aux octets des fichiers non pris en charge.

Cliquez sur un numéro de ligne pour surligner la ligne logique entière, y compris les parties renvoyées à la ligne. Cliquez à nouveau pour retirer le surlignage. Plusieurs lignes peuvent être marquées, y compris dans les fichiers en lecture seule. Les lignes surlignées restent visibles avec les résultats de recherche et le marquage est effacé à la fermeture de la fenêtre de l’éditeur.

Pour choisir le mode d’ouverture pour cette fois, faites un clic droit et choisissez **Ouvrir avec / Ouvrir avec l’outil intégré** ou **Ouvrir avec / Ouvrir avec l’application associée**.

Les archives s’ouvrent par défaut dans des onglets. Un réglage permet de les ouvrir dans des fenêtres distinctes. Un ZIP/ZIP64 ordinaire sous forme de fichier unique peut indexer jusqu’à un million d’enregistrements physiques. Les grands index chargent les lignes à la demande. Vous pouvez vérifier intégralement un ZIP indexé sur disque et extraire les fichiers ordinaires sélectionnés dans les limites de la tâche. La modification reste indisponible. [Limites des grandes archives](../engineering/large-index.md)

Dans la visionneuse, Alt+Left ou Alt+Right passe au fichier du même type dans l’ordre de la liste actuelle. Enregistrez d’abord les modifications. Le menu Plus permet de mémoriser le curseur, la position et le retour à la ligne, de désactiver cette option et d’effacer l’historique. L’enregistrement est désactivé par défaut et en mode privé. Si la source change, la lecture reprend au début. Les résultats de recherche sont prioritaires.

Dans les aperçus d’images, PDF et documents, utilisez Ctrl++ et Ctrl+- pour le zoom, Ctrl+1 pour la taille réelle, Ctrl+2 pour ajuster à la largeur et Ctrl+0 pour réinitialiser. Le texte se réorganise et les limites de rendu PDF restent en vigueur.

Après une modification externe, la mise à jour exige que seule la copie temporaire ait changé et que l’original soit accessible en écriture. Si l’original a changé, exportez la copie ailleurs.

## Aperçu des documents

Dans les paramètres généraux, **Ouvrir les PDF** permet de choisir le lecteur intégré ou l’application du système. La mise à niveau reprend le choix des fichiers texte, puis les deux réglages sont indépendants. Utilisez la barre inférieure pour changer de page, zoomer, pivoter ou actualiser. Le menu de la barre de titre propose une page à la fois, la lecture continue ou le texte brut. La recherche prend en charge la casse, les mots entiers et les expressions régulières. Les PDF sont en lecture seule.

La visionneuse intégrée permet de parcourir les pages PDF statiques, de zoomer, de pivoter et de rechercher du texte. Les scans sans couche de texte ne permettent pas la recherche. Les actions et scripts PDF ne sont pas exécutés. L’export conserve le fichier original.

Dans l’éditeur, ouvrez l’aperçu pour parcourir les titres Markdown, filtrer des données CSV ou TSV et développer des nœuds JSON ou XML avec copie du chemin. Revenez au texte source pour modifier le brouillon. Les images Markdown exigent des chemins relatifs dans la même archive.

## Recherche et filtres rapides

Cliquez sur la flèche près de la loupe pour choisir un filtre ou **Ajouter un critère**. Modifiez la valeur sélectionnée et appuyez sur Entrée. Vous pouvez enregistrer 12 filtres appliqués en local. Pour en supprimer un, appliquez-le et choisissez **Supprimer ce filtre**.

La recherche ignore la casse et porte sur les chemins du dossier courant et de ses descendants. `*` représente une suite quelconque et `?` un caractère. Un motif contenant `/` compare le chemin entier. Séparez les critères par des espaces, mettez les expressions entre guillemets et utilisez `-` pour exclure. `literal:` recherche le texte littéral.

```text
ext:jpg,png size:>=1M -draft
*.txt date:2025-01-01..2025-12-31
type:file encrypted:yes -warning:yes
method:store size:1K..10M
```

Indiquez une taille entière en octets ou en unités binaires `K`, `M`, `G`. Les dates utilisent le jour affiché. Les bornes sont incluses. Une valeur inconnue ne satisfait pas le critère correspondant. `method:store` sélectionne la méthode effective 0.

Faites un clic droit et choisissez **Ouvrir le dossier parent**. **Retour aux résultats** rétablit la recherche, le tri et la sélection exacte même en cas de doublons. Sans sélection, l’extraction rapide et **Extraire les résultats** ne traitent que les fichiers correspondants. Un dossier trouvé n’ajoute pas son contenu.

Une pause dans la saisie filtre les noms. Entrée lance la recherche immédiatement. Les critères actifs figurent en haut du menu de la loupe. Cliquez sur un critère pour modifier son texte ou sur la fermeture adjacente pour le retirer.

Dans le menu de recherche, **Recherche en texte intégral** combine texte sensible à la casse et filtres. Choisissez le dossier courant, les onglets ouverts, les archives directement dans un dossier ou la sélection, puis la profondeur. La casse est respectée par défaut. Les mots entiers et les expressions régulières sont disponibles. Pendant la recherche, développez le nombre de résultats puis double-cliquez sur un extrait. Au retour, les filtres et la position sont conservés dans l’onglet. Sans texte, seuls les attributs sont examinés. **Exporter la liste** relance la recherche. Sélectionnez source, chemins, taille et SHA-256 et enregistrez en CSV, JSON, TXT ou HTML sous un nouveau nom.

## Parcourir les archives imbriquées

Dans **Paramètres / Général**, choisissez le mode d’ouverture des archives imbriquées. Le clic droit permet un choix ponctuel. Par défaut, vous restez dans l’onglet actuel. **Ouvrir avec xdzip** ouvre une copie vérifiée selon vos préférences d’onglets ou de fenêtres. L’application associée dépend du système et peut être xdzip.

Utilisez le fil d’Ariane pour revenir en arrière ou Alt+Up (Command+Up sur macOS) pour remonter d’un niveau. Pour modifier dans cet onglet, tous les niveaux doivent être modifiables et chaque archive interne doit rester dans la limite de 64 Mio avant et après modification. Après vérification de chaque niveau, XDZip remplace le fichier externe et revient au dossier externe.

Gardez l’onglet initial ouvert. Si l’application associée modifie la copie temporaire (64 Mio maximum), vous pouvez mettre à jour, ignorer ou exporter. La mise à jour exige votre confirmation et une source inchangée.

## Parcourir des images et lire des CBZ

Ouvrez une image dans la visionneuse intégrée. L’ordre naturel (2 avant 10) couvre le dossier ou tout le CBZ. Tournez les pages avec les touches gauche et droite ou la molette, zoomez avec Ctrl et la molette en page simple. Début/Fin permettent de sauter aux extrémités. Espace lance ou arrête le diaporama de 4 secondes par page. F11 active le plein écran et Échap le ferme. Affichez les miniatures en bas. Dans **Plus / Mode de lecture**, choisissez une page, le défilement continu, deux pages ou la lecture de droite à gauche.

Le menu Plus permet le miroir horizontal, la lecture EXIF JPEG et la comparaison. L’image de gauche reste fixe pendant la navigation à droite. Le zoom est lié et l’export conserve l’original. Activez la progression CBZ en mode lecture. Ouvrir la première page restaure la page, le zoom, la disposition et le sens. Désactiver l’historique suspend l’enregistrement. Le vider efface aussi la progression.

## Afficher le commentaire de l’archive

Ouvrez une archive ZIP ou RAR, puis choisissez **Plus / Voir le commentaire de l’archive** dans la barre d’outils. Vous pouvez sélectionner et copier le texte. Pour un ZIP, ZIP64 ou ZIPX ordinaire accessible en écriture, modifiez le texte puis choisissez **Enregistrer**. Videz le texte puis enregistrez pour supprimer le commentaire. La limite est de 65 535 octets en UTF-8. Les ZIP fractionnés, autoextractibles, chiffrés ou indexés sur disque, les paquets signés ou dérivés et les commentaires RAR sont en lecture seule.

## Analyse de l’espace

Choisissez **Plus / Analyse de l’espace**. La carte regroupe les tailles initiales connues par dossier parent direct ou par extension. Une tuile mène au plus gros fichier du groupe, une ligne au fichier indiqué. Exportez le rapport en JSON. Le gain est faible si la taille compressée atteint 90 % de la taille initiale. Une même taille non nulle et un même CRC32 déclaré indiquent des doublons possibles. Deux exemples par groupe sont affichés. Comparez les contenus avant toute suppression.

## Comparer les fichiers

Dans **Plus / Comparer les fichiers**, choisissez une archive ou un dossier de référence. L’archive ouverte est la version actuelle. Les chemins relatifs identiques sont associés dans leur ordre d’apparition. La comparaison rapide détecte les écarts de taille ou de sommes de contrôle comparables. Une même somme ou une différence de date ne suffit pas à vérifier le contenu. Utilisez **Comparer le contenu** puis sélectionnez un fichier modifié pour voir les différences de texte disponibles. Choisissez les ajouts et modifications, le filtre actif ou les cases cochées, conservées lors du filtrage. Vérifiez le nombre avant d’extraire, de copier vers un onglet, de mettre à jour la référence, de créer une archive ou d’exporter le rapport JSON. Seuls les ajouts et modifications sont écrits.

## Double volet et navigation

Ouvrez une archive et activez le double volet à côté de Liste et Grille, ou appuyez sur Ctrl+Shift+D. Un seul volet est affiché par défaut. À droite apparaît l’emplacement d’un autre onglet ou le dossier de l’archive. Chaque barre d’adresse ouvre une archive, un dossier local ou la position d’un onglet. Parcourez indépendamment les archives imbriquées ou deux dossiers d’une même archive. Faites glisser la séparation pour ajuster la largeur. Une fenêtre étroite revient temporairement au volet unique. À la racine de l’archive externe, cliquez sur le bouton de remontée pour afficher le dossier local qui la contient dans le même volet.

Le retour au dossier rétablit la position et la sélection valide. Dans la liste ou la grille, tapez un préfixe ou répétez une lettre pour parcourir les résultats. Cliquez sur le nombre sélectionné pour les revoir, faites un clic droit dans le vide pour désélectionner et survolez les noms abrégés pour les lire.

Ctrl+L modifie le chemin actif, Tab le complète, Entrée ouvre et Échap annule. Utilisez un chemin depuis la racine de l’archive ou un chemin système absolu. Un clic droit copie le chemin ou un parent. Le volet actif est marqué et le bouton de dossier rejoint la destination du transfert.

Un clic droit épingle un onglet dans la fenêtre. Fermer les autres onglets ou ceux de droite conserve les onglets épinglés. Ctrl+Shift+A recherche un onglet et Entrée ouvre le premier résultat.

Dans un volet local, double-cliquez sur un élément ou appuyez sur Entrée. Les dossiers et les fichiers dont l’extension d’archive est reconnue s’ouvrent dans le volet actif. Les autres fichiers s’ouvrent dans l’application associée par le système.

Utilisez les boutons de direction, faites glisser la sélection ou appuyez sur F5. Vérifiez la cible avant de confirmer. Les originaux sont conservés. Un conflit de noms arrête la copie locale et conserve les fichiers déjà copiés. La copie directe dans la même archive est désactivée. La comparaison inclut les sous-dossiers des deux emplacements affichés. Avec deux dossiers locaux, vous pouvez filtrer et exporter le rapport.

Dans **Plus**, ouvrez la navigation et les signets. Alt+Gauche et Alt+Droite parcourent les dossiers et recherches. Enregistrez même les emplacements imbriqués et renommez ou supprimez les signets dans le menu. Ctrl+Maj+T rouvre un onglet. La restauration facultative au démarrage nécessite l’historique. Aucun mot de passe n’est enregistré.

Faites glisser les en-têtes ou les bords pour régler l’ordre et la largeur. Le menu contextuel masque les colonnes ou rétablit la disposition. Un clic droit ou Entrée sur un chemin en lecture seule permet de le copier en entier ou d’ouvrir le dossier local disponible.

## Empreintes et listes

Choisissez Empreintes sur la page d’accueil pour les fichiers locaux. Faites un clic droit sur la sélection ou passez par le menu Plus pour toute l’archive. Choisissez un algorithme, puis copiez une empreinte ou enregistrez une liste. La vérification part du dossier de la liste ou de la racine de l’archive. La création peut produire une liste SHA-256 par ensemble de volumes.

## Archives récentes et barre d’état

Dans la liste des archives récentes, l’étoile ajoute un favori et l’épingle fixe une archive en haut. Les archives épinglées précèdent les favoris. Chaque groupe est classé par date d’ouverture décroissante. Activez **Mémoriser le dernier dossier** dans **Paramètres / Confidentialité**. Si le dossier a disparu, l’archive s’ouvre à la racine. Les archives imbriquées ne modifient pas le dossier mémorisé pour l’archive externe.

La barre d’état indique le nombre et la taille des éléments sélectionnés, le nombre d’éléments de la liste, le pourcentage de la taille initiale après compression, la taille compressée et l’espace libre sur le volume de l’archive externe à l’ouverture. Survolez les valeurs pour plus de détails. Si une taille manque ou si la taille initiale est nulle, le pourcentage est inconnu.
