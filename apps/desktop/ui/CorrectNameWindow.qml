pragma ComponentBehavior: Bound
import QtQuick
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "correctNameWindow"
    required property var controller
    property string session: ""
    property string leaf: ""
    modality: Qt.WindowModal
    title: qsTrId("inspect.rename")
    heading: title
    message: qsTrId("inspect.confirm")
    extraContent: OperationPathText {
        text: root.leaf
        color: Theme.text
        font: root.messageItem.font
    }
    function offer() {
        if (visible || !controller.suggestedName) return;
        session = controller.sessionId;
        itemPath = DiskPaths.toNativeSeparators(controller.sourcePath);
        leaf = controller.suggestedName;
        present();
        cancel.forceActiveFocus();
    }
    OperationFooterButton {
        id: cancel
        objectName: "correctNameCancel"
        text: qsTrId("common.cancel")
        onClicked: root.close()
    }
    OperationFooterButton {
        objectName: "correctNameAccept"
        primary: true
        text: qsTrId("inspect.rename")
        enabled: root.session === root.controller.sessionId && !root.controller.busy
        onClicked: if (root.controller.correctName(root.session, root.leaf)) root.close()
    }
}
