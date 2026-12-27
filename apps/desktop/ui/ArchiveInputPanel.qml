// apps/desktop/ui/ArchiveInputPanel.qml
import "DiskPaths.js" as DiskPaths

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: root
    required property var controller
    required property Window dialogOwner
    property string namePrefix: "create"
    property string heading: qsTrId("ui.ad9daebe00dc")
    property bool active: dialogOwner.visible
    property var inputs: []
    property string requestedKey: ""
    property bool reviewAddition: false
    signal reviewRequested(var paths)
    readonly property var inputPaths: inputs.map(item => item.path)
    readonly property real rowHeight: Theme.operationInputRowHeight
    function baseName(path: string): string {
        return path.replace(/\\/g, "/").split("/").pop();
    }
    function formatInputSize(value: var): string {
        const bytes = Number(value || 0);
        return bytes >= 1000000 ? (bytes / 1000000).toFixed(1) + " MB" : bytes >= 1000 ? Math.round(bytes / 1000) + " KB" : bytes + " B";
    }
    readonly property string inputSummary: {
        const files = inputs.filter(item => !item.directory);
        const directories = inputs.length - files.length;
        const parts = [];
        if (files.length)
            parts.push(qsTrId("ui.2e84a56c5f19", Number(files.length)));
        if (directories)
            parts.push(qsTrId("ui.43a28a01147e", Number(directories)));
        if (files.length && files.every(item => item.known))
            parts.push(formatInputSize(files.reduce((total, item) => total + Number(item.sizeBytes || 0), 0)));
        else if (files.length)
            parts.push(qsTrId("ui.db436a950681"));
        if (directories)
            parts.push(qsTrId("ui.2ad1d92b2858"));
        return parts.length ? parts.join(qsTrId("common.separator")) : qsTrId("ui.02256d747caf");
    }
    function addInputPaths(paths: var, directory: bool) {
        const next = inputs.slice();
        let added = false;
        // Native multi-selection can be large; deduplicate in one pass.
        const selected = new Set(next.map(item => item.path));
        for (let i = 0; i < paths.length; ++i) {
            const path = String(paths[i]);
            if (!selected.has(path)) {
                next.push({
                    path,
                    name: baseName(path),
                    directory
                });
                selected.add(path);
                added = true;
            }
        }
        if (added) inputs = next;
    }
    function setInputPaths(paths: var) {
        inputs = [];
        addInputPaths(paths, false);
    }
    function removeInput(index: int) {
        inputs = inputs.filter((_, i) => i !== index);
    }
    function requestPreview(force: bool) {
        if (!active) return;
        const key = JSON.stringify(reviewAddition ? inputPaths : inputPaths.slice(0, 256));
        if (!force && requestedKey === key) return;
        requestedKey = key;
        if (reviewAddition) {
            reviewRequested(inputPaths);
        } else {
            controller.inspectCreationInputs(inputPaths);
            applyMetadata();
        }
    }
    function applyMetadata() {
        if (!active) return;
        const metadata = new Map();
        for (const item of controller.creationInputs) metadata.set(item.path, item);
        let changed = false;
        const next = inputs.map(item => {
            if (!metadata.has(item.path)) return item;
            const merged = Object.assign({}, item, metadata.get(item.path));
            if (JSON.stringify(merged) === JSON.stringify(item)) return item;
            changed = true;
            return merged;
        });
        if (changed) inputs = next;
    }
    onInputPathsChanged: requestPreview(false)
    onActiveChanged: if (active) requestPreview(true)
    Connections {
        target: root.controller
        function onCreationInputsChanged() { root.applyMetadata(); }
    }
    implicitHeight: sourceContent.implicitHeight + Theme.operationCreateCardInset * 2
    color: Theme.operationCard
    border.color: Theme.operationCardBorder
    radius: Theme.operationAddingCardRadius
    ColumnLayout {
        id: sourceContent
        anchors.fill: parent
        anchors.margins: Theme.operationCreateCardInset
        spacing: Theme.operationAddingSourceContentGap

        RowLayout {
            objectName: root.namePrefix + "InputHeader"
            Layout.fillWidth: true
            spacing: Theme.operationAddingRowGap

            Text {
                objectName: root.namePrefix + "InputHeading"
                Layout.fillWidth: true
                text: root.heading
                wrapMode: Text.Wrap
                font.pixelSize: Theme.operationCreateBodySize
                font.bold: true
                color: Theme.text
            }
            OperationAction {
                objectName: root.namePrefix + "AddFiles"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.maximumWidth: implicitWidth
                wrapLabel: true
                text: qsTrId("ui.ad9daebe00dc")
                primary: true
                actionIcon: AssetLibrary.fileIcon("", false, false)
                enabled: root.controller.inputActionsEnabled
                onClicked: root.addInputPaths(root.controller.chooseCreationInputs(false, root.dialogOwner), false)
            }
            OperationAction {
                objectName: root.namePrefix + "AddDirectories"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.maximumWidth: implicitWidth
                wrapLabel: true
                text: qsTrId("ui.45da2d9c85d1")
                actionIcon: AssetLibrary.fileIcon("", true, false)
                enabled: root.controller.inputActionsEnabled
                onClicked: root.addInputPaths(root.controller.chooseCreationInputs(true, root.dialogOwner), true)
            }
        }
        Rectangle {
            objectName: root.namePrefix + "InputSurface"
            Layout.fillWidth: true
            visible: inputList.count > 0
            implicitHeight: inputList.implicitHeight + Theme.operationAddingSourceListVerticalInset * 2
            color: Theme.surface
            border.color: Theme.operationCardBorder
            radius: Theme.operationAddingCardRadius

            ListView {
                id: inputList
                objectName: root.namePrefix + "InputList"
                anchors.fill: parent
                anchors.leftMargin: Theme.operationAddingSourceListInset
                anchors.rightMargin: Theme.operationAddingSourceListInset
                anchors.topMargin: Theme.operationAddingSourceListVerticalInset
                anchors.bottomMargin: Theme.operationAddingSourceListVerticalInset
                implicitHeight: Math.min(Theme.operationAddingSourceListMaximumHeight, count * root.rowHeight)
                clip: true
                model: root.inputs
                ScrollBar.vertical: ScrollBar {
                    policy: ScrollBar.AsNeeded
                }
                delegate: Rectangle {
                    id: inputRow
                    objectName: root.namePrefix + "InputRow-" + index
                    required property var modelData
                    required property int index
                    width: inputList.width
                    height: root.rowHeight
                    color: rowHover.hovered ? Theme.controlHover : Theme.surface
                    Rectangle {
                        objectName: inputRow.objectName + "Divider"
                        visible: inputRow.index < inputList.count - 1
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        height: 1
                        color: Theme.operationCardBorder
                    }
                    HoverHandler {
                        id: rowHover
                    }
                    RowLayout {
                        anchors.fill: parent
                        spacing: Theme.operationAddingRowGap
                        UiIcon {
                            source: AssetLibrary.fileIcon(inputRow.modelData.name, inputRow.modelData.directory, false)
                            Layout.preferredWidth: Theme.operationAddingSourceIconSize
                            Layout.preferredHeight: Theme.operationAddingSourceIconSize
                        }
                        OperationPathText {
                            Layout.fillWidth: true
                            objectName: root.namePrefix + "InputName-" + inputRow.index
                            text: inputRow.modelData.name
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.operationCreateBodySize
                            color: Theme.text
                            fullPath: DiskPaths.toNativeSeparators(inputRow.modelData.path || "")
                            Accessible.description: fullPath
                        }
                        Text {
                            objectName: root.namePrefix + "InputSize-" + inputRow.index
                            visible: inputRow.modelData.known === true
                            text: root.formatInputSize(inputRow.modelData.sizeBytes)
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.operationCreateNoteSize
                            color: Theme.textSecondary
                            horizontalAlignment: Text.AlignRight
                        }
                        OperationRemoveButton {
                            objectName: root.namePrefix + "RemoveInput-" + inputRow.index
                            entryName: inputRow.modelData.name
                            enabled: root.controller.inputActionsEnabled
                            onClicked: root.removeInput(inputRow.index)
                        }
                    }
                }
            }
        }
        Text {
            objectName: root.namePrefix + "InputSummary"
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: root.inputSummary
            font.family: Theme.userDataFontFamily
            font.pixelSize: Theme.operationCreateNoteSize
            color: Theme.textSecondary
        }
    }
}
