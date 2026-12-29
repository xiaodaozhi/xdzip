pragma ComponentBehavior: Bound
import QtQuick

ArchiveAction {
    id: button
    implicitWidth: Theme.mainIconButtonSize
    implicitHeight: Theme.mainIconButtonSize
    Accessible.name: qsTrId("nav.dual")
    explanation: Accessible.name + " (Ctrl+Shift+D)"
    Rectangle {
        objectName: "dualIconOutline"
        anchors.centerIn: parent
        width: Math.round(Theme.mainViewIconSize)
        height: Math.round(width * 0.82)
        radius: width / 6
        border.color: button.selected ? Theme.accent : Theme.textSecondary
        border.width: Theme.mainDualIconStrokeWidth
        border.pixelAligned: false
        color: "transparent"
        Rectangle {
            objectName: "dualIconDivider"
            anchors.centerIn: parent
            width: parent.border.width
            height: parent.height
            color: parent.border.color
        }
    }
}
