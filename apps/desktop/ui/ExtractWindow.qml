pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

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
    requestedHeight: Math.min(Math.ceil(extractContent.implicitHeight + footer.implicitHeight), Math.round(unit(Theme.operationExtractClientHeight)), Screen.desktopAvailableHeight - 80)
    title: qsTrId("extract.windowTitle")
    onVisibleChanged: if (!visible) controller.invalidateTarget()
    escapeClosesWindow: !target.input.activeFocus
    readonly property string archiveFolder: String(intent.folder || intent.archive || "")
    readonly property string destinationPreview: {
        const base = target.text;
        if (!sameFolder.checked || !base || !archiveFolder)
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
    function configure() {
        controller.invalidateTarget();
        allFiles = Boolean(intent.all);
        target.setPath(intent.target || "");
        sameFolder.checked = true;
        conflict.currentIndex = 2;
        writeMode.currentIndex = 0;
        paths.currentIndex = 0;
        levels.text = "1";
        excluded.text = "";
        highRatio.checked = false;
        openAfter.checked = !shellMode;
        present();
        controller.checkTarget(target.text);
    }
    readonly property bool rulesReady: root.shellMode || (paths.currentIndex !== 1 || levels.acceptableInput)
    function submitOutput(preview: bool) {
        if (controller.busy || !rulesReady || !targetReady) return;
        if (shellSubmit) {
            if (!preview) shellSubmit(target.text, shellLayout, conflict.currentIndex, highRatio.checked, openAfter.checked);
            return;
        }
        controller.startExtraction(target.text, allFiles, sameFolder.checked, conflict.currentIndex, highRatio.checked, openAfter.checked, 0,
            { preview: preview, types: excluded.text, mode: writeMode.currentIndex,
              strip: paths.currentIndex === 1 ? Number(levels.text) : 0, flat: paths.currentIndex === 2 });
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
                    Rectangle {
                        objectName: "extractDestinationCard"
                        Layout.fillWidth: true; implicitHeight: targetContent.implicitHeight + root.unit(32)
                        color: Theme.operationCard; radius: root.unit(Theme.operationFieldRadius); border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: targetContent
                            anchors.fill: parent; anchors.margins: root.unit(Theme.operationCardInset); spacing: root.unit(10)
                            Text { text: qsTrId("ui.8d7e2c47b34e"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text }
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
                        Text { Layout.fillWidth: true; text: qsTrId("shell.selection").arg(root.shellArchiveCount); font.family: Theme.userDataFontFamily; wrapMode: Text.Wrap; color: Theme.text; font.pixelSize: Theme.operationFooterFontSize }
                        OperationSelect {
                            objectName: "extractShellLayout"
                            density: root.density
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
                        visible: !root.shellMode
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
                                density: root.density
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
                                    density: root.density
                                    model: [qsTrId("plan.keep"), qsTrId("plan.strip"), qsTrId("plan.flat")]
                                }
                                OperationField {
                                    id: levels
                                    objectName: "outputLevels"
                                    alignCapHeight: true
                                    visible: paths.currentIndex === 1
                                    Layout.preferredWidth: root.unit(76)
                                    density: root.density
                                    Accessible.name: qsTrId("plan.strip")
                                    horizontalAlignment: TextInput.AlignHCenter
                                    validator: IntValidator { bottom: 1; top: 63 }
                                    maximumLength: 2
                                    text: "1"
                                }
                            }
                            Text {
                                text: qsTrId("plan.exclude")
                                font.pixelSize: Theme.operationExtractNoteSize
                                color: Theme.textSecondary
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                            }
                            OperationField {
                                id: excluded
                                objectName: "outputExcludedTypes"
                                Layout.fillWidth: true
                                density: root.density
                                maximumLength: 1024
                                Accessible.name: qsTrId("plan.exclude")
                                placeholderText: "tmp, log, bak"
                            }
                        }
                    }
                    Rectangle {
                        objectName: "extractConflictCard"
                        visible: root.shellMode || writeMode.currentIndex === 0
                        Layout.fillWidth: true; implicitHeight: policyContent.implicitHeight + root.unit(32)
                        color: Theme.operationCard; radius: root.unit(Theme.operationFieldRadius); border.color: Theme.operationCardBorder
                        ColumnLayout {
                            id: policyContent
                            anchors.fill: parent; anchors.margins: root.unit(Theme.operationCardInset); spacing: root.unit(10)
                            Text { text: qsTrId("ui.c2d4b5ca3438"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text }
                            OperationSelect {
                                density: root.density;
                                id: conflict; objectName: "extractConflictPolicy"
                                Layout.fillWidth: true
                                model: [qsTrId("ui.391c0a1218e5"), qsTrId("ui.8c0a6ad95b61"), qsTrId("ui.48acdef565d8"), qsTrId("ui.02557cf5252b")]
                            }
                            Text { Layout.fillWidth: true; text: qsTrId("ui.a8e622784581"); wrapMode: Text.Wrap; font.pixelSize: Theme.operationExtractNoteSize; color: Theme.textSecondary }
                        }
                    }
                    OperationCheck {
                                density: root.density; spacing: 13; id: openAfter; objectName: "extractOpenAfter"; Layout.fillWidth: true; text: qsTrId("ui.3fc24f609be8") }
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
            contentInset: root.unit(24); verticalInset: root.unit(13); minimumFooterHeight: root.unit(67)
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
