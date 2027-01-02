pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQml.Models
import Xdzip.Native
import "DiskPaths.js" as DiskPaths

FocusScope {
    id: pane
    required property bool isRight
    required property var other
    required property var workspace
    objectName: isRight ? "companionPane" : "primaryPane"
    readonly property string prefix: isRight ? "companion" : "primary"
    readonly property var page: workspace.page
    readonly property var primary: workspace.primary
    readonly property real rowHeight: workspace.rowHeight
    readonly property var tabs: page.windowHost.sessionTabs.filter(t => t.ready)
    property var host: isRight ? null : page
    property bool local: isRight
    readonly property var peer: !local && host ? host.controller : null
    readonly property bool available: local ? !!disk.folder : !!peer && peer.ready && !peer.busy
    readonly property int selected: local ? picked.length : peer ? peer.selectedCount : 0
    readonly property string path: local ? disk.folder : peer ? peer.sourcePath : ""
    readonly property string nativePath: DiskPaths.toNativeSeparators(path)
    readonly property string label: local ? nativePath : peer ? [peer.title, peer.location.replace(/\/+$/, "")].filter(s => s).join(" / ") : ""
    readonly property string key: local ? JSON.stringify([path,picked]) : peer ? JSON.stringify([peer.sessionId,peer.directoryId,peer.queryToken]) : ""
    readonly property bool targetHover: workspace.dragging === other && workspace.hovering
    property var picked: []
    property int anchorRow: -1
    property int diskSort: 1
    readonly property real sizeWidth: Math.round(Theme.mainTableSize * 8.4)
    readonly property real dateWidth: width > sizeWidth * 4.6 ? Math.round(Theme.mainTableSize * 8.6) : 0
    readonly property int sortCode: local ? diskSort : peer ? peer.sortOrder : 0
    function order(field) {
        if (!available) return;
        anchorRow = -1;
        if (local) {
            const code = field === 4 ? 11 : 1 + field * 2;
            diskSort = diskSort === code ? code + 1 : code;
            disk.orderBy(field === 4 ? 3 : field, diskSort !== code);
        } else peer.sortByColumn(field);
    }
    function selectAll(on) {
        if (!available) return;
        if (!local) peer.selectAll(on);
        else picked = on ? Array.from(disk.range(0, files.count - 1)) : [];
    }
    onPickedChanged: if (!picked.length) anchorRow = -1
    property string failure: ""
    property var previous: []
    property var following: []
    property bool initialized: false
    Component.onCompleted: Qt.callLater(init)
    onVisibleChanged: if (visible) Qt.callLater(init)
    function init() {
        if (initialized || !visible || !isRight) return;
        initialized = true;
        const tab = tabs.find(t => t.id !== page.sessionIdentity);
        if (tab) openTab(tab.id);
        else browse(primary.containingFolder());
    }
    function openTab(id) {
        if (!isRight && id === page.sessionIdentity) {
            host = page;
            local = false;
            failure = "";
            return;
        }
        const source = page.sessionManager.peer(id);
        if (!source) { failure = qsTrId("nav.missing"); return; }
        loadArchive(source.sourcePath, source.place(false));
    }
    function openArchive(file) { loadArchive(file, null); }
    function openLocalFile(file) {
        switch (primary.openPaneFile(file)) {
        case BrowserController.PaneFileArchive:
            openArchive(file);
            break;
        case BrowserController.PaneFileMissing:
            failure = qsTrId("nav.missing");
            break;
        case BrowserController.PaneFileOpenFailed:
            failure = qsTrId("result.fileOpenFailed");
            break;
        default:
            failure = "";
        }
    }
    function loadArchive(file, place) {
        if (!file || !page.sessionManager) return;
        const backing = page.sessionManager.panePage(page.sessionIdentity, isRight);
        if (!backing || backing.controller.busy) { failure = qsTrId("panes.unavailable"); return; }
        files.forceActiveFocus();
        host = backing;
        local = false;
        failure = "";
        host.controller.openPath(file);
        if (place && !host.controller.visit(place)) failure = qsTrId("nav.missing");
        files.positionViewAtBeginning();
    }
    function choose(folder) {
        const file = primary.choosePaneLocation(folder, page.windowHost);
        if (file) { if (folder) browse(file); else openArchive(file); }
    }
    function browse(path) { changeFolder(path, 0); }
    function focusDestination() {
        files.forceActiveFocus(Qt.ShortcutFocusReason);
    }
    function editPath() { editor.editPath(); }
    onActiveFocusChanged: if (activeFocus) workspace.lastRight = isRight
    function changeFolder(path, direction) {
        const old = disk.folder;
        if (!disk.browse(path)) { failure = qsTrId("nav.missing"); return false; }
        if (old && old !== disk.folder) {
            if (direction === -1) {
                previous = previous.slice(0,-1);
                following = following.concat([old]);
            } else {
                previous = previous.slice(-63).concat([old]);
                following = direction === 1 ? following.slice(0,-1) : [];
            }
        }
        failure = "";
        local = true;
        picked = [];
        files.positionViewAtBeginning();
        return true;
    }
    function travel(next) {
        if (!local) { if (peer) peer.travel(next); return; }
        const locations = next ? following : previous;
        if (locations.length) changeFolder(locations[locations.length - 1], next ? 1 : -1);
    }
    function up() {
        if (!available) return;
        if (!local) {
            if (peer.location || peer.parentBreadcrumbs.length) peer.navigateUp();
            else browse(peer.containingFolder());
            return;
        }
        const old = disk.folder;
        if (disk.up() && old !== disk.folder) {
            previous = previous.slice(-63).concat([old]);
            following = []; picked = []; failure = "";
            files.positionViewAtBeginning();
        }
    }
    function verified() { return disk.verifiedPaths(picked); }
    LocalFiles { id: disk }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        PaneHeader {
            id: navigation
            Layout.fillWidth: true
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.mainFileActionGap
                Tool {
                    asset: "chevron-right"
                    glyphMirrored: true
                    label: qsTrId("nav.back")
                    enabled: pane.available && (pane.local ? pane.previous.length > 0 : pane.peer.canBack)
                    onClicked: pane.travel(false)
                }
                Tool {
                    asset: "chevron-right"
                    label: qsTrId("nav.forward")
                    enabled: pane.available && (pane.local ? pane.following.length > 0 : pane.peer.canForward)
                    onClicked: pane.travel(true)
                }
                Tool {
                    objectName: pane.prefix + "Up"
                    asset: "arrow-up"
                    label: qsTrId("ui.963f3b5d1c4f")
                    enabled: pane.available
                    onClicked: pane.up()
                }
                Rectangle {
                    id: addressBox
                    objectName: pane.prefix + "Address"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    implicitHeight: Math.max(Theme.mainIconButtonSize, address.implicitHeight + Theme.mainUnits(10))
                    color: pick.down ? Theme.controlPressed
                        : addressHover.hovered ? (Theme.dark ? Theme.controlHover : Theme.surface) : Theme.canvas
                    radius: Theme.operationControlRadius
                    border.color: Theme.operationFieldBorder
                    FolderAddress {
                        id: editor
                        objectName: pane.prefix + "AddressEditor"
                        anchors.fill: parent
                        local: pane.local
                        fullPath: address.fullPath
                        folder: pane.local ? pane.nativePath : (pane.peer?.location ?? "")
                        model: pane.local ? disk : pane.peer
                        navigate: path => pane.local ? pane.changeFolder(path, 0) : pane.peer.browseFolder(path)
                        onFinished: pane.focusDestination()
                    }
                    HoverHandler { id: addressHover; blocking: false }
                    OperationPathText {
                        id: address
                        objectName: pane.prefix + "Path"
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.mainUnits(12)
                        anchors.right: pick.left
                        anchors.verticalCenter: parent.verticalCenter
                        font.pixelSize: Theme.mainHeaderSize
                        font.family: Theme.userDataFontFamily
                        color: Theme.text
                        text: pane.label || qsTrId("nav.source")
                        pathActions: !!pane.path
                        visible: !editor.visible
                        customMenu: () => editor.showChoices(address, 0, address.height)
                        fullPath: {
                            if (!pane.peer) return pane.nativePath;
                            const parents = pane.peer.parentBreadcrumbs;
                            const trail = parents.length ? parents.slice(1).map(crumb => crumb.label).concat([pane.peer.title]) : [];
                            return [pane.nativePath].concat(trail).concat([pane.peer.location]).filter(s => s).join(" / ");
                        }
                        TapHandler { onTapped: pane.available ? editor.editPath() : pick.click() }
                    }
                    Tool {
                        id: pick
                        visible: !editor.visible
                        objectName: pane.prefix + "Source"
                        anchors.right: parent.right
                        anchors.verticalCenter: parent.verticalCenter
                        asset: "chevron-down"
                        background: Item {}
                        label: pane.isRight ? qsTrId("nav.source") : qsTrId("panes.source")
                        function showSources() {
                            if (!visible || !enabled) return;
                            forceActiveFocus(Qt.PopupFocusReason);
                            sources.open();
                        }
                        // Finish the press/release and focus handoff before the popup takes focus.
                        onClicked: Qt.callLater(pick.showSources)
                        CommandMenu {
                            id: sources
                            objectName: pane.prefix + "Menu"
                            parent: pick
                            width: addressBox.width
                            x: -pick.x
                            y: addressBox.height - pick.y + Theme.mainPopupGap
                            CommandMenuItem { text: qsTrId("panes.archive"); onTriggered: pane.choose(false) }
                            CommandMenuItem { text: qsTrId("panes.folder"); onTriggered: pane.choose(true) }
                            CommandMenuSeparator { visible: pane.tabs.length > 0 }
                            Instantiator {
                                model: pane.tabs
                                delegate: CommandMenuItem {
                                    required property var modelData
                                    text: modelData.title
                                    userData: true
                                    onTriggered: pane.openTab(modelData.id)
                                }
                                onObjectAdded: (index, item) => sources.insertItem(index + 3, item)
                                onObjectRemoved: (index, item) => sources.removeItem(item)
                            }
                        }
                    }
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: pane.workspace.headerHeight
            color: pane.workspace.glassTint(Theme.canvas, Theme.wallpaperArchiveTableHeaderExposure)
            Rectangle {
                objectName: pane.prefix + "ActiveMark"
                visible: pane.workspace.focusedPane === pane
                anchors.top: parent.top
                width: parent.width
                height: Theme.mainUnits(2)
                color: Theme.accent
            }
            SelectionCheck {
                x: Theme.mainCheckboxInset
                anchors.verticalCenter: parent.verticalCenter
                enabled: pane.available && files.count > 0 && (!pane.local || files.count <= 10000)
                checkState: pane.selected === 0 ? Qt.Unchecked : pane.selected === files.count ? Qt.Checked : Qt.PartiallyChecked
                nextCheckState: () => checkState === Qt.Checked ? Qt.Unchecked : Qt.Checked
                Accessible.name: qsTrId("ui.6f0c67b2ca91")
                onClicked: pane.selectAll(checkState === Qt.Checked)
            }
            Heading {
                field: 0
                text: qsTrId("ui.d44e9b3d3b31") + "   " + (pane.selected ? qsTrId("ui.aeb126abb448", pane.selected) : qsTrId("ui.569488175a99", files.count))
                x: Theme.mainNameHeaderInset
                width: Math.max(0, sizeTitle.x - x - Theme.mainFileActionGap)
            }
            Heading {
                id: sizeTitle
                field: 1
                text: qsTrId("search.size")
                width: pane.sizeWidth
                x: dateTitle.x - width
            }
            Heading {
                id: dateTitle
                field: 4
                visible: width > 0
                text: qsTrId("ui.2cbced881b2d")
                width: pane.dateWidth
                x: parent.width - width
            }
        }
        Text {
            visible: !!text
            Layout.fillWidth: true
            Layout.margins: visible ? Theme.mainFileActionGap : 0
            text: pane.failure || (pane.peer ? pane.peer.toolbarError || (!pane.peer.ready ? pane.peer.message : "") : "")
            textFormat: Text.PlainText
            elide: Text.ElideMiddle
            color: pane.workspace.wallpaperGlass ? Theme.wallpaperGlassDangerInk : Theme.menuDanger
            font.pixelSize: Theme.mainSummarySize
        }
        ListView {
            id: files
            focus: true
            activeFocusOnTab: true
            objectName: pane.prefix + "Files"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            model: pane.local ? (disk.folder ? diskEntries : null) : archiveEntries
            ScrollBar.vertical: ScrollBar {}
            keyNavigationEnabled: true
            property bool keyboardCursor: false
            onActiveFocusChanged: if (!activeFocus) keyboardCursor = false
            onCountChanged: if (count > 0 && currentIndex < 0) currentIndex = 0
            onModelChanged: currentIndex = count ? 0 : -1
            Keys.onEscapePressed: event => {
                if (pane.workspace && pane.workspace.dragging) {
                    pane.workspace.finish(false);
                    event.accepted = true;
                }
            }
            Keys.onReturnPressed: if (currentItem) (currentItem as FileRow).open()
            Keys.onSpacePressed: if (currentItem) (currentItem as FileRow).select(Qt.ControlModifier, true)
            Keys.onPressed: event => {
                if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) keyboardCursor = true;
                else if (event.matches(StandardKey.SelectAll)) { pane.selectAll(true); event.accepted = true; }
                else if (event.key === Qt.Key_Backspace) { pane.up(); event.accepted = true; }
                else if (event.key === Qt.Key_F5) { pane.workspace.transfer(pane); event.accepted = true; }
                else if (event.modifiers & Qt.AltModifier && (event.key === Qt.Key_Left || event.key === Qt.Key_Right)) {
                    pane.travel(event.key === Qt.Key_Right); event.accepted = true;
                }
            }
            Text {
                anchors.centerIn: parent
                visible: !files.count && pane.available && !pane.failure
                text: qsTrId("nav.empty")
                color: pane.page.archiveSecondaryInk
                font.pixelSize: Theme.mainBodySize
            }
            BusyIndicator { anchors.centerIn: parent; running: !!pane.peer && pane.peer.busy }
        }
    }
    Rectangle {
        objectName: pane.prefix + "ListGlassTint"
        x: files.x
        y: files.y
        width: files.width
        height: files.height
        z: -1
        visible: pane.workspace.wallpaperGlass
        color: Theme.wallpaperArchiveListTint
    }
    Rectangle {
        y: navigation.y
        width: navigation.width
        height: navigation.height
        z: -1
        color: pane.workspace.glassTint(Theme.surface, Theme.wallpaperArchiveToolbarExposure)
    }
    Rectangle {
        anchors.fill: parent
        visible: pane.targetHover
        color: "transparent"
        border.width: 2
        border.color: pane.workspace.allowed(pane.other, pane) ? Theme.accent : Theme.menuDanger
    }
    component Heading: Text {
        id: caption
        required property int field
        readonly property int code: field === 4 ? 11 : field * 2 + 1
        readonly property bool sorted: pane.sortCode === code || pane.sortCode === code + 1
        objectName: pane.prefix + "Sort" + field
        height: parent.height
        rightPadding: Theme.mainPaneInset + (sorted ? Theme.mainViewIconSize : 0)
        color: activeFocus || hoverTitle.hovered ? Theme.accentInk : pane.page.archiveSecondaryInk
        horizontalAlignment: field === 0 ? Text.AlignLeft : Text.AlignRight
        verticalAlignment: Text.AlignVCenter
        font.pixelSize: Theme.mainHeaderSize
        elide: Text.ElideRight
        activeFocusOnTab: true
        Accessible.role: Accessible.Button
        Accessible.name: text
        Accessible.onPressAction: pane.order(field)
        Keys.onReturnPressed: pane.order(field)
        Keys.onSpacePressed: pane.order(field)
        TapHandler { onTapped: pane.order(caption.field) }
        HoverHandler { id: hoverTitle }
        UiIcon {
            visible: caption.sorted
            anchors.right: parent.right
            anchors.rightMargin: Theme.mainPaneInset
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.mainViewIconSize
            height: width
            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "sort-ascending.png"
            rotation: pane.sortCode === caption.code ? 0 : 180
        }
    }
    component Tool: ArchiveAction {
        required property string label
        Accessible.name: label
        explanation: label
        implicitWidth: Theme.mainIconButtonSize
        implicitHeight: Theme.mainIconButtonSize
    }
    DelegateModel {
        id: diskEntries
        model: disk
        rootIndex: disk.folderIndex
        delegate: FileRow {
            required property string fileName
            required property string filePath
            required property bool folderEntry
            required property string fileBytes
            required property string fileDay
            bytes: fileBytes
            day: fileDay
            label: fileName
            path: filePath
            folder: folderEntry
            marked: pane.picked.includes(filePath)
        }
    }
    DelegateModel {
        id: archiveEntries
        model: pane.peer ? pane.peer.entries : null
        delegate: FileRow {
            required property string display
            required property bool isDirectory
            required property bool chosen
            required property var cellValues
            bytes: cellValues ? cellValues[1] || "" : ""
            day: cellValues ? cellValues[4] || "" : ""
            label: display
            folder: isDirectory
            marked: chosen
        }
    }
    component FileRow: Rectangle {
        id: row
        required property int index
        required property string label
        required property bool folder
        required property bool marked
        required property string bytes
        required property string day
        readonly property bool showCursor: files.activeFocus && files.keyboardCursor && ListView.isCurrentItem
        border.width: showCursor ? 1 : 0
        border.color: Theme.accent
        property string path: ""
        objectName: pane.prefix + "Row" + index
        width: files.width
        height: pane.rowHeight
        color: {
            if (marked) return pane.page.fileSelectionFill;
            if (hover.hovered)
                return pane.workspace.wallpaperGlass ? Theme.wallpaperArchiveHighlight(Theme.controlHover) : Theme.controlHover;
            return "transparent";
        }
        Rectangle {
            objectName: pane.prefix + "SelectionMark" + row.index
            visible: pane.workspace.wallpaperGlass && row.marked
            width: Theme.mainEntrySelectionMarkWidth
            height: parent.height
            color: Theme.accentInk
        }
        Accessible.name: label
        Accessible.role: Accessible.ListItem
        Accessible.selected: marked
        Accessible.onPressAction: select(0)
        function open() {
            if (!pane.available) return;
            if (!pane.local) pane.peer.enterDirectory(index);
            else if (folder) pane.browse(path);
            else pane.openLocalFile(path);
        }
        function select(modifiers, keyboard = false) {
            if (!pane.available) return;
            files.currentIndex = index;
            files.forceActiveFocus();
            files.keyboardCursor = keyboard;
            const toggle = modifiers & Qt.ControlModifier;
            if (!pane.local) {
                if (toggle) pane.peer.selectRow(index);
                else if (modifiers & Qt.ShiftModifier) pane.peer.selectRangeTo(index);
                else pane.peer.selectOnlyRow(index);
            } else if ((modifiers & Qt.ShiftModifier) && pane.anchorRow >= 0) {
                pane.picked = Array.from(disk.range(pane.anchorRow, index));
            } else {
                pane.picked = !toggle ? [path] : marked ? pane.picked.filter(p => p !== path) : pane.picked.concat([path]);
                pane.anchorRow = index;
            }
        }
        HoverHandler { id: hover }
        Rectangle {
            visible: !row.showCursor
            anchors.bottom: parent.bottom
            width: parent.width
            height: Theme.mainEntrySeparatorHeight
            color: pane.page.archiveDividerColor
            opacity: pane.workspace.wallpaperGlass ? Theme.wallpaperGlassDividerOpacity : 0.45
        }
        UiIcon {
            anchors.left: parent.left
            anchors.leftMargin: Theme.mainNameIconInset
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.mainFileIconSize
            height: width
            source: pane.page.fileIcon(row.label, row.folder)
        }
        Text {
            anchors.left: parent.left
            anchors.right: parent.right
            id: rowNameText
            anchors.leftMargin: Theme.mainNameTextInset
            anchors.rightMargin: Theme.mainPaneInset + pane.sizeWidth + pane.dateWidth
            anchors.verticalCenter: parent.verticalCenter
            font.pixelSize: Theme.mainTableSize
            font.family: Theme.userDataFontFamily
            textFormat: Text.PlainText
            text: row.label
            color: Theme.text
            elide: row.folder ? Text.ElideMiddle : Text.ElideLeft
            CommandTooltip { requested: rowNameText.truncated && hover.hovered; userData: true; text: row.label }
        }
        Text {
            x: parent.width - pane.dateWidth - pane.sizeWidth
            width: pane.sizeWidth - Theme.mainPaneInset
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: Text.AlignRight
            text: row.folder || !row.bytes ? "" : pane.page.formatSize(row.bytes)
            elide: Text.ElideRight
            font.pixelSize: Theme.mainTableSize
            color: Theme.text
        }
        Text {
            visible: pane.dateWidth > 0
            x: parent.width - pane.dateWidth
            width: Math.max(0, pane.dateWidth - Theme.mainPaneInset)
            anchors.verticalCenter: parent.verticalCenter
            horizontalAlignment: Text.AlignRight
            text: row.day
            elide: Text.ElideRight
            font.pixelSize: Theme.mainTableSize
            color: pane.page.archiveSecondaryInk
        }
        SelectionCheck {
            objectName: pane.prefix + "Check" + row.index
            z: 2
            anchors.left: parent.left
            anchors.leftMargin: Theme.mainCheckboxInset
            anchors.verticalCenter: parent.verticalCenter
            Accessible.name: row.label
            enabled: pane.available && !!row.label
            checked: row.marked
            onClicked: row.select(Qt.ControlModifier)
        }
        ArchiveEntryPointer {
            id: pointer
            anchors.fill: parent
            onSelectionRequested: modifiers => row.select(modifiers)
            onActivationRequested: row.open()
            onTransferStartedAt: {
                files.forceActiveFocus();
                files.keyboardCursor = false;
                if (!row.marked) row.select(0);
                pane.workspace.begin(pane, row.index, row.label, row.folder);
            }
            onTransferMovedTo: p => pane.workspace.move(pane, pointer.mapToItem(pane.workspace, p.x, p.y))
            onTransferReleased: pane.workspace.finish(true)
            onTransferCancelled: if (pane && pane.workspace) pane.workspace.finish(false)
        }
    }
}
