pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0
import "ArchiveFormats.js" as ArchiveFormats
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "createWindow"
    required property var controller
    signal submitting()
    property alias inputs: inputPanel.inputs
    property var conversionSources: []
    property bool volumes: false
    readonly property bool converting: conversionSources.length > 0
    readonly property bool batch: conversionSources.length > 1
    readonly property bool selection: converting && !conversionSources[0].intent.all
    readonly property bool sourcesReady: converting && conversionSources.every(item =>
        item.reader && item.reader.ready && item.reader.sessionId === item.intent.session &&
        !item.reader.busy && !item.reader.taskStarting)
    readonly property string conversionTitle: volumes ? qsTrId("volumes.title") : batch ? qsTrId("convert.tabs") :
        selection ? qsTrId("convert.selection") : qsTrId("convert.archive")

    function convertedName(title: string): string {
        const stem = nameStem(title);
        const base = stem !== title ? stem : title.lastIndexOf(".") > 0 ? title.slice(0, title.lastIndexOf(".")) : title;
        return (base || "archive") + formatExtension;
    }
    function configureVolumes() {
        if (visible || !controller.volumeName.length) return;
        configureConversion([controller], true);
        if (!converting || !visible) return;
        volumes = true;
        formatGroup.currentIndex = formatIndex(controller.volumeName.toLowerCase().endsWith(".7z") ? "7z" : "zip");
        fileName.text = controller.volumeName;
        volume.currentIndex = 0;
    }
    function configureConversion(readers: var, all: bool) {
        configureFrozen(readers, all, null);
    }
    function configureFrozen(readers: var, all: bool, frozen: var) {
        if (visible) { present(); return; }
        const groups = new Set();
        const sources = readers.map(reader => ({ reader, intent: frozen || reader.conversionSource(all) })).filter(item => {
            const key = item.intent.sourceGroup;
            if (!key) return true;
            if (groups.has(key)) return false;
            groups.add(key);
            return true;
        });
        if (!sources.length || sources.some(item => !item.intent.session)) {
            controller.reportConversionUnavailable();
            return;
        }
        const current = sources.find(item => item.reader === controller);
        configureTarget(current ? current.intent.folder : controller.defaultTargetDirectory());
        conversionSources = sources;
        const title = current ? current.intent.title : sources[0].intent.title;
        formatGroup.currentIndex = formatIndex(title.toLowerCase().endsWith(".zip") ? "7z" : "zip");
        fileName.text = convertedName(title);
    }
    function submitArchive(method: int) {
        const secret = supportsPasswordAndVolumes && usePassword.checked ? password.text : "";
        const params = { folder: target.text, level: levelValues[level.currentIndex], bytes: volumeBytes,
                         solid: sevenZip && solid.checked, headers: sevenZip && usePassword.checked && encryptHeader.checked };
        submitting();
        if (!converting) {
            controller.startCreation(inputs.map(item => item.path), params.folder, fileName.text.trim(), method,
                params.level, params.bytes, secret, params.solid, params.headers, exclusions.text, {}, sha256Manifest.checked);
        } else {
            const identity = controller.creationTargetCheck.identity;
            for (const item of conversionSources) {
                const intent = Object.assign({}, item.intent, { batch: batch, identity: identity, volumes: volumes });
                const name = batch ? convertedName(intent.title) : fileName.text.trim();
                item.reader.startCreation([], params.folder, name, method, params.level, params.bytes,
                    secret, params.solid, params.headers, "", intent);
            }
        }
        password.text = "";
    }
    readonly property real density: Theme.operationCreateDensity
    function unit(value: real): real {
        return value * density;
    }
    component OptionLabel: OperationFieldLabel {
        Layout.maximumWidth: root.optionLabelMaximumWidth
        alignCapHeight: true
        font.pixelSize: Theme.operationCreateBodySize
        color: Theme.text
    }
    component OptionSelect: OperationSelect {
        density: root.density
        alignCapHeight: true
    }
    clientWidth: Theme.operationCreateWidth
    requestedHeight: Math.min(Theme.operationCreateClientHeight, Screen.desktopAvailableHeight - 60,
        volumes ? Math.ceil(createBody.implicitHeight + createFooter.implicitHeight) : Theme.operationCreateClientHeight)
    title: root.converting ? root.conversionTitle : qsTrId("ui.fe189b616c1d")
    readonly property bool targetReady: Boolean(controller.creationTargetCheck.valid) && controller.creationTargetMatches(target.text)
    readonly property var formatChoices: ArchiveFormats.creationFormats
        .filter(choice => !choice.platforms || choice.platforms.includes(Qt.platform.os))
        .map(choice => choice.id === "zip-sfx"
            ? Object.assign({}, choice, {label: qsTrId("create.zipSfxFormat")})
            : choice)
    readonly property var selectedFormat: formatChoices[formatGroup.currentIndex] || formatChoices[0]
    readonly property string formatId: selectedFormat.id
    readonly property bool sevenZip: formatId === "7z"
    readonly property bool hasStoreMethod: selectedFormat.methodIds.indexOf(0) >= 0
    readonly property bool compressedOnly: !hasStoreMethod && selectedFormat.levels.indexOf(0) < 0
    readonly property var levelValues: hasStoreMethod ? [6, 1, 6, 9] : selectedFormat.levels
    readonly property int defaultLevelIndex: Math.max(0, levelValues.lastIndexOf(6))
    readonly property int compressedMethod: selectedFormat.methodIds.find(id => id !== 0) || 0
    readonly property bool supportsPasswordAndVolumes: selectedFormat.encryption.length > 0 && selectedFormat.volumes.length > 0
    readonly property string formatExtension: selectedFormat.suffix
    readonly property bool inputsValid: converting ? sourcesReady &&
        (selectedFormat.container !== "single-file" || conversionSources.every(item => item.intent.singleFile))
        : inputs.length > 0 && (selectedFormat.container !== "single-file" || (inputs.length === 1 && !inputs[0].directory))
    property bool managingPresets: false
    property string presetError: ""
    readonly property var presets: AppSettings.creationPresets
    readonly property var namingModes: ["manual", "source", "dated"]
    readonly property var volumeSizes: [0, 3000000, 4000000, 5000000, 10000000, 20000000, 25000000, 100000000, 300000000, 650000000, 700000000, 4000000000, 4700000000]
    readonly property bool rulesValid: !exclusions.text.length || controller.validCreationExclusions(exclusions.text)
    readonly property string presetLabel: presetName.text.trim()
    readonly property bool existingPreset: presets.some(p => p.label === presetLabel)
    readonly property string firstInput: inputs.length > 0 ? inputs[0].name : ""
    onFirstInputChanged: updateName()
    function updateName() {
        if (!naming || !fileName || naming.currentIndex <= 0) return;
        const source = firstInput || nameStem(qsTrId("ui.58ca935c9fbf"));
        const stem = firstInput && !inputs[0].directory && source.lastIndexOf(".") > 0
            ? source.slice(0, source.lastIndexOf(".")) : source;
        fileName.text = stem + (naming.currentIndex === 2 ? "-" + Qt.formatDate(new Date(), "yyyy-MM-dd") : "") + formatExtension;
    }
    function applyPreset(index: int) {
        const p = presets[index - 1];
        presetError = "";
        presetName.text = p ? p.label : "";
        const format = formatIndex(p ? p.formatId : "zip");
        const choice = formatChoices[format];
        if (!choice || (p && (!controller.validCreationExclusions(p.exclusions)
                || (p.encrypt && !choice.encryption.length)
                || (p.volumeBytes && !choice.volumes.length)
                || ((p.encryptHeaders || p.solid) && choice.id !== "7z")))) {
            presetError = qsTrId("create.unavailablePreset");
            presetChoice.currentIndex = 0;
            return;
        }
        password.text = "";
        formatGroup.currentIndex = format;
        level.currentIndex = p ? (p.level === 0 && hasStoreMethod ? 0 : levelValues.lastIndexOf(p.level)) : defaultLevelIndex;
        if (level.currentIndex < 0) level.currentIndex = defaultLevelIndex;
        const bytes = p && supportsPasswordAndVolumes ? p.volumeBytes : 0;
        const sizeIndex = volumeSizes.indexOf(bytes);
        volume.currentIndex = sizeIndex >= 0 ? sizeIndex : 13;
        volumeUnit.currentIndex = 2;
        if (sizeIndex < 0) {
            const units = [1, 1000, 1000000, 1000000000];
            let unit = 3;
            while (unit > 0 && bytes % units[unit] !== 0) --unit;
            volumeUnit.currentIndex = unit;
            volume.editText = String(bytes / units[unit]);
        }
        usePassword.checked = !!p && supportsPasswordAndVolumes && p.encrypt;
        encryptHeader.checked = !!p && sevenZip && usePassword.checked && p.encryptHeaders;
        solid.checked = !!p && sevenZip && p.solid;
        exclusions.text = p ? p.exclusions : "";
        naming.currentIndex = p ? namingModes.indexOf(p.naming) : 0;
        updateName();
    }
    function storePreset(remove: bool) {
        const options = remove ? {} : {
            formatId, level: hasStoreMethod && level.currentIndex === 0 ? 0 : levelValues[level.currentIndex],
            volumeBytes, encrypt: supportsPasswordAndVolumes && usePassword.checked,
            encryptHeaders: sevenZip && usePassword.checked && encryptHeader.checked,
            solid: sevenZip && solid.checked, naming: namingModes[naming.currentIndex],
            exclusions: exclusions.text.trim()
        };
        if (!AppSettings.setCreationPreset(presetLabel, options)) {
            presetError = qsTrId("create.presetFailure");
            return;
        }
        presetError = "";
        presetChoice.currentIndex = remove ? 0 : 1;
        presetName.text = remove ? "" : presetLabel;
        managingPresets = false;
    }
    function formatIndex(id: string): int {
        return formatChoices.findIndex(choice => choice.id === id);
    }
    function nameStem(name: string): string {
        const lower = name.toLowerCase();
        const choice = formatChoices.slice().sort((a, b) => b.suffix.length - a.suffix.length).find(item => lower.endsWith(item.suffix));
        return choice ? name.slice(0, -choice.suffix.length) : name;
    }
    readonly property bool validName: fileName.text.trim().toLowerCase().endsWith(formatExtension) && fileName.text.trim().length > formatExtension.length && !/[\\/:*?"<>|\x00-\x1f]/.test(fileName.text)
    readonly property real volumeBytes: {
        if (!supportsPasswordAndVolumes) return 0;
        if (volume.currentIndex !== 13)
            return volumeSizes[volume.currentIndex];
        if (!/^[0-9]+$/.test(volume.editText)) return -1;
        const bytes = Number(volume.editText) * [1, 1000, 1000000, 1000000000][volumeUnit.currentIndex];
        return Number.isSafeInteger(bytes) && bytes > 0 && bytes <= 25769803776 ? bytes : -1;
    }
    function passwordBytes(text: string): int {
        try { return unescape(encodeURIComponent(text)).length; } catch (_) { return -1; }
    }
    readonly property bool passwordValid: !supportsPasswordAndVolumes || !usePassword.checked || (passwordBytes(password.text) > 0 && passwordBytes(password.text) <= 128 && !/[\x00-\x1f\x7f-\x9f]/.test(password.text))
    readonly property bool optionsValid: volumeBytes >= 0 && passwordValid && rulesValid
    readonly property real minimumFormatWidth: Math.ceil(formatTextMetrics.advanceWidth) + formatGroup.leftPadding + formatGroup.rightPadding
    // The grid's own width changes while it rearranges its labels.
    readonly property real optionLabelMaximumWidth: Math.max(0, optionsContent.width - minimumFormatWidth - optionsGrid.columnSpacing)
    TextMetrics {
        id: formatTextMetrics
        text: "TAR.GZ"
        font.pixelSize: Theme.operationCreateBodySize
    }
    onClosing: { password.text = ""; controller.invalidateCreationTarget(); }
    onVisibleChanged: if (!visible) controller.invalidateCreationTarget()
    readonly property string inputSummary: inputPanel.inputSummary
    function configure() {
        configureTarget(controller.defaultTargetDirectory());
    }
    function configureTarget(initialTarget: string) {
        if (visible) {
            present();
            return;
        }
        volumes = false;
        conversionSources = [];
        controller.clearCreationError();
        controller.invalidateCreationTarget();
        inputs = [];
        sha256Manifest.checked = false;
        managingPresets = false;
        presetChoice.currentIndex = 0;
        applyPreset(0);
        fileName.text = qsTrId("ui.58ca935c9fbf");
        target.setPath(initialTarget);
        present();
        controller.checkCreationTarget(target.text);
    }
    function configureSelection(items: var, targetPath: string, name: string, seven: bool) {
        configureTarget(targetPath);
        inputs = items;
        target.setPath(targetPath);
        formatGroup.currentIndex = formatIndex(seven ? "7z" : "zip");
        fileName.text = name;
        controller.checkCreationTarget(target.text);
    }
    function addInputPaths(paths: var, directory: bool) {
        inputPanel.addInputPaths(paths, directory);
    }
    Connections {
        target: root
        function onActiveFocusItemChanged() {
            root.revealFocus(createScroll);
        }
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ScrollView {
            id: createScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: availableWidth
            clip: true
            ColumnLayout {
                id: createBody
                width: createScroll.availableWidth
                spacing: Theme.operationHeaderBodyGap
                OperationHeader {
                    Layout.fillWidth: true
                    source: Theme.dark ? "qrc:/xdzip/assets/dark/archive-add-large.png" : "qrc:/xdzip/assets/archive-add-large.png"
                    title: root.converting ? root.conversionTitle : qsTrId("ui.fe189b616c1d")
                    subtitle: root.volumes ? qsTrId("volumes.subtitle") : root.converting ? qsTrId("convert.subtitle") : qsTrId("ui.24d107333a04")
                }
                ColumnLayout {
                    objectName: "operationHeaderBody"
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.operationCreateContentInset
                    Layout.rightMargin: Theme.operationCreateContentInset
                    Layout.bottomMargin: 12
                    spacing: 10
                    Rectangle {
                        objectName: "conversionSummary"
                        visible: root.converting
                        Layout.fillWidth: true
                        implicitHeight: sourceDetails.implicitHeight + 2 * Theme.operationCreateCardInset
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: Theme.operationResultCardRadius
                        ColumnLayout {
                            id: sourceDetails
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: Theme.mainToolbarContentGap
                            RowLayout {
                                Layout.fillWidth: true
                                UiIcon {
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "archive.png"
                                    Layout.preferredWidth: Theme.mainViewIconSize
                                    Layout.preferredHeight: Theme.mainViewIconSize
                                }
                                OperationPathText {
                                    pathMode: !root.batch
                                    fullPath: root.converting && !root.batch && root.conversionSources[0].reader.sourcePath
                                        ? DiskPaths.toNativeSeparators(root.conversionSources[0].reader.sourcePath) : text
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    font.family: Theme.userDataFontFamily
                                    font.pixelSize: Theme.operationCreateBodySize
                                    font.bold: true
                                    elide: Text.ElideMiddle
                                    color: Theme.text
                                    text: root.batch ? qsTrId("convert.batchCount").arg(root.conversionSources.length) :
                                        root.converting ? root.conversionSources[0].intent.title : ""
                                }
                                CommandMenuTag {
                                    visible: root.selection
                                    text: root.selection ? qsTrId("convert.count").arg(root.conversionSources[0].intent.count) : ""
                                }
                            }
                            Text {
                                objectName: "conversionNotice"
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                color: Theme.textSecondary
                                font.pixelSize: Theme.operationCreateNoteSize
                                text: root.volumes ? qsTrId("volumes.notice") : qsTrId("convert.notice")
                            }
                        }
                    }
                    ArchiveInputPanel {
                        id: inputPanel
                        visible: !root.converting
                        objectName: "createInputPanel"
                        Layout.fillWidth: true
                        controller: root.controller
                        dialogOwner: root
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: destinationContent.implicitHeight + Theme.operationCreateCardInset * 2
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: 6
                        ColumnLayout {
                            id: destinationContent
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: 8
                            Text {
                                text: qsTrId("ui.0b7e2876922e")
                                font.pixelSize: Theme.operationCreateBodySize
                                font.bold: true
                                color: Theme.text
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.batch
                                wrapMode: Text.Wrap
                                textFormat: Text.PlainText
                                text: root.batch ? root.conversionSources.map(item => root.convertedName(item.intent.title)).join(", ") : ""
                                font.family: Theme.userDataFontFamily
                                color: Theme.text
                                font.pixelSize: Theme.operationCreateBodySize
                            }
                            OperationField {
                                id: fileName
                                visible: !root.batch
                                objectName: "createName"
                                onTextEdited: naming.currentIndex = 0
                                font.family: Theme.userDataFontFamily
                                Layout.fillWidth: true
                                density: root.density
                                implicitHeight: target.implicitHeight
                                leftPadding: target.textInset
                                Accessible.name: qsTrId("ui.0d568cd7b07d")
                                UiIcon {
                                    id: archiveIcon
                                    objectName: "createNameIcon"
                                    x: target.iconInset
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: root.unit(Theme.operationControlDestinationIconSize)
                                    height: width
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "archive.png"
                                    Accessible.ignored: true
                                }
                            }
                            OperationDestinationField {
                                id: target
                                objectName: "createDestinationField"
                                Layout.fillWidth: true
                                density: root.density
                                fieldObjectName: "createTarget"
                                fieldAccessibleName: qsTrId("ui.18e7649764bb")
                                changeButtonObjectName: "createChangeTarget"
                                onTextChanged: if (root.visible) root.controller.invalidateCreationTarget()
                                onEditingFinished: if (root.visible) root.controller.checkCreationTarget(text)
                                onChangeRequested: {
                                    const path = root.controller.chooseTarget(text, root);
                                    if (path) {
                                        setPath(path);
                                        root.controller.checkCreationTarget(text);
                                    }
                                }
                            }
                            InfoRow {
                                objectName: "createTargetStatus"
                                Layout.fillWidth: true
                                iconSource: root.targetReady ? "qrc:/xdzip/assets/success-large.png" : (Theme.dark ? "qrc:/xdzip/assets/info-dark.png" : "qrc:/xdzip/assets/info-light.png")
                                text: root.targetReady ? qsTrId("ui.059a6ea7ca12") : root.controller.creationTargetCheck.checking ? qsTrId("ui.2ae4afff62f1") : root.controller.creationTargetCheck.error || qsTrId("ui.cef0425c5413")
                                userData: !root.targetReady && !!root.controller.creationTargetCheck.error
                                labelSize: Theme.operationCreateNoteSize
                                iconSize: 19.2
                            }
                        }
                    }
                    Rectangle {
                        objectName: "createOptionsCard"
                        Layout.fillWidth: true
                        implicitHeight: optionsContent.implicitHeight + Theme.operationCreateCardInset * 2
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: 6
                        ColumnLayout {
                            id: optionsContent
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: 8
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: optionsGrid.columnSpacing
                                OperationFieldLabel {
                                    objectName: "createOptionsHeading"
                                    alignCapHeight: true
                                    text: root.volumes ? qsTrId("volumes.size") : qsTrId("ui.28c4470de92d")
                                    font.pixelSize: Theme.operationCreateBodySize
                                    font.bold: true
                                    color: Theme.text
                                    Layout.maximumWidth: root.converting ? optionsContent.width
                                        : Math.max(0, Math.min(optionsContent.width * 0.4, optionsContent.width
                                            - presetChoice.Layout.minimumWidth - managePresets.implicitWidth
                                            - 2 * optionsGrid.columnSpacing))
                                    wrapMode: Text.Wrap
                                }
                                OperationSelect {
                                    id: presetChoice
                                    alignCapHeight: true
                                    visible: !root.converting
                                    objectName: "createPreset"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: Math.min(optionsContent.width * 0.5,
                                        Math.ceil(UiFonts.measure(qsTrId("create.preset"), font, Theme.uiFontFamily))
                                            + leftPadding + rightPadding)
                                    density: root.density
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("create.preset")
                                    optionFonts: [""].concat(root.presets.map(() => Theme.userDataFontFamily))
                                    model: [qsTrId("create.preset")].concat(root.presets.map(p => p.label))
                                    onActivated: index => root.applyPreset(index)
                                }
                                OperationButton {
                                    id: managePresets
                                    objectName: "createManagePresets"
                                    visible: !root.converting
                                    text: root.managingPresets ? qsTrId("create.collapse") : qsTrId("create.manage")
                                    onClicked: root.managingPresets = !root.managingPresets
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 8
                                visible: root.managingPresets
                                OperationField {
                                    id: presetName
                                    alignCapHeight: true
                                    objectName: "createPresetName"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    density: root.density
                                    implicitHeight: formatGroup.implicitHeight
                                    maximumLength: 48
                                    placeholderText: qsTrId("create.presetName")
                                    Accessible.name: placeholderText
                                    onTextEdited: root.presetError = ""
                                }
                                OperationButton {
                                    objectName: "createDeletePreset"
                                    visible: root.existingPreset
                                    text: qsTrId("create.deletePreset")
                                    dangerous: true
                                    onClicked: root.storePreset(true)
                                }
                                OperationButton {
                                    objectName: "createSavePreset"
                                    text: root.existingPreset ? qsTrId("create.updatePreset") : qsTrId("create.savePreset")
                                    enabled: root.presetLabel.length > 0 && root.rulesValid && root.volumeBytes >= 0
                                    onClicked: root.storePreset(false)
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.managingPresets || root.presetError.length > 0
                                text: root.presetError || qsTrId("create.presetHint")
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.presetError ? Theme.menuDanger : Theme.textSecondary
                            }
                            GridLayout {
                                id: optionsGrid
                                Layout.fillWidth: true
                                columns: root.volumes ? 1 : 2
                                columnSpacing: 12
                                rowSpacing: 8
                                OptionLabel {
                                    objectName: "createFormatLabel"
                                    visible: !root.volumes
                                    text: qsTrId("ui.5e30948d6a8b")
                                }
                                OptionSelect {
                                    id: formatGroup
                                    objectName: "createFormat"
                                    visible: !root.volumes
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: root.minimumFormatWidth
                                    implicitHeight: Math.max(Theme.operationFormHeight(fieldLineHeight), managePresets.implicitHeight)
                                    Accessible.name: qsTrId("ui.5e30948d6a8b")
                                    textRole: "label"
                                    model: root.formatChoices
                                    onCurrentIndexChanged: {
                                        if (!fileName || currentIndex < 0 || currentIndex >= root.formatChoices.length) return;
                                        const stem = root.nameStem(fileName.text);
                                        fileName.text = stem + root.formatChoices[currentIndex].suffix;
                                        volume.currentIndex = 0;
                                        usePassword.checked = false;
                                        solid.checked = false;
                                        encryptHeader.checked = false;
                                        password.text = "";
                                        level.currentIndex = root.defaultLevelIndex;
                                    }

                                }
                                OptionLabel {
                                    objectName: "createLevelLabel"
                                    visible: !root.volumes
                                    text: qsTrId("ui.e7e4273dd4c8")
                                }
                                OptionSelect {
                                    id: level
                                    enabled: root.formatId !== "tar" && root.selectedFormat.levels.length > 1
                                    objectName: "createLevel"
                                    visible: !root.volumes
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    currentIndex: 2
                                    model: root.selectedFormat.levels.length === 1 && !root.hasStoreMethod ? [qsTrId("ui.114918a8e262")] : root.compressedOnly ? [qsTrId("ui.0ab258fe71f4"), qsTrId("ui.64209bb8c4df"), qsTrId("ui.bd60ad0e564e")] : [qsTrId("ui.114918a8e262"), qsTrId("ui.0ab258fe71f4"), qsTrId("ui.64209bb8c4df"), qsTrId("ui.bd60ad0e564e")]
                                }
                                OptionLabel {
                                    objectName: "createVolumeLabel"
                                    visible: !root.volumes
                                    text: qsTrId("ui.5473b9b24a75")
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    spacing: 8
                                    OptionSelect {
                                        id: volume
                                        enabled: root.supportsPasswordAndVolumes
                                        objectName: "createVolume"
                                        Accessible.name: root.volumes ? qsTrId("volumes.size") : qsTrId("ui.5473b9b24a75")
                                        Layout.fillWidth: true
                                        implicitHeight: formatGroup.implicitHeight
                                        model: [root.volumes ? qsTrId("volumes.join") : qsTrId("ui.13fa566b385e"), "3MB", "4MB", "5MB", "10MB", "20MB", "25MB (Gmail)", "100MB", "300MB", "650MB (CD)", "700MB (CD)", "4GB (FAT32)", "4.7GB (DVE)", qsTrId("ui.4eafa9e925b3")]
                                        editable: currentIndex === 13
                                        numericOnly: true
                                        // ComboBox copies the custom option label after the index changes.
                                        // A preset may already have filled in a numeric size by then.
                                        onCurrentIndexChanged: if (currentIndex === 13) Qt.callLater(function () {
                                            if (volume.currentIndex === 13 && volume.editText === volume.textAt(13))
                                                volume.editText = "";
                                        })
                                    }
                                    OptionSelect {
                                        id: volumeUnit
                                        objectName: "createVolumeUnit"
                                        visible: volume.currentIndex === 13
                                        Layout.preferredWidth: Math.max(74, widestOption + leftPadding + rightPadding)
                                        implicitHeight: formatGroup.implicitHeight
                                        currentIndex: 2
                                        model: [qsTrId("ui.b1c5e73e1471"), "KB", "MB", "GB"]
                                    }
                                }
                                OptionLabel {
                                    objectName: "createNamingLabel"
                                    visible: !root.converting
                                    text: qsTrId("create.naming")
                                }
                                OptionSelect {
                                    id: naming
                                    visible: !root.converting
                                    objectName: "createNaming"
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("create.naming")
                                    model: [qsTrId("create.manualName"), qsTrId("create.sourceName"), qsTrId("create.datedName")]
                                    onActivated: root.updateName()
                                }
                                OptionLabel {
                                    objectName: "createExclusionsLabel"
                                    visible: !root.converting
                                    text: qsTrId("create.exclude")
                                }
                                OperationField {
                                    id: exclusions
                                    density: root.density
                                    alignCapHeight: true
                                    visible: !root.converting
                                    objectName: "createExclusions"
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("create.exclude")
                                    placeholderText: "*.tmp; cache/; **/build/*.o"
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: exclusions.activeFocus || exclusions.text.length > 0 || root.managingPresets
                                text: root.rulesValid ? qsTrId("create.rulesHint") : qsTrId("create.invalidRules")
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.rulesValid ? Theme.textSecondary : Theme.menuDanger
                            }
                            Text {
                                Layout.fillWidth: true
                                objectName: "createProfileNote"
                                visible: !root.volumes
                                wrapMode: Text.Wrap
                                text: root.formatId === "zip-sfx" ? qsTrId("create.sfxProfile") : root.formatId === "udf" ? qsTrId("create.udfProfile") : root.formatId === "iso" ? qsTrId("create.isoProfile") : root.formatId === "tar" ? qsTrId("ui.a823dd053540") : root.formatId === "tar-gzip" ? qsTrId("ui.8de83aec57d2") : root.selectedFormat.container === "single-file" ? qsTrId("create.singleFileStream").arg(root.selectedFormat.label) : root.formatId === "zip-zstd" ? qsTrId("create.zipZstd") : root.compressedOnly ? qsTrId("create.compressionMethod").arg(root.selectedFormat.methods[0].toUpperCase()) : volume.currentIndex === 13 && root.volumeBytes < 0 ? qsTrId("ui.58e4aeca8ddc") : volume.currentIndex > 0 ? (root.sevenZip ? qsTrId("create.sevenZipVolumes") : qsTrId("ui.17f715707e84")) : root.sevenZip ? qsTrId("create.sevenZipMethod") : qsTrId("ui.13e4af7e4901")
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: Theme.textSecondary
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: sha256Manifest
                                objectName: "createSha256Manifest"
                                visible: !root.converting
                                text: qsTrId("hash.sidecar")
                                density: root.density
                                Accessible.name: text
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: usePassword
                                enabled: root.supportsPasswordAndVolumes
                                objectName: "createUsePassword"
                                visible: !root.volumes
                                text: qsTrId("ui.7673702e6ff6")
                                density: root.density
                                onCheckedChanged: if (!checked) { password.text = ""; encryptHeader.checked = false; }
                            }
                            OperationField {
                                id: password
                                objectName: "createPassword"
                                visible: !root.volumes
                                property string xdzipAccessiblePasswordLabel: qsTrId("ui.96d162db488e")
                                Layout.fillWidth: true
                                enabled: usePassword.checked
                                density: root.density
                                implicitHeight: formatGroup.implicitHeight
                                echoMode: TextInput.Password
                                placeholderText: qsTrId("ui.b1e4901deada")
                                Accessible.name: xdzipAccessiblePasswordLabel
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: !root.volumes
                                text: !root.supportsPasswordAndVolumes ? qsTrId("ui.f0af11af0bbb") : !root.passwordValid ? qsTrId("ui.cbf703a10c7b") : root.sevenZip ? qsTrId("create.sevenZipEncryption") : qsTrId("ui.511f8696a4f3")
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.passwordValid ? Theme.textSecondary : Theme.menuDanger
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: encryptHeader
                                objectName: "createEncryptHeader"
                                visible: root.sevenZip && !root.volumes
                                enabled: root.sevenZip && usePassword.checked
                                text: qsTrId("create.encryptHeader")
                                density: root.density
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: solid
                                objectName: "createSolid"
                                visible: root.sevenZip && !root.volumes
                                text: qsTrId("create.solid")
                                density: root.density
                            }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: root.controller.creationError.length > 0 || (root.converting && !root.sourcesReady && !root.controller.busy)
                        text: root.controller.creationError || qsTrId("convert.unavailable")
                        font.family: Theme.userDataFontFamily
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: Theme.menuDanger
                        font.pixelSize: Theme.operationCreateNoteSize
                    }
                }
            }
        }
        OperationFooter {
            id: createFooter
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "createCancel"
                text: qsTrId("common.cancel")
                onClicked: root.close()
            }
            OperationFooterButton {
                objectName: "startCreate"
                text: root.volumes ? (root.volumeBytes === 0 ? qsTrId("volumes.join") : qsTrId("volumes.split")) : root.converting ? qsTrId("convert.start") : qsTrId("ui.e185d04bcc5f")
                primary: true
                enabled: root.inputsValid && root.validName && root.targetReady && root.optionsValid && !root.controller.busy
                onClicked: {
                    const method = root.hasStoreMethod && (root.compressedMethod === 0 || level.currentIndex === 0) ? 0 : root.compressedMethod;
                    root.submitArchive(method);
                }
            }
        }
    }
}
