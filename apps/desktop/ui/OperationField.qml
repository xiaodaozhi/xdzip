import QtQuick
import QtQuick.Controls

TextField {
    id: root
    property real density: 1
    property bool framed: true
    // Show the resolved destination while retaining an editable base directory.
    property string previewText: ""
    readonly property bool showPreview: !activeFocus && previewText.length > 0
        && (previewText !== text || previewMetrics.advanceWidth > previewMetrics.elideWidth)
    font.family: Theme.userDataFontFamily
    font.pixelSize: Math.round(Theme.operationBodySize * density)
    color: root.showPreview ? "transparent" : Theme.text
    placeholderTextColor: Theme.textSecondary
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentText
    selectByMouse: true
    leftPadding: root.framed ? Theme.operationControlFieldTextInset : 0
    rightPadding: root.framed ? Theme.operationControlFieldTextInset : 0
    implicitHeight: root.framed ? Math.max(Theme.operationFieldHeight * root.density, contentHeight + 16 * root.density) : contentHeight
    TextInput {
        visible: root.showPreview
        anchors.fill: parent
        // Match the editor's glyph placement and pixel rounding at every scale.
        enabled: false
        Accessible.ignored: true
        leftPadding: root.leftPadding
        rightPadding: root.rightPadding
        topPadding: root.topPadding
        bottomPadding: root.bottomPadding
        horizontalAlignment: root.horizontalAlignment
        verticalAlignment: root.verticalAlignment
        font: root.font
        renderType: root.renderType
        color: Theme.text
        text: previewMetrics.elidedText
        TextMetrics {
            id: previewMetrics
            font: root.font
            text: root.previewText
            elide: Qt.ElideMiddle
            elideWidth: Math.max(0, root.width - root.leftPadding - root.rightPadding)
        }
    }
    background: OperationFrame {
        objectName: root.objectName + "Background"
        control: root
        framed: root.framed
        readOnly: root.readOnly
        hovered: root.hovered
    }
}
