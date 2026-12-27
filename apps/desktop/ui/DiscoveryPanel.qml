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
    property bool opened: false
    property bool suspended: false
    property bool pending: false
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
    spacing: Theme.mainFileActionGap

    function focusQuery() { terms.forceActiveFocus(); terms.selectAll(); }
    function present(filter, exporting) {
        if (pending) return;
        suspended = false;
        opened = true;
        inventory = exporting;
        metadata.text = filter;
        range.currentIndex = exporting && controller.selectedCount > 0 ? 3 : 0;
        terms.clear();
        depth.currentIndex = 0;
        reset();
        terms.forceActiveFocus();
    }
    function reset() {
        report = ({});
        problem = "";
        saved = "";
        issues = false;
    }
    function dismiss() {
        if (pending) controller.cancelDiscovery();
        suspended = false;
        opened = false;
        reset();
        terms.clear();
    }
    function run(path) {
        if (!valid) return;
        reset();
        destination = path;
        const options = {filter: metadata.text.trim(), needle: terms.text, scope: scope,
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
        const place = Object.assign({}, item.place, {focusId: item.id, focusPath: item.path,
            focusHit: openText ? item.hit : null});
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
        function onDiscoveryLoaded(data) {
            if (!root.pending) return;
            root.pending = false;
            if (!root.opened) return;
            root.problem = data.error || "";
            if (root.problem) return;
            root.report = data;
            if (data.exported) root.saved = root.destination;
            root.issues = data.omitted > 0 && !data.count;
            list.currentIndex = root.results.length ? 0 : -1;
        }
    }
    Shortcut { sequence: "Escape"; enabled: root.visible && root.owner.active; onActivated: root.dismiss() }
    component Choice: OperationSelect {
        density: Theme.operationCreateDensity
        Layout.minimumWidth: 0
        Layout.preferredWidth: 1
        Layout.fillWidth: true
        Layout.preferredHeight: root.formHeight
        Accessible.name: currentText
    }
    component Field: OperationField {
        density: Theme.operationCreateDensity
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
        color: Theme.textSecondary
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
        Action {
            objectName: "toggleInventory"
            enabled: !root.pending
            text: root.inventory ? qsTrId("discover.title") : qsTrId("discover.export")
            onClicked: root.inventory = !root.inventory
        }
        Action { text: qsTrId("tabs.closeCommand"); onClicked: root.dismiss() }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: Theme.mainFileActionGap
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
        Choice {
            id: order
            objectName: "discoveryOrder"
            onActivated: if (root.report.count !== undefined) root.run("")
            model: [qsTrId("discover.asc"), qsTrId("discover.desc")]
        }
    }
    RowLayout {
        visible: root.scope === "folder"
        enabled: !root.pending
        Layout.fillWidth: true
        OperationPathText {
            Layout.fillWidth: true
            text: DiskPaths.toNativeSeparators(root.folder)
            font.family: Theme.userDataFontFamily
            font.pixelSize: Theme.mainBodySize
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
        Layout.fillWidth: true
        spacing: Theme.mainFileActionGap
        Field {
            id: terms
            objectName: "discoveryNeedle"
            enabled: !root.pending
            placeholderText: qsTrId("discover.needle")
        }
        Field {
            id: metadata
            objectName: "discoveryFilter"
            enabled: !root.pending
            placeholderText: qsTrId("discover.filter")
        }
        Action {
            objectName: "runDiscovery"
            primary: !root.inventory
            enabled: root.pending || root.valid
            text: root.pending ? qsTrId("common.cancel") : qsTrId("discover.run")
            onClicked: root.pending ? root.controller.cancelDiscovery() : root.run("")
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
    RowLayout {
        Layout.fillWidth: true
        visible: root.report.count !== undefined || root.pending || root.problem.length > 0
        BusyIndicator {
            visible: running
            running: root.pending
            Layout.preferredWidth: root.formHeight
            Layout.preferredHeight: root.formHeight
        }
        Info {
            color: root.problem ? Theme.menuDanger : root.report.truncated ? Theme.resultWarningInk : Theme.textSecondary
            text: root.problem || (root.pending ? qsTrId("manage.checking")
                : root.report.truncated ? qsTrId("recovery.truncated") + qsTrId("common.separator") + qsTrId("discover.limit")
                : qsTrId("discover.summary").arg(root.report.scanned || 0).arg(root.report.count || 0))
        }
        Action {
            visible: root.report.omitted > 0
            text: root.issues ? qsTrId("editor.back") : qsTrId("discover.issues").arg(root.report.omitted || 0)
            onClicked: root.issues = !root.issues
        }
        Action {
            visible: !root.issues && !root.report.exported && list.currentIndex >= 0 && list.count > 0
            text: qsTrId("search.locate")
            onClicked: root.visit(root.results[list.currentIndex], false)
        }
    }
    Rectangle {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 0
        radius: Theme.operationFieldRadius
        color: Theme.surface
        border.color: Theme.border
        clip: true
        ColumnLayout {
            anchors.centerIn: parent
            width: Math.max(0, parent.width - 2 * Theme.mainPaneInset)
            visible: !list.count && !root.problem
            Info {
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: root.pending ? qsTrId("manage.checking") : root.saved ? qsTrId("discover.saved")
                    : root.report.omitted > 0 ? qsTrId("discover.issues").arg(root.report.omitted)
                    : root.report.count === 0 ? qsTrId("ui.4031b1da2311") : qsTrId("discover.hint")
            }
            OperationPathText {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                visible: !!root.saved
                text: DiskPaths.toNativeSeparators(root.saved)
                font.family: Theme.userDataFontFamily
                font.pixelSize: Theme.mainBodySize
                color: Theme.text
            }
            Action {
                Layout.alignment: Qt.AlignHCenter
                visible: root.report.count === 0 && !root.saved
                text: qsTrId("discover.clear")
                onClicked: { terms.clear(); metadata.clear(); root.reset(); terms.forceActiveFocus(); }
            }
        }
        ListView {
            id: list
            objectName: "discoveryResults"
            anchors.fill: parent
            anchors.margins: Theme.mainFileActionGap
            clip: true
            model: root.results
            ScrollBar.vertical: ScrollBar {}
            Keys.onReturnPressed: root.visit(root.results[currentIndex], true)
            delegate: ItemDelegate {
                id: row
                required property var modelData
                required property int index
                width: list.width
                padding: Theme.mainFileActionGap
                leftPadding: Theme.mainPaneInset
                rightPadding: Theme.mainPaneInset
                height: content.implicitHeight + topPadding + bottomPadding
                hoverEnabled: true
                Accessible.name: first.text + ", " + secondary.text
                background: Rectangle {
                    radius: Theme.operationControlRadius
                    color: row.ListView.isCurrentItem ? Theme.selection : row.hovered ? Theme.controlHover : "transparent"
                }
                onClicked: { list.currentIndex = index; list.forceActiveFocus(); }
                onDoubleClicked: root.visit(modelData, true)
                contentItem: ColumnLayout {
                    id: content
                    spacing: Theme.mainUnits(2)
                    Info {
                        id: first
                        color: Theme.text
                        font.family: Theme.userDataFontFamily
                        elide: Text.ElideMiddle
                        text: row.modelData.path || row.modelData.name || ""
                        font.weight: Font.DemiBold
                    }
                    Info {
                        id: secondary
                        font.family: Theme.userDataFontFamily
                        elide: Text.ElideMiddle
                        text: {
                            const p = row.modelData.place;
                            if (p) return [DiskPaths.toNativeSeparators(p.source)].concat(p.layers.map(l => l.name)).join(" / ") + "    #" + row.modelData.id;
                            switch (row.modelData.kind) {
                            case "password": return qsTrId("discover.password");
                            case "limit": return qsTrId("discover.limit");
                            case "skipped": return qsTrId("discover.skipped");
                            default: return qsTrId("discover.failed");
                            }
                        }
                    }
                    Info {
                        visible: !!row.modelData.hit
                        color: Theme.accentInk
                        font.family: Theme.userDataFontFamily
                        text: row.modelData.hit ? row.modelData.hit.line + "    " + row.modelData.hit.excerpt : ""
                    }
                }
            }
        }
    }
}
