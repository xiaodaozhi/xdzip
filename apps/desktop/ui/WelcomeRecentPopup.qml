pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import Xdzip.Settings 1.0
import "DiskPaths.js" as DiskPaths

Popup {
    id: root
    objectName: "welcomeRecentMenu"
    required property Item focusReturn
    property var paths: []
    signal recentSelected(string path)
    signal clearRequested

    readonly property int pageSize: Theme.welcomeRecentPageSize
    property int shownCount: 0
    property bool preparing: false
    property bool rowsAttached: false
    readonly property bool hasMore: shownCount < paths.length
    readonly property real rowHeight: Theme.menuRowHeight
    readonly property int contentRowCount: preparing ? 1 : Math.max(1, shownCount + (hasMore ? 1 : 0))
    readonly property real footerGap: Theme.welcomeRecentFooterGap
    readonly property real availableInset: Theme.menuViewportInset
        + (parent?.Window.window?.WindowInsets.frameInset ?? 0)
    property real viewportHeight: rowHeight
    property bool placeAbove: false
    property int focusedIndex: -1

    popupType: Popup.Item
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    padding: Theme.menuPadding
    margins: availableInset
    width: Math.max(parent.width, Theme.menuMinWidth, Theme.menuWidth)
    height: topPadding + viewportHeight + footerGap + rowHeight + bottomPadding
    x: parent.width - width
    y: placeAbove ? -height - Theme.mainPopupGap : parent.height + Theme.mainPopupGap

    function openRecent() {
        const recent = AppSettings.recentArchives();
        preparing = !UiFonts.prepareRecentFonts(recent, Theme.fontScale);
        paths = recent;
        shownCount = Math.min(pageSize, paths.length);
        open();
    }

    function fitViewport() {
        const overlay = parent.Overlay.overlay;
        if (!overlay)
            return;
        const top = parent.mapToItem(overlay, 0, 0).y;
        const spaceAbove = top - availableInset - Theme.mainPopupGap;
        const spaceBelow = overlay.height - top - parent.height - availableInset - Theme.mainPopupGap;
        const fixedHeight = topPadding + footerGap + rowHeight + bottomPadding;
        const preferredHeight = Math.min(Theme.welcomeRecentPopupMaximumHeight * Theme.fontScale, fixedHeight + contentRowCount * rowHeight);
        placeAbove = spaceBelow < preferredHeight && spaceAbove > spaceBelow;
        const available = Math.min(preferredHeight, placeAbove ? spaceAbove : spaceBelow) - fixedHeight;
        viewportHeight = rowHeight * Math.max(1, Math.min(contentRowCount, Math.floor(available / rowHeight)));
    }

    function focusEntry(index) {
        viewport.positionViewAtIndex(index, ListView.Contain);
        viewport.forceLayout();
        const row = viewport.itemAtIndex(index);
        if (!row || !row.enabled)
            return;
        focusedIndex = index;
        row.forceActiveFocus(Qt.TabFocusReason);
    }

    function handleNavigation(event) {
        if (!paths.length)
            return;
        if (preparing && event.key !== Qt.Key_Tab)
            return;
        switch (event.key) {
        case Qt.Key_Home:
            focusEntry(0);
            break;
        case Qt.Key_End:
            focusEntry(contentRowCount - 1);
            break;
        case Qt.Key_Up:
            focusEntry(clearRow.activeFocus || focusedIndex <= 0 ? contentRowCount - 1 : focusedIndex - 1);
            break;
        case Qt.Key_Down:
            focusEntry(clearRow.activeFocus || focusedIndex >= contentRowCount - 1 ? 0 : focusedIndex + 1);
            break;
        case Qt.Key_Backtab:
            focusEntry(contentRowCount - 1);
            break;
        case Qt.Key_Tab:
            if (clearRow.activeFocus)
                close();
            else
                clearRow.forceActiveFocus(Qt.TabFocusReason);
            break;
        default:
            return;
        }
        event.accepted = true;
    }

    onAboutToShow: {
        fitViewport();
        focusedIndex = -1;
        rowsAttached = true;
        viewport.cancelFlick();
        viewport.forceLayout();
        viewport.positionViewAtBeginning();
    }
    onOpened: navigationScope.forceActiveFocus(Qt.PopupFocusReason)
    onClosed: {
        rowsAttached = false;
        if (focusReturn.visible && focusReturn.enabled && focusReturn.Window.window?.active)
            focusReturn.forceActiveFocus(Qt.PopupFocusReason);
    }
    onRowHeightChanged: if (visible)
        fitViewport()
    onContentRowCountChanged: if (visible)
        fitViewport()
    Connections {
        target: UiFonts
        function onRecentFontsPrepared() {
            if (root.visible && root.preparing) {
                root.preparing = !UiFonts.prepareRecentFonts(root.paths, Theme.fontScale);
                viewport.forceLayout();
                viewport.positionViewAtBeginning();
            }
        }
    }
    Connections {
        target: root.parent?.Window.window ?? null
        function onWidthChanged() { if (root.visible) root.fitViewport(); }
        function onHeightChanged() { if (root.visible) root.fitViewport(); }
    }

    background: CommandMenuBackground {}

    contentItem: FocusScope {
        id: navigationScope
        Accessible.role: Accessible.PopupMenu
        Accessible.name: qsTrId("desktop.recent")
        Keys.onPressed: event => root.handleNavigation(event)

        ListView {
            id: viewport
            objectName: "welcomeRecentList"
            width: parent.width
            height: root.viewportHeight
            model: root.rowsAttached && !root.preparing && root.paths.length ? root.contentRowCount : 0
            currentIndex: -1
            keyNavigationEnabled: false
            reuseItems: true
            cacheBuffer: 0
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            flickableDirection: Flickable.VerticalFlick
            interactive: root.contentRowCount * root.rowHeight > height

            ScrollBar.vertical: ScrollBar {
                id: scrollBar
                objectName: "commandMenuScrollBar"
                policy: viewport.interactive ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
            }

            delegate: CommandMenuItem {
                id: entry
                required property int index
                readonly property string archivePath: index < root.shownCount ? root.paths[index] ?? "" : ""
                readonly property bool loadMore: root.hasMore && index === root.shownCount
                property bool pooled: false

                objectName: loadMore ? "welcomeLoadMore" : "welcomeRecentEntry-" + index
                width: viewport.width
                height: root.rowHeight
                enabled: loadMore || archivePath.length > 0
                hoverEnabled: true
                text: archivePath.length ? archivePath.replace(/\\/g, "/").split("/").pop()
                    : loadMore ? qsTrId("welcome.recentLoadMore") : ""
                accessibleLabel: DiskPaths.toNativeSeparators(archivePath)
                userData: archivePath.length > 0
                asset: loadMore ? "chevron-down" : archivePath.length ? "file-archive" : ""
                rightPadding: Theme.menuLabelInset + (viewport.interactive ? scrollBar.width : 0)
                ListView.onPooled: pooled = true
                ListView.onReused: pooled = false
                onActiveFocusChanged: if (activeFocus) root.focusedIndex = index
                Keys.onReturnPressed: click()
                Keys.onEnterPressed: click()
                onClicked: {
                    if (loadMore) {
                        const first = root.shownCount;
                        root.shownCount = Math.min(first + root.pageSize, root.paths.length);
                        root.focusEntry(first);
                    } else {
                        const path = archivePath;
                        root.close();
                        root.recentSelected(path);
                    }
                }
                Loader {
                    active: !entry.pooled && entry.userData && entry.hovered
                    sourceComponent: CommandTooltip {
                        parent: entry
                        objectName: "welcomeRecentPathTooltip"
                        singleLine: true
                        requested: !entry.down
                        deferMeasurement: true
                        text: DiskPaths.toNativeSeparators(entry.archivePath)
                        userData: true
                    }
                }
            }
        }

        CommandMenuItem {
            objectName: "welcomeEmptyRecent"
            width: viewport.width
            height: root.rowHeight
            visible: !root.paths.length
            enabled: false
            text: qsTrId("desktop.emptyRecent")
        }

        BusyIndicator {
            objectName: "welcomeRecentLoading"
            anchors.centerIn: viewport
            width: Theme.menuIconSize
            height: width
            visible: root.preparing
            running: visible
            Accessible.name: qsTrId("desktop.recent")
        }

        MouseArea {
            anchors.fill: viewport
            acceptedButtons: Qt.NoButton
            onWheel: event => {
                event.accepted = viewport.interactive;
                if (!event.accepted)
                    return;
                const travel = event.pixelDelta.y || event.angleDelta.y * root.rowHeight / 40;
                viewport.cancelFlick();
                viewport.contentY = Math.max(viewport.originY, Math.min(viewport.contentY - travel,
                    viewport.originY + viewport.contentHeight - viewport.height));
            }
        }

        Rectangle {
            x: 4
            y: viewport.height + 2
            width: parent.width - 8
            height: 1
            color: Theme.menuBorder
        }

        CommandMenuItem {
            id: clearRow
            objectName: "welcomeClearRecent"
            y: viewport.height + root.footerGap
            height: root.rowHeight
            width: parent.width
            enabled: root.paths.length > 0
            hoverEnabled: true
            text: qsTrId("welcome.recentClear")
            asset: "remove"
            Keys.onReturnPressed: click()
            Keys.onEnterPressed: click()
            onClicked: {
                root.clearRequested();
                root.close();
            }
        }
    }
}
