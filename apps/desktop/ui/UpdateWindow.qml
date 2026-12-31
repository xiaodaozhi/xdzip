// apps/desktop/ui/UpdateWindow.qml

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

OperationWindow {
    id: root
    objectName: "updateWindow"
    required property var controller
    readonly property var inputs: inputPanel.inputPaths
    property string sourceSession: ""
    property string viewDirectory: ""
    property string targetDirectory: ""
    property string targetLabel: ""
    property string archiveLabel: ""
    clientWidth: Theme.operationCreateWidth
    requestedHeight: Math.min(Math.ceil(updateContent.implicitHeight + footer.implicitHeight), Theme.operationCreateClientHeight, Screen.desktopAvailableHeight - Theme.operationAddingScreenMargin)
    property var copyDraft: null
    readonly property bool copying: copyDraft !== null
    title: copying ? qsTrId("copyEntries.title") : qsTrId("update.title")
    readonly property var review: copying ? ({}) : controller.additionReview
    readonly property var conflicts: review.conflicts || []
    readonly property bool stale: controller.sessionId !== sourceSession || controller.directoryId !== viewDirectory
    onVisibleChanged: if (!visible) {
        if (copying) {
            controller.discardCopy(copyDraft.token);
            copyDraft = null;
        } else {
            controller.discardAddition();
        }
    }
    function configureCopy(draft: var) {
        copyDraft = draft;
        sourceSession = controller.sessionId;
        viewDirectory = controller.directoryId;
        targetDirectory = draft.directory;
        targetLabel = draft.target;
        archiveLabel = controller.title;
        copyConflict.currentIndex = 0;
        controller.clearCreationError();
        present();
    }
    function configure(paths) {
        configureAt(paths, null);
    }
    function configureAt(paths, destination) {
        if (visible) { present(); return; }
        sourceSession = controller.sessionId;
        viewDirectory = controller.directoryId;
        targetDirectory = destination ? destination.directory : viewDirectory;
        targetLabel = destination ? destination.label : (controller.location || qsTrId("update.root"));
        archiveLabel = controller.title;
        inputPanel.setInputPaths(paths);
        controller.clearCreationError();
        present();
    }
    function addInputPaths(paths: var, directory: bool) {
        inputPanel.addInputPaths(paths, directory);
    }
    component DestinationText: OperationFieldLabel {
        pathMode: true
        font.pixelSize: Theme.operationCreateBodySize
        color: Theme.text
    }
    component DestinationField: OperationFrame {
        id: field
        required property string namePrefix
        required property string caption
        required property string value
        required property bool directory
        readonly property real textHeight: Math.max(valueLabel.fieldLineHeight, valueLabel.implicitHeight)
        objectName: namePrefix + "Frame"
        control: field
        readOnly: true
        Layout.fillWidth: true
        implicitHeight: destinationGrid.fieldHeight
        RowLayout {
            anchors.fill: parent
            anchors.margins: Theme.operationControlVerticalInset
            spacing: Theme.operationAddingRowGap
            UiIcon {
                objectName: field.namePrefix + "Icon"
                source: AssetLibrary.fileIcon(field.directory ? "" : field.value, field.directory, false)
                Layout.preferredWidth: Theme.operationControlSelectIndicatorSize
                Layout.preferredHeight: Theme.operationControlSelectIndicatorSize
            }
            DestinationText {
                id: valueLabel
                objectName: field.namePrefix + "Name"
                Layout.fillWidth: true
                text: field.value
                font.family: !field.directory || root.targetDirectory.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                Accessible.name: field.caption + ": " + text
            }
        }
    }
    component ConflictRow: Rectangle {
        id: conflictRow
        required property var modelData
        required property int index
        width: conflictList.width
        height: conflictContent.implicitHeight + Theme.operationAddingRowVerticalInset
        color: conflictHover.hovered ? Theme.controlHover : Theme.surface
        HoverHandler { id: conflictHover }
        Rectangle {
            visible: conflictRow.index > 0
            width: parent.width
            height: 1
            color: Theme.operationCardBorder
        }
        RowLayout {
            id: conflictContent
            anchors.fill: parent
            spacing: Theme.operationAddingRowGap
            UiIcon {
                source: AssetLibrary.fileIcon(conflictRow.modelData.path, conflictRow.modelData.directory, false)
                Layout.preferredWidth: Theme.operationAddingSourceIconSize
                Layout.preferredHeight: Theme.operationAddingSourceIconSize
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: Theme.operationAddingSourceRowGap
                OperationPathText {
                    objectName: "updateConflictPath-" + conflictRow.index
                    Layout.fillWidth: true
                    text: conflictRow.modelData.path
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Theme.operationCreateBodySize
                    color: Theme.text
                }
                Text {
                    id: reason
                    objectName: "updateConflictReason-" + conflictRow.index
                    Layout.fillWidth: true
                    text: {
                        const row = conflictRow.modelData;
                        const reasons = [];
                        if (row.unavailable) reasons.push(qsTrId("addition.unavailable"));
                        if (row.existing) reasons.push(qsTrId("addition.exists"));
                        if (row.duplicate) reasons.push(qsTrId("addition.duplicate"));
                        if (row.directoryConflict) reasons.push(qsTrId("addition.directory"));
                        return reasons.join(qsTrId("common.separator"));
                    }
                    font.pixelSize: Theme.operationCreateNoteSize
                    color: Theme.menuDanger
                    wrapMode: Text.Wrap
                }
            }
            OperationRemoveButton {
                objectName: "updateRemoveConflict-" + conflictRow.index
                entryName: conflictRow.modelData.path
                Accessible.description: reason.text
                enabled: root.controller.inputActionsEnabled
                onClicked: inputPanel.removeInput(conflictRow.modelData.index)
            }
        }
    }
    Connections {
        target: root
        function onActiveFocusItemChanged() { root.revealFocus(scroll); }
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ScrollView {
            id: scroll
            objectName: "updateScroll"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ColumnLayout {
                id: updateContent
                objectName: "updateContent"
                width: scroll.availableWidth
                spacing: Theme.operationHeaderBodyGap
                OperationHeader {
                    Layout.fillWidth: true
                    source: Theme.dark ? "qrc:/xdzip/assets/dark/archive-add-large.png" : "qrc:/xdzip/assets/archive-add-large.png"
                    title: root.title
                    subtitle: root.copying ? qsTrId("copyEntries.note") : qsTrId("update.subtitle")
                    objectName: "updateHero"
                    titleObjectName: "updateHeading"
                }
                ColumnLayout {
                    objectName: "operationHeaderBody"
                    Layout.fillWidth: true
                    Layout.leftMargin: Theme.operationCreateContentInset
                    Layout.rightMargin: Theme.operationCreateContentInset
                    Layout.bottomMargin: Theme.operationAddingBodyBottomInset
                    spacing: Theme.operationAddingCardGap
                    Rectangle {
                        objectName: "copySourceCard"
                        visible: root.copying
                        Layout.fillWidth: true
                        implicitHeight: copySummary.implicitHeight + 2 * Theme.operationCreateCardInset
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: Theme.operationAddingCardRadius
                        RowLayout {
                            id: copySummary
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: Theme.operationAddingRowGap
                            UiIcon {
                                source: AssetLibrary.fileIcon(root.copying ? root.copyDraft.title : "", false, false)
                                Layout.preferredWidth: Theme.operationControlSelectIndicatorSize
                                Layout.preferredHeight: Theme.operationControlSelectIndicatorSize
                            }
                            OperationPathText {
                                objectName: "copySourceName"
                                Layout.fillWidth: true
                                text: root.copying ? root.copyDraft.title : ""
                                font.family: Theme.userDataFontFamily
                                font.pixelSize: Theme.operationCreateBodySize
                                font.bold: true
                                color: Theme.text
                                textFormat: Text.PlainText
                            }
                            CommandMenuTag {
                                text: root.copying ? qsTrId("convert.count").arg(root.copyDraft.count) : ""
                            }
                        }
                    }
                    ArchiveInputPanel {
                        id: inputPanel
                        visible: !root.copying
                        objectName: "updateInputPanel"
                        Layout.fillWidth: true
                        controller: root.controller
                        dialogOwner: root
                        namePrefix: "update"
                        active: root.visible && !root.copying
                        reviewAddition: true
                        onReviewRequested: paths => root.controller.inspectAddition(paths, root.sourceSession, root.targetDirectory)
                        heading: qsTrId("update.inputs")
                    }
                    Rectangle {
                        objectName: "updateDestinationCard"
                        Layout.fillWidth: true
                        implicitHeight: destinationContent.implicitHeight + Theme.operationCreateCardInset * 2
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: Theme.operationAddingCardRadius
                        ColumnLayout {
                            id: destinationContent
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: Theme.operationAddingCardContentGap
                            Text {
                                Layout.fillWidth: true
                                text: root.copying ? qsTrId("copyEntries.destination") : qsTrId("update.location")
                                font.pixelSize: Theme.operationCreateBodySize
                                font.bold: true
                                color: Theme.text
                                wrapMode: Text.Wrap
                            }
                            GridLayout {
                                id: destinationGrid
                                readonly property real fieldHeight: Math.max(Theme.operationCreateFieldHeight,
                                    Math.max(archiveCaption.implicitHeight, directoryCaption.implicitHeight,
                                        archiveFrame.textHeight, directoryFrame.textHeight,
                                        Theme.operationControlSelectIndicatorSize) + 2 * Theme.operationControlVerticalInset)
                                Layout.fillWidth: true
                                columns: 2
                                columnSpacing: Theme.operationAddingRowGap
                                rowSpacing: Theme.operationAddingRowGap
                                DestinationText {
                                    id: archiveCaption
                                    objectName: "updateArchiveCaption"
                                    Layout.minimumWidth: implicitWidth
                                    text: qsTrId("update.archive")
                                }
                                DestinationField {
                                    id: archiveFrame
                                    namePrefix: "updateArchive"
                                    caption: archiveCaption.text
                                    value: root.archiveLabel
                                    directory: false
                                }
                                DestinationText {
                                    id: directoryCaption
                                    objectName: "updateDirectoryCaption"
                                    Layout.minimumWidth: implicitWidth
                                    text: qsTrId("update.destination")
                                }
                                DestinationField {
                                    id: directoryFrame
                                    namePrefix: "updateDirectory"
                                    caption: directoryCaption.text
                                    value: root.targetLabel
                                    directory: true
                                }
                            }
                        }
                    }
                    Rectangle {
                        objectName: "updateOptionsCard"
                        visible: root.copying || root.inputs.length > 0
                        Layout.fillWidth: true
                        implicitHeight: optionsContent.implicitHeight + Theme.operationCreateCardInset * 2
                        color: Theme.operationCard
                        border.color: Theme.operationCardBorder
                        radius: Theme.operationAddingCardRadius
                        ColumnLayout {
                            id: optionsContent
                            anchors.fill: parent
                            anchors.margins: Theme.operationCreateCardInset
                            spacing: Theme.operationAddingCardContentGap
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Theme.operationAddingRowGap
                                Text {
                                    Layout.minimumWidth: 0
                                    Layout.fillWidth: true
                                    Layout.maximumWidth: implicitWidth
                                    wrapMode: Text.Wrap
                                    text: qsTrId("update.conflicts")
                                    font.pixelSize: Theme.operationCreateBodySize
                                    font.bold: true
                                    color: Theme.text
                                }
                                CommandMenuTag {
                                    visible: root.conflicts.length > 0
                                    text: String(root.conflicts.length)
                                    ink: Theme.menuDanger
                                }
                                Item { Layout.fillWidth: true }
                                OperationButton {
                                    objectName: "updateRecheck"
                                    Layout.maximumWidth: implicitWidth
                                    Layout.fillWidth: true
                                    wrapLabel: true
                                    visible: !root.copying && root.inputs.length > 0
                                    enabled: !root.review.checking && root.controller.inputActionsEnabled && !root.stale
                                    text: qsTrId("addition.recheck")
                                    onClicked: inputPanel.requestPreview(true)
                                }
                            }
                            OperationSelect {
                                id: copyConflict
                                objectName: "copyConflictPolicy"
                                visible: root.copying
                                Layout.fillWidth: true
                                Accessible.name: qsTrId("update.conflicts")
                                model: [qsTrId("ui.391c0a1218e5"), qsTrId("ui.8c0a6ad95b61"), qsTrId("ui.48acdef565d8"), qsTrId("ui.02557cf5252b")]
                            }
                            Text {
                                objectName: "updateConflictNote"
                                Layout.fillWidth: true
                                text: root.copying ? qsTrId("copyEntries.conflicts")
                                    : root.stale ? qsTrId("update.unavailable")
                                    : root.review.error || (root.review.checking ? qsTrId("addition.checking")
                                    : root.conflicts.length ? qsTrId("addition.resolve") : qsTrId("update.hint"))
                                textFormat: Text.PlainText
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: !root.copying && (root.stale || root.review.error) ? Theme.menuDanger : Theme.textSecondary
                                wrapMode: Text.Wrap
                            }
                            Rectangle {
                                Layout.fillWidth: true
                                visible: root.conflicts.length > 0 && !root.stale
                                implicitHeight: conflictList.implicitHeight + Theme.operationAddingSourceListVerticalInset * 2
                                color: Theme.surface
                                border.color: Theme.operationCardBorder
                                radius: Theme.operationAddingCardRadius
                                ListView {
                                    id: conflictList
                                    objectName: "updateConflictList"
                                    anchors.fill: parent
                                    anchors.leftMargin: Theme.operationAddingSourceListInset
                                    anchors.rightMargin: Theme.operationAddingSourceListInset
                                    anchors.topMargin: Theme.operationAddingSourceListVerticalInset
                                    anchors.bottomMargin: Theme.operationAddingSourceListVerticalInset
                                    implicitHeight: Math.min(Theme.operationAddingSourceListMaximumHeight, contentHeight)
                                    clip: true
                                    boundsBehavior: Flickable.StopAtBounds
                                    model: root.conflicts
                                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                                    delegate: ConflictRow {}
                                }
                            }
                        }
                    }
                    Text {
                        objectName: "updateError"
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: root.controller.creationError
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.operationCreateBodySize
                        color: Theme.menuDanger
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                    }
                }
            }
        }
        OperationFooter {
            id: footer
            objectName: "updateFooter"
            Layout.fillWidth: true
            OperationFooterButton { objectName: "updateCancel"; text: qsTrId("update.cancel"); onClicked: root.close() }
            OperationFooterButton {
                objectName: "startUpdate"
                text: root.copying ? qsTrId("desktop.copy") : qsTrId("update.add")
                primary: true
                enabled: root.controller.canUpdateArchive && !root.controller.busy && root.controller.sessionId === root.sourceSession
                    && (root.copying || (!root.stale && root.inputs.length > 0 && root.review.ready === true))
                onClicked: {
                    if (root.copying) root.controller.confirmCopy(root.copyDraft.token, copyConflict.currentIndex);
                    else root.controller.confirmAddition(root.inputs);
                }
            }
        }
    }
}
