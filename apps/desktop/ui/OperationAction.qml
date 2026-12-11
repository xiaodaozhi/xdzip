pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

OperationButton {
    id: root
    required property url actionIcon
    property real iconSize: 16
    contentItem: Item {
        implicitWidth: group.implicitWidth
        implicitHeight: group.implicitHeight
        RowLayout {
            id: group
            anchors.centerIn: parent
            width: root.wrapLabel ? Math.min(parent.width, implicitWidth) : implicitWidth
            spacing: 6
            UiIcon {
                source: root.actionIcon
                Layout.preferredWidth: root.iconSize
                Layout.preferredHeight: root.iconSize
                opacity: root.enabled ? 1 : .5
            }
            Text {
                Layout.fillWidth: true
                text: root.text
                textFormat: Text.PlainText
                wrapMode: root.wrapLabel ? Text.Wrap : Text.NoWrap
                font.pixelSize: root.labelSize
                color: !root.enabled ? Theme.textSecondary : root.primary ? Theme.accentText : Theme.text
            }
        }
    }
}
