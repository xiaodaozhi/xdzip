import QtQuick
import QtQuick.Controls

TextField {
    id: root
    property real density: 1
    property alias alignWithButton: metrics.alignCapHeight
    property bool framed: true
    // Show the resolved destination while retaining an editable base directory.
    property string previewText: ""
    readonly property bool showPreview: !activeFocus && previewText.length > 0
        && (previewText !== text || previewMetrics.advanceWidth > previewMetrics.elideWidth)
    font.family: Theme.userDataFontFamily
    font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
    color: root.showPreview ? "transparent" : Theme.text
    placeholderTextColor: Theme.textSecondary
    selectionColor: Theme.accent
    selectedTextColor: Theme.accentText
    selectByMouse: true
    leftPadding: root.framed ? Theme.operationControlFieldTextInset : 0
    rightPadding: root.framed ? Theme.operationControlFieldTextInset : 0
    readonly property real fieldLineHeight: metrics.lineHeight
    implicitHeight: root.framed ? Math.max(Theme.operationFieldHeight * root.density, fieldLineHeight + 16 * root.density) : fieldLineHeight
    verticalAlignment: TextInput.AlignTop
    // Qt recomputes the editor's text geometry while setting its padding.
    Binding on topPadding {
        delayed: true
        value: Math.max(0, Math.round(metrics.topInset(root.height)))
    }
    bottomPadding: 0
    OperationTextMetrics {
        id: metrics
        font: root.font
        editing: root.activeFocus && !root.readOnly
        text: root.showPreview ? previewMetrics.elidedText : !root.length ? root.placeholderText
            : root.echoMode === TextInput.Normal ? root.text : root.passwordCharacter
        elideWidth: Math.max(0, root.width - root.leftPadding - root.rightPadding)
    }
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
