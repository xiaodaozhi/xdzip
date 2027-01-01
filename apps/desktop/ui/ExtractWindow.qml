pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0

OperationWindow {
    id: root
    objectName: "extractWindow"
    required property var controller
    property var intent: controller.extractionIntent
    property var targetState: controller.targetCheck
    property bool allFiles: true
    property bool shellMode: false
    property int shellArchiveCount: 1
    property var shellSubmit: null
    property int shellLayout: 2
    readonly property real density: Theme.operationExtractDensity
    function unit(value: real): real { return value * density; }
    clientWidth: Theme.operationExtractWidth
    requestedHeight: Math.min(Math.ceil(extractContent.implicitHeight + footer.implicitHeight), Math.round(unit(Theme.operationExtractClientHeight)), root.screenAvailableHeight - 80)
    title: qsTrId("extract.windowTitle")
    onVisibleChanged: if (!visible) controller.invalidateTarget()
    escapeClosesWindow: !target.input.activeFocus
    readonly property string archiveFolder: String(intent.folder || intent.archive || "")
    readonly property string destinationPreview: {
        const base = target.text;
        if (!(shellMode ? shellLayout === 2 : sameFolder.checked) || !base || !archiveFolder)
            return base;
        const trailingSeparator = base.endsWith("/") || (Qt.platform.os === "windows" && base.endsWith("\\"));
        return base + (trailingSeparator ? "" : "/") + archiveFolder;
    }
    function finishTargetEditing() {
        target.input.focus = false;
        focusSink.forceActiveFocus(Qt.OtherFocusReason);
    }
    function dismissTargetFocus(position: point) {
        const input = target.input;
        const p = input.mapFromItem(windowContent, position.x, position.y);
        if (input.activeFocus && (p.x < 0 || p.y < 0 || p.x > input.width || p.y > input.height))
            finishTargetEditing();
    }
    readonly property var presets: AppSettings.extractionPresets
    property bool managing: false
    property string presetError: ""
    readonly property string presetLabel: presetName.text.trim()
    readonly property bool updating: presets.some(p => p.label === presetLabel)
    readonly property bool customRules: writeMode.currentIndex !== 0 || paths.currentIndex !== 0 || excluded.text.trim().length > 0
    readonly property bool incompatible: shellMode && shellLayout === 1 && customRules
    readonly property bool validTypes: (excluded.text === "" && typeMode.currentIndex === 0)
        || controller.validOutputTypes(excluded.text, typeMode.currentIndex === 1)
    readonly property bool rulesReady: !incompatible && validTypes && (paths.currentIndex !== 1 || levels.acceptableInput)
    readonly property var options: ({
        layout: shellMode ? shellLayout : sameFolder.checked ? 2 : 0,
        conflict: conflict.currentIndex, mode: writeMode.currentIndex,
        strip: paths.currentIndex === 1 ? Number(levels.text) : 0, flat: paths.currentIndex === 2,
        types: excluded.text.trim(), includeOnly: typeMode.currentIndex === 1,
        after: after.currentIndex, closeTab: !shellMode && closeTab.checked, sound: sound.checked
    })
    property var omitted: []
    property var recentFolders: []
    property var commonFolders: []
    property string previewKey: ""
    readonly property bool perTask: omitted.length > 0 || conflict.currentIndex > 3 || directoryPolicy.currentIndex > 0 || restrictedPolicy.currentIndex > 0
    readonly property string draftKey: JSON.stringify([intent.revision, target.text, allFiles, options, omitted,
        directoryPolicy.currentIndex, restrictedPolicy.currentIndex, highRatio.checked])
    readonly property var conflictLabels: [qsTrId("ui.391c0a1218e5"), qsTrId("ui.8c0a6ad95b61"), qsTrId("ui.48acdef565d8"), qsTrId("ui.02557cf5252b")]
    readonly property var fileChoices: shellMode ? conflictLabels : conflictLabels.concat([qsTrId("review.same"), qsTrId("review.newer")])
    function refreshLocations() {
        recentFolders = AppSettings.extractionLocations(true);
        commonFolders = AppSettings.extractionLocations(false).filter(p => !recentFolders.includes(p));
    }
    function rememberTarget() {
        AppSettings.rememberExtractionLocation(target.text, false);
    }
    function adjustPreview(id, mode, policy) {
        if (!visible || previewKey !== draftKey || controller.busy || !targetReady) return;
        controller.dismissLargeExtraction();
        if (id) omitted = omitted.includes(id) ? omitted.filter(n => n !== id) : omitted.concat([id]);
        if (mode >= 0) writeMode.currentIndex = mode;
        if (policy >= 0) conflict.currentIndex = policy;
        submitOutput(true);
    }
    property string submittedTask: ""
    property string submittedRevision: ""
    function correct() {
        if (!submittedRevision || submittedRevision !== intent.revision || controller.sessionId !== intent.session) return;
        submittedTask = "";
        highRatio.checked = false;
        controller.invalidateTarget();
        present();
        controller.checkTarget(target.text);
    }
    function configure(name) {
        submittedTask = "";
        controller.invalidateTarget();
        refreshLocations();
        previewKey = "";
        allFiles = Boolean(intent.all);
        target.setPath(intent.target || "");
        managing = false;
        const index = name ? presets.findIndex(p => p.label === name) : -1;
        applyPreset(index + 1);
        if (name && index < 0) presetError = qsTrId("shortcut.unavailable");
        present();
        controller.checkTarget(target.text);
    }
    function applyPreset(index: int) {
        const p = presets[index - 1];
        presetChoice.currentIndex = index;
        presetName.text = p ? p.label : "";
        presetError = "";
        shellLayout = p ? p.layout : 2;
        sameFolder.checked = p ? p.layout === 2 : !intent.directFolder;
        omitted = [];
        directoryPolicy.currentIndex = restrictedPolicy.currentIndex = 0;
        conflict.currentIndex = p ? p.conflict : 2;
        writeMode.currentIndex = p ? p.mode : 0;
        paths.currentIndex = p ? (p.flat ? 2 : p.strip ? 1 : 0) : 0;
        levels.text = p && p.strip ? String(p.strip) : "1";
        typeMode.currentIndex = p && p.includeOnly ? 1 : 0;
        excluded.text = p ? p.types : "";
        highRatio.checked = false;
        after.currentIndex = p ? p.after : (shellMode || intent.openFolderAfter === false) ? 0 : 1;
        closeTab.checked = !!p && p.closeTab;
        sound.checked = !!p && p.sound;
        if (visible) controller.checkTarget(target.text);
    }
    function storePreset(remove: bool) {
        if (!AppSettings.setExtractionPreset(presetLabel, remove ? {} : options)) {
            presetError = qsTrId("create.presetFailure");
            return;
        }
        managing = false;
        applyPreset(remove ? 0 : 1);
    }
    function submitOutput(preview: bool) {
        if (controller.busy || !rulesReady || !targetReady) return;
        previewKey = draftKey;
        const rules = Object.assign({}, options, {preview: preview, locate: options.after === 2,
            omitted: omitted, revision: intent.revision, directories: directoryPolicy.currentIndex,
            restricted: restrictedPolicy.currentIndex});
        if (shellSubmit) {
            if (!preview) shellSubmit(target.text, shellLayout, options.conflict, highRatio.checked, options.after === 1, rules);
            return;
        }
        controller.startExtraction(target.text, allFiles, sameFolder.checked, options.conflict,
                                   highRatio.checked, options.after === 1, 0, rules);
    }
    readonly property bool targetReady: Boolean(targetState.valid) && controller.targetMatches(target.text)
    Connections {
        target: root
        function onActiveFocusItemChanged() { root.revealFocus(body); }
    }
    Item { id: focusSink; objectName: "extractFocusSink" }
    MouseArea {
        anchors.fill: parent
        z: 100
        acceptedButtons: Qt.AllButtons
        onPressed: mouse => {
            root.dismissTargetFocus(Qt.point(mouse.x, mouse.y));
            // Observe the press, then let the actual control receive it.
            mouse.accepted = false;
        }
    }
    ColumnLayout {
        id: windowContent
        anchors.fill: parent; spacing: 0
        ScrollView {
            id: body
            objectName: "extractScrollView"
            Layout.fillWidth: true; Layout.fillHeight: true
            contentWidth: availableWidth; clip: true
            ColumnLayout {
                id: extractContent
                width: body.availableWidth; spacing: Theme.operationHeaderBodyGap
                OperationHeader {
                    Layout.fillWidth: true
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "archive-large.png"
                    title: root.title
                    subtitle: root.intent.archive || ""
                    subtitleUserData: true
                    titleObjectName: "extractWindowHeading"
                }
                ColumnLayout {
                    objectName: "operationHeaderBody"
                    Layout.fillWidth: true
                    Layout.leftMargin: root.unit(Theme.operationExtractContentInset); Layout.rightMargin: root.unit(Theme.operationExtractContentInset)
                    Layout.bottomMargin: root.unit(20); spacing: root.unit(Theme.operationCardGap)
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Theme.operationControlGap
                        OperationSelect {
                            id: presetChoice
                            objectName: "extractPreset"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            alignCapHeight: true
                            implicitHeight: Math.max(Theme.operationFormHeight(fieldLineHeight), manage.implicitHeight)
                            Accessible.name: qsTrId("create.preset")
                            optionFonts: [""].concat(root.presets.map(() => Theme.userDataFontFamily))
                            model: [qsTrId("create.preset")].concat(root.presets.map(p => p.label))
                            onActivated: index => root.applyPreset(index)
                        }
                        OperationButton {
                            id: manage
                            objectName: "extractManagePresets"
                            visible: !root.shellMode
                            text: root.managing ? qsTrId("create.collapse") : qsTrId("create.manage")
                            onClicked: root.managing = !root.managing
                        }
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        visible: root.managing
                        spacing: Theme.operationControlGap
                        OperationField {
                            id: presetName
                            objectName: "extractPresetName"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            alignCapHeight: true
                            implicitHeight: presetChoice.implicitHeight
                            maximumLength: 48
                            placeholderText: qsTrId("create.presetName")
                            Accessible.name: placeholderText
                        }
                        OperationButton {
                            objectName: "extractDeletePreset"
                            visible: root.updating
                            text: qsTrId("create.deletePreset")
                            onClicked: root.storePreset(true)
                        }
                        OperationButton {
                            objectName: "extractSavePreset"
                            text: root.updating ? qsTrId("create.updatePreset") : qsTrId("create.savePreset")
                            enabled: !!root.presetLabel && root.rulesReady && !root.perTask
                            onClicked: root.storePreset(false)
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: root.managing || !!root.presetError
                        text: root.presetError || qsTrId("create.presetHint")
                        font.pixelSize: Theme.operationExtractNoteSize
                        color: root.presetError ? Theme.menuDanger : Theme.textSecondary
                        wrapMode: Text.Wrap
                    }
                    Rectangle {
                        objectName: "extractDestinationCard"
                        Layout.fillWidth: true; implicitHeight: targetContent.implicitHeight + root.unit(32)
                        color: Theme.operationCard; radius: root.unit(Theme.operationFieldRadius); border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: targetContent
                            anchors.fill: parent; anchors.margins: root.unit(Theme.operationCardInset); spacing: root.unit(10)
                            Text { text: qsTrId("ui.8d7e2c47b34e"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.mainFileActionGap
                                OperationSelect {
                                    id: locations
                                    objectName: "extractLocations"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    model: root.recentFolders.concat(root.commonFolders)
                                    displayText: root.recentFolders.length ? qsTrId("review.locations") : qsTrId("review.common")
                                    Accessible.name: displayText
                                    onActivated: index => {
                                        target.setPath(model[index]);
                                        root.controller.checkTarget(target.text);
                                    }
                                    Connections {
                                        target: AppSettings
                                        function onPrivacyChanged() { if (root.visible) root.refreshLocations(); }
                                        function onSavedChanged() { if (root.visible) root.refreshLocations(); }
                                    }
                                }
                                OperationButton {
                                    objectName: "forgetExtractLocation"
                                    visible: root.recentFolders.includes(target.text)
                                    text: qsTrId("wallpaper.remove")
                                    Accessible.name: text + " " + target.text
                                    onClicked: {
                                        if (!AppSettings.rememberExtractionLocation(target.text, true))
                                            root.presetError = qsTrId("recent.failed");
                                        root.refreshLocations();
                                    }
                                }
                            }
                            OperationDestinationField {
                                id: target
                                objectName: "extractDestinationField"
                                Layout.fillWidth: true
                                density: root.density
                                fieldObjectName: "extractTarget"
                                fieldAccessibleName: qsTrId("ui.26fa005acb80")
                                changeButtonObjectName: "extractChangeTarget"
                                changeEnabled: root.controller.inputActionsEnabled || Boolean(root.controller.taskStarting)
                                previewText: root.destinationPreview
                                finishEditingOnKeys: true
                                onFinishEditingRequested: root.finishTargetEditing()
                                onTextChanged: if (root.visible) root.controller.invalidateTarget()
                                onEditingFinished: if (root.visible) root.controller.checkTarget(text)
                                onChangeRequested: {
                                    const path = root.controller.chooseTarget(text, root);
                                    if (path) {
                                        setPath(path);
                                        root.controller.checkTarget(text);
                                    }
                                }
                            }
                            OperationCheck {
                                density: root.density; spacing: Theme.operationDestinationIndicatorGap
                                indicatorSlotSize: Theme.operationDestinationIndicatorSlotSize
                                id: sameFolder; visible: !root.shellMode; objectName: "extractSameFolder"; Layout.fillWidth: true; text: qsTrId("ui.82e9111f1c4f"); checked: true }
                            RowLayout {
                                Layout.fillWidth: true; spacing: Theme.operationDestinationIndicatorGap
                                Item {
                                    objectName: "extractTargetStatusIndicator"
                                    Layout.preferredWidth: Theme.operationDestinationIndicatorSlotSize; Layout.preferredHeight: Theme.operationDestinationIndicatorSlotSize
                                    UiIcon {
                                        objectName: "extractTargetStatusIcon"
                                        anchors.centerIn: parent
                                        source: root.targetReady ? "qrc:/xdzip/assets/success-large.png" : (Theme.dark ? "qrc:/xdzip/assets/info-dark.png" : "qrc:/xdzip/assets/info-light.png")
                                        width: 19.2; height: width
                                        Accessible.ignored: true
                                    }
                                }
                                Text {
                                    objectName: "extractTargetStatusText"
                                    Layout.fillWidth: true; Layout.minimumHeight: Theme.operationDestinationIndicatorSlotSize
                                    verticalAlignment: Text.AlignVCenter
                                    text: root.targetReady ? qsTrId("ui.059a6ea7ca12") : root.targetState.checking ? qsTrId("ui.2ae4afff62f1") : root.targetState.error || qsTrId("ui.cef0425c5413")
                                    font.family: !root.targetReady && !root.targetState.checking && root.targetState.error ? Theme.userDataFontFamily : Theme.uiFontFamily
                                    textFormat: Text.PlainText; wrapMode: Text.Wrap
                                    color: Theme.textSecondary; font.pixelSize: Theme.operationCreateNoteSize
                                    Accessible.role: Accessible.StaticText; Accessible.name: text
                                }
                            }
                            Text {
                                visible: root.targetReady && Number(root.targetState.leftovers || 0) > 0
                                Layout.fillWidth: true
                                text: qsTrId("ui.5a1185ab8a19").arg(root.targetState.leftovers)
                                font.family: Theme.userDataFontFamily
                                wrapMode: Text.Wrap; font.pixelSize: Theme.operationExtractNoteSize; color: Theme.textSecondary
                            }
                        }
                    }
                    ColumnLayout {
                        visible: root.shellMode
                        Layout.fillWidth: true
                        Text { Layout.fillWidth: true; text: qsTrId("shell.selection").arg(root.shellArchiveCount); font.family: Theme.userDataFontFamily; wrapMode: Text.Wrap; color: Theme.text; font.pixelSize: Theme.operationCreateBodySize }
                        OperationSelect {
                            objectName: "extractShellLayout"
                            Layout.fillWidth: true
                            model: [qsTrId("shell.layoutHere"), qsTrId("shell.layoutSmart"), qsTrId("shell.layoutSeparate")]
                            currentIndex: root.shellLayout
                            onActivated: index => root.shellLayout = index
                        }
                    }
                    Rectangle {
                        id: scopeCard
                        visible: !root.shellMode
                        objectName: "extractScopeCard"
                        readonly property real bottomInset: root.unit(Theme.operationExtractScopeBottomInset)
                        Layout.fillWidth: true
                        implicitHeight: scopeContent.implicitHeight + scopeContent.anchors.topMargin + bottomInset
                        color: Theme.surface; radius: root.unit(Theme.operationFieldRadius); border.color: Theme.operationCardBorder
                        Rectangle { x: 1; y: 1; width: parent.width - 2; height: Math.max(root.unit(42), scopeHeading.implicitHeight + root.unit(18)) - 1; radius: root.unit(Theme.operationFieldRadius); bottomLeftRadius: 0; bottomRightRadius: 0; color: Theme.operationCard }
                        ColumnLayout {
                            id: scopeContent
                            anchors.fill: parent; anchors.margins: root.unit(Theme.operationCardInset); spacing: root.unit(10)
                            anchors.bottomMargin: scopeCard.bottomInset
                            Text { id: scopeHeading; Layout.topMargin: -5.5; Layout.bottomMargin: 5.5; text: qsTrId("ui.9a6dab135f17"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text }
                            OperationCheck {
                                density: root.density; spacing: 13;
                                objectName: "extractSelectedScope"
                                visible: Number(root.intent.selectedCount || 0) > 0
                                Layout.fillWidth: true; radioStyle: true
                                text: qsTrId("ui.3941617567bb")
                                trailingText: qsTrId("ui.569488175a99", Number(root.intent.selectedCount || 0))
                                checked: !root.allFiles
                                onClicked: root.allFiles = false
                            }
                            Rectangle {
                                visible: !root.allFiles
                                Layout.fillWidth: true; Layout.leftMargin: root.unit(28)
                                implicitHeight: sampleContent.implicitHeight
                                color: Theme.surface; radius: 6; border.color: Theme.operationCardBorder
                                ColumnLayout {
                                    id: sampleContent
                                    anchors.fill: parent; spacing: 0
                                    Repeater {
                                        model: root.intent.samples || []
                                        RowLayout {
                                            id: sampleRow
                                            required property var modelData
                                            Layout.fillWidth: true; Layout.minimumHeight: root.unit(45)
                                            Layout.leftMargin: root.unit(10); Layout.rightMargin: root.unit(10); spacing: root.unit(10)
                                            UiIcon { source: AssetLibrary.fileIcon(String(sampleRow.modelData.name), Boolean(sampleRow.modelData.directory), false); Layout.preferredWidth: root.unit(30); Layout.preferredHeight: root.unit(30) }
                                            OperationPathText { Layout.fillWidth: true; text: sampleRow.modelData.name; textFormat: Text.PlainText; elide: Text.ElideMiddle; color: Theme.text; font.family: Theme.userDataFontFamily; font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density) }
                                        }
                                    }
                                }
                            }
                            OperationCheck {
                                density: root.density; spacing: 13;
                                objectName: "extractAllScope"
                                Layout.fillWidth: true; radioStyle: true
                                text: qsTrId("ui.cb7aa46a18d2")
                                trailingText: qsTrId("ui.55571e4a91ac", Number(root.intent.archiveCount || 0))
                                checked: root.allFiles
                                onClicked: root.allFiles = true
                            }
                        }
                    }
                    Rectangle {
                        objectName: "extractRulesCard"
                        Layout.fillWidth: true
                        implicitHeight: ruleContent.implicitHeight + root.unit(Theme.operationCardInset * 2)
                        color: Theme.operationCard
                        radius: root.unit(Theme.operationFieldRadius)
                        border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: ruleContent
                            anchors.fill: parent
                            anchors.margins: root.unit(Theme.operationCardInset)
                            spacing: root.unit(10)
                            Text {
                                text: qsTrId("plan.rules")
                                color: Theme.text
                                font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
                                font.bold: true
                            }
                            OperationSelect {
                                id: writeMode
                                objectName: "outputMode"
                                Layout.fillWidth: true
                                model: [qsTrId("plan.all"), qsTrId("plan.update"), qsTrId("plan.new")]
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: root.unit(10)
                                OperationSelect {
                                    id: paths
                                    objectName: "outputLayout"
                                    alignCapHeight: true
                                    Layout.fillWidth: true
                                    model: [qsTrId("plan.keep"), qsTrId("plan.strip"), qsTrId("plan.flat")]
                                }
                                OperationField {
                                    id: levels
                                    objectName: "outputLevels"
                                    alignCapHeight: true
                                    visible: paths.currentIndex === 1
                                    Layout.preferredWidth: root.unit(76)
                                    Accessible.name: qsTrId("plan.strip")
                                    horizontalAlignment: TextInput.AlignHCenter
                                    validator: IntValidator { bottom: 1; top: 63 }
                                    maximumLength: 2
                                    text: "1"
                                }
                            }
                            OperationSelect {
                                id: typeMode
                                objectName: "extractTypeMode"
                                Layout.fillWidth: true
                                model: [qsTrId("plan.exclude"), qsTrId("preset.include")]
                            }
                            OperationField {
                                id: excluded
                                objectName: "outputExcludedTypes"
                                Layout.fillWidth: true
                                maximumLength: 1024
                                Accessible.name: typeMode.currentText
                                placeholderText: "tmp, log, bak"
                            }
                        }
                    }
                    Rectangle {
                        objectName: "extractConflictCard"
                        visible: writeMode.currentIndex === 0
                        Layout.fillWidth: true; implicitHeight: policyContent.implicitHeight + root.unit(32)
                        color: Theme.operationCard; radius: root.unit(Theme.operationFieldRadius); border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: policyContent
                            anchors.fill: parent; anchors.margins: root.unit(Theme.operationCardInset); spacing: root.unit(10)
                            Text { text: qsTrId("ui.c2d4b5ca3438"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text }
                            OperationSelect {
                                id: conflict; objectName: "extractConflictPolicy"
                                Layout.fillWidth: true
                                model: root.fileChoices
                            }
                            GridLayout {
                                visible: !root.shellMode
                                Layout.fillWidth: true
                                columns: Theme.fontScale > 1.25 ? 1 : 2
                                columnSpacing: Theme.mainFileActionGap
                                rowSpacing: Theme.mainFileActionGap
                                OperationSelect {
                                    id: directoryPolicy
                                    objectName: "directoryPolicy"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    model: [qsTrId("review.directory"), qsTrId("review.merge"), qsTrId("review.renameDir")]
                                }
                                OperationSelect {
                                    id: restrictedPolicy
                                    objectName: "restrictedPolicy"
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    model: [qsTrId("review.restricted"), qsTrId("review.skipOther"), qsTrId("review.renameOther")]
                                }
                            }
                            Text { Layout.fillWidth: true; text: conflict.currentIndex === 5 ? qsTrId("review.dateNote") : qsTrId("ui.a8e622784581"); wrapMode: Text.Wrap; font.pixelSize: Theme.operationExtractNoteSize; color: Theme.textSecondary }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: root.incompatible || !root.validTypes || root.perTask
                        text: root.incompatible ? qsTrId("preset.smart") : !root.validTypes ? qsTrId("preset.invalid") : qsTrId("review.session").arg(root.omitted.length)
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.operationExtractNoteSize
                        color: root.rulesReady ? Theme.textSecondary : Theme.menuDanger
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: presetChoice.currentIndex > 0 && (writeMode.currentIndex === 1
                            || (writeMode.currentIndex === 0 && conflict.currentIndex === 3))
                        text: qsTrId("preset.overwrite")
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.operationExtractNoteSize
                        color: Theme.menuDanger
                    }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: completion.implicitHeight + root.unit(Theme.operationCardInset * 2)
                        color: Theme.operationCard
                        radius: root.unit(Theme.operationFieldRadius)
                        border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: completion
                            anchors.fill: parent
                            anchors.margins: root.unit(Theme.operationCardInset)
                            spacing: root.unit(10)
                            OperationSelect {
                                id: after
                                objectName: "extractOpenAfter"
                                Layout.fillWidth: true
                                model: [qsTrId("preset.none"), qsTrId("ui.3fc24f609be8"), qsTrId("preset.locate")]
                            }
                            OperationCheck {
                                id: closeTab
                                objectName: "extractCloseTab"
                                Layout.fillWidth: true
                                density: root.density
                                visible: !root.shellMode
                                text: qsTrId("preset.close")
                            }
                            OperationCheck {
                                id: sound
                                objectName: "extractSound"
                                Layout.fillWidth: true
                                density: root.density
                                text: qsTrId("preset.sound")
                            }
                        }
                    }
                    OperationCheck {
                                density: root.density; spacing: 13; id: highRatio; objectName: "extractHighRatio"; Layout.fillWidth: true; text: qsTrId("ui.a41e98223fe5") }
                    Text {
                        Layout.fillWidth: true
                        visible: !root.shellMode
                        text: qsTrId("capacity.hint")
                        font.pixelSize: Theme.operationExtractNoteSize
                        color: Theme.textSecondary
                        wrapMode: Text.Wrap
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: Boolean(root.intent.error)
                        text: root.intent.error || ""; textFormat: Text.PlainText
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.operationExtractNoteSize; color: Theme.menuDanger; wrapMode: Text.Wrap
                    }
                }
            }
        }
        OperationFooter {
            id: footer
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "previewExtract"
                visible: !root.shellMode
                text: qsTrId("plan.preview")
                enabled: root.targetReady && root.rulesReady && !root.controller.busy && root.intent.session === root.controller.sessionId
                onClicked: root.submitOutput(true)
            }
            OperationFooterButton { text: qsTrId("common.cancel"); onClicked: root.close() }
            OperationFooterButton {
                objectName: "startExtract"
                text: qsTrId("ui.d63e300f62a9"); primary: true
                enabled: root.rulesReady && root.targetReady && (!root.controller.busy || Boolean(root.controller.taskStarting)) && root.intent.session === root.controller.sessionId
                onClicked: root.submitOutput(false)
            }
        }
    }
}
