pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Native 1.0
import Xdzip.Settings 1.0

ColumnLayout {
    id: root
    objectName: "documentPanel"
    required property EntryViewDocument document
    required property font editorFont
    required property string source
    required property int initialScroll
    property int readingPosition: 0
    signal locate(int offset)
    readonly property string kind: document.documentKind
    readonly property bool pdf: kind === "pdf"
    readonly property bool markdown: kind === "md" || kind === "markdown"
    readonly property bool table: kind === "csv" || kind === "tsv"
    readonly property bool tree: kind === "json" || kind === "xml"
    readonly property var dataSet: preview.result
    readonly property var pages: dataSet.pages || []
    readonly property var parts: dataSet.parts || []
    readonly property bool ready: (!preview.pending || (pdf && pages.length > 0)) && !!Object.keys(dataSet).length && !dataSet.error
    readonly property int gap: Theme.entryViewerFooterGap
    readonly property int columnWidth: Math.max(fitColumns ? 1 : Math.round(Theme.entryViewerDocumentColumnWidth * zoom),
        Math.floor((cells.width + cells.columnSpacing) / Math.max(1, dataSet.columns || 1)) - cells.columnSpacing)
    readonly property int rowHeight: Math.max(Math.round(Theme.entryViewerDocumentRowHeight * zoom), search.implicitHeight)
    readonly property string articleStyle: "<style>h1,h2,h3 { margin-top: " + Theme.entryViewerDocumentPageGap
        + "px; margin-bottom: " + gap + "px } "
        + "td,th { padding: 5px 10px; background-color: " + Theme.operationCard + " } "
        + "pre { background-color: " + Theme.operationCard + " }</style>"
    property int imageRevision: 0
    property int treeRevision: 0
    property int turns: 0
    property real zoom: 1
    property bool fitColumns: false
    property bool actualPaper: false
    property int zoomSerial: 0
    readonly property int contentSize: Math.max(1, Math.round(Theme.mainTableSize * zoom))
    function changeZoom(mode: string, factor: real) {
        if (!ready) return;
        const view = pdf ? pdfList : markdown ? article : table ? cells : tree;
        const y = view.height / 3;
        const x = view.width / 2;
        const index = pdf && continuous ? pageIndex : 0;
        const sheet = pdf ? pdfList.itemAtIndex(index) : null;
        const before = sheet || view;
        const left = (before.contentX + x) / Math.max(1, before.contentWidth);
        const top = sheet ? (view.contentY + y - sheet.y) / Math.max(1, sheet.height)
                          : (view.contentY + y - view.originY) / Math.max(1, view.contentHeight);
        const scale = actualPaper && sheet && !plain ? sheet.paperWidth / Math.max(1, sheet.width - 2 * gap) : zoom;
        const serial = ++zoomSerial;
        actualPaper = pdf && !plain && mode === "actual";
        fitColumns = table && mode === "width";
        zoom = mode === "step" ? Math.max(0.4, Math.min(3, scale * factor)) : 1;
        if (table) cells.forceLayout();
        if (pdf) pdfList.positionViewAtIndex(index, ListView.Beginning);
        Qt.callLater(() => {
            if (root.zoomSerial !== serial || !root.ready) return;
            const current = root.pdf ? pdfList.itemAtIndex(index) : null;
            if (root.pdf && !current) return;
            const target = current ? current.y + top * current.height - y
                                   : view.originY + top * view.contentHeight - y;
            view.contentY = Math.max(view.originY - view.topMargin, Math.min(target,
                view.originY + view.contentHeight - view.height + view.bottomMargin));
            const horizontal = current || view;
            if (current || root.table)
                horizontal.contentX = Math.max(0, Math.min(left * horizontal.contentWidth - x,
                    horizontal.contentWidth - horizontal.width));
        });
    }
    property bool continuous: true
    property bool plain: false
    property int pageIndex: 0
    property bool finding: false
    readonly property var match: document.pdfMatch
    spacing: 0
    function run() {
        if (pdf) document.cancelFind();
        preview.open(document, source, pdf ? (plain || pdfFind.query.length ? -1 : -2) : delimiter.currentIndex);
    }
    function openFind() {
        finding = true;
        Qt.callLater(() => { if (finding) pdfFind.focusQuery(); });
    }
    function closeFind() {
        finding = false;
        pdfFind.query = "";
        findDelay.stop();
        document.cancelFind();
        pdfList.forceActiveFocus();
    }
    function changeView(single: bool, textOnly: bool) {
        const page = pageIndex;
        continuous = !single;
        plain = textOnly;
        if (plain && pages.length && pages[0].text === undefined) run();
        Qt.callLater(() => moveTo(page));
    }
    function moveTo(index: int) {
        if (index < 0 || index >= pages.length) return;
        pageIndex = index;
        pdfList.positionViewAtIndex(continuous ? index : 0, ListView.Beginning);
    }
    function scan() {
        if (!pdf) {
            preview.filter(search.text);
            return;
        }
        if (!ready || preview.pending) return;
        if (pdfFind.query.length && pages.length && pages[0].text === undefined) {
            run();
            return;
        }
        document.startPdfFind(pages, pdfFind.query, pdfFind.regex, pdfFind.caseSensitive, pdfFind.wholeWord);
    }
    function refreshPreview() {
        if (!ready || preview.pending) return;
        if (pdf) moveTo(pageIndex);
        scan();
        if (markdown) {
            article.contentY = Math.min(initialScroll, Math.max(0, article.contentHeight - article.height));
            article.restored = true;
        }
    }
    onMatchChanged: if (pdf && match.page !== undefined) {
        moveTo(match.page)
    }
    Timer { id: findDelay; interval: 180; onTriggered: root.scan() }
    Component.onCompleted: run()
    DocumentPreview {
        id: preview
        objectName: "documentModel"
        // pending and result share a notification. Wait for both bindings and
        // the page delegates to observe the new document before navigating.
        onChanged: Qt.callLater(root.refreshPreview)
        onFiltered: ++root.treeRevision
        onImagesChanged: ++root.imageRevision
    }
    component LabelText: Text {
        textFormat: Text.PlainText
        color: Theme.textSecondary
        font.pixelSize: Theme.mainHeaderSize
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
    }
    component Tool: Button {
        id: tool
        required property string asset
        property bool reverse: false
        implicitWidth: root.rowHeight
        implicitHeight: root.rowHeight
        padding: 0
        hoverEnabled: true
        Accessible.name: text
        background: Rectangle {
            color: !tool.enabled ? "transparent" : tool.down ? Theme.controlPressed
                : tool.hovered ? Theme.controlHover : "transparent"
            border.width: tool.visualFocus ? 1 : 0
            border.color: Theme.accentInk
            radius: Theme.controlRadius
        }
        contentItem: Item {
            UiIcon {
                anchors.centerIn: parent
                width: Theme.mainCaptionIconSize
                height: width
                rotation: tool.reverse ? 180 : 0
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + tool.asset + ".png"
                opacity: tool.enabled ? 1 : 0.35
            }
        }
        CommandTooltip { requested: tool.hovered; text: tool.text }
    }
    Rectangle {
        Layout.fillWidth: true
        visible: !root.pdf && !root.markdown && (root.ready || root.table)
        implicitHeight: tools.implicitHeight + 2 * root.gap
        color: Theme.surface
        ColumnLayout {
            id: tools
            anchors.fill: parent
            anchors.margins: root.gap
            spacing: root.gap
            RowLayout {
                Layout.fillWidth: true
                spacing: root.gap
                OperationSelect {
                    id: delimiter
                    objectName: "documentDelimiter"
                    visible: root.table
                    enabled: !preview.pending
                    Layout.preferredWidth: Theme.entryViewerDocumentColumnWidth
                    Layout.maximumWidth: tools.width / 3
                    model: [qsTrId("language.auto"), ",", "Tab", ";", "|"]
                    Accessible.name: qsTrId("doc.separator")
                    onActivated: root.run()
                }
                OperationField {
                    id: search
                    objectName: "documentSearch"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    enabled: root.ready
                    placeholderText: root.table ? qsTrId("doc.filter") : qsTrId("entryView.find")
                    Accessible.name: placeholderText
                    maximumLength: 256
                    onTextChanged: delay.restart()
                    onAccepted: {
                        if (delay.running) { delay.stop(); root.scan(); }
                    }
                    Timer { id: delay; interval: 180; onTriggered: root.scan() }
                }
                LabelText {
                    Layout.maximumWidth: tools.width * 0.34
                    text: qsTrId("entryView.findCount").arg(preview.count).arg(preview.total)
                }
            }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.border; visible: !root.markdown && !root.pdf }
    EntryFindBar {
        id: pdfFind
        Layout.alignment: Qt.AlignRight
        Layout.rightMargin: Theme.entryViewerFindSideInset
        Layout.topMargin: Theme.entryViewerFindTopInset
        Layout.bottomMargin: Theme.entryViewerFindTopInset
        Layout.maximumWidth: Math.max(0, root.width - 2 * Theme.entryViewerFindSideInset)
        visible: root.pdf && root.finding
        editable: false
        current: root.document.findIndex
        total: root.document.findCount
        pending: findDelay.running || root.document.finding || preview.pending
        failed: root.document.findFailed
        onCaseSensitiveChanged: findDelay.restart()
        onWholeWordChanged: findDelay.restart()
        onRegexChanged: findDelay.restart()
        onQueryChanged: findDelay.restart()
        onNavigate: forward => {
            if (findDelay.running) { findDelay.stop(); root.scan(); }
            else root.document.moveMatch(forward);
        }
        onDismiss: root.closeFind()
    }
    ColumnLayout {
        visible: !root.ready
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.margins: Theme.entryViewerDocumentPageInset
        spacing: root.gap
        Item { Layout.fillHeight: true }
        LabelText {
            Layout.fillWidth: true
            objectName: "documentStatus"
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: preview.pending ? qsTrId("preview.loading")
                : root.dataSet.error === "limit" ? qsTrId("preview.entryLimit")
                : root.dataSet.error === "encrypted" ? qsTrId("doc.encrypted")
                : root.dataSet.line ? qsTrId("entryView.readFailed") + " " + qsTrId("entryView.cursor").arg(root.dataSet.line).arg(root.dataSet.column)
                : root.dataSet.error ? qsTrId("entryView.readFailed") : ""
        }
        OperationButton {
            Layout.alignment: Qt.AlignHCenter
            text: preview.pending ? qsTrId("common.cancel") : root.dataSet.line ? qsTrId("doc.source") : qsTrId("retry.action")
            onClicked: {
                if (preview.pending) preview.cancel();
                else if (root.dataSet.line) root.locate(preview.sourcePosition(root.dataSet.offset));
                else root.run();
            }
        }
        Item { Layout.fillHeight: true }
    }
    Rectangle {
        visible: root.pdf && root.ready
        Layout.fillWidth: true
        Layout.fillHeight: true
        color: root.plain ? Theme.surface : Theme.operationCard
        ListView {
            id: pdfList
            objectName: "documentPages"
            anchors.fill: parent
            clip: true
            spacing: Theme.entryViewerDocumentPageGap
            topMargin: spacing
            bottomMargin: spacing
            cacheBuffer: 0
            model: visible ? (root.continuous ? root.pages.length : 1) : 0
            ScrollBar.vertical: ScrollBar { id: verticalBar }
            onContentYChanged: {
                if (!root.continuous || (!moving && !verticalBar.pressed)) return;
                const page = indexAt(width / 2, contentY + height / 3);
                if (page >= 0) root.pageIndex = page;
            }
            delegate: Flickable {
                id: sheet
                required property int index
                readonly property int number: root.continuous ? index : root.pageIndex
                readonly property var page: root.pages[number] || ({width: 1, height: 1, text: ""})
                readonly property real ratio: root.turns % 2 ? page.width / page.height : page.height / page.width
                readonly property real paperWidth: Math.min(root.actualPaper
                    ? (root.turns % 2 ? page.height : page.width) * 96 / 72
                    : (width - 2 * root.gap) * root.zoom, 3000 / Math.max(1, ratio))
                width: pdfList.width
                readonly property bool showHeading: root.plain && root.continuous && root.pages.length > 1
                readonly property real textTop: showHeading ? heading.height + root.gap : 0
                readonly property real textWidth: Math.max(0, width - 2 * Theme.entryViewerDocumentPageInset)
                height: root.plain ? textTop + (page.text ? words.implicitHeight : emptyPage.implicitHeight) + root.gap
                                   : Math.max(1, paperWidth * ratio)
                contentWidth: root.plain ? width : Math.max(width, paperWidth)
                contentHeight: height
                flickableDirection: Flickable.HorizontalFlick
                interactive: !root.plain && contentWidth > width
                clip: true
                ScrollBar.horizontal: ScrollBar {}
                Loader {
                    anchors.centerIn: parent
                    active: !root.plain
                    width: root.turns % 2 ? sheet.height : sheet.paperWidth
                    height: root.turns % 2 ? sheet.paperWidth : sheet.height
                    rotation: root.turns * 90
                    sourceComponent: PdfPageSurface {
                        id: raster
                        objectName: "documentPage"
                        property int pageNumber: sheet.number
                        property bool initialized: false
                        onPageNumberChanged: if (initialized) request(root.document, pageNumber)
                        Component.onCompleted: {
                            initialized = true;
                            request(root.document, pageNumber);
                        }
                        LabelText {
                            anchors.centerIn: parent
                            visible: raster.failed
                            color: "black"
                            text: qsTrId("entryView.readFailed")
                        }
                    }
                }
                RowLayout {
                    id: heading
                    objectName: "pdfPageHeading" + sheet.number
                    x: Theme.entryViewerDocumentPageInset
                    width: sheet.textWidth
                    visible: sheet.showHeading
                    spacing: root.gap
                    LabelText {
                        objectName: "pdfPageLabel" + sheet.number
                        text: qsTrId("doc.pageNumber").arg(sheet.number + 1)
                        font.pixelSize: Theme.mainStatusSize
                    }
                    Rectangle {
                        objectName: "pdfPageRule" + sheet.number
                        Layout.fillWidth: true
                        implicitHeight: 1
                        color: Theme.border
                    }
                }
                LabelText {
                    id: emptyPage
                    objectName: "pdfEmptyPage" + sheet.number
                    x: Theme.entryViewerDocumentPageInset
                    y: sheet.textTop
                    width: sheet.textWidth
                    visible: root.plain && sheet.page.text === ""
                    text: qsTrId("doc.noText")
                    wrapMode: Text.Wrap
                }
                TextEdit {
                    id: words
                    objectName: "pdfPageText" + sheet.number
                    x: Theme.entryViewerDocumentPageInset
                    y: sheet.textTop
                    width: sheet.textWidth
                    visible: root.plain && !!sheet.page.text
                    font: root.zoom === 1 ? root.editorFont : UiFonts.editorTextFont(Math.round(root.editorFont.pixelSize * root.zoom))
                    Component.onCompleted: UiFonts.prepareReviewText(textDocument)
                    color: Theme.text
                    selectedTextColor: Theme.accentText
                    selectionColor: Theme.accent
                    readOnly: true
                    selectByMouse: true
                    persistentSelection: true
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.Wrap
                    text: visible ? sheet.page.text : ""
                    readonly property var activeMatch: visible && root.match.page === sheet.number ? root.match : null
                    function highlight() {
                        if (!activeMatch) { deselect(); return; }
                        select(activeMatch.offset, activeMatch.offset + activeMatch.length);
                        const rect = positionToRectangle(activeMatch.offset);
                        const top = sheet.y + words.y + rect.y;
                        if (top < pdfList.contentY || top + rect.height > pdfList.contentY + pdfList.height) {
                            pdfList.contentY = Math.max(pdfList.originY, top - pdfList.height / 3);
                            pdfList.returnToBounds();
                        }
                    }
                    onActiveMatchChanged: Qt.callLater(highlight)
                    onTextChanged: Qt.callLater(highlight)
                }
            }
        }
    }
    RowLayout {
        visible: root.markdown && root.ready
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0
        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: Math.min(root.width / 3, Theme.entryViewerDocumentColumnWidth * Theme.fontScale)
            visible: outline.count > 1 || (outline.count === 1 && !!root.parts[0].title)
            color: Theme.sidebar
            ListView {
                id: outline
                currentIndex: 0
                objectName: "documentOutline"
                anchors.fill: parent
                model: root.parts
                clip: true
                ScrollBar.vertical: ScrollBar {}
                delegate: ItemDelegate {
                    id: titleLink
                    required property var modelData
                    required property int index
                    width: outline.width
                    height: root.rowHeight
                    padding: root.gap
                    text: modelData.title || root.document.filename
                    background: Rectangle {
                        color: titleLink.ListView.isCurrentItem ? Theme.selection : titleLink.hovered ? Theme.controlHover : Theme.sidebar
                    }
                    contentItem: LabelText { text: titleLink.text; color: Theme.text; font.family: Theme.userDataFontFamily }
                    onClicked: {
                        outline.currentIndex = index;
                        article.contentY = Math.min(sectionList.itemAt(index).y, Math.max(0, article.contentHeight - article.height));
                    }
                }
            }
        }
        Flickable {
            id: article
            property bool restored: false
            objectName: "documentArticle"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentHeight: sections.implicitHeight + 2 * root.gap
            contentWidth: width
            onContentYChanged: if (restored) root.readingPosition = Math.round(contentY)
            ScrollBar.vertical: ScrollBar {}
            Column {
                id: sections
                y: root.gap
                x: Theme.entryViewerDocumentPageInset
                width: Math.max(0, article.width - 2 * x)
                spacing: root.gap
                Repeater {
                    id: sectionList
                    model: root.parts
                    Text {
                        required property int index
                        width: sections.width
                        wrapMode: Text.Wrap
                        textFormat: Text.RichText
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: root.contentSize
                        color: Theme.text
                        text: {
                            const revision = root.imageRevision;
                            return root.articleStyle + preview.section(index);
                        }
                    }
                }
            }
        }
    }
    ColumnLayout {
        visible: root.table && root.ready
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0
        HorizontalHeaderView {
            id: header
            syncView: cells
            Layout.fillWidth: true
            implicitHeight: root.rowHeight
            resizableColumns: true
            clip: true
            delegate: Rectangle {
                required property int column
                color: Theme.operationCard
                implicitWidth: root.columnWidth
                implicitHeight: root.rowHeight
                LabelText {
                    anchors.fill: parent
                    anchors.margins: root.gap
                    text: String(parent.column + 1)
                }
                Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.border }
            }
        }
        TableView {
            id: cells
            objectName: "documentTable"
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: root.table ? preview : null
            columnSpacing: 1
            rowSpacing: 1
            resizableColumns: true
            clip: true
            ScrollBar.vertical: ScrollBar {}
            ScrollBar.horizontal: ScrollBar {}
            delegate: Rectangle {
                id: cell
                required property int row
                required property string display
                color: row % 2 ? Theme.operationCard : Theme.surface
                implicitWidth: root.columnWidth
                implicitHeight: root.rowHeight
                LabelText {
                    anchors.fill: parent
                    anchors.leftMargin: root.gap
                    anchors.rightMargin: root.gap
                    color: Theme.text
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: root.contentSize
                    id: cellText
                    text: cell.display.replace(/[\r\n]+/g, " ")
                    HoverHandler { id: cellHover }
                    CommandTooltip {
                        requested: cellHover.hovered && (cellText.truncated || cell.display !== cellText.text)
                        userData: true
                        text: cell.display
                    }
                }
            }
        }
        LabelText {
            visible: root.document.paged || !!root.dataSet.partial
            Layout.fillWidth: true
            Layout.margins: root.gap
            text: qsTrId("doc.range").arg(root.document.firstLineNumber).arg(preview.total)
        }
    }
    ColumnLayout {
        visible: root.tree && root.ready
        Layout.fillWidth: true
        Layout.fillHeight: true
        spacing: 0
        ListView {
            id: tree
            objectName: "documentTree"
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: root.tree ? preview.count : 0
            clip: true
            ScrollBar.vertical: ScrollBar {}
            delegate: Rectangle {
                id: node
                required property int index
                readonly property var value: { const revision = root.treeRevision; return preview.node(index); }
                implicitHeight: root.rowHeight
                width: tree.width
                color: ListView.isCurrentItem ? Theme.selection : hover.hovered ? Theme.controlHover : Theme.surface
                HoverHandler { id: hover }
                TapHandler { onTapped: tree.currentIndex = node.index }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Math.min(node.width / 3, root.gap + (node.value.depth || 0) * Theme.entryViewerDocumentTreeIndent)
                    anchors.rightMargin: root.gap
                    spacing: root.gap
                    Tool {
                        enabled: !!node.value.branch
                        opacity: enabled ? 1 : 0
                        text: node.value.name || ""
                        asset: "chevron-right"
                        rotation: node.value.expanded ? 90 : 0
                        onClicked: { tree.currentIndex = node.index; preview.toggle(node.index); }
                    }
                    LabelText {
                        Layout.maximumWidth: node.width * 0.4
                        text: node.value.name || ""
                        color: Theme.text
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: root.contentSize
                    }
                    LabelText {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: node.value.value || ""
                        maximumLineCount: 1
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: root.contentSize
                    }
                }
            }
        }
        RowLayout {
            visible: tree.currentIndex >= 0
            Layout.fillWidth: true
            Layout.margins: root.gap
            spacing: root.gap
            LabelText {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                text: { const revision = root.treeRevision; return preview.node(tree.currentIndex).path || ""; }
                font.family: Theme.userDataFontFamily
                elide: Text.ElideMiddle
            }
            OperationButton {
                text: qsTrId("doc.copy")
                onClicked: preview.copyPath(tree.currentIndex)
            }
            OperationButton {
                text: qsTrId("editor.jump")
                onClicked: root.locate(preview.sourcePosition(preview.node(tree.currentIndex).offset))
            }
        }
    }
}
