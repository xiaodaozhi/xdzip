pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: panel
    required property var items
    property bool pairs: false
    Layout.fillWidth: true
    readonly property real rowHeight: Theme.operationInputRowHeight
    implicitHeight: Math.min(4, items.length) * rowHeight + 2
    radius: Theme.operationResultCardRadius
    color: Theme.operationCard
    border.color: Theme.operationCardBorder
    visible: items.length > 0
    ListView {
        anchors.fill: parent
        anchors.margins: 1
        model: panel.items
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        delegate: RowLayout {
            id: line
            required property var modelData
            width: panel.width - 2
            height: panel.rowHeight
            spacing: Theme.operationResultCardGap
            PathLabel {
                Layout.leftMargin: Theme.operationCardInset
                text: panel.pairs ? line.modelData.before : line.modelData
            }
            UiIcon {
                visible: panel.pairs
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "arrow-right.png"
                Layout.preferredWidth: Theme.mainViewIconSize
                Layout.preferredHeight: Theme.mainViewIconSize
            }
            PathLabel {
                Layout.rightMargin: Theme.operationCardInset
                visible: panel.pairs
                text: panel.pairs ? line.modelData.after : ""
                color: panel.pairs && line.modelData.invalid ? Theme.menuDanger : Theme.text
            }
        }
    }
    component PathLabel: Text {
        objectName: "entryChangePath"
        Layout.fillWidth: true
        Layout.preferredWidth: 1
        Layout.minimumWidth: 0
        font.family: Theme.userDataFontFamily
        font.pixelSize: Theme.confirmationBodySize
        color: Theme.text
        textFormat: Text.PlainText
        maximumLineCount: 1
        elide: Text.ElideMiddle
        HoverHandler { id: pointer }
        ToolTip.visible: pointer.hovered && truncated
        ToolTip.text: text
    }
}
