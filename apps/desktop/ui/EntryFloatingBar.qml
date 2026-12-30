pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: root
    default property alias content: body.data
    required property string closeName
    property string closeObjectName
    readonly property real controlHeight: Math.max(Theme.mainTabControlSize, Theme.mainToolbarSize + 14)
    signal dismiss()

    function containsActionPoint(action: Item, p: point): bool {
        return p.x >= 0 && p.x < action.width && p.y >= 0 && p.y < action.height
            && !closeHitArea.contains(action.mapToItem(closeButton, p.x, p.y));
    }

    data: [
        CommandMenuBackground {
            anchors.fill: parent
            z: -1
        },
        HoverHandler {
            id: panelHover
            blocking: false
        },
        Item {
            id: body
            anchors.fill: parent
        },
        ArchiveAction {
            id: closeButton
            objectName: root.closeObjectName
            anchors.top: parent.top
            anchors.right: parent.right
            anchors.topMargin: -Theme.entryViewerFindPanelInset
            anchors.rightMargin: -Theme.entryViewerFindPanelInset
            width: glyphSize + 2 * Theme.entryViewerFindToggleInset
            height: width
            z: 1
            focusPolicy: Qt.TabFocus
            opacity: panelHover.hovered || hovered || activeFocus ? 1 : 0
            asset: "close"
            explanation: root.closeName
            Accessible.name: explanation
            onClicked: root.dismiss()
            containmentMask: QtObject {
                id: closeHitArea
                function contains(p: point): bool {
                    const radius = closeButton.width / 2;
                    const dx = p.x - radius;
                    const dy = p.y - radius;
                    return dx * dx + dy * dy <= radius * radius;
                }
            }
            background: Rectangle {
                radius: width / 2
                color: closeButton.down ? Theme.controlPressed : closeButton.hovered ? Theme.controlHover : Theme.menuSurface
                border.color: Theme.menuBorder
            }
        }
    ]
}
