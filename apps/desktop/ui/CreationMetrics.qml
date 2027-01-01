pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import Xdzip.Settings 1.0

ColumnLayout {
    id: root
    required property var results
    readonly property var completed: results.filter(item => item.status === "succeeded" && !item.outcomeUncertain)
    readonly property bool available: completed.length > 0 && completed.every(item =>
        [item.declaredBytes, item.writtenBytes, item.elapsedMs].every(value => /^\d+$/.test(String(value))))
    readonly property real original: sum("declaredBytes")
    readonly property real output: sum("writtenBytes")
    readonly property real elapsed: sum("elapsedMs")
    readonly property var language: Qt.locale(AppSettings.activeLanguage)
    readonly property string ratio: original > 0 ? (output * 100 / original).toLocaleString(language, "f", 1) + "%" : "—"
    function sum(key) {
        return available ? completed.reduce((n, item) => n + Number(item[key]), 0) : 0;
    }
    function bytes(value) {
        return value.toLocaleString(language, "f", 0) + " B";
    }
    visible: available
    spacing: Theme.mainToolbarContentGap
    Text {
        visible: root.completed.length < root.results.length
        Layout.fillWidth: true
        text: qsTrId("create.successOnly")
        color: Theme.textSecondary
        font.pixelSize: Theme.operationCreateNoteSize
        wrapMode: Text.Wrap
    }
    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: Theme.mainToolbarGroupGap
        rowSpacing: Theme.mainToolbarContentGap
        Repeater {
            model: [
                qsTrId("analysis.original"), root.bytes(root.original),
                qsTrId("analysis.packed"), root.bytes(root.output),
                root.original >= root.output ? qsTrId("create.saved") : qsTrId("create.grew"),
                root.bytes(Math.abs(root.original - root.output)),
                qsTrId("analysis.ratio"), root.ratio,
                qsTrId("integrity.elapsed"), root.elapsed < 1000 ? root.elapsed + " ms"
                    : (root.elapsed / 1000).toLocaleString(root.language, "f", 2) + " s"
            ]
            delegate: Text {
                required property int index
                required property string modelData
                Layout.fillWidth: index % 2 === 0
                Layout.alignment: (index % 2 ? Qt.AlignRight : Qt.AlignLeft) | Qt.AlignVCenter
                text: modelData
                textFormat: Text.PlainText
                color: index % 2 ? Theme.text : Theme.textSecondary
                font.pixelSize: Theme.operationCreateBodySize
                wrapMode: index % 2 ? Text.NoWrap : Text.Wrap
            }
        }
    }
}
