pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

IntentCheckBox {
    id: root
    focusPolicy: Qt.StrongFocus
    property bool radioStyle: false
    property string trailingText: ""
    property real density: 1
    readonly property real indicatorSize: Theme.operationControlIndicatorSize * (radioStyle ? 1 : density)
    readonly property bool customAccent: !!Theme.activeAccent && checked
    property real indicatorSlotSize: indicatorSize
    autoExclusive: radioStyle
    hoverEnabled: true
    padding: 0
    spacing: Theme.operationControlGap * density
    implicitHeight: Math.max(indicatorSlotSize, 28 * density, contentItem.implicitHeight + 4 * density)
    indicator: Item {
        objectName: root.objectName ? root.objectName + "Indicator" : ""
        x: root.leftPadding
        y: (root.height - height) / 2
        width: root.indicatorSlotSize
        height: width
        Rectangle {
            anchors.centerIn: parent
            width: root.indicatorSize; height: width
            radius: root.radioStyle ? width / 2 : 4 * root.density
            color: root.customAccent && !root.radioStyle ? Theme.accent
                   : root.checked || root.radioStyle ? "transparent" : Theme.surface
            border.width: root.customAccent || (!root.checked && !root.radioStyle) ? 1 : 0
            border.color: root.checked || root.hovered ? Theme.accentIndicator : Theme.textSecondary
            UiIcon {
                visible: !root.customAccent && (root.radioStyle || root.checked)
                anchors.centerIn: parent
                width: parent.width * 24 / 19; height: width
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + (root.radioStyle ? (root.checked ? "radio-selected.png" : "radio-unselected.png") : "check-selected.png")
            }
            Rectangle {
                visible: root.customAccent && root.radioStyle
                anchors.centerIn: parent
                width: parent.width * 0.57
                height: width
                radius: width / 2
                color: Theme.accentIndicator
            }
            UiIcon {
                visible: root.customAccent && !root.radioStyle
                anchors.centerIn: parent
                width: parent.width
                height: width
                source: "qrc:/xdzip/assets/" + (Theme.accentUsesDarkForeground ? "light" : "dark") + "/check.png"
            }
        }
    }
    contentItem: RowLayout {
        spacing: 0
        Item { implicitWidth: root.indicator.width + root.spacing; implicitHeight: 1 }
        OperationFieldLabel {
            alignCapHeight: true
            objectName: root.objectName ? root.objectName + "Label" : ""
            Layout.fillWidth: true
            text: root.text
            font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
            color: root.enabled ? Theme.text : Theme.textSecondary
        }
        OperationFieldLabel {
            alignCapHeight: true
            objectName: root.objectName ? root.objectName + "Count" : ""
            visible: root.trailingText.length > 0
            Layout.leftMargin: 12
            Layout.minimumWidth: implicitWidth
            wrapMode: Text.NoWrap
            text: root.trailingText
            font.family: Theme.userDataFontFamily
            font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
            color: Theme.textSecondary
            horizontalAlignment: Text.AlignRight
        }
    }
}
