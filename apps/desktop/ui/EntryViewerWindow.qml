pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Native 1.0
import Xdzip.Settings 1.0

Window {
    id: root
    objectName: standby ? "entryViewerStandby" : "entryViewerWindow"
    required property EntryViewDocument document
    // Viewer shortcuts take precedence over the generic focus dismissal.
    readonly property bool escapeGestureActive: immersive || slideshow || findVisible || (pdf && !!panel && panel.finding)
    property bool standby: false
    property bool nativePrepared: false
    property EntryViewDocument reusablePlaceholder: null
    readonly property font editorFont: UiFonts.editorTextFont(14 * Theme.fontScale)
    readonly property int clientWidth: document.imageView ? Theme.entryViewerImageWidth : Theme.entryViewerTextWidth
    readonly property int clientHeight: document.imageView ? Theme.entryViewerImageHeight : Theme.entryViewerTextHeight
    readonly property bool framed: linuxFrame.clientFrameAvailable
    readonly property bool restoredFrame: framed && visibility !== Window.Maximized && visibility !== Window.FullScreen
    readonly property int shadowMargin: linuxFrame.shadowAvailable ? Theme.mainLinuxShadowInset : 0
    readonly property int frameInset: restoredFrame ? shadowMargin : 0
    readonly property bool captionButtons: Qt.platform.os === "windows" || framed
    readonly property bool compact: client.width < Theme.entryViewerNarrowWidth
    property bool integratedTitlebar: false
    property bool closeApproved: false
    property bool closeBatch: false
    property bool closeAfterSave: false
    property bool wrapText: true
    property bool findVisible: false
    property bool dockForMatch: false
    property int matchSelectionStart: -1
    property int matchSelectionEnd: -1
    property string textTool: document.hexOnly ? "hex" : ""
    readonly property bool defaultSyntax: /\.(json|js|jsx|ts|tsx|cpp|c|h|hpp|py|java|rs|qml|yaml|yml|toml|css)$/i.test(document.filename)
    property bool syntax: defaultSyntax
    property int bytePage: 0
    property var byteInfo: ({})
    property bool settingBytes: false
    property bool byteMatch: false
    property string scanError: ""
    property string keywordText: ""
    property var previousPosition: null
    property var pendingPosition: null
    readonly property bool logInput: textTool === "time" || textTool === "keywords"
    function capturePosition() {
        return {page: document.textPage, at: editor.cursorPosition, y: editorScrollY};
    }
    function goBack() {
        const pos = previousPosition;
        if (!pos) return;
        showTextTool("");
        document.restorePage(pos.page);
        editor.cursorPosition = Math.min(pos.at, editor.length);
        Qt.callLater(() => { textViewport.contentY = pos.y; });
        previousPosition = null;
    }
    function applyLog(value: string) {
        if (textTool === "keywords") {
            keywordText = value;
            document.setKeywords(value);
            gutter.scheduleLayout();
            return;
        }
        pendingPosition = capturePosition();
        document.seekTime(editor.textDocument, value);
    }
    function selectBytes(info: var) {
        if (info.offset === undefined) {
            scanError = qsTrId("viewer.invalid");
            return;
        }
        settingBytes = true;
        bytePage = info.page;
        hexField.text = document.hexPage(bytePage);
        hexField.select(info.start, info.end);
        byteInfo = info;
        byteMatch = true;
        settingBytes = false;
        scanError = "";
    }
    function readSelection() {
        if (settingBytes || !hexField || textTool !== "hex") return;
        byteMatch = false;
        byteInfo = document.hexSelection(bytePage, hexField.selectionStart, hexField.selectionEnd);
    }
    readonly property bool inspecting: textTool === "hex" || textTool === "diff"
    readonly property bool selectingCodec: textTool === "read" || textTool === "write"
    readonly property bool inlineTextTool: inspecting || logInput
    readonly property string editorAlert: {
        if (scanError.length) return scanError;
        if (textTool === "line" && invalidLine)
            return qsTrId("editor.invalidLine");
        if (findVisible && findBar && findBar.query.length > 0 && findBar.failed && !findBar.pending)
            return findBar.regex ? qsTrId("editor.regexError") : qsTrId("entryView.readFailed");
        return document.message;
    }
    readonly property bool codecOnlyReview: textTool === "diff" && document.fileAvailable &&
        document.inputFormat !== document.outputFormat && !review.count

    readonly property bool pdf: document.documentKind === "pdf"
    readonly property DocumentPanel panel: previewLoader.item as DocumentPanel
    property bool previewing: false
    readonly property bool inPreview: (pdf || previewing) && document.contentReady
    property int previewScroll: 0
    property bool initialTextShown: false
    onDocumentChanged: { initialTextShown = false; previewing = false; previewScroll = 0; }
    function returnToSource(offset: int) {
        previewing = false;
        editor.forceActiveFocus();
        if (offset >= 0) {
            editor.cursorPosition = Math.min(editor.length, offset);
            Qt.callLater(root.revealCursor);
        }
    }
    property bool invalidLine: false
    property OperationField jumpField: null
    property EntryEncodingBar encodingBar: null
    property TextArea hexField: null
    function showTextTool(tool: string) {
        document.cancelScan();
        scanError = "";
        byteInfo = {};
        if (tool === "line")
            lineLoader.active = true;
        else if (tool === "read" || tool === "write")
            encodingLoader.active = true;
        else if (tool.length)
            toolLoader.active = true;
        if (tool === "hex") hexLoader.active = true;
        if (findVisible) closeFind();
        bytePage = 0;
        if (textTool === "diff" && tool !== "diff")
            review.model = null;
        textTool = tool;
        if (tool === "line") {
            jumpField.clear();
            invalidLine = false;
            Qt.callLater(() => { if (jumpField && textTool === "line") jumpField.forceActiveFocus(); });
        } else if (selectingCodec) {
            if (!encodingBar.options) encodingBar.options = document.encodings();
            encodingBar.currentIndex = tool === "read" ? document.inputFormat : document.outputFormat;
            Qt.callLater(() => { if (encodingBar && selectingCodec) encodingBar.focusEncoding(); });
        } else if (tool === "diff") {
            review.model = document.compareDraft();
            review.positionViewAtBeginning();
            review.forceActiveFocus();
        } else if (tool === "hex") {
            hexField.text = document.hexPage(bytePage);
            hexField.cursorPosition = 0;
            hexField.forceActiveFocus();
        } else {
            editor.forceActiveFocus();
            gutter.scheduleLayout();
        }
    }
    function seekLine() {
        const before = capturePosition();
        const pos = document.jumpToLine(editor.textDocument, Number(jumpField.text));
        invalidLine = pos < 0;
        if (pos >= 0) {
            previousPosition = before;
            showTextTool("");
            editor.cursorPosition = pos;
            Qt.callLater(root.revealCursor);
        }
    }
    function turnBytes(delta: int) {
        document.cancelScan();
        scanError = "";
        byteInfo = {};
        bytePage += delta;
        hexField.text = document.hexPage(bytePage);
        hexField.cursorPosition = 0;
    }
    Shortcut {
        sequence: "Ctrl+G"
        enabled: root.canFind
        onActivated: root.showTextTool("line")
    }
    Shortcut {
        sequence: "Escape"
        enabled: root.textTool.length > 0 && !root.document.hexOnly && !root.findVisible
        onActivated: root.showTextTool("")
    }
    readonly property bool showingExcerpt: !document.imageView && document.loading && !document.contentReady && editor.length > 0
    readonly property bool textReady: document.contentReady && !document.imageView && !document.loading && !inspecting
    readonly property bool canFind: !inPreview && textReady && !document.reflowing
    readonly property bool canReplace: canFind && document.writable && !document.busy
    readonly property color findColor: Theme.dark ? "#544729" : "#FFEDB8"
    readonly property color findCurrentColor: Theme.dark ? "#344E80" : "#BFD3FF"
    readonly property Flickable editorFlickable: textViewport
    readonly property real editorScrollY: editorFlickable ? editorFlickable.contentY : 0
    property bool flipped: false
    property bool showExif: false
    property string pinnedName: ""
    readonly property bool comparing: pinnedName.length > 0
    readonly property real paneWidth: comparing ? (stage.width - Theme.mainToolbarContentGap) / 2 : stage.width
    property bool restoring: false
    function compareImages() {
        if (comparing) {
            pinnedName = "";
            document.pinReference(false);
            imageOffset = Qt.point(0, 0);
            return;
        }
        if (!document.pinReference(true)) return;
        layoutMode = 0;
        pinnedName = document.pageName(document.imageIndex);
        const next = document.imageIndex + 1;
        document.goToImage(next < document.imageCount ? next : next - 2);
    }
    function queueProgress() {
        if (!restoring && !comparing && document.comic && document.rememberComic && !document.loading)
            saveProgress.restart();
    }
    function storeProgress() {
        saveProgress.stop();
        document.saveComic(layoutMode, rightToLeft, fit, selectedZoom);
    }
    Timer {
        id: saveProgress
        interval: 300
        onTriggered: root.storeProgress()
    }
    onLayoutModeChanged: {
        if (layoutMode && comparing) compareImages();
        queueProgress();
    }
    onRightToLeftChanged: queueProgress()
    onFitChanged: queueProgress()
    onSelectedZoomChanged: queueProgress()
    property bool fit: true
    property bool widthFit: false
    property real selectedZoom: 1
    property int turns: 0
    property point imageOffset: Qt.point(0, 0)
    readonly property bool immersive: document.imageView && visibility === Window.FullScreen
    readonly property bool sequence: document.imageView && document.imageCount > 1
    readonly property bool reading: sequence && layoutMode !== 0
    readonly property bool spread: sequence && layoutMode === 2
    readonly property bool continuous: sequence && layoutMode === 1
    readonly property bool canGoBack: document.canNavigateImages && document.imageIndex > 0
    readonly property bool canGoForward: document.canNavigateImages && document.imageIndex + (spread ? 2 : 1) < document.imageCount
    property bool wasMaximized: false
    property bool rightToLeft: false
    property bool showStrip: false
    property bool slideshow: false
    property int layoutMode: 0

    function turnPage(forward: bool) {
        if (forward ? !canGoForward : !canGoBack) {
            slideshow = false;
            return;
        }
        const stride = spread ? 2 : 1;
        document.goToImage(Math.max(0, document.imageIndex + (forward ? stride : -stride)));
    }
    function toggleFullScreen() {
        if (immersive) {
            if (wasMaximized) showMaximized();
            else showNormal();
        } else {
            wasMaximized = visibility === Window.Maximized;
            showFullScreen();
        }
    }
    function syncReading() {
        document.setReadingLayout(showStrip && !immersive, continuous, spread);
    }
    onShowStripChanged: syncReading()
    onContinuousChanged: syncReading()
    onSpreadChanged: syncReading()
    onImmersiveChanged: syncReading()
    Timer {
        interval: 4000
        repeat: true
        running: root.slideshow && root.visible && !root.document.imagePending && root.document.canNavigateImages
        onTriggered: root.turnPage(true)
    }
    Shortcut {
        sequence: "F11"
        enabled: root.document.imageView && !root.document.loading
        onActivated: root.toggleFullScreen()
    }
    Shortcut {
        sequence: "Escape"
        enabled: root.immersive || root.slideshow
        onActivated: { root.slideshow = false; if (root.immersive) root.toggleFullScreen(); }
    }
    Shortcut {
        sequence: "Space"
        enabled: root.document.canNavigateImages
        onActivated: root.slideshow = !root.slideshow
    }
    Shortcut {
        sequence: "Left"
        enabled: root.document.canNavigateImages
        onActivated: root.turnPage(root.rightToLeft)
    }
    Shortcut {
        sequence: "Right"
        enabled: root.document.canNavigateImages
        onActivated: root.turnPage(!root.rightToLeft)
    }
    Shortcut {
        sequence: "PgUp"
        enabled: root.document.canNavigateImages
        onActivated: root.turnPage(false)
    }
    Shortcut {
        sequence: "PgDown"
        enabled: root.document.canNavigateImages
        onActivated: root.turnPage(true)
    }
    Shortcut {
        sequence: "Home"
        enabled: root.document.canNavigateImages
        onActivated: root.document.goToImage(0)
    }
    Shortcut {
        sequence: "End"
        enabled: root.document.canNavigateImages
        onActivated: root.document.goToImage(root.document.imageCount - 1)
    }

    readonly property real pixelRatio: Screen.devicePixelRatio > 0 ? Screen.devicePixelRatio : 1
    readonly property size orientedImage: turns % 2 ? Qt.size(document.imageSize.height, document.imageSize.width) : document.imageSize
    readonly property real logicalScale: widthFit && orientedImage.width > 0
                                         ? Math.min(8 / pixelRatio, paneWidth / Math.max(orientedImage.width, document.referenceSize.width))
                                         : !fit ? selectedZoom / pixelRatio
        : orientedImage.width > 0 && orientedImage.height > 0
          ? Math.min(1 / pixelRatio, paneWidth / orientedImage.width, stage.height / orientedImage.height,
              comparing ? paneWidth / document.referenceSize.width : Infinity,
              comparing ? stage.height / document.referenceSize.height : Infinity)
          : 1
    readonly property int zoomPercent: Math.round(logicalScale * pixelRatio * 100)
    width: root.clientWidth + (linuxFrame.wayland ? 0 : 2 * root.shadowMargin)
    height: root.clientHeight + (linuxFrame.wayland ? 0 : 2 * root.shadowMargin)
    minimumWidth: Theme.entryViewerMinimumWidth + 2 * frameInset
    minimumHeight: Theme.entryViewerMinimumHeight + 2 * frameInset
    title: document.filename
    transientParent: null
    flags: Qt.Window | (framed ? Qt.FramelessWindowHint : 0)
    color: framed ? "transparent" : Theme.surface
    WindowInsets.frameInset: frameInset
    WindowsFrame { window: root; dark: Theme.dark }
    LinuxFrame { id: linuxFrame; window: root; inset: root.frameInset }

    function beginClose(batch: bool) {
        closeBatch = batch;
        if (document.busy) {
            if (batch) document.closeDecision(false);
            return;
        }
        if (!document.dirty) {
            decideClose(true);
            return;
        }
        if (!confirm)
            confirm = confirmationFactory.createObject(root) as SaveEntryTextWindow;
        if (confirm) {
            confirm.undoNotice = document.undoNotice();
            confirm.ask();
        } else
            decideClose(false);
    }
    function decideClose(accepted: bool) {
        if (closeBatch)
            document.closeDecision(accepted);
        else if (accepted)
            finishClose();
    }
    function finishClose() {
        if (document.rememberText && !document.imageView && !pdf && editorFlickable) {
            const anchor = Math.max(0, editor.positionAt(0, Math.max(0, editorScrollY)));
            document.saveText(editor.cursorPosition, anchor, editorScrollY - editor.positionToRectangle(anchor).y, wrapText);
        }
        if (saveProgress.running) storeProgress();
        if (visible && visibility !== Window.Minimized && reusablePlaceholder &&
            park(reusablePlaceholder))
            return;
        // A short read can fall back to an external app before the first show.
        // A window without a native handle does not receive a close event.
        if (!visible) {
            destroy();
            document.editorClosed();
            return;
        }
        closeApproved = true;
        close();
    }
    function park(placeholder: EntryViewDocument): bool {
        const old = document;
        if (!placeholder || placeholder.imageView !== old.imageView)
            return false;
        if (old.imageView ? (old.loading || old.busy || immersive)
                          : (!old.canRecycleEditor() || editor.inputMethodComposing))
            return false;
        // Hide before changing the document, title or controls. Calling close()
        // would destroy the native surface and release its swapchain.
        hide();
        findDelay.stop();
        editor.cancelWidthChange();
        findVisible = false;
        dockForMatch = false;
        if (findBar) {
            findBar.destroy();
            findBar = null;
        }
        if (confirm) {
            confirm.destroy();
            confirm = null;
        }
        if (more.menu) {
            more.menu.close();
            more.menu.destroy();
            more.menu = null;
        }
        review.model = null;
        if (hexField)
            hexField.clear();
        hexLoader.active = false;
        lineLoader.active = false;
        encodingLoader.active = false;
        toolLoader.active = Qt.binding(() => root.document.hexOnly);
        textTool = Qt.binding(() => root.document.hexOnly ? "hex" : "");
        previousPosition = null;
        pendingPosition = null;
        keywordText = "";
        byteInfo = {};
        scanError = "";
        syntax = Qt.binding(() => root.defaultSyntax);
        standby = true;
        nativePrepared = true;
        document = placeholder;
        if (old.imageView) {
            flipped = false;
            pinnedName = "";
            showExif = false;
            slideshow = false;
            showStrip = false;
            rightToLeft = false;
            wasMaximized = false;
            layoutMode = 0;
            selectedZoom = 1;
            widthFit = false;
            fit = true;
            turns = 0;
            imageOffset = Qt.point(0, 0);
        } else {
            old.resetTextEditor();
        }
        old.editorClosed();
        closeApproved = false;
        closeBatch = false;
        closeAfterSave = false;
        bytePage = 0;
        invalidLine = false;
        hitShown = false;
        wrapText = true;
        editor.cursorPosition = 0;
        editor.deselect();
        editor.layoutWidth = 0;
        editor.logicalLineCount = 1;
        editorFlickable.contentX = 0;
        editorFlickable.contentY = -editorFlickable.topMargin;
        matchSelectionStart = -1;
        matchSelectionEnd = -1;
        gutter.highlightedNumbers.clear();
        gutter.scheduleLayout();
        return true;
    }
    function setFit() {
        layoutMode = 0;
        if (!document.contentReady)
            return;
        widthFit = false;
        fit = true;
        imageOffset = Qt.point(0, 0);
    }
    readonly property bool canStep: visible && !standby && document.contentReady && !document.hexOnly && !document.busy
    readonly property bool canZoom: visible && !standby && document.contentReady &&
                                    (document.imageView || (inPreview && !!panel && panel.ready))
    function zoom(step: real) {
        changeZoom("step", step);
    }
    function changeZoom(mode: string, step: real) {
        if (inPreview && panel) {
            panel.changeZoom(mode, step);
            return;
        }
        if (!document.contentReady || !document.imageView) return;
        if (mode === "reset") {
            setFit();
            return;
        }
        layoutMode = 0;
        const before = logicalScale;
        const offset = imageOffset;
        selectedZoom = mode === "step" ? Math.max(0.025, Math.min(8, before * pixelRatio * step)) : 1;
        fit = false;
        widthFit = mode === "width";
        const ratio = logicalScale / Math.max(0.0001, before);
        panImage(offset.x * ratio, offset.y * ratio);
    }
    function panImage(x: real, y: real) {
        const maxX = Math.max(0, (Math.max(orientedImage.width, document.referenceSize.width) * logicalScale - paneWidth) / 2);
        const maxY = Math.max(0, (Math.max(orientedImage.height, document.referenceSize.height) * logicalScale - stage.height) / 2);
        imageOffset = Qt.point(Math.max(-maxX, Math.min(maxX, x)), Math.max(-maxY, Math.min(maxY, y)));
    }
    Shortcut { sequence: "Alt+Left"; enabled: root.canStep; onActivated: root.document.stepFile(-1) }
    Shortcut { sequence: "Alt+Right"; enabled: root.canStep; onActivated: root.document.stepFile(1) }
    Shortcut { sequences: ["Ctrl++", "Ctrl+="]; enabled: root.canZoom; onActivated: root.zoom(1.25) }
    Shortcut { sequence: "Ctrl+-"; enabled: root.canZoom; onActivated: root.zoom(0.8) }
    Shortcut { sequence: "Ctrl+0"; enabled: root.canZoom; onActivated: root.changeZoom("reset", 1) }
    Shortcut { sequence: "Ctrl+1"; enabled: root.canZoom; onActivated: root.changeZoom("actual", 1) }
    Shortcut { sequence: "Ctrl+2"; enabled: root.canZoom; onActivated: root.changeZoom("width", 1) }
    function rotate(direction: int) {
        layoutMode = 0;
        if (!document.contentReady)
            return;
        turns = (turns + direction + 4) % 4;
        imageOffset = Qt.point(0, 0);
    }
    function toggleMaximization() {
        if (visibility === Window.Maximized) showNormal();
        else showMaximized();
    }
    property EntryFindBar findBar: null
    function openFind(replace: bool) {
        if (!canFind || (replace && !canReplace))
            return;
        if (textTool.length) showTextTool("");
        if (!findBar)
            findBar = findFactory.createObject(editorBody) as EntryFindBar;
        if (!findBar)
            return;
        const wasVisible = findVisible;
        findVisible = true;
        if (replace || !wasVisible)
            findBar.replacing = replace && document.writable;
        if (!wasVisible)
            queueFind(editor.cursorPosition);
        Qt.callLater(() => { if (findVisible && findBar) findBar.focusQuery(); });
    }
    function closeFind() {
        findVisible = false;
        dockForMatch = false;
        findDelay.stop();
        document.cancelFind();
        clearMatchSelection();
        editor.forceActiveFocus();
    }
    function clearMatchSelection() {
        if (editor.selectionStart === matchSelectionStart && editor.selectionEnd === matchSelectionEnd)
            editor.deselect();
        matchSelectionStart = -1;
        matchSelectionEnd = -1;
    }
    function queueFind(position: int) {
        document.cancelFind();
        clearMatchSelection();
        findDelay.stop();
        dockForMatch = false;
        if (findVisible && findBar.query.length > 0) {
            findDelay.position = position;
            findDelay.restart();
        }
    }
    function replaceFound(all: bool) {
        if (!canReplace)
            return;
        const position = document.replaceMatches(findBar.replacement, all, findBar.preserveCase);
        if (position >= 0)
            queueFind(position);
    }
    function prepareText() {
        document.prepareInitialText(editor.textDocument, editor);
    }
    property bool hitShown: false
    function showInitialText() {
        if (!canFind || initialTextShown || document.hexOnly)
            return;
        editor.cursorPosition = 0;
        editorFlickable.contentX = 0;
        editorFlickable.contentY = -editorFlickable.topMargin;
        gutter.remeasure();
        initialTextShown = true;
        const saved = document.resumeText();
        const hit = document.searchHit;
        if (!(hit && hit.line > 0) && saved.page !== undefined) {
            document.restorePage(saved.page);
            if (saved.page !== document.textPage || saved.cursor < 0 || saved.cursor > editor.length ||
                saved.anchor < 0 || saved.anchor > editor.length) return;
            wrapText = saved.wrap;
            editor.cursorPosition = saved.cursor;
            const current = document;
            Qt.callLater(() => {
                if (!root.canFind || root.document !== current || current.textPage !== saved.page) return;
                const y = editor.positionToRectangle(saved.anchor).y + saved.inset;
                editorFlickable.contentY = Math.max(-editorFlickable.topMargin,
                    Math.min(y, editorFlickable.contentHeight + editorFlickable.bottomMargin - editorFlickable.height));
            });
        }
        if (!hitShown && hit && hit.line > 0) {
            hitShown = true;
            const lineStart = document.jumpToLine(editor.textDocument, hit.line);
            const start = lineStart + hit.column;
            if (lineStart >= 0 && start + hit.length <= editor.length) {
                editor.forceActiveFocus();
                editor.select(start, start + hit.length);
                Qt.callLater(root.revealCursor);
            }
        }
    }
    function revealCursor() {
        if (!canFind || !editorFlickable)
            return;
        const view = editorFlickable;
        const cursor = editor.cursorRectangle;
        if (cursor.y < view.contentY)
            view.contentY = cursor.y;
        else if (cursor.y + cursor.height > view.contentY + view.height)
            view.contentY = cursor.y + cursor.height - view.height;
        if (wrapText)
            return;
        if (cursor.x < view.contentX + editor.leftPadding)
            view.contentX = Math.max(0, cursor.x - editor.leftPadding);
        else if (cursor.x + cursor.width > view.contentX + view.width - editor.rightPadding)
            view.contentX = Math.min(view.contentWidth - view.width,
                cursor.x + cursor.width - view.width + editor.rightPadding);
    }
    function showMatch(position: int, length: int) {
        if (!findVisible || position < 0)
            return;
        editor.select(position, position + length);
        matchSelectionStart = position;
        matchSelectionEnd = position + length;
        const first = editor.positionToRectangle(position);
        const last = editor.positionToRectangle(position + length);
        const matchRight = last.y === first.y ? Math.max(first.x, last.x) : editor.width;
        const panelBottom = findBar.height + Theme.entryViewerFindTopInset;
        dockForMatch = editor.mapToItem(editorBody, matchRight, 0).x >= findBar.x
            && first.y + Theme.entryViewerTextTopInset < panelBottom;
        Qt.callLater(() => {
            if (!findVisible || editor.selectionStart !== position || !editorFlickable)
                return;
            const inset = editorBody.docked ? 0 : panelBottom;
            const target = editor.positionToRectangle(position).y - Math.max(inset, editorView.availableHeight / 3);
            editorFlickable.contentY = Math.max(-editorFlickable.topMargin, Math.min(target,
                editorFlickable.contentHeight + editorFlickable.bottomMargin - editorFlickable.height));
        });
    }
    onFindColorChanged: if (document) document.setFindHighlight(findColor)
    onTextReadyChanged: if (textReady) {
        if (!document.paged)
            editor.layoutWidth = editor.width;
        Qt.callLater(root.showInitialText);
    }
    Timer {
        id: findDelay
        property int position: 0
        interval: 140
        onTriggered: root.document.startFind(editor.textDocument, root.findBar.query, position, root.findColor,
            root.findBar.regex, root.findBar.caseSensitive, root.findBar.wholeWord)
    }
    onClosing: event => {
        if (standby) {
            event.accepted = true;
            destroy();
            return;
        }
        event.accepted = closeApproved || document.loading;
        if (event.accepted) {
            destroy();
            document.editorClosed();
        } else {
            Qt.callLater(() => root.beginClose(false));
        }
    }
    Connections {
        target: root.document
        function onChanged() {
            editor.scheduleWidth();
            if (root.document.hexOnly && root.document.fileAvailable && root.hexField && !root.hexField.text.length)
                root.showTextTool("hex");
        }
        function onTimeFound(position: int) {
            if (position < 0) {
                root.scanError = qsTrId("viewer.invalid");
                return;
            }
            root.previousPosition = root.pendingPosition;
            root.showTextTool("");
            editor.cursorPosition = position;
            Qt.callLater(root.revealCursor);
        }
        function onBytesFound(offset: real, length: int) {
            root.selectBytes(root.document.inspectBytes(String(offset), length));
        }
        function onFindChanged() { editor.scheduleWidth(); }
        function onTextReflowed() { editor.restoreAfterReflow(); }
        function onInitialTextAvailable(lineCount) {
            editor.logicalLineCount = lineCount;
            if (lineCount <= 32)
                root.prepareText();
            else
                Qt.callLater(root.prepareText);
        }
        function onReady(internal: bool) {
            if (!internal || !root.document.comic) return;
            const saved = root.document.resumeComic();
            if (saved.page === undefined) return;
            root.restoring = true;
            root.rightToLeft = saved.rtl;
            root.layoutMode = saved.layout;
            root.fit = saved.fit;
            root.selectedZoom = saved.zoom;
            if (saved.page > 0) root.document.goToImage(saved.page);
            root.restoring = false;
        }
        function onPageChanged() {
            if (root.document.imageView) {
                root.turns = 0;
                root.flipped = false;
                if (!root.comparing && !root.document.rememberComic) {
                    root.widthFit = false;
                    root.fit = true;
                }
                root.imageOffset = Qt.point(0, 0);
                root.queueProgress();
                return;
            }
            if (!root.document.loading)
                editor.text = root.document.text;
            editor.textDocument.modified = false;
            editor.cursorPosition = 0;
            if (root.editorFlickable)
                root.editorFlickable.contentY = -root.editorFlickable.topMargin;
            if (findDelay.running)
                findDelay.position = 0;
            gutter.scheduleLayout();
        }
        function onMatchFound(position, length) { root.showMatch(position, length); }
        function onCloseRequested() { root.beginClose(true); }
        function onCloseFinalized() { root.finishClose(); }
        function onSaveFinished(succeeded) {
            if (succeeded) {
                editor.textDocument.modified = false;
                if (root.inspecting) root.showTextTool("");
            }
            if (root.closeAfterSave) {
                root.closeAfterSave = false;
                root.decideClose(succeeded);
            }
        }
    }
    property SaveEntryTextWindow confirm: null
    Component {
        id: confirmationFactory
        SaveEntryTextWindow {
            owner: root
            archiveLocation: root.document.location
            saveAvailable: root.document.canSave
            onDecided: choice => {
                if (choice === 3) {
                    root.decideClose(false);
                    root.document.exportToDisk(root);
                } else if (choice !== 2) root.decideClose(choice === 1);
                else {
                    root.closeAfterSave = true;
                    if (!root.document.save() && root.closeAfterSave) {
                        root.closeAfterSave = false;
                        root.decideClose(false);
                    }
                }
            }
        }
    }
    Shortcut {
        objectName: "entrySaveShortcut"
        sequence: StandardKey.Save
        enabled: root.document.canSave
        onActivated: root.document.save()
    }
    Shortcut {
        objectName: "entryFindShortcut"
        sequence: StandardKey.Find
        enabled: root.canFind || (root.pdf && !!root.panel)
        onActivated: root.pdf ? root.panel.openFind() : root.openFind(false)
    }
    Shortcut {
        objectName: "entryReplaceShortcut"
        sequence: StandardKey.Replace
        enabled: root.canReplace
        onActivated: root.openFind(true)
    }
    Shortcut {
        sequences: [StandardKey.FindNext]
        enabled: (root.canFind && root.findVisible) || (root.pdf && !!root.panel && root.panel.finding)
        onActivated: root.document.moveMatch(true)
    }
    Shortcut {
        sequences: [StandardKey.FindPrevious]
        enabled: (root.canFind && root.findVisible) || (root.pdf && !!root.panel && root.panel.finding)
        onActivated: root.document.moveMatch(false)
    }
    Shortcut {
        sequence: "Escape"
        enabled: (root.canFind && root.findVisible) || (root.pdf && !!root.panel && root.panel.finding)
        onActivated: root.pdf ? root.panel.closeFind() : root.closeFind()
    }
    BorderImage {
        anchors.fill: parent
        visible: root.frameInset > 0
        source: visible ? "qrc:/xdzip/assets/frame/linux-" + (Theme.dark ? "dark" : "light") + ".png" : ""
        border.left: Theme.mainLinuxShadowInset + Theme.mainLinuxCornerRadius
        border.top: border.left; border.right: border.left; border.bottom: border.left
    }
    Rectangle {
        id: client
        anchors.fill: parent
        anchors.margins: root.frameInset
        color: Theme.surface
        radius: root.restoredFrame ? Theme.mainLinuxCornerRadius : 0
        border.color: Theme.menuBorder
        border.width: root.restoredFrame ? Theme.mainLinuxOutlineWidth : 0

        component Divider: Rectangle {
            visible: !root.immersive
            implicitHeight: 1
            Layout.fillWidth: true
            color: Theme.border
        }
        component FooterDivider: Rectangle {
            Layout.leftMargin: Theme.entryViewerFooterDividerMargin
            Layout.rightMargin: Theme.entryViewerFooterDividerMargin
            implicitWidth: Theme.entryViewerFooterDividerWidth
            implicitHeight: Theme.entryViewerFooterDividerHeight
            color: Theme.border
        }
        component FooterValue: Text {
            color: Theme.textSecondary
            font.pixelSize: Theme.mainStatusSize
        }
        component FooterNumber: FooterValue {
            id: numberLabel
            readonly property rect ink: UiFonts.visualTextBounds(text, font, width, false)
            readonly property real centeredY: (pdfFooter.height - ink.height) / 2 - ink.y
            transform: Translate {
                y: numberLabel.ink.height > 0
                    ? (pdfFooter.shareBaseline ? pdfFooter.numberY : numberLabel.centeredY) - numberLabel.y
                    : 0
            }
        }
        component PageSurface: EntryImageSurface {
            id: panel
            required property int pageIndex
            property bool thumbnailOnly: false
            readonly property bool loadingThumbnail: {
                const revision = root.document.previewRevision;
                return thumbnailOnly && visible && root.document.thumbnailPending(pageIndex);
            }
            image: {
                const revision = root.document.previewRevision;
                return thumbnailOnly ? root.document.thumbnailImage(pageIndex) : root.document.pageImage(pageIndex);
            }
            scaleFactor: pixelSize.width && pixelSize.height
                ? Math.min(width / pixelSize.width, height / pixelSize.height) : 1
            Text {
                anchors.centerIn: parent
                visible: !panel.loadingThumbnail && !panel.pixelSize.width
                    && panel.pageIndex >= 0 && panel.pageIndex < root.document.imageCount
                text: String(panel.pageIndex + 1)
                font.pixelSize: Theme.mainBodySize
                color: Theme.textSecondary
            }
            BusyIndicator {
                anchors.centerIn: parent
                width: Theme.contentPreviewSpinnerSize
                height: width
                visible: panel.loadingThumbnail
                running: visible
                Accessible.name: qsTrId("preview.loading")
            }
        }
        component ViewerButton: Button {
            id: iconButton
            required property string asset
            property bool vectorIcon: false
            property bool floating: false
            padding: 0
            implicitWidth: Theme.mainTabControlSize
            implicitHeight: implicitWidth
            hoverEnabled: true
            focusPolicy: Qt.StrongFocus
            Accessible.name: text
            background: Rectangle {
                color: !iconButton.enabled ? "transparent" : iconButton.down ? Theme.controlPressed
                    : iconButton.hovered ? Theme.controlHover : iconButton.floating ? Theme.menuSurface : "transparent"
                radius: iconButton.floating ? Theme.menuRadius : Theme.mainControlRadius
                border.width: iconButton.visualFocus || iconButton.floating ? 1 : 0
                border.color: iconButton.visualFocus ? Theme.accentInk : Theme.menuBorder
            }
            contentItem: Item {
                UiIcon {
                    anchors.centerIn: parent
                    width: Theme.mainCaptionIconSize
                    height: width
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + iconButton.asset
                        + (iconButton.vectorIcon ? ".svg" : ".png")
                    opacity: iconButton.enabled ? 1 : 0.35
                }
            }
            CommandTooltip { requested: iconButton.hovered && !iconButton.down; text: iconButton.text }
        }
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: client.border.width
            spacing: 0
            Rectangle {
                id: titleBar
                visible: !root.immersive
                objectName: "archiveTitlebar"
                Layout.fillWidth: true
                Layout.preferredHeight: Theme.mainTitleHeight
                color: Theme.canvas
                radius: client.radius
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width; height: titleBar.radius
                    color: titleBar.color
                }
                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton
                    DragHandler { target: null; onActiveChanged: if (active) root.startSystemMove() }
                    onDoubleClicked: root.toggleMaximization()
                }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: root.integratedTitlebar ? Theme.mainBrandMacX : Theme.mainStatusbarHorizontalInset
                    anchors.rightMargin: root.captionButtons && !root.framed ? 0 : Theme.mainLinuxCaptionRightInset
                    spacing: Theme.mainToolbarContentGap
                    Item {
                        Layout.preferredWidth: root.compact ? Theme.titlebarWordmarkHeight : brand.implicitWidth
                        Layout.preferredHeight: brand.implicitHeight
                        clip: true
                        BrandWordmark {
                            id: brand
                            iconHeight: root.compact ? Theme.titlebarWordmarkHeight / Theme.fontScale
                                                     : Theme.titlebarWordmarkHeight
                        }
                    }
                    OperationPathText {
                        Layout.fillWidth: true
                        Layout.leftMargin: Theme.mainToolbarContentGap
                        text: root.document.filename
                        textFormat: Text.PlainText
                        elide: Text.ElideMiddle
                        Accessible.name: text
                        color: Theme.text
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.mainHeaderSize
                        font.weight: Font.DemiBold
                    }
                    Rectangle { visible: root.document.dirty; implicitWidth: 7; implicitHeight: 7; radius: 4; color: Theme.accentInk }
                    ViewerButton {
                        visible: root.document.imageView && !root.compact
                        enabled: root.document.contentReady
                        asset: "entry-zoom-out"; text: qsTrId("entryView.zoomOut")
                        onClicked: root.zoom(0.8)
                    }
                    ViewerButton {
                        visible: root.document.imageView && !root.compact
                        enabled: root.document.contentReady
                        asset: "entry-zoom-in"; text: qsTrId("entryView.zoomIn")
                        onClicked: root.zoom(1.25)
                    }
                    ViewerButton {
                        visible: root.document.imageView
                        enabled: root.document.contentReady
                        objectName: "entryRotateLeft"
                        asset: "entry-rotate-left"; text: qsTrId("entryView.rotateLeft")
                        onClicked: root.rotate(-1)
                    }
                    ViewerButton {
                        visible: root.document.imageView
                        enabled: root.document.contentReady
                        objectName: "entryRotateRight"
                        asset: "entry-rotate-right"; text: qsTrId("entryView.rotateRight")
                        onClicked: root.rotate(1)
                    }
                    ViewerButton {
                        visible: root.pdf
                        enabled: !!root.panel
                        objectName: "pdfSearch"
                        asset: "search"; text: qsTrId("entryView.find")
                        onClicked: root.panel.openFind()
                    }
                    ViewerButton {
                        asset: "entry-export"; text: qsTrId("entryView.export")
                        objectName: "entryExport"
                        enabled: root.document.fileAvailable && !root.document.busy && !root.document.reflowing
                        onClicked: root.document.exportToDisk(root)
                    }
                    ViewerButton {
                        visible: root.document.writable
                        objectName: "entrySave"
                        asset: "entry-save"; text: qsTrId("entryView.save")
                        enabled: root.document.canSave
                        onClicked: root.document.save()
                    }
                    ViewerButton {
                        id: more
                        readonly property Component menuFactory: root.document.imageView ? imageMenu
                            : root.pdf ? pdfMenu : root.inPreview ? previewMenu : textMenu
                        onMenuFactoryChanged: {
                            if (menu) {
                                menu.close();
                                menu.destroy();
                                menu = null;
                            }
                        }
                        objectName: "entryMore"
                        enabled: !root.document.loading && !root.document.reflowing
                        asset: "more"; text: qsTrId("entryView.more")
                        property CommandMenu menu: null
                        onClicked: {
                            if (!menu)
                                menu = menuFactory.createObject(titleBar) as CommandMenu;
                            if (menu)
                                menu.popup(more, more.width - menu.width, more.height + Theme.mainPopupGap);
                        }
                    }
                    Rectangle {
                        visible: root.captionButtons
                        Layout.leftMargin: Theme.mainToolbarContentGap
                        implicitWidth: 1; implicitHeight: Theme.mainCaptionIconSize
                        color: Theme.border
                    }
                    Row {
                        visible: root.captionButtons
                        Layout.fillHeight: true
                        WindowCaptionButton {
                            objectName: "entryMinimizeWindow"
                            height: parent.height; linuxStyle: root.framed
                            captionAction: "minimize"; text: qsTrId("window.minimize")
                            onClicked: root.showMinimized()
                        }
                        WindowCaptionButton {
                            objectName: "entryMaximizeWindow"
                            height: parent.height; linuxStyle: root.framed
                            captionAction: root.visibility === Window.Maximized ? "restore" : "maximize"
                            text: root.visibility === Window.Maximized ? qsTrId("window.restore") : qsTrId("window.maximize")
                            onClicked: root.toggleMaximization()
                        }
                        WindowCaptionButton {
                            objectName: "entryCloseWindow"
                            height: parent.height; linuxStyle: root.framed
                            captionAction: "close"; text: qsTrId("window.close")
                            onClicked: root.close()
                        }
                    }
                }
                component PreviousCommand: CommandMenuItem {
                    commandVisible: !root.document.hexOnly
                    enabled: root.canStep
                    text: qsTrId("viewer.previousFile")
                    shortcutLabel: "Alt+Left"
                    onTriggered: root.document.stepFile(-1)
                }
                component NextCommand: CommandMenuItem {
                    commandVisible: !root.document.hexOnly
                    enabled: root.canStep
                    text: qsTrId("viewer.nextFile")
                    shortcutLabel: "Alt+Right"
                    onTriggered: root.document.stepFile(1)
                }
                component WidthCommand: CommandMenuItem {
                    enabled: root.canZoom
                    text: qsTrId("viewer.width")
                    shortcutLabel: "Ctrl+2"
                    onTriggered: root.changeZoom("width", 1)
                }
                component ZoomMenu: CommandMenu {
                    title: qsTrId("desktop.zoom")
                    CommandMenuItem {
                        text: qsTrId("entryView.zoomIn"); shortcutLabel: "Ctrl++"
                        enabled: root.canZoom; onTriggered: root.zoom(1.25)
                    }
                    CommandMenuItem {
                        text: qsTrId("entryView.zoomOut"); shortcutLabel: "Ctrl+-"
                        enabled: root.canZoom; onTriggered: root.zoom(0.8)
                    }
                    CommandMenuItem {
                        text: qsTrId("entryView.actual"); shortcutLabel: "Ctrl+1"
                        enabled: root.canZoom; onTriggered: root.changeZoom("actual", 1)
                    }
                    WidthCommand {}
                    CommandMenuItem {
                        text: qsTrId("viewer.resetZoom"); shortcutLabel: "Ctrl+0"
                        enabled: root.canZoom; onTriggered: root.changeZoom("reset", 1)
                    }
                }
                component OpenAssociatedCommand: CommandMenuItem {
                    objectName: "entryOpenAssociated"
                    asset: "entry-open-system"; text: qsTrId("entryView.systemOpen")
                    enabled: root.document.fileAvailable && !root.document.busy
                    onTriggered: root.document.openAssociated()
                }
                Component {
                    id: previewMenu
                    CommandMenu {
                        CommandMenuItem {
                            objectName: "previewSource"
                            text: qsTrId("doc.source")
                            onTriggered: root.returnToSource(-1)
                        }
                        CommandMenuItem {
                            text: qsTrId("preview.refresh")
                            enabled: !!root.panel && root.panel.ready
                            onTriggered: root.panel.run()
                        }
                        CommandMenuSeparator {}
                        ZoomMenu {}
                        PreviousCommand {}
                        NextCommand {}
                        OpenAssociatedCommand {}
                    }
                }
                Component {
                    id: pdfMenu
                    CommandMenu {
                        ButtonGroup { id: pdfLayoutGroup }
                        ButtonGroup { id: pdfContentGroup }
                        CommandMenuItem {
                            objectName: "pdfFind"
                            asset: "search"; text: qsTrId("entryView.find")
                            enabled: !!root.panel
                            onTriggered: root.panel.openFind()
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            objectName: "pdfContinuous"
                            ButtonGroup.group: pdfLayoutGroup
                            text: qsTrId("doc.continuous")
                            enabled: !!root.panel && root.panel.ready
                            checkable: true
                            checked: !!root.panel && root.panel.continuous
                            onTriggered: root.panel.changeView(false, root.panel.plain)
                        }
                        CommandMenuItem {
                            objectName: "pdfSingle"
                            ButtonGroup.group: pdfLayoutGroup
                            text: qsTrId("doc.single")
                            enabled: !!root.panel && root.panel.ready
                            checkable: true
                            checked: !!root.panel && !root.panel.continuous
                            onTriggered: root.panel.changeView(true, root.panel.plain)
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            objectName: "pdfOriginal"
                            ButtonGroup.group: pdfContentGroup
                            text: qsTrId("doc.pageView")
                            enabled: !!root.panel && root.panel.ready
                            checkable: true
                            checked: !!root.panel && !root.panel.plain
                            onTriggered: root.panel.changeView(!root.panel.continuous, false)
                        }
                        CommandMenuItem {
                            objectName: "pdfPlain"
                            ButtonGroup.group: pdfContentGroup
                            text: qsTrId("doc.plain")
                            enabled: !!root.panel && root.panel.ready
                            checkable: true
                            checked: !!root.panel && root.panel.plain
                            onTriggered: root.panel.changeView(!root.panel.continuous, true)
                        }
                        CommandMenuSeparator {}
                        ZoomMenu {}
                        PreviousCommand {}
                        NextCommand {}
                        OpenAssociatedCommand {}
                    }
                }
                Component {
                    id: textMenu
                    CommandMenu {
                        CommandMenuItem {
                            enabled: root.canFind
                            asset: "search"; text: qsTrId("entryView.find")
                            onTriggered: root.openFind(false)
                        }
                        CommandMenuItem {
                            commandVisible: root.document.writable
                            enabled: root.canReplace
                            text: qsTrId("entryView.replace")
                            onTriggered: root.openFind(true)
                        }
                        CommandMenuItem {
                            objectName: "editorJump"
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("editor.jump")
                            shortcutLabel: "Ctrl+G"
                            onTriggered: root.showTextTool("line")
                        }
                        CommandMenuItem {
                            objectName: "viewerTime"
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("viewer.time")
                            onTriggered: root.showTextTool("time")
                        }
                        CommandMenuItem {
                            objectName: "viewerKeywords"
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("viewer.keywords")
                            onTriggered: root.showTextTool("keywords")
                        }
                        CommandMenuItem {
                            commandVisible: !root.document.hexOnly && !!root.previousPosition
                            text: qsTrId("viewer.back")
                            onTriggered: root.goBack()
                        }
                        CommandMenuItem {
                            objectName: "editorReadAs"
                            commandVisible: !root.document.hexOnly
                            enabled: root.document.fileAvailable && !root.document.busy && !root.document.dirty
                            text: qsTrId("editor.read")
                            onTriggered: root.showTextTool("read")
                        }
                        CommandMenuItem {
                            objectName: "editorWriteAs"
                            commandVisible: root.document.writable
                            enabled: !root.document.busy
                            text: qsTrId("editor.write")
                            onTriggered: root.showTextTool("write")
                        }
                        CommandMenuItem {
                            objectName: "editorHighlight"
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("editor.syntax")
                            checkable: true
                            checked: root.syntax
                            onTriggered: {
                                root.syntax = checked;
                                gutter.scheduleLayout();
                            }
                        }
                        CommandMenuItem {
                            objectName: "editorFormatJson"
                            commandVisible: root.document.writable
                            enabled: root.canReplace
                            text: qsTrId("editor.json")
                            onTriggered: {
                                if (root.findVisible) root.closeFind();
                                root.document.formatJson();
                            }
                        }
                        CommandMenuItem {
                            objectName: "editorCompare"
                            commandVisible: root.document.writable
                            enabled: root.document.dirty && !root.document.busy
                            text: qsTrId("editor.diff")
                            onTriggered: root.showTextTool("diff")
                        }
                        CommandMenuItem {
                            objectName: "editorHex"
                            commandVisible: !root.document.hexOnly
                            enabled: root.document.fileAvailable && !root.document.busy
                            text: qsTrId("editor.hex")
                            checkable: true
                            checked: root.textTool === "hex"
                            onTriggered: root.showTextTool(checked ? "hex" : "")
                        }
                        CommandMenuItem {
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("entryView.wrap")
                            checkable: true; checked: root.wrapText
                            onTriggered: root.wrapText = checked
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            commandVisible: !root.document.hexOnly
                            enabled: root.canFind
                            text: qsTrId("viewer.rememberText")
                            checkable: true
                            checked: root.document.rememberText
                            onTriggered: root.document.textPreference(checked, false)
                        }
                        CommandMenuItem {
                            commandVisible: !root.document.hexOnly
                            text: qsTrId("viewer.clearText")
                            onTriggered: root.document.textPreference(false, true)
                        }
                        PreviousCommand {}
                        NextCommand {}
                        OpenAssociatedCommand {}
                    }
                }
                Component {
                    id: imageMenu
                    CommandMenu {
                        CommandMenuItem {
                            commandVisible: root.compact
                            enabled: root.document.contentReady
                            asset: "entry-zoom-out"; text: qsTrId("entryView.zoomOut")
                            onTriggered: root.zoom(0.8)
                        }
                        CommandMenuItem {
                            commandVisible: root.compact
                            enabled: root.document.contentReady
                            asset: "entry-zoom-in"; text: qsTrId("entryView.zoomIn")
                            onTriggered: root.zoom(1.25)
                        }
                        CommandMenuItem {
                            enabled: root.document.contentReady
                            checkable: true; checked: root.fit; text: qsTrId("entryView.fit")
                            shortcutLabel: "Ctrl+0"
                            onTriggered: root.setFit()
                        }
                        CommandMenuItem {
                            enabled: root.document.contentReady
                            objectName: "entryActualScale"
                            text: qsTrId("entryView.actual")
                            shortcutLabel: "Ctrl+1"
                            onTriggered: root.changeZoom("actual", 1)
                        }
                        WidthCommand {}
                        CommandMenuItem {
                            objectName: "viewerMirror"
                            enabled: root.document.contentReady
                            text: qsTrId("viewer.mirror")
                            checkable: true; checked: root.flipped && !root.reading
                            onTriggered: { root.layoutMode = 0; root.flipped = checked; }
                        }
                        CommandMenuItem {
                            objectName: "viewerExif"
                            text: qsTrId("viewer.exif")
                            checkable: true; checked: root.showExif
                            onTriggered: root.showExif = checked
                        }
                        CommandMenuItem {
                            objectName: "viewerCompare"
                            commandVisible: root.sequence || root.comparing
                            enabled: root.comparing || (root.document.canNavigateImages && !root.document.imagePending)
                            text: qsTrId("viewer.compare")
                            checkable: true; checked: root.comparing
                            onTriggered: root.compareImages()
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            objectName: "readerFullScreenMenu"
                            text: qsTrId("reader.fullScreen")
                            shortcutLabel: "F11"
                            onTriggered: root.toggleFullScreen()
                        }
                        CommandMenuItem {
                            objectName: "readerSlideshow"
                            commandVisible: root.sequence
                            enabled: root.document.canNavigateImages
                            checkable: true; checked: root.slideshow
                            text: qsTrId("reader.slideshow")
                            onTriggered: root.slideshow = checked
                        }
                        CommandMenu {
                            objectName: "readerModeMenu"
                            commandVisible: root.sequence
                            title: qsTrId("reader.layout")
                            CommandMenuItem {
                                objectName: "readerSingle"
                                text: qsTrId("reader.single")
                                checkable: true; checked: root.layoutMode === 0
                                onTriggered: root.layoutMode = 0
                            }
                            CommandMenuItem {
                                objectName: "readerContinuous"
                                text: qsTrId("reader.continuous")
                                checkable: true; checked: root.continuous
                                onTriggered: root.layoutMode = 1
                            }
                            CommandMenuItem {
                                objectName: "readerSpread"
                                text: qsTrId("reader.spread")
                                checkable: true; checked: root.spread
                                onTriggered: root.layoutMode = 2
                            }
                            CommandMenuSeparator {}
                            CommandMenuItem {
                                objectName: "readerRightToLeft"
                                text: qsTrId("reader.rightToLeft")
                                checkable: true; checked: root.rightToLeft
                                onTriggered: root.rightToLeft = checked
                            }
                            CommandMenuItem {
                                objectName: "viewerRemember"
                                commandVisible: root.document.comic
                                text: qsTrId("viewer.remember")
                                checkable: true; checked: root.document.rememberComic
                                onTriggered: {
                                    saveProgress.stop();
                                    if (root.document.comicPreference(checked, false) && root.document.rememberComic)
                                        root.storeProgress();
                                }
                            }
                            CommandMenuItem {
                                objectName: "viewerClear"
                                commandVisible: root.document.comic
                                text: qsTrId("viewer.clear")
                                onTriggered: {
                                    saveProgress.stop();
                                    root.document.comicPreference(false, true);
                                }
                            }
                        }
                        CommandMenuSeparator {}
                        PreviousCommand {}
                        NextCommand {}
                        OpenAssociatedCommand {}
                    }
                }
            }
            Divider {}
            Rectangle {
                Layout.fillWidth: true
                visible: !root.immersive
                Layout.preferredHeight: Math.max(36, locationLabel.implicitHeight + 12, previewToggle.visible ? previewToggle.implicitHeight + Theme.entryViewerFooterGap : 0)
                color: Theme.sidebar
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Theme.mainStatusbarHorizontalInset
                    anchors.rightMargin: anchors.leftMargin
                    OperationPathText {
                        id: locationLabel
                        Layout.fillWidth: true
                        text: root.document.location; textFormat: Text.PlainText
                        color: Theme.textSecondary
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.mainStatusSize
                        elide: Text.ElideMiddle
                    }
                    Text {
                        visible: text.length > 0
                        color: Theme.textSecondary
                        font.pixelSize: Theme.mainStatusSize
                        text: root.inPreview ? "" : root.document.readOnlyReason; textFormat: Text.PlainText
                    }
                    OperationButton {
                        id: previewToggle
                        objectName: "documentPreviewToggle"
                        visible: !root.pdf && root.document.documentKind.length > 0 && root.textReady
                        text: root.previewing ? qsTrId("doc.source") : qsTrId("plan.preview")
                        onClicked: {
                            if (root.previewing) {
                                root.returnToSource(-1);
                            } else {
                                if (root.findVisible) root.closeFind();
                                root.showTextTool("");
                                root.previewing = true;
                            }
                        }
                    }
                }
            }
            Divider {}
            Text {
                visible: (root.document.imageView || root.inPreview) && text.length > 0
                Layout.fillWidth: true
                Layout.margins: Theme.mainStatusbarHorizontalInset
                text: root.document.message
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Theme.menuDanger
                font.pixelSize: Theme.mainStatusSize
                Accessible.role: Accessible.AlertMessage
            }
            RowLayout {
                visible: root.document.imageView && root.showExif && !root.immersive
                Layout.fillWidth: true
                Layout.leftMargin: Theme.mainStatusbarHorizontalInset
                Layout.rightMargin: Theme.mainStatusbarHorizontalInset
                spacing: Theme.mainToolbarContentGap
                Text {
                    text: "EXIF"
                    font.pixelSize: Theme.mainStatusSize
                    color: Theme.textSecondary
                }
                Text {
                    Layout.fillWidth: true
                    text: root.document.exif || qsTrId("viewer.noExif")
                    textFormat: Text.PlainText
                    wrapMode: Text.WrapAnywhere
                    color: Theme.text
                    font.pixelSize: Theme.mainStatusSize
                }
                ViewerButton {
                    asset: "close"; text: qsTrId("ui.3fd47edce45b")
                    onClicked: root.showExif = false
                }
            }
            Rectangle {
                visible: root.comparing
                Layout.fillWidth: true
                implicitHeight: Theme.mainTabControlSize
                color: Theme.dark ? Theme.canvas : Theme.sidebar
                Repeater {
                    model: root.comparing ? 2 : 0
                    Item {
                        required property int index
                        width: root.paneWidth
                        height: parent.height
                        x: index === 0 ? 0 : parent.width - width
                        OperationPathText {
                            anchors.centerIn: parent
                            width: parent.width - Theme.mainTabControlSize * 2
                            text: parent.index === 0 ? root.pinnedName : root.document.pageName(root.document.imageIndex)
                            horizontalAlignment: Text.AlignHCenter
                            textFormat: Text.PlainText
                            elide: Text.ElideMiddle
                            font.pixelSize: Theme.mainStatusSize
                            color: Theme.text
                        }
                        ViewerButton {
                            visible: parent.index === 1
                            anchors.right: parent.right
                            asset: "close"; text: qsTrId("ui.3fd47edce45b")
                            onClicked: root.compareImages()
                        }
                    }
                }
            }
            Loader {
                id: toolLoader
                active: root.document.hexOnly
                visible: root.inlineTextTool && root.document.fileAvailable
                Layout.fillWidth: true
                Layout.leftMargin: Theme.mainStatusbarHorizontalInset
                Layout.rightMargin: Theme.mainStatusbarHorizontalInset
                Layout.topMargin: Theme.mainToolbarContentGap
                Layout.bottomMargin: Theme.mainToolbarContentGap
                sourceComponent: RowLayout {
                    spacing: Theme.mainToolbarContentGap
                    Text {
                        id: toolLabel
                        visible: root.inspecting && (root.textTool !== "diff" || !encodingChange.visible || !root.compact)
                        font.weight: root.textTool === "diff" ? Font.DemiBold : Font.Normal
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        color: Theme.text
                        font.pixelSize: Theme.mainToolbarSize
                        wrapMode: Text.Wrap
                        text: root.textTool === "hex" ? qsTrId("editor.savedBytes") : qsTrId("editor.diff")
                    }
                    RowLayout {
                        id: encodingChange
                        visible: root.textTool === "diff" && root.document.inputFormat !== root.document.outputFormat
                        Layout.fillWidth: root.compact
                        Layout.rightMargin: Theme.mainToolbarContentGap
                        spacing: Theme.mainToolbarContentGap
                        readonly property bool captions: client.width >= Theme.entryViewerFindDockWidth * Theme.fontScale
                        Text {
                            visible: encodingChange.captions
                            text: qsTrId("editor.originalCodec")
                            color: Theme.textSecondary
                            font.pixelSize: Theme.mainStatusSize
                        }
                        CommandMenuTag {
                            objectName: "reviewOriginalCodec"
                            text: root.document.encodings()[root.document.inputFormat] || ""
                            ink: Theme.textSecondary
                            Accessible.name: qsTrId("editor.originalCodec") + " " + text
                        }
                        UiIcon {
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "arrow-right.png"
                            Layout.preferredWidth: Theme.mainViewIconSize
                            Layout.preferredHeight: Theme.mainViewIconSize
                        }
                        Text {
                            visible: encodingChange.captions
                            text: qsTrId("editor.saveCodec")
                            color: Theme.textSecondary
                            font.pixelSize: Theme.mainStatusSize
                        }
                        CommandMenuTag {
                            objectName: "reviewSaveCodec"
                            text: root.document.encoding
                            Accessible.name: qsTrId("editor.saveCodec") + " " + text
                        }
                        Item { visible: root.compact; Layout.fillWidth: true }
                    }
                    OperationField {
                        id: logInputField
                        objectName: "viewerLogInput"
                        visible: root.logInput
                        Layout.fillWidth: true
                        maximumLength: 512
                        alignCapHeight: true
                        placeholderText: root.textTool === "keywords" ? qsTrId("viewer.wordsHint") : "HH:mm:ss, YYYY-MM-DD HH:mm:ss"
                        Accessible.name: root.textTool === "keywords" ? qsTrId("viewer.keywords") : qsTrId("viewer.time")
                        property string tool: root.textTool
                        function prepare() {
                            if (tool !== "keywords" && tool !== "time") return;
                            text = root.textTool === "keywords" ? root.keywordText : "";
                            Qt.callLater(() => logInputField.forceActiveFocus());
                        }
                        onToolChanged: prepare()
                        onTextEdited: { root.document.cancelScan(); root.scanError = ""; }
                        onAccepted: root.applyLog(text)
                    }
                    OperationButton {
                        visible: root.logInput
                        text: root.document.scanning ? qsTrId("common.cancel") : qsTrId("editor.apply")
                        onClicked: root.document.scanning ? root.document.cancelScan() : root.applyLog(logInputField.text)
                    }
                    ViewerButton {
                        visible: root.textTool === "hex"
                        asset: "chevron-right"; rotation: 180; text: qsTrId("entryView.previous")
                        enabled: root.bytePage > 0
                        onClicked: root.turnBytes(-1)
                    }
                    FooterValue {
                        visible: root.textTool === "hex"
                        text: String(root.bytePage + 1) + " / " + root.document.hexPages
                    }
                    ViewerButton {
                        visible: root.textTool === "hex"
                        asset: "chevron-right"; text: qsTrId("entryView.next")
                        enabled: root.bytePage + 1 < root.document.hexPages
                        onClicked: root.turnBytes(1)
                    }
                    OperationButton {
                        objectName: "editorReturn"
                        visible: root.textTool !== "hex"
                        text: qsTrId("editor.back")
                        onClicked: root.showTextTool("")
                    }
                    ArchiveAction {
                        objectName: "editorHexClose"
                        visible: root.textTool === "hex" && !root.document.hexOnly
                        implicitWidth: Theme.mainTabControlSize
                        implicitHeight: Theme.mainTabControlSize
                        asset: "close"
                        explanation: qsTrId("shell.close")
                        Accessible.name: explanation
                        onClicked: root.showTextTool("")
                    }
                }
            }
            Divider { visible: root.inlineTextTool && root.document.fileAvailable }
            Rectangle {
                visible: root.textTool === "diff" && root.document.fileAvailable
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: Theme.surface
                ListView {
                    id: review
                    objectName: "editorReview"
                    anchors.fill: parent
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    Accessible.name: qsTrId("editor.diff")
                    ScrollBar.vertical: ScrollBar {}
                    Keys.onEscapePressed: root.showTextTool("")
                    readonly property color added: Theme.accentPalettes.green[Theme.dark ? "dark" : "light"].accentInk
                    readonly property real gutterWidth: Math.max(Theme.entryViewerLineNumberMinimumWidth,
                        Math.ceil(String(root.document.firstLineNumber + editor.logicalLineCount + count).length * lineNumberMetrics.widestDigit)
                        + 2 * Theme.entryViewerLineNumberHorizontalInset)
                    delegate: Rectangle {
                        id: change
                        required property var modelData
                        readonly property bool added: modelData.kind === "add"
                        readonly property bool removed: modelData.kind === "remove"
                        readonly property color ink: added ? review.added : removed ? Theme.menuDanger : Theme.textSecondary
                        width: review.width
                        height: Math.max(content.implicitHeight, lineNumber.implicitHeight) + Theme.mainToolbarContentGap
                        color: added || removed ? Qt.rgba(ink.r, ink.g, ink.b, 0.075) : Theme.surface
                        Rectangle {
                            width: review.gutterWidth
                            height: parent.height
                            color: Qt.rgba(change.ink.r, change.ink.g, change.ink.b, 0.08)
                            Text {
                                id: lineNumber
                                anchors.right: parent.right
                                anchors.rightMargin: Theme.entryViewerLineNumberHorizontalInset
                                y: Theme.mainToolbarContentGap / 2
                                text: change.modelData.number || ""
                                font: content.font
                                color: change.ink
                            }
                        }
                        Text {
                            x: review.gutterWidth
                            y: lineNumber.y
                            width: Theme.entryViewerLineNumberHorizontalInset * 3
                            horizontalAlignment: Text.AlignHCenter
                            text: change.added ? "+" : change.removed ? "−" : ""
                            font: content.font
                            color: change.ink
                        }
                        TextEdit {
                            id: content
                            anchors.left: parent.left
                            anchors.leftMargin: review.gutterWidth + Theme.entryViewerLineNumberHorizontalInset * 3
                            anchors.right: parent.right
                            anchors.rightMargin: Theme.mainStatusbarHorizontalInset
                            y: lineNumber.y
                            readOnly: true
                            selectByMouse: true
                            wrapMode: TextEdit.Wrap
                            textFormat: TextEdit.PlainText
                            font: root.editorFont
                            text: change.modelData.text
                            Component.onCompleted: UiFonts.prepareReviewText(textDocument)
                            color: Theme.text
                        }
                    }
                }
            }
            Loader {
                active: root.textTool === "hex" && root.document.fileAvailable
                visible: active
                Layout.fillWidth: true
                Layout.leftMargin: Theme.mainStatusbarHorizontalInset
                Layout.rightMargin: Theme.mainStatusbarHorizontalInset
                Layout.topMargin: Theme.mainToolbarContentGap
                Layout.bottomMargin: Theme.mainToolbarContentGap
                sourceComponent: ColumnLayout {
                    spacing: Theme.mainToolbarContentGap
                    RowLayout {
                        spacing: Theme.mainToolbarContentGap
                        OperationSelect {
                            id: byteMode
                            function activateMode(index: int) {
                                currentIndex = index;
                                byteQuery.forceActiveFocus();
                                byteQuery.selectAll();
                            }
                            Shortcut {
                                sequence: StandardKey.Find
                                enabled: byteMode.visible
                                onActivated: byteMode.activateMode(0)
                            }
                            Shortcut {
                                sequence: "Ctrl+G"
                                enabled: byteMode.visible
                                onActivated: byteMode.activateMode(1)
                            }
                            objectName: "viewerByteMode"
                            Layout.preferredWidth: Math.min(Math.ceil(widestOption) + leftPadding + rightPadding + Theme.mainToolbarContentGap,
                                                            (root.width - 2 * (root.frameInset + Theme.mainStatusbarHorizontalInset)) * 0.45)
                            model: [qsTrId("viewer.bytes"), qsTrId("viewer.offset")]
                            Accessible.name: currentText
                            onCurrentIndexChanged: {
                                if (!byteQuery) return;
                                root.document.cancelScan();
                                byteQuery.clear();
                                root.scanError = "";
                                byteQuery.forceActiveFocus();
                            }
                        }
                        OperationField {
                            id: byteQuery
                            objectName: "viewerByteQuery"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            maximumLength: 12288
                            placeholderText: byteMode.currentIndex ? "4096, 0x1000" : "50 4B 03 04"
                            Accessible.name: byteMode.currentText
                            property real from: 0
                            function submit() {
                                if (root.document.scanning) {
                                    root.document.cancelScan();
                                } else if (byteMode.currentIndex) {
                                    root.selectBytes(root.document.inspectBytes(text, 1));
                                } else {
                                    root.scanError = "";
                                    root.document.findBytes(text, from);
                                }
                            }
                            onTextChanged: { from = 0; root.scanError = ""; root.document.cancelScan(); }
                            onAccepted: submit()
                            Connections {
                                target: root.document
                                function onBytesFound(offset: real, length: int) {
                                    byteQuery.from = offset + 1;
                                }
                            }
                        }
                        OperationButton {
                            text: root.document.scanning ? qsTrId("common.cancel")
                                : byteMode.currentIndex ? qsTrId("editor.apply") : qsTrId("entryView.find")
                            onClicked: byteQuery.submit()
                        }
                    }
                    RowLayout {
                        visible: root.byteInfo.offset !== undefined
                        spacing: Theme.mainToolbarContentGap
                        Text {
                            objectName: "viewerByteDetails"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            color: Theme.textSecondary
                            font.pixelSize: Theme.mainStatusSize
                            textFormat: Text.PlainText
                            wrapMode: Text.WrapAnywhere
                            text: !visible ? "" : "0x" + Number(root.byteInfo.offset).toString(16).toUpperCase() +
                                "    " + root.byteInfo.length + " B" + (root.byteInfo.little === undefined ? "" :
                                "    LE  " + root.byteInfo.little + "    BE  " + root.byteInfo.big)
                        }
                        OperationButton {
                            text: qsTrId("desktop.copy")
                            onClicked: root.document.copyBytes(String(root.byteInfo.offset), root.byteInfo.length)
                        }
                    }
                }
            }
            Loader {
                id: hexLoader
                active: root.document.hexOnly
                visible: root.textTool === "hex" && root.document.fileAvailable
                Layout.fillWidth: true
                Layout.fillHeight: true
                sourceComponent: ScrollView {
                    Component.onCompleted: root.hexField = inspection
                    clip: true
                    background: Rectangle { color: Theme.surface }
                    TextArea {
                        id: inspection
                        objectName: "editorInspection"
                        selectionColor: root.byteMatch ? root.findCurrentColor : Theme.accent
                        selectedTextColor: root.byteMatch ? Theme.text : Theme.accentText
                        persistentSelection: true
                        onSelectionStartChanged: root.readSelection()
                        onSelectionEndChanged: root.readSelection()
                        Keys.onEscapePressed: if (!root.document.hexOnly) root.showTextTool("")
                        readOnly: true
                        textFormat: TextEdit.PlainText
                        wrapMode: TextEdit.NoWrap
                        font: root.editorFont
                        color: Theme.text
                        selectByMouse: true
                        padding: Theme.mainStatusbarHorizontalInset
                        background: null
                        Accessible.name: qsTrId("editor.savedBytes")
                    }
                }
            }
            Loader {
                id: previewLoader
                Layout.fillHeight: true
                Layout.fillWidth: true
                active: root.inPreview
                visible: active
                sourceComponent: DocumentPanel {
                    document: root.document
                    editorFont: root.editorFont
                    source: root.pdf ? "" : editor.text
                    initialScroll: root.previewScroll
                    onReadingPositionChanged: root.previewScroll = readingPosition
                    onLocate: offset => root.returnToSource(offset)
                }
            }
            Item {
                id: editorBody
                visible: !root.inPreview && !root.document.imageView && !(root.inspecting && root.document.fileAvailable)
                Layout.fillWidth: true
                Layout.fillHeight: true
                property var reflowPreview: null
                readonly property bool docked: root.findVisible &&
                    (width < Theme.entryViewerFindDockWidth || root.dockForMatch)
                RowLayout {
                    anchors.fill: parent
                    anchors.topMargin: editorBody.docked ? root.findBar.height + 2 * Theme.entryViewerFindTopInset : 0
                    spacing: 0
                    Rectangle {
                        id: gutter
                        objectName: "entryTextLineGutter"
                        readonly property int digits: String(root.document.firstLineNumber + editor.logicalLineCount - 1).length
                        readonly property color highlightColor: Qt.tint(Theme.surface,
                            Qt.rgba(Theme.accentInk.r, Theme.accentInk.g, Theme.accentInk.b, Theme.dark ? 0.16 : 0.08))
                        readonly property var highlightedNumbers: new Set()
                        property real bufferedTop: 0
                        property real bufferedBottom: -1
                        Layout.fillHeight: true
                        Layout.preferredWidth: Math.max(Theme.entryViewerLineNumberMinimumWidth,
                            Math.ceil(digits * lineNumberMetrics.widestDigit)
                            + 2 * Theme.entryViewerLineNumberHorizontalInset)
                        color: Theme.canvas
                        clip: true
                        function scheduleLayout() {
                            Qt.callLater(gutter.remeasure);
                        }
                        function remeasure() {
                            refresh(true);
                        }
                        function measure(line, highlighted) {
                            const first = editor.positionToRectangle(line.position);
                            const last = highlighted && line.endPosition > line.position
                                ? editor.positionToRectangle(line.endPosition) : first;
                            return { number: line.number, position: line.position, endPosition: line.endPosition,
                                rowY: first.y, lineHeight: first.height,
                                rowHeight: Math.max(first.height, last.y + last.height - first.y), highlighted: highlighted };
                        }
                        function setHighlight(number, highlighted) {
                            if (!root.canFind || gutterRows.count === 0)
                                return;
                            const index = number - gutterRows.get(0).number;
                            if (index < 0 || index >= gutterRows.count)
                                return;
                            if (highlighted)
                                highlightedNumbers.add(number);
                            else
                                highlightedNumbers.delete(number);
                            gutterRows.set(index, measure(gutterRows.get(index), highlighted));
                        }
                        function refresh(remeasureRows: bool) {
                            const viewportHeight = editorView.availableHeight;
                            if ((!root.canFind && !root.showingExcerpt) || !visible ||
                                viewportHeight <= 0 || editor.width <= 0)
                                return;
                            const top = Math.max(0, Math.min(editor.contentHeight, root.editorScrollY));
                            const bottom = Math.min(editor.contentHeight, top + viewportHeight);
                            if (!remeasureRows && top >= bufferedTop && bottom <= bufferedBottom)
                                return;

                            bufferedTop = Math.max(0, top - viewportHeight);
                            bufferedBottom = Math.min(editor.contentHeight, bottom + viewportHeight);
                            editor.measuredWidth = root.document.layoutViewport(editor.textDocument, bufferedTop, bufferedBottom);
                            const first = bufferedTop === 0 ? 0 : Math.max(0, editor.positionAt(0, bufferedTop));
                            const last = bufferedBottom === editor.contentHeight ? editor.length :
                                Math.max(first, editor.positionAt(editor.width, bufferedBottom));
                            root.document.highlightCode(editor.textDocument, first, last, root.syntax, Theme.dark);
                            const lines = root.document.lineNumbers(editor.textDocument, first, last);
                            if (lines.length === 0) {
                                gutterRows.clear();
                            } else {
                                const firstNumber = lines[0].number;
                                const lastNumber = lines[lines.length - 1].number;
                                // Preserve delegates in the overlap and lay out only new or changed rows.
                                if (gutterRows.count > 0) {
                                    const before = Math.min(gutterRows.count,
                                        Math.max(0, firstNumber - gutterRows.get(0).number));
                                    if (before > 0)
                                        gutterRows.remove(0, before);
                                }
                                if (gutterRows.count > 0) {
                                    const after = Math.min(gutterRows.count,
                                        Math.max(0, gutterRows.get(gutterRows.count - 1).number - lastNumber));
                                    if (after > 0)
                                        gutterRows.remove(gutterRows.count - after, after);
                                }
                                for (let i = 0; i < lines.length; ++i) {
                                    const line = lines[i];
                                    if (i >= gutterRows.count || gutterRows.get(i).number !== line.number) {
                                        gutterRows.insert(i, measure(line, highlightedNumbers.has(line.number)));
                                    } else if (remeasureRows) {
                                        gutterRows.set(i, measure(line, highlightedNumbers.has(line.number)));
                                    }
                                }
                            }
                            root.document.setFindViewport(first, last);
                        }
                        onVisibleChanged: if (visible) scheduleLayout()
                        Component.onCompleted: scheduleLayout()
                        Connections {
                            target: root
                            function onEditorScrollYChanged() { gutter.refresh(false); }
                        }
                        ListModel { id: gutterRows }
                        FontMetrics {
                            id: lineNumberMetrics
                            font.family: UiFonts.editorFamily || Theme.userDataFontFamily
                            font.pixelSize: editor.font.pixelSize
                            readonly property real widestDigit: {
                                if (font.pixelSize <= 0 || highlightedNumberMetrics.font.pixelSize <= 0)
                                    return 0;
                                let widest = 0;
                                for (const digit of "0123456789")
                                    widest = Math.max(widest, advanceWidth(digit), highlightedNumberMetrics.advanceWidth(digit));
                                return widest;
                            }
                        }
                        FontMetrics {
                            id: highlightedNumberMetrics
                            font.family: lineNumberMetrics.font.family
                            font.pixelSize: lineNumberMetrics.font.pixelSize
                            font.weight: Font.DemiBold
                        }
                        Item {
                            width: parent.width
                            y: -root.editorScrollY
                            Repeater {
                                model: gutterRows
                                delegate: Item {
                                    id: line
                                    required property real number
                                    required property real rowY
                                    required property real lineHeight
                                    required property real rowHeight
                                    required property bool highlighted
                                    y: rowY
                                    width: parent.width
                                    height: rowHeight
                                    Rectangle {
                                        anchors.fill: parent
                                        visible: line.highlighted
                                        color: Theme.selection
                                    }
                                    Button {
                                        id: lineToggle
                                        objectName: "entryTextLineToggle" + line.number
                                        width: parent.width
                                        height: line.lineHeight
                                        padding: 0
                                        leftPadding: Theme.entryViewerLineNumberHorizontalInset
                                        rightPadding: leftPadding
                                        hoverEnabled: true
                                        enabled: root.canFind
                                        checkable: true
                                        checked: line.highlighted
                                        Accessible.role: Accessible.CheckBox
                                        focusPolicy: line.y - root.editorScrollY < gutter.height &&
                                            line.y - root.editorScrollY + height > 0 ? Qt.TabFocus : Qt.NoFocus
                                        Accessible.name: qsTrId("entryView.lineHighlight").arg(line.number)
                                        Accessible.onPressAction: lineToggle.click()
                                        Accessible.onToggleAction: lineToggle.click()
                                        onClicked: gutter.setHighlight(line.number, checked)
                                        ToolTip.visible: hovered && enabled && !down
                                        ToolTip.delay: Theme.hoverDelayMs
                                        ToolTip.text: line.highlighted ? qsTrId("entryView.removeLineHighlight")
                                            : qsTrId("entryView.addLineHighlight")
                                        background: Rectangle {
                                            color: lineToggle.down ? Theme.controlPressed
                                                : lineToggle.hovered ? Theme.controlHover : "transparent"
                                            border.width: lineToggle.visualFocus ? 1 : 0
                                            border.color: Theme.accentInk
                                        }
                                        contentItem: Text {
                                            objectName: "entryTextLineNumber" + line.number
                                            horizontalAlignment: Text.AlignRight
                                            verticalAlignment: Text.AlignVCenter
                                            text: String(line.number)
                                            font: line.highlighted ? highlightedNumberMetrics.font : lineNumberMetrics.font
                                            color: line.highlighted ? Theme.accentInk : Theme.textSecondary
                                            Accessible.ignored: true
                                        }
                                    }
                                    Rectangle {
                                        visible: line.highlighted
                                        anchors.top: parent.top
                                        anchors.bottom: parent.bottom
                                        anchors.topMargin: Theme.entryViewerLineHighlightMarkerInset
                                        anchors.bottomMargin: anchors.topMargin
                                        width: Theme.entryViewerLineHighlightMarkerWidth
                                        color: Theme.accentInk
                                    }
                                }
                            }
                        }
                    }
                    ScrollView {
                        id: editorView
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        background: Rectangle { color: Theme.surface }
                        onAvailableHeightChanged: gutter.scheduleLayout()
                        Flickable {
                            id: textViewport
                            clip: true
                            interactive: root.canFind
                            // Size from the document's wrapped extent without asking TextArea
                            // for an additional layout at its unbounded implicit width.
                            contentWidth: root.wrapText ? width :
                                Math.max(width, Math.max(editor.measuredWidth, editor.contentWidth) + editor.leftPadding + editor.rightPadding)
                            contentHeight: editor.contentHeight
                            topMargin: Theme.entryViewerTextTopInset
                            bottomMargin: Theme.entryViewerTextBottomInset
                            Component.onCompleted: contentY = -topMargin
                            Item {
                                parent: textViewport
                                anchors.fill: parent
                                z: -1
                                clip: true
                                Repeater {
                                    model: gutterRows
                                    delegate: Rectangle {
                                        required property real number
                                        required property real rowY
                                        required property real rowHeight
                                        required property bool highlighted
                                        objectName: "entryTextLineHighlight" + number
                                        x: 0
                                        y: rowY - root.editorScrollY
                                        width: parent.width
                                        height: rowHeight
                                        visible: highlighted
                                        color: gutter.highlightColor
                                    }
                                }
                            }
                            TextArea {
                                id: editor
                                objectName: "entryTextEditor"
                                readonly property bool keepFocusOnEnter: true
                                property int logicalLineCount: 1
                                property real layoutWidth: 0
                                property real measuredWidth: 0
                                readonly property real requestedWidth: textViewport.contentWidth
                                readonly property bool largeDocument: logicalLineCount >= 2000 || length >= 512 * 1024
                                property var beforeReflow: null
                                property bool previewPending: false
                                function readyToReflow(): bool {
                                    return root.canFind && !root.document.busy && !root.document.finding &&
                                        root.visible && root.visibility !== Window.Minimized &&
                                        !inputMethodComposing && !findDelay.running && requestedWidth !== layoutWidth;
                                }
                                function scheduleWidth() {
                                    if (!root.textReady || root.document.paged || root.document.reflowing ||
                                        root.document.busy || !root.visible || root.visibility === Window.Minimized ||
                                        requestedWidth <= 0 || requestedWidth === layoutWidth)
                                        return;
                                    if (!largeDocument) {
                                        layoutWidth = requestedWidth;
                                    } else if (!inputMethodComposing && !root.document.finding && !findDelay.running) {
                                        widthDelay.restart();
                                    }
                                }
                                function cancelWidthChange() {
                                    widthDelay.stop();
                                    beforeReflow = null;
                                    editorBody.reflowPreview = null;
                                }
                                function reflow() {
                                    if (previewPending || !readyToReflow())
                                        return;
                                    previewPending = editorBody.grabToImage(result => {
                                        previewPending = false;
                                        if (!widthDelay.running && readyToReflow())
                                            beginReflow(result);
                                    });
                                    if (!previewPending)
                                        beginReflow(null);
                                }
                                function beginReflow(preview) {
                                    editorBody.reflowPreview = preview;
                                    const first = Math.max(0, positionAt(leftPadding, Math.max(0, textViewport.contentY)));
                                    beforeReflow = { first: first,
                                        dy: textViewport.contentY - positionToRectangle(first).y,
                                        x: textViewport.contentX, cursor: cursorPosition,
                                        start: selectionStart, end: selectionEnd, focus: root.activeFocusItem };
                                    if (!root.document.reflowText(requestedWidth)) {
                                        beforeReflow = null;
                                        editorBody.reflowPreview = null;
                                        layoutWidth = requestedWidth;
                                    }
                                }
                                function restoreAfterReflow() {
                                    editorBody.reflowPreview = null;
                                    const state = beforeReflow;
                                    beforeReflow = null;
                                    if (!state)
                                        return;
                                    if (state.start === state.end)
                                        cursorPosition = state.cursor;
                                    else if (state.cursor === state.start)
                                        select(state.end, state.start);
                                    else
                                        select(state.start, state.end);
                                    if (state.focus && root.active)
                                        state.focus.forceActiveFocus();
                                    textViewport.contentY = Math.max(-textViewport.topMargin, Math.min(
                                        positionToRectangle(state.first).y + state.dy,
                                        textViewport.contentHeight + textViewport.bottomMargin - textViewport.height));
                                    textViewport.contentX = Math.max(0, Math.min(state.x,
                                        textViewport.contentWidth - textViewport.width));
                                    gutter.remeasure();
                                }
                                Timer {
                                    id: widthDelay
                                    interval: 160
                                    onTriggered: editor.reflow()
                                }
                                Connections {
                                    target: root
                                    function onVisibilityChanged() { editor.scheduleWidth(); }
                                }
                                onRequestedWidthChanged: scheduleWidth()
                                onInputMethodComposingChanged: if (!inputMethodComposing) scheduleWidth()
                                readonly property bool matchSelected: root.findVisible &&
                                    selectionStart === root.matchSelectionStart && selectionEnd === root.matchSelectionEnd
                                onContentHeightChanged: gutter.scheduleLayout()
                                onWidthChanged: gutter.scheduleLayout()
                                onFontChanged: gutter.scheduleLayout()
                                onWrapModeChanged: gutter.scheduleLayout()
                                onTextChanged: {
                                    if (root.document.reflowing)
                                        return;
                                    if (!root.document.paged && !root.document.loading) {
                                        root.previousPosition = null;
                                        if (root.textTool === "time") root.document.cancelScan();
                                    }
                                    if (!root.showingExcerpt) logicalLineCount = root.document.lineCount(textDocument);
                                    gutter.scheduleLayout();
                                    if (root.findVisible && !root.document.paged && root.document.findTextChanged())
                                        root.queueFind(cursorPosition);
                                }
                                width: layoutWidth > 0 ? layoutWidth : requestedWidth
                                height: Math.max(textViewport.height, textViewport.contentHeight)
                                onCursorRectangleChanged: root.revealCursor()
                                textFormat: TextEdit.PlainText
                                enabled: root.canFind
                                // The blank control is disabled until ready. Keep its default
                                // edit mode to avoid Qt querying the system clipboard on handoff.
                                readOnly: root.document.busy ||
                                    (root.document.contentReady && !root.document.writable)
                                selectByMouse: true
                                persistentSelection: root.findVisible || largeDocument || root.document.reflowing
                                wrapMode: root.wrapText ? TextEdit.Wrap : TextEdit.NoWrap
                                font: root.editorFont
                                color: Theme.text
                                selectionColor: matchSelected ? root.findCurrentColor : Theme.accent
                                selectedTextColor: matchSelected ? Theme.text : Theme.accentText
                                padding: Theme.mainStatusbarHorizontalInset
                                topPadding: 0
                                bottomPadding: 0
                                background: null
                                Accessible.name: qsTrId("entryView.textEditor")
                                Connections {
                                    target: editor.textDocument
                                    function onModifiedChanged() {
                                        if (!root.document.reflowing)
                                            root.document.setDirty(editor.textDocument.modified);
                                    }
                                }
                            }
                        }
                    }
                }
                component FloatingToolLoader: Loader {
                    active: false
                    anchors.top: parent.top
                    anchors.right: parent.right
                    anchors.topMargin: Theme.entryViewerFindTopInset
                    anchors.rightMargin: Theme.entryViewerFindSideInset
                    width: Math.min(implicitWidth, parent.width - 2 * anchors.rightMargin)
                    height: implicitHeight
                }
                FloatingToolLoader {
                    id: encodingLoader
                    visible: root.selectingCodec && root.document.fileAvailable
                    sourceComponent: EntryEncodingBar {
                        id: codecBar
                        objectName: "editorEncodingBar"
                        Component.onCompleted: root.encodingBar = codecBar
                        label: root.textTool === "read" ? qsTrId("editor.read") : qsTrId("editor.write")
                        canApply: root.textTool === "read" ? !root.document.dirty : root.document.writable
                        onApplyRequested: index => {
                            const reading = root.textTool === "read";
                            root.showTextTool("");
                            if (reading) root.document.reopenText(index);
                            else root.document.setOutputFormat(index);
                        }
                        onDismiss: root.showTextTool("")
                    }
                }
                FloatingToolLoader {
                    id: lineLoader
                    visible: root.textTool === "line" && root.document.fileAvailable
                    sourceComponent: EntryFloatingBar {
                        id: lineBar
                        objectName: "editorLineBar"
                        closeObjectName: "editorLineClose"
                        closeName: qsTrId("shell.close")
                        implicitWidth: Theme.entryViewerLineBarWidth * Theme.fontScale
                        implicitHeight: controlHeight + 2 * Theme.entryViewerFindPanelInset
                        onDismiss: root.showTextTool("")

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: Theme.entryViewerFindPanelInset
                            spacing: Theme.entryViewerFindGap
                            EntryFloatingField {
                                id: lineInput
                                objectName: "editorLineNumber"
                                Component.onCompleted: root.jumpField = lineInput
                                readonly property bool keepFocusOnEnter: root.invalidLine || !acceptableInput
                                Layout.fillWidth: true
                                implicitHeight: lineBar.controlHeight
                                placeholderText: qsTrId("editor.jump")
                                inputMethodHints: Qt.ImhDigitsOnly
                                validator: IntValidator { bottom: 1; top: 2147483647 }
                                invalid: root.invalidLine
                                onTextChanged: root.invalidLine = false
                                onAccepted: root.seekLine()
                                Accessible.name: placeholderText
                                Accessible.description: invalid ? qsTrId("editor.invalidLine") : ""
                            }
                            ArchiveAction {
                                id: jumpButton
                                objectName: lineBar.visible ? "editorApply" : ""
                                implicitWidth: Theme.mainTabControlSize
                                implicitHeight: lineBar.controlHeight
                                enabled: lineInput.acceptableInput
                                asset: "arrow-right"
                                explanation: qsTrId("editor.jump")
                                Accessible.name: explanation
                                onClicked: root.seekLine()
                                containmentMask: QtObject {
                                    function contains(p: point): bool { return lineBar.containsActionPoint(jumpButton, p); }
                                }
                            }
                        }
                    }
                }
                Component {
                    id: findFactory
                    EntryFindBar {
                        visible: root.findVisible
                        enabled: root.canFind
                        anchors.top: parent.top
                        anchors.right: parent.right
                        anchors.topMargin: Theme.entryViewerFindTopInset
                        anchors.rightMargin: Theme.entryViewerFindSideInset
                        width: Math.min(implicitWidth, parent.width - 2 * anchors.rightMargin)
                        height: implicitHeight
                        editable: root.document.writable
                        editEnabled: root.canReplace
                        current: root.document.findIndex
                        total: root.document.findCount
                        pending: findDelay.running || root.document.finding
                        failed: root.document.findFailed
                        onCaseSensitiveChanged: root.queueFind(editor.matchSelected ? editor.selectionStart : editor.cursorPosition)
                        onWholeWordChanged: root.queueFind(editor.matchSelected ? editor.selectionStart : editor.cursorPosition)
                        onRegexChanged: root.queueFind(editor.matchSelected ? editor.selectionStart : editor.cursorPosition)
                        onQueryChanged: root.queueFind(editor.matchSelected ? editor.selectionStart : editor.cursorPosition)
                        onNavigate: forward => root.document.moveMatch(forward)
                        onReplaceRequested: all => root.replaceFound(all)
                        onDismiss: root.closeFind()
                    }
                }
            }
            Loader {
                id: stage
                active: root.document.imageView
                visible: active
                Layout.fillWidth: true
                Layout.fillHeight: true
                sourceComponent: Rectangle {
                    color: Theme.dark ? Theme.canvas : Theme.sidebar
                    clip: true
                    EntryImageSurface {
                        objectName: "viewerReference"
                        visible: root.comparing
                        width: root.paneWidth
                        height: parent.height
                        clip: true
                        image: root.document.reference
                        scaleFactor: root.logicalScale
                        offset: root.imageOffset
                    }
                    EntryImageSurface {
                        objectName: "viewerCurrent"
                        visible: !root.reading
                        anchors.right: parent.right
                        width: root.paneWidth
                        height: parent.height
                        clip: true
                        transform: Scale {
                            origin.x: root.paneWidth / 2
                            xScale: root.flipped ? -1 : 1
                        }
                        image: root.document.image
                        fitImage: root.document.fitImage
                        scaleFactor: root.logicalScale
                        turns: root.turns
                        offset: root.flipped ? Qt.point(-root.imageOffset.x, root.imageOffset.y) : root.imageOffset
                    }
                    Item {
                        id: book
                        anchors.fill: parent
                        visible: root.spread
                        readonly property bool paired: root.document.imageIndex + 1 < root.document.imageCount
                        readonly property real pageWidth: paired ? (width - Theme.mainToolbarContentGap) / 2 : width
                        Repeater {
                            model: root.spread ? (book.paired ? 2 : 1) : 0
                            PageSurface {
                                id: spreadPage
                                required property int index
                                objectName: "readerSpreadPage" + index
                                readonly property bool onLeft: (index === 0) !== root.rightToLeft
                                width: pixelSize.height ? Math.min(book.pageWidth, height * pixelSize.width / pixelSize.height) : book.pageWidth
                                height: book.height
                                x: !book.paired ? (book.width - width) / 2
                                   : onLeft ? book.pageWidth - width : book.width - book.pageWidth
                                pageIndex: root.document.imageIndex + index
                                TapHandler {
                                    onTapped: if (spreadPage.index === 1) root.document.goToImage(spreadPage.pageIndex)
                                }
                            }
                        }
                    }
                    ListView {
                        id: pages
                        objectName: "readerContinuousPages"
                        anchors.fill: parent
                        visible: root.continuous
                        model: visible ? root.document.imageCount : 0
                        boundsBehavior: Flickable.StopAtBounds
                        keyNavigationEnabled: false
                        currentIndex: root.document.imageIndex
                        onVisibleChanged: if (visible) Qt.callLater(positionCurrent)
                        onCurrentIndexChanged: if (visible && !moving) Qt.callLater(positionCurrent)
                        onHeightChanged: if (visible) Qt.callLater(positionCurrent)
                        function positionCurrent() {
                            if (visible && currentIndex >= 0 && !moving)
                                positionViewAtIndex(currentIndex, ListView.Center);
                        }
                        onContentYChanged: {
                            if (!moving || !visible) return;
                            const target = indexAt(width / 2, contentY + height / 2);
                            if (target >= 0 && target !== root.document.imageIndex)
                                root.document.goToImage(target);
                        }
                        delegate: PageSurface {
                            required property int index
                            width: pages.width
                            height: pages.height
                            pageIndex: index
                        }
                        ScrollBar.vertical: ScrollBar {}
                    }
                    TapHandler {
                        onDoubleTapped: root.toggleFullScreen()
                    }

                    DragHandler {
                        target: null
                        enabled: root.document.contentReady && !root.reading
                        property point origin
                        onActiveChanged: if (active) origin = root.imageOffset
                        onActiveTranslationChanged: if (active && !root.fit) {
                            root.panImage(origin.x + activeTranslation.x, origin.y + activeTranslation.y);
                        }
                    }
                    WheelHandler {
                        target: null
                        enabled: !root.continuous && (root.document.contentReady || root.sequence)
                        onWheel: event => {
                            const delta = event.angleDelta.y || event.pixelDelta.y;
                            if (!delta) return;
                            if (root.sequence && !(event.modifiers & Qt.ControlModifier))
                                root.turnPage(delta < 0);
                            else
                                root.zoom(delta > 0 ? 1.25 : 0.8);
                            event.accepted = true;
                        }
                    }
                }
            }
            Rectangle {
                objectName: "readerStrip"
                visible: root.sequence && root.showStrip && !root.immersive
                Layout.fillWidth: true
                Layout.preferredHeight: Theme.mainToolbarHeight + 2 * Theme.mainToolbarContentGap
                color: Theme.sidebar
                Row {
                    anchors.centerIn: parent
                    spacing: Theme.mainToolbarContentGap
                    layoutDirection: root.rightToLeft ? Qt.RightToLeft : Qt.LeftToRight
                    Repeater {
                        model: root.sequence && root.showStrip && !root.immersive ? 5 : 0
                        Rectangle {
                            id: thumb
                            required property int index
                            readonly property int page: root.document.imageIndex + index - 2
                            objectName: "readerThumbnail" + page
                            visible: page >= 0 && page < root.document.imageCount
                            height: Theme.mainToolbarHeight
                            width: Math.min(height * 1.35, (stage.width - 6 * Theme.mainToolbarContentGap) / 5)
                            radius: Theme.mainControlRadius
                            color: thumbHover.hovered ? Theme.controlHover : Theme.canvas
                            border.width: index === 2 ? 2 : 1
                            border.color: index === 2 ? Theme.accentInk : Theme.border
                            PageSurface {
                                objectName: "readerThumbnailImage"
                                thumbnailOnly: true
                                anchors.fill: parent
                                anchors.margins: 3
                                pageIndex: thumb.page
                            }
                            HoverHandler { id: thumbHover }
                            TapHandler { onTapped: root.document.goToImage(thumb.page) }
                            Accessible.role: Accessible.Button
                            Accessible.name: root.document.pageName(page)
                            Accessible.onPressAction: root.document.goToImage(page)
                            CommandTooltip {
                                requested: thumbHover.hovered
                                singleLine: true
                                text: root.document.pageName(thumb.page)
                            }
                        }
                    }
                }
            }

            Divider {}
            Pane {
                id: footerPane
                objectName: "entryViewerFooter"
                readonly property real stackInset: textFooter.visible && (textFooter.stacked || feedbackLabel.lineCount > 1)
                    ? Theme.entryViewerFooterStackInset : 0
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Theme.mainStatusbarHeight, root.document.imageView
                    ? imageFooter.implicitHeight : root.pdf ? pdfFooter.implicitHeight : textFooter.implicitHeight + 2 * stackInset)
                visible: !root.immersive && (!root.inPreview || root.pdf)
                padding: 0
                leftPadding: Theme.mainStatusbarHorizontalInset
                rightPadding: leftPadding
                background: Rectangle { color: Theme.canvas; radius: client.radius }
                GridLayout {
                    id: textFooter
                    anchors.fill: parent
                    anchors.topMargin: footerPane.stackInset
                    anchors.bottomMargin: footerPane.stackInset
                    visible: !root.document.imageView && !root.pdf
                    columns: 2
                    columnSpacing: 5
                    rowSpacing: Theme.entryViewerFooterStackInset
                    readonly property bool stacked: visible && metadata.visible && feedbackLabel.text.length > 0
                        && feedback.implicitWidth + metadata.implicitWidth + columnSpacing > width

                    RowLayout {
                        id: feedback
                        objectName: "entryFooterFeedback"
                        Layout.columnSpan: textFooter.stacked ? 2 : 1
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: Theme.entryViewerFooterGroupGap

                        UiIcon {
                            objectName: "entryFooterFeedbackIcon"
                            visible: root.editorAlert.length > 0 || root.codecOnlyReview
                            Layout.preferredWidth: Theme.operationSupportIconSize
                            Layout.preferredHeight: Layout.preferredWidth
                            source: root.editorAlert.length > 0
                                ? "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "status-warning.png"
                                : Theme.dark ? "qrc:/xdzip/assets/info-dark.png" : "qrc:/xdzip/assets/info-light.png"
                            Accessible.ignored: true
                        }
                        FooterValue {
                            id: feedbackLabel
                            objectName: "entryFooterFeedbackText"
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            text: root.editorAlert || (root.codecOnlyReview ? qsTrId("editor.onlyCodec")
                                : root.document.busy ? qsTrId("entryView.working")
                                : root.document.dirty ? qsTrId("entryView.dirty") : "")
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            color: root.editorAlert.length > 0 ? Theme.text : Theme.textSecondary
                            Accessible.role: root.editorAlert.length > 0 ? Accessible.AlertMessage : Accessible.StaticText
                            Accessible.name: text
                        }
                    }

                    RowLayout {
                        id: metadata
                        objectName: "entryFooterTextMetadata"
                        visible: !root.inspecting && (root.document.contentReady || root.document.paged)
                        Layout.columnSpan: textFooter.stacked ? 2 : 1
                        Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                        Layout.minimumWidth: 0
                        Layout.maximumWidth: Math.min(implicitWidth, textFooter.width)
                        spacing: textFooter.columnSpacing
                        ViewerButton {
                            visible: root.document.paged
                            asset: "chevron-right"; rotation: 180; text: qsTrId("entryView.previous")
                            enabled: root.canFind && root.document.hasPrevious && !root.document.finding
                            onClicked: root.document.page(false)
                        }
                        ViewerButton {
                            visible: root.document.paged
                            asset: "chevron-right"; text: qsTrId("entryView.next")
                            enabled: root.canFind && root.document.hasNext && !root.document.finding
                            onClicked: root.document.page(true)
                        }
                        RowLayout {
                            id: textDetails
                            visible: root.document.contentReady
                            Layout.minimumWidth: 0
                            spacing: Theme.entryViewerFooterGroupGap
                            FooterValue {
                                objectName: "entryFooterCursor"
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                elide: Text.ElideRight
                                text: {
                                    if (!textDetails.visible)
                                        return "";
                                    const cursor = root.document.cursorLocation(editor.textDocument, editor.cursorPosition);
                                    return qsTrId("entryView.cursor").arg(cursor.y).arg(cursor.x);
                                }
                            }
                            FooterDivider { objectName: "entryFooterEncodingDivider" }
                            FooterValue {
                                objectName: "entryFooterEncoding"
                                text: root.document.encoding
                            }
                            FooterDivider { objectName: "entryFooterNewlineDivider" }
                            FooterValue {
                                objectName: "entryFooterNewline"
                                text: root.document.newline
                            }
                        }
                    }
                }
                RowLayout {
                    id: pdfFooter
                    anchors.fill: parent
                    visible: root.pdf && !!root.panel
                    spacing: Theme.entryViewerFooterGap
                    readonly property bool ready: !!root.panel && root.panel.ready
                    readonly property bool pageView: !!root.panel && !root.panel.plain
                    // The slash and percent sign can have different ink bounds. Share the
                    // numeral baseline whenever both labels remain within half a unit of center.
                    readonly property bool shareBaseline: pageView && ready
                        && Math.abs(pageNumber.centeredY - zoomNumber.centeredY) <= 1
                    readonly property real numberY: (pageNumber.centeredY + zoomNumber.centeredY) / 2
                    ViewerButton {
                        objectName: "pdfPrevious"
                        asset: "chevron-right"; rotation: 180
                        text: qsTrId("entryView.previous")
                        enabled: pdfFooter.ready && root.panel.pageIndex > 0
                        onClicked: root.panel.moveTo(root.panel.pageIndex - 1)
                    }
                    FooterNumber {
                        id: pageNumber
                        objectName: "pdfPageCount"
                        text: pdfFooter.ready ? qsTrId("entryView.findCount").arg(root.panel.pageIndex + 1).arg(root.panel.pages.length) : ""
                    }
                    ViewerButton {
                        objectName: "pdfNext"
                        asset: "chevron-right"; text: qsTrId("entryView.next")
                        enabled: pdfFooter.ready && root.panel.pageIndex + 1 < root.panel.pages.length
                        onClicked: root.panel.moveTo(root.panel.pageIndex + 1)
                    }
                    Item { Layout.fillWidth: true }
                    ViewerButton {
                        visible: pdfFooter.pageView
                        enabled: pdfFooter.ready && root.panel.zoom > 0.4
                        objectName: "pdfZoomOut"
                        asset: "entry-zoom-out"; text: qsTrId("entryView.zoomOut")
                        onClicked: root.zoom(0.8)
                    }
                    FooterNumber {
                        id: zoomNumber
                        objectName: "pdfZoomValue"
                        visible: pdfFooter.pageView
                        text: root.panel ? Math.round(root.panel.zoom * 100) + "%" : ""
                    }
                    ViewerButton {
                        visible: pdfFooter.pageView
                        enabled: pdfFooter.ready && root.panel.zoom < 3
                        objectName: "pdfZoomIn"
                        asset: "entry-zoom-in"; text: qsTrId("entryView.zoomIn")
                        onClicked: root.zoom(1.25)
                    }
                    FooterDivider { visible: pdfFooter.pageView }
                    ViewerButton {
                        visible: pdfFooter.pageView
                        enabled: pdfFooter.ready
                        objectName: "pdfRotate"
                        asset: "entry-rotate-right"; text: qsTrId("entryView.rotateRight")
                        onClicked: root.panel.turns = (root.panel.turns + 1) % 4
                    }
                    ViewerButton {
                        id: pdfRefresh
                        enabled: pdfFooter.ready
                        objectName: "pdfRefresh"
                        asset: ""; text: qsTrId("preview.refresh")
                        onClicked: root.panel.run()
                        contentItem: Item {
                            Canvas {
                                anchors.centerIn: parent
                                width: Theme.mainCaptionIconSize
                                height: width
                                opacity: pdfRefresh.enabled ? 1 : 0.35
                                readonly property color ink: Theme.text
                                onInkChanged: requestPaint()
                                onPaint: {
                                    const ctx = getContext("2d");
                                    ctx.reset();
                                    ctx.scale(width / 16, height / 16);
                                    ctx.translate(8, 8);
                                    ctx.strokeStyle = ink;
                                    ctx.lineWidth = Theme.contentPreviewRefreshGlyphStrokeWidth;
                                    ctx.lineCap = "round";
                                    ctx.lineJoin = "round";
                                    for (let i = 0; i < 2; ++i) {
                                        ctx.beginPath();
                                        ctx.arc(0, 0, 5.5, -2.92, -0.42);
                                        ctx.moveTo(2, -2.25);
                                        ctx.lineTo(5.1, -2.25);
                                        ctx.lineTo(5.1, -5.4);
                                        ctx.stroke();
                                        ctx.rotate(Math.PI);
                                    }
                                }
                            }
                        }
                    }
                }
                RowLayout {
                    id: imageFooter
                    anchors.fill: parent
                    visible: root.document.imageView
                    spacing: Theme.entryViewerFooterGap
                    RowLayout {
                        id: imageDetails
                        visible: root.document.imageView && root.document.contentReady
                        Layout.fillWidth: true
                        spacing: Theme.entryViewerFooterGroupGap
                        readonly property bool hasDimensions: root.document.imageSize.width > 0
                                                               && root.document.imageSize.height > 0
                        FooterValue {
                            objectName: "entryFooterImageFormat"
                            text: root.document.imageFormat
                        }
                        FooterDivider {
                            objectName: "entryFooterImageDivider"
                            visible: imageDetails.hasDimensions
                        }
                        FooterValue {
                            objectName: "entryFooterImageDimensions"
                            visible: imageDetails.hasDimensions
                            Layout.fillWidth: true
                            text: qsTrId("entryView.imageDimensions")
                                .arg(root.document.imageSize.width).arg(root.document.imageSize.height)
                            elide: Text.ElideRight
                        }
                    }
                    RowLayout {
                        visible: root.sequence
                        spacing: Theme.entryViewerFooterGroupGap
                        layoutDirection: root.rightToLeft ? Qt.RightToLeft : Qt.LeftToRight
                        ViewerButton {
                            objectName: "readerPrevious"
                            asset: "chevron-right"; rotation: root.rightToLeft ? 0 : 180
                            text: qsTrId("entryView.previous")
                            enabled: root.canGoBack
                            onClicked: root.turnPage(false)
                        }
                        FooterValue {
                            objectName: "readerPosition"
                            text: (root.document.imageIndex + 1) + " / " + root.document.imageCount
                        }
                        ViewerButton {
                            objectName: "readerNext"
                            asset: "chevron-right"; rotation: root.rightToLeft ? 180 : 0
                            text: qsTrId("entryView.next")
                            enabled: root.canGoForward
                            onClicked: root.turnPage(true)
                        }
                    }
                    ViewerButton {
                        objectName: "readerThumbnails"
                        visible: root.sequence
                        asset: root.showStrip ? "view-grid-selected" : "view-grid"
                        text: qsTrId("reader.thumbnails")
                        onClicked: root.showStrip = !root.showStrip
                    }
                    ViewerButton {
                        objectName: "readerFullScreen"
                        visible: root.document.imageView && root.document.contentReady
                        asset: "fullscreen"
                        vectorIcon: true
                        text: qsTrId("reader.fullScreen")
                        onClicked: root.toggleFullScreen()
                    }

                    Text {
                        objectName: "entryFooterZoom"
                        visible: imageDetails.visible && !root.reading
                        text: imageDetails.hasDimensions ? root.zoomPercent + "%" : "—"
                        color: Theme.text
                        font.pixelSize: Theme.mainStatusSize
                    }
                }
            }
        }
        Rectangle {
            parent: root.document.imageView ? stage : editorBody
            anchors.fill: parent
            z: 1
            visible: (!root.document.contentReady && !root.showingExcerpt) || root.document.reflowing || (root.document.imagePending && !root.reading)
            color: root.document.imageView ? (Theme.dark ? Theme.canvas : Theme.sidebar) : Theme.surface
            clip: true
            Image {
                anchors.fill: parent
                visible: root.document.reflowing && editorBody.reflowPreview !== null
                source: visible ? editorBody.reflowPreview.url : ""
                fillMode: Image.Pad
                horizontalAlignment: Image.AlignLeft
                verticalAlignment: Image.AlignTop
            }
            ColumnLayout {
                objectName: "entryLoadingState"
                anchors.centerIn: parent
                width: Math.min(implicitWidth, Math.max(0, parent.width - 2 * Theme.mainStatusbarHorizontalInset))
                spacing: Theme.contentPreviewGap
                visible: root.document.loading || root.document.reflowing || root.document.imagePending
                BusyIndicator {
                    Layout.alignment: Qt.AlignHCenter
                    implicitWidth: Theme.contentPreviewSpinnerSize
                    implicitHeight: implicitWidth
                    running: root.document.loading || root.document.reflowing || root.document.imagePending
                    Accessible.ignored: true
                }
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: qsTrId("preview.loading")
                    visible: root.document.loading
                    wrapMode: Text.Wrap
                    color: Theme.textSecondary
                    font.pixelSize: Theme.mainStatusSize
                }
            }
        }
        ViewerButton {
            objectName: "readerExitFullScreen"
            visible: root.immersive
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.top: parent.top
            anchors.topMargin: Theme.entryViewerFullscreenActionInset
            z: 2
            asset: "exit-fullscreen"
            vectorIcon: true
            floating: true
            text: qsTrId("reader.exitFullScreen")
            onClicked: root.toggleFullScreen()
        }
        Repeater {
            model: root.restoredFrame ? [
                { x: 0, y: 0, w: client.width, h: Theme.mainLinuxResizeEdge, edges: Qt.TopEdge },
                { x: 0, y: client.height - Theme.mainLinuxResizeEdge, w: client.width, h: Theme.mainLinuxResizeEdge, edges: Qt.BottomEdge },
                { x: 0, y: Theme.mainLinuxResizeEdge, w: Theme.mainLinuxResizeEdge, h: client.height - 2 * Theme.mainLinuxResizeEdge, edges: Qt.LeftEdge },
                { x: client.width - Theme.mainLinuxResizeEdge, y: Theme.mainLinuxResizeEdge, w: Theme.mainLinuxResizeEdge, h: client.height - 2 * Theme.mainLinuxResizeEdge, edges: Qt.RightEdge }
            ] : []
            delegate: MouseArea {
                required property var modelData
                x: modelData.x; y: modelData.y; width: modelData.w; height: modelData.h
                acceptedButtons: Qt.LeftButton
                cursorShape: modelData.edges === Qt.LeftEdge || modelData.edges === Qt.RightEdge ? Qt.SizeHorCursor : Qt.SizeVerCursor
                onPressed: root.startSystemResize(modelData.edges)
            }
        }
    }
}
