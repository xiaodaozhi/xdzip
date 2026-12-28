pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "archiveCompareWindow"
    required property var controller
    signal dismissed()
    signal saveRequested(var source)
    property var sessions: null
    property var targets: []
    property var destinations: []
    property var checkedIds: []
    property string actionError: ""
    readonly property string unavailableHint: qsTrId("nav.reportOnly")
    readonly property var transferable: ready ? report.entries.filter(usable) : []
    readonly property var included: !ready ? [] : scope.currentIndex === 1 ? rows
        : scope.currentIndex === 2 ? transferable.filter(row => checkedIds.includes(String(row.new.id))) : transferable
    readonly property var identifiers: included.filter(usable).map(row => String(row.new.id))
    readonly property bool exporting: action.currentIndex === 3
    readonly property int count: exporting ? included.length : identifiers.length
    function usable(row) { return !!row.new && (row.status === "added" || row.status === "changed"); }
    function choose(id, on) {
        checkedIds = on ? checkedIds.concat([id]) : checkedIds.filter(value => value !== id);
        scope.currentIndex = 2;
    }
    function dispatch() {
        if (!ready || !count) return;
        const ids = identifiers.slice();
        const mode = action.currentIndex;
        let ok = false;
        actionError = "";
        if (mode === 3) {
            if (!controller.exportDifferences(session, included, root)) actionError = qsTrId("compare.error");
            return;
        }
        if (mode === 2) {
            const intent = controller.differenceSource(session, ids);
            if (intent.session) { close(); saveRequested(intent); return; }
        } else if (mode === 1 && pair && pair.peer) {
            ok = controller.updateDifferences(session, ids, pair.peer, false);
        } else if (mode === 1 && controller.comparisonFolder) {
            ok = controller.extractDifferences(session, ids, baseline);
        } else if (mode === 1) {
            ok = sessions && sessions.updateCompared(controller, session, ids, baseline);
        } else if (mode >= 4) {
            const item = destinations[mode - 4];
            const peer = item && sessions ? sessions.peer(item.id) : null;
            ok = peer && peer.sessionId === item.session && peer.directoryId === item.directory
                && controller.updateDifferences(session, ids, peer, false);
        } else if (mode === 0) {
            ok = controller.extractDifferences(session, ids, "");
        }
        if (ok) close();
        else actionError = qsTrId("compare.error");
    }
    title: qsTrId("compare.title")
    modality: Qt.WindowModal
    clientWidth: Theme.operationCompareWidth
    requestedHeight: Math.min(Theme.operationCompareClientHeight,
                              Screen.desktopAvailableHeight - Theme.confirmationScreenMargin)
    property string session: ""
    property string baseline: ""
    property var report: ({})
    property string error: ""
    property bool loading: false
    readonly property bool ready: !!report.summary && session === controller.sessionId
    readonly property var labels: [qsTrId("compare.all"), qsTrId("compare.added"),
                                   qsTrId("compare.removed"), qsTrId("compare.changed"),
                                   qsTrId("compare.unverified"), qsTrId("compare.failed"), qsTrId("compare.equal")]
    readonly property var keys: ["", "added", "removed", "changed", "unverified", "failed", "equal"]
    readonly property var options: labels.map((name, i) => ready
        ? name + " (" + (i ? report.summary[keys[i]] : report.entries.length) + ")" : name)
    readonly property var rows: !ready ? [] : filter.currentIndex < 1 ? report.entries
        : report.entries.filter(row => row.status === keys[filter.currentIndex])
    readonly property bool identical: ready && report.entries.every(row => row.status === "equal")
    readonly property var selected: rows[list.currentIndex] || ({})
    readonly property var lines: selected.lines || []
    readonly property real statusWidth: Math.ceil(110 * Theme.fontScale)
    readonly property real numberWidth: Math.ceil(92 * Theme.fontScale)
    readonly property real rowHeight: Math.max(Theme.operationCompareRowHeight, Theme.operationBodySize + 18)
    readonly property real selectorHeight: Math.max(filter.implicitHeight, switchMode.implicitHeight,
                                                    scope.implicitHeight, action.implicitHeight)
    readonly property color addedInk: Theme.dark ? "#72d7b6" : "#087355"
    property var pair: null
    readonly property bool localPair: !!pair && !!pair.current
    function compareWith(path) { compareLocations(path, null); }
    function compareLocations(path, locations) {
        if (!path || loading) return;
        pair = locations || null;
        baseline = path;
        destinations = sessions ? targets.map(t => {
            const peer = sessions.peer(t.id);
            return peer && peer.canUpdateArchive ? {id: t.id, title: t.title, session: peer.sessionId, directory: peer.directoryId} : null;
        }).filter(t => !!t) : [];
        action.currentIndex = localPair ? 3 : 0;
        session = controller.sessionId;
        run(false);
        present();
        closeButton.forceActiveFocus();
    }
    function run(exact) {
        error = "";
        checkedIds = [];
        actionError = "";
        scope.currentIndex = localPair ? 1 : 0;
        loading = true;
        report = {};
        if (session !== controller.sessionId || !(pair
            ? controller.requestPaneComparison(pair.peer, baseline, pair.current, exact)
            : controller.requestComparison(baseline, exact))) {
            loading = false;
            error = qsTrId("compare.error");
        }
    }
    function colorFor(status) {
        if (status === "added") return addedInk;
        if (status === "removed" || status === "failed") return Theme.menuDanger;
        if (status === "changed") return Theme.resultWarningInk;
        return Theme.textSecondary;
    }
    function sizeLabel(meta) {
        if (!meta) return "";
        if (meta.size === null) return qsTrId("about.unknown");
        let n = meta.size;
        const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
        let i = 0;
        while (n >= 1024 && i < units.length - 1) { n /= 1024; ++i; }
        return n.toLocaleString(Qt.locale(), "f", Number.isInteger(n) ? 0 : 1) + " " + units[i];
    }
    function selectFirstChange() {
        const index = rows.findIndex(row => !!row.lines);
        list.currentIndex = rows.length ? Math.max(index, 0) : -1;
        if (index >= 0) Qt.callLater(function() {
            if (list.currentIndex === index && root.ready) list.positionViewAtIndex(index, ListView.Contain);
        });
    }
    onVisibleChanged: {
        if (!visible && session) {
            controller.dismissComparison(session);
            session = "";
            baseline = "";
            pair = null;
            loading = false;
            report = {};
            dismissed();
        }
    }
    Connections {
        target: root.controller
        function onComparisonLoaded(data) {
            if (!root.loading) return;
            root.loading = false;
            if (data.error || root.session !== root.controller.sessionId)
                root.error = data.error || qsTrId("compare.error");
            else {
                root.report = data;
                scope.currentIndex = root.localPair ? 1 : 0;
                filter.currentIndex = 0;
            }
        }
    }
    component LabelText: Text {
        font.pixelSize: Theme.operationResultBodySize
        color: Theme.textSecondary
        textFormat: Text.PlainText
        elide: Text.ElideRight
        maximumLineCount: 1
        verticalAlignment: Text.AlignVCenter
    }
    component FileLabel: OperationPathText {
        Layout.fillWidth: true
        font.pixelSize: Theme.operationResultBodySize
        font.family: Theme.userDataFontFamily
        verticalAlignment: Text.AlignVCenter
        color: Theme.text
    }
    component NumberLabel: LabelText {
        Layout.preferredWidth: root.numberWidth
        horizontalAlignment: Text.AlignRight
        fontSizeMode: Text.HorizontalFit
        minimumPixelSize: 11
    }
    component ComparePanel: Control {
        id: panel
        property alias headings: heading.data
        property bool compact: false
        readonly property real headingHeight: Math.max(root.rowHeight - Theme.operationResultCardGap,
                                                       Theme.operationResultBodySize + Theme.operationCardInset)
        readonly property real startInset: Theme.operationResultCardInset
        readonly property real endInset: Theme.operationCardInset
        readonly property real bodyStartInset: startInset - leftPadding
        readonly property real bodyEndInset: endInset - rightPadding
        Layout.fillWidth: true
        Layout.minimumHeight: 0
        padding: Theme.operationControlVerticalInset
        topPadding: headingHeight + bottomPadding
        bottomPadding: compact ? 0 : padding
        background: Item {
            Rectangle {
                width: parent.width
                height: panel.headingHeight
                color: Theme.operationCard
                radius: Theme.operationResultCardRadius
                bottomLeftRadius: panel.compact ? radius : 0
                bottomRightRadius: bottomLeftRadius
                Rectangle {
                    visible: !panel.compact
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: Theme.operationCardBorder
                }
            }
            RowLayout {
                id: heading
                x: panel.startInset
                width: parent.width - panel.startInset - panel.endInset
                height: panel.headingHeight
                spacing: Theme.operationResultCardGap
            }
            Rectangle {
                anchors.fill: parent
                radius: Theme.operationResultCardRadius
                color: "transparent"
                border.color: Theme.operationCardBorder
            }
        }
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            Layout.margins: Theme.confirmationContentInset
            spacing: Theme.confirmationSectionGap
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: paths.implicitHeight + 24
                color: Theme.operationCard
                radius: Theme.operationResultCardRadius
                GridLayout {
                    id: paths
                    anchors.verticalCenter: parent.verticalCenter
                    x: 14
                    width: parent.width - 28
                    columns: 2
                    rowSpacing: 8
                    columnSpacing: 18
                    LabelText { text: qsTrId("compare.old") }
                    FileLabel { objectName: "compareBaseName"; text: root.pair ? root.pair.baselineLabel : DiskPaths.toNativeSeparators(root.baseline) }
                    LabelText { text: qsTrId("compare.new") }
                    FileLabel { text: root.pair ? root.pair.currentLabel : root.controller.title }
                }
            }
            RowLayout {
                visible: root.ready
                Layout.fillWidth: true
                spacing: 12
                OperationSelect {
                    id: filter
                    objectName: "compareFilter"
                    model: root.options
                    Layout.preferredWidth: Math.min(285, Math.max(180 * Theme.fontScale, implicitWidth + 12))
                    Layout.preferredHeight: root.selectorHeight
                    implicitContentWidthPolicy: ComboBox.WidestText
                    Accessible.name: qsTrId("compare.status")
                }
                LabelText {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    font.pixelSize: Theme.operationResultNoteSize
                    text: root.report.exact ? qsTrId("compare.content") : qsTrId("compare.metadata")
                }
                OperationButton {
                    id: switchMode
                    objectName: "compareMode"
                    text: root.report.exact ? qsTrId("compare.quick") : qsTrId("compare.exact")
                    Layout.preferredHeight: root.selectorHeight
                    onClicked: root.run(!root.report.exact)
                }
            }
            Text {
                Layout.fillWidth: true
                Layout.fillHeight: !root.ready || !root.rows.length
                visible: !root.ready || !root.rows.length || root.identical
                text: root.loading ? qsTrId("compare.loading") : root.error || (root.identical ? qsTrId("discover.identical") : qsTrId("compare.empty"))
                font.pixelSize: root.error.length ? Theme.operationResultBodySize : Theme.operationSupportFontSize
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: root.error ? Theme.menuDanger : Theme.textSecondary
                verticalAlignment: Text.AlignVCenter
                horizontalAlignment: Text.AlignHCenter
            }
            OperationButton {
                visible: !root.loading && (root.error.length > 0 || (root.ready && !root.rows.length && filter.currentIndex > 0))
                Layout.alignment: Qt.AlignHCenter
                text: root.error ? qsTrId("retry.action") : qsTrId("discover.clear")
                onClicked: {
                    if (root.error) root.run(false);
                    else filter.currentIndex = 0;
                }
            }
            RowLayout {
                visible: root.ready
                Layout.fillWidth: true
                spacing: Theme.operationResultCardGap
                OperationSelect {
                    id: scope
                    enabled: !root.localPair
                    objectName: "comparisonScope"
                    Layout.preferredHeight: root.selectorHeight
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredWidth: 1
                    model: [qsTrId("nav.changes"), qsTrId("nav.filtered"), qsTrId("nav.checked") + " (" + root.checkedIds.length + ")"]
                    Accessible.name: currentText
                }
                OperationSelect {
                    id: action
                    enabled: !root.localPair
                    objectName: "comparisonAction"
                    Layout.preferredHeight: root.selectorHeight
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.preferredWidth: 1
                    model: [qsTrId("nav.extract"), qsTrId("nav.update"), qsTrId("convert.selection"), qsTrId("analysis.export")]
                        .concat(root.destinations.map(t => qsTrId("copyEntries.to").arg(t.title)))
                    Accessible.name: currentText
                }
            }
            LabelText { Layout.fillWidth: true; visible: !!root.actionError; text: root.actionError; color: Theme.menuDanger }
            ComparePanel {
                id: filesPanel
                objectName: "compareFilesPanel"
                visible: root.ready && root.rows.length > 0
                Layout.fillHeight: true
                headings: [
                    Item { Layout.preferredWidth: Theme.mainCheckboxSize },
                    LabelText { Layout.preferredWidth: root.statusWidth; text: qsTrId("compare.status"); font.weight: Font.DemiBold },
                    LabelText { Layout.fillWidth: true; text: qsTrId("analysis.file"); font.weight: Font.DemiBold },
                    NumberLabel { text: qsTrId("compare.old"); font.weight: Font.DemiBold },
                    NumberLabel { text: qsTrId("compare.new"); font.weight: Font.DemiBold }
                ]
                contentItem: ScrollView {
                    clip: true
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                    ListView {
                        id: list
                        objectName: "compareEntries"
                        clip: true
                        model: root.rows
                        // Apply the default once, before the first key press after filtering.
                        onModelChanged: if (root.ready) root.selectFirstChange()
                        readonly property int visibleRows: Math.max(1, Math.floor(height / root.rowHeight))
                        readonly property real itemHeight: Math.max(root.rowHeight, height / visibleRows)
                        keyNavigationEnabled: true
                        activeFocusOnTab: true
                        snapMode: ListView.SnapToItem
                        Keys.onDownPressed: incrementCurrentIndex()
                        Keys.onUpPressed: decrementCurrentIndex()
                        delegate: ItemDelegate {
                            id: entry
                            required property var modelData
                            required property int index
                            objectName: "compareEntry" + index
                            width: list.width
                            height: list.itemHeight
                            leftPadding: filesPanel.bodyStartInset
                            rightPadding: filesPanel.bodyEndInset
                            topPadding: 0
                            bottomPadding: 0
                            readonly property string status: modelData.status
                            readonly property string label: root.labels[root.keys.indexOf(status)] || ""
                            readonly property string name: modelData.path + (modelData.copies > 1 ? "  #" + modelData.occurrence : "")
                            Accessible.name: label + ", " + name
                            Accessible.description: root.usable(modelData) ? "" : root.unavailableHint
                            CommandTooltip {
                                requested: entry.hovered && !root.usable(entry.modelData)
                                text: root.unavailableHint
                            }
                            onClicked: {
                                list.currentIndex = index;
                                list.forceActiveFocus();
                            }
                            background: Rectangle {
                                color: entry.ListView.isCurrentItem ? Theme.selection : entry.hovered ? Theme.controlHover : "transparent"
                                radius: Theme.operationControlRadius
                                Rectangle {
                                    visible: entry.index > 0 && !entry.ListView.isCurrentItem && entry.index !== list.currentIndex + 1
                                    x: entry.leftPadding
                                    width: parent.width - x - entry.rightPadding
                                    height: 1
                                    color: Theme.border
                                }
                            }
                            contentItem: RowLayout {
                                spacing: Theme.operationResultCardGap
                                SelectionCheck {
                                    objectName: "compareCheck" + entry.index
                                    enabled: !root.localPair && root.usable(entry.modelData)
                                    opacity: enabled ? 1 : 0.35
                                    checked: enabled && root.checkedIds.includes(String(entry.modelData.new.id))
                                    Accessible.name: entry.name + ", " + entry.label
                                    onClicked: root.choose(String(entry.modelData.new.id), !root.checkedIds.includes(String(entry.modelData.new.id)))
                                }
                                LabelText {
                                    Layout.preferredWidth: root.statusWidth
                                    fontSizeMode: Text.HorizontalFit
                                    minimumPixelSize: 11
                                    text: entry.label
                                    color: root.colorFor(entry.status)
                                }
                                FileLabel { text: entry.name }
                                NumberLabel { text: root.sizeLabel(entry.modelData.old); color: Theme.text }
                                NumberLabel { text: root.sizeLabel(entry.modelData.new); color: Theme.text }
                            }
                        }
                    }
                }
            }
            ComparePanel {
                id: detailsPanel
                objectName: "compareDetailsPanel"
                visible: root.ready && !!root.selected.status
                compact: !root.lines.length
                Layout.preferredHeight: topPadding + changes.implicitHeight + bottomPadding
                headings: LabelText {
                    Layout.fillWidth: true
                    font.weight: detailsPanel.compact ? Font.Normal : Font.DemiBold
                    text: root.lines.length ? qsTrId("compare.lines") : root.selected.status === "failed"
                        ? qsTrId("compare.failed") + " (" + root.selected.reason + ")"
                        : root.selected.reason === "time" ? qsTrId("compare.time")
                        : root.selected.reason === "crc" ? qsTrId("compare.crc")
                        : root.selected.reason === "size" ? qsTrId("compare.size")
                        : root.selected.status === "unverified" ? qsTrId("compare.hint")
                        : root.selected.status === "changed" ? qsTrId("compare.binary")
                        : root.labels[root.keys.indexOf(root.selected.status)] || ""
                }
                contentItem: ListView {
                    id: changes
                    objectName: "compareText"
                    readonly property real lineHeight: Math.ceil(Theme.operationResultBodySize * 1.5) + 10
                    implicitHeight: lineHeight * Math.min(count, Math.max(1, Math.floor(140 / lineHeight)))
                    snapMode: ListView.SnapToItem
                    visible: root.lines.length > 0
                    model: root.lines
                    clip: true
                    onModelChanged: positionViewAtBeginning()
                    ScrollBar.vertical: ScrollBar {}
                    delegate: Rectangle {
                        id: line
                        required property var modelData
                        required property int index
                        topLeftRadius: index === 0 ? Theme.operationControlRadius : 0
                        topRightRadius: topLeftRadius
                        bottomLeftRadius: index === changes.count - 1 ? Theme.operationControlRadius : 0
                        bottomRightRadius: bottomLeftRadius
                        width: changes.width
                        height: changes.lineHeight
                        readonly property bool added: modelData.sign === "+"
                        color: line.added ? (Theme.dark ? "#153b34" : "#e6f6ef") : (Theme.dark ? "#452831" : "#fceeee")
                        RowLayout {
                            id: lineBody
                            anchors.verticalCenter: parent.verticalCenter
                            x: detailsPanel.bodyStartInset
                            width: parent.width - x - detailsPanel.bodyEndInset
                            spacing: 12
                            LabelText {
                                Layout.preferredWidth: 65 * Theme.fontScale
                                text: line.modelData.sign + line.modelData.line
                                color: line.added ? root.addedInk : Theme.menuDanger
                            }
                            FileLabel { text: line.modelData.text; elide: Text.ElideRight }
                        }
                    }
                }
            }
        }
        OperationFooter {
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "compareExtract"
                Accessible.description: action.currentIndex === 0 && scope.currentIndex === 0 ? qsTrId("compare.extract") : action.currentText + ", " + scope.currentText
                visible: root.ready
                enabled: root.ready && root.count > 0
                text: qsTrId("editor.apply") + " (" + root.count + ")"
                onClicked: root.dispatch()
            }
            OperationFooterButton {
                id: closeButton
                objectName: "compareClose"
                primary: true
                text: root.loading ? qsTrId("common.cancel") : qsTrId("tabs.closeCommand")
                onClicked: root.close()
            }
        }
    }
}
