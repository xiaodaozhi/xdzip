// apps/desktop/ui/SessionPage.qml

pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0
import QtQuick.Controls
import QtQuick.Layouts
import QtQml.Models
import Xdzip.Native

Item {
    id: root
    required property var windowHost
    readonly property var sessionManager: windowHost.sessionManager
    property string sessionIdentity: ""
    property bool retainShellPage: false
    property bool closedPage: false
    property bool sessionClosed: false
    property bool waitingArchiveUpdate: false
    property string waitingArchiveName: ""
    readonly property bool archiveInternalDragging: moveDrag.Drag.active ||
        (companion?.item as DualWorkspace)?.dragging != null
    readonly property bool archiveTransferActive: moveDrag.Drag.active || moveDrag.promoting || reader.nativeDragActive
    readonly property WallpaperView wallpaperBackdrop: windowHost.wallpaperBackdrop
    readonly property bool archiveWallpaperActive: !!wallpaperBackdrop && !welcomeVisible
    readonly property color archiveSecondaryInk: archiveWallpaperActive ? Theme.wallpaperGlassInk : Theme.textSecondary
    readonly property color archiveDividerColor: archiveWallpaperActive ? Theme.wallpaperGlassBorder : Theme.border
    readonly property color directorySelectionFill: archiveWallpaperActive
        ? Theme.wallpaperArchiveSelection : Theme.treeSelectionColor
    readonly property color fileSelectionFill: archiveWallpaperActive ? Theme.wallpaperArchiveSelection : Theme.selection
    readonly property var contentItem: root
    readonly property int visibility: windowHost.visibility
    readonly property bool windowsTitlebar: windowHost.windowsTitlebar
    readonly property bool integratedTitlebar: windowHost.integratedTitlebar
    width: windowHost.sessionContent.width
    height: windowHost.sessionContent.height
    property var incomingCopy: null
    property bool showNavigation: false
    property bool paneOnly: false
    property bool dualRequested: false
    readonly property ArchiveWorkspaceContent workspace: archiveWorkspace.item as ArchiveWorkspaceContent
    readonly property Item filePane: workspace?.fileArea ?? null
    readonly property TableView table: workspace?.archiveTable ?? null
    readonly property GridView grid: workspace?.archiveGrid ?? null
    readonly property TreeView directoryTree: workspace?.archiveTree ?? null
    readonly property ArchiveToolbar toolbar: toolbarLoader.item as ArchiveToolbar
    readonly property Loader companion: workspace?.workspaceCompanion ?? null
    signal dialogVisibilityChanged()
    property UpdateWindow updateWindow: null
    property MaintenanceWindow maintenanceWindow: null
    property ArchiveEntryEditWindow archiveEntryEditWindow: null
    property RecoveryPromptWindow recoveryPromptWindow: null
    property RecoveryWindow recoveryWindow: null
    property ChecksumWindow checksumWindow: null
    property ArchiveCompareWindow archiveCompareWindow: null
    property OpenDiagnosticWindow openDiagnosticWindow: null
    property CorrectNameWindow correctNameWindow: null
    property ArchiveAnalysisWindow archiveAnalysisWindow: null
    property ArchiveCommentWindow archiveCommentWindow: null
    property CreateWindow createWindow: null
    property bool editFailed: false
    function closeSubmittedForm(id: string, creation: bool) {
        if (creation && createWindow?.visible) {
            if (!createWindow.creatingBatch && !createWindow.converting && !createWindow.volumes)
                createWindow.submittedTask = id;
            createWindow.close();
        } else if (!creation && extractWindow?.visible) {
            extractWindow.rememberTarget();
            extractWindow.submittedTask = id;
            extractWindow.submittedRevision = extractWindow.intent.revision || "";
            extractWindow.close();
        }
    }
    function failedSubmission(id: string): bool {
        if (!id) return false;
        return reader.tasks.some(t => t.id === id && t.status === "failed"
            && !Number(t.committedFiles) && t.errorCode !== "source_changed");
    }
    property ExtractWindow extractWindow: null
    property PreflightWindow preflightWindow: null
    function ensureSessionDialog(name: string): var {
        const existing = root[name];
        if (existing)
            return existing;
        const factory = {
            updateWindow: updateWindowFactory,
            maintenanceWindow: maintenanceFactory,
            archiveEntryEditWindow: entryEditWindowFactory,
            recoveryPromptWindow: recoveryPromptFactory,
            recoveryWindow: recoveryWindowFactory,
            checksumWindow: checksumWindowFactory,
            archiveCompareWindow: compareWindowFactory,
            openDiagnosticWindow: openDiagnosticFactory,
            correctNameWindow: nameConfirmationFactory,
            archiveAnalysisWindow: analysisWindowFactory,
            archiveCommentWindow: archiveCommentWindowFactory,
            createWindow: createWindowFactory,
            extractWindow: extractWindowFactory,
            preflightWindow: preflightWindowFactory,
        }[name];
        if (!factory)
            return null;
        const dialog = factory.createObject(root) as Window;
        if (dialog)
            root[name] = dialog;
        return dialog;
    }
    function compareLocations(pair) { (root.ensureSessionDialog("archiveCompareWindow") as ArchiveCompareWindow).compareLocations(pair.baseline, pair); }
    onDualChanged: {
        if (dual && navigationBar.message === qsTrId("nav.narrow")) navigationBar.message = "";
        Qt.callLater(updateOutside);
    }
    onDualRequestedChanged: {
        if (!dualRequested && navigationBar.message === qsTrId("nav.narrow")) navigationBar.message = "";
        if (!dualRequested && sessionManager && !sessionClosed) sessionManager.releasePanes(sessionIdentity);
    }
    readonly property bool dual: dualRequested && width >= Theme.mainDualHandleWidth + Theme.mainDualPaneMinimumWidth * 2 * Math.max(1, Theme.fontScale)
    readonly property var peerTabs: sessionManager && visible ? windowHost.sessionTabs.filter(t => t.ready && t.id !== sessionIdentity) : []
    function reopenLast() {
        if (sessionManager && !sessionManager.reopenTab()) {
            showNavigation = true;
            navigationBar.message = qsTrId("nav.missing");
        }
    }
    Shortcut { sequence: "Ctrl+Shift+T"; enabled: root.visible && !!root.sessionManager && root.windowHost.active; onActivated: root.reopenLast() }
    Shortcut { sequence: "Alt+Left"; enabled: root.fileKeys && reader.canBack; onActivated: reader.travel(false) }
    Shortcut { sequence: "Alt+Right"; enabled: root.fileKeys && reader.canForward; onActivated: reader.travel(true) }
    Shortcut { sequence: "Ctrl+Shift+D"; enabled: root.visible && reader.ready && root.windowHost.active; onActivated: root.manage(10) }
    function copyHighlights(directory: string): bool {
        return incomingCopy !== null && incomingCopy.folder && incomingCopy.directory === directory;
    }
    readonly property bool canPasteEntries: Boolean(sessionManager && reader.canUpdateArchive && !reader.busy &&
        (sessionManager.copyOrigin ? sessionManager.copyOrigin !== sessionIdentity : sessionManager.hasFileClipboard))
    HoverHandler { enabled: moveDrag.Drag.active; cursorShape: moveDrag.destination.permitted ? Qt.DragCopyCursor : Qt.ForbiddenCursor }
    Shortcut { sequence: "Escape"; enabled: moveDrag.Drag.active; onActivated: root.cancelTransfer() }
    // Allow a pointer to cross the gap between XDZip windows before handing
    // the original gesture to the platform's external export implementation.
    Timer {
        id: exportDelay
        interval: 450
        onTriggered: if (moveDrag.Drag.active && !moveDrag.destination.inside) root.promoteTransfer()
    }
    Item {
        id: moveDrag
        objectName: "archiveMoveDrag"
        width: 1; height: 1
        property string token: ""
        property string message: ""
        property string targetId: ""
        property var feedbackOwner: null
        property bool permitted: false
        property bool promoting: false
        property var destination: ({})
        property var highlightedPage: null
        onDestinationChanged: {
            if (highlightedPage) highlightedPage.incomingCopy = null;
            highlightedPage = destination.permitted && destination.receiver ? destination.receiver : null;
            if (highlightedPage)
                highlightedPage.incomingCopy = { folder: destination.folder, directory: destination.directory, tab: destination.tab };
        }
        property var preview: ({})
        Drag.source: moveDrag
        Drag.keys: ["xdzip-internal-move"]
        Drag.supportedActions: Qt.MoveAction
        Drag.proposedAction: Qt.MoveAction
        function feedback(owner, target, state) {
            feedbackOwner = owner; targetId = target;
            message = state.message; permitted = state.permitted;
        }
        function clearFeedback(owner) {
            if (feedbackOwner === owner) { feedbackOwner = null; targetId = ""; message = ""; permitted = false; }
        }
    }
    ArchiveDragPreview {
        objectName: "archiveMoveFeedback"
        z: 1000
        visible: moveDrag.Drag.active
        fileName: moveDrag.preview.name || ""
        directory: moveDrag.preview.directory || false
        itemCount: moveDrag.preview.count || 0
        message: moveDrag.destination.target ? (moveDrag.destination.permitted ?
            qsTrId("copyEntries.to").arg(moveDrag.destination.title) : moveDrag.destination.message) : moveDrag.message
        permitted: moveDrag.destination.target ? Boolean(moveDrag.destination.permitted) : moveDrag.permitted
        availableWidth: root.width - Theme.mainGridInset * 2
        x: Math.max(Theme.mainGridInset, Math.min(moveDrag.x + Theme.dragPreviewPointerOffset, root.width - width - Theme.mainGridInset))
        y: Math.max(Theme.mainGridInset, Math.min(moveDrag.y + Theme.dragPreviewPointerOffset, root.height - height - Theme.mainGridInset))
    }
    function beginTransfer(item, row, mouse) {
        const point = item.mapToItem(root, mouse.x, mouse.y);
        moveDrag.token = reader.beginInternalDrag(row, root.windowHost);
        if (!moveDrag.token.length) return;
        moveDrag.preview = reader.internalDragPreview(moveDrag.token);
        moveDrag.x = point.x; moveDrag.y = point.y;
        moveDrag.Drag.start(Qt.MoveAction);
    }
    function continueTransfer(item, mouse) {
        if (!moveDrag.Drag.active) return;
        const point = item.mapToItem(root, mouse.x, mouse.y);
        moveDrag.x = point.x; moveDrag.y = point.y;
        const outside = point.x < 0 || point.y < 0 || point.x >= root.width || point.y >= root.height;
        moveDrag.destination = root.sessionManager && (outside || point.y <= titlebar.height)
            ? root.sessionManager.copyTargetAt(root.sessionIdentity, item.mapToGlobal(mouse.x, mouse.y)) : {};
        if (outside && !moveDrag.destination.inside) {
            if (!moveDrag.destination.multiple) root.promoteTransfer();
            else if (!exportDelay.running) exportDelay.start();
        } else exportDelay.stop();
    }
    Connections {
        target: root.windowHost
        function onActiveChanged() {
            if (!root.windowHost.active && moveDrag.Drag.active && !moveDrag.destination.target) { if (root.visible && !root.sessionClosed) root.promoteTransfer(); else root.cancelTransfer(); }
        }
    }
    function promoteTransfer() {
        if (!moveDrag.Drag.active) return;
        const token = moveDrag.token;
        exportDelay.stop();
        moveDrag.destination = {};
        moveDrag.promoting = true;
        moveDrag.Drag.cancel();
        moveDrag.clearFeedback(moveDrag.feedbackOwner);
        reader.exportInternalDrag(token, root.windowHost);
        moveDrag.token = "";
        moveDrag.preview = ({});
        moveDrag.promoting = false;
    }
    function deferCancelledTransfer() {
        Qt.callLater(function () {
            if (!moveDrag.Drag.active) return;
            if (!root.windowHost.active && root.visible && !root.sessionClosed) root.promoteTransfer();
            else root.cancelTransfer();
        });
    }
    function finishTransfer() {
        if (moveDrag.Drag.active && moveDrag.destination.target) {
            const token = moveDrag.token;
            const destination = moveDrag.destination;
            moveDrag.Drag.cancel();
            if (destination.permitted && root.sessionManager)
                root.sessionManager.dropEntries(root.sessionIdentity, token, destination);
        } else if (moveDrag.Drag.active) moveDrag.Drag.drop();
        cancelTransfer();
    }
    function cancelTransfer() {
        if (moveDrag.promoting) return;
        exportDelay.stop();
        moveDrag.destination = {};
        moveDrag.Drag.cancel();
        reader.cancelInternalDrag(moveDrag.token);
        moveDrag.token = "";
        moveDrag.preview = ({});
        moveDrag.clearFeedback(moveDrag.feedbackOwner);
    }
    function close() {
        windowHost.close();
    }
    function raise() {
        windowHost.raise();
    }
    function requestActivate() {
        windowHost.requestActivate();
    }
    function startSystemMove() {
        windowHost.startSystemMove();
    }
    function showMinimized() {
        windowHost.showMinimized();
    }
    function toggleMaximized() {
        windowHost.toggleMaximized();
    }
    function hideSessionWindows() {
        root.createWindow?.close();
        root.updateWindow?.close();
        root.archiveEntryEditWindow?.close();
        root.maintenanceWindow?.close();
        root.archiveCommentWindow?.dismissOwner();
        root.archiveCompareWindow?.close();
        root.checksumWindow?.close();
        root.recoveryPromptWindow?.close();
        root.recoveryWindow?.close();
        root.archiveAnalysisWindow?.close();
        root.extractWindow?.close();
        operationTasks.taskWindow.close();
        root.preflightWindow?.close();
        inspectorWindow.close();
        operationTasks.conflictWindow.hide();
        operationTasks.passwordWindow.clearSecret();
        operationTasks.passwordWindow.hide();
    }
    function resetBrowsingState() {
        dualRequested = false;
        viewMode = "list";
        inspectorRequested = true;
        contextEntry = ({});
        contextDirectoryId = "";
        contextDirectoryRow = -1;
        contextDirectoryHasChildren = false;
        contextDirectoryExpanded = false;
        pendingDirectorySearchFocus = false;
        searchSession = "";
        root.toolbar?.clearSearch();
        for (const view of [table, grid, directoryTree]) {
            if (view) {
                view.contentX = 0;
                view.contentY = 0;
            }
        }
        waitingArchiveUpdate = false;
        waitingArchiveName = "";
    }
    function closeWindowDialogs() {
        hideSessionWindows();
        if (restartWindow.visible) restartWindow.close();
        if (quitWindow.visible) quitWindow.close();
        taskMenu.close();
        entryMenu.close();
        directoryMenu.close();
        emptyMenu.close();
        sortMenu.close();
    }
    function presentQuit() {
        waitBeforeExit = false;
        quitWindow.present();
    }
    function presentAbout() {
        root.windowHost.settingsWindow.configureTab(5);
    }
    readonly property var globalTasks: sessionManager ? (visible ? sessionManager.tasks : []) : reader.tasks
    readonly property var globalTaskModel: sessionManager ? (visible ? sessionManager.taskModel : null) : reader.taskModel
    readonly property int globalActiveTaskCount: sessionManager ? sessionManager.activeTaskCount : reader.activeTaskCount
    onVisibleChanged: if (!visible) {
        feedback.deferred = false;
        if (taskMenu) taskMenu.close();
        root.archiveEntryEditWindow?.close();
        root.maintenanceWindow?.close();
        if (entryMenu) entryMenu.close();
        if (emptyMenu) emptyMenu.close();
        root.archiveCommentWindow?.dismissOwner();
        root.archiveCompareWindow?.close();
        root.checksumWindow?.close();
        root.recoveryPromptWindow?.close();
        root.recoveryWindow?.close();
        root.archiveAnalysisWindow?.close();
        if (moveDrag && moveDrag.Drag.active) root.cancelTransfer();
    } else Qt.callLater(showExternalChange)
    readonly property var controller: reader
    readonly property color accentTextColor: Theme.accentText
    property bool uiReady: false
    Component.onCompleted: {
        uiReady = true;
        Theme.dark = AppSettings.dark;
        Theme.fontScale = AppSettings.textScale;
    }
    readonly property bool archiveOperationVisible: reader.archiveOperation.length > 0
    readonly property var archiveOperationText: ({
        maintenance: {title: qsTrId("manage.title"), note: qsTrId("entry.edit.refreshNote"),
            progress: qsTrId("manage.title"), cancel: qsTrId("common.cancel")},
        "copy-entries": {title: qsTrId("copyEntries.progress"), note: qsTrId("entry.edit.refreshNote"),
            progress: qsTrId("copyEntries.progress"), cancel: qsTrId("common.cancel")},
        add: {title: qsTrId("archive.operation.adding"), note: qsTrId("archive.operation.addNote"),
              progress: qsTrId("archive.operation.addProgress"), cancel: qsTrId("archive.operation.cancelAdd")},
        move: {title: qsTrId("archive.operation.moving"), note: qsTrId("archive.operation.moveNote"),
               progress: qsTrId("archive.operation.moveProgress"), cancel: qsTrId("archive.operation.cancelMove")},
        rename: {title: qsTrId("entry.edit.renaming"), note: qsTrId("entry.edit.refreshNote"),
                 progress: qsTrId("entry.edit.renameProgress"), cancel: qsTrId("entry.edit.cancelRename")},
        delete: {title: qsTrId("entry.edit.deleting"), note: qsTrId("entry.edit.refreshNote"),
                 progress: qsTrId("entry.edit.deleteProgress"), cancel: qsTrId("entry.edit.cancelDelete")},
        comment: {title: qsTrId("archive.comment.saving"), note: qsTrId("entry.edit.refreshNote"),
                  progress: qsTrId("archive.comment.saving"), cancel: qsTrId("archive.comment.cancelSave")},
        "replace-text": {title: qsTrId("entryView.saving"), note: qsTrId("entry.edit.refreshNote"),
                         progress: qsTrId("entryView.saving"), cancel: qsTrId("entryView.cancelSave")}
    })[reader.archiveOperation] || ({title: "", note: "", progress: "", cancel: ""})
    readonly property bool welcomeVisible: closedPage || (!reader.ready && !archiveOperationVisible)
    property bool externalFileOpening: false
    property bool welcomeWasBusy: false
    onWelcomeVisibleChanged: if (uiReady && welcomeVisible) {
        inspectorWindow.close();
        Qt.callLater(() => {
            if (root.visible && !root.sessionClosed && root.welcomeVisible && welcomePage.canOpen)
                welcomePage.focusOpen();
        });
    }
    property bool inspectorRequested: true
    readonly property bool inspectorVisible: !dual && inspectorRequested && width >= Theme.inspectorCollapseWidth
    readonly property bool inlinePreviewVisible: visible && !sessionClosed && !welcomeVisible &&
        inspectorVisible && visibility !== Window.Hidden && visibility !== Window.Minimized
    readonly property bool separatePreviewVisible: visible && !sessionClosed && !welcomeVisible &&
        inspectorWindow.visible && inspectorWindow.visibility !== Window.Minimized
    readonly property bool contentPreviewVisible: inlinePreviewVisible || separatePreviewVisible
    readonly property var previewSelectionEntries: contentPreviewVisible && reader.selectedCount > 1 ? reader.previewSelectionEntries : []
    onContentPreviewVisibleChanged: if (!contentPreviewVisible) reader.hideContentPreview()
    Timer {
        id: previewDelay
        // Let selection and the entry menu settle before starting a competing archive read.
        readonly property string entry: String(reader.detail.id || "")
        property string deferredEntry: ""
        interval: 120
        running: root.contentPreviewVisible && reader.canPreview && !reader.detail.media && !reader.contentPreview.state &&
            !entryMenu.visible
        onEntryChanged: {
            if (entry !== deferredEntry) deferredEntry = "";
            if (running) restart();
        }
        onTriggered: {
            reader.requestPreview(entry);
            deferredEntry = "";
        }
    }
    property string searchSession: ""
    property bool restartAfterClose: false
    property bool darkMode: AppSettings.dark
    property alias activeTaskId: operationTasks.activeTaskId
    property alias taskSnapshot: operationTasks.taskSnapshot
    property bool waitBeforeExit: false
    property bool allowExit: false
    readonly property var desktopShell: windowHost.desktopShell
    property bool desktopExitRequested: false
    readonly property bool desktopInspectorVisible: root.inspectorVisible || inspectorWindow.visible
    readonly property bool nativeMenuAvailable: desktopShell ? desktopShell.nativeMenuAvailable : false
    function requestDesktopExit() {
        if (sessionManager) {
            sessionManager.requestQuit();
            return;
        }
        desktopExitRequested = true;
        root.close();
    }
    function dispatchDesktopCommand(command) {
        if (desktopShell)
            desktopShell.execute(command);
        else
            runDesktopCommand(command);
    }
    function runDesktopCommand(command) {
        const pane = dual && companion?.item ? (companion.item as DualWorkspace).focusedPane : null;
        const current = pane ? pane.peer : reader;
        const ready = !discovery.visible && !closedPage && !!current && current.ready && !current.browsingBusy;
        switch (command) {
        case "open":
            if (pane) { pane.choose(false); break; }
            if (reader.runtimeAvailable && !reader.browsingBusy)
                reader.chooseArchive(windowHost);
            break;
        case "new":
            if (reader.runtimeAvailable && !reader.browsingBusy)
                (root.ensureSessionDialog("createWindow") as CreateWindow).configure();
            break;
        case "testArchive":
            if (ready && !current.taskStarting)
                current.startArchiveTest();
            break;
        case "settings":
            root.windowHost.settingsWindow.configure();
            break;
        case "settingsAssociations":
            root.windowHost.settingsWindow.configureTab(3);
            break;
        case "about":
            root.windowHost.settingsWindow.configureTab(5);
            break;
        case "closeArchive":
            if (sessionManager)
                sessionManager.closeSession(sessionIdentity);
            else if (ready)
                reader.closeArchive();
            break;
        case "undo":
        case "redo":
            if (root.fileKeys) root.manage(command === "undo" ? 1 : 2);
            break;
        case "copy":
            if (dual) break;
            if (ready && reader.selectedCount > 0) {
                entryMenu.close();
                if (sessionManager) sessionManager.copyEntries(sessionIdentity);
                else reader.copySelection(false);
            }
            break;
        case "paste":
            if (dual) break;
            if (canPasteEntries) sessionManager.pasteEntries(sessionIdentity, reader.directoryId);
            break;
        case "selectAll":
            if (pane) { pane.selectAll(true); break; }
            if (ready)
                reader.selectAll(true);
            break;
        case "find":
            if (discovery.visible) discovery.focusQuery();
            else if (!dual && reader.browserQueryAvailable) root.toolbar?.focusSearch();
            break;
        case "list":
            dualRequested = false;
            root.viewMode = "list";
            break;
        case "grid":
            dualRequested = false;
            root.viewMode = "grid";
            break;
        case "inspector":
            root.toggleInspector();
            break;
        case "extractAll":
            if (ready)
                current.prepareExtraction(true);
            break;
        case "extractSelected":
            if (ready && current.selectedCount > 0)
                current.prepareExtraction(false);
            break;
        case "preflight":
            if (ready && current.canPreflight)
                current.inspectSelection();
            break;
        case "minimize":
            root.showMinimized();
            break;
        case "zoom":
            root.toggleMaximized();
            break;
        }
    }
    function phaseLabel(status: string): string { return operationTasks.phaseLabel(status); }
    function taskStateLabel(status: string): string { return operationTasks.taskStateLabel(status); }
    function taskStatus(task: var): string { return operationTasks.taskStatus(task); }
    function fractionFor(task: var): real { return operationTasks.fractionFor(task); }
    function taskLabel(task: var): string { return operationTasks.taskLabel(task); }
    function showTask(id: string) { operationTasks.showTask(id); }
    function showStartedTask(id: string) {
        // A queued window follows its ticket. Respect a user who already hid it.
        const task = reader.tasks.find(t => t.id === id);
        if (!sessionClosed && task && !task.ticket && !task.openAccepted)
            showTask(id);
    }
    function taskFraction(): real { return operationTasks.taskFraction(); }
    function averageSpeed(): string { return operationTasks.averageSpeed(); }
    function remainingTime(): string { return operationTasks.remainingTime(); }
    property string viewMode: "list"
    property var contextEntry: ({})
    property string contextDirectoryId: ""
    property int contextDirectoryRow: -1
    property bool contextDirectoryHasChildren: false
    property bool contextDirectoryExpanded: false
    property bool pendingDirectorySearchFocus: false
    readonly property bool contextAvailable: reader.ready && !reader.browsingBusy && contextEntry.session === reader.sessionId
    // File and directory icons share one logical slot; artwork retains its aspect ratio.
    readonly property real entryIconSize: Theme.mainFileIconSize
    function addFromPeer(paths) {
        if (!sessionClosed && reader.canUpdateArchive && !reader.busy)
            (root.ensureSessionDialog("updateWindow") as UpdateWindow).configure(paths);
    }
    function toggleInspector() {
        if (root.dual || root.width < Theme.inspectorCollapseWidth) {
            PopupPresentation.present(inspectorWindow, true);
        } else {
            inspectorWindow.close();
            root.extractWindow?.close();
            operationTasks.taskWindow.close();
            operationTasks.conflictWindow.close();
            quitWindow.close();
            root.inspectorRequested = !root.inspectorVisible;
        }
    }
    readonly property bool gridMode: viewMode === "grid"
    readonly property var entryView: gridMode ? grid : table
    readonly property int viewColumns: gridMode && grid ? Math.max(1, Math.floor(grid.width / grid.cellWidth)) : 1
    readonly property real viewStride: Math.max(1, (gridMode ? grid?.cellHeight : table?.scaledRowHeight) || 1)
    readonly property real viewOffset: entryView ? Math.max(0, entryView.contentY - entryView.originY) / viewStride : 0
    readonly property int firstVisible: Math.floor(viewOffset) * viewColumns
    readonly property int lastVisible: Math.ceil(viewOffset + (entryView?.height ?? 0) / viewStride) * viewColumns - 1
    property int cursorRow: -1
    property int reviewedRow: -1
    property int outsideCount: 0
    function updateOutside() {
        outsideCount = reader.selectedCount && !dual && entryView
            ? Math.max(0, reader.selectedCount - reader.selectedInView(firstVisible, lastVisible)) : 0;
    }
    onFirstVisibleChanged: Qt.callLater(updateOutside)
    onLastVisibleChanged: Qt.callLater(updateOutside)
    onEntryViewChanged: Qt.callLater(updateOutside)
    function focusEntry(row, reveal) {
        if (!entryView || row < 0 || row >= reader.entries.rowCount() || !visible || dual)
            return;
        if (reveal) {
            if (gridMode)
                grid.positionViewAtIndex(row, GridView.Contain);
            else
                table.positionViewAtRow(row, TableView.Contain);
        }
        entryView.forceLayout();
        const item = gridMode ? grid.itemAtIndex(row) : table.itemAtCell(Qt.point(Math.max(0, table.leftColumn), row));
        if (item)
            item.forceActiveFocus(Qt.TabFocusReason);
    }
    function selectWithModifiers(row, modifiers) {
        if (modifiers & Qt.ShiftModifier)
            reader.selectRangeTo(row);
        else if (modifiers & (Qt.ControlModifier | Qt.MetaModifier))
            reader.selectRow(row);
        else
            reader.selectOnlyRow(row);
    }
    function showExternalChange() {
        if (!root.visible || root.sessionClosed) return;
        const change = reader.externalChange;
        if (root.archiveEntryEditWindow?.visible && root.archiveEntryEditWindow.external && root.archiveEntryEditWindow.token !== change.token)
            root.archiveEntryEditWindow?.close();
        if (change.token && !root.archiveEntryEditWindow?.visible && !reader.busy)
            (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure(change);
    }
    function showNewEntry(directory: bool) {
        const intent = reader.prepareNewEntry(directory);
        if (intent.token) (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure(intent);
    }
    function explainEditing() {
        if (reader.editReason) (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure({reason: reader.editReason});
    }
    function manage(mode: int) {
        if (!root.visible || reader.busy || !reader.ready || root.maintenanceWindow?.visible) return;
        if (mode === 10) {
            dualRequested = !dualRequested;
            if (dualRequested && !dual) {
                showNavigation = true;
                navigationBar.message = qsTrId("nav.narrow");
            }
            return;
        }
        if (mode === 11) { showNavigation = !showNavigation; return; }
        if (mode === 9) {
            reader.invertSelection();
            return;
        }
        const path = mode === 5 ? reader.chooseComparisonBase(true, root.windowHost) : "";
        if (mode !== 5 || path.length) (root.ensureSessionDialog("maintenanceWindow") as MaintenanceWindow).openMode(mode, path);
    }
    function showEntryEdit(rename: bool, fromToolbar: bool) {
        const entry = fromToolbar ? {row: -1, session: reader.sessionId, id: ""} : root.contextEntry;
        const intent = reader.prepareEntryEdit(entry.row, entry.session, entry.id, rename);
        if (intent.token) Qt.callLater(() => {
            if (root.visible && reader.entryEditCurrent(intent.token))
                (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure(intent);
            else
                reader.discardEntryEdit(intent.token);
        });
    }
    function entryMenuAt(item, row, x, y) {
        if (!reader.ready || reader.browsingBusy)
            return;
        const context = reader.entryMenuContext(row);
        if (!context.session)
            return;
        root.contextEntry = context;
        previewDelay.deferredEntry = context.id;
        reader.selectForContext(row);
        item.forceActiveFocus(Qt.MouseFocusReason);
        const point = item.mapToItem(root.contentItem, x, y);
        entryMenu.popup(point.x, point.y);
    }
    onDarkModeChanged: Theme.dark = darkMode
    visible: true
    function handleClosing(close) {
        root.desktopExitRequested = true;
        if (reader.activeTaskCount > 0 && !root.allowExit) {
            close.accepted = false;
            quitWindow.present();
            return;
        }
        close.accepted = reader.requestClose();
        if (close.accepted) {
            root.preflightWindow?.close();
            inspectorWindow.close();
        }
    }

    function fileIcon(name: string, directory: bool): string {
        return AssetLibrary.fileIcon(name, directory, false);
    }
    // Human-readable display only; exact integer strings remain in the model.
    function formatSize(value: string): string { return operationTasks.formatSize(value); }
    BrowserController {
        id: reader
        objectName: "browserController"
        openTextInternally: AppSettings.builtinText
        openPdfInternally: AppSettings.builtinPdf
        archiveOpenMode: AppSettings.archiveOpenMode
        openImagesInternally: AppSettings.builtinImages
        onEntryViewOpening: document => {
            PopupPresentation.traceEditorStage("viewer.attach.begin");
            if (root.sessionClosed) {
                document.editorClosed();
                return;
            }
            const text = !document.imageView && !document.hexOnly;
            let viewer = text && root.standbyEditor && root.standbyEditor.standby ? root.standbyEditor : null;
            if (viewer) {
                if (!root.keepEditorGraphics)
                    root.standbyEditor = null;
                viewer.document = document;
                viewer.standby = false;
            } else {
                PopupPresentation.traceEditorStage("open.qml.begin");
                viewer = entryViewer.createObject(root, { document: document }) as EntryViewerWindow;
                PopupPresentation.traceEditorStage("open.qml.end");
            }
            if (!viewer) {
                document.editorClosed();
                return;
            }
            if (text && root.keepEditorGraphics && root.canKeepStandbyEditor &&
                (!root.standbyEditor || root.standbyEditor === viewer)) {
                if (!root.editorPlaceholder)
                    root.editorPlaceholder = reader.createEditorPlaceholder(root);
                root.standbyEditor = viewer;
            }
            document.attachWindow(viewer);
            PopupPresentation.traceEditorStage("viewer.attach.end");
        }
        onReadyToClose: if (!root.sessionManager)
            root.close()
        onArchiveRenamed: (oldPath, newPath) => AppSettings.renameRecent(oldPath, newPath)
        onArchiveOpened: path => {
            if (discovery.visible) discovery.dismiss();
            if (root.paneOnly) return;
            const folder = AppSettings.rememberArchive(path);
            if (!reader.restoringPlace) reader.restoreRecentFolder(folder);
        }
        onRecoverySuggested: path => {
            if (root.visible && root.welcomeVisible && !root.sessionClosed && !root.closedPage)
                (root.ensureSessionDialog("recoveryPromptWindow") as RecoveryPromptWindow).offer(path);
        }
        onRecentFolderVisited: (path, folder) => { if (!root.paneOnly) AppSettings.rememberFolder(path, folder); }
        onNameLocated: row => root.focusEntry(row, true)
        onCaptureRequested: {
            reader.captureViewport(root.firstVisible, root.viewOffset - Math.floor(root.viewOffset),
                                   root.cursorRow >= root.firstVisible && root.cursorRow <= root.lastVisible ? root.cursorRow : root.firstVisible);
        }
        onPlaceRestored: (offset, text, first, fraction, focus) => {
            root.toolbar?.showSearch(text);
            const token = reader.queryToken;
            Qt.callLater(function() {
                if (reader.queryToken !== token) return;
                const view = root.viewMode === "grid" ? root.grid : root.table;
                if (!view) return;
                view.forceLayout();
                const y = first < 0 ? offset : (Math.floor(first / root.viewColumns) + fraction) * root.viewStride;
                view.contentY = view.originY + Math.max(0, Math.min(y, view.contentHeight - view.height));
                view.forceLayout();
                if (focus >= 0 && !(root.windowHost.activeFocusItem instanceof TextInput))
                    root.focusEntry(focus, true);
            });
        }
        onNavigationFailed: {
            root.showNavigation = true;
            navigationBar.message = qsTrId("nav.missing");
        }
        onSearchPositioned: (row, text) => {
            if (!root.toolbar?.editingQuery) root.toolbar?.showSearch(text);
            const query = reader.queryToken;
            Qt.callLater(function () {
                if (reader.queryToken !== query || !reader.ready)
                    return;
                if (root.viewMode === "grid")
                    root.grid?.positionViewAtIndex(row, GridView.Contain);
                else {
                    root.table?.forceLayout();
                    root.table?.positionViewAtRow(row, TableView.Contain);
                }
            });
        }
        onPreflightReady: if (!root.sessionClosed) {
            const dialog = root.ensureSessionDialog("preflightWindow") as PreflightWindow;
            dialog.refreshingReport = null;
            if (!dialog.visible) dialog.present();
        }
        onExtractionReady: if (!root.sessionClosed)
            (root.ensureSessionDialog("extractWindow") as ExtractWindow).configure()
        onCopyRequested: draft => {
            if (!root.sessionClosed && !root.updateWindow?.visible) (root.ensureSessionDialog("updateWindow") as UpdateWindow).configureCopy(draft);
            else reader.discardCopy(draft.token);
        }
        onAdditionRequested: (paths, destination) => {
            if (!root.sessionClosed)
                (root.ensureSessionDialog("updateWindow") as UpdateWindow).configureAt(paths, destination);
        }
        onUpdateStarted: id => { root.updateWindow?.close(); if (!root.sessionClosed) root.showTask(id); }
        onTaskQueued: id => {
            if (root.sessionClosed) return;
            const task = reader.tasks.find(t => t.id === id);
            if (!task) return;
            if (task.creating && root.createWindow?.creatingBatch) return;
            if (task.creating || task.kind === "extract") root.closeSubmittedForm(id, !!task.creating);
            root.showTask(id);
        }
        onCreationStarted: id => { if (root.createWindow?.creatingBatch) return; root.closeSubmittedForm(id, true); root.showStartedTask(id); }
        onExtractionStarted: id => { root.closeSubmittedForm(id, false); root.showStartedTask(id); }
        onArchiveTestStarted: id => root.showStartedTask(id)
        onEditCorrectionAvailable: root.editFailed = true
        onSourceStatusUpdated: {
            feedback.deferred = false;
            feedback.blocked = false;
            feedback.editSession = "";
        }
        onEditCommitted: offerUndo => {
            root.editFailed = false;
            feedback.editSession = reader.sessionId;
            feedback.editProof = "";
            feedback.waiting = offerUndo && reader.requestMaintenance(0, "", "", []);
            feedbackTimeout.restart();
        }
        onMaintenanceLoaded: (mode, report) => {
            if (feedback.waiting && mode === 0 && feedback.editSession === reader.sessionId)
                feedback.editProof = reader.undoProof;
            feedback.waiting = false;
        }
        onTasksChanged: {
            if (!root.sessionManager && root.waitBeforeExit && activeTaskCount === 0) {
                root.allowExit = true;
                root.close();
            }
        }
        onExternalChangeChanged: Qt.callLater(root.showExternalChange)
        onChanged: {
            if (root.recoveryPromptWindow?.visible && (busy || ready))
                root.recoveryPromptWindow?.close();
            if (reader.externalChange.token && !reader.busy) Qt.callLater(root.showExternalChange);
            if (root.archiveEntryEditWindow?.visible && !root.archiveEntryEditWindow.external && !root.archiveEntryEditWindow.protection && !root.archiveEntryEditWindow.explanation && !reader.entryEditCurrent(root.archiveEntryEditWindow.token))
                root.archiveEntryEditWindow?.close();
            if (moveDrag.Drag.active && !reader.internalDragCurrent(moveDrag.token)) Qt.callLater(function () { if (moveDrag.Drag.active && !reader.internalDragCurrent(moveDrag.token)) root.cancelTransfer(); });
            if (root.welcomeVisible && !busy && root.welcomeWasBusy)
                Qt.callLater(() => {
                    if (root.visible && !root.sessionClosed && root.welcomeVisible && welcomePage.canOpen)
                        welcomePage.focusOpen();
                });
            root.welcomeWasBusy = root.welcomeVisible && busy && title.length > 0;
            if (browsingBusy || root.contextEntry.session !== sessionId) {
                entryMenu.close();
                directoryMenu.close();
            }
            if (!busy && root.pendingDirectorySearchFocus) {
                root.pendingDirectorySearchFocus = false;
                root.toolbar?.focusSearch();
            }
            if (!preflightReport.entries && !preflightReport.error && !(busy && root.preflightWindow?.refreshingReport))
                root.preflightWindow?.close();
            if (sessionId !== root.searchSession) {
                root.searchSession = sessionId;
                root.toolbar?.clearSearch();
            }
        }
    }
    Component {
        id: entryViewer
        EntryViewerWindow {
            id: viewer
            reusablePlaceholder: root.keepEditorGraphics && root.canKeepStandbyEditor &&
                root.standbyEditor === viewer ? root.editorPlaceholder : null
        }
    }
    property EntryViewerWindow standbyEditor: null
    property EntryViewDocument editorPlaceholder: null
    property bool incubatingEditor: false
    property bool workersRequested: false
    readonly property bool keepEditorGraphics: PopupPresentation.supportsEditorRenderingReuse()
    readonly property bool canKeepStandbyEditor: visible && windowHost.visible &&
        visibility !== Window.Minimized && !paneOnly && !sessionClosed && reader.ready
    readonly property bool canPrepareStandbyEditor: canKeepStandbyEditor && windowHost.active &&
        !reader.busy && !reader.browsingBusy && !reader.taskStarting && !archiveTransferActive &&
        reader.contentPreview.state !== "loading" && !entryMenu.visible && !directoryMenu.visible
    onCanKeepStandbyEditorChanged: if (!canKeepStandbyEditor && standbyEditor && standbyEditor.standby) {
        standbyEditor.destroy();
        standbyEditor = null;
    }
    Timer {
        interval: 350
        repeat: true
        running: root.canPrepareStandbyEditor && !root.workersRequested && !root.standbyEditor && !root.incubatingEditor
        onTriggered: {
            if (!PopupPresentation.idleForEditorPreparation())
                return;
            if (reader.separateViewers) {
                root.workersRequested = true;
                reader.prepareViewers();
                return;
            }
            if (!root.editorPlaceholder)
                root.editorPlaceholder = reader.createEditorPlaceholder(root);
            root.incubatingEditor = true;
            PopupPresentation.traceEditorStage("warm.qml.begin");
            const pending = entryViewer.incubateObject(root, {
                document: root.editorPlaceholder,
                standby: true
            }, Qt.Asynchronous);
            function finish(status) {
                if (status === Component.Loading)
                    return;
                PopupPresentation.traceEditorStage("warm.qml.end");
                root.incubatingEditor = false;
                if (status === Component.Ready) {
                    const viewer = pending.object as EntryViewerWindow;
                    if (root.canKeepStandbyEditor && !root.standbyEditor)
                        root.standbyEditor = viewer;
                    else
                        viewer.destroy();
                }
            }
            if (pending.status === Component.Loading)
                pending.onStatusChanged = finish;
            else
                finish(pending.status);
        }
    }
    Timer {
        interval: 50
        repeat: true
        running: root.canPrepareStandbyEditor && !!root.standbyEditor && root.standbyEditor.standby &&
            !root.standbyEditor.nativePrepared
        onTriggered: {
            if (!PopupPresentation.idleForEditorPreparation())
                return;
            const viewer = root.standbyEditor;
            PopupPresentation.prepareHidden(viewer);
            if (viewer)
                viewer.nativePrepared = true;
        }
    }
    Component {
        id: updateWindowFactory
        UpdateWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: maintenanceFactory
        MaintenanceWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
            sizeLabel: value => root.formatSize(String(value))
        }
    }
    Component {
        id: entryEditWindowFactory
        ArchiveEntryEditWindow {
            id: dialog
            owner: root.windowHost
            controller: reader
            onSaveSelectionRequested: (root.ensureSessionDialog("createWindow") as CreateWindow).configureConversion([reader], false)
            onClosing: if (root.visible && external && token) reader.resolveExternal(token, 0, dialog)
            onVisibleChanged: {
                root.dialogVisibilityChanged();
                if (!visible) Qt.callLater(root.showExternalChange);
            }
        }
    }
    Component {
        id: recoveryPromptFactory
        RecoveryPromptWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            onConfirmed: path => {
                if (!root.visible || root.sessionClosed || root.closedPage || reader.busy || reader.ready)
                    return;
                const recovery = root.ensureSessionDialog("recoveryWindow") as RecoveryWindow;
                recovery.scan(path, "");
                recovery.present();
            }
        }
    }
    Component {
        id: recoveryWindowFactory
        RecoveryWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: checksumWindowFactory
        ChecksumWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
            onDismissed: if (root.visible && root.toolbar?.visible) Qt.callLater(root.toolbar.focusMore)
        }
    }
    Component {
        id: compareWindowFactory
        ArchiveCompareWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            sessions: root.sessionManager
            targets: root.peerTabs
            onSaveRequested: source => (root.ensureSessionDialog("createWindow") as CreateWindow).configureFrozen([reader], false, source)
            owner: root.windowHost
            controller: reader
            onDismissed: if (root.visible && root.toolbar?.visible) Qt.callLater(root.toolbar.focusMore)
        }
    }
    Component {
        id: openDiagnosticFactory
        OpenDiagnosticWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: nameConfirmationFactory
        CorrectNameWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: analysisWindowFactory
        ArchiveAnalysisWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
            onDismissed: if (root.visible && root.toolbar?.visible) Qt.callLater(root.toolbar.focusMore)
        }
    }
    Component {
        id: archiveCommentWindowFactory
        ArchiveCommentWindow {
            id: dialog
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
            discardWindow: DiscardArchiveCommentWindow {
                owner: dialog
                onConfirmed: dialog.discardDraft()
            }
            onDismissed: if (root.visible && root.toolbar?.visible) Qt.callLater(root.toolbar.focusMore)
        }
    }
    Component {
        id: createWindowFactory
        CreateWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: extractWindowFactory
        ExtractWindow {
            onVisibleChanged: root.dialogVisibilityChanged()
            owner: root.windowHost
            controller: reader
        }
    }
    Component {
        id: preflightWindowFactory
        PreflightWindow {
            id: dialog
            onVisibleChanged: root.dialogVisibilityChanged()
            form: root.extractWindow?.visible && report.revision && report.revision === root.extractWindow.intent.revision ? root.extractWindow : null
            owner: form || (canConfirm && root.extractWindow?.visible ? root.extractWindow : root.windowHost)
            report: refreshingReport || reader.preflightReport
            onApproveCapacity: token => {
                if (reader.confirmLargeExtraction(token))
                    dialog.close();
            }
            onDismissCapacity: reader.dismissLargeExtraction()
            formatSource: operationTasks
        }
    }
    OperationTasks {
        id: operationTasks
        controller: reader
        owner: root.windowHost
        automaticPresentation: !root.sessionClosed
        presentationBlocked: root.sessionManager ? root.sessionManager.quitDecisionPending : quitWindow.visible
    }
    QuitWindow {
        id: quitWindow
        owner: root.windowHost && root.windowHost.visible && root.windowHost.visibility !== Window.Minimized ? root.windowHost : null
        onClosing: if (!stopping && !root.waitBeforeExit) {
            if (root.sessionManager)
                root.sessionManager.cancelQuit();
            root.restartAfterClose = false;
            root.desktopExitRequested = false;
        }
        onWaitRequested: {
            root.waitBeforeExit = true;
            if (root.sessionManager)
                root.sessionManager.confirmQuit(true);
            close();
        }
        onCancelAndQuitRequested: {
            stopping = true;
            if (root.sessionManager)
                root.sessionManager.confirmQuit(false);
            else {
                root.allowExit = true;
                reader.requestClose();
            }
        }
    }
    Window {
        id: inspectorWindow
        objectName: "inspectorWindow"
        transientParent: root.windowHost
        title: qsTrId("ui.801948f7646f")
        width: 360
        height: 600
        minimumWidth: 320
        minimumHeight: 400
        modality: Qt.NonModal
        color: Theme.inspector
        Shortcut {
            sequence: "Escape"
            enabled: inspectorWindow.visible && inspectorWindow.active
            onActivated: inspectorWindow.close()
        }
        InspectorPanel {
            standalone: true
            anchors.fill: parent
            detail: reader.detail
            preview: reader.contentPreview
            previewActive: root.separatePreviewVisible
            previewDeferred: !!previewDelay.deferredEntry
            canPreview: reader.canPreview
            onFontRequested: (id, sample, pixels, dark) => reader.requestFontSample(id, sample, pixels, dark)
            onPreviewRequested: id => reader.requestPreview(id)
            onPreviewContinued: id => reader.continueContentPreview(id)
            onPreviewCancelled: reader.cancelContentPreview()
            selectionCount: reader.selectedCount
            previewSelectionEntries: root.previewSelectionEntries
            sizeFormatter: root.formatSize
            iconForFile: root.fileIcon
            canExtract: reader.ready && !reader.browsingBusy
            onExtractRequested: id => reader.prepareExtraction(false, [id])
            onCloseRequested: inspectorWindow.close()
        }
    }
    Connections {
        target: root.createWindow
        function onVisibleChanged() {
            if (!root.createWindow?.visible && root.welcomeVisible)
                welcomePage.focusCreate();
        }
    }
    RestartWindow {
        id: restartWindow
        owner: root.windowHost
        onRestartRequested: {
            close();
            if (root.sessionManager)
                root.sessionManager.requestRestart();
            else {
                root.restartAfterClose = true;
                root.requestDesktopExit();
            }
        }
    }
    Connections {
        target: AppSettings
        function onAppearanceChanged() {
            root.darkMode = AppSettings.dark;
            Theme.fontScale = AppSettings.textScale;
        }
    }
    readonly property bool fileKeys: {
        const item = root.windowHost.activeFocusItem;
        return root.visible && !discovery.visible && !root.dual && reader.ready && !reader.browsingBusy && root.windowHost.active
            && !root.maintenanceWindow?.visible && !root.archiveEntryEditWindow?.visible && !entryMenu.visible && !directoryMenu.visible
            && !(item instanceof TextInput || item instanceof TextEdit);
    }
    Shortcut { sequences: [StandardKey.Undo]; enabled: root.fileKeys && !root.nativeMenuAvailable; onActivated: root.manage(1) }
    Shortcut { sequences: Qt.platform.os === "osx" ? [StandardKey.Redo] : ["Ctrl+Y", "Ctrl+Shift+Z"]; enabled: root.fileKeys && !root.nativeMenuAvailable; onActivated: root.manage(2) }
    Shortcut { sequence: Qt.platform.os === "osx" ? "Ctrl+Shift+I" : "Ctrl+I"; enabled: root.fileKeys; onActivated: root.manage(9) }
    Shortcut { sequence: "Ctrl+Shift+S"; enabled: root.fileKeys; onActivated: root.manage(7) }
    Shortcut { sequence: "Ctrl+Shift+C"; enabled: root.fileKeys && reader.selectedCount > 0; onActivated: reader.copySelection(true) }
    Shortcut {
        sequence: Qt.platform.os === "osx" ? "Ctrl+I" : "Alt+Return"
        enabled: root.fileKeys && reader.selectedCount === 1
        onActivated: if (!root.inspectorVisible) root.toggleInspector()
    }
    Shortcut {
        sequence: "F2"
        enabled: root.fileKeys && reader.canEditEntries && reader.selectedCount > 0
        onActivated: root.showEntryEdit(true, true)
    }
    Shortcut {
        sequences: [StandardKey.Delete]
        enabled: root.fileKeys && reader.canEditEntries && reader.selectedCount > 0
        onActivated: root.showEntryEdit(false, true)
    }
    Shortcut {
        sequence: Qt.platform.os === "osx" ? "Ctrl+Up" : "Alt+Up"
        enabled: root.visible && !discovery.visible && (root.dual || (reader.browserQueryAvailable && (reader.parentBreadcrumbs.length || reader.breadcrumbs.length)))
        onActivated: if (root.dual && root.companion?.item) (root.companion.item as DualWorkspace).focusedPane.up(); else reader.navigateUp()
    }
    Shortcut {
        sequence: StandardKey.Preferences
        enabled: root.visible && !root.nativeMenuAvailable
        onActivated: root.dispatchDesktopCommand("settings")
    }
    Shortcut {
        sequence: StandardKey.Open
        enabled: root.visible && !root.nativeMenuAvailable && reader.runtimeAvailable && !reader.browsingBusy
        onActivated: root.dispatchDesktopCommand("open")
    }
    Shortcut {
        sequence: StandardKey.New
        enabled: root.visible && !root.nativeMenuAvailable && reader.runtimeAvailable && !reader.browsingBusy
        onActivated: root.dispatchDesktopCommand("new")
    }
    Shortcut {
        sequence: StandardKey.Find
        enabled: root.visible && !root.dual && !root.nativeMenuAvailable && reader.browserQueryAvailable
        onActivated: root.dispatchDesktopCommand("find")
    }
    Shortcut {
        sequences: [StandardKey.Close]
        enabled: root.visible && !root.nativeMenuAvailable && reader.ready && !reader.browsingBusy
        onActivated: root.dispatchDesktopCommand("closeArchive")
    }
    Shortcut {
        sequence: StandardKey.SelectAll
        enabled: root.fileKeys && !root.nativeMenuAvailable && reader.ready && !reader.browsingBusy
        onActivated: root.dispatchDesktopCommand("selectAll")
    }
    Shortcut {
        sequences: [StandardKey.Copy]
        enabled: root.fileKeys && !root.nativeMenuAvailable && reader.ready && !reader.browsingBusy && reader.selectedCount > 0
        onActivated: {
            root.dispatchDesktopCommand("copy");
        }
    }
    Shortcut {
        sequences: [StandardKey.Paste]
        enabled: root.fileKeys && !root.nativeMenuAvailable && root.canPasteEntries
        onActivated: root.dispatchDesktopCommand("paste")
    }
    CommandMenu {
        id: directoryMenu
        objectName: "browserDirectoryMenu"
        CommandMenuItem {
            text: root.contextDirectoryId.length ? qsTrId("ui.fb1eccfe14ea") : qsTrId("ui.42ee2863b6d7")
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: {
                if (root.contextDirectoryId.length)
                    reader.navigateDirectory(root.contextDirectoryId);
                else
                    reader.showRoot();
            }
        }
        CommandMenuItem {
            objectName: "directoryPasteEntries"
            text: qsTrId("desktop.paste")
            commandVisible: root.canPasteEntries
            onTriggered: root.sessionManager.pasteEntries(root.sessionIdentity, root.contextDirectoryId)
        }
        CommandMenuItem {
            objectName: "directoryExpansionCommand"
            text: root.contextDirectoryExpanded ? qsTrId("ui.9c9c21cc25c0") : qsTrId("ui.521dbd520244")
            enabled: root.contextDirectoryId.length > 0 && reader.ready && !reader.browsingBusy && root.contextDirectoryHasChildren
            disabledReason: root.contextDirectoryId.length ? qsTrId("ui.fa58108c4823") : qsTrId("directory.rootAlwaysExpanded")
            onTriggered: root.directoryTree?.toggleExpanded(root.contextDirectoryRow)
        }
        CommandMenuItem {
            text: qsTrId("ui.2a7934774a06")
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.prepareExtraction(!root.contextDirectoryId.length, root.contextDirectoryId.length ? [root.contextDirectoryId] : [])
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            text: qsTrId("ui.6050037c48c3")
            asset: "search"
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: {
                root.pendingDirectorySearchFocus = true;
                if (root.contextDirectoryId.length)
                    reader.navigateDirectory(root.contextDirectoryId);
                else
                    reader.showRoot();
            }
        }
    }
    CommandMenu {
        id: sortMenu
        objectName: "browserSortMenu"
        CommandMenuItem {
            text: qsTrId("ui.d44e9b3d3b31")
            checkable: true
            checked: reader.sortOrder === 1 || reader.sortOrder === 2
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(0)
        }
        CommandMenuItem {
            text: qsTrId("ui.301a69c74dfc")
            checkable: true
            checked: reader.sortOrder === 3 || reader.sortOrder === 4
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(1)
        }
        CommandMenuItem {
            text: qsTrId("ui.2582e6a2c9e2")
            checkable: true
            checked: reader.sortOrder === 5 || reader.sortOrder === 6
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(2)
        }
        CommandMenuItem {
            text: qsTrId("ui.ba40014ff496")
            checkable: true
            checked: reader.sortOrder === 9 || reader.sortOrder === 10
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(3)
        }
        CommandMenuItem {
            text: qsTrId("ui.2cbced881b2d")
            checkable: true
            checked: reader.sortOrder === 11 || reader.sortOrder === 12
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(4)
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            text: qsTrId("ui.897c9681c945")
            checkable: true
            checked: reader.sortOrder === 0
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.sortByColumn(-1)
        }
        CommandMenu {
            objectName: "columnsMenu"
            title: qsTrId("nav.columns")
            CommandMenuItem {
                text: qsTrId("ui.301a69c74dfc")
                checkable: true
                checked: !BrowserLayout.hidden.includes(1)
                onTriggered: BrowserLayout.toggle(1)
            }
            CommandMenuItem {
                text: qsTrId("ui.2582e6a2c9e2")
                checkable: true
                checked: !BrowserLayout.hidden.includes(2)
                onTriggered: BrowserLayout.toggle(2)
            }
            CommandMenuItem {
                text: qsTrId("ui.ba40014ff496")
                checkable: true
                checked: !BrowserLayout.hidden.includes(3)
                onTriggered: BrowserLayout.toggle(3)
            }
            CommandMenuItem {
                text: qsTrId("ui.2cbced881b2d")
                checkable: true
                checked: !BrowserLayout.hidden.includes(4)
                onTriggered: BrowserLayout.toggle(4)
            }
            CommandMenuSeparator {}
            CommandMenuItem { text: qsTrId("nav.reset"); onTriggered: BrowserLayout.reset() }
        }
    }
    CommandMenu {
        id: viewMenu
        objectName: "browserViewMenu"
        title: qsTrId("ui.1c5c06713870")
        CommandMenuItem {
            text: qsTrId("ui.d56220435194")
            checkable: true
            checked: root.viewMode === "list"
            onTriggered: root.viewMode = "list"
        }
        CommandMenuItem {
            text: qsTrId("ui.a35441db5cd1")
            checkable: true
            checked: root.viewMode === "grid"
            onTriggered: root.viewMode = "grid"
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            text: qsTrId("ui.27b6154b3fd3")
            checkable: true
            checked: root.inspectorVisible || inspectorWindow.visible
            onTriggered: root.toggleInspector()
        }
    }
    CommandMenu {
        id: entryMenu
        objectName: "browserEntryMenu"
        onAboutToHide: PopupPresentation.traceEditorStage("menu.hide.begin")
        onClosed: PopupPresentation.traceEditorStage("menu.closed")
        CommandMenuItem {
            objectName: "contextOpenEntry"
            text: qsTrId("entry.open")
            enabled: root.contextAvailable && !reader.taskStarting
            onTriggered: {
                PopupPresentation.traceEditorStage("menu.open.triggered");
                reader.openContextEntry(root.contextEntry.session, root.contextEntry.id);
            }
        }
        CommandMenu {
            objectName: "contextOpenWith"
            title: qsTrId("entryView.openWith")
            commandVisible: !root.contextEntry.directory
            enabled: root.contextAvailable && !reader.taskStarting
            CommandMenuItem {
                objectName: "contextOpenBuiltIn"
                text: root.contextEntry.archive ? qsTrId("reader.browseHere") : qsTrId("entryView.openBuiltIn")
                enabled: Boolean(root.contextEntry.canOpenBuiltIn)
                disabledReason: qsTrId("entryView.unsupported")
                onTriggered: {
                    PopupPresentation.traceEditorStage("menu.builtIn.triggered");
                    reader.openContextEntry(root.contextEntry.session, root.contextEntry.id,
                        BrowserController.UseBuiltIn);
                }
            }
            CommandMenuItem {
                objectName: "contextOpenApplication"
                commandVisible: Boolean(root.contextEntry.archive)
                text: qsTrId("reader.openApp")
                onTriggered: reader.openContextEntry(root.contextEntry.session, root.contextEntry.id,
                    BrowserController.UseApplication)
            }
            CommandMenuItem {
                objectName: "contextOpenAssociated"
                text: qsTrId("entryView.systemOpen")
                onTriggered: reader.openContextEntry(root.contextEntry.session, root.contextEntry.id,
                    BrowserController.UseAssociation)
            }
        }
        CommandMenuItem {
            objectName: "contextCopyEntries"
            text: qsTrId("desktop.copy")
            shortcutLabel: Qt.platform.os === "osx" ? "⌘C" : "Ctrl+C"
            enabled: root.contextAvailable && reader.selectedCount > 0
            onTriggered: root.runDesktopCommand("copy")
        }
        CommandMenuItem {
            objectName: "contextOpenHex"
            commandVisible: !root.contextEntry.directory && !root.contextEntry.archive && !root.contextEntry.canOpenBuiltIn
            text: qsTrId("editor.hex")
            enabled: root.contextAvailable && !reader.taskStarting
            onTriggered: reader.openContextEntry(root.contextEntry.session, root.contextEntry.id, BrowserController.UseHex)
        }
        CommandMenuItem {
            objectName: "contextEnterDirectory"
            text: qsTrId("ui.fb1eccfe14ea")
            asset: "folder"
            commandVisible: Boolean(root.contextEntry.directory)
            enabled: root.contextAvailable && Boolean(root.contextEntry.navigable)
            disabledReason: qsTrId("ui.613797f41e6c")
            onTriggered: reader.enterDirectory(root.contextEntry.row)
        }
        CommandMenuItem {
            objectName: "contextLocateResult"
            text: qsTrId("search.locate")
            asset: "folder"
            commandVisible: reader.searchActive && !root.contextEntry.directory
            enabled: root.contextAvailable && Boolean(root.contextEntry.locatable)
            onTriggered: reader.locateResult(root.contextEntry.row, root.contextEntry.id)
        }
        CommandMenuItem {
            objectName: "contextInspectType"
            text: qsTrId("inspect.title")
            commandVisible: !root.contextEntry.directory
            enabled: root.contextAvailable && Number(root.contextEntry.id) > 0
            onTriggered: (root.ensureSessionDialog("archiveAnalysisWindow") as ArchiveAnalysisWindow).inspect(Number(root.contextEntry.id))
        }
        CommandMenuItem {
            objectName: "contextProperties"
            shortcutLabel: Qt.platform.os === "osx" ? "⌘I" : "Alt+Enter"
            text: qsTrId("ui.19ca3df6c82f")
            enabled: root.contextAvailable
            onTriggered: {
                reader.selectForContext(root.contextEntry.row);
                if (!root.inspectorVisible)
                    root.toggleInspector();
            }
        }
        CommandMenuItem {
            text: qsTrId("ui.994e3891e9d5")
            enabled: root.contextAvailable && reader.canPreflight
            onTriggered: reader.inspectSelection()
        }
        CommandMenuItem {
            objectName: "contextHash"
            text: qsTrId("hash.title")
            enabled: root.contextAvailable && reader.selectedCount > 0
            onTriggered: (root.ensureSessionDialog("checksumWindow") as ChecksumWindow).openFor(true, true)
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            objectName: "contextPasteEntries"
            text: qsTrId("desktop.paste")
            shortcutLabel: Qt.platform.os === "osx" ? "⌘V" : "Ctrl+V"
            commandVisible: root.canPasteEntries
            onTriggered: root.sessionManager.pasteEntries(root.sessionIdentity,
                root.contextEntry.directory && root.contextEntry.navigable ? reader.directoryForRow(root.contextEntry.row) : reader.directoryId)
        }
        CommandMenuItem {
            objectName: "contextCopyName"
            text: qsTrId("ui.a77a6cca3ce2")
            enabled: root.contextAvailable && reader.selectedCount > 0
            onTriggered: reader.copySelection(false)
        }
        CommandMenuItem {
            text: qsTrId("ui.567254b2f2a5")
            enabled: root.contextAvailable && reader.selectedCount > 0
            shortcutLabel: Qt.platform.os === "osx" ? "Shift+⌘C" : "Ctrl+Shift+C"
            onTriggered: reader.copySelection(true)
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            text: qsTrId("ui.a1fca7bde5d2")
            enabled: root.contextAvailable && reader.selectedCount > 0
            onTriggered: reader.prepareExtraction(false)
        }
        CommandMenuItem {
            objectName: "contextConvertSelection"
            text: qsTrId("convert.selection")
            enabled: root.contextAvailable && reader.selectedCount > 0 && !reader.busy
            onTriggered: (root.ensureSessionDialog("createWindow") as CreateWindow).configureConversion([reader], false)
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            objectName: "contextEditReason"
            commandVisible: !reader.canEditEntries && reader.editReason.length > 0
            text: qsTrId("editing.why")
            Accessible.description: reader.editReason
            onTriggered: root.explainEditing()
        }
        CommandMenuItem {
            objectName: "contextRenameEntry"
            text: reader.selectedCount > 1 ? qsTrId("editing.batch") : qsTrId("entry.edit.rename")
            commandVisible: reader.canEditEntries
            enabled: root.contextAvailable && reader.selectedCount > 0
            disabledReason: reader.editReason || qsTrId("entry.edit.singleSelection")
            shortcutLabel: "F2"
            onTriggered: root.showEntryEdit(true, false)
        }
        CommandMenuItem {
            objectName: "contextDeleteEntries"
            shortcutLabel: Qt.platform.os === "osx" ? "Delete" : "Del"
            text: qsTrId("entry.edit.delete")
            dangerous: true
            commandVisible: reader.canEditEntries
            enabled: root.contextAvailable && reader.selectedCount > 0
            onTriggered: root.showEntryEdit(false, false)
        }
    }
    CommandMenu {
        id: emptyMenu
        objectName: "browserBackgroundMenu"
        CommandMenuItem {
            objectName: "backgroundNewFolder"
            text: qsTrId("editing.folder")
            commandVisible: reader.canUpdateArchive && reader.canEditEntries
            asset: "folder"
            onTriggered: root.showNewEntry(true)
        }
        CommandMenuItem {
            objectName: "backgroundNewFile"
            text: qsTrId("editing.file")
            commandVisible: reader.canUpdateArchive && reader.canEditEntries
            onTriggered: root.showNewEntry(false)
        }
        CommandMenuItem {
            text: qsTrId("editing.why")
            commandVisible: !reader.canUpdateArchive || !reader.canEditEntries
            Accessible.description: reader.editReason || reader.addDropMessage
            onTriggered: (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure({reason: reader.editReason || reader.addDropMessage})
        }
        CommandMenuItem {
            objectName: "backgroundPasteEntries"
            text: qsTrId("desktop.paste")
            shortcutLabel: Qt.platform.os === "osx" ? "⌘V" : "Ctrl+V"
            enabled: root.canPasteEntries
            onTriggered: root.runDesktopCommand("paste")
        }
        CommandMenuSeparator {}
        CommandMenuItem {
            text: qsTrId("ui.64f51f30dabc")
            enabled: reader.ready && !reader.browsingBusy
            onTriggered: reader.selectAll(true)
        }
        CommandMenuItem {
            text: qsTrId("ui.74966e20df2e")
            enabled: reader.ready && !reader.browsingBusy && reader.selectedCount > 0
            onTriggered: reader.selectAll(false)
        }
        CommandMenuSeparator {}
        CommandMenu {
            title: qsTrId("ui.1c5c06713870")
            CommandMenuItem {
                text: qsTrId("ui.d56220435194")
                checkable: true
                checked: root.viewMode === "list"
                onTriggered: root.viewMode = "list"
            }
            CommandMenuItem {
                text: qsTrId("ui.a35441db5cd1")
                checkable: true
                checked: root.viewMode === "grid"
                onTriggered: root.viewMode = "grid"
            }
        }
        CommandMenuItem {
            text: qsTrId("ui.27b6154b3fd3")
            checkable: true
            checked: root.inspectorVisible || inspectorWindow.visible
            onTriggered: root.toggleInspector()
        }
    }
    component ArchiveGlass: WallpaperView {
        required property color surfaceColor
        property real exposureFactor: 1
        visible: root.archiveWallpaperActive
        backdrop: visible ? root.wallpaperBackdrop : null
        tint: Qt.rgba(surfaceColor.r, surfaceColor.g, surfaceColor.b,
                      1 - Theme.wallpaperArchiveExposure * exposureFactor)
    }
    component DirectoryGuide: Rectangle {
        id: line
        required property int level
        required property var guideTree
        required property real rowOffset
        width: Theme.treeGuideStroke
        x: Theme.treeContentLeftInset + Theme.treeDisclosureHitWidth * Theme.fontScale / 2
            + level * Theme.treeDepthIndent - width / 2
        color: Theme.treeGuideColor
        transform: Translate {
            // Use the same device-pixel phase for every guide without
            // rounding the logical width or the indentation.
            x: line.guideTree.guidePaintOffset(line.rowOffset + line.x + line.width / 2)
        }
    }
    ArchiveGlass {
        objectName: "archiveWallpaper"
        readonly property Item region: discovery.visible ? discoverySurface : root.dual ? root.companion : root.filePane
        x: pageColumn.x + (discovery.visible ? 0 : archiveWorkspace.x) + (region?.x ?? 0)
        y: pageColumn.y + (discovery.visible ? 0 : archiveWorkspace.y) + (region?.y ?? 0)
        width: region?.width ?? 0
        height: region?.height ?? 0
        backdropOffset: Qt.point(x, y)
        surfaceColor: Theme.surface
    }
    Loader {
        id: taskCenter
        active: root.visible && !!root.sessionManager && !!root.windowHost.taskCenterOpen
        anchors.left: parent.left
        anchors.right: parent.right
        y: titlebar.y + titlebar.height
        height: Math.max(0, root.height - y)
        z: 100
        focus: active
        sourceComponent: Component {
            TaskCenter {
                // The center also covers the welcome page, where archive glass is normally off.
                wallpaperGlass: !!root.wallpaperBackdrop
                ArchiveGlass {
                    objectName: "taskCenterGlass"
                    z: -1
                    anchors.fill: parent
                    visible: !!root.wallpaperBackdrop
                    backdropOffset: Qt.point(taskCenter.x, taskCenter.y)
                    surfaceColor: Theme.canvas
                }
                manager: root.sessionManager
                page: root
                onDismiss: {
                    root.windowHost.taskCenterOpen = false;
                    root.forceActiveFocus();
                }
            }
        }
    }
    ColumnLayout {
        id: pageColumn
        anchors.fill: parent
        spacing: 0
        ArchiveTabs {
            id: titlebar
            copyHover: root.incomingCopy ? root.incomingCopy.tab : moveDrag.destination.permitted ? moveDrag.destination.target : ""
            Layout.fillWidth: true
            wallpaperBackdrop: root.wallpaperBackdrop
            wallpaperOffset: Qt.point(pageColumn.x + x, pageColumn.y + y)
            archiveTitle: root.closedPage ? "" : reader.title
            tabs: root.sessionManager && root.visible ? root.windowHost.sessionTabs : []
            sessionControls: root.sessionManager !== null
            idleWelcome: !root.closedPage && root.welcomeVisible && !reader.browsingBusy && !reader.title.length && !reader.message.length && !AppSettings.error.length && reader.runtimeAvailable
            onTabSelected: identity => root.sessionManager.activateId(identity)
            onTabClosed: identity => root.sessionManager.closeSession(identity)
            onOtherTabsClosed: identity => root.sessionManager.closeOtherSessions(identity)
            onRightTabsClosed: identity => root.sessionManager.closeSessionsToRight(identity)
            onPinRequested: identity => root.sessionManager.togglePinned(identity)
            onTabMoved: (identity, index) => root.sessionManager.moveTab(identity, index)
            integratedTitlebar: root.integratedTitlebar
            windowsControls: root.windowsTitlebar
            linuxControls: root.windowHost.linuxTitlebar
            frameCornerRadius: root.windowHost.linuxFrameRadius
            maximized: root.visibility === Window.Maximized
            canOpen: root.sessionManager !== null || (reader.runtimeAvailable && !reader.browsingBusy)
            canClose: reader.ready && !reader.browsingBusy
            onOpenRequested: root.sessionManager ? root.sessionManager.newSession() : root.dispatchDesktopCommand("open")
            onCloseRequested: root.dispatchDesktopCommand("closeArchive")
            onSettingsRequested: root.dispatchDesktopCommand("settings")
            onDragRequested: root.startSystemMove()
            onMinimizeRequested: root.showMinimized()
            onMaximizeRequested: root.toggleMaximized()
            onWindowCloseRequested: root.close()
        }
        Loader {
            id: toolbarLoader
            active: !root.sessionClosed && !root.welcomeVisible
            visible: active && !root.dual && !discovery.visible
            Layout.fillWidth: true
            sourceComponent: ArchiveToolbar {
                id: toolbar
                objectName: "archiveToolbar"
                wallpaperGlass: root.archiveWallpaperActive
                canOpen: reader.runtimeAvailable && reader.browserQueryAvailable
                canSelect: reader.ready && reader.browserQueryAvailable
                queryParser: reader
                canSearch: reader.browserQueryAvailable
                canTest: reader.ready && reader.browserQueryAvailable && !reader.taskStarting
                canCreateEntry: reader.canUpdateArchive && reader.canEditEntries
                selectionCount: reader.selectedCount
                protectionMode: reader.protectionMode
                onProtectionRequested: (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure({
                    protection: reader.protectionMode, session: reader.sessionId, seven: reader.formatLabel === "7z", name: reader.title
                })
                canEditSelection: reader.canEditEntries
                dual: root.dualRequested
                navigation: root.showNavigation
                onManageRequested: mode => root.manage(mode)
                onEditSelectionRequested: rename => root.showEntryEdit(rename, true)
                onSaveSelectionRequested: (root.ensureSessionDialog("createWindow") as CreateWindow).configureConversion([reader], false)
                editReason: reader.editReason || (reader.searchActive ? reader.addDropMessage : "")
                onCreateEntryRequested: folder => root.showNewEntry(folder)
                onExplainEditingRequested: (root.ensureSessionDialog("archiveEntryEditWindow") as ArchiveEntryEditWindow).configure({reason: toolbar.editReason})
                archiveCommentSupported: reader.archiveCommentSupported
                canOpenArchiveComment: reader.ready && reader.browserQueryAvailable && !reader.busy
                filenameEncodingSupported: reader.filenameEncodingSupported
                filenameEncoding: reader.filenameEncoding
                onFilenameEncodingRequested: encoding => reader.changeFilenameEncoding(encoding)
                preserveActionAppearance: Boolean(root.archiveCommentWindow?.visible || root.archiveAnalysisWindow?.visible
                    || root.archiveCompareWindow?.visible || root.checksumWindow?.visible)
                canCompare: reader.ready && reader.browserQueryAvailable && !reader.busy
                onCompareRequested: folder => {
                    const path = reader.chooseComparisonBase(folder, root.windowHost);
                    if (path.length) (root.ensureSessionDialog("archiveCompareWindow") as ArchiveCompareWindow).compareWith(path);
                }
                onAnalysisRequested: (root.ensureSessionDialog("archiveAnalysisWindow") as ArchiveAnalysisWindow).openForCurrentArchive()
                onHashRequested: archive => (root.ensureSessionDialog("checksumWindow") as ChecksumWindow).openFor(archive, false)
                onArchiveCommentRequested: (root.ensureSessionDialog("archiveCommentWindow") as ArchiveCommentWindow).openForCurrentArchive()
                canManageVolumes: reader.ready && reader.volumeName.length > 0
                onVolumesRequested: (root.ensureSessionDialog("createWindow") as CreateWindow).configureVolumes()
                canConvertBatch: root.sessionManager !== null && root.windowHost.sessionTabs.filter(tab => tab.ready).length > 1
                onConvertRequested: batch => (root.ensureSessionDialog("createWindow") as CreateWindow).configureConversion(
                    batch ? root.sessionManager.conversionControllers(root.windowHost) : [reader], true)
                canInspect: reader.ready && reader.browserQueryAvailable && reader.canPreflight
                canQuickExtract: reader.ready && reader.browserQueryAvailable && !reader.busy && !root.extractWindow?.visible && (!reader.searchActive || reader.total > 0)
                canReveal: reader.ready
                archiveFolder: reader.archiveFolder
                hasSelection: reader.selectedCount > 0
                onNewRequested: root.dispatchDesktopCommand("new")
                onOpenRequested: root.dispatchDesktopCommand("open")
                onRecentArchiveRequested: path => reader.requestOpenRecent(path)
                onRevealRequested: reader.revealArchiveLocation()
                onQuickExtractRequested: destination => reader.quickExtract(destination)
                onTestRequested: root.dispatchDesktopCommand("testArchive")
                onInspectRequested: root.dispatchDesktopCommand("preflight")
                onExtractRequested: all => root.dispatchDesktopCommand(all ? "extractAll" : "extractSelected")
                onResetSortRequested: reader.sortByColumn(-1)
                appliedSearch: reader.searchText
                hasMatches: reader.total > 0
                onDiscoveryRequested: (filter, inventory) => discovery.present(filter, inventory)
                onSearchRequested: query => {
                    if (discovery.visible) discovery.dismiss();
                    reader.search(query);
                }
                onExtractMatchesRequested: reader.extractMatches()
                onSelectAllRequested: root.dispatchDesktopCommand("selectAll")
                onClearSelectionRequested: reader.selectAll(false)
                onDetailsRequested: root.dispatchDesktopCommand("inspector")
                onSettingsRequested: root.dispatchDesktopCommand("settings")
                color: root.archiveWallpaperActive ? "transparent" : Theme.surface
                ArchiveGlass {
                    objectName: "archiveToolbarGlass"
                    anchors.fill: parent
                    z: -1
                    backdropOffset: Qt.point(pageColumn.x + toolbarLoader.x + toolbar.x,
                                             pageColumn.y + toolbarLoader.y + toolbar.y)
                    surfaceColor: Theme.surface
                    exposureFactor: Theme.wallpaperArchiveToolbarExposure
                }
            }
        }
        ListView {
            id: conditions
            objectName: "archiveConditions"
            visible: toolbarLoader.visible && count > 0
            Layout.fillWidth: true
            Layout.topMargin: Theme.mainToolbarGroupGap
            implicitHeight: Math.max(Theme.mainViewButtonHeight, currentItem?.implicitHeight ?? 0) + Theme.mainToolbarGroupGap
            orientation: ListView.Horizontal
            boundsBehavior: Flickable.StopAtBounds
            spacing: Theme.mainToolbarGroupGap
            leftMargin: Theme.mainPaneInset
            rightMargin: Theme.mainPaneInset
            clip: true
            model: root.toolbar?.conditions ?? []
            ScrollBar.horizontal: ScrollBar {}
            delegate: Rectangle {
                id: chip
                required property var modelData
                readonly property string value: root.toolbar?.draft.slice(modelData[0], modelData[1]) ?? ""
                implicitHeight: label.implicitHeight
                height: conditions.height - Theme.mainToolbarGroupGap
                width: label.width + remove.width
                radius: Theme.controlRadius
                color: root.archiveWallpaperActive ? Theme.wallpaperArchiveListTint : Theme.operationCard
                border.color: root.archiveDividerColor
                ArchiveAction {
                    id: label
                    objectName: "editSearchCondition"
                    height: parent.height
                    width: Math.min(implicitWidth, conditions.width * 0.38)
                    clip: true
                    userData: true
                    text: chip.value
                    explanation: chip.value
                    onClicked: root.toolbar.editCondition(chip.modelData)
                }
                ArchiveAction {
                    id: remove
                    objectName: "removeSearchCondition"
                    anchors.right: parent.right
                    height: parent.height
                    width: height
                    asset: "close"
                    glyphSize: Theme.mainSearchIconSize
                    explanation: qsTrId("ui.b6f00afa6537") + " " + chip.value
                    Accessible.name: explanation
                    onClicked: root.toolbar.removeCondition(chip.modelData)
                }
            }
        }
        Rectangle {
            visible: reader.ready && !!reader.suggestedName && !root.welcomeVisible && !discovery.visible
            color: Theme.operationCard
            Layout.fillWidth: true
            implicitHeight: suggestion.implicitHeight + Theme.confirmationSectionGap
            RowLayout {
                id: suggestion
                anchors.centerIn: parent
                width: parent.width - Theme.confirmationContentInset * 2
                spacing: Theme.confirmationSectionGap
                OperationPathText {
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    fullPath: reader.suggestedName
                    text: qsTrId("inspect.suggest").arg(reader.formatLabel).arg(reader.suggestedName)
                    color: Theme.text
                    font.pixelSize: Theme.operationResultBodySize
                }
                OperationButton {
                    objectName: "correctNameOffer"
                    text: qsTrId("inspect.rename")
                    enabled: !reader.busy
                    onClicked: (root.ensureSessionDialog("correctNameWindow") as CorrectNameWindow).offer()
                }
            }
        }
        WelcomePage {
            id: welcomePage
            canDiagnose: Boolean(reader.openErrorCode) && !reader.busy
            onDiagnoseRequested: (root.ensureSessionDialog("openDiagnosticWindow") as OpenDiagnosticWindow).offer()
            visible: root.welcomeVisible
            wallpaperBackdrop: visible ? root.wallpaperBackdrop : null
            Layout.fillWidth: true
            Layout.fillHeight: true
            canOpen: reader.runtimeAvailable && !reader.browsingBusy && !root.waitingArchiveUpdate
            canCreate: reader.runtimeAvailable && !reader.browsingBusy && !root.waitingArchiveUpdate
            busy: root.waitingArchiveUpdate || (!root.closedPage && reader.browsingBusy && reader.title.length > 0)
            waitingForUpdate: root.waitingArchiveUpdate
            externalOpening: !root.closedPage && root.externalFileOpening
            openingName: root.waitingArchiveUpdate ? root.waitingArchiveName : reader.title
            message: root.closedPage || reader.browsingBusy ? "" : reader.message || AppSettings.error
            onOpenRequested: root.dispatchDesktopCommand("open")
            onRecentArchiveRequested: path => reader.requestOpenRecent(path)
            onCreateRequested: (root.ensureSessionDialog("createWindow") as CreateWindow).configure()
            onRecoveryRequested: (root.ensureSessionDialog("recoveryWindow") as RecoveryWindow).present()
            onHashRequested: (root.ensureSessionDialog("checksumWindow") as ChecksumWindow).openFor(false, false)
            onFormatsRequested: root.dispatchDesktopCommand("settingsAssociations")
            onCancelRequested: {
                if (root.waitingArchiveUpdate && root.sessionManager)
                    root.sessionManager.cancelPendingOpen(root.sessionIdentity);
                else
                    reader.cancel();
            }
            onDragEntered: urls => {
                dropSupported = reader.canOpenDroppedUrls(urls);
                dropMessage = dropSupported ? qsTrId("ui.dc3e93fbf81a") : qsTrId("ui.a3c9bc4e63f7");
            }
            onArchiveDropped: urls => {
                if (reader.openDroppedUrls(urls)) {
                    // Activate after DropArea has accepted the drag and Finder has ended it.
                    Qt.callLater(function () {
                        root.raise();
                        root.requestActivate();
                    });
                }
            }
        }
        NavigationBar {
            id: navigationBar
            page: root
            reader: reader
            visible: root.showNavigation && !root.welcomeVisible && !root.dual && !discovery.visible
            Layout.fillWidth: true
            Layout.leftMargin: Theme.mainPaneInset
            Layout.rightMargin: Theme.mainPaneInset
            Layout.topMargin: Theme.mainFileActionGap
            Layout.bottomMargin: Theme.mainFileActionGap
        }
        Item {
            id: discoverySurface
            objectName: "discoverySurface"
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitWidth: discovery.implicitWidth + 2 * Theme.mainPaneInset
            implicitHeight: discovery.implicitHeight + 2 * Theme.mainPaneInset
            visible: discovery.opened && !root.welcomeVisible && !root.dual
            DiscoveryPanel {
                id: discovery
                anchors.fill: parent
                anchors.margins: Theme.mainPaneInset
                controller: reader
                sessions: root.sessionManager
                owner: root.windowHost
                wallpaperGlass: root.archiveWallpaperActive
            }
        }
        RowLayout {
            visible: discovery.suspended && !root.welcomeVisible && !root.dual
            Layout.fillWidth: true
            Layout.leftMargin: Theme.mainPaneInset
            Layout.rightMargin: Theme.mainPaneInset
            AppButton {
                text: qsTrId("search.back")
                enabled: !reader.busy
                onClicked: discovery.resume()
            }
            Item { Layout.fillWidth: true }
            AppButton {
                text: qsTrId("tabs.closeCommand")
                onClicked: discovery.dismiss()
            }
        }
        Loader {
            id: archiveWorkspace
            // Welcome pages need no archive table or directory tree.
            active: !root.sessionClosed && !root.welcomeVisible
            objectName: "archiveWorkspace"
            visible: !root.welcomeVisible && !discovery.visible
            enabled: !root.archiveOperationVisible
            Layout.fillWidth: true
            Layout.fillHeight: true
            sourceComponent: ArchiveWorkspaceContent {}
        }
        component ArchiveWorkspaceContent: RowLayout {
            property alias fileArea: filePane
            property alias archiveTable: table
            property alias archiveGrid: grid
            property alias archiveTree: directoryTree
            property alias workspaceCompanion: companion
            spacing: 0
            Rectangle {
                id: archiveSidebar
                visible: !root.dual
                objectName: "archiveSidebar"
                Layout.preferredWidth: Math.round(Theme.sidebarWidth)
                Layout.minimumWidth: Math.round(Theme.sidebarWidth)
                Layout.maximumWidth: Math.round(Theme.sidebarWidth)
                Layout.fillHeight: true
                color: root.archiveWallpaperActive ? "transparent" : Theme.sidebar
                ArchiveGlass {
                    objectName: "archiveSidebarGlass"
                    anchors.fill: parent
                    backdropOffset: Qt.point(pageColumn.x + archiveWorkspace.x + archiveSidebar.x,
                                             pageColumn.y + archiveWorkspace.y + archiveSidebar.y)
                    surfaceColor: Theme.sidebar
                    exposureFactor: Theme.wallpaperArchiveSidebarExposure
                }
                Rectangle {
                    objectName: "archiveSidebarDivider"
                    anchors.right: parent.right
                    width: 1
                    height: parent.height
                    color: root.archiveDividerColor
                }
                ColumnLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.mainTreeOuterInset
                    anchors.rightMargin: Theme.mainTreeOuterInset
                    anchors.bottomMargin: Theme.mainContentInset
                    spacing: 0
                    Item {
                        id: archiveCard
                        Layout.fillWidth: true
                        implicitHeight: Math.max(Theme.mainArchiveCardHeight, archiveSummary.y + archiveSummary.height + Theme.mainUnits(32))
                        Text {
                            id: archiveCaption
                            x: Theme.mainUnits(8)
                            objectName: "archiveCaption"
                            y: (fileHeader.height - height) / 2
                            text: qsTrId("ui.1674a0c33f35")
                            color: root.archiveSecondaryInk
                            font.pixelSize: Theme.mainArchiveCaptionSize
                        }
                        Text {
                            id: archiveTitle
                            objectName: "sidebarArchiveName"
                            x: Theme.mainUnits(8)
                            y: archiveCaption.y + archiveCaption.height + Theme.mainUnits(7)
                            width: parent.width - Theme.mainUnits(16)
                            text: reader.title.length ? reader.title : qsTrId("ui.365d4b7cdd5c")
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            font.family: reader.title.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                            font.pixelSize: Theme.mainArchiveTitleSize
                            font.weight: Font.DemiBold
                            color: Theme.text
                        }
                        RowLayout {
                            id: archiveSummary
                            x: Theme.mainUnits(8)
                            y: archiveTitle.y + archiveTitle.height + Theme.mainUnits(8)
                            spacing: Theme.mainUnits(12)
                            Rectangle {
                                objectName: "archiveFormatBadge"
                                implicitWidth: Math.max(Theme.mainFormatBadgeMinimumWidth, formatLabel.implicitWidth + 2 * Theme.mainFormatBadgeInset)
                                implicitHeight: Math.max(Theme.mainUnits(24), Theme.mainSummarySize * 1.6)
                                radius: Theme.mainUnits(5)
                                color: Theme.selection
                                Text {
                                    id: formatLabel
                                    objectName: "archiveFormatLabel"
                                    anchors.centerIn: parent
                                    text: reader.formatLabel || "ZIP"
                                    font.family: Theme.userDataFontFamily
                                    font.pixelSize: Theme.mainSummarySize
                                    color: Theme.accentInk
                                }
                            }
                            Text {
                                text: reader.ready || root.archiveOperationVisible ? qsTrId("ui.569488175a99", Number(reader.archiveTotal)) : qsTrId("ui.7fe646004f2a")
                                font.family: reader.ready || root.archiveOperationVisible ? Theme.userDataFontFamily : Theme.uiFontFamily
                                color: root.archiveSecondaryInk
                                font.pixelSize: Theme.mainSummarySize
                            }
                        }
                        Rectangle {
                            objectName: "archiveSummaryDivider"
                            x: Theme.mainUnits(8)
                            width: parent.width - Theme.mainUnits(16)
                            y: parent.height - Theme.mainUnits(16)
                            height: 1
                            color: root.archiveDividerColor
                        }
                    }
                    Button {
                        id: allFiles
                        objectName: "directoryRoot"
                        ArchiveMoveTarget { objectName: "moveTarget-root"; anchors.fill: parent; z: 20; controller: reader; dragSource: moveDrag; directoryId: "" }
                        Layout.fillWidth: true
                        implicitHeight: Math.ceil(Math.max(Theme.treeRowMinHeight, Theme.treeBodyFontSize * Theme.fontScale * 1.6 + Theme.treeRowVerticalPadding, Theme.treeDisclosureHitMinHeight * Theme.fontScale + Theme.treeRowVerticalPadding))
                        leftPadding: Theme.mainUnits(12)
                        rightPadding: Theme.mainUnits(12)
                        enabled: reader.browserQueryAvailable
                        onClicked: reader.showRoot()
                        Accessible.name: qsTrId("ui.42ee2863b6d7")
                        background: Rectangle {
                            objectName: "directoryRootBackground"
                            radius: Theme.mainControlRadius
                            topLeftRadius: 0
                            bottomLeftRadius: 0
                            color: root.copyHighlights("") || (moveDrag.Drag.active && moveDrag.permitted && moveDrag.targetId === "" && moveDrag.feedbackOwner !== null) ? Theme.treeSelectionColor
                                : reader.location.length === 0 ? root.directorySelectionFill
                                : allFiles.hovered ? Theme.treeHoverColor : "transparent"
                            border.width: 0
                            border.color: Theme.accentIndicator
                            Rectangle {
                                visible: reader.location.length === 0
                                width: Theme.mainUnits(3)
                                height: parent.height
                                y: 0
                                radius: 2
                                color: root.archiveWallpaperActive ? Theme.accentInk : Theme.accentIndicator
                            }
                        }
                        contentItem: RowLayout {
                            spacing: Theme.treeIconLabelGap
                            UiIcon {
                                source: root.fileIcon("", true)
                                Layout.preferredWidth: Theme.treeFolderCanvas * Theme.fontScale
                                Layout.preferredHeight: Theme.treeFolderCanvas * Theme.fontScale
                                fillMode: Image.PreserveAspectFit
                            }
                            Text {
                                Layout.fillWidth: true
                                text: qsTrId("ui.42ee2863b6d7")
                                elide: Text.ElideRight
                                color: Theme.text
                                font.pixelSize: Theme.mainBodySize
                                font.bold: true
                            }
                        }
                        TapHandler {
                            acceptedButtons: Qt.RightButton
                            onTapped: function (eventPoint) {
                                root.contextDirectoryId = "";
                                root.contextDirectoryRow = -1;
                                root.contextDirectoryHasChildren = false;
                                root.contextDirectoryExpanded = true;
                                const position = allFiles.mapToItem(root.contentItem, eventPoint.position.x, eventPoint.position.y);
                                directoryMenu.popup(position.x, position.y);
                            }
                        }
                        Keys.onPressed: function (event) {
                            if (event.key === Qt.Key_Menu || event.key === Qt.Key_F10 && event.modifiers & Qt.ShiftModifier) {
                                root.contextDirectoryId = "";
                                root.contextDirectoryRow = -1;
                                root.contextDirectoryHasChildren = false;
                                root.contextDirectoryExpanded = true;
                                const position = allFiles.mapToItem(root.contentItem, 0, allFiles.height);
                                directoryMenu.popup(position.x, position.y);
                                event.accepted = true;
                            }
                        }
                    }
                    TreeView {
                        id: directoryTree
                        objectName: "directoryTree"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        model: reader.directories
                        selectionModel: ItemSelectionModel {}
                        selectionMode: TableView.SingleSelection
                        // The tree uses translation-only ancestors. Reading their X offsets
                        // keeps paint alignment current when the content scrolls or frame changes.
                        readonly property real guideSceneOriginX: {
                            let origin = 0;
                            for (let item = contentItem; item; item = item.parent)
                                origin += item.x;
                            return origin;
                        }
                        function guidePaintOffset(center: real): real {
                            const dpr = Screen.devicePixelRatio;
                            const pixelCenter = (guideSceneOriginX + center) * dpr;
                            const halfPixels = Math.max(1, Math.round(Theme.treeGuideStroke * dpr)) / 2;
                            return (Math.round(pixelCenter - halfPixels) + halfPixels - pixelCenter) / dpr;
                        }
                        function followDirectory() {
                            if (!visible || !reader.ready) return;
                            const node = reader.currentDirectoryIndex();
                            if (!node.valid) {
                                selectionModel.clear();
                                return;
                            }
                            if (rowAtIndex(node) < 0)
                                expandToIndex(node);
                            forceLayout();
                            const row = rowAtIndex(node);
                            if (row >= 0) {
                                selectionModel.setCurrentIndex(index(row, 0), ItemSelectionModel.ClearAndSelect);
                                positionViewAtRow(row, TableView.Contain);
                            }
                        }
                        onVisibleChanged: if (visible) Qt.callLater(followDirectory)
                        Component.onCompleted: Qt.callLater(followDirectory)
                        function activateCurrentDirectory() {
                            reader.navigateDirectory(reader.directories.data(selectionModel.currentIndex, Qt.UserRole));
                        }
                        Keys.onReturnPressed: activateCurrentDirectory()
                        Keys.onEnterPressed: activateCurrentDirectory()
                        Keys.onPressed: function (event) {
                            if (event.key === Qt.Key_Menu || event.key === Qt.Key_F10 && event.modifiers & Qt.ShiftModifier) {
                                const row = directoryTree.currentRow;
                                const index = directoryTree.index(row, 0);
                                if (row < 0 || !reader.ready || reader.browsingBusy)
                                    return;
                                root.contextDirectoryId = reader.directories.data(index, Qt.UserRole);
                                root.contextDirectoryRow = row;
                                root.contextDirectoryHasChildren = reader.directories.rowCount(index) > 0;
                                root.contextDirectoryExpanded = directoryTree.isExpanded(row);
                                const item = directoryTree.itemAtCell(Qt.point(0, row));
                                const position = (item || directoryTree).mapToItem(root.contentItem, 0, item ? item.height : 0);
                                directoryMenu.popup(position.x, position.y);
                                event.accepted = true;
                            }
                        }
                        enabled: reader.browserQueryAvailable
                        columnWidthProvider: function (column) {
                            let extent = width;
                            for (let row = 0; row < rows; ++row) {
                                const node = index(row, 0);
                                const depth = reader.directories.data(node, Qt.UserRole + 5);
                                const name = reader.directories.data(node, Qt.DisplayRole);
                                extent = Math.max(extent, Theme.treeContentLeftInset + depth * Theme.treeDepthIndent + Theme.treeDisclosureHitWidth * Theme.fontScale + Theme.treeFolderCanvas * Theme.fontScale + Theme.treeIconLabelGap + treeTextMetrics.advanceWidth(name) + Theme.mainTreeTrailingInset);
                            }
                            return Math.ceil(extent);
                        }
                        FontMetrics {
                            id: treeTextMetrics
                            objectName: "directoryNameMetrics"
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.mainBodySize
                        }
                        onExpanded: forceLayout()
                        onCollapsed: forceLayout()
                        onWidthChanged: forceLayout()
                        Connections {
                            target: Theme
                            function onFontScaleChanged() {
                                directoryTree.forceLayout();
                            }
                        }
                        Connections {
                            target: reader
                            function onPlaceChanged() { directoryTree.followDirectory(); }
                        }
                        ScrollBar.vertical: ScrollBar {}
                        ScrollBar.horizontal: ScrollBar {}
                        delegate: TreeViewDelegate {
                            id: directoryNode
                            required property string nodeName
                            required property string nodeId
                            required property int entryCount
                            required property string fullPath
                            required property var continuationFlags
                            required property bool lastSibling
                            required property int nodeDepth
                            property bool inReusePool: false
                            TableView.onPooled: inReusePool = true
                            TableView.onReused: inReusePool = false
                            readonly property bool hiddenCurrentBranch: reader.directoryId !== nodeId && !expanded && reader.directoryAncestors(reader.directoryId).includes(nodeId)
                            objectName: "directory-" + nodeId
                            ArchiveMoveTarget { objectName: "moveTarget-tree-" + directoryNode.nodeId; anchors.fill: parent; z: 20; controller: reader; dragSource: moveDrag; directoryId: directoryNode.nodeId }
                            implicitHeight: Math.ceil(Math.max(Theme.treeRowMinHeight, Theme.treeBodyFontSize * Theme.fontScale * 1.6 + Theme.treeRowVerticalPadding, Theme.treeDisclosureHitMinHeight * Theme.fontScale + Theme.treeRowVerticalPadding))
                            implicitWidth: directoryTree.width
                            indentation: Theme.treeDepthIndent
                            leftMargin: 0
                            leftPadding: Theme.treeContentLeftInset + nodeDepth * Theme.treeDepthIndent + Theme.treeDisclosureHitWidth * Theme.fontScale
                            topPadding: 0
                            bottomPadding: 0
                            rightPadding: Theme.mainUnits(8)
                            palette.windowText: root.archiveSecondaryInk
                            indicator: ToolButton {
                                id: directoryDisclosure
                                objectName: "directoryDisclosure-" + directoryNode.nodeId
                                x: Theme.treeContentLeftInset + directoryNode.nodeDepth * Theme.treeDepthIndent
                                y: (directoryNode.height - height) / 2
                                width: Theme.treeDisclosureHitWidth * Theme.fontScale
                                height: Theme.treeDisclosureHitMinHeight * Theme.fontScale
                                padding: (Theme.treeDisclosureHitWidth - Theme.treeDisclosureGlyphCanvas) / 2 * Theme.fontScale
                                visible: directoryNode.hasChildren
                                Accessible.name: directoryNode.expanded ? qsTrId("ui.47c91fadcc3e") : qsTrId("ui.a49f5287fc9e")
                                contentItem: UiIcon {
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + (directoryNode.expanded ? "chevron-down.png" : "chevron-right.png")
                                    fillMode: Image.PreserveAspectFit
                                }
                                background: Rectangle {
                                    radius: Theme.mainUnits(4)
                                    color: directoryDisclosure.down ? Theme.controlPressed : directoryDisclosure.hovered ? Theme.controlHover : "transparent"
                                }
                                onClicked: {
                                    const index = directoryTree.index(directoryNode.row, 0);
                                    directoryTree.toggleExpanded(directoryNode.row);
                                    directoryTree.selectionModel.setCurrentIndex(index, ItemSelectionModel.NoUpdate);
                                    directoryTree.forceActiveFocus(Qt.MouseFocusReason);
                                }
                            }
                            onClicked: reader.navigateDirectory(nodeId)
                            Keys.onReturnPressed: reader.navigateDirectory(nodeId)
                            Keys.onEnterPressed: reader.navigateDirectory(nodeId)
                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: function (eventPoint) {
                                    root.contextDirectoryId = directoryNode.nodeId;
                                    root.contextDirectoryRow = directoryNode.row;
                                    root.contextDirectoryHasChildren = directoryNode.hasChildren;
                                    root.contextDirectoryExpanded = directoryNode.expanded;
                                    const position = directoryNode.mapToItem(root.contentItem, eventPoint.position.x, eventPoint.position.y);
                                    directoryMenu.popup(position.x, position.y);
                                }
                            }
                            Accessible.name: nodeName + qsTrId("ui.81d50cef7f67", Number(entryCount))
                            Accessible.description: directoryNode.fullPath
                            background: Rectangle {
                                id: directoryBackground
                                objectName: "directoryBackground-" + directoryNode.nodeId
                                readonly property real rowOffset: x + directoryNode.x
                                radius: Theme.mainControlRadius
                                topLeftRadius: 0
                                bottomLeftRadius: 0
                                color: root.copyHighlights(directoryNode.nodeId) || (moveDrag.Drag.active && moveDrag.permitted && moveDrag.targetId === directoryNode.nodeId) ? Theme.treeSelectionColor
                                    : reader.directoryId === directoryNode.nodeId ? root.directorySelectionFill
                                    : directoryNode.hovered ? Theme.treeHoverColor : "transparent"
                                border.width: 0
                                border.color: Theme.accentIndicator
                                Rectangle {
                                    visible: reader.directoryId === directoryNode.nodeId
                                    x: directoryTree.contentX
                                    width: Theme.mainUnits(3)
                                    height: parent.height
                                    y: 0
                                    radius: 2
                                    color: root.archiveWallpaperActive ? Theme.accentInk : Theme.accentIndicator
                                }
                                Repeater {
                                    model: directoryNode.continuationFlags
                                    DirectoryGuide {
                                        guideTree: directoryTree
                                        required property bool modelData
                                        required property int index
                                        visible: modelData
                                        level: index
                                        rowOffset: directoryBackground.rowOffset
                                        height: directoryNode.height
                                    }
                                }
                                DirectoryGuide {
                                    guideTree: directoryTree
                                    objectName: "directoryParentGuide-" + directoryNode.nodeId
                                    visible: directoryNode.nodeDepth > 0
                                    level: directoryNode.nodeDepth - 1
                                    rowOffset: directoryBackground.rowOffset
                                    height: directoryNode.lastSibling ? directoryNode.height / 2 : directoryNode.height
                                    Rectangle {
                                        y: directoryNode.lastSibling ? parent.height : directoryNode.height / 2
                                        width: Theme.mainUnits(10)
                                        height: Theme.treeGuideStroke
                                        color: Theme.treeGuideColor
                                    }
                                }
                            }
                            contentItem: RowLayout {
                                spacing: Theme.mainUnits(8)
                                UiIcon {
                                    objectName: "directoryFolder-" + directoryNode.nodeId
                                    source: root.fileIcon("", true)
                                    Layout.preferredWidth: Theme.treeFolderCanvas * Theme.fontScale
                                    Layout.preferredHeight: Theme.treeFolderCanvas * Theme.fontScale
                                    fillMode: Image.PreserveAspectFit
                                }
                                Text {
                                    objectName: "directoryNodeName"
                                    Layout.fillWidth: true
                                    Layout.rightMargin: directoryNode.hiddenCurrentBranch ? Theme.treeBranchMarkerCanvas : 0
                                    text: directoryNode.nodeName
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    color: Theme.text
                                    font.family: Theme.userDataFontFamily
                                    font.pixelSize: Theme.mainBodySize
                                }
                            }
                            Item {
                                objectName: "directoryBranchMarker-" + directoryNode.nodeId
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                width: Theme.treeBranchMarkerCanvas
                                height: width
                                visible: directoryNode.hiddenCurrentBranch
                                UiIcon {
                                    visible: !Theme.activeAccent
                                    anchors.fill: parent
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "tree-active-branch.png"
                                }
                                Rectangle {
                                    visible: !!Theme.activeAccent
                                    anchors.centerIn: parent
                                    width: Theme.treeBranchMarkerVisibleDiameter
                                    height: width
                                    radius: width / 2
                                    color: Theme.treeBranchDotColor
                                }
                            }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: reader.navigationLimited
                        text: qsTrId("ui.a2bec6b91db6")
                        wrapMode: Text.Wrap
                        color: root.archiveSecondaryInk
                        font.pixelSize: Theme.mainSecondarySize
                    }
                }
            }
            ColumnLayout {
                id: filePane
                visible: !root.dual
                Layout.minimumWidth: 0
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 0
                PaneHeader {
                    id: fileHeader
                    rightInset: root.inspectorVisible ? Theme.mainPaneInset : Theme.mainInspectorRightInset
                    actionInset: fileActions.width + Theme.mainFileActionGap
                    objectName: "filePaneHeader"
                    Layout.fillWidth: true
                    Item {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumWidth: 0
                        FolderAddress {
                            id: folderField
                            objectName: "archiveAddressEditor"
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            height: Math.min(parent.height, implicitHeight)
                            model: reader
                            folder: reader.location
                            navigate: path => reader.browseFolder(path)
                            onFinished: root.entryView?.forceActiveFocus()
                        }
                        Shortcut {
                            sequence: "Ctrl+L"
                            enabled: filePane.visible && reader.browserQueryAvailable && !discovery.visible
                            onActivated: folderField.editPath()
                        }
                        Breadcrumb {
                            id: crumbs
                            anchors.fill: parent
                            visible: !folderField.visible
                            onEditRequested: folderField.editPath()
                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: point => folderField.showChoices(crumbs, point.position.x, point.position.y)
                            }
                            secondaryInk: root.archiveSecondaryInk
                            available: reader.browserQueryAvailable
                            entries: reader.title.length ? [
                                ...(reader.canReturnToResults ? [{
                                    id: "results",
                                    label: qsTrId("search.back"),
                                    userData: false,
                                    current: false
                                }] : []),
                                ...reader.parentBreadcrumbs,
                                {
                                    id: "",
                                    label: reader.title,
                                    current: reader.parentBreadcrumbs.length > 0 && !reader.breadcrumbs.length
                                },
                                ...(reader.breadcrumbs.length || reader.parentBreadcrumbs.length ? reader.breadcrumbs : [
                                        {
                                            id: "",
                                            label: qsTrId("ui.42ee2863b6d7"),
                                            userData: false,
                                            current: true
                                        }
                                    ])] : [
                                {
                                    id: "",
                                    label: qsTrId("ui.989ea71171f9"),
                                    userData: false,
                                    current: true
                                }
                            ]
                            onActivated: function (nodeId) {
                                if (nodeId === "results")
                                    reader.returnToResults();
                                else if (nodeId.length)
                                    reader.navigateDirectory(nodeId);
                                else
                                    reader.showRoot();
                            }
                        }
                    }
                    Row {
                        id: fileActions
                        objectName: "filePaneActions"
                        parent: fileHeader
                        anchors.right: parent.right
                        anchors.rightMargin: fileHeader.rightInset
                        anchors.verticalCenter: parent.verticalCenter
                        width: implicitWidth
                        height: Theme.mainIconButtonSize
                        spacing: Theme.mainFileActionGap
                        Text {
                            height: Theme.mainIconButtonSize
                            verticalAlignment: Text.AlignVCenter
                            text: reader.ready || root.archiveOperationVisible ? qsTrId("ui.569488175a99", Number(reader.total)) : ""
                            font.family: Theme.userDataFontFamily
                            color: root.archiveSecondaryInk
                            font.pixelSize: Theme.mainSummarySize
                        }
                        ArchiveAction {
                            id: viewButton
                            width: Theme.mainIconButtonSize
                            height: Theme.mainIconButtonSize
                            objectName: "browserViewMenuButton"
                            Layout.minimumWidth: Theme.mainIconButtonSize
                            Layout.preferredWidth: Theme.mainIconButtonSize
                            Layout.maximumWidth: Theme.mainIconButtonSize
                            Layout.minimumHeight: Theme.mainIconButtonSize
                            Layout.preferredHeight: Theme.mainIconButtonSize
                            Layout.maximumHeight: Theme.mainIconButtonSize
                            Layout.alignment: Qt.AlignVCenter
                            asset: root.viewMode === "list" ? "view-list-selected" : "view-list"
                            leftPadding: Theme.mainUnits(8)
                            rightPadding: Theme.mainUnits(8)
                            selected: root.viewMode === "list"
                            Accessible.name: qsTrId("ui.d56220435194")
                            explanation: Accessible.name
                            onClicked: root.viewMode = "list"
                            TapHandler {
                                acceptedButtons: Qt.RightButton
                                onTapped: viewMenu.popup(viewButton, 0, viewButton.height + Theme.mainPopupGap)
                            }
                        }
                        ArchiveAction {
                            objectName: "browserGridButton"
                            width: Theme.mainIconButtonSize
                            height: Theme.mainIconButtonSize
                            Layout.minimumWidth: Theme.mainIconButtonSize
                            Layout.preferredWidth: Theme.mainIconButtonSize
                            Layout.maximumWidth: Theme.mainIconButtonSize
                            Layout.minimumHeight: Theme.mainIconButtonSize
                            Layout.preferredHeight: Theme.mainIconButtonSize
                            Layout.maximumHeight: Theme.mainIconButtonSize
                            Layout.alignment: Qt.AlignVCenter
                            asset: root.viewMode === "grid" ? "view-grid-selected" : "view-grid"
                            leftPadding: Theme.mainUnits(5)
                            rightPadding: Theme.mainUnits(5)
                            selected: root.viewMode === "grid"
                            Accessible.name: qsTrId("ui.a35441db5cd1")
                            explanation: Accessible.name
                            onClicked: root.viewMode = "grid"
                        }
                        DualPaneButton {
                            objectName: "browserDualButton"
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: Theme.mainIconButtonSize
                            Layout.preferredHeight: Theme.mainIconButtonSize
                            selected: root.dualRequested
                            onClicked: root.manage(10)
                        }
                        ArchiveAction {
                            objectName: "browserSortMenuButton"
                            width: Theme.mainIconButtonSize
                            height: Theme.mainIconButtonSize
                            Layout.minimumWidth: Theme.mainIconButtonSize
                            Layout.preferredWidth: Theme.mainIconButtonSize
                            Layout.maximumWidth: Theme.mainIconButtonSize
                            Layout.minimumHeight: Theme.mainIconButtonSize
                            Layout.preferredHeight: Theme.mainIconButtonSize
                            Layout.maximumHeight: Theme.mainIconButtonSize
                            Layout.alignment: Qt.AlignVCenter
                            asset: "sort"
                            leftPadding: 2
                            rightPadding: 2
                            glyphSize: Theme.mainUnits(28)
                            Accessible.name: qsTrId("ui.1ce6b1d7c95c")
                            explanation: Accessible.name
                            enabled: reader.browserQueryAvailable
                            onClicked: {
                                const p = mapToItem(root.contentItem, width, height);
                                sortMenu.popup(root.contentItem, p.x - sortMenu.width, p.y + Theme.mainPopupGap);
                            }
                        }
                        ArchiveAction {
                            objectName: "inspectorToggle"
                            width: Theme.mainIconButtonSize
                            height: Theme.mainIconButtonSize
                            visible: !root.inspectorVisible
                            asset: "panel"
                            Accessible.name: qsTrId("ui.749ca86aef0e")
                            explanation: Accessible.name
                            onClicked: root.toggleInspector()
                        }
                    }
                }
                Rectangle {
                    id: tableHeader
                    objectName: "fileTableHeader"
                    visible: root.viewMode === "list"
                    Layout.fillWidth: true
                    implicitHeight: Math.round(Math.max(Theme.mainTableHeaderHeight, Theme.mainHeaderSize * 1.6 + Theme.mainUnits(12)))
                    color: root.archiveWallpaperActive ? "transparent" : Theme.canvas
                    clip: true
                    ArchiveGlass {
                        objectName: "archiveTableHeaderGlass"
                        anchors.fill: parent
                        backdropOffset: Qt.point(pageColumn.x + archiveWorkspace.x + filePane.x + tableHeader.x,
                                                 pageColumn.y + archiveWorkspace.y + filePane.y + tableHeader.y)
                        surfaceColor: Theme.canvas
                        exposureFactor: Theme.wallpaperArchiveTableHeaderExposure
                    }
                    Row {
                        x: -table.contentX
                        Repeater {
                            model: BrowserLayout.order.map(i => [qsTrId("ui.d44e9b3d3b31"), qsTrId("ui.301a69c74dfc"), qsTrId("ui.2582e6a2c9e2"), qsTrId("ui.ba40014ff496"), qsTrId("ui.2cbced881b2d")][i])
                            Text {
                                id: columnHeader
                                required property string modelData
                                required property int index
                                readonly property int field: BrowserLayout.order[index]
                                visible: !BrowserLayout.hidden.includes(field)
                                clip: true
                                width: table.columnSize(field)
                                height: parent && parent.parent ? parent.parent.height : 0
                                readonly property bool sorted: reader.sortOrder > 0 && (reader.sortOrder < 9 ? Math.floor((reader.sortOrder - 1) / 2) : Math.floor((reader.sortOrder - 3) / 2)) === field
                                readonly property bool rightAligned: field === 1 || field === 2
                                readonly property real displayedTextWidth: Math.min(contentWidth, Math.max(0, width - leftPadding - rightPadding))
                                leftPadding: Math.max(table.columnLeftInset(field, true), sorted && rightAligned ? sortIndicator.implicitWidth + Theme.mainSortIndicatorGap + Theme.mainUnits(4) : 0)
                                rightPadding: Math.max(table.columnRightInset(field), sorted && !rightAligned ? sortIndicator.implicitWidth + Theme.mainSortIndicatorGap + Theme.mainUnits(4) : 0)
                                horizontalAlignment: rightAligned ? Text.AlignRight : Text.AlignLeft
                                verticalAlignment: Text.AlignVCenter
                                objectName: "sort-column-" + field
                                text: modelData
                                elide: Text.ElideRight
                                color: Theme.text
                                font.pixelSize: Theme.mainHeaderSize
                                activeFocusOnTab: true
                                enabled: reader.browserQueryAvailable
                                Accessible.role: Accessible.Button
                                Accessible.name: modelData + (reader.sortOrder === (field < 3 ? field * 2 + 1 : field * 2 + 3) ? qsTrId("ui.e5a9c120c1e7") : reader.sortOrder === (field < 3 ? field * 2 + 2 : field * 2 + 4) ? qsTrId("ui.8abeaa2c751b") : "")
                                Accessible.onPressAction: if (reader.browserQueryAvailable)
                                    reader.sortByColumn(field)
                                Keys.onReturnPressed: if (reader.browserQueryAvailable)
                                    reader.sortByColumn(field)
                                Keys.onEnterPressed: if (reader.browserQueryAvailable)
                                    reader.sortByColumn(field)
                                Keys.onSpacePressed: if (reader.browserQueryAvailable)
                                    reader.sortByColumn(field)
                                TapHandler {
                                    enabled: reader.browserQueryAvailable
                                    onTapped: eventPoint => {
                                        if (eventPoint.position.x < columnHeader.width - Theme.mainColumnResizeHitWidth)
                                            reader.sortByColumn(columnHeader.field);
                                    }
                                }
                                TapHandler {
                                    acceptedButtons: Qt.RightButton
                                    enabled: reader.browserQueryAvailable
                                    onTapped: function (eventPoint) {
                                        const position = columnHeader.mapToItem(root.contentItem, eventPoint.position.x, eventPoint.position.y);
                                        sortMenu.popup(position.x, position.y);
                                    }
                                }
                                Rectangle {
                                    anchors.fill: parent
                                    color: "transparent"
                                    border.width: 0
                                    border.color: Theme.accent
                                }
                                UiIcon {
                                    id: sortIndicator
                                    objectName: "sort-indicator-" + columnHeader.field
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: columnHeader.rightAligned
                                        ? columnHeader.width - columnHeader.rightPadding - columnHeader.displayedTextWidth - width - Theme.mainSortIndicatorGap
                                        : columnHeader.leftPadding + columnHeader.displayedTextWidth + Theme.mainSortIndicatorGap
                                    implicitWidth: Theme.mainHeaderSize
                                    implicitHeight: implicitWidth
                                    visible: columnHeader.sorted
                                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "sort-ascending.png"
                                    rotation: reader.sortOrder % 2 === 1 ? 0 : 180
                                }
                                Rectangle {
                                    objectName: "archiveColumnDivider-" + columnHeader.field
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: 1
                                    height: Theme.mainUnits(22)
                                    visible: columnHeader.field !== BrowserLayout.shown[BrowserLayout.shown.length - 1]
                                    color: root.archiveDividerColor
                                }
                                MouseArea {
                                    id: resizeHandle
                                    objectName: "column-resize-" + columnHeader.field
                                    x: parent.width - width
                                    width: Theme.mainColumnResizeHitWidth
                                    height: parent.height
                                    z: 3
                                    cursorShape: Qt.SplitHCursor
                                    acceptedButtons: Qt.LeftButton
                                    preventStealing: true
                                    property real originX: 0
                                    property real originWidth: 0
                                    property bool resetting: false
                                    onPressed: mouse => {
                                        resetting = false;
                                        originX = mapToItem(root, mouse.x, mouse.y).x;
                                        originWidth = table.columnSize(columnHeader.field);
                                    }
                                    onPositionChanged: mouse => {
                                        if (!pressed || resetting)
                                            return;
                                        const width = originWidth + mapToItem(root, mouse.x, mouse.y).x - originX;
                                        BrowserLayout.resizeColumn(columnHeader.field, Math.max(table.minimumColumnWidth(columnHeader.field), width) / Math.max(1, Theme.fontScale));
                                    }
                                    onReleased: BrowserLayout.persist()
                                    onDoubleClicked: {
                                        resetting = true;
                                        BrowserLayout.resetColumn(columnHeader.field);
                                    }
                                }
                                DragHandler {
                                    id: reorderColumn
                                    target: null
                                    xAxis.enabled: true
                                    yAxis.enabled: false
                                    enabled: !resizeHandle.pressed
                                    onActiveChanged: {
                                        if (active || !columnHeader.parent) return;
                                        const x = columnHeader.x + centroid.position.x;
                                        let left = 0;
                                        for (const id of BrowserLayout.shown) {
                                            left += table.columnSize(id);
                                            if (x <= left) { BrowserLayout.move(columnHeader.field, id); return; }
                                        }
                                        BrowserLayout.move(columnHeader.field, BrowserLayout.shown[BrowserLayout.shown.length - 1]);
                                    }
                                }
                                Rectangle {
                                    anchors.fill: parent
                                    color: Theme.accent
                                    opacity: reorderColumn.active ? 0.16 : 0
                                }
                                SelectionCheck {
                                    objectName: "selectPage"
                                    visible: columnHeader.field === 0
                                    x: Theme.mainCheckboxInset
                                    anchors.verticalCenter: parent.verticalCenter
                                    enabled: reader.ready && !reader.browsingBusy && reader.entries.rowCount() > 0
                                    checkState: reader.selectedCount === 0 ? Qt.Unchecked : reader.selectedCount === reader.entries.rowCount() ? Qt.Checked : Qt.PartiallyChecked
                                    nextCheckState: () => checkState === Qt.Checked ? Qt.Unchecked : Qt.Checked
                                    Accessible.name: qsTrId("ui.6f0c67b2ca91")
                                    onClicked: reader.selectAll(checkState === Qt.Checked)
                                }
                            }
                        }
                    }
                }
                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Rectangle {
                        objectName: "archiveListGlassTint"
                        anchors.fill: parent
                        visible: root.archiveWallpaperActive
                        color: Theme.wallpaperArchiveListTint
                    }
                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.RightButton
                        onClicked: function (mouse) {
                            const point = mapToItem(root.contentItem, mouse.x, mouse.y);
                            emptyMenu.popup(point.x, point.y);
                        }
                    }
                    DropArea {
                        id: archiveDrop
                        readonly property bool copyTargetArea: true
                        objectName: "archiveAddDropArea"
                        anchors.fill: parent
                        z: 20
                        property bool permitted: false
                        property bool observing: false
                        keys: ["text/uri-list"]
                        onExited: observing = false
                        onEntered: drag => {
                            observing = drag.hasUrls && !drag.formats.includes("application/x-xdzip-export");
                            permitted = drag.hasUrls && !drag.formats.includes("application/x-xdzip-export") && reader.canAddDroppedUrls(drag.urls);
                            if (observing) drag.accept(permitted ? Qt.CopyAction : Qt.IgnoreAction);
                            else drag.accepted = false;
                        }
                        onPositionChanged: drag => {
                            permitted = observing && reader.canAddDroppedUrls(drag.urls);
                            drag.accept(permitted ? Qt.CopyAction : Qt.IgnoreAction);
                        }
                        onDropped: drop => {
                            observing = false;
                            if (permitted && drop.hasUrls && reader.canAddDroppedUrls(drop.urls)) {
                                drop.accept(Qt.CopyAction);
                                reader.addDroppedUrls(drop.urls);
                            } else drop.accepted = false;
                        }
                        Rectangle {
                            anchors.fill: parent
                            visible: root.incomingCopy !== null && !root.incomingCopy.folder && !root.incomingCopy.tab
                            color: "transparent"
                            border.width: 2
                            border.color: Theme.accent
                        }
                        Rectangle {
                            anchors.fill: parent
                            objectName: "archiveAddDropFeedback"
                            visible: archiveDrop.containsDrag && archiveDrop.observing
                            color: Theme.selection
                            opacity: 0.9
                            border.width: 2
                            border.color: Theme.accent
                            Text { anchors.centerIn: parent; text: archiveDrop.permitted || !reader.canUpdateArchive ? reader.addDropMessage : qsTrId("update.invalidDrop"); font.pixelSize: Theme.mainBodySize; color: Theme.text; wrapMode: Text.Wrap; width: parent.width - Theme.mainGridInset * 2; horizontalAlignment: Text.AlignHCenter }
                        }
                    }
                    EntryNameInput {
                        id: nameInput
                        objectName: "entryTypeAhead"
                        property string prefix: ""
                        function resetSeek() {
                            prefix = "";
                            reader.stopSeeking();
                        }
                        onCommitted: part => {
                            const cycle = prefix.length > 0 && part.toLowerCase() === prefix.toLowerCase();
                            const after = cycle || prefix.length === 0;
                            if (!cycle) prefix = (prefix + part).slice(0, 512);
                            reader.seekName(prefix, Math.max(0, root.cursorRow + (after ? 1 : 0)));
                            seekTimeout.restart();
                        }
                    }
                    Timer { id: seekTimeout; interval: 950; onTriggered: nameInput.prefix = "" }
                    Connections { target: reader; function onPlaceChanged() { nameInput.resetSeek(); } }
                    TableView {
                        id: table
                        Component.onCompleted: nameInput.attach(table)
                        onActiveFocusChanged: if (!activeFocus) nameInput.resetSeek()
                        onContentYChanged: if (visible) reader.trackScroll(contentY - originY)
                        objectName: "archiveTable"
                        visible: root.viewMode === "list"
                        anchors.fill: parent
                        clip: true
                        property int hoveredRow: -1
                        HoverHandler {
                            enabled: root.viewMode === "list"
                            onPointChanged: table.hoveredRow = table.cellAtPosition(point.position, true).y
                            onHoveredChanged: if (!hovered)
                                table.hoveredRow = -1
                        }
                        model: reader.entries
                        TextMetrics { id: originalSizeHeading; font.pixelSize: Theme.mainHeaderSize; text: qsTrId("ui.301a69c74dfc") }
                        TextMetrics { id: packedSizeHeading; font.pixelSize: Theme.mainHeaderSize; text: qsTrId("ui.2582e6a2c9e2") }
                        function columnSize(column: int): real {
                            const scale = Math.max(1, Theme.fontScale);
                            const arrowSpace = Theme.mainHeaderSize + Theme.mainSortIndicatorGap + Theme.mainUnits(4);
                            const other = [
                                Math.max(Theme.mainOriginalColumnWidth * scale, Math.ceil(originalSizeHeading.advanceWidth + arrowSpace + Theme.mainOriginalColumnInset)),
                                Math.max(Theme.mainPackedColumnWidth * scale, Math.ceil(packedSizeHeading.advanceWidth + arrowSpace + Theme.mainPackedColumnInset)),
                                Theme.mainTypeColumnWidth * scale, Theme.mainDateColumnWidth * scale
                            ];
                            if (BrowserLayout.hidden.includes(column)) return 0;
                            const custom = BrowserLayout.columnWidths;
                            if (custom[column] > 0)
                                return Math.round(Math.max(minimumColumnWidth(column), custom[column] * scale));
                            return Math.round(column === 0 ? Math.max(Theme.mainUnits(250), width - other.reduce((sum, value, index) => sum + (BrowserLayout.hidden.includes(index + 1) ? 0 : Math.round(custom[index + 1] > 0 ? Math.max(minimumColumnWidth(index + 1), custom[index + 1] * scale) : value)), 0)) : other[column - 1]);
                        }
                        function minimumColumnWidth(column: int): real {
                            return (column === 0 ? Theme.mainNameColumnMinimumWidth : Theme.mainColumnMinimumWidth) * Math.max(1, Theme.fontScale);
                        }
                        function columnLeftInset(column, header) {
                            return column === 0 ? (header ? Theme.mainNameHeaderInset : Theme.mainNameTextInset) : column === 3 ? Theme.mainTypeColumnInset : column === 4 ? Theme.mainDateColumnInset : 0;
                        }
                        function columnRightInset(column) {
                            return column === 1 ? Theme.mainOriginalColumnInset : column === 2 ? Theme.mainPackedColumnInset : 0;
                        }
                        columnWidthProvider: column => table.columnSize(BrowserLayout.order[column])
                        onWidthChanged: forceLayout()
                        readonly property real densityFactor: AppSettings.density === "compact" ? Theme.settingsCompactListFactor : 1
                        readonly property real scaledRowHeight: Math.ceil(Math.max(Theme.mainFileRowHeight * densityFactor,
                                                                                 Theme.mainTableSize * 1.6 + Theme.mainUnits(16) * densityFactor))
                        onScaledRowHeightChanged: forceLayout()
                        Connections {
                            target: Theme
                            function onFontScaleChanged() {
                                table.forceLayout();
                            }
                        }
                        Connections {
                            target: BrowserLayout
                            function onShownChanged() { table.forceLayout(); table.contentX = 0; }
                            function onColumnWidthsChanged() {
                                table.forceLayout();
                            }
                        }
                        rowHeightProvider: () => table.scaledRowHeight
                        ScrollBar.vertical: ScrollBar {}
                        ScrollBar.horizontal: ScrollBar {
                            policy: table.contentWidth > table.width ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff
                        }
                        delegate: Rectangle {
                            id: cell
                            Component.onCompleted: nameInput.attach(cell)
                            onActiveFocusChanged: if (activeFocus) root.cursorRow = row
                            required property string display
                            required property int row
                            required property int column
                            required property var cellValues
                            readonly property int field: BrowserLayout.order[column]
                            readonly property string value: cellValues ? cellValues[field] || "" : display
                            required property bool isDirectory
                            required property bool chosen
                            required property string entryId
                            required property bool canNavigate
                            required property bool canSelect
                            required property string entryStatus
                            required property bool attention
                            readonly property bool transferTarget: isDirectory && (root.copyHighlights(cellMoveTarget.directoryId) ||
                                (moveDrag.Drag.active && moveDrag.permitted && moveDrag.targetId === cellMoveTarget.directoryId))
                            objectName: "entry-" + row + "-" + field
                            ArchiveMoveTarget { id: cellMoveTarget; objectName: "moveTarget-list-" + cell.row + "-" + cell.field; anchors.fill: parent; z: 20; enabled: cell.isDirectory && cell.canNavigate; controller: reader; dragSource: moveDrag; directoryId: reader.directoryForRow(cell.row) }
                            Accessible.name: cell.value
                            Accessible.description: entryStatus
                            implicitWidth: Theme.mainUnits(100)
                            implicitHeight: table.scaledRowHeight
                            color: root.archiveWallpaperActive ? "transparent" : Theme.surface
                            Rectangle {
                                objectName: "entryBand-" + cell.row + "-" + cell.field
                                anchors.fill: parent
                                anchors.leftMargin: cell.field === BrowserLayout.shown[0] ? Theme.mainEntryBandSideInset : 0
                                anchors.rightMargin: cell.field === BrowserLayout.shown[BrowserLayout.shown.length - 1] ? Theme.mainEntryBandSideInset : 0
                                anchors.topMargin: Theme.mainEntryBandTopInset
                                anchors.bottomMargin: Theme.mainEntryBandBottomInset
                                color: {
                                    if (cell.transferTarget) return Theme.selection;
                                    if (cell.chosen) return root.fileSelectionFill;
                                    if (table.hoveredRow === cell.row)
                                        return root.archiveWallpaperActive ? Theme.wallpaperArchiveHighlight(Theme.controlHover) : Theme.controlHover;
                                    return root.archiveWallpaperActive ? "transparent" : Theme.surface;
                                }
                                Rectangle {
                                    objectName: "entrySelectionMark-" + cell.row + "-" + cell.field
                                    visible: root.archiveWallpaperActive && cell.chosen && !cell.transferTarget
                                        && cell.field === BrowserLayout.shown[0]
                                    width: Theme.mainEntrySelectionMarkWidth
                                    height: parent.height
                                    color: Theme.accentInk
                                }
                            }
                            ArchiveEntryPointer {
                                id: cellPointer
                                anchors.fill: parent
                                enabled: reader.runtimeAvailable && !reader.browsingBusy
                                onTransferStartedAt: point => root.beginTransfer(cellPointer, cell.row, point)
                                onTransferMovedTo: point => root.continueTransfer(cellPointer, point)
                                onTransferReleased: root.finishTransfer()
                                onTransferCancelled: root.deferCancelledTransfer()
                                onContextRequested: point => root.entryMenuAt(cell, cell.row, point.x, point.y)
                                onSelectionRequested: modifiers => {
                                    root.selectWithModifiers(cell.row, modifiers);
                                    cell.forceActiveFocus(Qt.MouseFocusReason);
                                }
                                onActivationRequested: reader.enterDirectory(cell.row)
                            }
                            Keys.onPressed: function (event) {
                                if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
                                    root.entryMenuAt(cell, cell.row, 0, cell.height);
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Backspace) {
                                    reader.navigateUp();
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                    reader.enterDirectory(cell.row);
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Space) {
                                    reader.selectRow(cell.row);
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                                    const next = Math.max(0, Math.min(table.rows - 1, cell.row + (event.key === Qt.Key_Up ? -1 : 1)));
                                    root.focusEntry(next, true);
                                    if (event.modifiers & Qt.ShiftModifier) reader.selectRangeTo(next);
                                    event.accepted = true;
                                }
                            }
                            Rectangle {
                                objectName: "entrySeparator-" + cell.row + "-" + cell.field
                                anchors.bottom: parent.bottom
                                width: parent.width
                                height: Theme.mainEntrySeparatorHeight
                                color: Theme.border
                                opacity: root.archiveWallpaperActive ? Theme.wallpaperGlassDividerOpacity : 0.45
                            }
                            Text {
                                id: fileNameLabel
                                objectName: cell.field === 0 ? "entryName-" + cell.row : ""
                                anchors.fill: parent
                                anchors.leftMargin: table.columnLeftInset(cell.field, false)
                                anchors.rightMargin: cell.field === 0 && cell.attention ? Theme.mainUnits(24) : table.columnRightInset(cell.field)
                                text: cell.field === 1 || cell.field === 2 ? (cell.isDirectory ? "" : root.formatSize(cell.value)) : cell.value
                                font.family: Theme.userDataFontFamily
                                horizontalAlignment: cell.field === 1 || cell.field === 2 ? Text.AlignRight : Text.AlignLeft
                                textFormat: Text.PlainText
                                verticalAlignment: Text.AlignVCenter
                                elide: cell.field !== 0 ? Text.ElideRight : cell.isDirectory ? Text.ElideMiddle : Text.ElideLeft
                                font.pixelSize: Theme.mainTableSize
                                color: Theme.text
                            }
                            // Only the name column has interactive decorations. Follow field
                            // changes when the table reorders or reuses a delegate.
                            Loader {
                                active: cell.field === 0
                                anchors.fill: parent
                                sourceComponent: Item {
                                    CommandTooltip {
                                        parent: cell
                                        userData: true
                                        requested: fileNameLabel.truncated && hover.hovered
                                        text: cell.value
                                    }
                                    HoverHandler {
                                        id: hover
                                        parent: cell
                                    }
                                    SelectionCheck {
                                        id: entryCheck
                                        objectName: "entrySelection"
                                        Keys.onReturnPressed: reader.enterDirectory(cell.row)
                                        anchors.left: parent.left
                                        anchors.leftMargin: Theme.mainCheckboxInset
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.alignWhenCentered: false
                                        checked: cell.chosen
                                        enabled: cell.canSelect && reader.runtimeAvailable && !reader.browsingBusy
                                        Accessible.name: cell.value
                                        onClicked: reader.selectRow(cell.row)
                                    }
                                    UiIcon {
                                        objectName: "entryIcon"
                                        anchors.left: parent.left
                                        anchors.leftMargin: Theme.mainNameIconInset
                                        anchors.verticalCenter: parent.verticalCenter
                                        anchors.alignWhenCentered: false
                                        width: root.entryIconSize
                                        height: root.entryIconSize
                                        source: root.fileIcon(cell.value, cell.isDirectory)
                                        fillMode: Image.PreserveAspectFit
                                    }
                                    Text {
                                        anchors.right: parent.right
                                        anchors.rightMargin: Theme.mainUnits(8)
                                        anchors.verticalCenter: parent.verticalCenter
                                        visible: cell.attention
                                        text: "!"
                                        font.pixelSize: Theme.mainTableSize
                                        font.bold: true
                                        color: Theme.menuDanger
                                        Accessible.name: cell.entryStatus
                                    }
                                    CommandTooltip {
                                        parent: cell
                                        objectName: "entryTooltip-" + cell.row + "-" + cell.field
                                        requested: hover.hovered && !cellPointer.pressed
                                        suppressed: root.archiveTransferActive
                                        text: cell.value + "\n" + cell.entryStatus
                                        userData: true
                                        deferMeasurement: true
                                    }
                                }
                            }
                        }
                    }
                    GridView {
                        id: grid
                        Component.onCompleted: nameInput.attach(grid)
                        onActiveFocusChanged: if (!activeFocus) nameInput.resetSeek()
                        onContentYChanged: if (visible) reader.trackScroll(contentY - originY)
                        objectName: "archiveGrid"
                        anchors.fill: parent
                        anchors.leftMargin: Theme.mainGridInset
                        anchors.rightMargin: Theme.mainGridInset
                        anchors.topMargin: Theme.mainUnits(8)
                        visible: root.viewMode === "grid"
                        model: root.viewMode === "grid" ? reader.entries : null
                        clip: true
                        // Keep delegates in sync with the current directory. Asynchronous buffer
                        // requests can outlive the old row range on an immediate return.
                        cacheBuffer: 0
                        cellWidth: Math.max(Theme.mainGridCellWidth, Theme.mainBodySize * 10 + Theme.mainUnits(16))
                        cellHeight: Math.max(Theme.mainGridCellHeight, Theme.mainBodySize * 3 + Theme.mainGridIconSize * Theme.fontScale + Theme.mainUnits(32))
                        ScrollBar.vertical: ScrollBar {}
                        delegate: Rectangle {
                            id: gridEntry
                            Component.onCompleted: nameInput.attach(gridEntry)
                            onActiveFocusChanged: if (activeFocus) root.cursorRow = index
                            required property int index
                            required property string display
                            required property bool isDirectory
                            required property bool chosen
                            required property string entryId
                            required property bool canNavigate
                            required property bool canSelect
                            objectName: "grid-entry-" + index
                            ArchiveMoveTarget { id: gridMoveTarget; objectName: "moveTarget-grid-" + gridEntry.index; anchors.fill: parent; z: 20; enabled: gridEntry.isDirectory && gridEntry.canNavigate; controller: reader; dragSource: moveDrag; directoryId: reader.directoryForRow(gridEntry.index) }
                            required property string entryStatus
                            readonly property bool transferTarget: isDirectory && (root.copyHighlights(gridMoveTarget.directoryId) ||
                                (moveDrag.Drag.active && moveDrag.permitted && moveDrag.targetId === gridMoveTarget.directoryId))
                            Accessible.name: display
                            Accessible.description: entryStatus
                            width: grid.cellWidth - Theme.mainGridGap
                            height: grid.cellHeight - Theme.mainGridGap
                            radius: Theme.mainControlRadius
                            color: transferTarget ? Theme.selection : chosen ? root.fileSelectionFill
                                : gridHover.hovered ? Theme.controlHover : root.archiveWallpaperActive ? "transparent" : Theme.surface
                            border.color: root.archiveWallpaperActive && chosen && !transferTarget ? Theme.accentInk : root.archiveDividerColor
                            HoverHandler {
                                id: gridHover
                            }
                            ArchiveEntryPointer {
                                id: gridPointer
                                anchors.fill: parent
                                enabled: reader.runtimeAvailable && !reader.browsingBusy
                                onTransferStartedAt: point => root.beginTransfer(gridPointer, gridEntry.index, point)
                                onTransferMovedTo: point => root.continueTransfer(gridPointer, point)
                                onTransferReleased: root.finishTransfer()
                                onTransferCancelled: root.deferCancelledTransfer()
                                onContextRequested: point => root.entryMenuAt(gridEntry, gridEntry.index, point.x, point.y)
                                onSelectionRequested: modifiers => {
                                    root.selectWithModifiers(gridEntry.index, modifiers);
                                    gridEntry.forceActiveFocus(Qt.MouseFocusReason);
                                }
                                onActivationRequested: reader.enterDirectory(gridEntry.index)
                            }
                            SelectionCheck {
                                objectName: "gridSelection-" + gridEntry.index
                                anchors.left: parent.left
                                anchors.top: parent.top
                                anchors.margins: Theme.mainGridCheckboxInset
                                z: 2
                                visible: gridEntry.canSelect && (gridHover.hovered || gridEntry.chosen)
                                checked: gridEntry.chosen
                                enabled: reader.runtimeAvailable && !reader.browsingBusy
                                Accessible.name: qsTrId("ui.98fb7e184544").arg(gridEntry.display)
                                onClicked: reader.selectRow(gridEntry.index)
                            }
                            ColumnLayout {
                                anchors.fill: parent
                                anchors.margins: Theme.mainUnits(12)
                                spacing: Theme.mainUnits(8)
                                UiIcon {
                                    Layout.alignment: Qt.AlignHCenter
                                    Layout.preferredWidth: Theme.mainGridIconSize * Theme.fontScale
                                    Layout.preferredHeight: Theme.mainGridIconSize * Theme.fontScale
                                    source: root.fileIcon(gridEntry.display, gridEntry.isDirectory)
                                    fillMode: Image.PreserveAspectFit
                                }
                                Text {
                                    objectName: "gridEntryName-" + gridEntry.index
                                    Layout.fillWidth: true
                                    text: gridEntry.display
                                    textFormat: Text.PlainText
                                    horizontalAlignment: Text.AlignHCenter
                                    font.family: Theme.userDataFontFamily
                                    font.pixelSize: Theme.mainBodySize
                                    color: Theme.text
                                    elide: gridEntry.isDirectory ? Text.ElideMiddle : Text.ElideLeft
                                    CommandTooltip {
                                        userData: true
                                        requested: parent.truncated && gridHover.hovered
                                        text: gridEntry.display
                                    }
                                }
                            }
                            Keys.onPressed: function (event) {
                                if (event.key === Qt.Key_Menu || (event.key === Qt.Key_F10 && (event.modifiers & Qt.ShiftModifier))) {
                                    root.entryMenuAt(gridEntry, gridEntry.index, 0, gridEntry.height);
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Backspace) {
                                    reader.navigateUp();
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                    reader.enterDirectory(gridEntry.index);
                                    event.accepted = true;
                                } else if (event.key === Qt.Key_Space) {
                                    reader.selectRow(gridEntry.index);
                                    event.accepted = true;
                                } else if ([Qt.Key_Left, Qt.Key_Right, Qt.Key_Up, Qt.Key_Down].includes(event.key)) {
                                    const columns = Math.max(1, Math.floor(grid.width / grid.cellWidth));
                                    const delta = event.key === Qt.Key_Left ? -1 : event.key === Qt.Key_Right ? 1 : event.key === Qt.Key_Up ? -columns : columns;
                                    grid.currentIndex = Math.max(0, Math.min(grid.count - 1, gridEntry.index + delta));
                                    if (grid.currentItem)
                                        grid.currentItem.forceActiveFocus(Qt.TabFocusReason);
                                    if (event.modifiers & Qt.ShiftModifier) reader.selectRangeTo(grid.currentIndex);
                                    event.accepted = true;
                                }
                            }
                            CommandTooltip {
                                objectName: "gridEntryTooltip-" + gridEntry.index
                                requested: gridHover.hovered && !gridPointer.pressed
                                suppressed: root.archiveTransferActive
                                text: gridEntry.display + "\n" + gridEntry.entryStatus
                                userData: true
                            }
                        }
                    }
                    Rectangle {
                        objectName: "archiveLoadingOverlay"
                        anchors.fill: parent
                        color: Theme.surface
                        visible: archiveEmptyState.visible && !archiveEmptyState.emptyFolder
                        opacity: root.archiveWallpaperActive && reader.ready ? 0.44 : 0.95
                    }
                    ColumnLayout {
                        id: archiveEmptyState
                        objectName: "archiveEmptyState"
                        readonly property bool emptyFolder: reader.ready && !reader.browsingBusy
                            && !reader.searchActive && !reader.navigationLimited && !reader.message.length
                            && reader.location.length > 0 && reader.total === 0 && reader.archiveTotal > 0
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 60, 460)
                        visible: !root.archiveOperationVisible && (!reader.ready || reader.total === 0)
                        spacing: emptyFolder ? Theme.mainEmptyFolderGap : Theme.mainUnits(16)
                        Item {
                            objectName: "archiveEmptyFolderBadge"
                            Layout.alignment: Qt.AlignHCenter
                            implicitWidth: Theme.mainEmptyFolderBadgeSize
                            implicitHeight: implicitWidth
                            visible: archiveEmptyState.emptyFolder
                            Accessible.ignored: true
                            UiIcon {
                                anchors.centerIn: parent
                                width: Theme.contentPreviewIconSize
                                height: width
                                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "file-document-large.png"
                            }
                            Rectangle {
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                width: Theme.mainEmptyFolderMarkerSize
                                height: width
                                radius: width / 2
                                color: Theme.selection
                                border.color: Theme.surface
                                Rectangle {
                                    anchors.centerIn: parent
                                    width: Theme.mainEmptyFolderMarkerLineLength
                                    height: Theme.mainEmptyFolderMarkerLineWidth
                                    radius: height / 2
                                    color: Theme.textSecondary
                                }
                            }
                        }
                        Text {
                            objectName: "archiveEmptyTitle"
                            Layout.fillWidth: true
                            text: reader.browsingBusy ? qsTrId("ui.86b6d0d63062")
                                : !reader.ready ? qsTrId("ui.ced325d6e7d0")
                                : reader.searchActive ? qsTrId("ui.4031b1da2311")
                                : reader.archiveTotal === 0 ? qsTrId("browser.emptyArchive")
                                : archiveEmptyState.emptyFolder ? qsTrId("browser.emptyFolderTitle")
                                : qsTrId("browser.emptyFolder")
                            color: Theme.text
                            font.pixelSize: Theme.mainPanelTitleSize
                            font.weight: archiveEmptyState.emptyFolder ? Font.DemiBold : Font.Normal
                            wrapMode: Text.Wrap
                            horizontalAlignment: Text.AlignHCenter
                        }
                        Text {
                            objectName: "archiveEmptyDetail"
                            Layout.fillWidth: true
                            font.family: reader.message.length ? Theme.userDataFontFamily : Theme.uiFontFamily
                            text: reader.message.length ? reader.message
                                : reader.ready && reader.searchActive ? qsTrId("browser.emptySearchHint")
                                : !reader.ready && !reader.browsingBusy ? qsTrId("ui.6a9e92783d20") : ""
                            visible: text.length > 0
                            color: root.archiveSecondaryInk
                            font.pixelSize: Theme.mainBodySize
                            wrapMode: Text.Wrap
                            horizontalAlignment: Text.AlignHCenter
                        }
                        ArchiveAction {
                            objectName: "archiveEmptyFolderUp"
                            Layout.alignment: Qt.AlignHCenter
                            visible: archiveEmptyState.emptyFolder && !reader.busy
                            text: qsTrId("browser.emptyFolderUp")
                            asset: "arrow-up"
                            tooltipEnabled: false
                            onClicked: reader.navigateUp()
                        }
                        AppButton {
                            Layout.alignment: Qt.AlignHCenter
                            visible: !archiveEmptyState.emptyFolder && reader.ready && !reader.busy
                                && (reader.searchActive || reader.location.length > 0)
                            text: reader.searchActive ? qsTrId("discover.clear") : qsTrId("editor.back")
                            onClicked: {
                                if (reader.searchActive) { root.toolbar?.clearSearch(); reader.search(""); }
                                else reader.navigateUp();
                            }
                        }
                        AppButton {
                            Layout.alignment: Qt.AlignHCenter
                            visible: reader.browsingBusy
                            text: qsTrId("ui.caf06adff4f1")
                            onClicked: reader.cancel()
                        }
                    }
                }
            }
            Loader {
                id: companion
                active: root.dualRequested && !root.sessionClosed
                focus: root.dual
                visible: root.dual
                Layout.fillHeight: true
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                sourceComponent: DualWorkspace {
                    page: root
                    primary: reader
                    rowHeight: table.scaledRowHeight
                    headerHeight: tableHeader.implicitHeight
                }
            }
            InspectorPanel {
                id: archiveInspector
                objectName: "archiveInspector"
                color: root.archiveWallpaperActive ? "transparent" : Theme.inspector
                wallpaperBackdrop: visible && root.archiveWallpaperActive ? root.wallpaperBackdrop : null
                wallpaperOrigin: Qt.point(pageColumn.x + archiveWorkspace.x + x, pageColumn.y + archiveWorkspace.y + y)
                visible: root.inspectorVisible
                // The inspector can become visible while the archive area is still at the dual toolbar's position.
                closeHoverEnabled: archiveWorkspace.y >= toolbarLoader.y + toolbarLoader.height
                Layout.preferredWidth: Math.round(Theme.inspectorWidth)
                Layout.minimumWidth: Math.round(Theme.inspectorWidth)
                Layout.maximumWidth: Math.round(Theme.inspectorWidth)
                Layout.fillHeight: true
                detail: reader.detail
                preview: reader.contentPreview
                previewActive: root.inlinePreviewVisible
                previewDeferred: !!previewDelay.deferredEntry
                canPreview: reader.canPreview
                onFontRequested: (id, sample, pixels, dark) => reader.requestFontSample(id, sample, pixels, dark)
                onPreviewRequested: id => reader.requestPreview(id)
                onPreviewContinued: id => reader.continueContentPreview(id)
                onPreviewCancelled: reader.cancelContentPreview()
                selectionCount: reader.selectedCount
                previewSelectionEntries: root.previewSelectionEntries
                sizeFormatter: root.formatSize
                iconForFile: root.fileIcon
                canExtract: reader.ready && !reader.browsingBusy
                onExtractRequested: id => reader.prepareExtraction(false, [id])
                onCloseRequested: root.inspectorRequested = false
                ArchiveGlass {
                    objectName: "archiveInspectorGlass"
                    anchors.fill: parent
                    z: -1
                    backdropOffset: archiveInspector.wallpaperOrigin
                    surfaceColor: Theme.inspector
                    exposureFactor: Theme.wallpaperArchiveInspectorExposure
                }
            }
        }
        Rectangle {
            id: statusbar
            objectName: "browserStatus"
            visible: !discovery.visible
            readonly property color statusInk: root.wallpaperBackdrop ? Theme.wallpaperGlassInk : Theme.textSecondary
            readonly property color dangerInk: root.wallpaperBackdrop ? Theme.wallpaperGlassDangerInk : Theme.menuDanger
            Layout.fillWidth: true
            implicitHeight: Math.ceil(Math.max(Theme.mainStatusbarHeight, statusTaskButton.implicitHeight + 4, statusActions.implicitHeight + 4))
            color: root.wallpaperBackdrop ? "transparent" : Theme.surface
            radius: root.windowHost.linuxFrameRadius
            antialiasing: root.windowHost.linuxFrameRadius > 0
            WallpaperView {
                objectName: "statusbarGlass"
                anchors.fill: parent
                visible: !!root.wallpaperBackdrop
                backdrop: root.wallpaperBackdrop
                backdropOffset: Qt.point(pageColumn.x + statusbar.x, pageColumn.y + statusbar.y)
                radius: statusbar.radius
                corners: WallpaperView.BottomCorners
                tint: Qt.rgba(Theme.surface.r, Theme.surface.g, Theme.surface.b, Theme.wallpaperGlassTint)
            }
            Rectangle {
                width: parent.width
                height: root.windowHost.linuxFrameRadius
                color: parent.color
            }
            Rectangle {
                objectName: "statusbarDivider"
                width: parent.width
                height: 1
                color: Theme.border
                opacity: root.wallpaperBackdrop ? Theme.wallpaperGlassDividerOpacity : 1
            }
            component StatusText: Text {
                id: statusLabel
                font.family: Theme.userDataFontFamily
                font.pixelSize: Theme.mainStatusSize
                color: statusbar.statusInk
                textFormat: Text.PlainText
                elide: Text.ElideRight
                maximumLineCount: 1
                anchors.alignWhenCentered: false
                OperationTextMetrics {
                    id: glyphs
                    text: statusLabel.text
                    font: statusLabel.font
                    elide: Qt.ElideRight
                    elideWidth: statusLabel.width
                }
                transform: Translate { y: glyphs.topInset(statusLabel.height) }
            }
            Item {
                anchors.fill: parent
                anchors.leftMargin: Theme.mainStatusbarHorizontalInset
                anchors.rightMargin: Theme.mainStatusbarHorizontalInset
                Timer {
                    id: feedbackTimeout
                    interval: 9000
                    onTriggered: feedback.editSession = ""
                }
                RowLayout {
                    id: feedback
                    objectName: "archiveFeedback"
                    property bool deferred: false
                    property bool blocked: false
                    property bool waiting: false
                    property string editSession: ""
                    property string editProof: ""
                    readonly property bool external: reader.ready && reader.sourceChange !== 0 && !deferred
                    readonly property bool saved: editSession.length > 0 && editSession === reader.sessionId
                    readonly property bool undo: saved && editProof.length > 0 && reader.undoProof === editProof
                    readonly property var correction: {
                        if (reader.busy || reader.taskStarting) return null;
                        const create = root.createWindow;
                        if (create?.submittedTask && root.failedSubmission(create.submittedTask)) return create;
                        if (reader.sourceChange) return null;
                        const edit = root.archiveEntryEditWindow;
                        if (root.editFailed && edit?.correction && edit.correction.context === reader.editContext)
                            return edit;
                        const extract = root.extractWindow;
                        if (extract?.submittedTask && extract.submittedRevision === extract.intent.revision
                            && extract.intent.session === reader.sessionId && root.failedSubmission(extract.submittedTask))
                            return extract;
                        return null;
                    }
                    visible: external || saved || !!correction
                    anchors.left: parent.left
                    anchors.right: statusTaskButton.left
                    anchors.rightMargin: Theme.mainStatusMetricGap
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Theme.mainStatusMetricGap
                    StatusText {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: feedback.external ? (reader.sourceChange === 2 ? qsTrId("feedback.missing")
                            : feedback.blocked ? qsTrId("feedback.blocked") : qsTrId("feedback.changed"))
                            : feedback.saved ? qsTrId("entry.edit.saved") : qsTrId("entry.edit.failed")
                        Accessible.name: text
                    }
                    ArchiveAction {
                        objectName: "feedbackAction"
                        visible: feedback.external || (feedback.saved ? feedback.undo : !!feedback.correction)
                        enabled: !reader.busy && !reader.taskStarting
                        text: feedback.external ? qsTrId("feedback.reload") : feedback.saved ? qsTrId("desktop.undo") : qsTrId("feedback.correct")
                        onClicked: {
                            if (feedback.external) feedback.blocked = !reader.refreshModifiedSource();
                            else if (feedback.undo) {
                                reader.undoRecentEdit(feedback.editSession, feedback.editProof);
                                feedback.editSession = "";
                            } else if (!feedback.saved && feedback.correction) {
                                feedback.correction.correct();
                                root.editFailed = false;
                            }
                        }
                    }
                    ArchiveAction {
                        visible: feedback.external || (!feedback.saved && !!feedback.correction)
                        text: qsTrId("settings.restartLater")
                        onClicked: {
                            if (feedback.external) feedback.deferred = true;
                            else if (feedback.correction === root.archiveEntryEditWindow) root.editFailed = false;
                            else if (feedback.correction) feedback.correction.submittedTask = "";
                        }
                    }
                }
                RowLayout {
                    id: statusActions
                    visible: !feedback.visible
                    anchors.left: parent.left
                    anchors.right: statusTaskButton.left
                    anchors.rightMargin: Theme.mainStatusMetricGap
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.alignWhenCentered: false
                    spacing: root.welcomeVisible ? Theme.mainUnits(8) : Theme.mainStatusMetricGap
                    Rectangle {
                        visible: root.welcomeVisible
                        Layout.preferredWidth: 6
                        Layout.preferredHeight: 6
                        radius: 3
                        color: Theme.accentInk
                    }
                    StatusText {
                        id: listCount
                        objectName: "browserListingCount"
                        visible: reader.ready && !root.welcomeVisible && !root.dual
                        Layout.maximumWidth: statusActions.width * 0.2
                        text: qsTrId("ui.569488175a99", Number(reader.total))
                    }
                    Rectangle {
                        visible: listCount.visible
                        Layout.preferredWidth: 1
                        Layout.preferredHeight: Theme.mainStatusSize
                        color: Theme.border
                    }
                    StatusText {
                        id: selectionSummary
                        objectName: "browserSelectionSummary"
                        Accessible.role: summaryTap.enabled ? Accessible.Button : Accessible.StaticText
                        Accessible.name: text
                        Accessible.description: summaryTap.enabled ? qsTrId("browse.review") : ""
                        function reviewNext() {
                            root.reviewedRow = reader.nextSelected(root.reviewedRow);
                            root.focusEntry(root.reviewedRow, true);
                        }
                        Accessible.onPressAction: if (summaryTap.enabled) reviewNext()
                        HoverHandler { id: summaryHover; enabled: summaryTap.enabled; cursorShape: Qt.PointingHandCursor }
                        ToolTip.visible: summaryHover.hovered
                        ToolTip.text: text + "\n" + qsTrId("browse.review")
                        ToolTip.delay: Theme.hoverDelayMs
                        TapHandler {
                            id: summaryTap
                            enabled: reader.selectedCount > 0 && !root.dual && !root.welcomeVisible
                            onTapped: selectionSummary.reviewNext()
                        }
                        Connections {
                            target: reader
                            function onChanged() { Qt.callLater(root.updateOutside); }
                            function onPlaceChanged() { root.reviewedRow = -1; root.cursorRow = -1; }
                        }
                        Layout.fillWidth: root.welcomeVisible
                        Layout.maximumWidth: root.welcomeVisible || root.dual ? Infinity : statusActions.width * 0.4
                        font.family: root.welcomeVisible ? Theme.uiFontFamily : Theme.userDataFontFamily
                        text: root.dual ? qsTrId("panes.hint") : root.welcomeVisible ? qsTrId("ui.d43d21c6f28f") : qsTrId("ui.aeb126abb448", Number(reader.selectedCount)) + (root.outsideCount ? qsTrId("common.separator") + qsTrId("browse.outside").arg(root.outsideCount) : "") + (reader.selectedCount && /^\d+$/.test(reader.selectedBytes) ? qsTrId("common.separator") + root.formatSize(reader.selectedBytes) : "")
                        font.pixelSize: root.welcomeVisible ? 11 * Theme.fontScale : Theme.mainStatusSize
                    }
                    StatusText {
                        id: unknownSelection
                        visible: listCount.visible && reader.selectedCount > 0 && !reader.selectedBytes.length
                        Layout.maximumWidth: statusActions.width * 0.2
                        text: qsTrId("archive.unknownSize")
                    }
                    Item {
                        id: metrics
                        objectName: "browserStatistics"
                        visible: !root.welcomeVisible && !root.dual
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        implicitHeight: Math.max(metricText.implicitHeight, activity.height)
                        readonly property var stats: reader.archiveStatistics
                        readonly property string unknown: qsTrId("about.unknown")
                        function bytes(value: string): string {
                            return root.formatSize(value) || unknown;
                        }
                        readonly property string ratio: stats.ratio >= 0
                            ? Number(stats.ratio).toLocaleString(Qt.locale(AppSettings.activeLanguage), "f", 1) + "%" : unknown
                        readonly property string space: qsTrId("plan.available") + " " + bytes(reader.volumeAvailable)
                        readonly property string packed: qsTrId("analysis.packed") + " " + bytes(stats.packed ?? "")
                        readonly property string original: qsTrId("analysis.original") + " " + bytes(stats.size ?? "")
                        readonly property string percent: qsTrId("analysis.ratio") + " " + ratio
                        readonly property string message: root.archiveOperationVisible ? root.archiveOperationText.title
                            : reader.browsingBusy ? qsTrId("ui.86b6d0d63062") : reader.toolbarError || reader.entryEditError
                            || (!reader.ready ? qsTrId("ui.654a6e182ac7") : stats.ratio === undefined ? qsTrId("ui.332e65565b33") : "")
                        readonly property string details: [listCount.text, selectionSummary.text,
                            unknownSelection.visible ? unknownSelection.text : "", original, packed, percent, space]
                            .filter(part => part.length > 0).join(qsTrId("common.separator"))
                        Accessible.role: Accessible.StaticText
                        Accessible.name: message || details
                        UiIcon {
                            id: activity
                            visible: metrics.message.length > 0
                            width: Theme.mainUnits(22)
                            height: width
                            anchors.verticalCenter: parent.verticalCenter
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + (reader.browsingBusy ? "activity.png" : "completed.png")
                        }
                        Row {
                            id: figures
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            anchors.alignWhenCentered: false
                            spacing: Theme.mainStatusMetricGap
                            visible: !metrics.message
                            StatusText {
                                id: metricText
                                objectName: "browserStatusMetrics"
                                anchors.verticalCenter: parent.verticalCenter
                                width: Math.min(implicitWidth, metrics.width)
                                text: metrics.percent
                                Accessible.ignored: true
                            }
                            StatusText {
                                id: packedText
                                anchors.verticalCenter: parent.verticalCenter
                                visible: metricText.implicitWidth + implicitWidth + spaceText.implicitWidth + figures.spacing * 2 <= metrics.width
                                text: metrics.packed
                                Accessible.ignored: true
                            }
                            StatusText {
                                id: spaceText
                                anchors.verticalCenter: parent.verticalCenter
                                visible: metricText.implicitWidth + implicitWidth + figures.spacing <= metrics.width
                                text: metrics.space
                                Accessible.ignored: true
                            }
                        }
                        StatusText {
                            anchors.left: activity.right
                            anchors.leftMargin: Theme.menuGap
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            visible: !!metrics.message
                            text: metrics.message
                            color: reader.toolbarError || reader.entryEditError ? statusbar.dangerInk : statusbar.statusInk
                            Accessible.ignored: true
                        }
                        HoverHandler { id: metricHover }
                        CommandTooltip {
                            parent: metrics
                            requested: metricHover.hovered
                            text: metrics.message || metrics.details
                            userData: true
                        }
                    }
                }
                ArchiveAction {
                    id: statusTaskButton
                    objectName: "browserTasks"
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.alignWhenCentered: false
                    taskDisclosure: true
                    labelSize: root.welcomeVisible ? 12 * Theme.fontScale : Theme.mainHeaderSize
                    glyphSize: Theme.mainTaskIconSize
                    asset: "task-list"
                    userData: true
                    text: qsTrId("ui.76bbe94afbc9", Number(root.globalTasks.length))
                    explanation: qsTrId("ui.bba8ad73d43c").arg(root.globalActiveTaskCount)
                    onClicked: taskMenu.open()
                    CommandMenu {
                        id: taskMenu
                        objectName: "browserTaskMenu"
                        x: parent.width - width
                        height: 1
                        readonly property real maximumViewportHeight: Math.min(Theme.taskMenuMaximumHeight,
                            root.height - Theme.menuViewportInset * 2)
                        function fitViewport() {
                            // Popup layout can adjust row geometry during its own size pass.
                            // Apply the measured result after that pass, without a height binding.
                            height = Math.min(naturalContentHeight + topPadding + bottomPadding, maximumViewportHeight);
                            const list = contentItem as ListView;
                            if (visible && list && naturalContentHeight + topPadding + bottomPadding <= maximumViewportHeight) {
                                // ListView can retain a stale content offset while its rows change.
                                // Finish that layout before positioning the fully visible short list.
                                list.forceLayout();
                                list.positionViewAtBeginning();
                            }
                        }
                        onNaturalContentHeightChanged: Qt.callLater(taskMenu.fitViewport)
                        onFooterHeightChanged: Qt.callLater(taskMenu.fitViewport)
                        onMaximumViewportHeightChanged: Qt.callLater(taskMenu.fitViewport)
                        onTopPaddingChanged: Qt.callLater(taskMenu.fitViewport)
                        onBottomPaddingChanged: Qt.callLater(taskMenu.fitViewport)
                        property string pendingClear: ""
                        readonly property var finished: visible ? root.globalTasks.filter(t => t.terminal).map(t => t.id) : []
                        readonly property var history: visible && root.sessionManager
                            ? root.sessionManager.taskBook.records.filter(t => t.status !== "interrupted").map(t => t.id) : []
                        readonly property string clearScope: JSON.stringify([finished, history])
                        onClearScopeChanged: pendingClear = ""
                        onVisibleChanged: {
                            pendingClear = "";
                            if (visible) fitViewport();
                        }
                        y: -height - Theme.mainPopupGap
                        footerComponent: Component {
                            FocusScope {
                                implicitHeight: clearButton.y + clearButton.implicitHeight
                                enabled: root.sessionManager ? root.sessionManager.hasFinishedTasks : reader.hasFinishedTasks
                                onActiveFocusChanged: if (activeFocus) clearButton.forceActiveFocus(Qt.TabFocusReason)
                                Rectangle {
                                    objectName: "taskMenuSeparator"
                                    y: Theme.taskMenuFooterInset / 2
                                    width: parent.width; height: 1; color: Theme.menuBorder
                                }
                                Text {
                                    id: taskImpact
                                    visible: taskMenu.pendingClear.length > 0
                                    y: Theme.taskMenuFooterInset + 1
                                    width: parent.width
                                    font.pixelSize: Theme.mainPropertySize
                                    color: Theme.textSecondary
                                    wrapMode: Text.Wrap
                                    textFormat: Text.PlainText
                                    text: visible ? qsTrId("tasks.clearScope").arg(taskMenu.finished.length).arg(taskMenu.history.length) : ""
                                }
                                OperationButton {
                                    id: clearButton
                                    objectName: "clearFinishedTasks"
                                    x: 0
                                    y: taskImpact.y + (taskImpact.visible ? taskImpact.implicitHeight + Theme.taskMenuFooterInset : 0)
                                    width: parent.width
                                    text: taskImpact.visible ? qsTrId("manage.clear") : qsTrId("tasks.clearFinished")
                                    enabled: parent.enabled
                                    Accessible.description: taskImpact.visible ? taskImpact.text : qsTrId("tasks.clearFinishedHint")
                                    Keys.onPressed: function (event) {
                                        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                            click();
                                            event.accepted = true;
                                        }
                                    }
                                    Keys.onBacktabPressed: taskMenu.focusBoundary(true)
                                    Keys.onUpPressed: taskMenu.focusBoundary(true)
                                    onClicked: {
                                        if (taskMenu.pendingClear !== taskMenu.clearScope) {
                                            taskMenu.pendingClear = taskMenu.clearScope;
                                            return;
                                        }
                                        taskMenu.close();
                                        if (root.sessionManager) root.sessionManager.clearFinishedTasks();
                                        else reader.clearFinishedTasks();
                                    }
                                }
                            }
                        }
                        function restoreCurrentItem(item) {
                            if (!item)
                                return;
                            for (let index = 0; index < count; ++index) {
                                if (itemAt(index) === item) {
                                    currentIndex = index;
                                    return;
                                }
                            }
                        }
                        CommandMenuItem {
                            objectName: "showTaskCenter"
                            commandVisible: !!root.sessionManager
                            text: qsTrId("center.title")
                            onTriggered: {
                                taskMenu.close();
                                root.windowHost.taskCenterOpen = true;
                            }
                        }
                        CommandMenuItem {
                            text: qsTrId("ui.da9688984cdc")
                            commandVisible: root.globalTasks.length === 0
                            enabled: false
                            leftPadding: topPadding
                            rightPadding: topPadding + taskMenu.viewportScrollBarWidth
                        }
                        Instantiator {
                            model: root.globalTaskModel
                            delegate: CommandMenuItem {
                                required property var taskData
                                objectName: "taskMenuItem-" + taskData.id
                                leftPadding: topPadding
                                rightPadding: topPadding + taskMenu.viewportScrollBarWidth
                                KeyNavigation.priority: KeyNavigation.BeforeItem
                                KeyNavigation.tab: taskMenu.footerItem && taskMenu.footerItem.enabled ? taskMenu.footerItem : null
                                text: taskData.archive || ""
                                userData: true
                                accessibleLabel: root.taskLabel(taskData) + qsTrId("common.separator") + text
                                asset: taskData.kind === "check" ? "task-check" : ["update", "copy-entries"].includes(taskData.kind) ? "task-add" : ["move", "rename", "comment"].includes(taskData.kind) ? "task-move" : taskData.kind === "delete" ? "remove" : ["export", "export-copy"].includes(taskData.kind) ? "task-export" : taskData.creating ? "task-create" : "task-extract"
                                statusLabel: root.taskStateLabel(root.taskStatus(taskData)) + (taskData.position ? " " + taskData.position : "")
                                statusInk: taskData.status === "failed" ? Theme.menuDanger
                                           : ["waiting", "waiting_password"].includes(taskData.status) ? Theme.resultWarningInk
                                           : taskData.status === "cancelled" ? Theme.textSecondary
                                           : taskData.status === "succeeded" ? Theme.taskSuccessInk : Theme.accentInk
                                onTriggered: {
                                    const identity = taskData.id;
                                    taskMenu.close();
                                    if (root.sessionManager) root.sessionManager.showTask(identity);
                                    else root.showTask(identity);
                                }
                            }
                            onObjectAdded: (index, object) => {
                                const selected = taskMenu.itemAt(taskMenu.currentIndex);
                                taskMenu.insertItem(index + 2, object);
                                taskMenu.restoreCurrentItem(selected);
                            }
                            onObjectRemoved: (index, object) => {
                                const selected = taskMenu.itemAt(taskMenu.currentIndex);
                                taskMenu.removeItem(object);
                                taskMenu.restoreCurrentItem(selected);
                            }
                        }
                        CommandMenuSeparator {
                            commandVisible: reader.browsingBusy
                        }
                        CommandMenuItem {
                            text: qsTrId("ui.caf06adff4f1")
                            commandVisible: reader.browsingBusy
                            onTriggered: reader.cancel()
                        }
                    }
                }
            }

        }
    }
    BrowserBusyOverlay {
        id: archiveBusyOverlay
        namePrefix: "archiveOperation"
        x: pageColumn.x + archiveWorkspace.x
        y: pageColumn.y + archiveWorkspace.y
        width: archiveWorkspace.width
        height: archiveWorkspace.height
        busy: root.archiveOperationVisible && !root.closedPage && !root.archiveCommentWindow?.visible && !root.archiveAnalysisWindow?.visible && !root.archiveCompareWindow?.visible && !root.checksumWindow?.visible && !root.recoveryWindow?.visible
        cancellationPending: reader.archiveCancelling
        backdropColor: "transparent"
        archiveName: reader.title
        titleLabel: root.archiveOperationText.title
        noteLabel: root.archiveOperationText.note
        progressLabel: root.archiveOperationText.progress
        cancelLabel: root.archiveOperationText.cancel
        onCancelRequested: reader.cancel()
        onDismissed: Qt.callLater(function () {
            if (!root.welcomeVisible && reader.ready && !reader.browsingBusy && root.visible &&
                    !(root.windowHost.activeFocusItem instanceof TextInput) && !root.entryView?.activeFocus)
                root.entryView?.forceActiveFocus(Qt.OtherFocusReason);
        })
    }
}
