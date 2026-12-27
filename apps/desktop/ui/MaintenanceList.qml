pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    required property var panel
    Layout.fillWidth: true
    visible: panel.rows.length > 0 && !panel.pending
    implicitHeight: Math.min(6, panel.rows.length) * Theme.operationInputRowHeight + 2
    radius: Theme.operationResultCardRadius
    color: Theme.operationCard
    border.color: Theme.operationCardBorder
    ListView {
        id: list
        anchors.fill: parent
        anchors.margins: 1
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: panel.rows
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: line
            required property var modelData
            width: list.width
            height: Theme.operationInputRowHeight
            spacing: Theme.operationResultCardGap
            OperationCheck {
                objectName: "removeDuplicate"
                visible: panel.duplicates
                Layout.leftMargin: Theme.operationResultCardInset
                density: Theme.operationCreateDensity
                Accessible.name: qsTrId("entry.edit.delete") + " " + (line.modelData.name || "")
                checked: !!panel.removed[line.modelData.id]
                enabled: panel.duplicates && (checked || panel.result.groups[line.modelData.group].some(
                    file => file.id !== line.modelData.id && !panel.removed[file.id]))
                onToggled: {
                    const next = Object.assign({}, panel.removed);
                    next[line.modelData.id] = checked;
                    panel.removed = next;
                }
            }
            OperationPathText {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.leftMargin: panel.duplicates ? 0 : Theme.operationResultCardInset
                text: panel.label(line.modelData)
                font.pixelSize: Theme.confirmationBodySize
                color: Theme.text
            }
            Text {
                Layout.rightMargin: Theme.operationCardInset
                text: panel.status(line.modelData)
                textFormat: Text.PlainText
                font.pixelSize: Theme.confirmationBodySize
                color: (panel.duplicates && panel.removed[line.modelData.id]) ||
                    (panel.mode === 6 && line.modelData.status === "removed") ? Theme.menuDanger : Theme.textSecondary
            }
        }
    }
}
