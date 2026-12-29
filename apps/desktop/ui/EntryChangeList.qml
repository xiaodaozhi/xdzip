pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Rectangle {
    id: panel
    required property var items
    property bool pairs: false
    property var entryDirectories: null
    Layout.fillWidth: true
    readonly property bool entryList: entryDirectories !== null
    readonly property real rowHeight: Theme.operationInputRowHeight
    readonly property real verticalInset: entryList ? Theme.operationAddingSourceListVerticalInset : 1
    implicitHeight: Math.min(4, items.length) * rowHeight + 2 * verticalInset
    radius: entryList ? Theme.operationAddingCardRadius : Theme.operationResultCardRadius
    color: entryList ? Theme.surface : Theme.operationCard
    border.color: Theme.operationCardBorder
    visible: items.length > 0
    ListView {
        id: list
        objectName: "entryChangeListView"
        anchors.fill: parent
        anchors.margins: 1
        anchors.topMargin: panel.verticalInset
        anchors.bottomMargin: panel.verticalInset
        model: panel.items
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}
        delegate: Item {
            id: line
            required property var modelData
            required property int index
            width: list.width
            height: panel.rowHeight
            RowLayout {
                id: content
                anchors.fill: parent
                anchors.leftMargin: panel.entryList ? Theme.operationAddingSourceListInset : 0
                anchors.rightMargin: anchors.leftMargin
                spacing: panel.entryList ? Theme.operationAddingRowGap : Theme.operationResultCardGap
                UiIcon {
                    objectName: "entryChangeFileIcon"
                    visible: panel.entryList
                    source: visible ? AssetLibrary.fileIcon(line.modelData, Boolean(panel.entryDirectories[line.index]), false) : ""
                    Layout.preferredWidth: Theme.operationAddingSourceIconSize
                    Layout.preferredHeight: Theme.operationAddingSourceIconSize
                    Accessible.ignored: true
                }
                PathLabel {
                    Layout.leftMargin: panel.entryList ? 0 : Theme.operationCardInset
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
            Rectangle {
                objectName: "entryChangeDivider"
                visible: panel.entryList && line.index < list.count - 1
                anchors.left: content.left
                anchors.right: content.right
                anchors.bottom: parent.bottom
                height: 1
                color: Theme.operationCardBorder
            }
        }
    }
    component PathLabel: OperationPathText {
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
    }
}
