pragma ComponentBehavior: Bound
import QtQuick

OperationConfirmationWindow {
    id: root
    objectName: "entrySaveConfirmation"
    required property string archiveLocation
    required property bool saveAvailable
    property bool decisionMade: false
    signal decided(int choice)
    title: qsTrId("entryView.confirm")
    heading: qsTrId("entryView.confirmHeading")
    itemPath: archiveLocation
    property string undoNotice: ""
    message: qsTrId("entryView.confirmMessage") + (undoNotice ? "\n" + undoNotice : "")
    extraContent: copyAction
    Component {
        id: copyAction
        Row {
            OperationButton {
                objectName: "saveTextCopy"
                text: qsTrId("editing.copyFirst")
                onClicked: root.finish(3)
            }
        }
    }
    function ask() {
        decisionMade = false;
        present();
        cancelButton.forceActiveFocus();
    }
    function finish(choice: int) {
        decisionMade = true;
        close();
        decided(choice);
    }
    onClosing: if (!decisionMade) decided(0)
    OperationFooterButton {
        id: cancelButton
        text: qsTrId("common.cancel")
        onClicked: root.finish(0)
    }
    OperationFooterButton {
        text: qsTrId("entryView.discard")
        onClicked: root.finish(1)
    }
    OperationFooterButton {
        text: qsTrId("entryView.save")
        primary: true
        enabled: root.saveAvailable
        onClicked: root.finish(2)
    }
}
