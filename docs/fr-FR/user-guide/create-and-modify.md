# Créer et modifier des archives

[English](../../user-guide/create-and-modify.md) | [简体中文](../../zh-CN/user-guide/create-and-modify.md) | [繁體中文](../../zh-TW/user-guide/create-and-modify.md) | [日本語](../../ja-JP/user-guide/create-and-modify.md) | [한국어](../../ko-KR/user-guide/create-and-modify.md) | Français | [Deutsch](../../de-DE/user-guide/create-and-modify.md) | [Español](../../es-ES/user-guide/create-and-modify.md) | [Português (Brasil)](../../pt-BR/user-guide/create-and-modify.md) | [Русский](../../ru-RU/user-guide/create-and-modify.md)

<a name="xdzip-create-an-archive"></a>

## Copier des fichiers et dossiers entre archives

Ouvrez les deux archives dans la même instance de XDZip. Copiez la sélection, passez à l’autre onglet ou fenêtre et collez dans le dossier cible. Vous pouvez aussi déposer la sélection sur un onglet ou sur la liste, un dossier ou l’arborescence d’une autre fenêtre. Vérifiez la destination et les conflits puis cliquez sur **Copier**. Les dossiers homonymes fusionnent. Pour les fichiers, choisissez de demander, ignorer, renommer ou remplacer. La source est préservée. Saisissez son mot de passe si nécessaire.

## Créer une archive

1. Ouvrez la fenêtre de création depuis la page d’accueil ou la commande **Créer**. Ajoutez les fichiers ou dossiers et vérifiez la liste des sources.
2. Choisissez le nom et la destination. Sélectionnez un format et l’un de ses réglages de compression. ZIP est couramment utilisé pour partager des fichiers. Consultez le [tableau des formats](../../../README.fr-FR.md#xdzip-format-support) pour connaître les options. Un flux à fichier unique tel que GZIP accepte un seul fichier ordinaire.
3. ZIP et 7z proposent le chiffrement et les volumes fractionnés lorsque les options choisies le permettent. Choisissez ISO pour obtenir une image disque de données ou le profil SFX Windows x64 pour un ZIP auto-extractible. Lancez l’opération et consultez le résultat pour savoir quels fichiers ont été enregistrés. [Mots de passe et volumes](passwords-and-volumes.md)
4. Si vous devez annuler ou réessayer, consultez d’abord le résultat. L’archive est écrite dans un emplacement temporaire avant que le résultat terminé soit publié.

<a name="xdzip-add-replace-or-move-files"></a>

## Convertir ou enregistrer une sélection

Dans **Plus**, choisissez **Convertir une archive** ou convertissez les archives de la fenêtre ensemble. Pour certains fichiers ou dossiers, utilisez **Enregistrer la sélection en archive** dans le menu contextuel. Choisissez la destination, le format et la compression. Redéfinissez le mot de passe et le découpage si nécessaire. Les originaux et les dossiers vides sont conservés. Les commentaires, les droits et la précision des dates peuvent être perdus.

## Profils et exclusions

Dans les options de compression, choisissez **Gérer**, entrez un nom et enregistrez le profil. Après redémarrage, vous pouvez le sélectionner, le modifier sous le même nom ou le supprimer. Il contient le format, le niveau, la taille des volumes, les options de chiffrement, la compression solide, la règle de nommage et les exclusions. Saisissez un nom ou utilisez celui du premier élément avec ou sans date. Ressaisissez le mot de passe à chaque fois. Les mots de passe, chemins sources, destinations et noms de sortie réels sont exclus du profil.

Séparez les règles par un point-virgule, par exemple `*.tmp; cache/; **/build/*.o`. Vérifiez le contenu de l’archive créée.

L’**aperçu** affiche les éléments inclus, les exclusions, les règles et les noms potentiellement sensibles. La vérification locale utilise seulement les noms. Excluez un élément pour relancer l’analyse ou restaurez-le dans la liste des exclusions. Vérifiez à nouveau après modification. En plus des règles manuelles, activez les fichiers `.gitignore` imbriqués ou indiquez un nom de fichier de règles dans chaque racine.

La compression séparée produit une archive par source. `{name}`, `{dir}`, `{date}`, `{time}` et `{n:03}` désignent le nom source, le dossier parent, la date, l’heure et un numéro sur trois chiffres. Enregistrez le modèle dans un préréglage et numérotez les doublons. L’annulation conserve les sorties terminées et la reprise les ignore. Pour ZIP et 7z, l’estimation dépend de la taille avant compression. Un nouveau découpage utilise le flux existant.

Vérifiez les fichiers, la destination, le format et le niveau. Les options avancées regroupent les volumes, les noms, les exclusions et le chiffrement. Sélectionnez un préréglage et saisissez un nouveau nom pour le renommer ou le copier. Vous pouvez modifier l’ordre et choisir un préréglage par défaut. Sa suppression rétablit celui intégré.

Recherchez un chemin ou ouvrez un dossier dans l’aperçu. Cochez plusieurs éléments à exclure ou restaurez-les depuis les exclusions manuelles. Modifiez la règle pour les autres exclusions. Pour les archives séparées, le nom de sortie distingue les sources. Le résultat indique les tailles, l’écart, le taux et la durée.

## Ajouter, remplacer ou déplacer des fichiers

Ouvrez une archive ZIP/ZIPX, 7z, LHA/LZH ou TAR (avec ou sans compression) compatible et accédez au dossier de destination dans l’archive. Déposez des fichiers ou dossiers locaux sur la liste ou la grille, puis vérifiez et confirmez l’ajout. Un chemin identique interrompt l’ajout et préserve l’archive d’origine. Pour déplacer une entrée existante, faites-la glisser vers un autre dossier de la même archive et confirmez. Faire glisser un élément hors de la fenêtre exporte une copie. [Glisser-déposer selon le système](../engineering/archive-transfers.md)

Avant l’ajout, vérifiez les chemins sources dans la liste des conflits de noms. Elle signale les noms déjà utilisés à destination, les doublons de la sélection et les chemins occupés par des dossiers. Retirez les éléments concernés ou renommez-les sur le disque avant de les sélectionner à nouveau. Une fois la source rétablie, cliquez sur « Revérifier ». Selon le format, deux noms peuvent ne différer que par la casse ou leur représentation Unicode.

La création et l’ajout omettent les fichiers `.DS_Store` et les dossiers `__MACOSX` et `_MACOSX`. La possibilité de modifier une archive dépend de son format, de son contenu et de sa source. La procédure habituelle ne permet pas de modifier les archives chiffrées, fractionnées ou indexées sur disque. Si la modification est indisponible, extrayez dans un nouveau dossier et créez une nouvelle archive. [Règles de modification et de glisser-déposer](../engineering/archive-transfers.md)

Ouvrez un jeu numéroté ZIP ou 7z complet et choisissez **Gérer les volumes** dans **Plus**. Ajoutez des fichiers à la racine et remplacez si nécessaire ceux de même nom. Pour supprimer des éléments, sélectionnez-les avant d’ouvrir la fenêtre. Vérifiez l’action et le nouveau nom puis choisissez **Enregistrer une copie**. Les jeux numérotés compatibles peuvent être modifiés dans une nouvelle copie sans toucher aux originaux.

<a name="xdzip-rename-or-delete-entries"></a>

## Renommer ou supprimer des entrées

Dans un dossier ordinaire d’une archive modifiable, faites un clic droit sur un fichier ou un dossier dans la liste ou la grille. Un clic droit sur un élément déjà sélectionné conserve la sélection. Un clic droit sur un autre élément ne sélectionne que celui-ci.

- Un clic droit dans un espace vide permet de créer un dossier ou un fichier texte vide. Sélectionnez plusieurs éléments pour prévisualiser un remplacement simple ou par expression régulière, un préfixe et un suffixe, une numérotation dans l’ordre affiché ou un changement de casse. Renommer un dossier actualise tous les chemins qu’il contient.
- **Supprimer** s’applique à un ou plusieurs éléments sélectionnés. Vérifiez le nom ou le nombre d’éléments avant de confirmer. La suppression d’un dossier supprime aussi tout son contenu. Si vous supprimez tous les éléments de la racine, l’archive reste disponible sous forme d’archive vide. Utilisez un suffixe TAR composé comme `.tar.xz` si l’archive vide risque de s’ouvrir comme un flux compressé autonome.

Vous pouvez renommer, supprimer, copier ou enregistrer sous un autre nom les résultats sélectionnés. [Règles de modification des archives](../engineering/archive-transfers.md)

## Gérer les fichiers

Dans **Plus**, ouvrez **Gérer les fichiers**. Inversez la sélection ou utilisez `*.txt`, `type:dir` ou `ext:jpg,png` dans la liste ou les résultats. Annulez et rétablissez avec Ctrl+Z et Ctrl+Y (Command+Z et Shift+Command+Z sous macOS).

Vérifiez les doublons par contenu et conservez au moins une copie par groupe selon la date ou le chemin. La synchronisation depuis le dossier conserve les fichiers propres à l’archive. Le miroir exige une confirmation de suppression. Les écarts entraînent une reconstruction complète.

Cet onglet conserve 10 étapes en mémoire. Annulation impossible au-delà de 128 MiB pour les deux versions, après modification externe ou effacement. Une nouvelle modification annule le rétablissement. Seuls les caches vérifiés inactifs de plus de 7 jours sont supprimés.

Avant la suppression, choisissez **Enregistrer une copie** pour conserver la sélection dans une nouvelle archive sans modifier l’original. Vous pouvez aussi exporter une copie avant de sauvegarder du texte ou d’appliquer des modifications externes. Vérifiez les conditions d’annulation dans la demande de confirmation. Le miroir détaille les suppressions, remplacements et ajouts. Vérifiez le nombre de tâches et d’entrées d’historique avant l’effacement. Fermez le menu pour annuler.

La barre d’état de l’onglet affiche brièvement le résultat et permet l’annulation si une entrée est disponible. Après un changement externe, traitez les modifications en attente avant de recharger ou reportez le rechargement. Si la création, l’extraction ou le renommage échoue et que la sélection reste valide, utilisez **Revoir les paramètres**. Ressaisissez le mot de passe et vérifiez la destination. Après une extraction partielle, relancez uniquement les éléments inachevés depuis les résultats.
