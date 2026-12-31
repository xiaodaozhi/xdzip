pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

FocusScope {
    id: root
    objectName: "taskCenter"
    required property var manager
    required property var page
    required property bool wallpaperGlass
    readonly property color secondaryInk: wallpaperGlass ? Theme.wallpaperGlassInk : Theme.textSecondary
    readonly property color dangerInk: wallpaperGlass ? Theme.wallpaperGlassDangerInk : Theme.menuDanger
    readonly property color dividerColor: wallpaperGlass ? Theme.wallpaperGlassBorder : Theme.border
    readonly property var book: manager?.taskBook ?? null
    readonly property var periods: [0, 1, 7, 30, 90]
    readonly property bool journal: category.currentIndex >= 3
    readonly property bool interrupted: category.currentIndex === 3
    readonly property bool history: category.currentIndex >= 4
    readonly property real gap: Theme.mainToolbarContentGap
    readonly property real inset: Math.round(Theme.mainContentInset)
    property string expanded: ""
    property string notice: ""
    property bool preferences: false
    property var selectedIds: []
    property var pendingIds: []
    property string pendingScope: ""
    readonly property bool confirming: pendingIds.length > 0
    readonly property var targets: filtered.filter(t => !selectedIds.length || selectedIds.includes(t.id)).map(t => t.id)
    readonly property string scopeLabel: selectedIds.length ? qsTrId("center.selected")
        : category.currentIndex === 4 && range.currentIndex === 0 ? qsTrId("center.allHistory")
        : qsTrId("center.filtered")
    function confirmRemoval(ids: var, label: string) {
        pendingScope = label;
        pendingIds = ids.slice();
    }
    function resetScope() {
        selectedIds = [];
        pendingIds = [];
        expanded = "";
        notice = "";
    }
    signal dismiss()
    Keys.onEscapePressed: {
        if (confirming) pendingIds = [];
        else dismiss();
    }
    Keys.onShortcutOverride: event => {
        if (event.key !== Qt.Key_Tab && event.key !== Qt.Key_Backtab)
            event.accepted = true;
    }
    Component.onCompleted: {
        forceActiveFocus();
        syncRows();
    }
    Rectangle { anchors.fill: parent; z: -2; color: Theme.canvas }
    MouseArea { anchors.fill: parent; acceptedButtons: Qt.AllButtons; onWheel: wheel => wheel.accepted = true }
    component Caption: Text {
        color: root.secondaryInk
        font.pixelSize: Theme.mainPropertySize
        textFormat: Text.PlainText
        elide: Text.ElideRight
        maximumLineCount: 1
        verticalAlignment: Text.AlignVCenter
    }
    function taskName(t: var): string {
        if (t.kind === "check") return qsTrId("desktop.checkTask");
        if (t.kind === "extract") return qsTrId("desktop.extractTask");
        if (t.kind === "create" || !t.kind && t.creating) return qsTrId("desktop.createTask");
        return page.taskLabel(t);
    }
    function state(t: var): string {
        if (t.status === "interrupted") return qsTrId("center.interrupted");
        if (t.partial || (t.status === "failed" && Number(t.committedFiles) > 0)) return qsTrId("center.partial");
        return page.taskStateLabel(page.taskStatus(t));
    }
    function detail(t: var): string {
        if (t.position) {
            const reason = t.blocker === "path" ? qsTrId("center.path")
                : t.blocker === "budget" ? qsTrId("center.budget")
                : t.blocker === "paused" ? qsTrId("tasks.waitPaused")
                : t.blocker === "waiting_password" ? qsTrId("tasks.waitPassword")
                : t.blocker === "waiting" ? qsTrId("tasks.waitConflict") : qsTrId("tasks.waitTurn");
            return qsTrId("tasks.position").arg(t.position).arg(t.queueSize) + "  " + reason;
        }
        const bits = [];
        if (t.time) bits.push(new Date(Number(t.time)).toLocaleString(Qt.locale(), Locale.ShortFormat));
        if (Number(t.batchCount) > 0) bits.push(qsTrId("batch.progress").arg(t.batchIndex).arg(t.batchCount));
        if (t.files) bits.push(qsTrId("center.counts").arg(t.verifiedFiles && t.kind === "check" ? t.verifiedFiles : t.committedFiles || 0).arg(t.files).arg(t.skippedFiles || 0));
        if (t.status === "running") {
            if (Number(t.declaredBytes) || Number(t.files) || Number(t.batchCount))
                bits.push(Math.floor(100 * page.fractionFor(t)) + "%");
            const field = t.kind === "check" ? "readBytes" : "writtenBytes";
            const elapsed = Number(t.elapsedMs) - Number(t.base_elapsedMs || 0);
            const delta = Number(t[field]) - Number(t["base_" + field] || 0);
            if (elapsed >= 2000 && delta > 0) bits.push(page.formatSize(String(Math.round(delta * 1000 / elapsed))) + "/s");
        }
        if (t.error || t.errorCode) bits.push(t.error || t.errorCode);
        return bits.join("    ");
    }
    function run(id: string, resume: bool) {
        if (manager.replayRecord(id, resume)) dismiss();
        else notice = qsTrId("center.invalid");
    }
    readonly property var filtered: {
        if (!manager || !book) return [];
        const n = category.currentIndex;
        const days = periods[Math.max(0, range.currentIndex)];
        const since = days ? Date.now() - 86400000 * days : 0;
        const items = journal ? book.records : manager.tasks;
        return items.filter(t => {
            if (n === 0) return true;
            if (n === 1) return !t.terminal && !t.position;
            if (n === 2) return !!t.position;
            if (n === 3) return t.status === "interrupted";
            if (t.status === "interrupted" || Number(t.time) < since) return false;
            return n === 4 || (n === 6 ? t.partial : !t.partial && t.status === ["succeeded", "", "failed", "cancelled"][n - 5]);
        });
    }
    // Keep delegates and keyboard focus stable while rates and order change.
    ListModel { id: rows; dynamicRoles: true }
    function syncRows() {
        const retained = selectedIds.filter(id => filtered.some(t => t.id === id));
        if (retained.length !== selectedIds.length) selectedIds = retained;
        for (let i = 0; i < filtered.length; ++i) {
            const item = filtered[i];
            let j = i;
            while (j < rows.count && rows.get(j).identity !== item.id) ++j;
            if (j === rows.count) rows.insert(i, {identity: item.id, snapshot: item});
            else {
                if (i !== j) rows.move(j, i, 1);
                rows.setProperty(i, "snapshot", item);
            }
        }
        if (rows.count > filtered.length) rows.remove(filtered.length, rows.count - filtered.length);
    }
    onFilteredChanged: Qt.callLater(syncRows)
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: root.inset
        spacing: root.gap * 2
        RowLayout {
            Layout.fillWidth: true
            spacing: root.gap
            Caption {
                text: qsTrId("center.title")
                color: Theme.text
                font.pixelSize: Theme.mainDetailTitleSize
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }
            OperationButton {
                text: qsTrId("center.settings")
                onClicked: root.preferences = !root.preferences
            }
            OperationButton { objectName: "closeTaskCenter"; text: qsTrId("shell.close"); onClicked: root.dismiss() }
        }
        Rectangle {
            visible: root.preferences
            Layout.fillWidth: true
            implicitHeight: settings.implicitHeight + 2 * root.inset
            objectName: "centerSettings"
            color: root.wallpaperGlass ? Qt.alpha(Theme.inspector, 1 - Theme.wallpaperArchiveToolbarExposure) : Theme.inspector
            border.color: root.dividerColor
            radius: Theme.mainPreviewRadius
            Flow {
                id: settings
                x: root.inset
                y: root.inset
                width: parent.width - 2 * root.inset
                spacing: root.inset
                RowLayout {
                    Caption { text: qsTrId("center.parallel") }
                    OperationSelect {
                        objectName: "parallelTasks"
                        model: ["1", "2", "3", "4"]
                        currentIndex: (root.book?.limit ?? 1) - 1
                        implicitWidth: Math.ceil(widestOption) + leftPadding + rightPadding + root.gap
                        Accessible.name: qsTrId("center.parallel")
                        onActivated: index => root.book.configure(index + 1, root.book.retention)
                    }
                }
                RowLayout {
                    Caption { text: qsTrId("center.retention") }
                    OperationSelect {
                        objectName: "taskRetention"
                        model: root.periods.map(n => n ? qsTrId("center.days").arg(n) : qsTrId("center.session"))
                        currentIndex: root.periods.indexOf(root.book?.retention ?? 0)
                        implicitWidth: Math.ceil(widestOption) + leftPadding + rightPadding + root.gap
                        Accessible.name: qsTrId("center.retention")
                        onActivated: index => root.book.configure(root.book.limit, root.periods[index])
                    }
                }
            }
        }
        Flow {
            Layout.fillWidth: true
            spacing: root.gap
            OperationSelect {
                id: category
                objectName: "taskCategory"
                model: [qsTrId("center.session"), qsTrId("ui.dc9591e56d50"), qsTrId("ui.d6f766f2adf5"),
                        qsTrId("center.interrupted"), qsTrId("center.history"), qsTrId("ui.f28461bb49c8"),
                        qsTrId("center.partial"), qsTrId("ui.6707de42c29d"), qsTrId("ui.a37778f17c5f")]
                Component.onCompleted: currentIndex = root.book?.recovery ? 3 : 0
                implicitWidth: Math.max(Theme.mainSearchWidth / 2, Math.ceil(widestOption) + leftPadding + rightPadding + root.gap)
                Accessible.name: qsTrId("center.title")
                onCurrentIndexChanged: root.resetScope()
            }
            OperationSelect {
                id: range
                objectName: "historyRange"
                onCurrentIndexChanged: root.resetScope()
                visible: root.history
                model: root.periods.map(n => n ? qsTrId("center.days").arg(n) : qsTrId("center.anyTime"))
                implicitWidth: Math.ceil(widestOption) + leftPadding + rightPadding + root.gap
                Accessible.name: qsTrId("center.anyTime")
            }
            OperationButton {
                objectName: "historyExport"
                visible: root.history
                enabled: !root.confirming && root.targets.length > 0
                text: qsTrId("center.export")
                onClicked: if (!root.book.exportReport(root.targets)) root.notice = qsTrId("center.storage")
            }
            OperationButton {
                objectName: "historyClear"
                visible: root.history && !root.confirming
                enabled: root.targets.length > 0
                text: qsTrId("manage.clear") + " " + root.scopeLabel + " (" + root.targets.length + ")"
                onClicked: root.confirmRemoval(root.targets, root.scopeLabel)
            }
        }
        RowLayout {
            visible: root.confirming
            Layout.fillWidth: true
            spacing: root.gap
            Text {
                Layout.fillWidth: true
                color: root.secondaryInk
                font.pixelSize: Theme.mainPropertySize
                wrapMode: Text.Wrap
                text: qsTrId("center.confirmClear").arg(root.pendingScope).arg(root.pendingIds.length)
            }
            OperationButton {
                objectName: "historyCancel"
                text: qsTrId("common.cancel")
                onClicked: root.pendingIds = []
            }
            OperationButton {
                objectName: "historyConfirm"
                text: qsTrId("manage.clear")
                onClicked: {
                    const ids = root.pendingIds;
                    root.pendingIds = [];
                    if (root.book.clearRecords(ids)) root.resetScope();
                    else root.notice = qsTrId("center.storage");
                }
            }
        }
        Text {
            Layout.fillWidth: true
            visible: text.length > 0
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            font.pixelSize: Theme.mainPropertySize
            color: root.book?.failed || root.notice ? root.dangerInk : root.secondaryInk
            text: root.book?.failed ? qsTrId("center.storage") : root.notice || (root.interrupted ? qsTrId("center.verify") : "")
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.minimumHeight: 0
            id: listFrame
            objectName: "centerFrame"
            color: root.wallpaperGlass ? Theme.wallpaperArchiveListTint : Theme.surface
            border.color: root.dividerColor
            radius: Theme.mainPreviewRadius
            Caption {
                anchors.centerIn: parent
                visible: !rows.count
                text: qsTrId("ui.da9688984cdc")
            }
            ListView {
                id: list
                objectName: "centerList"
                anchors.fill: parent
                // The viewport clips to a rectangle, even while a partial row is scrolling.
                anchors.margins: Math.ceil(listFrame.radius)
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar {}
                model: rows
                delegate: Item {
                    id: row
                    required property var snapshot
                    required property string identity
                    required property int index
                    readonly property var t: snapshot || ({})
                    readonly property bool open: root.expanded === identity
                    width: list.width
                    height: content.implicitHeight + 2 * root.inset
                    Rectangle {
                        anchors.fill: parent
                        visible: row.open && root.wallpaperGlass
                        radius: listFrame.radius
                        color: Theme.wallpaperArchiveHighlight(Theme.inspector)
                    }
                    Rectangle { width: parent.width; height: 1; color: root.dividerColor; visible: row.index > 0 }
                    ColumnLayout {
                        id: content
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.topMargin: root.inset
                        anchors.leftMargin: root.inset + listFrame.border.width - list.anchors.margins
                        anchors.rightMargin: anchors.leftMargin
                        spacing: root.gap
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: root.inset
                            OperationCheck {
                                objectName: "historySelect-" + row.identity
                                visible: root.history
                                enabled: !root.confirming
                                Accessible.name: root.taskName(row.t) + " " + (row.t.archive || row.t.source || row.identity)
                                checked: root.selectedIds.includes(row.identity)
                                onClicked: root.selectedIds = root.selectedIds.includes(row.identity)
                                    ? root.selectedIds.filter(id => id !== row.identity)
                                    : root.selectedIds.concat([row.identity])
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                spacing: root.gap
                                RowLayout {
                                    spacing: root.inset
                                    Caption {
                                        text: root.state(row.t)
                                        color: row.t.status === "succeeded" ? Theme.taskSuccessInk : row.t.status === "failed" ? root.dangerInk : Theme.accentInk
                                    }
                                    Caption {
                                        text: root.taskName(row.t)
                                        color: root.secondaryInk
                                    }
                                    Caption {
                                        text: row.t.archive || row.t.current || ""
                                        font.family: Theme.userDataFontFamily
                                        font.pixelSize: Theme.mainTableSize
                                        color: Theme.text
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        elide: Text.ElideMiddle
                                        Accessible.name: text
                                    }
                                }
                                Caption {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: root.detail(row.t)
                                    visible: !!text
                                }
                            }
                            OperationButton {
                                visible: !root.journal && (row.t.canPause || row.t.status === "paused") && !row.t.terminal
                                text: row.t.status === "paused" ? qsTrId("tasks.resume") : qsTrId("tasks.pause")
                                onClicked: root.manager.controlTask(row.identity, row.t.status === "paused" ? "resume" : "pause")
                            }
                            OperationButton {
                                visible: !root.journal && !row.t.terminal
                                text: qsTrId("common.cancel")
                                enabled: !row.t.cancelRequested
                                onClicked: root.manager.controlTask(row.identity, "cancel")
                            }
                            OperationButton {
                                objectName: "taskDetails-" + row.identity
                                text: qsTrId("center.details")
                                onClicked: {
                                    if (!root.journal) root.manager.showTask(row.identity);
                                    else root.expanded = row.open ? "" : row.identity;
                                }
                            }
                        }
                        ColumnLayout {
                            visible: row.open && root.journal
                            Layout.fillWidth: true
                            spacing: root.gap
                            Repeater {
                                model: [row.t.source || "", row.t.target || ""]
                                Caption {
                                    required property string modelData
                                    visible: !!modelData
                                    text: modelData
                                    Accessible.name: text
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    elide: Text.ElideMiddle
                                    font.family: Theme.userDataFontFamily
                                }
                            }
                            Flow {
                                Layout.fillWidth: true
                                spacing: root.gap
                                OperationButton {
                                    visible: root.interrupted && !!row.t.resumable
                                    text: qsTrId("tasks.resume")
                                    primary: true
                                    onClicked: root.run(row.identity, true)
                                }
                                OperationButton {
                                    visible: !!row.t.replayable
                                    text: qsTrId("center.again")
                                    onClicked: root.run(row.identity, false)
                                }
                                OperationButton {
                                    text: qsTrId("center.remove")
                                    enabled: !root.confirming
                                    onClicked: {
                                        if (root.interrupted) root.book.remove(row.identity);
                                        else root.confirmRemoval([row.identity], qsTrId("center.selected"));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
