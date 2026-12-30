pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

EntryFloatingBar {
    id: bar
    required property string label
    property alias options: codec.model
    property alias currentIndex: codec.currentIndex
    property bool canApply: true
    signal applyRequested(int index)
    closeObjectName: "editorEncodingClose"
    closeName: qsTrId("shell.close")
    implicitWidth: row.implicitWidth + 2 * Theme.entryViewerFindPanelInset
    implicitHeight: row.implicitHeight + 2 * Theme.entryViewerFindPanelInset

    function focusEncoding() {
        codec.forceActiveFocus();
    }

    RowLayout {
        id: row
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.margins: Theme.entryViewerFindPanelInset
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.entryViewerFindGap

        Text {
            objectName: "editorEncodingLabel"
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: bar.label
            color: Theme.text
            font.pixelSize: Theme.mainToolbarSize
            wrapMode: Text.Wrap
        }
        OperationSelect {
            id: codec
            objectName: "editorEncoding"
            alignCapHeight: true
            font.family: Theme.uiFontFamily
            font.pixelSize: Theme.mainToolbarSize
            Layout.preferredWidth: Math.ceil(widestOption + leftPadding + rightPadding) + 1
            Layout.minimumWidth: Layout.preferredWidth
            Layout.preferredHeight: bar.controlHeight
            Accessible.name: bar.label
            background: OperationFrame {
                control: codec
                hovered: codec.hovered
                pressed: codec.down
                outlineColor: codec.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
            }
        }
        ArchiveAction {
            id: applyButton
            objectName: bar.visible ? "editorApply" : ""
            implicitWidth: Theme.mainTabControlSize
            implicitHeight: bar.controlHeight
            enabled: bar.canApply
            asset: "check"
            explanation: qsTrId("editor.apply")
            Accessible.name: explanation
            onClicked: bar.applyRequested(codec.currentIndex)
            containmentMask: QtObject {
                function contains(p: point): bool { return bar.containsActionPoint(applyButton, p); }
            }
        }
    }
}
