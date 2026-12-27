pragma ComponentBehavior: Bound
import QtQuick
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "localCopyWindow"
    property var paths: []
    property string target: ""
    property string source: ""
    signal confirmed(var inputs, string destination)
    modality: Qt.WindowModal
    title: qsTrId("desktop.copy")
    heading: qsTrId("panes.confirm").arg(paths.length)
    message: qsTrId("panes.noOverwrite")
    itemPath: DiskPaths.toNativeSeparators(source)
    extraContent: OperationPathText {
        fullPath: DiskPaths.toNativeSeparators(root.target)
        text: qsTrId("copyEntries.to").arg(fullPath)
        color: Theme.text
        font: root.messageItem.font
    }
    function offer(inputs, folder, destination) {
        if (visible) return;
        paths = Array.from(inputs);
        source = folder;
        target = destination;
        present();
        cancel.forceActiveFocus();
    }
    OperationFooterButton {
        id: cancel
        text: qsTrId("common.cancel")
        onClicked: root.close()
    }
    OperationFooterButton {
        objectName: "localCopyAccept"
        primary: true
        text: qsTrId("desktop.copy")
        onClicked: {
            root.confirmed(root.paths, root.target);
            root.close();
        }
    }
}
