pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import Xdzip.Settings 1.0

ComboBox {
    id: root
    focusPolicy: Qt.StrongFocus
    property real density: 1
    property alias alignWithButton: metrics.alignCapHeight
    property bool numericOnly: false
    property var optionFonts: []
    function optionFamily(index) { return root.editable ? Theme.userDataFontFamily : root.optionFonts[index] || ""; }
    property string editPlaceholder: qsTrId("ui.2449d5ec999a")
    function activateOption(index) {
        if (!enabled || index < 0 || index >= count) return;
        currentIndex = index;
        popup.close();
        // Custom menu delegates bypass ComboBox's native activation path.
        activated(index);
    }
    readonly property real fieldLineHeight: metrics.lineHeight
    implicitHeight: Math.max(Theme.operationFieldHeight * density, fieldLineHeight + 16 * density)
    topPadding: 0
    bottomPadding: 0
    font.pixelSize: Theme.controlFontSize(Theme.operationBodySize, root.density)
    leftPadding: Theme.operationControlFieldTextInset
    rightPadding: Theme.operationControlSelectIndicatorSize + Theme.operationControlSelectIndicatorRightInset + Theme.operationControlSelectIndicatorTextGap
    OperationTextMetrics {
        id: metrics
        font: editor.font
        editing: editor.activeFocus && root.editable
        text: root.editable ? editor.text || root.editPlaceholder : root.displayText
        elide: root.editable ? Qt.ElideMiddle : Qt.ElideRight
        elideWidth: Math.max(0, editor.width)
    }
    contentItem: TextInput {
        id: editor
        objectName: root.objectName + "Editor"
        enabled: root.editable
        text: root.editable ? root.editText : metrics.elidedText
        autoScroll: root.editable
        readOnly: !root.editable
        selectByMouse: root.editable
        validator: root.numericOnly ? digits : null
        maximumLength: root.numericOnly ? 20 : 32767
        font: UiFonts.useFamily(root.font, root.optionFamily(root.currentIndex))
        color: root.enabled ? Theme.text : Theme.textSecondary
        selectionColor: Theme.accent
        selectedTextColor: Theme.accentText
        topPadding: Math.max(0, Math.round(metrics.topInset(height)))
        verticalAlignment: TextInput.AlignTop
        clip: true
        onTextEdited: root.editText = text
        Text {
            anchors.fill: parent
            visible: root.editable && !parent.text.length
            text: root.editPlaceholder
            font: parent.font
            color: Theme.textSecondary
            topPadding: editor.topPadding
        }
    }
    RegularExpressionValidator { id: digits; regularExpression: /[0-9]*/ }
    indicator: UiIcon {
        objectName: root.objectName + "Indicator"
        x: root.width - width - Theme.operationControlSelectIndicatorRightInset
        y: (root.height - height) / 2
        width: Theme.operationControlSelectIndicatorSize
        height: width
        opacity: root.enabled ? 1 : 0.45
        source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-down.png"
    }
    background: OperationFrame {
        objectName: root.objectName + "Background"
        control: root
        pressed: root.down
        hovered: root.hovered
    }
    FontMetrics { id: optionMetrics; font: UiFonts.useFamily(root.font, root.optionFamily(-1)) }
    readonly property real widestOption: {
        const source = root.model;
        const currentFont = root.font;
        if (!source || currentFont.pixelSize <= 0) return 0;
        let width = 0;
        for (let index = 0; index < root.count; ++index)
            width = Math.max(width, root.optionFonts.length
                    ? UiFonts.measure(root.textAt(index), currentFont, root.optionFamily(index))
                    : optionMetrics.advanceWidth(root.textAt(index)));
        return width;
    }
    delegate: CommandMenuItem {
        objectName: root.objectName + "Option-" + index
        required property int index
        width: choices.width
        labelSize: root.font.pixelSize
        labelFamily: root.optionFamily(index)
        text: root.textAt(index)
        checkable: true
        checked: root.currentIndex === index
        highlighted: choices.currentIndex === index
        onTriggered: root.activateOption(index)
    }
    popup: CommandMenu {
        id: optionMenu
        property bool modelAttached: false
        property bool opensAbove: false
        // Set the viewport explicitly so menu layout cannot feed back into its height.
        function fitViewport() {
            const fieldTop = root.mapToItem(null, 0, 0).y;
            const spaceAbove = Math.max(0, fieldTop - topMargin - Theme.mainPopupGap);
            const spaceBelow = Math.max(0, root.Window.height - fieldTop - root.height - bottomMargin - Theme.mainPopupGap);
            const maxListHeight = Theme.operationControlSelectPopupMaxRows * Theme.menuRowHeight;
            const listHeight = Math.min(Math.max(root.count * Theme.menuRowHeight, choices.contentHeight), maxListHeight);
            const preferredHeight = listHeight + topPadding + bottomPadding;
            opensAbove = preferredHeight > spaceBelow && spaceAbove > spaceBelow;
            height = Math.min(preferredHeight, opensAbove ? spaceAbove : spaceBelow);
        }
        y: opensAbove ? -height - Theme.mainPopupGap : root.height + Theme.mainPopupGap
        x: root.width - width
        width: Math.max(root.width, Math.min(Math.ceil(root.widestOption) + Theme.menuIconSize + Theme.menuLabelInset * 3 + padding * 2,
            Theme.selectPopupMaxWidth / Theme.fontScale, root.Window.width - margins * 2))
        height: 1
        Connections {
            target: root.Window.window
            function onHeightChanged() {
                if (optionMenu.opened)
                    Qt.callLater(optionMenu.fitViewport);
            }
        }
        onAboutToShow: {
            modelAttached = true;
            choices.currentIndex = root.currentIndex;
            choices.forceLayout();
            fitViewport();
            if (root.currentIndex >= 0)
                choices.positionViewAtIndex(root.currentIndex, ListView.Contain);
        }
        onOpened: choices.forceActiveFocus(Qt.PopupFocusReason)
        onClosed: modelAttached = false
        contentItem: ListView {
            id: choices
            focus: true
            clip: true
            implicitHeight: contentHeight
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            onContentHeightChanged: if (optionMenu.opened) Qt.callLater(optionMenu.fitViewport)
            model: optionMenu.modelAttached ? root.delegateModel : null
            currentIndex: root.currentIndex
            // These delegates come from ComboBox.delegateModel, not Menu's
            // contentModel. Menu's item count is therefore empty: navigate this
            // actual list explicitly instead of relying on native Menu indices.
            Keys.onPressed: function (event) {
                let next = currentIndex;
                if (event.key === Qt.Key_Home)
                    next = 0;
                else if (event.key === Qt.Key_End)
                    next = count - 1;
                else if (event.key === Qt.Key_Down)
                    next = Math.min(count - 1, currentIndex + 1);
                else if (event.key === Qt.Key_Up)
                    next = Math.max(0, currentIndex - 1);
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                    if (currentIndex >= 0)
                        root.activateOption(currentIndex);
                    else
                        root.popup.close();
                } else if (event.key === Qt.Key_Escape)
                    root.popup.close();
                else
                    return;
                if (next >= 0 && next < count) {
                    currentIndex = next;
                    positionViewAtIndex(next, ListView.Contain);
                }
                event.accepted = true;
            }
            ScrollBar.vertical: ScrollBar {
                objectName: root.objectName + "ScrollBar"
                // Keep the bar outside the clipped list, above the option rows.
                parent: choices.parent
                x: choices.x + choices.width - width + rightPadding
                y: choices.y
                height: choices.height
                z: 1
                policy: choices.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            }
        }
    }
}
