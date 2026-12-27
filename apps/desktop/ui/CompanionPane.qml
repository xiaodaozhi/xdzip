pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import QtQml.Models
import Xdzip.Native

FocusScope {
    id: pane
    objectName: "companionPane"
    required property var page
    required property var primary
    required property Item primaryArea
    required property var tabs
    property string peerId: ""
    readonly property var peer: peerId && tabs.some(t => t.id === peerId) ? page.sessionManager.peer(peerId) : null
    readonly property bool local: !peerId
    readonly property string path: local ? disk.folder : peer ? peer.sourcePath : ""
    readonly property bool available: local ? !!disk.folder : !!peer && peer.ready && !peer.busy
    property var picked: []
    required property real rowHeight
    required property real headerHeight
    property bool hovering: false
    property bool dragging: false
    property string token: ""
    property string dragSession: ""
    property string dragDirectory: ""
    property string failure: ""
    signal compareRequested(string path)
    signal dismissed()
    property bool initialized: false
    Component.onCompleted: Qt.callLater(init)
    function init() {
        if (initialized || !visible) return;
        initialized = true;
        if (tabs.length) peerId = tabs[0].id;
        else choose();
    }
    function choose() {
        const folder = primary.chooseComparisonBase(true, page.windowHost);
        if (folder) browse(folder);
    }
    function browse(path) {
        if (!disk.browse(path)) { failure = qsTrId("nav.missing"); return; }
        failure = "";
        peerId = "";
        picked = [];
    }
    function hit(item, x, y) {
        const p = item.mapToItem(pane, x, y);
        return visible && contains(p);
    }
    function destination() {
        return { target: peerId || "local", companion: true, session: peer ? peer.sessionId : "",
                 directory: peer ? peer.directoryId : disk.folder,
                 title: peer ? peer.title : disk.folder, permitted: available && (local || peer.canUpdateArchive),
                 message: peer ? peer.addDropMessage : qsTrId("nav.missing") };
    }
    function send() {
        if (!available || !primary.selectedCount) return;
        if (local) primary.extractHere(disk.folder);
        else if (!primary.copyTo(peer, peer.directoryId)) failure = qsTrId("copyEntries.expired");
    }
    function receive() {
        if (!available || !primary.canUpdateArchive || primary.busy) return;
        if (!local) {
            if (!peer.copyTo(primary, primary.directoryId)) failure = qsTrId("copyEntries.expired");
            return;
        }
        const paths = disk.verifiedPaths(picked);
        if (!paths.length) { failure = qsTrId("nav.missing"); return; }
        page.addFromPeer(paths);
    }
    function finish(drop) {
        if (drop && dragging && hovering && primary.sessionId === dragSession && primary.directoryId === dragDirectory
            && (local || (peer && peer.internalDragCurrent(token)))) receive();
        if (token && peer) peer.cancelInternalDrag(token);
        token = ""; dragging = false; hovering = false;
    }
    onPeerIdChanged: { finish(false); failure = ""; picked = []; }
    onTabsChanged: if (visible && peerId && !tabs.some(t => t.id === peerId)) { peerId = ""; failure = qsTrId("nav.missing"); }
    onVisibleChanged: if (visible) Qt.callLater(init); else finish(false)
    LocalFiles { id: disk }
    Rectangle { anchors.fill: parent; color: Theme.surface }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        PaneHeader {
            Layout.fillWidth: true
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.mainFileActionGap
                Tool {
                    label: qsTrId("ui.963f3b5d1c4f"); asset: "chevron-up"
                    enabled: pane.available
                    onClicked: if (pane.local) { if (disk.up()) pane.picked = []; } else pane.peer.navigateUp()
                }
                OperationPathText {
                    objectName: "companionPath"
                    pathActions: pane.available
                    fullPath: {
                        if (pane.local || !pane.peer) return pane.path;
                        const parents = pane.peer.parentBreadcrumbs;
                        const trail = parents.length ? parents.slice(1).map(crumb => crumb.label).concat([pane.peer.title]) : [];
                        return [pane.path].concat(trail).concat([pane.peer.location]).filter(s => s).join(" / ");
                    }
                    Layout.fillWidth: true
                    font.pixelSize: Theme.mainHeaderSize
                    font.family: Theme.userDataFontFamily
                    color: Theme.text
                    text: pane.local ? disk.folder || qsTrId("ui.3fb3d26f0ffd") : pane.peer ? pane.peer.title + (pane.peer.location ? " / " + pane.peer.location : "") : ""
                }
                Tool {
                    id: pick
                    objectName: "companionSource"
                    asset: "chevron-down"; label: qsTrId("nav.source")
                    onClicked: sources.popup(pick, 0, height)
                    CommandMenu {
                        id: sources
                        CommandMenuItem { text: qsTrId("ui.3fb3d26f0ffd"); onTriggered: pane.choose() }
                        Instantiator {
                            model: pane.tabs
                            delegate: CommandMenuItem {
                                required property var modelData
                                text: modelData.title
                                userData: true
                                checkable: true
                                checked: pane.peerId === modelData.id
                                onTriggered: pane.peerId = modelData.id
                            }
                            onObjectAdded: (index, item) => sources.insertItem(index + 1, item)
                            onObjectRemoved: (index, item) => sources.removeItem(item)
                        }
                    }
                }
                Tool { label: qsTrId("tabs.closeCommand"); asset: "close"; onClicked: pane.dismissed() }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: pane.headerHeight
            color: Theme.canvas
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Theme.mainFileActionGap
                anchors.rightMargin: Theme.mainFileActionGap
                spacing: Theme.mainFileActionGap
                Tool {
                    objectName: "copyToPrimary"
                    asset: "arrow-right"; glyphMirrored: true
                    label: qsTrId("nav.left")
                    enabled: pane.available && pane.primary.canUpdateArchive && !pane.primary.busy && (pane.local ? pane.picked.length > 0 : pane.peer.selectedCount > 0)
                    onClicked: pane.receive()
                }
                Tool {
                    objectName: "copyToPeer"
                    asset: "arrow-right"; label: qsTrId("nav.right")
                    enabled: pane.available && !pane.primary.busy && pane.primary.selectedCount > 0 && (pane.local || pane.peer.canUpdateArchive)
                    onClicked: pane.send()
                }
                Item { Layout.fillWidth: true }
                ArchiveAction {
                    objectName: "comparePanes"
                    text: qsTrId("compare.title")
                    enabled: pane.available && !pane.primary.busy && (pane.local || !pane.peer.parentBreadcrumbs.length)
                    onClicked: pane.compareRequested(pane.path)
                }
            }
        }
        Text {
            Layout.fillWidth: true
            Layout.margins: Theme.mainFileActionGap
            visible: !!text
            text: pane.failure
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.pixelSize: Theme.mainHeaderSize
            color: Theme.menuDanger
        }
        ListView {
            id: files
            objectName: "companionFiles"
            Layout.fillHeight: true
            Layout.fillWidth: true
            clip: true
            focus: true
            activeFocusOnTab: true
            ScrollBar.vertical: ScrollBar {}
            model: pane.local ? (disk.folder ? diskEntries : null) : archiveEntries
            keyNavigationEnabled: true
            onCountChanged: if (count > 0 && currentIndex < 0) currentIndex = 0
            onModelChanged: currentIndex = count ? 0 : -1
            Keys.onReturnPressed: if (currentItem) currentItem.open()
            Keys.onSpacePressed: if (currentItem) currentItem.select(Qt.ControlModifier)
            Keys.onPressed: event => {
                if (event.matches(StandardKey.Copy)) { pane.receive(); event.accepted = true; }
                else if (event.matches(StandardKey.Paste)) { pane.send(); event.accepted = true; }
            }
            Text {
                anchors.centerIn: parent
                visible: !files.count && pane.available && !pane.failure
                text: qsTrId("nav.empty")
                color: Theme.textSecondary
                font.pixelSize: Theme.mainBodySize
            }
        }
    }
    Rectangle { width: 1; height: parent.height; color: pane.activeFocus ? Theme.accent : Theme.border }
    Rectangle { anchors.fill: parent; visible: pane.page.companionHover; color: "transparent"; border.width: 2; border.color: Theme.accent }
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
        property string path: ""
        objectName: "companionRow" + index
        width: files.width
        height: pane.rowHeight
        color: marked ? Theme.selection : hover.hovered ? Theme.controlHover : Theme.surface
        Accessible.name: label
        Accessible.role: Accessible.ListItem
        Accessible.selected: marked
        Accessible.onPressAction: select(0)
        function open() {
            if (!pane.available) return;
            if (!pane.local) pane.peer.enterDirectory(index);
            else if (folder) pane.browse(path);
            else pane.primary.requestOpen(path);
        }
        function select(modifiers) {
            if (!pane.available) return;
            files.currentIndex = index;
            files.forceActiveFocus();
            const toggle = modifiers & Qt.ControlModifier;
            if (!pane.local) {
                if (toggle) pane.peer.selectRow(index);
                else if (modifiers & Qt.ShiftModifier) pane.peer.selectRangeTo(index);
                else pane.peer.selectOnlyRow(index);
            } else pane.picked = !toggle ? [path] : marked ? pane.picked.filter(p => p !== path) : pane.picked.concat([path]);
        }
        HoverHandler { id: hover }
        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: Theme.mainEntrySeparatorHeight
            color: Theme.border
            opacity: 0.45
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
            anchors.leftMargin: Theme.mainNameTextInset
            anchors.rightMargin: Theme.mainPaneInset
            anchors.verticalCenter: parent.verticalCenter
            font.pixelSize: Theme.mainTableSize
            font.family: Theme.userDataFontFamily
            textFormat: Text.PlainText
            text: row.label
            color: Theme.text
            elide: Text.ElideMiddle
        }
        SelectionCheck {
            objectName: "companionCheck" + row.index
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
                if (!row.marked) row.select(0);
                if (pane.peer) pane.token = pane.peer.beginInternalDrag(row.index, pane.page.windowHost);
                pane.dragSession = pane.primary.sessionId;
                pane.dragDirectory = pane.primary.directoryId;
                pane.dragging = true;
            }
            onTransferMovedTo: p => pane.hovering = pane.primaryArea.contains(pointer.mapToItem(pane.primaryArea, p.x, p.y))
            onTransferReleased: pane.finish(true)
            onTransferCancelled: pane.finish(false)
        }
    }
}
