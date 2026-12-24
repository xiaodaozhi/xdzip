pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

// A few shared labels show explanatory prose instead of a path in their result state.
Text {
    id: label
    property bool pathMode: true
    property string fullPath: text
    Layout.minimumWidth: 0
    textFormat: Text.PlainText
    wrapMode: pathMode ? Text.NoWrap : Text.WrapAnywhere
    maximumLineCount: pathMode ? 1 : 2147483647
    elide: pathMode ? Text.ElideMiddle : Text.ElideNone
    Accessible.name: pathMode ? fullPath : text
    HoverHandler { id: hover; enabled: label.pathMode && label.truncated }
    CommandTooltip {
        userData: true
        singleLine: true
        deferMeasurement: true
        requested: hover.hovered && label.pathMode && label.truncated
        text: label.fullPath
    }
}
