pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: root
    default property alias actions: buttons.data
    readonly property real contentInset: Theme.operationFooterContentInset
    readonly property real verticalInset: Theme.operationFooterVerticalInset
    readonly property real minimumFooterHeight: Theme.operationFooterHeight
    readonly property OperationWindow operationWindow: root.Window.window as OperationWindow
    implicitHeight: Math.max(root.minimumFooterHeight, buttons.implicitHeight + root.verticalInset * 2)
    Layout.minimumHeight: implicitHeight
    Layout.maximumHeight: implicitHeight
    color: operationWindow && operationWindow.frameCornerRadius > 0 ? "transparent" : Theme.surface
    Rectangle { width: parent.width; height: Theme.operationFooterSeparatorHeight; color: Theme.taskBorder }
    RowLayout {
        id: buttons
        objectName: "operationFooterActions"
        anchors.right: parent.right
        anchors.rightMargin: root.contentInset
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, Math.max(0, root.width - 2 * root.contentInset))
        spacing: Theme.operationFooterButtonGap
    }
}
