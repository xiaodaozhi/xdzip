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
    readonly property var focusedPane: rightSide.activeFocus ? rightSide : left
    readonly property real minimum: Math.round(Theme.mainDualPaneMinimumWidth * Math.max(1, Theme.fontScale))
    property string failure: ""
    property var dragging: null
    property string dragKey: ""
    property string dropKey: ""
    property bool hovering: false
    property string token: ""
    function transferLabel(from, to) {
        if (from.local && !to.local) return to.isRight ? qsTrId("panes.addRight") : qsTrId("panes.addLeft");
        if (!from.local && to.local) return to.isRight ? qsTrId("panes.extractRight") : qsTrId("panes.extractLeft");
        return to.isRight ? qsTrId("nav.right") : qsTrId("nav.left");
    }
    function allowed(from, to) {
        return from.available && to.available && from.selected > 0 && !primary.busy &&
            (to.local ? !from.local || to.path !== from.path : to.peer.canUpdateArchive && (from.local || from.peer.sourcePath !== to.peer.sourcePath));
    }
    function transfer(from) {
        const to = from.other;
        failure = "";
        if (!allowed(from, to)) { failure = qsTrId("panes.unavailable"); return; }
        if (from.local) {
            const paths = from.verified();
            if (!paths.length) { failure = qsTrId("nav.missing"); return; }
            if (to.local) confirmCopy.offer(paths, from.path, to.path);
            else to.host.addFromPeer(paths);
        } else if (to.local) from.peer.extractHere(to.path);
        else if (!from.peer.copyTo(to.peer, to.peer.directoryId)) failure = qsTrId("copyEntries.expired");
    }
    function begin(from, index) {
        finish(false);
        if (!from.available) return;
        if (!from.local) {
            token = from.peer.beginInternalDrag(index, page.windowHost);
            if (!token) return;
        }
        dragging = from;
        dragKey = from.key;
        dropKey = from.other.key;
    }
    function finish(drop) {
        if (!dragging) return;
        const from = dragging;
        const good = drop && hovering && dragKey === from.key && dropKey === from.other.key &&
            (from.local || (from.peer && from.peer.internalDragCurrent(token)));
        dragging = null;
        hovering = false;
        if (token && from.peer) from.peer.cancelInternalDrag(token);
        token = "";
        if (good) transfer(from);
    }
    onVisibleChanged: if (!visible) finish(false)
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
        explanation: !enabled && from.selected ? qsTrId("panes.unavailable") : text
        onClicked: work.transfer(from)
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        RowLayout {
            Layout.fillWidth: true
            Layout.minimumHeight: Theme.mainToolbarHeight
            Layout.leftMargin: Theme.mainPaneInset
            Layout.rightMargin: Theme.mainPaneInset
            spacing: Theme.mainFileActionGap
            Direction { objectName: "copyToPrimary"; from: rightSide }
            Direction { objectName: "copyToPeer"; from: left }
            Rectangle { Layout.preferredHeight: Theme.mainViewIconSize; implicitWidth: 1; color: Theme.border }
            ArchiveAction {
                objectName: "comparePanes"
                text: qsTrId("compare.title")
                toolbarStyle: true
                enabled: left.available && rightSide.available && !work.primary.busy
                onClicked: work.compare()
            }
            Item { Layout.fillWidth: true }
            DualPaneButton {
                objectName: "exitDual"
                selected: true
                onClicked: work.page.dualRequested = false
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.border }
        Text {
            Layout.fillWidth: true
            Layout.margins: visible ? Theme.mainFileActionGap : 0
            visible: !!text
            text: work.failure
            color: Theme.menuDanger
            font.pixelSize: Theme.mainSummarySize
            wrapMode: Text.Wrap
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
                color: SplitHandle.hovered || SplitHandle.pressed ? Theme.controlHover : Theme.canvas
                Rectangle {
                    anchors.centerIn: parent
                    width: 2
                    height: Theme.mainDualGripHeight
                    radius: width / 2
                    color: handle.SplitHandle.hovered || handle.SplitHandle.pressed ? Theme.accent : Theme.textSecondary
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
