pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQml.Models

RowLayout {
    id: root
    property color secondaryInk: Theme.textSecondary
    property var entries: []
    property bool available: true
    signal activated(string nodeId)
    signal editRequested()
    spacing: 8
    onEntriesChanged: hiddenMenu.close()
    function visibleEntries() {
        return entries.length <= 3 ? entries : [entries[0],
            {
                label: "…",
                current: false,
                more: true
            },
            ...entries.slice(-2)];
    }
    Repeater {
        model: root.visibleEntries()
        RowLayout {
            id: segment
            required property var modelData
            required property int index
            Layout.fillWidth: modelData.current
            Layout.preferredWidth: Math.min(240 * Theme.fontScale, Math.ceil(button.implicitWidth) + (index > 0 ? 18 : 0))
            Layout.maximumWidth: modelData.current ? 500 : modelData.more ? 32 : 240 * Theme.fontScale
            spacing: 8
            Text {
                visible: segment.index > 0
                text: "/"
                font.pixelSize: Theme.mainPaneTitleSize
                color: root.secondaryInk
            }
            ToolButton {
                id: button
                Layout.fillWidth: true
                // Layout rounding must not elide an otherwise fitting archive name on Cocoa.
                implicitWidth: Math.ceil(contentItem.implicitWidth) + leftPadding + rightPadding
                Layout.preferredHeight: Math.max(Theme.mainBreadcrumbHeight, Theme.mainPaneTitleSize * 1.6 + 6)
                Layout.alignment: Qt.AlignVCenter
                padding: 2
                enabled: root.available
                Accessible.name: segment.modelData.more ? qsTrId("ui.163fd73d3df9") : segment.modelData.label
                onClicked: segment.modelData.current ? root.editRequested() : segment.modelData.more ? hiddenMenu.popup(button, 0, button.height + Theme.mainPopupGap) : root.activated(segment.modelData.id)
                contentItem: Text {
                    objectName: segment.modelData.current ? "filePaneTitle" : "breadcrumbSegment-" + segment.index
                    text: segment.modelData.label
                    textFormat: Text.PlainText
                    color: segment.modelData.current ? Theme.text : root.secondaryInk
                    font.family: segment.modelData.more || segment.modelData.userData === false ? Theme.uiFontFamily : Theme.userDataFontFamily
                    font.pixelSize: Theme.mainPaneTitleSize
                    font.bold: segment.modelData.current
                    elide: Text.ElideMiddle
                    verticalAlignment: Text.AlignVCenter
                }
                background: Rectangle {
                    radius: 4
                    color: button.down ? Theme.controlPressed : button.hovered && button.enabled ? Theme.controlHover : "transparent"
                    border.width: 0
                    border.color: Theme.accent
                }
                CommandTooltip {
                    requested: button.hovered && !button.down
                    text: button.Accessible.name
                    userData: !segment.modelData.more && segment.modelData.userData !== false
                }
            }
        }
    }
    CommandMenu {
        id: hiddenMenu
        title: qsTrId("ui.963f3b5d1c4f")
        Instantiator {
            model: root.entries.length > 3 ? root.entries.slice(1, -2) : []
            delegate: CommandMenuItem {
                required property var modelData
                text: modelData.label
                userData: modelData.userData !== false
                asset: "folder"
                enabled: root.available
                onTriggered: root.activated(modelData.id)
            }
            onObjectAdded: function (index, object) {
                hiddenMenu.insertItem(index, object);
            }
            onObjectRemoved: function (index, object) {
                hiddenMenu.removeItem(object);
            }
        }
    }
}
