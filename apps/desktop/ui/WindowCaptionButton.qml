import QtQuick
import QtQuick.Controls

Button {
    id: root
    required property string captionAction
    property bool linuxStyle: false
    property bool glassBackground: false
    readonly property bool exposedGlass: glassBackground && !linuxStyle && !hovered && !down
    readonly property color faceColor: down ? (captionAction === "close" ? Theme.captionClosePressed : Theme.controlPressed)
                                           : hovered ? (captionAction === "close" ? Theme.captionCloseHover : Theme.controlHover)
                                           : exposedGlass ? "transparent" : Theme.canvas
    readonly property string iconTheme: captionAction === "close" && (hovered || down) ? "dark/" : Theme.dark ? "dark/" : "light/"
    width: linuxStyle ? Theme.mainLinuxCaptionWidth : Theme.mainCaptionButtonWidth
    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    padding: 0
    Accessible.name: text
    CommandTooltip { requested: root.hovered && !root.down; text: root.text }
    background: Rectangle {
        anchors.centerIn: parent
        width: root.linuxStyle ? Theme.mainLinuxCaptionSize : root.width
        height: root.linuxStyle ? Theme.mainLinuxCaptionSize : root.height
        radius: root.linuxStyle ? width / 2 : 0
        color: root.linuxStyle && !root.hovered && !root.down ? Theme.controlHover : root.faceColor
    }
    contentItem: Item {
        Item {
            anchors.centerIn: parent
            width: Theme.mainCaptionIconSize
            height: width
            UiIcon {
                visible: root.captionAction !== "restore"
                anchors.fill: parent
                source: visible ? "qrc:/xdzip/assets/" + root.iconTheme + root.captionAction + ".png" : ""
            }
            Canvas {
                id: restoreGlyph
                objectName: "restoreCaptionGlyph"
                visible: root.captionAction === "restore"
                anchors.fill: parent
                readonly property color ink: Theme.captionGlyph
                onInkChanged: requestPaint()
                onVisibleChanged: if (visible) requestPaint()
                onPaint: {
                    const ctx = getContext("2d");
                    const inset = Theme.mainCaptionRestoreInset;
                    const offset = Theme.mainCaptionRestoreOffset;
                    const rearRight = width - inset;
                    const side = rearRight - inset - offset;

                    ctx.reset();
                    ctx.strokeStyle = restoreGlyph.ink;
                    ctx.lineWidth = Theme.mainCaptionRestoreStroke;
                    ctx.lineCap = "round";
                    ctx.lineJoin = "round";
                    ctx.beginPath();
                    ctx.rect(inset, inset + offset, side, side);
                    // Draw the visible fold directly so neither stroke is cropped.
                    ctx.moveTo(inset + offset, inset);
                    ctx.lineTo(rearRight, inset);
                    ctx.lineTo(rearRight, inset + side);
                    ctx.stroke();
                }
            }
        }
    }
}
