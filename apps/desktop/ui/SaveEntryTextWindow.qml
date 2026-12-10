pragma ComponentBehavior: Bound
import QtQuick

OperationConfirmationWindow {
    id: root
    objectName: "entrySaveConfirmation"
    required property string filename
    required property string archiveLocation
    required property bool saveAvailable
    property bool decisionMade: false
    signal decided(int choice)
    title: qsTrId("entryView.confirm")
    heading: qsTrId("entryView.confirmHeading").arg(filename)
    message: qsTrId("entryView.confirmMessage").arg(archiveLocation)
    messageUserData: true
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
