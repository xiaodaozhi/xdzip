// apps/desktop/ui/ArchiveTabs.qml

pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQml.Models
import Xdzip.Settings 1.0

Rectangle {
    id: root
    objectName: "archiveTitlebar"
    required property string archiveTitle
    property var tabs: []
    property string copyHover: ""
    property bool sessionControls: false
    property bool idleWelcome: false
    property bool integratedTitlebar: false
    property bool windowsControls: false
    property bool linuxControls: false
    property real frameCornerRadius: 0
    property WallpaperView wallpaperBackdrop: null
    property point wallpaperOffset
    property bool maximized: false
    property bool canOpen: true
    property bool canClose: false
    signal tabSelected(string identity)
    signal tabClosed(string identity)
    signal otherTabsClosed(string identity)
    signal rightTabsClosed(string identity)
    signal pinRequested(string identity)
    function findTab() {
        tabList.filter = "";
        tabList.popup(root, Math.max(0, newTab.x - tabList.width), root.height);
    }
    Shortcut { sequence: "Ctrl+Shift+A"; enabled: root.visible && root.sessionControls && root.tabs.length > 1; onActivated: root.findTab() }
    signal tabMoved(string identity, int index)
    signal settingsRequested
    signal dragRequested
    signal openRequested
    signal closeRequested
    signal minimizeRequested
    signal maximizeRequested
    signal windowCloseRequested
    readonly property var displayedTabs: tabs.length ? tabs : [
        {
            id: "",
            title: archiveTitle,
            selected: true
        }
    ]
    readonly property int tabCount: displayedTabs.length
    readonly property real captionRightInset: linuxControls ? Theme.mainLinuxCaptionRightInset : 0
    readonly property real capsuleHeight: Math.max(Theme.mainTabHeight, Math.ceil(Theme.mainTabSize * 1.6 + 8))
    readonly property real preferredTabWidth: Theme.mainTabWidth * Math.min(1.5, Theme.fontScale)
    readonly property real minimumTabWidth: Theme.mainTabMinimumWidth * Math.min(1.5, Theme.fontScale)
    readonly property real tabStartX: Math.max(integratedTitlebar ? Theme.mainTabFirstMacX : Theme.mainTabFirstOtherX,
                                               brand.x + brand.width + Theme.mainUnits(24))
    readonly property real availableTabWidth: Math.max(0, settingsButton.x - tabStartX - newTab.width - Theme.mainTabGap * 2)
    readonly property bool overflowing: tabCount * minimumTabWidth + (tabCount - 1) * Theme.mainTabGap > availableTabWidth
    readonly property real viewportWidth: Math.max(0, availableTabWidth - (overflowing ? overflowControls.width + Theme.mainTabGap : 0))
    readonly property real capsuleWidth: Math.max(minimumTabWidth, Math.min(preferredTabWidth, (viewportWidth - (tabCount - 1) * Theme.mainTabGap) / tabCount))
    readonly property real totalTabWidth: tabCount * capsuleWidth + (tabCount - 1) * Theme.mainTabGap
    property string draggedId: ""
    property string draggedTitle: ""
    property bool draggedUserData: false
    property bool draggedSelected: false
    property int dragFrom: -1
    property int dropIndex: -1
    property real dragOffset: 0
    property real dragPointerX: 0
    property real dragPointerY: 0
    property real dragX: 0
    readonly property bool reordering: draggedId.length > 0
    property string contextIdentity: ""
    readonly property int contextIndex: tabs.findIndex(tab => tab.id === contextIdentity)
    function openContext(identity, item, x, y) {
        if (!sessionControls || !tabs.some(tab => tab.id === identity))
            return;
        cancelReorder();
        contextIdentity = identity;
        item.forceActiveFocus(Qt.PopupFocusReason);
        const point = item.mapToItem(root, x, y);
        tabContext.popup(root, point.x, point.y);
    }
    ListModel {
        id: tabModel
    }
    function syncTabs() {
        if (!tabModel)
            return;
        for (let index = tabModel.count - 1; index >= 0; --index)
            if (!displayedTabs.some(tab => tab.id === tabModel.get(index).identity))
                tabModel.remove(index);
        for (let index = 0; index < displayedTabs.length; ++index) {
            const tab = displayedTabs[index];
            let existing = -1;
            for (let row = 0; row < tabModel.count; ++row)
                if (tabModel.get(row).identity === tab.id) {
                    existing = row;
                    break;
                }
            if (existing < 0)
                tabModel.insert(index, {
                    identity: tab.id,
                    title: tab.title,
                    pinned: !!tab.pinned,
                    selected: tab.selected
                });
            else {
                if (existing !== index)
                    tabModel.move(existing, index, 1);
                tabModel.setProperty(index, "pinned", !!tab.pinned);
                tabModel.setProperty(index, "title", tab.title);
                tabModel.setProperty(index, "selected", tab.selected);
            }
        }
        revealTimer.restart();
    }
    function labelFor(tab) {
        return tab.title.length ? tab.title : qsTrId("ui.8f1009f1369b");
    }
    function selectTab(identity) {
        if (root.sessionControls)
            root.tabSelected(identity);
    }
    function closeTab(identity) {
        if (root.sessionControls)
            root.tabClosed(identity);
        else if (root.canClose)
            root.closeRequested();
    }
    function selectRelative(step) {
        const index = tabs.findIndex(t => t.selected);
        if (tabs.length > 1)
            tabSelected(tabs[(index + step + tabs.length) % tabs.length].id);
    }
    function moveRelative(step) {
        const index = tabs.findIndex(t => t.selected);
        if (index >= 0 && index + step >= 0 && index + step < tabs.length)
            tabMoved(tabs[index].id, index + step);
    }
    function revealActive() {
        if (!tabStrip || reordering)
            return;
        const index = displayedTabs.findIndex(t => t.selected);
        if (index >= 0 && index < tabModel.count) {
            tabStrip.forceLayout();
            tabStrip.currentIndex = index;
            tabStrip.positionViewAtIndex(index, ListView.Contain);
        }
    }
    function scrollTabs(delta) {
        revealTimer.stop();
        tabStrip.cancelFlick();
        const origin = tabStrip.originX;
        tabStrip.contentX = Math.max(origin, Math.min(origin + Math.max(0, totalTabWidth - tabStrip.width), tabStrip.contentX + delta));
    }
    function beginReorder(tab, index, offset, x, y) {
        if (!sessionControls || tabs.length < 2)
            return;
        draggedTitle = labelFor(tab);
        draggedUserData = tab.title.length > 0;
        draggedSelected = tab.selected;
        dragFrom = index;
        dropIndex = index;
        dragOffset = offset;
        draggedId = tab.id;
        updateReorder(x, y);
    }
    function updateReorder(x, y) {
        if (!reordering)
            return;
        dragPointerX = x;
        dragPointerY = y;
        dragX = Math.max(tabStrip.x, Math.min(tabStrip.x + tabStrip.width - capsuleWidth, x - dragOffset));
        const center = x - dragOffset - tabStrip.x + tabStrip.contentX - tabStrip.originX + capsuleWidth / 2;
        dropIndex = Math.max(0, Math.min(tabCount - 1, Math.floor(center / (capsuleWidth + Theme.mainTabGap))));
    }
    function cancelReorder() {
        draggedId = "";
        dragFrom = -1;
        dropIndex = -1;
    }
    function finishReorder() {
        const identity = draggedId, destination = dropIndex, source = dragFrom;
        const inside = dragPointerY >= 0 && dragPointerY <= height && dragPointerX >= 0 && dragPointerX <= width;
        cancelReorder();
        if (inside && identity.length && destination !== source)
            tabMoved(identity, destination);
    }
    onDisplayedTabsChanged: {
        cancelReorder();
        if (tabList)
            tabList.close();
        if (tabContext)
            tabContext.close();
        syncTabs();
    }
    Component.onCompleted: syncTabs()
    onWidthChanged: {
        cancelReorder();
        if (tabList)
            tabList.close();
        if (tabContext)
            tabContext.close();
        revealTimer.restart();
    }
    onVisibleChanged: if (!visible && tabContext)
        tabContext.close()
    Connections {
        target: root.Window.window
        function onActiveChanged() {
            if (!root.Window.window || !root.Window.window.active)
                tabContext.close();
        }
        function onHeightChanged() {
            tabContext.close();
        }
    }
    onCapsuleWidthChanged: revealTimer.restart()
    Timer {
        id: revealTimer
        interval: 0
        onTriggered: root.revealActive()
    }
    Instantiator {
        model: Math.min(9, root.tabs.length)
        delegate: Shortcut {
            required property int index
            sequence: "Ctrl+" + (index + 1)
            enabled: root.visible && root.sessionControls && root.tabs.length > 1 && !root.reordering
                && !!root.Window.window && !(root.Window.window.activeFocusItem instanceof TextInput)
                && !(root.Window.window.activeFocusItem instanceof TextEdit)
            onActivated: if (index < root.tabs.length) root.tabSelected(root.tabs[index].id)
        }
    }
    Shortcut {
        sequences: [StandardKey.NextChild]
        enabled: root.visible && root.tabs.length > 1
        onActivated: root.selectRelative(1)
    }
    Shortcut {
        sequences: [StandardKey.PreviousChild]
        enabled: root.visible && root.tabs.length > 1
        onActivated: root.selectRelative(-1)
    }
    Shortcut {
        sequence: "Ctrl+Shift+PgUp"
        enabled: root.visible && root.tabs.length > 1
        onActivated: root.moveRelative(-1)
    }
    Shortcut {
        sequence: "Ctrl+Shift+PgDown"
        enabled: root.visible && root.tabs.length > 1
        onActivated: root.moveRelative(1)
    }
    Shortcut {
        sequence: "Escape"
        enabled: root.visible && root.reordering
        onActivated: root.cancelReorder()
    }
    color: wallpaperBackdrop ? "transparent" : Theme.canvas
    radius: frameCornerRadius
    antialiasing: frameCornerRadius > 0
    implicitHeight: Math.max(Theme.mainTitleHeight, capsuleHeight + 2 * Theme.mainTabTopInset)
    WallpaperView {
        objectName: "titlebarGlass"
        anchors.fill: parent
        visible: !!root.wallpaperBackdrop
        backdrop: root.wallpaperBackdrop
        backdropOffset: root.wallpaperOffset
        radius: root.frameCornerRadius
        corners: WallpaperView.TopCorners
        tint: Qt.rgba(Theme.canvas.r, Theme.canvas.g, Theme.canvas.b, Theme.wallpaperGlassTint)
    }
    Rectangle {
        anchors.bottom: parent.bottom
        width: parent.width
        height: root.frameCornerRadius
        color: root.color
    }
    Item {
        anchors.fill: parent
        visible: !root.windowsControls
        DragHandler {
            target: null
            onActiveChanged: if (active)
                root.dragRequested()
        }
    }
    MouseArea {
        anchors.fill: parent
        enabled: root.windowsControls
        acceptedButtons: Qt.LeftButton
        DragHandler {
            target: null
            onActiveChanged: if (active)
                root.dragRequested()
        }
        onDoubleClicked: if (root.windowsControls)
            root.maximizeRequested()
    }
    BrandWordmark {
        id: brand
        objectName: "titlebarBrandWordmark"
        x: root.integratedTitlebar ? Theme.mainBrandMacX : Theme.mainUnits(20)
        anchors.verticalCenter: parent.verticalCenter
        iconHeight: Theme.titlebarWordmarkHeight
    }
    Rectangle {
        objectName: "titlebarDivider"
        anchors.bottom: parent.bottom
        z: 1
        width: parent.width
        height: 1
        color: Theme.border
        opacity: root.wallpaperBackdrop ? Theme.wallpaperGlassDividerOpacity : 1
    }
    ListView {
        id: tabStrip
        objectName: "archiveTabStrip"
        x: root.tabStartX
        y: (root.height - height) / 2
        height: root.capsuleHeight
        width: Math.min(root.totalTabWidth, root.viewportWidth)
        contentWidth: root.totalTabWidth
        clip: true
        orientation: ListView.Horizontal
        boundsBehavior: Flickable.StopAtBounds
        flickableDirection: Flickable.HorizontalFlick
        spacing: Theme.mainTabGap
        model: tabModel
        cacheBuffer: 0
        Accessible.role: Accessible.PageTabList
        Accessible.name: qsTrId("tabs.list")
        WheelHandler {
            target: null
            onWheel: event => {
                if (!root.overflowing) {
                    event.accepted = false;
                    return;
                }
                const pixels = event.pixelDelta.x || event.pixelDelta.y;
                const angle = event.angleDelta.x || event.angleDelta.y;
                root.scrollTabs(pixels ? -pixels : -angle / 120 * root.capsuleWidth);
                event.accepted = true;
            }
        }
        delegate: Rectangle {
            id: capsule
            required property string identity
            required property string title
            required property bool selected
            required property bool pinned
            readonly property var tabRecord: ({
                    id: identity,
                    title: title,
                    selected: selected
                })
            required property int index
            readonly property string copyTargetTab: identity
            objectName: selected ? "activeArchiveTab" : "archiveTab-" + index
            width: root.capsuleWidth
            height: root.capsuleHeight
            opacity: root.draggedId === identity && root.reordering ? 0.35 : 1
            radius: height / 2
            color: root.copyHover.length && root.copyHover === identity ? Theme.selection : pointer.pressed && !pointer.reordering ? Theme.controlPressed : selected ? Theme.surface : hover.hovered ? Theme.controlHover : "transparent"
            border.color: selected ? Theme.border : "transparent"
            Accessible.role: Accessible.PageTab
            Accessible.name: root.labelFor(tabRecord)
            Accessible.description: qsTrId("tabs.reorderHint")
            Accessible.selected: selected
            Accessible.onPressAction: root.selectTab(capsule.identity)
            activeFocusOnTab: true
            Keys.onReturnPressed: root.selectTab(capsule.identity)
            Keys.onSpacePressed: root.selectTab(capsule.identity)
            Keys.onLeftPressed: if (root.tabs.length > 1)
                root.tabSelected(root.tabs[(index - 1 + root.tabs.length) % root.tabs.length].id)
            Keys.onRightPressed: if (root.tabs.length > 1)
                root.tabSelected(root.tabs[(index + 1) % root.tabs.length].id)
            Keys.onMenuPressed: root.openContext(capsule.identity, capsule, 0, capsule.height)
            Keys.onPressed: event => {
                if (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier)) {
                    root.openContext(capsule.identity, capsule, 0, capsule.height);
                    event.accepted = true;
                }
            }
            HoverHandler {
                id: hover
            }
            CommandTooltip {
                objectName: "archiveTabTooltip-" + capsule.index
                requested: !!root && hover.hovered && !pointer.pressed && !tabClose.hovered && !root.reordering && !tabContext.visible && !tabList.visible
                text: root.labelFor(capsule.tabRecord)
                userData: capsule.title.length > 0
            }
            MouseArea {
                id: pointer
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.MiddleButton | Qt.RightButton
                preventStealing: true
                property real pressX: 0
                property real pressOffset: 0
                property bool reordering: false
                onPressed: mouse => {
                    pressX = mapToItem(root, mouse.x, mouse.y).x;
                    pressOffset = mouse.x;
                    reordering = false;
                }
                onPositionChanged: mouse => {
                    if (!pressed || pressedButtons !== Qt.LeftButton)
                        return;
                    const point = mapToItem(root, mouse.x, mouse.y);
                    if (!reordering && Math.abs(point.x - pressX) >= Application.styleHints.startDragDistance && root.sessionControls && root.tabs.length > 1) {
                        reordering = true;
                        root.beginReorder(capsule.tabRecord, capsule.index, pressOffset, point.x, point.y);
                    }
                    if (reordering)
                        root.updateReorder(point.x, point.y);
                }
                onReleased: mouse => {
                    if (reordering && root.reordering) {
                        const point = mapToItem(root, mouse.x, mouse.y);
                        root.updateReorder(point.x, point.y);
                        root.finishReorder();
                    }
                }
                onCanceled: root.cancelReorder()
                onClicked: mouse => {
                    if (reordering)
                        return;
                    if (mouse.button === Qt.RightButton)
                        root.openContext(capsule.identity, capsule, mouse.x, mouse.y);
                    else if (mouse.button === Qt.MiddleButton)
                        root.closeTab(capsule.identity);
                    else
                        root.selectTab(capsule.identity);
                }
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Theme.mainUnits(15)
                anchors.rightMargin: Theme.mainUnits(9)
                spacing: Theme.mainTabTextGap
                UiIcon {
                    visible: !capsule.pinned
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + (capsule.tabRecord.selected ? "archive.png" : "archive-grey.png")
                    Layout.preferredWidth: Theme.mainTabIconSize
                    Layout.preferredHeight: Theme.mainTabIconSize
                    fillMode: Image.PreserveAspectFit
                }
                Canvas {
                    objectName: "pinnedTab-" + capsule.identity
                    visible: capsule.pinned
                    Layout.preferredWidth: Theme.mainTabIconSize
                    Layout.preferredHeight: Theme.mainTabIconSize
                    readonly property color ink: Theme.accentInk
                    onInkChanged: requestPaint()
                    onVisibleChanged: if (visible) requestPaint()
                    Accessible.name: qsTrId("tabs.unpin")
                    onPaint: {
                        const ctx = getContext("2d");
                        ctx.reset();
                        ctx.scale(width / 16, height / 16);
                        ctx.fillStyle = ink;
                        ctx.beginPath();
                        ctx.moveTo(4, 2); ctx.lineTo(12, 2); ctx.lineTo(11, 4);
                        ctx.lineTo(11, 7); ctx.lineTo(13, 10); ctx.lineTo(9, 10);
                        ctx.lineTo(8, 15); ctx.lineTo(7, 10); ctx.lineTo(3, 10);
                        ctx.lineTo(5, 7); ctx.lineTo(5, 4); ctx.closePath(); ctx.fill();
                    }
                }
                Text {
                    objectName: "archiveTabLabel-" + capsule.index
                    Layout.fillWidth: true
                    text: root.labelFor(capsule.tabRecord)
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    font.pixelSize: Theme.mainTabSize
                    font.family: capsule.title.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                    font.weight: capsule.tabRecord.selected ? Theme.mainTabActiveWeight : Theme.mainTabInactiveWeight
                    color: capsule.tabRecord.selected ? Theme.text
                        : root.wallpaperBackdrop ? Theme.wallpaperGlassInk : Theme.textSecondary
                }
                Item {
                    Layout.preferredWidth: Theme.mainTabCloseSize
                    Layout.preferredHeight: Theme.mainTabCloseSize
                    ArchiveAction {
                        id: tabClose
                        objectName: "archiveTabClose"
                        anchors.fill: parent
                        visible: (root.sessionControls || root.archiveTitle.length > 0) && !(root.tabCount === 1 && root.idleWelcome) && (capsule.tabRecord.selected || hover.hovered || capsule.activeFocus)
                        circular: true
                        leftPadding: 0
                        rightPadding: 0
                        glyphSize: Theme.mainUnits(20)
                        asset: "close"
                        enabled: visible && (root.sessionControls ? capsule.identity.length > 0 && root.tabs.some(tab => tab.id === capsule.identity) : root.canClose)
                        focusPolicy: visible ? Qt.StrongFocus : Qt.NoFocus
                        Accessible.name: qsTrId("tabs.close").arg(root.labelFor(capsule.tabRecord))
                        Accessible.role: Accessible.Button
                        Accessible.onPressAction: if (tabClose.enabled) tabClose.click()
                        explanation: Accessible.name
                        onClicked: root.closeTab(capsule.identity)
                    }
                }
            }
        }
    }
    CommandMenu {
        id: tabContext
        objectName: "archiveTabContextMenu"
        CommandMenuItem {
            objectName: "archiveTabContextClose"
            text: qsTrId("tabs.closeCommand")
            enabled: root.contextIndex >= 0
            onTriggered: root.tabClosed(root.contextIdentity)
        }
        CommandMenuItem {
            objectName: "archiveTabContextCloseOthers"
            text: qsTrId("tabs.closeOthers")
            enabled: root.contextIndex >= 0 && root.tabs.some(tab => !tab.pinned && tab.id !== root.contextIdentity)
            onTriggered: root.otherTabsClosed(root.contextIdentity)
        }
        CommandMenuItem {
            objectName: "archiveTabContextCloseRight"
            text: qsTrId("tabs.closeRight")
            enabled: root.contextIndex >= 0 && root.tabs.slice(root.contextIndex + 1).some(tab => !tab.pinned)
            onTriggered: root.rightTabsClosed(root.contextIdentity)
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            objectName: "archiveTabContextPin"
            text: root.tabs[root.contextIndex]?.pinned ? qsTrId("tabs.unpin") : qsTrId("tabs.pin")
            enabled: root.contextIndex >= 0
            onTriggered: root.pinRequested(root.contextIdentity)
        }
        CommandMenuItem {
            text: qsTrId("tabs.find")
            asset: "search"
            shortcutLabel: Qt.platform.os === "osx" ? "Shift+⌘A" : "Ctrl+Shift+A"
            enabled: root.tabs.length > 1
            onTriggered: Qt.callLater(root.findTab)
        }
    }
    ArchiveAction {
        id: newTab
        objectName: "archiveNewTab"
        x: tabStrip.x + tabStrip.width + Theme.mainTabGap
        anchors.verticalCenter: parent.verticalCenter
        width: Theme.mainUnits(36)
        height: Theme.mainUnits(32)
        glyphSize: Theme.mainUnits(26)
        asset: "plus"
        enabled: root.canOpen
        Accessible.name: root.sessionControls ? qsTrId("ui.e5ab37895edd") : qsTrId("ui.1b59353f1874")
        explanation: qsTrId("ui.e5ab37895edd")
        onClicked: root.openRequested()
    }
    Row {
        id: overflowControls
        x: newTab.x + newTab.width + Theme.mainTabGap
        anchors.verticalCenter: parent.verticalCenter
        visible: root.overflowing
        spacing: Theme.mainTabControlGap
        ArchiveAction {
            objectName: "archiveTabsPrevious"
            width: Theme.mainTabControlSize
            height: width
            asset: "chevron-right"
            glyphMirrored: true
            enabled: tabStrip.contentX > tabStrip.originX + 0.5
            autoRepeat: true
            Accessible.name: qsTrId("tabs.previous")
            explanation: Accessible.name
            onClicked: root.scrollTabs(-root.capsuleWidth - Theme.mainTabGap)
        }
        ArchiveAction {
            objectName: "archiveTabsNext"
            width: Theme.mainTabControlSize
            height: width
            asset: "chevron-right"
            enabled: tabStrip.contentX + tabStrip.width < tabStrip.originX + root.totalTabWidth - 0.5
            autoRepeat: true
            Accessible.name: qsTrId("tabs.next")
            explanation: Accessible.name
            onClicked: root.scrollTabs(root.capsuleWidth + Theme.mainTabGap)
        }
        ArchiveAction {
            id: listButton
            objectName: "archiveTabList"
            width: Theme.mainTabControlSize
            height: width
            asset: "chevron-down"
            Accessible.name: qsTrId("tabs.list")
            explanation: Accessible.name
            onClicked: root.findTab()
            CommandMenu {
                id: tabList
                objectName: "archiveTabListMenu"
                x: listButton.width - width
                y: listButton.height + Theme.mainPopupGap
                width: Math.min(Theme.menuWidth, root.width - Theme.menuViewportInset * 2)
                height: Math.min(naturalContentHeight + footerHeight + padding * 2, root.Window.height - root.height - margins * 2)
                property string filter: ""
                readonly property var matches: root.tabs.filter(tab => root.labelFor(tab).toLowerCase().includes(filter.toLowerCase()))
                onOpened: if (footerItem) footerItem.forceActiveFocus(Qt.PopupFocusReason)
                footerComponent: OperationField {
                    id: tabSearchInput
                    objectName: "archiveTabSearch"
                    placeholderText: qsTrId("tabs.find")
                    Accessible.name: placeholderText
                    onTextEdited: tabList.filter = text
                    Connections { target: tabList; function onAboutToShow() { tabSearchInput.clear(); } }
                    Keys.onPressed: event => {
                        if (event.key === Qt.Key_Home && !text.length) {
                            tabList.focusBoundary(false);
                            event.accepted = true;
                        }
                    }
                    Keys.onDownPressed: tabList.focusBoundary(false)
                    onAccepted: {
                        if (!tabList.matches.length) return;
                        const id = tabList.matches[0].id;
                        tabList.close();
                        root.tabSelected(id);
                    }
                }
                Instantiator {
                    model: tabList.matches
                    delegate: CommandMenuItem {
                        required property var modelData
                        required property int index
                        shortcutLabel: !tabList.filter && index < 9 && root.tabs.length > 1
                            ? (Qt.platform.os === "osx" ? "⌘" : "Ctrl+") + (index + 1) : ""
                        objectName: "archiveTabListItem-" + modelData.id
                        text: root.labelFor(modelData)
                        userData: modelData.title.length > 0
                        checkable: true
                        checked: modelData.selected
                        onTriggered: root.tabSelected(modelData.id)
                    }
                    onObjectAdded: (index, object) => tabList.insertItem(index, object)
                    onObjectRemoved: (index, object) => tabList.removeItem(object)
                }
            }
        }
    }
    Rectangle {
        objectName: "archiveTabDragPreview"
        visible: root.reordering
        z: 10
        x: root.dragX
        y: tabStrip.y
        width: root.capsuleWidth
        height: root.capsuleHeight
        radius: height / 2
        color: Theme.surface
        border.color: Theme.accent
        Accessible.ignored: true
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Theme.mainUnits(15)
            anchors.rightMargin: Theme.mainUnits(15)
            spacing: Theme.mainTabTextGap
            UiIcon {
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "archive.png"
                Layout.preferredWidth: Theme.mainTabIconSize
                Layout.preferredHeight: Theme.mainTabIconSize
                fillMode: Image.PreserveAspectFit
            }
            Text {
                Layout.fillWidth: true
                text: root.draggedTitle
                textFormat: Text.PlainText
                elide: Text.ElideRight
                font.pixelSize: Theme.mainTabSize
                font.family: root.draggedUserData ? Theme.userDataFontFamily : Theme.uiFontFamily
                font.weight: root.draggedSelected ? Theme.mainTabActiveWeight : Theme.mainTabInactiveWeight
                color: Theme.text
            }
        }
    }
    Rectangle {
        objectName: "archiveTabDropIndicator"
        visible: root.reordering && root.dropIndex !== root.dragFrom
        z: 11
        x: Math.max(tabStrip.x, Math.min(tabStrip.x + tabStrip.width - width, tabStrip.x + (root.dropIndex + (root.dropIndex > root.dragFrom ? 1 : 0)) * (root.capsuleWidth + Theme.mainTabGap) - tabStrip.contentX + tabStrip.originX - Theme.mainTabGap / 2))
        y: tabStrip.y
        width: Theme.mainTabDropIndicatorWidth
        height: root.capsuleHeight
        radius: width / 2
        color: Theme.accent
    }
    Timer {
        interval: Theme.mainTabDragScrollInterval
        repeat: true
        running: root.reordering && root.overflowing
        onTriggered: {
            const left = tabStrip.x, right = left + tabStrip.width;
            if (root.dragPointerX < left + Theme.mainTabDragEdge)
                root.scrollTabs(-Theme.mainTabDragScrollStep);
            else if (root.dragPointerX > right - Theme.mainTabDragEdge)
                root.scrollTabs(Theme.mainTabDragScrollStep);
            root.updateReorder(root.dragPointerX, root.dragPointerY);
        }
    }
    ArchiveAction {
        id: settingsButton
        objectName: "archiveSettings"
        anchors.right: parent.right
        anchors.rightMargin: Theme.mainSettingsRightInset + (root.windowsControls ? captionControls.width + root.captionRightInset : 0)
        anchors.verticalCenter: parent.verticalCenter
        width: Theme.mainSettingsSize
        height: Theme.mainSettingsSize
        glyphSize: Theme.mainToolbarIconSize
        asset: "settings"
        Accessible.name: qsTrId("settings.title")
        explanation: Accessible.name
        onClicked: root.settingsRequested()
    }
    Row {
        id: captionControls
        objectName: "windowCaptionControls"
        anchors.right: parent.right
        anchors.rightMargin: root.captionRightInset
        height: root.height
        visible: root.windowsControls
        WindowCaptionButton {
            objectName: "windowMinimize"
            linuxStyle: root.linuxControls
            glassBackground: !!root.wallpaperBackdrop
            height: captionControls.height
            captionAction: "minimize"
            text: qsTrId("window.minimize")
            onClicked: root.minimizeRequested()
        }
        WindowCaptionButton {
            objectName: "windowMaximize"
            linuxStyle: root.linuxControls
            glassBackground: !!root.wallpaperBackdrop
            height: captionControls.height
            captionAction: root.maximized ? "restore" : "maximize"
            text: root.maximized ? qsTrId("window.restore") : qsTrId("window.maximize")
            onClicked: root.maximizeRequested()
        }
        WindowCaptionButton {
            objectName: "windowClose"
            linuxStyle: root.linuxControls
            glassBackground: !!root.wallpaperBackdrop
            height: captionControls.height
            captionAction: "close"
            text: qsTrId("window.close")
            onClicked: root.windowCloseRequested()
        }
    }
}
