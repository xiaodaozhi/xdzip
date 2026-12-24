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
    property string targetDirectory: ""
    property string targetLabel: ""
    property string archiveLabel: ""
    clientWidth: Theme.operationCreateWidth
    requestedHeight: Math.min(Math.ceil(updateContent.implicitHeight + footer.implicitHeight), Theme.operationCreateClientHeight, Screen.desktopAvailableHeight - Theme.operationAddingScreenMargin)
    property var copyDraft: null
    readonly property bool copying: copyDraft !== null
    title: copying ? qsTrId("copyEntries.title") : qsTrId("update.title")
    onVisibleChanged: if (!visible && copying) {
        controller.discardCopy(copyDraft.token);
        copyDraft = null;
    }
    function configureCopy(draft: var) {
        copyDraft = draft;
        sourceSession = controller.sessionId;
        targetDirectory = draft.directory;
        targetLabel = draft.target;
        archiveLabel = controller.title;
        copyConflict.currentIndex = 0;
        controller.clearCreationError();
        present();
    }
    function configure(paths) {
        if (visible) { present(); return; }
        sourceSession = controller.sessionId;
        targetDirectory = controller.directoryId;
        targetLabel = controller.location || qsTrId("update.root");
        archiveLabel = controller.title;
        inputPanel.setInputPaths(paths);
        controller.clearCreationError();
        present();
    }
    function addInputPaths(paths: var, directory: bool) {
        inputPanel.addInputPaths(paths, directory);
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
                            Text {
                                objectName: "copySourceName"
                                Layout.fillWidth: true
                                text: root.copying ? root.copyDraft.title : ""
                                font.family: Theme.userDataFontFamily
                                font.pixelSize: Theme.operationCreateBodySize
                                font.bold: true
                                color: Theme.text
                                textFormat: Text.PlainText
                                wrapMode: Text.WrapAnywhere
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
                                Layout.fillWidth: true
                                columns: 2
                                columnSpacing: Theme.operationAddingRowGap
                                rowSpacing: Theme.operationAddingRowGap
                                Text {
                                    text: qsTrId("update.archive")
                                    color: Theme.text
                                    font.pixelSize: Theme.operationCreateBodySize
                                }
                                OperationFrame {
                                    id: archiveFrame
                                    objectName: "updateArchiveFrame"
                                    control: archiveFrame
                                    readOnly: true
                                    Layout.fillWidth: true
                                    implicitHeight: Math.max(Theme.operationCreateFieldHeight, archiveName.implicitHeight + Theme.operationControlVerticalInset * 2)
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.margins: Theme.operationControlVerticalInset
                                        spacing: Theme.operationAddingRowGap
                                        UiIcon {
                                            source: AssetLibrary.fileIcon(root.archiveLabel, false, false)
                                            Layout.preferredWidth: Theme.operationControlSelectIndicatorSize
                                            Layout.preferredHeight: Theme.operationControlSelectIndicatorSize
                                        }
                                        Text {
                                            id: archiveName
                                            objectName: "updateArchiveName"
                                            Layout.fillWidth: true
                                            text: root.archiveLabel
                                            font.family: Theme.userDataFontFamily
                                            textFormat: Text.PlainText
                                            wrapMode: Text.WrapAnywhere
                                            font.pixelSize: Theme.operationCreateBodySize
                                            color: Theme.text
                                            Accessible.name: qsTrId("update.archive") + ": " + text
                                        }
                                    }
                                }
                                Text {
                                    text: qsTrId("update.destination")
                                    color: Theme.text
                                    font.pixelSize: Theme.operationCreateBodySize
                                }
                                OperationFrame {
                                    id: directoryFrame
                                    objectName: "updateDirectoryFrame"
                                    control: directoryFrame
                                    readOnly: true
                                    Layout.fillWidth: true
                                    implicitHeight: Math.max(Theme.operationCreateFieldHeight, directoryName.implicitHeight + Theme.operationControlVerticalInset * 2)
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.margins: Theme.operationControlVerticalInset
                                        spacing: Theme.operationAddingRowGap
                                        UiIcon {
                                            source: AssetLibrary.fileIcon("", true, false)
                                            Layout.preferredWidth: Theme.operationControlSelectIndicatorSize
                                            Layout.preferredHeight: Theme.operationControlSelectIndicatorSize
                                        }
                                        Text {
                                            id: directoryName
                                            objectName: "updateDirectoryName"
                                            Layout.fillWidth: true
                                            text: root.targetLabel
                                            font.family: root.targetDirectory.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                                            textFormat: Text.PlainText
                                            wrapMode: Text.WrapAnywhere
                                            font.pixelSize: Theme.operationCreateBodySize
                                            color: Theme.text
                                            Accessible.name: qsTrId("update.destination") + ": " + text
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Rectangle {
                        objectName: "updateOptionsCard"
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
                            Text {
                                text: qsTrId("update.conflicts")
                                font.pixelSize: Theme.operationCreateBodySize
                                font.bold: true
                                color: Theme.text
                            }
                            OperationSelect {
                                id: copyConflict
                                objectName: "copyConflictPolicy"
                                visible: root.copying
                                Layout.fillWidth: true
                                density: Theme.operationCreateDensity
                                Accessible.name: qsTrId("update.conflicts")
                                model: [qsTrId("ui.391c0a1218e5"), qsTrId("ui.8c0a6ad95b61"), qsTrId("ui.48acdef565d8"), qsTrId("ui.02557cf5252b")]
                            }
                            Text {
                                objectName: "updateConflictNote"
                                Layout.fillWidth: true
                                text: root.copying ? qsTrId("copyEntries.conflicts") : qsTrId("update.hint")
                                font.pixelSize: Theme.operationCreateNoteSize
                                color: Theme.textSecondary
                                wrapMode: Text.Wrap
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
            contentInset: Theme.operationCreateContentInset
            OperationFooterButton { objectName: "updateCancel"; text: qsTrId("update.cancel"); onClicked: root.close() }
            OperationFooterButton {
                objectName: "startUpdate"
                text: root.copying ? qsTrId("desktop.copy") : qsTrId("update.add")
                primary: true
                enabled: (root.copying || root.inputs.length > 0) && root.controller.canUpdateArchive && !root.controller.busy && root.controller.sessionId === root.sourceSession
                onClicked: {
                    if (root.copying) root.controller.confirmCopy(root.copyDraft.token, copyConflict.currentIndex);
                    else root.controller.startUpdate(root.inputs, root.sourceSession, root.targetDirectory, 0);
                }
            }
        }
    }
}
