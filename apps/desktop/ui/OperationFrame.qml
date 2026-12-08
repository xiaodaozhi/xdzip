pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: frame

    // TextField derives from TextInput; ComboBox derives from Control. Both
    // expose the state used here, but do not share the Controls wrapper type.
    required property Item control
    property bool framed: true
    property bool readOnly: false
    property bool pressed: false
    property bool hovered: false
    property bool smoothBorder: false
    property color fillColor: !framed ? "transparent"
                             : readOnly || (control && !control.enabled) ? Theme.operationFieldInactiveSurface
                             : pressed ? Theme.controlPressed : hovered ? Theme.operationButtonSurface : Theme.surface
    property color outlineColor: !framed ? "transparent" : Theme.operationFieldBorder
    readonly property real outlineWidth: 1
    radius: Theme.operationControlRadius
    color: smoothBorder ? "transparent" : fillColor
    border.color: outlineColor
    border.width: smoothBorder ? 0 : outlineWidth

    // Keep corners and edges on the same antialiased path at fractional display scales.
    Loader {
        anchors.fill: parent
        active: frame.smoothBorder
        sourceComponent: Canvas {
            readonly property color fillInk: frame.fillColor
            readonly property color outlineInk: frame.outlineColor
            readonly property real cornerRadius: frame.radius
            antialiasing: true
            onFillInkChanged: requestPaint()
            onOutlineInkChanged: requestPaint()
            onCornerRadiusChanged: requestPaint()
            onCanvasSizeChanged: requestPaint()
            onPaint: {
                const ctx = getContext("2d");
                const inset = frame.outlineWidth / 2;
                const radius = Math.max(0, cornerRadius - inset);
                ctx.reset();
                ctx.clearRect(0, 0, width, height);
                ctx.beginPath();
                ctx.roundedRect(inset, inset, width - frame.outlineWidth, height - frame.outlineWidth,
                                radius, radius);
                ctx.fillStyle = fillInk;
                ctx.fill();
                ctx.lineWidth = frame.outlineWidth;
                ctx.strokeStyle = outlineInk;
                ctx.stroke();
            }
        }
    }
}
