pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

OperationPathText {
    id: label
    property alias alignCapHeight: metrics.alignCapHeight
    pathMode: false
    wrapMode: pathMode ? Text.NoWrap : Text.Wrap
    Layout.fillHeight: true
    readonly property real fieldLineHeight: metrics.lineHeight
    OperationTextMetrics {
        id: metrics
        text: label.text
        font: label.font
        elideWidth: Math.max(0, label.width)
    }
    transform: Translate {
        y: label.lineCount === 1 ? metrics.topInset(label.height)
                                 : (label.height - label.contentHeight) / 2
    }
}
