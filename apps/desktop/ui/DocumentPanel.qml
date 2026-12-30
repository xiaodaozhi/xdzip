pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Native 1.0

ColumnLayout {
    id: root
    objectName: "documentPanel"
    required property EntryViewDocument document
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
    readonly property bool ready: !preview.pending && !!Object.keys(dataSet).length && !dataSet.error
    readonly property int gap: Theme.entryViewerFooterGap
    readonly property int columnWidth: Math.max(Theme.entryViewerDocumentColumnWidth,
        Math.floor((cells.width + cells.columnSpacing) / Math.max(1, dataSet.columns || 1)) - cells.columnSpacing)
    readonly property int rowHeight: Math.max(Theme.entryViewerDocumentRowHeight, search.implicitHeight)
    readonly property string articleStyle: "<style>h1,h2,h3 { margin-top: " + Theme.entryViewerDocumentPageGap
        + "px; margin-bottom: " + gap + "px } "
        + "td,th { padding: 5px 10px; background-color: " + Theme.operationCard + " } "
        + "pre { background-color: " + Theme.operationCard + " }</style>"
    property int imageRevision: 0
    property int treeRevision: 0
    property int turns: 0
    property real zoom: 1
    property bool continuous: true
    property bool plain: false
    property int pageIndex: 0
    property var hits: []
    property int hit: -1
    spacing: 0
    function run() {
        preview.open(document, source, pdf ? (plain || search.length ? -1 : -2) : delimiter.currentIndex);
    }
    function moveTo(index: int) {
        if (index < 0 || index >= pages.length) return;
        pageIndex = index;
        pdfList.positionViewAtIndex(continuous ? index : 0, ListView.Beginning);
    }
    function stepMatch(step: int) {
        if (!hits.length) return;
        hit = (hit + step + hits.length) % hits.length;
        moveTo(hits[hit]);
    }
    function scan() {
        if (pdf) {
            if (preview.pending) return;
            if ((plain || search.length) && pages.length && pages[0].text === undefined) {
                run();
                return;
            }
            const term = search.text.toLowerCase();
            const matches = [];
            if (term.length)
                for (let i = 0; i < pages.length; ++i)
                    if (pages[i].text.toLowerCase().includes(term)) matches.push(i);
            hits = matches;
            hit = -1;
            if (hits.length) stepMatch(1);
        } else preview.filter(search.text);
    }
    function refreshPreview() {
        if (!ready) return;
        scan();
        if (pdf && !search.length) moveTo(pageIndex);
        if (markdown) {
            article.contentY = Math.min(initialScroll, Math.max(0, article.contentHeight - article.height));
            article.restored = true;
        }
    }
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
        visible: !root.markdown && (root.ready || root.table)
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
                        else if (root.pdf) root.stepMatch(1);
                    }
                    Timer { id: delay; interval: 180; onTriggered: root.scan() }
                }
                LabelText {
                    Layout.maximumWidth: tools.width * 0.34
                    text: root.pdf ? (!search.length ? "" : !root.hits.length ? qsTrId("entryView.noMatch")
                            : qsTrId("entryView.findCount").arg(root.hit + 1).arg(root.hits.length))
                        : qsTrId("entryView.findCount").arg(preview.count).arg(preview.total)
                }
                Tool {
                    visible: root.pdf
                    enabled: root.hits.length > 0
                    asset: "chevron-right"; reverse: true; text: qsTrId("entryView.findPrevious")
                    onClicked: root.stepMatch(-1)
                }
                Tool {
                    visible: root.pdf
                    enabled: root.hits.length > 0
                    asset: "chevron-right"; text: qsTrId("entryView.findNext")
                    onClicked: root.stepMatch(1)
                }
            }
            GridLayout {
                Layout.fillWidth: true
                visible: root.pdf
                columns: tools.width < Theme.entryViewerNarrowWidth * Theme.fontScale ? 1 : 2
                columnSpacing: root.gap
                rowSpacing: root.gap
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Theme.entryViewerFindGap
                    Tool {
                        enabled: root.pageIndex > 0
                        asset: "chevron-right"; reverse: true; text: qsTrId("entryView.previous")
                        onClicked: root.moveTo(root.pageIndex - 1)
                    }
                    LabelText {
                        text: qsTrId("entryView.findCount").arg(root.pageIndex + 1).arg(root.pages.length)
                        color: Theme.text
                    }
                    Tool {
                        enabled: root.pageIndex + 1 < root.pages.length
                        asset: "chevron-right"; text: qsTrId("entryView.next")
                        onClicked: root.moveTo(root.pageIndex + 1)
                    }
                    Tool {
                        visible: !root.plain
                        enabled: root.zoom > 0.4
                        asset: "entry-zoom-out"; text: qsTrId("entryView.zoomOut")
                        onClicked: root.zoom = Math.max(0.4, root.zoom / 1.25)
                    }
                    LabelText { visible: !root.plain; text: Math.round(root.zoom * 100) + "%" }
                    Tool {
                        visible: !root.plain
                        enabled: root.zoom < 3
                        asset: "entry-zoom-in"; text: qsTrId("entryView.zoomIn")
                        onClicked: root.zoom = Math.min(3, root.zoom * 1.25)
                    }
                    Tool {
                        visible: !root.plain
                        asset: "entry-rotate-right"; text: qsTrId("entryView.rotateRight")
                        onClicked: root.turns = (root.turns + 1) % 4
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: root.gap
                    OperationSelect {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        model: [qsTrId("doc.continuous"), qsTrId("doc.single")]
                        Accessible.name: currentText
                        onActivated: index => {
                            const page = root.pageIndex;
                            root.continuous = index === 0;
                            Qt.callLater(() => root.moveTo(page));
                        }
                    }
                    OperationSelect {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        model: ["PDF", qsTrId("doc.plain")]
                        Accessible.name: currentText
                        onActivated: index => {
                            const page = root.pageIndex;
                            root.plain = index === 1;
                            root.scan();
                            Qt.callLater(() => root.moveTo(page));
                        }
                    }
                }
            }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.border; visible: !root.markdown }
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
        color: Theme.operationCard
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
                readonly property real paperWidth: Math.min((width - 2 * root.gap) * root.zoom, 3000 / Math.max(1, ratio))
                width: pdfList.width
                height: root.plain ? Math.max(root.rowHeight, words.implicitHeight) + 2 * root.gap : Math.max(1, paperWidth * ratio)
                contentWidth: Math.max(width, paperWidth)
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
                TextEdit {
                    id: words
                    anchors.centerIn: parent
                    width: Math.max(0, sheet.width - 2 * Theme.entryViewerDocumentPageInset)
                    visible: root.plain
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Theme.mainTableSize
                    color: Theme.text
                    selectedTextColor: Theme.accentText
                    selectionColor: Theme.accent
                    readOnly: true
                    selectByMouse: true
                    persistentSelection: true
                    textFormat: TextEdit.PlainText
                    wrapMode: TextEdit.Wrap
                    text: visible ? sheet.page.text || qsTrId("doc.noText") : ""
                    readonly property int match: visible && search.length ? text.toLowerCase().indexOf(search.text.toLowerCase()) : -1
                    onMatchChanged: if (match >= 0) select(match, match + search.length); else deselect()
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
                        font.pixelSize: Theme.mainTableSize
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
                    font.pixelSize: Theme.mainTableSize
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
                        font.pixelSize: Theme.mainTableSize
                    }
                    LabelText {
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: node.value.value || ""
                        maximumLineCount: 1
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.mainTableSize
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
