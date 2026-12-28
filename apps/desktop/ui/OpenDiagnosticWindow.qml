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
        present();
        controller.diagnoseVolumes();
    }
    Connections {
        target: root.controller
        function onVolumeReport(report) {
            if (root.visible && root.source === root.controller.sourcePath)
                root.report = report;
        }
    }
    extraContent: ColumnLayout {
        spacing: Theme.confirmationSectionGap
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
        objectName: "rescanVolumesButton"
        primary: true
        text: qsTrId("diagnostic.rescan")
        enabled: !root.controller.busy && root.source === root.controller.sourcePath
        onClicked: {
            root.close();
            root.controller.openPath(root.source);
        }
    }
}
