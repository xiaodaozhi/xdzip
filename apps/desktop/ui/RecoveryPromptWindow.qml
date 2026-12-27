pragma ComponentBehavior: Bound
import QtQuick
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "recoveryPromptWindow"
    property string source: ""
    signal confirmed(string path)
    modality: Qt.WindowModal
    title: qsTrId("recovery.title")
    heading: qsTrId("recovery.cannotOpen")
    itemPath: DiskPaths.toNativeSeparators(source)
    message: qsTrId("recovery.question")
    function offer(path: string) {
        source = path;
        present();
        cancel.forceActiveFocus();
    }
    onVisibleChanged: if (!visible) source = ""
    OperationFooterButton {
        id: cancel
        objectName: "recoveryPromptCancel"
        text: qsTrId("common.cancel")
        onClicked: root.close()
    }
    OperationFooterButton {
        objectName: "recoveryPromptAccept"
        text: qsTrId("recovery.try")
        primary: true
        onClicked: {
            const path = root.source;
            root.close();
            if (path) root.confirmed(path);
        }
    }
}
