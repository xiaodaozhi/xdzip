pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

RowLayout {
    id: bar
    required property string label
    property alias options: codec.model
    property alias currentIndex: codec.currentIndex
    property bool canApply: true
    signal applyRequested(int index)
    signal dismiss()

    spacing: Theme.mainToolbarContentGap
    readonly property real controlHeight: Math.max(codec.implicitHeight, applyButton.implicitHeight, backButton.implicitHeight)

    function focusEncoding() {
        codec.forceActiveFocus();
    }

    Text {
        objectName: "editorEncodingLabel"
        Layout.fillWidth: true
        Layout.maximumWidth: implicitWidth
        Layout.minimumWidth: 0
        text: bar.label
        color: Theme.text
        font.pixelSize: Theme.operationCreateBodySize
        wrapMode: Text.Wrap
    }
    OperationSelect {
        id: codec
        objectName: "editorEncoding"
        alignCapHeight: true
        font.family: Theme.uiFontFamily
        // Allow for layout rounding at fractional display scales.
        Layout.preferredWidth: Math.ceil(widestOption + leftPadding + rightPadding) + 1
        Layout.minimumWidth: Layout.preferredWidth
        Layout.preferredHeight: bar.controlHeight
        Accessible.name: bar.label
    }
    OperationButton {
        id: applyButton
        objectName: bar.visible ? "editorApply" : ""
        Layout.preferredHeight: bar.controlHeight
        enabled: bar.canApply
        text: qsTrId("editor.apply")
        onClicked: bar.applyRequested(codec.currentIndex)
    }
    OperationButton {
        id: backButton
        objectName: bar.visible ? "editorReturn" : ""
        Layout.preferredHeight: bar.controlHeight
        text: qsTrId("editor.back")
        onClicked: bar.dismiss()
    }
    Item { Layout.fillWidth: true }
}
