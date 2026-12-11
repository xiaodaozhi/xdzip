pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import Xdzip.Settings 1.0

Menu {
    id: root
    // Keep the shared delegates on every platform; AppKit-native menus ignore
    // custom backgrounds and disabled-reason rows. Operation windows are separate.
    popupType: Popup.Item
    focus: true
    property bool commandVisible: true
    property Item returnFocusItem: null
    property Component footerComponent: null
    readonly property Item footerItem: footerLoader.item as Item
    property real measuredFooterHeight: 0
    readonly property real footerHeight: footerComponent ? measuredFooterHeight : 0
    readonly property real viewportScrollBarWidth: menuList.contentHeight > menuList.height && verticalScrollBar.visible ? verticalScrollBar.width : 0
    readonly property real naturalContentHeight: {
        let total = 0;
        for (let index = 0; index < count; ++index) {
            const item = itemAt(index);
            if (item) total += item.implicitHeight;
        }
        return total;
    }
    function measureFooter() {
        measuredFooterHeight = footerItem ? Math.ceil(footerItem.implicitHeight) : 0;
    }
    implicitWidth: Math.max(Theme.menuMinWidth, Theme.menuWidth)
    padding: Theme.menuPadding
    bottomPadding: padding + footerHeight
    margins: Theme.menuViewportInset + (parent?.Window.window?.WindowInsets.frameInset ?? 0)
    font.pixelSize: Theme.menuLabelSize
    delegate: CommandMenuItem {
        id: command
        commandVisible: (command.subMenu as CommandMenu)?.commandVisible ?? true
    }
    function focusBoundary(last) {
        for (let index = last ? count - 1 : 0; last ? index >= 0 : index < count; index += last ? -1 : 1) {
            const item = itemAt(index) as MenuItem;
            if (item && item.enabled && item.visible) {
                currentIndex = index;
                item.forceActiveFocus(Qt.TabFocusReason);
                return;
            }
        }
    }
    // Qt's menu owns focus, navigation, submenu delays and viewport placement.
    // Keep the shared presentation independent of the platform's default style.
    onAboutToShow: {
        // Qt restores focus within a cascading menu. Restoring its old owner
        // here would override the sibling the pointer just entered.
        const cascadingChild = (parent as MenuItem)?.subMenu === root;
        returnFocusItem = !cascadingChild && parent && parent.Window.window ? parent.Window.window.activeFocusItem : null;
        (contentItem as ListView)?.forceLayout();
    }
    onClosed: {
        if (returnFocusItem && returnFocusItem.Window.window && returnFocusItem.Window.window.active && returnFocusItem.visible && returnFocusItem.enabled)
            returnFocusItem.forceActiveFocus(Qt.PopupFocusReason);
    }
    background: CommandMenuBackground {}
    Connections {
        target: root.footerItem
        function onImplicitHeightChanged() { root.measureFooter(); }
    }
    contentItem: ListView {
        id: menuList
        objectName: "xdzipCommandMenuContent"
        focus: true
        implicitHeight: contentHeight
        model: root.contentModel
        currentIndex: root.currentIndex
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        ScrollBar.vertical: ScrollBar {
            id: verticalScrollBar
            objectName: "commandMenuScrollBar"
            policy: root.footerComponent ? (menuList.contentHeight > menuList.height ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff) : ScrollBar.AsNeeded
        }
        Loader {
            id: footerLoader
            // Keep the fixed action in the interactive popup layer, outside the clipped list.
            parent: menuList.parent
            active: root.footerComponent !== null
            sourceComponent: root.footerComponent
            x: root.leftPadding
            y: parent ? parent.height - root.padding - root.footerHeight : 0
            width: parent ? parent.width - root.leftPadding - root.rightPadding : 0
            height: root.footerHeight
            onLoaded: root.measureFooter()
        }
        Keys.onPressed: function (event) {
            if (event.key === Qt.Key_Tab && root.footerItem && root.footerItem.enabled) {
                if (root.footerItem.activeFocus && !(event.modifiers & Qt.ShiftModifier)) root.close();
                else root.footerItem.forceActiveFocus(Qt.TabFocusReason);
                event.accepted = true;
                return;
            }
            if (event.key === Qt.Key_Home || event.key === Qt.Key_End || event.key === Qt.Key_Up && root.currentIndex < 0) {
                root.focusBoundary(event.key !== Qt.Key_Home);
                event.accepted = true;
            }
        }
    }
}
