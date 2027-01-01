pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

FocusScope {
    id: work
    objectName: "dualWorkspace"
    required property var page
    required property var primary
    required property real rowHeight
    required property real headerHeight
    property bool lastRight: false
    readonly property var focusedPane: lastRight ? rightSide : left
    property var destination: null
    property string destinationPath: ""
    Shortcut {
        sequence: "Ctrl+L"
        enabled: work.visible && work.focusedPane.available
        onActivated: work.focusedPane.editPath()
    }
    readonly property real minimum: Math.round(Theme.mainDualPaneMinimumWidth * Math.max(1, Theme.fontScale))
    readonly property bool wallpaperGlass: page.archiveWallpaperActive
    property string failure: ""
    property var dragging: null
    property string dragKey: ""
    property string dropKey: ""
    property bool hovering: false
    property string token: ""
    property var dragPreview: ({})
    property point dragPosition
    function glassTint(fill: color, exposure: real): color {
        // Both panes share the blurred glass layer behind this workspace.
        return wallpaperGlass ? Qt.rgba(fill.r, fill.g, fill.b, 1 - exposure) : fill;
    }
    function transferLabel(from, to) {
        if (from.local && !to.local) return to.isRight ? qsTrId("panes.addRight") : qsTrId("panes.addLeft");
        if (!from.local && to.local) return to.isRight ? qsTrId("panes.extractRight") : qsTrId("panes.extractLeft");
        return to.isRight ? qsTrId("nav.right") : qsTrId("nav.left");
    }
    function allowed(from, to) {
        return from.available && to.available && from.selected > 0 && !primary.busy &&
            (to.local ? !from.local || to.path !== from.path : to.peer.canUpdateArchive && (from.local || from.peer.sourcePath !== to.peer.sourcePath));
    }
    function transfer(from, dropped = false) {
        const to = from.other;
        failure = "";
        if (!allowed(from, to)) { failure = qsTrId("panes.unavailable"); return; }
        if (from.local) {
            const paths = from.verified();
            if (!paths.length) { failure = qsTrId("nav.missing"); return; }
            if (to.local) confirmCopy.offer(paths, from.path, to.path);
            else to.host.addFromPeer(paths);
        } else if (to.local) from.peer.extractHere(to.path, !dropped);
        else if (!from.peer.copyTo(to.peer, to.peer.directoryId)) { failure = qsTrId("copyEntries.expired"); return; }
        destination = to;
        destinationPath = JSON.stringify([to.path, to.label]);
    }
    function begin(from, index, name, directory) {
        finish(false);
        if (!from.available) return;
        if (from.local) {
            dragPreview = {name: name, directory: directory, count: from.selected};
        } else {
            token = from.peer.beginInternalDrag(index, page.windowHost);
            if (!token) return;
            dragPreview = from.peer.internalDragPreview(token);
        }
        dragging = from;
        dragKey = from.key;
        dropKey = from.other.key;
    }
    function move(from, position) {
        if (dragging !== from) return;
        dragPosition = position;
        hovering = from.other.contains(work.mapToItem(from.other, position.x, position.y));
    }
    function finish(drop) {
        if (!dragging) return;
        const from = dragging;
        const good = drop && hovering && dragKey === from.key && dropKey === from.other.key &&
            (from.local || (from.peer && from.peer.internalDragCurrent(token)));
        dragging = null;
        hovering = false;
        dragPreview = ({});
        if (token && from.peer) from.peer.cancelInternalDrag(token);
        token = "";
        if (good) transfer(from, true);
    }
    onVisibleChanged: if (!visible) finish(false)
    Shortcut {
        sequence: "Escape"
        enabled: work.visible && work.dragging !== null
        onActivated: work.finish(false)
        onActivatedAmbiguously: work.finish(false)
    }
    ArchiveDragPreview {
        objectName: "dualDragFeedback"
        z: 1000
        visible: work.dragging !== null && fileName.length > 0
        fileName: work.dragPreview.name || ""
        directory: work.dragPreview.directory || false
        itemCount: work.dragPreview.count || 0
        availableWidth: work.width - 2 * Theme.mainGridInset
        x: Math.max(Theme.mainGridInset, Math.min(work.dragPosition.x + Theme.dragPreviewPointerOffset, work.width - width - Theme.mainGridInset))
        y: Math.max(Theme.mainGridInset, Math.min(work.dragPosition.y + Theme.dragPreviewPointerOffset, work.height - height - Theme.mainGridInset))
    }
    function compare() {
        const current = left.local && !rightSide.local ? rightSide : left;
        const base = current.other;
        const host = current.local ? page : current.host;
        host.compareLocations({peer: base.local ? null : base.peer, baseline: base.path, current: current.local ? current.path : "",
            baselineLabel: base.label, currentLabel: current.label});
    }
    LocalCopyWindow {
        id: confirmCopy
        owner: work.page.windowHost
        onConfirmed: (inputs, destination) => {
            if (!work.primary.copyLocal(inputs, destination)) work.failure = qsTrId("copyEntries.expired");
        }
    }
    component Direction: ArchiveAction {
        required property var from
        text: work.transferLabel(from, from.other)
        asset: "arrow-right"
        glyphMirrored: from.isRight
        toolbarStyle: true
        enabled: work.allowed(from, from.other)
        explanation: !enabled && from.selected ? qsTrId("panes.unavailable")
            : [text, from.label, from.other.label].join("\n")
        Accessible.description: explanation
        onClicked: work.transfer(from)
    }
    Rectangle {
        anchors.top: parent.top
        width: parent.width
        height: toolbar.height
        color: work.glassTint(Theme.surface, Theme.wallpaperArchiveToolbarExposure)
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        RowLayout {
            id: toolbar
            Layout.fillWidth: true
            Layout.minimumHeight: Theme.mainToolbarHeight
            Layout.leftMargin: Theme.mainPaneInset
            Layout.rightMargin: Theme.mainPaneInset
            spacing: Theme.mainFileActionGap
            Direction { id: sendLeft; objectName: "copyToPrimary"; from: rightSide }
            Direction { id: sendRight; objectName: "copyToPeer"; from: left }
            Rectangle { Layout.preferredHeight: Theme.mainViewIconSize; implicitWidth: 1; color: work.page.archiveDividerColor }
            ArchiveAction {
                objectName: "comparePanes"
                text: qsTrId("compare.title")
                toolbarStyle: true
                enabled: left.available && rightSide.available && !work.primary.busy
                onClicked: work.compare()
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: Theme.mainFileActionGap
                visible: work.width > 2 * work.minimum && !!sourcePane.selected && sourcePane.other.available
                readonly property var sourcePane: work.dragging || (sendLeft.hovered ? rightSide : sendRight.hovered ? left : work.focusedPane)
                id: route
                Text {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    horizontalAlignment: Text.AlignRight
                    text: route.sourcePane.label
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Theme.mainHeaderSize
                    color: work.page.archiveSecondaryInk
                }
                UiIcon {
                    Layout.preferredWidth: Theme.mainViewIconSize
                    Layout.preferredHeight: Theme.mainViewIconSize
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "arrow-right.png"
                }
                Text {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    text: route.sourcePane.other.label
                    textFormat: Text.PlainText
                    elide: Text.ElideMiddle
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Theme.mainHeaderSize
                    color: Theme.text
                }
            }
            Item { Layout.fillWidth: !route.visible }
            ArchiveAction {
                objectName: "locateTransferTarget"
                visible: work.destination !== null && work.destinationPath === JSON.stringify([work.destination.path, work.destination.label])
                asset: "folder"
                Accessible.name: qsTrId("panes.destination")
                explanation: Accessible.name + "\n" + (work.destination?.label ?? "")
                onClicked: work.destination.focusDestination()
                Layout.preferredWidth: Theme.mainIconButtonSize
                Layout.preferredHeight: Theme.mainIconButtonSize
            }
            DualPaneButton {
                objectName: "exitDual"
                selected: true
                onClicked: work.page.dualRequested = false
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: work.page.archiveDividerColor }
        RowLayout {
            objectName: "dualFailureBanner"
            Layout.fillWidth: true
            Layout.leftMargin: Theme.mainFileActionGap
            Layout.rightMargin: Theme.mainFileActionGap
            visible: work.failure.length > 0
            spacing: Theme.mainFileActionGap
            Text {
                Layout.fillWidth: true
                text: work.failure
                textFormat: Text.PlainText
                color: work.wallpaperGlass ? Theme.wallpaperGlassDangerInk : Theme.menuDanger
                font.pixelSize: Theme.mainSummarySize
                wrapMode: Text.Wrap
                Accessible.role: Accessible.AlertMessage
            }
            ArchiveAction {
                objectName: "dismissDualFailure"
                Layout.preferredWidth: Theme.mainIconButtonSize
                Layout.preferredHeight: Theme.mainIconButtonSize
                focusPolicy: Qt.TabFocus
                asset: "close"
                Accessible.name: qsTrId("tabs.closeCommand")
                explanation: Accessible.name
                onClicked: work.failure = ""
            }
        }
        SplitView {
            id: splitter
            objectName: "paneSplitter"
            Layout.fillWidth: true
            Layout.fillHeight: true
            orientation: Qt.Horizontal
            handle: Rectangle {
                id: handle
                objectName: "paneHandle"
                implicitWidth: Theme.mainDualHandleWidth
                readonly property bool engaged: SplitHandle.hovered || SplitHandle.pressed
                color: engaged ? (work.wallpaperGlass ? Theme.wallpaperArchiveHighlight(Theme.controlHover) : Theme.controlHover)
                    : work.wallpaperGlass ? Theme.wallpaperGlassBorder : Theme.canvas
                Rectangle {
                    anchors.centerIn: parent
                    width: 2
                    height: Theme.mainDualGripHeight
                    radius: width / 2
                    color: handle.engaged ? Theme.accent : work.page.archiveSecondaryInk
                }
            }
            CompanionPane {
                id: left
                focus: true
                SplitView.preferredWidth: Math.floor((splitter.width - Theme.mainDualHandleWidth) / 2)
                SplitView.minimumWidth: work.minimum
                SplitView.maximumWidth: Math.max(work.minimum, splitter.width - work.minimum - Theme.mainDualHandleWidth)
                isRight: false
                other: rightSide
                workspace: work
            }
            CompanionPane {
                id: rightSide
                SplitView.fillWidth: true
                SplitView.minimumWidth: work.minimum
                isRight: true
                other: left
                workspace: work
            }
        }
    }
}
