pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: root
    default property alias actions: buttons.data
    property real contentInset: Theme.operationProgressContentInset
    property real verticalInset: 12
    property real minimumFooterHeight: Theme.operationFooterHeight
    readonly property OperationWindow operationWindow: root.Window.window as OperationWindow
    implicitHeight: Math.max(root.minimumFooterHeight, buttons.implicitHeight + root.verticalInset * 2)
    color: operationWindow && operationWindow.frameCornerRadius > 0 ? "transparent" : Theme.surface
    Rectangle { width: parent.width; height: 1; color: Theme.taskBorder }
    RowLayout {
        id: buttons
        objectName: "operationFooterActions"
        anchors.right: parent.right
        anchors.rightMargin: root.contentInset
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, Math.max(0, root.width - 2 * root.contentInset))
        spacing: 10
    }
}
