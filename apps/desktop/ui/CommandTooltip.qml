pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import Xdzip.Settings 1.0

ToolTip {
    id: root
    property bool requested: false
    property bool userData: false
    property bool singleLine: false
    property bool deferMeasurement: false
    property bool suppressed: false
    property bool needsFreshPointer: false
    readonly property Item focusItem: parent && parent.Window.window ? parent.Window.window.activeFocusItem : null
    readonly property bool eligible: !suppressed && !needsFreshPointer && parent && parent.visible && requested && text.length > 0 && press && !press.pressed && !(focusItem as MenuItem) && (!focusItem || focusItem.objectName !== "xdzipCommandMenuContent")
    property bool dwellReady: false
    property bool initialized: false
    property point pointerPosition: Qt.point(0, 0)
    property bool pointerPositionKnown: false
    visible: eligible && dwellReady
    // Built-in delay starts on entry; restart our dwell timer on movement within the owner.
    function restartDwell() {
        if (!initialized || !dwell) return;
        dwellReady = false;
        dwell.stop();
        if (eligible) dwell.start();
    }
    onEligibleChanged: restartDwell()
    onTextChanged: restartDwell()
    onSuppressedChanged: if (suppressed) {
        needsFreshPointer = true;
        if (pointer) {
            pointerPosition = pointer.point.scenePosition;
            pointerPositionKnown = true;
        }
        restartDwell();
    }
    Component.onCompleted: { initialized = true; restartDwell(); }
    Component.onDestruction: initialized = false
    Timer {
        id: dwell
        interval: Theme.hoverDelayMs
        onTriggered: root.dwellReady = root.eligible
    }
    HoverHandler {
        id: pointer
        parent: root.parent
        target: null
        onPointChanged: {
            const position = point.scenePosition;
            if (root.suppressed) {
                root.pointerPosition = position;
                root.pointerPositionKnown = true;
                return;
            }
            // Layout/hover refreshes can repeat a point without physical movement.
            if (hovered && (!root.pointerPositionKnown || position.x !== root.pointerPosition.x || position.y !== root.pointerPosition.y)) {
                root.pointerPosition = position;
                root.pointerPositionKnown = true;
                root.needsFreshPointer = false;
                root.restartDwell();
            }
        }
    }
    TapHandler {
        id: press
        parent: root.parent
        target: null
        acceptedButtons: Qt.AllButtons
        gesturePolicy: TapHandler.DragThreshold
    }
    onAboutToShow: {
        if (!parent) return;
        wrappedText.forceLayout();
        // A tooltip clamped over its owner causes a hover-leave/show loop near the top edge.
        const aboveFits = parent.mapToItem(null, 0, 0).y >= implicitHeight + Theme.menuGap + margins;
        y = aboveFits ? -implicitHeight - Theme.menuGap : parent.height + Theme.menuGap;
    }
    popupType: Popup.Item
    delay: 0
    timeout: Theme.tooltipDurationMs
    margins: Theme.menuViewportInset + (parent?.Window.window?.WindowInsets.frameInset ?? 0)
    padding: Theme.tooltipPadding
    // Measure wrapped text independently of the popup's own content geometry.
    implicitWidth: Math.min(singleLine && parent?.Window.window
        ? Math.max(0, parent.Window.window.width - 2 * margins) : Theme.tooltipMaxWidth,
        naturalText.advanceWidth + padding * 2)
    implicitHeight: Math.min(Theme.treeTooltipMaxHeight * Theme.fontScale, wrappedText.contentHeight + padding * 2)
    TextMetrics {
        id: naturalText
        text: label.text
        font: label.font
    }
    Text {
        id: wrappedText
        visible: false
        width: Math.max(0, root.implicitWidth - root.padding * 2)
        text: label.text
        textFormat: Text.PlainText
        font: label.font
        wrapMode: root.singleLine ? Text.NoWrap : Text.WrapAnywhere
        maximumLineCount: root.singleLine ? 1 : 2147483647
        Accessible.ignored: true
    }
    contentItem: Text {
        id: label
        text: !root.deferMeasurement || root.dwellReady ? root.text : ""
        // Archive display names must remain text, including angle brackets.
        textFormat: Text.PlainText
        font.pixelSize: Theme.menuShortcutSize
        font.family: root.userData ? Theme.userDataFontFamily : Theme.uiFontFamily
        color: Theme.tooltipText
        wrapMode: root.singleLine ? Text.NoWrap : Text.WrapAnywhere
        maximumLineCount: root.singleLine ? 1 : 2147483647
        elide: root.singleLine ? Text.ElideMiddle : Text.ElideNone
        clip: true
    }
    background: Rectangle {
        color: Theme.tooltipSurface
        radius: Theme.menuRadius * 0.65
    }
}
