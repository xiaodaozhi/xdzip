pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationConfirmationWindow {
    id: root
    objectName: "maintenanceWindow"
    required property var controller
    required property var sizeLabel
    property int mode: 0
    property int shortcut: 0
    property string folder: ""
    property string session: ""
    property string pattern: ""
    property string error: ""
    property var result: ({})
    property var removed: ({})
    readonly property bool escapeClosesFocusedWindow: true
    property bool pending: false
    property bool confirming: false
    property string undoNotice: ""
    readonly property bool sync: mode === 5 || mode === 6
    readonly property bool storage: mode === 8
    readonly property bool duplicates: mode === 4
    readonly property var rows: {
        if (duplicates) {
            const list = [];
            (result.groups || []).forEach((group, index) => {
                group.forEach(file => list.push(Object.assign({ group: index }, file)));
            });
            return list;
        }
        if (mode === 0)
            return (result.undo || []).map(row => Object.assign({ action: qsTrId("desktop.undo") }, row))
                .concat((result.redo || []).map(row => Object.assign({ action: qsTrId("desktop.redo") }, row)));
        return result.rows || [];
    }
    readonly property var selected: Object.keys(removed).filter(key => removed[key])
    readonly property real bytes: rows.reduce((n, row) => n +
        ((duplicates ? removed[row.id] : storage ? row.state === "available" : true) ? Number(row.size || 0) : 0), 0)
    readonly property bool canApply: !pending && !error && session === controller.sessionId &&
        (mode === 7 ? pattern.trim().length > 0 : storage ? bytes > 0 :
         mode === 0 ? rows.length > 0 : controller.canEditEntries && (duplicates ? selected.length > 0 : result.changes > 0))
    title: mode === 0 ? qsTrId("manage.history") : duplicates ? qsTrId("manage.duplicates")
        : storage ? qsTrId("manage.storage") : sync ? qsTrId("manage.sync") : qsTrId("manage.rule")
    heading: title
    itemPath: DiskPaths.toNativeSeparators(folder)
    message: {
        if (error) return error;
        if (pending) return qsTrId("manage.checking");
        if (confirming && mode === 6) {
            const count = status => rows.filter(row => row.status === status).length;
            return qsTrId("manage.mirrorScope").arg(count("removed")).arg(count("changed")).arg(count("added"))
                + "\n" + undoNotice;
        }
        if (confirming) {
            const total = storage ? rows.filter(row => row.state === "available").length : rows.length;
            return qsTrId("manage.clearScope").arg(title).arg(total)
                + (storage ? "\n" + qsTrId("manage.free").arg(sizeLabel(bytes)) : "");
        }
        if (mode === 0) return (rows.length && !result.current ? qsTrId("entryView.sourceChanged") + "\n" : "")
            + qsTrId("manage.limit").arg(sizeLabel(bytes));
        if (mode === 7) return qsTrId("manage.scope");
        if (storage) return qsTrId("manage.free").arg(sizeLabel(bytes));
        if (duplicates) return qsTrId("manage.saving").arg(selected.length).arg(sizeLabel(bytes))
            + (selected.length ? "\n" + undoNotice : "");
        return qsTrId("manage.rewrite").arg(sizeLabel(result.rebuild || 0));
    }
    function openMode(value: int, path: string) {
        shortcut = value === 1 || value === 2 ? value : 0;
        mode = shortcut ? 0 : value;
        undoNotice = mode === 4 || mode === 5 || mode === 6 ? controller.undoNotice() : "";
        folder = path;
        session = controller.sessionId;
        pattern = "";
        result = ({});
        error = "";
        confirming = false;
        removed = ({});
        if (!shortcut) present();
        if (mode !== 7) request(mode, "");
    }
    function request(value: int, proof: string) {
        error = "";
        pending = true;
        if (!controller.requestMaintenance(value, value === 7 ? pattern : folder, proof, value === 4 ? selected : [])) {
            pending = false;
            error = qsTrId("editing.wait");
            if (shortcut && !visible) present();
        } else if (proof && value !== 3 && value !== 8) {
            pending = false;
            close();
        }
    }
    function choose(order: int) {
        const next = {};
        (result.groups || []).forEach(group => {
            let keep = group[0];
            for (const item of group) {
                if ((order === 1 && item.modified > keep.modified) || (order === 2 && item.modified < keep.modified))
                    keep = item;
            }
            for (const item of group) next[item.id] = item.id !== keep.id;
        });
        removed = next;
    }
    function submit() {
        if (!canApply) return;
        if (!confirming && (mode === 0 || mode === 6 || storage)) {
            confirming = true;
            return;
        }
        confirming = false;
        request(mode === 0 ? 3 : mode, result.proof || "");
    }
    function status(row: var): string {
        if (duplicates) return (removed[row.id] ? qsTrId("entry.edit.delete") : qsTrId("manage.keep")) + "   " + sizeLabel(row.size);
        if (storage || mode === 0) return sizeLabel(row.size);
        if (row.status === "removed") return mode === 6 ? qsTrId("entry.edit.delete") : qsTrId("manage.keep");
        return row.status === "equal" ? qsTrId("compare.equal") : row.status === "changed" ? qsTrId("compare.changed") : qsTrId("compare.added");
    }
    function label(row: var): string {
        if (mode === 0) {
            const kind = row.kind === "rename" ? qsTrId("entry.edit.rename") : row.kind === "delete" ? qsTrId("entry.edit.delete")
                : row.kind === "move" ? qsTrId("manage.move") : row.kind === "copy-entries" ? qsTrId("desktop.copy") : qsTrId("manage.update");
            return row.action + "   " + kind;
        }
        if (!storage) return duplicates ? (row.group + 1) + "   " + row.name : row.name;
        const kind = row.kind === "index" ? qsTrId("manage.index") : row.kind === "preview" ? qsTrId("manage.preview")
            : row.kind === "export" ? qsTrId("desktop.copy") : qsTrId("manage.external");
        const state = row.state === "active" ? qsTrId("manage.active") : row.state === "available" ? qsTrId("manage.available")
            : row.state === "failed" ? qsTrId("compare.failed") : qsTrId("manage.protected");
        return kind + "   " + state + "   " + Qt.formatDateTime(new Date(row.modified * 1000), "yyyy-MM-dd hh:mm");
    }
    Connections {
        target: root.controller
        function onMaintenanceLoaded(value, report) {
            if (!root.pending) return;
            root.pending = false;
            if (value === 7 && !report.error) { root.close(); return; }
            root.error = report.error || "";
            root.result = report;
            if (root.shortcut) {
                const action = root.shortcut;
                root.shortcut = 0;
                const stack = action === 1 ? report.undo : report.redo;
                if (report.current && stack && stack.length && root.controller.canEditEntries) {
                    root.request(action, report.proof);
                    return;
                }
                root.present();
            }
            if (root.duplicates) root.choose(0);
        }
    }
    extraContent: visible ? form : null
    onVisibleChanged: if (!visible) {
        pending = false;
        result = ({});
        removed = ({});
    }
    Component {
        id: form
        ColumnLayout {
            spacing: Theme.confirmationSectionGap
            OperationSelect {
                id: order
                visible: root.duplicates && root.rows.length > 0 && !root.pending
                implicitHeight: Theme.operationFormHeight(fieldLineHeight)
                Layout.fillWidth: true
                model: [qsTrId("manage.first"), qsTrId("manage.newest"), qsTrId("manage.oldest")]
                Accessible.name: qsTrId("manage.keep")
                onActivated: root.choose(currentIndex)
            }
            OperationSelect {
                visible: root.sync
                enabled: !root.pending && !root.confirming
                implicitHeight: Theme.operationFormHeight(fieldLineHeight)
                Layout.fillWidth: true
                model: [qsTrId("manage.update"), qsTrId("manage.mirror")]
                Accessible.name: qsTrId("manage.sync")
                onActivated: {
                    root.mode = 5 + currentIndex;
                    root.result = ({});
                    root.request(root.mode, "");
                }
            }
            OperationField {
                visible: root.mode === 7
                objectName: "selectionRule"
                Layout.fillWidth: true
                implicitHeight: Theme.operationFormHeight(fieldLineHeight)
                placeholderText: "*.txt   type:dir   ext:png,jpg"
                Accessible.name: qsTrId("manage.rule")
                maximumLength: 1024
                onTextChanged: { root.pattern = text; root.error = ""; }
                onAccepted: root.submit()
            }
            MaintenanceList { panel: root }
            Text {
                Layout.fillWidth: true
                visible: !root.pending && !root.error && root.mode !== 7 && (root.result.skipped > 0 || !root.rows.length)
                text: root.result.skipped > 0 ? qsTrId("manage.skipped").arg(root.result.skipped) : root.duplicates ? qsTrId("discover.noDuplicates") : qsTrId("analysis.empty")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font: root.messageItem.font
                color: Theme.textSecondary
            }
        }
    }
    OperationFooterButton {
        text: qsTrId("common.cancel")
        onClicked: root.close()
        Keys.onEscapePressed: root.close()
    }
    OperationFooterButton {
        visible: root.mode === 0 && !root.confirming && root.rows.length > 0
        text: qsTrId("desktop.undo")
        enabled: root.result.current === true && root.result.undo.length > 0 && root.controller.canEditEntries
        onClicked: root.request(1, root.result.proof)
    }
    OperationFooterButton {
        visible: root.mode === 0 && !root.confirming && root.rows.length > 0
        text: qsTrId("desktop.redo")
        enabled: root.result.current === true && root.result.redo.length > 0 && root.controller.canEditEntries
        onClicked: root.request(2, root.result.proof)
    }
    OperationFooterButton {
        objectName: "applyMaintenance"
        text: root.storage || root.mode === 0 ? qsTrId("manage.clear") : root.duplicates ? qsTrId("entry.edit.delete") : qsTrId("editor.apply")
        enabled: root.canApply
        primary: root.mode !== 0 || root.confirming
        onClicked: root.submit()
    }
}
