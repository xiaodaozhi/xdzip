import QtQuick

IntentCheckBox {
    id: control
    padding: 0
    implicitWidth: Theme.mainCheckboxSize
    implicitHeight: Theme.mainCheckboxSize
    hoverEnabled: true
    contentItem: Item {}
    indicator: Rectangle {
        width: Theme.mainCheckboxSize
        height: Theme.mainCheckboxSize
        anchors.centerIn: parent
        radius: Theme.mainUnits(3.3)
        color: control.checkState === Qt.Unchecked ? (control.down ? Theme.controlPressed : control.hovered ? Theme.controlHover : Theme.surface) : Theme.accent
        border.width: 1
        border.color: control.hovered || control.checkState !== Qt.Unchecked ? Theme.accentIndicator : Theme.textSecondary
        UiIcon {
            anchors.fill: parent
            visible: control.checkState === Qt.Checked
            source: "qrc:/xdzip/assets/" + (Theme.accentUsesDarkForeground ? "light" : "dark") + "/check.png"
        }
        Rectangle {
            objectName: "partialSelectionMark"
            width: parent.width * 0.55
            height: Theme.mainUnits(2.5)
            // Center anchors can round the center of a fractional-size indicator.
            x: (parent.width - width) / 2
            y: (parent.height - height) / 2
            antialiasing: true
            color: Theme.accentText
            visible: control.checkState === Qt.PartiallyChecked
        }
    }
}
