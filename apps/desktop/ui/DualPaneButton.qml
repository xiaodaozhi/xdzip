pragma ComponentBehavior: Bound
import QtQuick

ArchiveAction {
    id: button
    implicitWidth: Theme.mainIconButtonSize
    implicitHeight: Theme.mainIconButtonSize
    Accessible.name: qsTrId("nav.dual")
    explanation: Accessible.name + " (Ctrl+Shift+D)"
    Rectangle {
        anchors.centerIn: parent
        width: Math.round(Theme.mainViewIconSize)
        height: Math.round(width * 0.82)
        radius: width / 6
        border.color: button.selected ? Theme.accent : Theme.textSecondary
        color: "transparent"
        Rectangle {
            anchors.centerIn: parent
            width: 1
            height: parent.height
            color: parent.border.color
        }
    }
}
