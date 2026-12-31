pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

OperationWindow {
    id: root
    objectName: "conflictWindow"
    required property var task
    required property var sizeFormatter
    signal decision(string taskId, string promptId, int policy, bool all)
    property string promptTaskId: ""
    property string promptIdentity: ""
    property string dismissedPrompt: ""
    property bool decisionsAvailable: true
    readonly property bool canDecide: decisionsAvailable && task.status === "waiting" && Boolean(task.promptId) && !task.cancelRequested && !task.terminal
    function presentPrompt(explicitRequest: bool) {
        if (!canDecide) return;
        const key = task.id + "/" + task.promptId;
        if (!explicitRequest && dismissedPrompt === key) return;
        if (promptTaskId !== task.id || promptIdentity !== task.promptId)
            remaining.checked = false;
        promptTaskId = task.id;
        promptIdentity = task.promptId;
        present();
    }
    onTaskChanged: if (visible && (task.id !== promptTaskId || task.promptId !== promptIdentity)) close();
    onCanDecideChanged: if (visible && !canDecide) close();
    onClosing: dismissedPrompt = promptTaskId + "/" + promptIdentity
    readonly property bool archiveCreation: task.creating === true && task.kind !== "move" && task.kind !== "update"
    readonly property real density: Theme.operationExtractDensity
    function unit(value: real): real { return value * density; }
    clientWidth: Theme.operationConflictWidth
    requestedHeight: Math.min(Math.ceil(conflictContent.implicitHeight + footer.implicitHeight), Theme.operationConflictClientHeight, root.screenAvailableHeight - 80)
    title: qsTrId("ui.bbd2a22f3a54")
    ColumnLayout {
        anchors.fill: parent; spacing: root.unit(0)
        ScrollView {
            id: scroll
            Layout.fillWidth: true; Layout.fillHeight: true
            contentWidth: availableWidth; clip: true
            ColumnLayout {
                id: conflictContent
                width: scroll.availableWidth; spacing: Theme.operationHeaderBodyGap
                OperationHeader {
                    Layout.fillWidth: true
                    source: "qrc:/xdzip/assets/conflict-document.png"
                    title: root.archiveCreation ? qsTrId("ui.a3ea7a6ceaff") : qsTrId("ui.5673940d4393")
                    subtitle: qsTrId("ui.25dad65a6ae3")
                }
                ColumnLayout {
                    objectName: "operationHeaderBody"
                    Layout.fillWidth: true; Layout.margins: root.unit(30); Layout.topMargin: 0; spacing: root.unit(16)

                    RowLayout {
                        Layout.fillWidth: true; spacing: root.unit(12)
                        UiIcon { Layout.preferredWidth: root.unit(36); Layout.preferredHeight: root.unit(36); source: AssetLibrary.fileIcon(root.task.promptName || "", false, false) }
                        OperationPathText { objectName: "conflictPath"; Layout.fillWidth: true; text: root.task.promptName || ""; textFormat: Text.PlainText; font.family: Theme.userDataFontFamily; font.pixelSize: 14 * Theme.fontScale; color: Theme.text }
                    }
                    GridLayout {
                        Layout.fillWidth: true; columns: Theme.fontScale > 1.35 ? 1 : 2; columnSpacing: root.unit(16); rowSpacing: root.unit(12)
                        Repeater {
                            model: root.archiveCreation ? [qsTrId("ui.6760b8a159bb"), qsTrId("ui.d1ea7b4cf107")] : [qsTrId("ui.b20339d20b27"), qsTrId("ui.ad893b1fee61")]
                            Rectangle {
                                id: comparisonCard
                                required property string modelData
                                required property int index
                                Layout.fillWidth: true; implicitHeight: Math.max(root.unit(190), comparisonContent.implicitHeight + root.unit(32))
                                color: Theme.taskPanel; border.color: Theme.taskBorder; radius: Theme.controlRadius
                                ColumnLayout {
                                    id: comparisonContent
                                    anchors.fill: parent; anchors.margins: root.unit(16); spacing: root.unit(12)
                                    UiIcon { Layout.alignment: Qt.AlignHCenter; Layout.preferredWidth: root.unit(60); Layout.preferredHeight: root.unit(60); source: AssetLibrary.fileIcon(root.task.promptName || "", false, true) }
                                    Text { Layout.fillWidth: true; text: comparisonCard.modelData; font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); font.bold: true; color: Theme.text; horizontalAlignment: Text.AlignHCenter }
                                    Text { Layout.fillWidth: true; font.family: Theme.userDataFontFamily; text: root.sizeFormatter(comparisonCard.index === 0 ? root.task.existingBytes || "0" : root.task.incomingBytes || "0"); font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density); color: Theme.textSecondary; horizontalAlignment: Text.AlignHCenter }
                                    Text { Layout.fillWidth: true; text: qsTrId("ui.2cbced881b2d"); color: Theme.textSecondary; font.pixelSize: Theme.operationSupportFontSize; horizontalAlignment: Text.AlignHCenter }
                                    Text { Layout.fillWidth: true; font.family: Theme.userDataFontFamily; text: comparisonCard.index === 0 ? root.task.existingModified || "" : root.task.incomingModified || ""; font.pixelSize: Theme.operationSupportFontSize; color: Theme.text; horizontalAlignment: Text.AlignHCenter }
                                }
                            }
                        }
                    }
                    OperationCheck { density: root.density; id: remaining; objectName: "conflictApplyAll"; Layout.fillWidth: true; visible: !root.archiveCreation; text: qsTrId("ui.5a8648b2a130") }
                    InfoRow { objectName: "conflictNotice"; Layout.fillWidth: true; text: !root.task.overwriteAllowed ? qsTrId("ui.baaef55f9a78") : remaining.checked && root.task.kind !== "move" && root.task.kind !== "update" ? qsTrId("conflict.overwriteAll") : qsTrId("ui.6878e39a8fb2"); labelSize: Theme.operationSupportFontSize; iconSize: 20 }
                }
            }
        }
        OperationFooter {
            id: footer
            Layout.fillWidth: true
            OperationFooterButton { objectName: "conflictSkip"; text: root.archiveCreation ? qsTrId("ui.f6e498e6a16d") : qsTrId("ui.fc50a99caae0"); enabled: root.canDecide; onClicked: root.decision(root.promptTaskId, root.promptIdentity, 1, remaining.checked) }
            OperationFooterButton { objectName: "conflictRename"; text: qsTrId("ui.7d590c4f89be"); primary: true; enabled: root.canDecide; onClicked: root.decision(root.promptTaskId, root.promptIdentity, 2, remaining.checked) }
            OperationFooterButton { objectName: "conflictOverwrite"; text: root.archiveCreation ? qsTrId("ui.992f443cf975") : qsTrId("ui.e4b715a60c85"); dangerous: true; enabled: root.canDecide && Boolean(root.task.overwriteAllowed); onClicked: root.decision(root.promptTaskId, root.promptIdentity, 3, remaining.checked) }
        }
    }
}
