pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import Xdzip.Settings 1.0

ColumnLayout {
    id: root
    required property string code
    property string subject: ""
    property bool canOpen: false
    property bool volumes: false
    signal openRequested()
    spacing: Theme.operationResultCardGap
    readonly property string advice: {
        if (volumes || code === "missing_volume") return qsTrId("diagnostic.volumes");
        switch (code) {
        case "file_busy": return qsTrId("diagnostic.unlock");
        case "source_access_denied":
        case "destination_access_denied": return qsTrId("diagnostic.permission");
        case "wrong_password":
        case "invalid_password":
        case "password_required": return qsTrId("diagnostic.password");
        case "damaged_zip":
        case "integrity_error": return qsTrId("diagnostic.damage");
        case "space_low": return qsTrId("diagnostic.low");
        case "space_unavailable": return qsTrId("diagnostic.unavailable");
        case "disk_full": return qsTrId("diagnostic.space");
        default: return qsTrId("diagnostic.unknown");
        }
    }
    // Only machine codes and fixed translations are safe to copy.
    readonly property string safeCode: /^[a-z][a-z0-9_]{0,63}$/.test(code) ? code : "unknown"
    readonly property string report: "XDZip [" + safeCode + "]\n" + advice
    OperationPathText {
        Layout.fillWidth: true
        visible: text.length > 0
        text: root.subject
        font.family: Theme.userDataFontFamily
        font.pixelSize: Theme.operationResultNoteSize
        color: Theme.text
    }
    Text {
        Layout.fillWidth: true
        text: root.advice
        textFormat: Text.PlainText
        color: Theme.textSecondary
        wrapMode: Text.Wrap
        font.pixelSize: Theme.operationResultNoteSize
    }
    RowLayout {
        Layout.fillWidth: true
        visible: root.canOpen || !["space_low", "space_unavailable"].includes(root.code)
        spacing: Theme.operationResultCardGap
        Text {
            Layout.fillWidth: true
            text: root.canOpen ? "" : root.safeCode
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: Theme.textSecondary
            font.pixelSize: Theme.operationResultNoteSize
        }
        OperationButton {
            objectName: "copyDiagnosticButton"
            text: root.canOpen ? qsTrId("ui.aee023c587c7") : qsTrId("diagnostic.copy")
            onClicked: {
                if (root.canOpen) root.openRequested();
                else AppSettings.copyPath(root.report);
            }
        }
    }
}
