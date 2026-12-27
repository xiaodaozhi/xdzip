pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: listRoot
    required property var panel
    Layout.fillWidth: true
    visible: listRoot.panel.rows.length > 0 && !listRoot.panel.pending
    implicitHeight: Math.min(6, listRoot.panel.rows.length) * Theme.operationInputRowHeight + 2
    radius: Theme.operationResultCardRadius
    color: Theme.operationCard
    border.color: Theme.operationCardBorder
    ListView {
        id: list
        anchors.fill: parent
        anchors.margins: 1
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: listRoot.panel.rows
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: line
            required property var modelData
            width: list.width
            height: Theme.operationInputRowHeight
            spacing: Theme.operationResultCardGap
            OperationCheck {
                objectName: "removeDuplicate"
                visible: listRoot.panel.duplicates
                Layout.leftMargin: Theme.operationResultCardInset
                density: Theme.operationCreateDensity
                Accessible.name: qsTrId("entry.edit.delete") + " " + (line.modelData.name || "")
                checked: !!listRoot.panel.removed[line.modelData.id]
                enabled: listRoot.panel.duplicates && (checked || listRoot.panel.result.groups[line.modelData.group].some(
                    file => file.id !== line.modelData.id && !listRoot.panel.removed[file.id]))
                onToggled: {
                    const next = Object.assign({}, listRoot.panel.removed);
                    next[line.modelData.id] = checked;
                    listRoot.panel.removed = next;
                }
            }
            OperationPathText {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.leftMargin: listRoot.panel.duplicates ? 0 : Theme.operationResultCardInset
                text: listRoot.panel.label(line.modelData)
                font.pixelSize: Theme.confirmationBodySize
                color: Theme.text
            }
            Text {
                Layout.rightMargin: Theme.operationCardInset
                text: listRoot.panel.status(line.modelData)
                textFormat: Text.PlainText
                font.pixelSize: Theme.confirmationBodySize
                color: (listRoot.panel.duplicates && listRoot.panel.removed[line.modelData.id]) ||
                    (listRoot.panel.mode === 6 && line.modelData.status === "removed") ? Theme.menuDanger : Theme.textSecondary
            }
        }
    }
}
