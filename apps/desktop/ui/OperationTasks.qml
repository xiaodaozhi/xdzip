pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0

Item {
    id: root
    required property var controller
    property Window owner: null
    property bool automaticPresentation: true
    property bool presentationBlocked: false
    property bool preventOrphanedClose: false
    property bool centerOnScreen: false
    property var shellBatch: null
    property string activeTaskId: ""
    property var taskSnapshot: ({})
    property var batchSnapshot: null
    readonly property var presentationSnapshot: batchSnapshot || taskSnapshot
    readonly property alias taskWindow: taskWindow
    readonly property alias conflictWindow: conflictWindow
    readonly property alias passwordWindow: passwordWindow
    signal orphanedClose()
    signal cancelBatch()
    function cancelTask(task: string) {
        if (root.shellBatch) root.cancelBatch();
        else root.controller.cancelTask(task);
    }
    function cancelCurrent() {
        root.cancelTask(root.activeTaskId);
    }
    Connections {
        target: root.controller
        function onTasksChanged() {
            // Idle operation windows have no task to refresh. Replacing their empty
            // snapshot would reevaluate every hidden progress and result binding.
            if (!root.activeTaskId.length && !root.taskSnapshot.id && !conflictWindow.visible)
                return;
            const previous = root.taskSnapshot;
            const next = root.controller.tasks.find(t => t.id === root.activeTaskId
                || (t.ticket && t.ticket === root.activeTaskId));
            if (next && next.id !== root.activeTaskId) root.activeTaskId = next.id;
            root.taskSnapshot = next || {};
            if (root.activeTaskId.length && !root.taskSnapshot.id) { taskWindow.close(); root.activeTaskId = ""; }
            if (root.taskSnapshot.openAccepted && (!previous.openAccepted || previous.id !== root.taskSnapshot.id)) taskWindow.close();
            if (root.automaticPresentation && !root.presentationBlocked && root.controller.runtimeAvailable && !root.taskSnapshot.cancelRequested && root.taskSnapshot.status === "waiting" && root.taskSnapshot.promptId && !conflictWindow.visible)
                conflictWindow.presentPrompt(false);
            if (!root.controller.runtimeAvailable || root.taskSnapshot.cancelRequested || root.taskSnapshot.status !== "waiting" || !root.taskSnapshot.promptId) conflictWindow.close();
        }
    }
    function phaseLabel(status: string): string {
        return ({
                pausing: qsTrId("tasks.pausing"),
                paused: qsTrId("tasks.paused"),
                queued: qsTrId("ui.03f07c12d5fa"),
                preparing: qsTrId("ui.a1b9ba49c8a2"),
                running: taskSnapshot.kind === "copy-entries" ? qsTrId("copyEntries.progress") : taskSnapshot.creating ? qsTrId("ui.f066ff44699e") : qsTrId("ui.8865f5103610"),
                verifying: qsTrId("ui.b87ef7da7959"),
                waiting: qsTrId("ui.9a6cfa6abc53"),
                waiting_password: qsTrId("password.waiting"),
                committing: qsTrId("ui.f5312f1e339a"),
                cancelling: qsTrId("ui.684398ae6c51"),
                cleaning: qsTrId("ui.b4966391542e"),
                succeeded: qsTrId("ui.c0b3fbff51cc"),
                failed: qsTrId("ui.28384d7afd2e"),
                cancelled: qsTrId("ui.a37778f17c5f")
            })[status] || qsTrId("ui.b53be09930f4");
    }
    function taskStateLabel(status: string): string {
        return ({
                pausing: qsTrId("tasks.pausing"),
                paused: qsTrId("tasks.paused"),
                queued: qsTrId("ui.d6f766f2adf5"),
                preparing: qsTrId("ui.b53be09930f4"),
                running: qsTrId("ui.dc9591e56d50"),
                verifying: qsTrId("ui.784f9b54ae2b"),
                waiting: qsTrId("ui.8fb3a3261b43"),
                waiting_password: qsTrId("password.waiting"),
                committing: qsTrId("ui.a1a1720d3eb5"),
                cancelling: qsTrId("ui.72eea71385de"),
                cleaning: qsTrId("ui.718b6372d7fb"),
                succeeded: qsTrId("ui.f28461bb49c8"),
                failed: qsTrId("ui.6707de42c29d"),
                cancelled: qsTrId("ui.a37778f17c5f")
            })[status] || qsTrId("ui.b53be09930f4");
    }
    function taskStatus(task: var): string {
        return task.cancelRequested && task.status !== "cleaning" ? "cancelling" : task.status || "queued";
    }
    function taskLabel(task: var): string {
        if (task.maintenance > 0)
            return task.maintenance === 1 ? qsTrId("desktop.undo")
                : task.maintenance === 2 ? qsTrId("desktop.redo")
                : task.maintenance === 4 ? qsTrId("manage.duplicates") : qsTrId("manage.sync");
        if (task.kind === "protection" || task.protection)
            return qsTrId("protection.change");
        if (task.kind === "replace-text")
            return qsTrId("entryView.saving");
        const label = task.kind === "check" ? qsTrId("tasks.check")
            : task.kind === "copy-entries" ? qsTrId("copyEntries.task")
            : task.kind === "volumes" ? qsTrId("volumes.task")
            : task.kind === "convert" ? qsTrId("convert.task")
            : task.kind === "move" ? qsTrId("move.task")
            : task.kind === "rename" ? qsTrId("entry.edit.renameTask")
            : task.kind === "delete" ? qsTrId("entry.edit.deleteTask")
            : task.kind === "comment" ? qsTrId("archive.comment.task")
            : task.kind === "update" ? qsTrId("tasks.add")
            : ["export", "export-copy"].includes(task.kind) ? qsTrId("tasks.export")
            : task.creating ? qsTrId("ui.9a63e2cb4339") : qsTrId("ui.fb4b66729449");
        return label.arg(task.position || task.backendId || task.id);
    }
    function showTask(id: string) {
        const task = root.controller.tasks.find(t => t.id === id);
        if (!task) return;
        if (id !== activeTaskId) conflictWindow.close();
        activeTaskId = id;
        batchSnapshot = null;
        taskSnapshot = task;
        taskWindow.present();
        if (root.controller.runtimeAvailable && !taskSnapshot.cancelRequested && taskSnapshot.status === "waiting" && taskSnapshot.promptId)
            conflictWindow.presentPrompt(true);
        if (taskSnapshot.status === "waiting_password" && taskSnapshot.passwordPromptId)
            passwordWindow.revealPrompt();
    }
    function showBatchResult(present: bool) {
        if (!shellBatch || !shellBatch.results.length) return;
        const wasShowingBatch = !!batchSnapshot;
        const results = shellBatch.results;
        if (results.length === 1 && taskSnapshot.id && taskSnapshot.id === results[0].taskId && taskSnapshot.terminal &&
                taskSnapshot.status === results[0].status) {
            batchSnapshot = null;
        } else {
            const successes = results.filter(r => r.status === "succeeded");
            const failures = results.filter(r => r.status === "failed");
            const cancelled = results.filter(r => r.status === "cancelled" || r.status === "not-run");
            const details = results.map(r => ({name: r.name, size: null,
                status: r.status === "succeeded" ? "completed" : r.status === "duplicate" ? "skipped" : "unfinished",
                statusLabel: ({succeeded: qsTrId("shell.status.succeeded"), failed: qsTrId("shell.status.failed"), cancelled: qsTrId("shell.status.cancelled"), "not-run": qsTrId("shell.status.not-run"), duplicate: qsTrId("shell.status.duplicate")})[r.status],
                reason: r.error || ""}));
            batchSnapshot = {id: "shell-batch", kind: shellBatch.creating ? "create" : "extract",
                creating: shellBatch.creating, terminal: true, creationResults: results,
                status: failures.length ? "failed" : cancelled.length ? "cancelled" : "succeeded",
                archive: results[0].name, target: successes.length ? successes[0].target : results[0].target,
                files: results.length, outputParts: successes.length, committedFiles: successes.length,
                skippedFiles: results.filter(r => r.status === "duplicate").length,
                failedCount: failures.length,
                cancelledCount: results.filter(r => r.status === "cancelled").length,
                notRunCount: results.filter(r => r.status === "not-run").length, details: details,
                error: failures.length ? failures[0].error : "", batchResults: results.length > 1,
                cleanupWarning: results.some(r => r.cleanupWarning),
                outcomeUncertain: results.some(r => r.outcomeUncertain)};
        }
        if (wasShowingBatch !== !!batchSnapshot) taskWindow.requestCenter();
        if (present) taskWindow.present();
    }
    function hasZipScope(task: var): bool {
        return task.kind === "check" && task.format === "ZIP" && task.physicalRecords !== undefined;
    }
    function formatCount(count: real): string {
        return count.toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 0);
    }
    function checkSummary(task: var, result: bool): string {
        if (hasZipScope(task)) {
            const total = Number(task.physicalRecords);
            const verified = Number(task.verifiedRecords || 0);
            if (result)
                return qsTrId("integrity.recordResult").arg(formatCount(Number(task.verifiedFiles || 0))).arg(formatCount(total - verified));
            return qsTrId("integrity.records").arg(formatCount(verified)).arg(formatCount(total));
        }
        const verified = task.verifiedFiles || "0";
        return result ? qsTrId("integrity.result").arg(verified).arg(Math.max(0, Number(task.files || 0) - Number(verified)))
                      : qsTrId("integrity.files").arg(verified).arg(task.files || "0");
    }
    function taskFraction(): real { return fractionFor(taskSnapshot); }
    function fractionFor(t: var): real {
        if (t.status === "succeeded")
            return 1;
        const bytes = Number(t.declaredBytes || 0);
        const files = Number(t.files || 0);
        if (Number(t.batchCount) > 0 && Number(t.physicalRecords) > 0)
            return Math.min(.99, Number(t.batchProcessed || 0) / Number(t.physicalRecords));
        if (hasZipScope(t) && Number(t.physicalRecords) > 0)
            return Math.min(.99, Number(t.verifiedRecords || 0) / Number(t.physicalRecords));
        if (t.kind === "check")
            return Math.min(.99, bytes ? Number(t.verifiedBytes || 0) / bytes : files ? Number(t.verifiedFiles || 0) / files : 0);
        return Math.min(.99, bytes ? Number(t.decodedBytes || 0) / bytes : files ? (Number(t.committedFiles || 0) + Number(t.skippedFiles || 0)) / files : 0);
    }
    function rate(field: string): real {
        const t = taskSnapshot;
        const seconds = (Number(t.elapsedMs || 0) - Number(t.base_elapsedMs || 0)) / 1000;
        const bytes = Number(t[field] || 0) - Number(t["base_" + field] || 0);
        return seconds >= 2 && bytes > 0 ? bytes / seconds : 0;
    }
    function averageSpeed(): string {
        if (hasZipScope(taskSnapshot) && taskSnapshot.terminal) {
            const elapsed = Number(taskSnapshot.elapsedMs || 0);
            return elapsed > 0 ? formatSize(String(Math.round(Number(taskSnapshot.readBytes || 0) * 1000 / elapsed))) + "/s" : "—";
        }
        if (taskStatus(taskSnapshot) !== "running") return "";
        const speed = Math.round(rate(taskSnapshot.kind === "check" ? "readBytes" : "writtenBytes"));
        return speed > 0 ? formatSize(String(speed)) + "/s" : qsTrId("ui.f4199761edc9");
    }
    function remainingTime(): string {
        const t = taskSnapshot;
        if (hasZipScope(t)) {
            const ms = Number(t.elapsedMs || 0);
            if (t.terminal)
                return ms < 1000 ? ms + " ms" : (ms / 1000).toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 1) + " s";
            if (taskStatus(t) === "running") {
                const done = Number(t.verifiedRecords || 0);
                const left = Number(t.physicalRecords) - done;
                return ms >= 2000 && done > 0 && left > 0
                    ? qsTrId("ui.d6c40aaea130").arg(Math.ceil(ms * left / done / 1000)) : qsTrId("ui.f4199761edc9");
            }
        }
        if (!t.totalKnown || taskStatus(t) !== "running") return "";
        const field = t.kind === "check" ? "verifiedBytes" : "decodedBytes";
        const remaining = Number(t.declaredBytes || 0) - Number(t[field] || 0);
        const speed = rate(field);
        return remaining > 0 && speed > 0
            ? qsTrId("ui.d6c40aaea130").arg(Math.ceil(remaining / speed)) : "";
    }
    function formatSize(value: string): string {
        if (!/^\d+$/.test(value))
            return "";
        const size = Number(value);
        if (size < 1024)
            return value + " B";
        if (size < 1048576)
            return (size / 1024).toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 1) + " KiB";
        if (size < 1073741824)
            return (size / 1048576).toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 1) + " MiB";
        return (size / 1073741824).toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 1) + " GiB";
    }
    TaskWindow {
        id: taskWindow
        centerOnScreen: root.centerOnScreen
        onClosing: close => {
            if (root.preventOrphanedClose && !terminal) { close.accepted = false; root.orphanedClose(); }
        }
        owner: root.owner
        archiveName: root.presentationSnapshot.archive || root.controller.extractionIntent.archive || ""
        destination: taskWindow.checking ? root.presentationSnapshot.source || "" : root.presentationSnapshot.target || root.controller.extractionIntent.target || ""
        currentFile: root.taskSnapshot.current || qsTrId("ui.f07335163e36")
        currentFileUserData: Boolean(root.taskSnapshot.current)
        fraction: root.taskFraction()
        creating: root.presentationSnapshot.creating || false
        maintenanceHeading: root.presentationSnapshot.maintenance > 0 ? root.taskLabel(root.presentationSnapshot) : ""
        operationKind: root.presentationSnapshot.kind || (creating ? "create" : "extract")
        totalKnown: root.taskSnapshot.totalKnown || false
        stopping: root.taskSnapshot.cancelRequested === true || ["cancelling", "cleaning"].includes(root.taskSnapshot.status)
        taskStatus: root.taskStatus(root.presentationSnapshot)
        phaseSummary: taskStatus === "running" && Number(root.taskSnapshot.batchCount) > 0
            ? qsTrId("batch.progress").arg(root.taskSnapshot.batchIndex).arg(root.taskSnapshot.batchCount)
            : taskWindow.checking && taskStatus === "running" ? qsTrId("integrity.running") : root.phaseLabel(taskStatus)
        errorSummary: root.presentationSnapshot.error || ""
        cleanupWarning: root.presentationSnapshot.cleanupWarning || false
        outcomeUncertain: root.presentationSnapshot.outcomeUncertain || false
        processedSummary: taskWindow.checking ? qsTrId("integrity.processed").arg(root.formatSize(root.taskSnapshot.readBytes || "0")).arg(root.formatSize(root.taskSnapshot.verifiedBytes || "0")) : taskWindow.creating ? qsTrId("ui.a1c9c21cfbef").arg(root.formatSize(root.taskSnapshot.decodedBytes || "0")).arg(root.formatSize(root.taskSnapshot.writtenBytes || "0")) : qsTrId("ui.8bce13df4816").arg(root.formatSize(root.taskSnapshot.writtenBytes || "0")).arg(root.formatSize(root.taskSnapshot.committedBytes || "0"))
        fileCountSummary: taskWindow.entryEdit
            ? qsTrId("entry.edit.filesVerified").arg(root.taskSnapshot.verifiedFiles || "0").arg(root.taskSnapshot.files || "0")
            : taskWindow.checking ? root.checkSummary(root.taskSnapshot, false) : taskWindow.creating ? qsTrId("ui.1f43814c240b").arg(root.taskSnapshot.files || "0").arg(root.taskSnapshot.terminal ? qsTrId("ui.b61825c80ed6") : qsTrId("ui.483f8dd01321")) : qsTrId("ui.ed52971e9256").arg(root.taskSnapshot.committedFiles || "0").arg(root.taskSnapshot.files || "0").arg(root.taskSnapshot.skippedFiles || "0")
        resultSummary: taskWindow.checking ? root.checkSummary(root.presentationSnapshot, true) : qsTrId("ui.51fe7c80c764").arg(root.presentationSnapshot.committedFiles || "0").arg(root.presentationSnapshot.skippedFiles || "0").arg(root.presentationSnapshot.createdDirectories || "0")
        resultTask: root.presentationSnapshot
        retryBatch: Boolean(root.shellBatch && (root.shellBatch.archiveCount > 1 || root.batchSnapshot))
        retryCount: !terminal ? 0 : root.shellBatch ? (retryBatch ? root.shellBatch.retryCount : root.shellBatch.retryCount ? Number(root.taskSnapshot.retryCount || 0) : 0)
            : root.controller.ready && root.taskSnapshot.session === root.controller.sessionId
                ? Number(root.taskSnapshot.retryCount || 0) : 0
        retryReady: retryCount > 0 && !root.presentationBlocked && root.controller.runtimeAvailable && !root.controller.busy
        onRevealOutput: name => root.controller.revealExtracted(root.activeTaskId, name)
        onChangeRetryTarget: {
            const id = resultId;
            const selected = root.controller.chooseTarget(retryTarget || destination, taskWindow);
            if (selected && retryReady && id === resultId) retryTarget = selected;
        }
        onRetryRequested: {
            if (!retryReady) return;
            if (root.shellBatch) root.shellBatch.retryFailed(retryTarget);
            else root.controller.retryExtraction(root.activeTaskId, retryTarget);
        }
        speedSummary: root.averageSpeed()
        remainingSummary: root.remainingTime()
        onMoveRequested: step => root.controller.moveQueuedTask(root.activeTaskId, step)
        onPauseRequested: paused => root.controller.setTaskPaused(root.activeTaskId, paused)
        onCancelRequested: root.cancelCurrent()
        onOpenOutputRequested: {
            if (root.batchSnapshot && root.shellBatch) {
                const index = root.shellBatch.results.findIndex(r => r.status === "succeeded" && !!r.target);
                if (index >= 0) root.shellBatch.openTarget(index);
            } else root.controller.openOutput(root.activeTaskId);
        }
        onConflictRequested: conflictWindow.presentPrompt(true)
        onPasswordRequested: passwordWindow.revealPrompt()
    }
    ConflictWindow {
        id: conflictWindow
        centerOnScreen: root.centerOnScreen
        owner: root.owner || (taskWindow.visible ? taskWindow : null)
        task: root.taskSnapshot
        decisionsAvailable: root.controller.runtimeAvailable
        sizeFormatter: root.formatSize
        onDecision: (taskId, promptId, policy, all) => {
            if (root.shellBatch && root.taskSnapshot.creating && policy === 1) { root.cancelCurrent(); conflictWindow.close(); return; }
            if (root.controller.decideTask(taskId, promptId, policy, all))
                conflictWindow.close();
        }
    }
    PasswordWindow {
        id: passwordWindow
        centerOnScreen: root.centerOnScreen
        owner: root.owner || (taskWindow.visible ? taskWindow : null)
        controller: root.controller
        function cancelTask(task: string) { root.cancelTask(task); }
        automaticPresentation: root.automaticPresentation
        presentationBlocked: root.presentationBlocked
    }
}
