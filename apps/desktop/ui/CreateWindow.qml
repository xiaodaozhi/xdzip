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
    property string submittedTask: ""
    function correct() {
        submittedTask = "";
        password.clear();
        review.invalidate();
        controller.clearCreationError();
        controller.invalidateCreationTarget();
        present();
        controller.checkCreationTarget(target.text);
        revealInvalidOption();
    }
    property bool shellMode: false
    readonly property bool creatingBatch: review.running
    property date namingTime: new Date()
    readonly property bool separate: !converting && review.separate
    readonly property bool templated: !converting && naming.currentIndex === 3
    readonly property var names: (templated || separate)
        ? controller.creationNames(inputs, templated ? templateField.text : naming.currentIndex === 2 ? "{name}-{date}" : "{name}", formatExtension, separate, namingTime)
        : [fileName.text.trim()]
    readonly property var planOptions: ({
        paths: inputs.map(item => item.path), names, separate, target: target.text,
        manual: exclusions.text, volume: volumeBytes, format: formatId
    })
    readonly property real splitSize: volumes ? Number(controller.archiveStatistics.streamBytes || 0)
        : review.report.outputs ? Math.max(...review.report.outputs.map(item => item.size))
        : inputs.length && inputs.every(item => item.known && !item.directory)
          ? (separate ? inputs.reduce((n,item) => Math.max(n,Number(item.sizeBytes)),0)
                      : inputs.reduce((n,item) => n + Number(item.sizeBytes),0)) : 0
    readonly property real parts: volumeBytes > 0 && splitSize > 0 ? Math.ceil(splitSize / volumeBytes) : 0
    readonly property bool needsReview: !converting && (separate || templated || review.requiredReview)
    readonly property bool previewNeeded: needsReview && !review.report.outputs
    function revealReview() {
        const flick = createScroll.contentItem as Flickable;
        if (!flick || !review || !review.visible) return;
        const top = review.mapToItem(flick.contentItem,0,0).y;
        flick.contentY = Math.max(0, Math.min(top - Theme.operationCreateCardInset, flick.contentHeight - flick.height));
    }
    readonly property bool smartAvailable: formatId === "zip" && level.currentIndex > 0 && !converting
    // Policy identifier understood by Rust. The ZIP writer chooses Store or Deflate.
    readonly property int creationMethod: smartAvailable && smart.checked ? 65534
        : hasStoreMethod && (compressedMethod === 0 || level.currentIndex === 0) ? 0 : compressedMethod
    function runItem(index: int) {
        const method = creationMethod;
        const policy = review.report.outputs ? review.report.outputs[index].policy : {};
        controller.startCreation(separate ? [inputs[index].path] : inputs.map(item => item.path),
            target.text, names[index], method, levelValues[level.currentIndex], volumeBytes,
            supportsPasswordAndVolumes && usePassword.checked ? password.text : "", sevenZip && solid.checked,
            sevenZip && usePassword.checked && encryptHeader.checked, exclusions.text, {}, sha256Manifest.checked,
            separate ? Object.assign({},policy,{batch:true}) : policy);
    }
    property alias inputs: inputPanel.inputs
    property var conversionSources: []
    property bool volumes: false
    property var volumeSelection: ({})
    readonly property real originalVolumeBytes: volumes ? Number(controller.archiveStatistics.volumeEditBytes || 0) : 0
    readonly property int volumeEdit: originalVolumeBytes > 0 ? Math.max(0, volumeAction.currentIndex) : 0
    readonly property bool addingVolumes: volumeEdit === 1 || volumeEdit === 2
    readonly property string volumeCopy: nameStem(controller.volumeName) + " (2)" + formatExtension
    onVolumeEditChanged: {
        if (!volumes || !fileName) return;
        if (volumeEdit && fileName.text === controller.volumeName) fileName.text = volumeCopy;
        else if (!volumeEdit && fileName.text === volumeCopy) fileName.text = controller.volumeName;
    }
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
        // Freeze the selection before opening the window starts target validation.
        const selected = controller.searchActive ? ({}) : controller.conversionSource(false);
        configureConversion([controller], true);
        if (!converting || !visible) return;
        volumeSelection = selected;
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
        initializeTarget(current ? current.intent.folder : controller.defaultTargetDirectory(), false);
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
            runItem(0);
        } else {
            const identity = controller.creationTargetCheck.identity;
            for (const item of conversionSources) {
                const source = volumeEdit === 3 ? volumeSelection : item.intent;
                const intent = Object.assign({}, source, { batch: batch, identity: identity, volumes: volumes, volumeEdit: volumeEdit });
                const name = batch ? convertedName(intent.title) : fileName.text.trim();
                item.reader.startCreation(addingVolumes ? inputPanel.inputPaths : [], params.folder, name, method, params.level, params.bytes,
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
        alignCapHeight: true
    }
    clientWidth: Theme.operationCreateWidth
    requestedHeight: Math.min(Theme.operationCreateClientHeight, root.screenAvailableHeight - 60,
        volumes || (!advanced && !review.visible) ? Math.ceil(createBody.implicitHeight + createFooter.implicitHeight) : Theme.operationCreateClientHeight)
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
        (!addingVolumes || inputs.length > 0) && (volumeEdit !== 3 || !!volumeSelection.session) &&
        (selectedFormat.container !== "single-file" || conversionSources.every(item => item.intent.singleFile))
        : inputs.length > 0 && (selectedFormat.container !== "single-file" || ((separate || inputs.length === 1) && inputs.every(item => !item.directory)))
    property bool managingPresets: false
    property bool expanded: false
    readonly property bool advanced: expanded || converting
    readonly property string selectedPreset: presets[presetChoice.currentIndex - 1]?.label || ""
    readonly property string activeRules: [
        volumeBytes > 0 ? qsTrId("ui.5473b9b24a75") + " " + review.sizeText(volumeBytes) : "",
        naming.currentIndex > 0 ? naming.currentText : "",
        exclusions.text.trim() ? qsTrId("create.exclude") : "",
        smart.checked && smartAvailable ? qsTrId("inspect.smart") : "",
        sha256Manifest.checked ? qsTrId("hash.sidecar") : "",
        usePassword.checked ? (encryptHeader.checked ? qsTrId("create.encryptHeader") : qsTrId("ui.320c254572c4")) : "",
        sevenZip && solid.checked ? qsTrId("create.solid") : ""
    ].filter(Boolean).join(qsTrId("common.separator"))
    function revealInvalidOption() {
        const field = !rulesValid ? exclusions : volumeBytes < 0 || (parts > 1024 && hasStoreMethod && level.currentIndex === 0)
            ? volume : templated && inputs.length && !validName ? templateField : !passwordValid ? password : null;
        if (!field) return false;
        expanded = true;
        Qt.callLater(() => {
            if (!root.visible || !field.visible) return;
            field.forceActiveFocus();
            root.revealFocus(createScroll);
        });
        return true;
    }
    function managePreset(action) {
        const label = selectedPreset;
        const named = action === "copy" || action === "rename";
        const next = named ? presetLabel : label;
        if (named && existingPreset) {
            presetError = qsTrId("create.duplicateName");
            return;
        }
        if (!AppSettings.manageCreationPreset(action, label, next)) {
            presetError = qsTrId("create.presetFailure");
            return;
        }
        presetError = "";
        presetName.text = next;
        presetChoice.currentIndex = presets.findIndex(p => p.label === next) + 1;
    }
    property string presetError: ""
    readonly property var presets: AppSettings.creationPresets
    readonly property var namingModes: ["manual", "source", "dated", "template"]
    readonly property var volumeSizes: [0, 3000000, 4000000, 5000000, 10000000, 20000000, 25000000, 100000000, 300000000, 650000000, 700000000, 4000000000, 4700000000]
    readonly property bool rulesValid: !exclusions.text.length || controller.validCreationExclusions(exclusions.text)
    readonly property string presetLabel: presetName.text.trim()
    readonly property bool existingPreset: presets.some(p => p.label === presetLabel)
    readonly property string firstInput: inputs.length > 0 ? inputs[0].name : ""
    onFirstInputChanged: updateName()
    function updateName() {
        if (!naming || !fileName || naming.currentIndex <= 0 || naming.currentIndex === 3) return;
        const source = firstInput || nameStem(qsTrId("ui.58ca935c9fbf"));
        const stem = firstInput && !inputs[0].directory && source.lastIndexOf(".") > 0
            ? source.slice(0, source.lastIndexOf(".")) : source;
        fileName.text = stem + (naming.currentIndex === 2 ? "-" + Qt.formatDate(new Date(), "yyyy-MM-dd") : "") + formatExtension;
    }
    function applyNamedPreset(name: string) {
        const index = presets.findIndex(p => p.label === name);
        if (index < 0) {
            presetError = qsTrId("shortcut.unavailable");
            return;
        }
        presetChoice.currentIndex = index + 1;
        applyPreset(index + 1);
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
        smart.checked = !!p && !!p.smart;
        solid.checked = !!p && sevenZip && p.solid;
        exclusions.text = p ? p.exclusions : "";
        templateField.text = p && p.template ? p.template : "{name}_{date}_{n:03}";
        naming.currentIndex = p ? namingModes.indexOf(p.naming) : 0;
        updateName();
        if (p && visible) revealInvalidOption();
    }
    function storePreset(remove: bool) {
        const options = remove ? {} : {
            formatId, level: hasStoreMethod && level.currentIndex === 0 ? 0 : levelValues[level.currentIndex],
            volumeBytes, encrypt: supportsPasswordAndVolumes && usePassword.checked,
            encryptHeaders: sevenZip && usePassword.checked && encryptHeader.checked,
            solid: sevenZip && solid.checked, naming: namingModes[naming.currentIndex],
            exclusions: exclusions.text.trim()
        };
        if (!remove && smart.checked) options.smart = true;
        if (!remove && templated) options.template = templateField.text;
        if (!AppSettings.setCreationPreset(presetLabel, options)) {
            presetError = qsTrId("create.presetFailure");
            return;
        }
        presetError = "";
        presetChoice.currentIndex = remove ? 0 : presets.findIndex(p => p.label === presetLabel) + 1;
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
    readonly property bool validName: templated || separate ? names.length > 0 : fileName.text.trim().toLowerCase().endsWith(formatExtension) && fileName.text.trim().length > formatExtension.length && !/[\\/:*?"<>|\x00-\x1f]/.test(fileName.text)
    readonly property real volumeBytes: {
        if (volumeEdit || !supportsPasswordAndVolumes) return 0;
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
    readonly property bool optionsValid: volumeBytes >= 0 && passwordValid && rulesValid && (parts <= 1024 || (!volumes && !(hasStoreMethod && level.currentIndex === 0)))
    readonly property real minimumFormatWidth: Math.ceil(formatTextMetrics.advanceWidth) + formatGroup.leftPadding + formatGroup.rightPadding
    // The grid's own width changes while it rearranges its labels.
    readonly property real optionLabelMaximumWidth: Math.max(0, optionsContent.width - minimumFormatWidth - optionsGrid.columnSpacing)
    TextMetrics {
        id: formatTextMetrics
        text: "TAR.GZ"
        font.pixelSize: Theme.operationCreateBodySize
    }
    onClosing: close => {
        if (review.running) { close.accepted = false; review.stop(); return; }
        password.text = "";
        review.invalidate();
        controller.invalidateCreationTarget();
    }
    onVisibleChanged: if (!visible) controller.invalidateCreationTarget()
    readonly property string inputSummary: inputPanel.inputSummary
    function configure() {
        configureTarget(controller.defaultTargetDirectory());
    }
    function configureTarget(initialTarget: string) {
        initializeTarget(initialTarget, !shellMode);
    }
    function initializeTarget(initialTarget: string, useDefault: bool) {
        if (visible) {
            present();
            return;
        }
        submittedTask = "";
        review.reset();
        namingTime = new Date();
        volumes = false;
        volumeSelection = ({});
        volumeAction.currentIndex = 0;
        conversionSources = [];
        controller.clearCreationError();
        controller.invalidateCreationTarget();
        inputs = [];
        sha256Manifest.checked = false;
        managingPresets = false;
        expanded = false;
        fileName.text = qsTrId("ui.58ca935c9fbf");
        const preferred = useDefault ? presets.findIndex(p => p.label === AppSettings.creationDefault) + 1 : 0;
        presetChoice.currentIndex = preferred;
        applyPreset(preferred);
        fileName.text = nameStem(fileName.text) + formatExtension;
        if (preferred && usePassword.checked) expanded = true;
        target.setPath(initialTarget);
        present();
        controller.checkCreationTarget(target.text);
    }
    function configureSelection(items: var, targetPath: string, name: string, seven: bool) {
        initializeTarget(targetPath, false);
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
                // List delegates and translated notes may settle on a later layout pass.
                onHeightChanged: if (review && review.visible && (review.report.outputs || review.report.error || review.running))
                    Qt.callLater(root.revealReview)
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
                            OptionSelect {
                                id: volumeAction
                                objectName: "volumeAction"
                                Layout.fillWidth: true
                                visible: root.originalVolumeBytes > 0
                                Accessible.name: qsTrId("volumes.title")
                                model: {
                                    const actions = [qsTrId("volumes.repack"), qsTrId("volumes.add"), qsTrId("volumes.replace")];
                                    if (root.volumeSelection.session)
                                        actions.push(qsTrId("volumes.delete").arg(root.volumeSelection.count));
                                    return actions;
                                }
                            }
                            Text {
                                objectName: "conversionNotice"
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                color: Theme.textSecondary
                                font.pixelSize: Theme.operationCreateNoteSize
                                text: root.volumeEdit ? qsTrId("volumes.editHint").arg(inputPanel.formatInputSize(root.originalVolumeBytes))
                                    : root.volumes ? qsTrId("volumes.notice") : qsTrId("convert.notice")
                            }
                        }
                    }
                    ArchiveInputPanel {
                        id: inputPanel
                        enabled: !review.running
                        visible: !root.converting || root.addingVolumes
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
                            enabled: !review.running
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
                                visible: !root.batch && !root.separate && !root.templated
                                objectName: "createName"
                                onTextEdited: naming.currentIndex = 0
                                font.family: Theme.userDataFontFamily
                                Layout.fillWidth: true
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
                        visible: !root.volumeEdit
                        Layout.fillWidth: true
                        implicitHeight: optionsContent.implicitHeight + Theme.operationCreateCardInset * 2
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: 6
                        ColumnLayout {
                            id: optionsContent
                            enabled: !review.running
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
                                    onClicked: {
                                        root.managingPresets = !root.managingPresets;
                                        if (root.managingPresets) root.expanded = true;
                                    }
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
                                    implicitHeight: formatGroup.implicitHeight
                                    maximumLength: 48
                                    placeholderText: qsTrId("create.presetName")
                                    Accessible.name: placeholderText
                                    onTextEdited: root.presetError = ""
                                }
                                OperationButton {
                                    objectName: "createDeletePreset"
                                    visible: root.existingPreset && root.selectedPreset === root.presetLabel
                                    text: qsTrId("create.deletePreset")
                                    dangerous: true
                                    onClicked: root.storePreset(true)
                                }
                                OperationButton {
                                    objectName: "createSavePreset"
                                    text: root.existingPreset ? qsTrId("create.updatePreset") : qsTrId("create.savePreset")
                                    enabled: (!root.existingPreset || root.selectedPreset === root.presetLabel) && root.presetLabel.length > 0 && root.rulesValid && root.volumeBytes >= 0 && (!root.templated || root.validName)
                                    onClicked: root.storePreset(false)
                                }
                            }
                            RowLayout {
                                visible: root.managingPresets
                                Layout.fillWidth: true
                                spacing: Theme.mainToolbarContentGap
                                OperationSelect {
                                    id: presetAction
                                    objectName: "createPresetAction"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    implicitHeight: formatGroup.implicitHeight
                                    readonly property var actions: ["default", "rename", "copy", "up", "down"]
                                    model: [qsTrId("create.makeDefault"), qsTrId("entry.edit.rename"), qsTrId("desktop.copy"), qsTrId("tasks.up"), qsTrId("tasks.down")]
                                    Accessible.name: qsTrId("desktop.operation")
                                }
                                OperationButton {
                                    objectName: "createApplyPresetAction"
                                    text: qsTrId("editor.apply")
                                    enabled: presetAction.currentIndex === 0 ? root.selectedPreset !== AppSettings.creationDefault
                                        : !!root.selectedPreset && (presetAction.currentIndex === 3 ? presetChoice.currentIndex > 1
                                        : presetAction.currentIndex === 4 ? presetChoice.currentIndex < root.presets.length
                                        : root.presetLabel.length > 0 && root.presetLabel !== root.selectedPreset)
                                    onClicked: root.managePreset(presetAction.actions[presetAction.currentIndex])
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.managingPresets || root.presetError.length > 0
                                text: root.presetError || (root.existingPreset && root.selectedPreset !== root.presetLabel ? qsTrId("create.duplicateName") : qsTrId("create.preferred").arg(AppSettings.creationDefault || qsTrId("create.preset")) + "\n" + qsTrId("create.presetHint"))
                                textFormat: Text.PlainText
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
                                RowLayout {
                                    visible: !root.converting
                                    Layout.columnSpan: 2
                                    Layout.fillWidth: true
                                    spacing: Theme.mainToolbarContentGap
                                    Text {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        text: root.advanced ? "" : root.activeRules
                                        textFormat: Text.PlainText
                                        font.pixelSize: Theme.operationCreateNoteSize
                                        color: Theme.textSecondary
                                        wrapMode: Text.Wrap
                                    }
                                    OperationButton {
                                        objectName: "createAdvanced"
                                        text: root.expanded ? qsTrId("create.less") : qsTrId("create.advanced")
                                        onClicked: {
                                            if (root.expanded && root.revealInvalidOption()) return;
                                            root.expanded = !root.expanded;
                                        }
                                    }
                                }
                                OptionLabel {
                                    objectName: "createVolumeLabel"
                                    visible: !root.volumes && root.advanced
                                    text: qsTrId("ui.5473b9b24a75")
                                }
                                RowLayout {
                                    Layout.fillWidth: true
                                    visible: root.advanced
                                    spacing: 8
                                    OptionSelect {
                                        id: volume
                                        enabled: root.supportsPasswordAndVolumes
                                        objectName: "createVolume"
                                        Accessible.name: root.volumes ? qsTrId("volumes.size") : qsTrId("ui.5473b9b24a75")
                                        Layout.fillWidth: true
                                        implicitHeight: formatGroup.implicitHeight
                                        model: [root.volumes ? qsTrId("volumes.join") : qsTrId("ui.13fa566b385e"), "3MB", "4MB", "5MB", "10MB", "20MB", "25MB (Gmail)", "100MB", "300MB", "650MB (CD)", "700MB (CD)", "4GB (FAT32)", "4.7GB (DVD)", qsTrId("ui.4eafa9e925b3")]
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
                                    visible: root.advanced && (!root.converting)
                                    text: qsTrId("create.naming")
                                }
                                OptionSelect {
                                    id: naming
                                    visible: root.advanced && (!root.converting)
                                    objectName: "createNaming"
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("create.naming")
                                    model: [qsTrId("create.manualName"), qsTrId("create.sourceName"), qsTrId("create.datedName"), qsTrId("plan.template")]
                                    onActivated: {
                                        if (root.separate && currentIndex === 0) currentIndex = 1;
                                        root.updateName();
                                    }
                                }
                                OptionLabel {
                                    visible: root.advanced && (root.templated)
                                    text: qsTrId("plan.template")
                                }
                                OperationField {
                                    id: templateField
                                    objectName: "createTemplate"
                                    visible: root.advanced && (root.templated)
                                    alignCapHeight: true
                                    maximumLength: 160
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("plan.template")
                                }
                                OptionLabel {
                                    objectName: "createExclusionsLabel"
                                    visible: root.advanced && (!root.converting)
                                    text: qsTrId("create.exclude")
                                }
                                OperationField {
                                    id: exclusions
                                    alignCapHeight: true
                                    visible: root.advanced && (!root.converting)
                                    objectName: "createExclusions"
                                    Layout.fillWidth: true
                                    implicitHeight: formatGroup.implicitHeight
                                    Accessible.name: qsTrId("create.exclude")
                                    placeholderText: "*.tmp; cache/; **/build/*.o"
                                }
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.advanced && (root.volumeBytes > 0 || root.volumeBytes < 0)
                                text: (root.volumeBytes < 0 ? qsTrId("ui.58e4aeca8ddc") : root.parts > 1024 && (root.volumes || (root.hasStoreMethod && level.currentIndex === 0)) ? qsTrId("plan.limit") : root.parts
                                    ? (root.volumes ? qsTrId("plan.exactParts") : qsTrId("plan.parts")).arg(root.parts)
                                    : qsTrId("plan.needSize")) + (root.splitSize > 0 ? " " + qsTrId("plan.suggest").arg(Math.ceil(root.splitSize / 1024)) : "")
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.parts > 1024 ? Theme.menuDanger : Theme.textSecondary
                                wrapMode: Text.Wrap
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.advanced && (root.templated)
                                text: "{name}  {dir}  {date}  {time}  {n:03}"
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: Theme.textSecondary
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.advanced && (exclusions.activeFocus || exclusions.text.length > 0 || root.managingPresets)
                                text: root.rulesValid ? qsTrId("create.rulesHint") : qsTrId("create.invalidRules")
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.rulesValid ? Theme.textSecondary : Theme.menuDanger
                            }
                            Text {
                                Layout.fillWidth: true
                                objectName: "createProfileNote"
                                visible: root.advanced && (!root.volumes)
                                wrapMode: Text.Wrap
                                text: root.formatId === "zip-sfx" ? qsTrId("create.sfxProfile") : root.formatId === "udf" ? qsTrId("create.udfProfile") : root.formatId === "iso" ? qsTrId("create.isoProfile") : root.formatId === "tar" ? qsTrId("ui.a823dd053540") : root.formatId === "tar-gzip" ? qsTrId("ui.8de83aec57d2") : root.selectedFormat.container === "single-file" ? qsTrId("create.singleFileStream").arg(root.selectedFormat.label) : root.formatId === "zip-zstd" ? qsTrId("create.zipZstd") : root.compressedOnly ? qsTrId("create.compressionMethod").arg(root.selectedFormat.methods[0].toUpperCase()) : volume.currentIndex === 13 && root.volumeBytes < 0 ? qsTrId("ui.58e4aeca8ddc") : volume.currentIndex > 0 ? (root.sevenZip ? qsTrId("create.sevenZipVolumes") : qsTrId("ui.17f715707e84")) : root.sevenZip ? qsTrId("create.sevenZipMethod") : qsTrId("ui.13e4af7e4901")
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: Theme.textSecondary
                            }
                            OperationCheck {
                                id: smart
                                objectName: "createSmart"
                                Layout.maximumWidth: optionsContent.width
                                visible: root.advanced && (!root.converting)
                                text: qsTrId("inspect.smart")
                                density: root.density
                                Accessible.name: text
                            }
                            Text {
                                visible: root.advanced && (smart.visible && smart.checked)
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: Theme.textSecondary
                                text: root.smartAvailable ? qsTrId("inspect.strategy") : qsTrId("inspect.fallback")
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: sha256Manifest
                                objectName: "createSha256Manifest"
                                visible: root.advanced && (!root.converting)
                                text: qsTrId("hash.sidecar")
                                density: root.density
                                Accessible.name: text
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: usePassword
                                enabled: root.supportsPasswordAndVolumes
                                objectName: "createUsePassword"
                                visible: root.advanced && (!root.volumes)
                                text: qsTrId("ui.7673702e6ff6")
                                density: root.density
                                onCheckedChanged: if (!checked) { password.text = ""; encryptHeader.checked = false; }
                            }
                            OperationField {
                                id: password
                                objectName: "createPassword"
                                visible: root.advanced && (!root.volumes)
                                property string xdzipAccessiblePasswordLabel: qsTrId("ui.96d162db488e")
                                Layout.fillWidth: true
                                enabled: usePassword.checked
                                implicitHeight: formatGroup.implicitHeight
                                echoMode: TextInput.Password
                                placeholderText: qsTrId("ui.b1e4901deada")
                                Accessible.name: xdzipAccessiblePasswordLabel
                            }
                            Text {
                                Layout.fillWidth: true
                                visible: root.advanced && (!root.volumes)
                                text: !root.supportsPasswordAndVolumes ? qsTrId("ui.f0af11af0bbb") : !root.passwordValid ? qsTrId("ui.cbf703a10c7b") : root.sevenZip ? qsTrId("create.sevenZipEncryption") : qsTrId("ui.511f8696a4f3")
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: root.passwordValid ? Theme.textSecondary : Theme.menuDanger
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: encryptHeader
                                objectName: "createEncryptHeader"
                                visible: root.advanced && (root.sevenZip && !root.volumes)
                                enabled: root.sevenZip && usePassword.checked
                                text: qsTrId("create.encryptHeader")
                                density: root.density
                            }
                            OperationCheck {
                                Layout.maximumWidth: optionsContent.width
                                id: solid
                                objectName: "createSolid"
                                visible: root.advanced && (root.sevenZip && !root.volumes)
                                text: qsTrId("create.solid")
                                density: root.density
                            }
                        }
                    }
                    CreationReview {
                        id: review
                        enabled: !running
                        objectName: "creationReview"
                        Layout.fillWidth: true
                        visible: !root.converting && (root.advanced || root.needsReview || reviewed)
                        controller: root.controller
                        options: root.planOptions
                        fieldHeight: formatGroup.implicitHeight
                        allowBatch: !root.shellMode
                        showNames: root.templated || root.separate
                        canScan: root.inputsValid && root.validName && root.rulesValid && root.targetReady && root.volumeBytes >= 0
                        onReveal: Qt.callLater(root.revealReview)
                        onSubmitItem: index => root.runItem(index)
                        onFinished: password.text = ""
                        onSeparateChanged: if (separate && naming && naming.currentIndex === 0) naming.currentIndex = 1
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
                objectName: "quickCreationPreview"
                visible: !root.converting && !review.visible
                enabled: review.canScan
                text: qsTrId("plan.preview")
                onClicked: review.scan()
            }
            OperationFooterButton {
                objectName: "createCancel"
                text: review.done ? qsTrId("shell.close") : qsTrId("common.cancel")
                onClicked: review.running ? review.stop() : review.scanning ? review.invalidate() : root.close()
            }
            OperationFooterButton {
                objectName: "startCreate"
                visible: !review.running && !review.scanning && (!review.done || review.retryable)
                text: review.done ? qsTrId("retry.action") : root.previewNeeded ? qsTrId("plan.preview") : root.volumeEdit ? qsTrId("volumes.saveCopy") : root.volumes ? (root.volumeBytes === 0 ? qsTrId("volumes.join") : qsTrId("volumes.split")) : root.converting ? qsTrId("convert.start") : qsTrId("ui.e185d04bcc5f")
                primary: true
                enabled: !review.pending && !review.scanning && !root.controller.busy && !root.controller.taskStarting
                    && root.inputsValid && root.validName && root.targetReady && (root.previewNeeded ? root.volumeBytes >= 0 && root.rulesValid : root.optionsValid)
                    && (root.converting || review.valid) && (!root.previewNeeded || review.canScan)
                onClicked: {
                    const method = root.creationMethod;
                    if (root.previewNeeded) review.scan();
                    else if (root.separate) review.start();
                    else root.submitArchive(method);
                }
            }
        }
    }
}
