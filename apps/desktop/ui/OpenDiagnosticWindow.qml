pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "openDiagnosticWindow"
    required property var controller
    property string source: ""
    property string code: ""
    readonly property bool diskImage: /\.vhdx?$/i.test(source)
    readonly property bool ghostImage: /\.gho$/i.test(source) && (Qt.platform.os === "linux" || Qt.platform.os === "windows")
    property string stage: ""
    property bool importing: false
    property bool cancelling: false
    property var paths: ({})
    onVisibleChanged: {
        if (!visible && importing)
            controller.cancelGhostImport();
    }
    property var form
    function retry() {
        close();
        controller.openPath(source);
    }
    property var report: ({})
    readonly property var rows: report.rows || []
    modality: Qt.WindowModal
    title: qsTrId("diagnostic.title")
    heading: title
    function offer() {
        if (visible || !controller.openErrorCode || controller.busy) return;
        source = controller.sourcePath;
        code = controller.openErrorCode;
        message = code === "missing_volume" ? "" : controller.message;
        itemPath = DiskPaths.toNativeSeparators(source);
        report = {};
        if (!importing) {
            paths = {};
            stage = "";
        }
        present();
        controller.diagnoseVolumes();
    }
    Connections {
        target: root.controller
        function onGhostStatus(state) {
            root.stage = state;
            if (state === "done" || state === "failed" || state === "missing") {
                root.importing = false;
                if (root.cancelling && state !== "done")
                    root.stage = "cancelled";
                root.cancelling = false;
                if (state === "done")
                    root.close();
            }
        }
        function onVolumeReport(report) {
            if (root.visible && root.source === root.controller.sourcePath)
                root.report = report;
        }
    }
    extraContent: ColumnLayout {
        id: contentForm
        Component.onCompleted: root.form = contentForm
        readonly property bool ready: root.importing ? !root.cancelling : Boolean(root.paths.ghost && root.paths.boot && root.paths.output
                    && capacity.acceptableInput && (!part.length || part.acceptableInput) && secret.acceptableInput
                    && root.source === root.controller.sourcePath && !root.controller.busy)
        function startImport() {
            if (root.importing) {
                root.cancelling = true;
                root.controller.cancelGhostImport();
                return;
            }
            root.stage = "check";
            root.importing = root.controller.importGhost({ image: root.source, ghost: root.paths.ghost,
                boot: root.paths.boot, output: root.paths.output, capacity: capacity.text,
                partition: part.text, type: format.currentText.toLowerCase(), password: secret.text });
            secret.clear();
            if (!root.importing)
                root.stage = "failed";
        }
        spacing: Theme.confirmationSectionGap
        OperationButton {
            visible: root.diskImage
            objectName: "selectParentDisk"
            Layout.fillWidth: true
            text: qsTrId("image.parent")
            enabled: !root.controller.busy && root.source === root.controller.sourcePath
            onClicked: {
                const path = root.controller.chooseImageFile("parent", root);
                if (path) {
                    root.close();
                    root.controller.retryWithParent(path);
                }
            }
        }
        ColumnLayout {
            visible: root.ghostImage
            Layout.fillWidth: true
            spacing: Theme.operationResultCardGap
            Text {
                Layout.fillWidth: true
                text: qsTrId("image.requirements")
                font: root.messageItem.font
                color: Theme.textSecondary
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
            }
            Repeater {
                model: ["ghost", "boot", "output"]
                delegate: RowLayout {
                    id: fileRow
                    required property string modelData
                    Layout.fillWidth: true
                    spacing: Theme.operationResultCardGap
                    OperationButton {
                        enabled: !root.importing
                        text: fileRow.modelData === "ghost" ? "Ghost.exe" : fileRow.modelData === "boot" ? "FreeDOS (.img)" : qsTrId("image.output")
                        onClicked: {
                            const value = root.controller.chooseImageFile(fileRow.modelData, root);
                            if (value) {
                                const paths = Object.assign({}, root.paths);
                                paths[fileRow.modelData] = value;
                                root.paths = paths;
                            }
                        }
                    }
                    OperationPathText {
                        Layout.fillWidth: true
                        text: DiskPaths.toNativeSeparators(root.paths[fileRow.modelData] || "")
                        font: root.messageItem.font
                        color: Theme.text
                    }
                }
            }
            OperationField {
                id: capacity
                objectName: "imageCapacity"
                Layout.fillWidth: true
                enabled: !root.importing
                placeholderText: qsTrId("image.capacity")
                Accessible.name: placeholderText
                validator: IntValidator { bottom: 8; top: 2097149; locale: "C" }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.operationResultCardGap
                OperationField {
                    id: part
                    objectName: "imagePartition"
                    Layout.fillWidth: true
                    enabled: !root.importing
                    placeholderText: qsTrId("image.partition")
                    Accessible.name: placeholderText
                    validator: IntValidator { bottom: 1; top: 128; locale: "C" }
                }
                OperationSelect {
                    id: format
                    visible: part.length > 0
                    enabled: !root.importing
                    model: ["FAT16", "NTFS", "FAT32"]
                    Accessible.name: currentText
                }
            }
            OperationField {
                id: secret
                objectName: "imagePassword"
                Layout.fillWidth: true
                enabled: !root.importing
                placeholderText: qsTrId("password.label")
                Accessible.name: placeholderText
                echoMode: TextInput.Password
                onVisibleChanged: if (!visible) clear()
                Connections {
                    target: root
                    function onVisibleChanged() {
                        if (!root.visible)
                            secret.clear();
                    }
                }
                maximumLength: 10
                validator: RegularExpressionValidator { regularExpression: /[a-zA-Z0-9]{0,10}/ }
            }
            Text {
                objectName: "imageStatus"
                visible: root.stage !== ""
                Layout.fillWidth: true
                font: root.messageItem.font
                wrapMode: Text.Wrap
                color: Theme.text
                textFormat: Text.PlainText
                Accessible.role: Accessible.AlertMessage
                text: root.stage === "missing" ? qsTrId("image.missing")
                    : root.stage === "failed" ? qsTrId("image.failed")
                    : root.stage === "copy" ? qsTrId("copyEntries.progress")
                    : root.stage === "restore" ? qsTrId("recovery.saving")
                    : root.stage === "publish" ? qsTrId("image.publish")
                    : root.stage === "cancelled" ? qsTrId("ui.a37778f17c5f")
                    : root.stage === "done" ? qsTrId("ui.c0b3fbff51cc") : qsTrId("image.checking")
            }
            OperationButton {
                Layout.alignment: Qt.AlignRight
                enabled: !root.importing && !root.controller.busy && root.source === root.controller.sourcePath
                text: qsTrId("diagnostic.rescan")
                onClicked: root.retry()
            }
        }
        DiagnosticPanel {
            Layout.fillWidth: true
            code: root.code
            volumes: root.rows.length > 0
        }
        Rectangle {
            Layout.fillWidth: true
            visible: root.rows.length > 0
            implicitHeight: list.implicitHeight + Theme.operationResultCardInset * 2
            radius: Theme.operationResultCardRadius
            color: Theme.operationCard
            border.color: Theme.operationCardBorder
            ColumnLayout {
                id: list
                anchors.fill: parent
                anchors.margins: Theme.operationResultCardInset
                spacing: Theme.operationResultCardGap
                Repeater {
                    model: root.rows
                    delegate: RowLayout {
                        id: row
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Theme.operationResultCardGap
                        OperationPathText {
                            Layout.fillWidth: true
                            text: row.modelData.name
                            color: Theme.text
                            font: Qt.font({ family: Theme.userDataFontFamily, pixelSize: root.messageItem.font.pixelSize })
                        }
                        Text {
                            Layout.maximumWidth: list.width * 0.6
                            wrapMode: Text.Wrap
                            textFormat: Text.PlainText
                            text: row.modelData.state === "found" ? qsTrId("diagnostic.found")
                                : row.modelData.state === "missing" ? qsTrId("diagnostic.missing")
                                : row.modelData.state === "size" ? qsTrId("diagnostic.size")
                                : row.modelData.state === "name" ? qsTrId("diagnostic.name")
                                : qsTrId("diagnostic.unreadable")
                            font: root.messageItem.font
                            color: row.modelData.state === "found" ? Theme.textSecondary : Theme.menuDanger
                        }
                    }
                }
            }
        }
        Text {
            Layout.fillWidth: true
            visible: Boolean(root.report.unknown || root.report.failed)
            text: root.report.failed ? qsTrId("diagnostic.unreadable") : qsTrId("diagnostic.unknownEnd")
            font: root.messageItem.font
            textFormat: Text.PlainText
            color: Theme.textSecondary
            wrapMode: Text.Wrap
        }
        OperationButton {
            Layout.alignment: Qt.AlignRight
            text: qsTrId("recovery.open")
            enabled: root.source === root.controller.sourcePath
            onClicked: root.controller.openSourceFolder()
        }
    }
    OperationFooterButton {
        text: qsTrId("ui.3fd47edce45b")
        onClicked: root.close()
    }
    OperationFooterButton {
        objectName: root.ghostImage ? "imageImport" : "rescanVolumesButton"
        primary: true
        text: !root.ghostImage ? qsTrId("diagnostic.rescan")
            : root.importing ? qsTrId("common.cancel") : qsTrId("image.import")
        enabled: root.ghostImage ? Boolean(root.form && root.form.ready)
            : !root.importing && !root.controller.busy && root.source === root.controller.sourcePath
        onClicked: root.ghostImage ? root.form.startImport() : root.retry()
    }
}
