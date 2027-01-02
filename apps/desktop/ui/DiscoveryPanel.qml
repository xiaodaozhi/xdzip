pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls
import "DiskPaths.js" as DiskPaths

ColumnLayout {
    id: root
    objectName: "discoveryPanel"
    required property var controller
    required property var sessions
    required property var owner
    property bool wallpaperGlass: false
    property bool opened: false
    property bool suspended: false
    property bool pending: false
    property bool cancelling: false
    property var expanded: ({})
    property var chosen: ({})
    property real savedOffset: 0
    function identity(item) {
        return item && item.place ? JSON.stringify([item.place.source, item.place.layers, item.id]) : "";
    }
    function updateMap(map, key, value) {
        const next = Object.assign({}, map);
        next[key] = value;
        return next;
    }
    function cancelScan() {
        cancelling = true;
        report = ({});
        controller.cancelDiscovery();
    }
    function acceptResults(data) {
        const key = identity(results[list.currentIndex]);
        const offset = list.contentY - list.originY;
        const relative = list.currentItem ? list.currentItem.y - list.contentY : 0;
        const focused = list.activeFocus;
        report = data.partial ? Object.assign({}, data, {
            rows: (report.rows || []).slice(0, data.offset).concat(data.rows)
        }) : data;
        const index = key ? results.findIndex(item => identity(item) === key) : -1;
        list.currentIndex = index >= 0 ? index : (results.length ? 0 : -1);
        list.forceLayout();
        if (focused && list.currentItem) list.currentItem.forceActiveFocus();
        if (index >= 0) {
            if (!data.partial && list.currentItem && relative < list.height && relative > -list.currentItem.height)
                list.contentY = list.currentItem.y - relative;
            else list.contentY = list.originY + offset;
            list.returnToBounds();
        }
    }
    function checkSource() {
        const item = results[list.currentIndex];
        if (item?.place?.stamp && !controller.discoverySourceValid(item.place))
            problem = qsTrId("nav.missing");
    }
    onVisibleChanged: if (visible && opened && !pending) checkSource()
    function resume() {
        suspended = false;
        opened = true;
        Qt.callLater(function() {
            if (!opened) return;
            list.forceLayout();
            list.contentY = list.originY + savedOffset;
            list.returnToBounds();
            if (list.currentItem) list.currentItem.forceActiveFocus();
            checkSource();
        });
    }
    property bool inventory: false
    property bool issues: false
    property var report: ({})
    property string folder: ""
    property string problem: ""
    property string saved: ""
    property string destination: ""
    readonly property real formHeight: Theme.operationFormHeight(terms.fieldLineHeight)
    readonly property var results: issues ? report.issues || [] : report.rows || []
    readonly property var scopes: ["current", "tabs", "folder", "selection"]
    readonly property string scope: scopes[range.currentIndex] || "current"
    readonly property bool valid: !controller.busy && controller.ready && !pending
        && (scope !== "folder" || folder.length > 0) && (scope !== "selection" || controller.selectedCount > 0)
    readonly property real gap: Theme.mainToolbarGroupGap
    readonly property real inset: Theme.mainFileSelectionGap
    readonly property bool lightSearchGlass: wallpaperGlass && !inventory && !Theme.dark
    readonly property color secondaryInk: wallpaperGlass ? Theme.wallpaperGlassInk : Theme.textSecondary
    readonly property color dividerColor: wallpaperGlass ? Theme.wallpaperGlassBorder : Theme.border
    spacing: inset

    function focusQuery() { terms.forceActiveFocus(); terms.selectAll(); }
    function present(filter, exporting) {
        if (pending) return;
        suspended = false;
        opened = true;
        inventory = exporting;
        metadata.text = filter;
        range.currentIndex = exporting && controller.selectedCount > 0 ? 3 : 0;
        terms.clear();
        matchCase.checked = true;
        whole.checked = false;
        regex.checked = false;
        depth.currentIndex = 0;
        reset();
        terms.forceActiveFocus();
    }
    function reset() {
        expanded = ({});
        chosen = ({});
        savedOffset = 0;
        report = ({});
        problem = "";
        saved = "";
        issues = false;
    }
    function dismiss() {
        if (pending) cancelScan();
        suspended = false;
        opened = false;
        reset();
        terms.clear();
    }
    function run(path) {
        if (!valid) return;
        reset();
        destination = path;
        cancelling = false;
        const options = {filter: metadata.text.trim(), needle: terms.text, scope: scope,
                         caseSensitive: matchCase.checked, wholeWord: whole.checked, regex: regex.checked,
            folder: folder, depth: [0, 1, 2, 3, 5, 8][depth.currentIndex],
            tabs: scope === "tabs" && sessions ? sessions.discoverySources(controller) : [],
            format: format.currentText.toLowerCase(), digest: digest.checked,
            flat: !hierarchy.checked, source: origin.checked, size: sizeField.checked,
            descending: order.currentIndex === 1};
        pending = true;
        if (!controller.discover(options, path)) {
            pending = false;
            problem = qsTrId("editing.wait");
        }
    }
    function visit(item, openText) {
        if (pending || issues || !item || !item.place) return;
        savedOffset = list.contentY - list.originY;
        if (item.place.stamp && !controller.discoverySourceValid(item.place)) {
            problem = qsTrId("nav.missing");
            return;
        }
        const hit = item.hits?.[chosen[identity(item)] ?? 0] ?? item.hit;
        const place = Object.assign({}, item.place, {focusId: item.id, focusPath: item.path,
            focusHit: openText ? hit : null});
        const local = place.source === controller.place(false).source;
        const ok = local
            ? controller.visit(place) : sessions && sessions.openPlace(place);
        if (!ok) problem = qsTrId("nav.missing");
        else if (local) {
            suspended = true;
            opened = false;
        }
    }
    Connections {
        target: root.controller
        function onDiscoveryProgress(data) {
            if (root.pending && root.opened && !root.cancelling) root.acceptResults(data);
        }
        function onDiscoveryLoaded(data) {
            if (!root.pending) return;
            root.pending = false;
            if (!root.opened || root.cancelling) return;
            root.problem = data.error || "";
            if (root.problem) {
                root.report = ({});
                return;
            }
            root.acceptResults(data);
            if (data.exported) root.saved = root.destination;
            root.issues = data.omitted > 0 && !data.count;
            if (root.issues) list.currentIndex = root.results.length ? 0 : -1;
        }
    }
    Shortcut { sequence: "Escape"; enabled: root.visible && root.owner.active; onActivated: root.dismiss() }
    component Choice: OperationSelect {
        Layout.minimumWidth: 0
        Layout.preferredWidth: 1
        Layout.fillWidth: true
        Layout.preferredHeight: root.formHeight
        Accessible.name: currentText
    }
    component Field: OperationField {
        Layout.preferredHeight: root.formHeight
        Layout.minimumWidth: 0
        Layout.preferredWidth: 1
        Layout.fillWidth: true
        Accessible.name: placeholderText
        maximumLength: 256
        onTextEdited: root.reset()
        onAccepted: root.run("")
    }
    component Option: OperationCheck {
        density: Theme.operationCreateDensity
        Accessible.name: text
    }
    component Action: OperationButton {
        Layout.preferredHeight: root.formHeight
    }
    component Info: Text {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        textFormat: Text.PlainText
        elide: Text.ElideRight
        font.pixelSize: Theme.mainBodySize
        color: root.secondaryInk
    }
    component Glyph: UiIcon {
        required property string asset
        source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + asset + ".png"
        Layout.preferredWidth: Theme.mainViewIconSize
        Layout.preferredHeight: Layout.preferredWidth
        Accessible.ignored: true
    }
    component IconAction: ArchiveAction {
        Layout.preferredWidth: root.formHeight
        Layout.preferredHeight: root.formHeight
        Accessible.name: explanation
    }
    component Card: Rectangle {
        Layout.fillWidth: true
        radius: Theme.controlRadius
        color: Theme.operationCard
        border.color: root.wallpaperGlass ? Theme.wallpaperGlassBorder : Theme.operationCardBorder
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.mainFileActionGap
        Info {
            color: Theme.text
            font.pixelSize: Theme.mainPanelTitleSize
            font.bold: true
            text: root.inventory ? qsTrId("discover.export") : qsTrId("discover.title")
        }
        ArchiveAction {
            objectName: "toggleInventory"
            enabled: !root.pending
            asset: root.inventory ? "search" : "entry-export"
            text: root.inventory ? qsTrId("discover.title") : qsTrId("discover.export")
            onClicked: root.inventory = !root.inventory
        }
        Rectangle {
            implicitWidth: 1
            implicitHeight: Theme.mainViewIconSize
            color: root.dividerColor
        }
        IconAction {
            objectName: "closeDiscovery"
            asset: "close"
            explanation: qsTrId("tabs.closeCommand")
            onClicked: root.dismiss()
        }
    }
    Card {
        objectName: "discoveryQueryCard"
        implicitHeight: form.implicitHeight + 2 * root.inset
        color: root.lightSearchGlass ? Theme.wallpaperDiscoveryLightPanelTint
            : root.wallpaperGlass ? Qt.alpha(Theme.operationCard, 1 - Theme.wallpaperArchiveToolbarExposure)
            : Theme.operationCard
        ColumnLayout {
            id: form
            anchors.fill: parent
            anchors.margins: root.inset
            spacing: root.gap
            RowLayout {
                Layout.fillWidth: true
                spacing: root.gap
                Field {
                    id: terms
                    objectName: "discoveryNeedle"
                    enabled: !root.pending
                    placeholderText: qsTrId("discover.needle")
                    leftPadding: Theme.mainSearchTextInset
                    rightPadding: clearQuery.visible ? height : Theme.operationControlFieldTextInset
                    Glyph {
                        asset: "search"
                        anchors.left: parent.left
                        anchors.leftMargin: Theme.mainSearchIconInset
                        anchors.verticalCenter: parent.verticalCenter
                        width: Theme.mainSearchIconSize
                        height: width
                    }
                    ArchiveAction {
                        id: clearQuery
                        visible: terms.length > 0
                        anchors.right: parent.right
                        anchors.rightMargin: Theme.mainUnits(4)
                        anchors.verticalCenter: parent.verticalCenter
                        height: parent.height - 2 * Theme.mainUnits(4)
                        width: height
                        asset: "close"
                        glyphSize: Theme.mainSearchIconSize
                        explanation: qsTrId("ui.b6f00afa6537")
                        Accessible.name: explanation
                        onClicked: { terms.clear(); root.reset(); terms.forceActiveFocus(); }
                    }
                }
                Action {
                    objectName: "runDiscovery"
                    minimumWidth: Theme.mainDiscoveryButtonMinimumWidth
                    primary: !root.inventory
                    enabled: root.pending ? !root.cancelling : root.valid
                    text: root.pending ? qsTrId("common.cancel") : qsTrId("discover.run")
                    onClicked: root.pending ? root.cancelScan() : root.run("")
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: root.gap
                enabled: !root.pending
                Choice {
                    id: range
                    objectName: "discoveryScope"
                    model: [qsTrId("discover.current"), qsTrId("discover.tabs"), qsTrId("discover.folder"), qsTrId("discover.selected")]
                    onActivated: {
                        root.reset();
                        if (root.scope === "folder") chooseFolder.clicked();
                    }
                }
                Choice {
                    id: depth
                    objectName: "discoveryDepth"
                    onActivated: root.reset()
                    model: [qsTrId("discover.direct")].concat([1,2,3,5,8].map(n => qsTrId("discover.depth").arg(n)))
                }
                Field {
                    id: metadata
                    objectName: "discoveryFilter"
                    placeholderText: qsTrId("discover.filter")
                }
            }
            RowLayout {
                enabled: !root.pending
                Layout.fillWidth: true
                spacing: root.inset
                Option {
                    id: matchCase
                    objectName: "discoveryCase"
                    text: qsTrId("editor.matchCase")
                    checked: true
                    onClicked: root.reset()
                }
                Option {
                    id: whole
                    objectName: "discoveryWhole"
                    text: qsTrId("editor.wholeWord")
                    onClicked: root.reset()
                }
                Option {
                    id: regex
                    objectName: "discoveryRegex"
                    text: qsTrId("editing.regex")
                    onClicked: root.reset()
                }
                Item { Layout.fillWidth: true }
            }
            RowLayout {
                visible: root.scope === "folder"
                enabled: !root.pending
                Layout.fillWidth: true
                spacing: root.gap
                Glyph { asset: "folder" }
                OperationPathText {
                    Layout.fillWidth: true
                    text: DiskPaths.toNativeSeparators(root.folder)
                    font.family: Theme.userDataFontFamily
                    font.pixelSize: Theme.mainHeaderSize
                    color: Theme.text
                }
                Action {
                    id: chooseFolder
                    text: qsTrId("compare.folder")
                    onClicked: {
                        const path = root.controller.chooseComparisonBase(true, root.owner);
                        if (path) { root.folder = path; root.reset(); }
                    }
                }
            }
            RowLayout {
                visible: root.inventory
                enabled: !root.pending
                Layout.fillWidth: true
                spacing: Theme.mainFileSelectionGap
                Choice {
                    id: format
                    Layout.minimumWidth: Math.ceil(Theme.mainBodySize * 7)
                    objectName: "inventoryFormat"
                    model: ["CSV", "JSON", "TXT", "HTML"]
                }
                Option { id: hierarchy; text: qsTrId("discover.tree"); checked: true }
                Option { id: origin; text: qsTrId("discover.source"); checked: true }
                Option { id: sizeField; text: qsTrId("search.size"); checked: true }
                Option { id: digest; text: "SHA-256" }
                Action {
                    objectName: "saveInventory"
                    primary: true
                    enabled: root.valid
                    text: qsTrId("entryView.export")
                    onClicked: {
                        const path = root.controller.chooseInventory(format.currentText.toLowerCase(), root.owner);
                        if (path) root.run(path);
                    }
                }
            }
        }
    }
    Card {
        id: resultCard
        objectName: "discoveryResultCard"
        Layout.fillHeight: true
        Layout.minimumHeight: 0
        clip: true
        color: root.wallpaperGlass ? "transparent" : Theme.operationCard
        Rectangle {
            objectName: "discoveryResultHeader"
            visible: root.wallpaperGlass
            x: resultLayout.x
            y: resultLayout.y
            width: resultLayout.width
            height: resultDivider.y
            radius: resultCard.radius
            bottomLeftRadius: 0
            bottomRightRadius: 0
            color: root.lightSearchGlass ? Theme.wallpaperDiscoveryLightPanelTint
                : Qt.alpha(Theme.operationCard, 1 - Theme.wallpaperArchiveTableHeaderExposure)
        }
        ColumnLayout {
            id: resultLayout
            anchors.fill: parent
            anchors.margins: 1
            spacing: 0
            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: root.inset
                Layout.rightMargin: root.inset
                Layout.topMargin: root.gap
                Layout.bottomMargin: root.gap
                spacing: root.gap
                Glyph { asset: "view-list"; visible: !root.pending }
                BusyIndicator {
                    visible: running
                    running: root.pending
                    Layout.preferredWidth: Theme.mainViewIconSize
                    Layout.preferredHeight: Theme.mainViewIconSize
                }
                Info {
                    objectName: "discoverySummary"
                    font.pixelSize: Theme.mainHeaderSize
                    color: Theme.text
                    font.weight: Font.Medium
                    text: root.pending && root.report.scanned ? qsTrId("discover.scanning")
                              .arg(root.report.sources).arg(root.report.scanned).arg(root.report.count)
                          : root.pending ? qsTrId("manage.checking")
                        : root.saved ? qsTrId("discover.saved")
                        : qsTrId("discover.summary").arg(root.report.scanned || 0).arg(root.report.count || 0)
                }
                Action {
                    objectName: "discoveryIssues"
                    visible: !root.pending && root.report.omitted > 0
                    text: root.issues ? qsTrId("editor.back") : qsTrId("discover.issues").arg(root.report.omitted || 0)
                    onClicked: {
                        root.issues = !root.issues;
                        list.currentIndex = root.results.length ? 0 : -1;
                    }
                }
                Choice {
                    id: order
                    objectName: "discoveryOrder"
                    Layout.fillWidth: false
                    Layout.preferredWidth: Math.min(root.width * 0.4, Math.max(
                        Theme.mainDiscoveryOrderMinimumWidth * Theme.fontScale,
                        Math.ceil(widestOption) + leftPadding + rightPadding + root.gap))
                    enabled: !root.pending && !root.issues
                    model: [qsTrId("discover.asc"), qsTrId("discover.desc")]
                    onActivated: if (root.report.count !== undefined) root.run("")
                }
            }
            Rectangle {
                id: resultDivider
                Layout.fillWidth: true
                implicitHeight: 1
                color: root.dividerColor
            }
            Rectangle {
                objectName: "discoveryResultBody"
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.minimumHeight: 0
                color: !root.wallpaperGlass ? Theme.surface
                    : root.inventory ? Theme.wallpaperArchiveListTint : Theme.wallpaperDiscoverySearchTint
                clip: true
                radius: Theme.controlRadius
                topLeftRadius: root.inventory ? radius : 0
                topRightRadius: root.inventory ? radius : 0
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: root.gap
                    spacing: root.gap
                    Info {
                        visible: text.length > 0
                        color: root.problem ? (root.wallpaperGlass ? Theme.wallpaperGlassDangerInk : Theme.menuDanger)
                            : Theme.resultWarningInk
                        text: root.problem || (root.report.truncated
                            ? qsTrId("recovery.truncated") + qsTrId("common.separator") + qsTrId("discover.limit") : "")
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.mainHeaderSize
                        elide: Text.ElideNone
                    }
                    ListView {
                        id: list
                        objectName: "discoveryResults"
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.minimumHeight: 0
                        clip: true
                        model: root.results
                        spacing: 0
                        ScrollBar.vertical: ScrollBar {}
                        readonly property ResultRow activeResult: currentItem as ResultRow
                        Keys.onRightPressed: if (activeResult && activeResult.hits.length > 1 && !activeResult.expanded) activeResult.toggleHits()
                        Keys.onLeftPressed: if (activeResult?.expanded) activeResult.toggleHits()
                        Keys.onDownPressed: event => {
                            if (activeResult?.expanded && activeResult.selectedHit + 1 < activeResult.hits.length)
                                activeResult.selectHit(activeResult.selectedHit + 1);
                            else event.accepted = false;
                        }
                        Keys.onUpPressed: event => {
                            if (activeResult?.expanded && activeResult.selectedHit > 0)
                                activeResult.selectHit(activeResult.selectedHit - 1);
                            else event.accepted = false;
                        }
                        Keys.onReturnPressed: root.visit(root.results[currentIndex], true)
                        Keys.onEnterPressed: root.visit(root.results[currentIndex], true)
                        delegate: ResultRow { width: list.width }
                        ColumnLayout {
                            anchors.centerIn: parent
                            width: Math.max(0, parent.width - 2 * root.inset)
                            spacing: root.inset
                            visible: !list.count && !root.problem && !root.pending
                            Item {
                                Layout.alignment: Qt.AlignHCenter
                                implicitWidth: Theme.contentPreviewIconSize + root.inset
                                implicitHeight: implicitWidth
                                Glyph {
                                    asset: root.saved ? "success-large" : "file-document-large"
                                    width: Theme.contentPreviewIconSize
                                    height: width
                                    anchors.centerIn: parent
                                }
                                Rectangle {
                                    visible: !root.saved
                                    anchors.right: parent.right
                                    anchors.bottom: parent.bottom
                                    width: Theme.mainIconButtonSize
                                    height: width
                                    radius: width / 2
                                    color: Theme.selection
                                    border.color: Theme.surface
                                    Glyph {
                                        asset: "search"
                                        anchors.centerIn: parent
                                        width: Theme.mainViewIconSize
                                        height: width
                                    }
                                }
                            }
                            Info {
                                horizontalAlignment: Text.AlignHCenter
                                font.pixelSize: Theme.mainTableSize
                                color: root.secondaryInk
                                text: root.saved ? qsTrId("discover.saved")
                                    : root.report.omitted > 0 ? qsTrId("discover.issues").arg(root.report.omitted)
                                    : root.report.count === 0 ? qsTrId("ui.4031b1da2311") : qsTrId("discover.hint")
                            }
                            OperationPathText {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                visible: !!root.saved
                                text: DiskPaths.toNativeSeparators(root.saved)
                                font.family: Theme.userDataFontFamily
                                font.pixelSize: Theme.mainHeaderSize
                                color: Theme.text
                            }
                            Action {
                                Layout.alignment: Qt.AlignHCenter
                                visible: root.report.count === 0 && !root.saved
                                text: qsTrId("discover.clear")
                                onClicked: { terms.clear(); metadata.clear(); root.reset(); terms.forceActiveFocus(); }
                            }
                        }
                    }
                }
            }
        }
    }
    component Fragment: Text {
        textFormat: Text.PlainText
        font.family: Theme.userDataFontFamily
        font.pixelSize: Theme.mainTableSize
        color: Theme.text
        elide: Text.ElideRight
        maximumLineCount: 1
    }
    component ResultRow: Control {
        id: row
        required property var modelData
        required property int index
        readonly property bool current: ListView.isCurrentItem
        readonly property var place: modelData.place
        readonly property var hit: modelData.hit
        readonly property var hits: modelData.hits ?? (hit ? [hit] : [])
        readonly property string key: root.identity(modelData)
        readonly property bool expanded: !!root.expanded[key]
        readonly property int selectedHit: root.chosen[key] ?? 0
        function selectHit(n) {
            list.currentIndex = row.index;
            root.chosen = root.updateMap(root.chosen, key, n);
            row.forceActiveFocus();
            const item = excerpts.itemAt(expanded ? n : 0);
            if (item) {
                const y = item.mapToItem(list, 0, 0).y;
                if (y < 0) list.contentY += y;
                else if (y + item.height > list.height) list.contentY += y + item.height - list.height;
            }
        }
        function toggleHits() {
            list.currentIndex = row.index;
            root.expanded = root.updateMap(root.expanded, key, !expanded);
            row.forceActiveFocus();
        }
        readonly property string path: modelData.path || modelData.name || ""
        readonly property int slash: path.lastIndexOf("/", path.length - 2)
        readonly property string originPath: place ? DiskPaths.toNativeSeparators(place.source) : ""
        readonly property string trail: place ? (place.layers || []).map(l => l.name)
            .concat(slash < 0 ? [] : [path.slice(0, slash)]).join(" / ") : ""
        function location(full) {
            const source = full || !["current", "selection"].includes(root.scope)
                ? originPath : originPath.split(/[\\/]/).pop();
            return trail ? source + " / " + trail : source;
        }
        horizontalPadding: root.inset
        topPadding: Theme.mainDiscoveryRowInset
        bottomPadding: 2 * Theme.mainDiscoveryRowInset
        implicitHeight: content.implicitHeight + topPadding + bottomPadding
        hoverEnabled: true
        Accessible.role: Accessible.ListItem
        Accessible.onPressAction: root.visit(modelData, true)
        Accessible.name: first.text + ", " + secondary.text + (hit ? ", " + hits[selectedHit].excerpt : "")
        background: Rectangle {
            objectName: "discoveryResultRowBackground"
            radius: Theme.controlRadius
            color: {
                if (row.current) return root.wallpaperGlass ? Theme.wallpaperArchiveSelection : Theme.selection;
                if (row.hovered)
                    return root.wallpaperGlass ? Theme.wallpaperArchiveHighlight(Theme.controlHover) : Theme.controlHover;
                return "transparent";
            }
            Rectangle {
                visible: root.inventory && root.wallpaperGlass && row.current
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                anchors.margins: Theme.mainDiscoveryRowInset
                width: Theme.mainEntrySelectionMarkWidth
                radius: width / 2
                color: Theme.accentInk
            }
            Rectangle {
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: row.leftPadding
                anchors.rightMargin: row.rightPadding
                height: 1
                color: root.dividerColor
                visible: !row.current && row.index < list.count - 1 && row.index + 1 !== list.currentIndex
            }
            MouseArea {
                anchors.fill: parent
                onClicked: { list.currentIndex = row.index; row.forceActiveFocus(); }
                onDoubleClicked: root.visit(row.modelData, true)
            }
        }
        contentItem: ColumnLayout {
            id: content
            spacing: Theme.mainDiscoveryRowInset
            RowLayout {
                Layout.fillWidth: true
                Layout.minimumHeight: root.formHeight
                spacing: root.gap
                UiIcon {
                    source: row.place ? AssetLibrary.fileIcon(row.path, !!row.modelData.directory, false)
                        : "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "status-warning.png"
                    Layout.preferredWidth: Theme.mainToolbarIconSize
                    Layout.preferredHeight: Layout.preferredWidth
                    Accessible.ignored: true
                }
                Item {
                    id: labels
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    implicitHeight: Math.max(first.implicitHeight, secondary.implicitHeight)
                    Info {
                        id: first
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, labels.width * 0.55)
                        objectName: "discoveryFileName"
                        color: Theme.text
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Theme.mainTableSize
                        font.weight: Font.Normal
                        elide: Text.ElideMiddle
                        text: row.place ? row.path.slice(row.slash + 1) : row.path
                        HoverHandler { id: nameHover }
                        CommandTooltip {
                            requested: nameHover.hovered && first.truncated
                            userData: true
                            text: first.text
                        }
                    }
                    Rectangle {
                        id: divider
                        anchors.verticalCenter: parent.verticalCenter
                        x: first.width + root.gap
                        width: 1
                        height: secondary.implicitHeight
                        color: root.dividerColor
                        visible: secondary.width > 0 && secondary.text.length > 0
                    }
                    Info {
                        id: secondary
                        objectName: "discoverySource"
                        anchors.verticalCenter: parent.verticalCenter
                        x: divider.x + divider.width + root.gap
                        width: Math.max(0, labels.width - x)
                        font.family: row.place ? Theme.userDataFontFamily : Theme.uiFontFamily
                        font.pixelSize: Theme.mainHeaderSize
                        elide: Text.ElideMiddle
                        text: {
                            if (row.place) return row.location(false);
                            switch (row.modelData.kind) {
                            case "password": return qsTrId("discover.password");
                            case "limit": return qsTrId("discover.limit");
                            case "skipped": return qsTrId("discover.skipped");
                            default: return qsTrId("discover.failed");
                            }
                        }
                        HoverHandler { id: pathHover }
                        CommandTooltip {
                            requested: pathHover.hovered && !!row.place
                            userData: true
                            text: row.location(true) + "    #" + row.modelData.id
                        }
                    }
                }
                ArchiveAction {
                    objectName: "discoveryExpand"
                    visible: row.hits.length > 1 || !!row.modelData.more
                    text: qsTrId("discover.hits").arg(row.hits.length + (row.modelData.more ? "+" : ""))
                    asset: row.expanded ? "chevron-down" : "chevron-right"
                    onClicked: row.toggleHits()
                }
                ArchiveAction {
                    enabled: !root.pending
                    objectName: "discoveryLocate"
                    visible: !!row.place && row.current
                    asset: "folder"
                    text: qsTrId("search.locate")
                    onClicked: root.visit(row.modelData, false)
                }
                Action {
                    objectName: "discoveryOpen"
                    enabled: !root.pending
                    visible: !!row.hit && row.current
                    text: qsTrId("entry.open")
                    onClicked: root.visit(row.modelData, true)
                }
            }
            Repeater {
                id: excerpts
                model: row.expanded ? row.hits.length : Math.min(1, row.hits.length)
                Item {
                    id: snippet
                    required property int index
                    readonly property int number: row.expanded ? index : row.selectedHit
                    readonly property var hit: row.hits[number]
                    Accessible.role: Accessible.Button
                    Accessible.name: coordinate.text + ", " + excerpt.value
                    Accessible.onPressAction: { row.selectHit(number); root.visit(row.modelData, true); }
                    Rectangle {
                        anchors.fill: parent
                        radius: Theme.mainDiscoveryMatchRadius
                        color: row.current && row.selectedHit === snippet.number ? Theme.surface : Theme.controlHover
                        visible: row.expanded && (hover.hovered || (row.current && row.selectedHit === snippet.number))
                    }
                    HoverHandler { id: hover }
                    TapHandler {
                        onTapped: row.selectHit(snippet.number)
                        onDoubleTapped: root.visit(row.modelData, true)
                    }
                    objectName: "discoverySnippet"
                    visible: !!snippet.hit
                    Layout.fillWidth: true
                    implicitHeight: Math.max(excerpt.implicitHeight, coordinate.implicitHeight)
                    Item {
                        id: excerpt
                        objectName: "discoveryExcerpt"
                        anchors.verticalCenter: parent.verticalCenter
                        x: labels.x
                        width: Math.max(0, coordinate.x - root.inset - x)
                        implicitHeight: mark.height
                        clip: true
                        // The archive supplies literal user text. Preserve it without parsing markup.
                        readonly property string value: snippet.hit ? snippet.hit.excerpt : ""
                        readonly property int start: snippet.hit?.highlight ?? (terms.length ? value.indexOf(terms.text) : -1)
                        readonly property int end: start < 0 ? 0 : start + (snippet.hit?.shown ?? terms.length)
                        Fragment {
                            id: prefix
                            anchors.verticalCenter: parent.verticalCenter
                            text: excerpt.value.slice(0, Math.max(0, excerpt.start))
                            elide: Text.ElideLeft
                            width: Math.min(implicitWidth, (excerpt.width - mark.width) / 2)
                        }
                        Rectangle {
                            id: mark
                            visible: excerpt.start >= 0
                            x: prefix.width
                            anchors.verticalCenter: parent.verticalCenter
                            width: visible ? Math.min(excerpt.width, match.implicitWidth + 2 * Theme.mainDiscoveryMatchInset) : 0
                            height: match.implicitHeight + 2 * Theme.mainUnits(2)
                            radius: Theme.mainDiscoveryMatchRadius
                            color: row.current && !row.expanded ? Theme.surface : Theme.selection
                            Fragment {
                                id: match
                                anchors.verticalCenter: parent.verticalCenter
                                objectName: "discoveryMatch"
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: Math.max(0, mark.width - 2 * Theme.mainDiscoveryMatchInset)
                                text: excerpt.value.slice(Math.max(0, excerpt.start), excerpt.end)
                                color: Theme.accentInk
                            }
                        }
                        Fragment {
                            anchors.verticalCenter: parent.verticalCenter
                            x: mark.x + mark.width
                            width: Math.max(0, excerpt.width - x)
                            text: excerpt.value.slice(excerpt.end)
                        }
                    }
                    Info {
                        id: coordinate
                        objectName: "discoveryCoordinate"
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        width: Math.min(implicitWidth, snippet.width * 0.38)
                        font.pixelSize: Theme.mainHeaderSize
                        text: snippet.hit ? qsTrId("entryView.cursor").arg(snippet.hit.line).arg(snippet.hit.column + 1) : ""
                    }
                }
            }
            Info {
                visible: row.expanded && !!row.modelData.more
                Layout.leftMargin: labels.x
                text: qsTrId("discover.firstHits").arg(row.hits.length)
                font.pixelSize: Theme.mainHeaderSize
            }
        }
    }
}
