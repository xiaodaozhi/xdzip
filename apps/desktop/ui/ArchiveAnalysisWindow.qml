pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "DiskPaths.js" as DiskPaths

OperationWindow {
    id: root
    objectName: "archiveAnalysisWindow"
    required property var controller
    property var report: ({})
    property string session: ""
    property string error: ""
    property bool loading: false
    signal dismissed()
    readonly property bool inspecting: !!report.inspection
    title: inspecting ? qsTrId("inspect.title") : qsTrId("analysis.title")
    modality: Qt.WindowModal
    clientWidth: Theme.operationAnalysisWidth
    requestedHeight: Math.min(Theme.operationAnalysisClientHeight,
                              Screen.desktopAvailableHeight - Theme.confirmationScreenMargin)
    readonly property bool ready: !!report.total && controller.sessionId === session
    readonly property var summary: report.total || ({})
    readonly property bool grouped: mode.currentIndex < 2
    readonly property var paletteColors: ["#407ce1", "#16958b", "#9465cf", "#cf8536", "#c5587d", "#518ca9"]
    readonly property real labelSize: Theme.operationResultBodySize
    readonly property real sizeWidth: Math.ceil(100 * Theme.fontScale)
    readonly property real ratioWidth: Math.ceil(74 * Theme.fontScale)
    readonly property var rows: {
        if (!ready) return [];
        switch (mode.currentIndex) {
        case 0: return report.directories;
        case 1: return report.types;
        case 2: return report.largest;
        case 3: return report.low_savings;
        default: {
            const matches = [];
            for (const group of report.duplicate_candidates) {
                for (const row of group.examples)
                    matches.push({name: row.name, id: row.id, parent: row.parent, size: row.size,
                                  packed_size: row.packed_size, ratio_percent: row.ratio_percent,
                                  crc: group.crc32, count: group.files});
            }
            return matches;
        }
        }
    }
    function openForCurrentArchive() {
        if (visible) { present(); return; }
        startAnalysis();
        present();
        closeButton.forceActiveFocus();
    }
    function inspect(entry: int) {
        if (loading) return;
        session = controller.sessionId;
        report = {inspection: true};
        error = "";
        loading = true;
        const flick = scroll.contentItem as Flickable;
        if (flick) flick.contentY = 0;
        if (!controller.requestAnalysis(true, entry)) {
            loading = false;
            error = qsTrId("analysis.failed");
        }
        if (!visible) present();
        closeButton.forceActiveFocus();
    }
    function reasons(row) {
        const labels = {
            nested: qsTrId("inspect.nested"), link: qsTrId("inspect.link"), path: qsTrId("inspect.path"),
            confusable: qsTrId("inspect.confusable"), deep: qsTrId("inspect.deep"),
            ratio: qsTrId("inspect.ratio"), double: qsTrId("inspect.double"),
            active: qsTrId("inspect.active"), mismatch: qsTrId("inspect.mismatch")
        };
        const parts = [];
        if (row.facts.length)
            parts.push(qsTrId("inspect.fact").arg(row.facts.map(k => labels[k]).join(" ")));
        if (row.hints.length)
            parts.push(qsTrId("inspect.hint").arg(row.hints.map(k => labels[k]).join(" ")));
        return parts.join("\n");
    }
    function startAnalysis() {
        session = controller.sessionId;
        report = {};
        mode.currentIndex = 0;
        error = "";
        loading = true;
        if (!controller.requestAnalysis()) {
            loading = false;
            error = qsTrId("analysis.failed");
        }
    }
    onVisibleChanged: {
        if (!visible && session) {
            loading = false;
            controller.dismissAnalysis(session);
            session = "";
            report = {};
            dismissed();
        }
    }
    onActiveFocusItemChanged: if (visible) Qt.callLater(() => root.revealFocus(scroll))
    Connections {
        target: root.controller
        function onAnalysisLoaded(data) {
            if (!root.loading) return;
            root.loading = false;
            if (data.error || root.session !== root.controller.sessionId)
                root.error = data.error || qsTrId("analysis.failed");
            else root.report = data;
        }
    }
    function sizeLabel(value) {
        if (value === null || value === undefined) return qsTrId("about.unknown");
        const units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
        let unit = 0;
        while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit++; }
        return Number(value).toLocaleString(Qt.locale(), "f", Number.isInteger(value) ? 0 : 1) + " " + units[unit];
    }
    function pct(value) {
        if (value === null || value === undefined) return qsTrId("about.unknown");
        const rounded = Math.round(value * 10) / 10;
        return rounded.toLocaleString(Qt.locale(), "f", Number.isInteger(rounded) ? 0 : 1) + "%";
    }
    function label(row) {
        if (row.other) return qsTrId("analysis.other");
        return row.name || (mode.currentIndex === 1 ? qsTrId("analysis.noType") : qsTrId("analysis.root"));
    }
    function locate(row) {
        if (row.id && controller.locateAnalysis(session, row.parent || "", row.id))
            close();
    }
    function details(row) {
        const name = label(row);
        const count = grouped && row.files ? ", " + qsTrId("analysis.files").arg(row.files) : "";
        return name + count + ", " + qsTrId("analysis.original") + " " + sizeLabel(row.size)
                + ", " + qsTrId("analysis.packed") + " " + sizeLabel(row.packed_size);
    }
    // Recursively split the longest axis near half of the visible area.
    // All weighting comes from the runtime's known original byte counts.
    function tiles(values, width, height) {
        const result = [];
        const items = [];
        let total = 0;
        for (let i = 0; i < values.length; ++i) {
            const bytes = values[i].known_size;
            if (bytes > 0) { items.push({index: i, bytes: bytes}); total += bytes; }
        }
        function split(first, last, bytes, x, y, w, h) {
            if (last - first === 1) {
                result.push({index: items[first].index, x: x, y: y, w: w, h: h,
                             share: 100 * bytes / total});
                return;
            }
            let middle = first + 1;
            let a = items[first].bytes;
            while (middle < last - 1 && 2 * a + items[middle].bytes <= bytes)
                a += items[middle++].bytes;
            const wide = w >= h;
            const dx = wide ? Math.round(w * a / bytes) : 0;
            const dy = wide ? 0 : Math.round(h * a / bytes);
            split(first, middle, a, x, y, wide ? dx : w, wide ? h : dy);
            split(middle, last, bytes - a, x + dx, y + dy, w - dx, h - dy);
        }
        if (total > 0) split(0, items.length, total, 0, 0, width, height);
        return result;
    }

    component Caption: Text {
        font.pixelSize: Theme.operationResultBodySize
        color: Theme.textSecondary
        textFormat: Text.PlainText
        elide: Text.ElideRight
        maximumLineCount: 1
        verticalAlignment: Text.AlignVCenter
    }
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        ScrollView {
            id: scroll
            objectName: "analysisScroll"
            Layout.fillHeight: true
            Layout.fillWidth: true
            Layout.minimumHeight: 0
            clip: true
            contentWidth: availableWidth
            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
            ColumnLayout {
                width: scroll.availableWidth
                spacing: 0
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: Theme.confirmationContentInset
                    spacing: Theme.confirmationSectionGap
                    RowLayout {
                        Layout.fillWidth: true
                        OperationPathText {
                            verticalAlignment: Text.AlignVCenter
                            objectName: "analysisArchiveName"
                            fullPath: root.controller.sourcePath ? DiskPaths.toNativeSeparators(root.controller.sourcePath) : text
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            font.family: Theme.userDataFontFamily
                            font.pixelSize: Theme.operationHeaderTitleSize
                            font.weight: Font.DemiBold
                            text: root.controller.title
                            color: Theme.text
                            elide: Text.ElideMiddle
                            Accessible.name: text
                        }
                        Caption {
                            visible: root.ready
                            text: root.ready ? qsTrId("analysis.files").arg(Number(root.summary.files).toLocaleString(Qt.locale(), "f", 0)) : ""
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: root.loading || root.error.length > 0
                        text: root.loading ? qsTrId("analysis.loading") : root.error
                        font.pixelSize: root.error.length ? root.labelSize : Theme.operationSupportFontSize
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: root.error ? Theme.menuDanger : Theme.textSecondary
                    }
                    ColumnLayout {
                        visible: root.inspecting && !root.loading && !root.error
                        Layout.fillWidth: true
                        spacing: Theme.confirmationSectionGap
                        Rectangle {
                            Layout.fillWidth: true
                            border.color: Theme.operationCardBorder
                            implicitHeight: coverage.implicitHeight + 24
                            radius: Theme.operationResultCardRadius
                            color: Theme.operationCard
                            Text {
                                id: coverage
                                objectName: "inspectionCoverage"
                                anchors.centerIn: parent
                                width: parent.width - 28
                                font.pixelSize: Theme.operationResultBodySize
                                color: Theme.text
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                text: root.report.entries ? qsTrId("inspect.coverage").arg(root.report.scanned)
                                    .arg(root.report.files).arg(root.report.flagged).arg(root.report.entries.length) : ""
                            }
                        }
                        Repeater {
                            model: root.report.entries || []
                            delegate: ItemDelegate {
                                id: finding
                                required property var modelData
                                required property int index
                                readonly property bool flagged: modelData.facts.length > 0 || modelData.hints.length > 0
                                objectName: "inspectionRow" + index
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                                padding: 12
                                implicitHeight: findingBody.implicitHeight + 24
                                Accessible.name: [fileName.text, recordId.text, types.text, evidence.text, qsTrId("search.locate")].join(", ")
                                onClicked: root.locate(modelData)
                                background: Rectangle {
                                    radius: Theme.operationResultCardRadius
                                    border.color: finding.visualFocus ? Theme.accent : Theme.operationCardBorder
                                    color: finding.hovered || finding.visualFocus ? Theme.controlHover
                                        : finding.flagged ? Theme.resultWarningSurface : Theme.operationCard
                                }
                                contentItem: ColumnLayout {
                                    id: findingBody
                                    spacing: 5
                                    RowLayout {
                                        Layout.fillWidth: true
                                        OperationPathText {
                                            id: fileName
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            font.pixelSize: Theme.operationResultBodySize
                                            font.family: Theme.userDataFontFamily
                                            font.weight: Font.DemiBold
                                            text: finding.modelData.name
                                            fullPath: text
                                            color: Theme.text
                                        }
                                        Caption {
                                            id: recordId
                                            text: "#" + finding.modelData.id
                                            font.pixelSize: Theme.operationResultNoteSize
                                        }
                                        UiIcon {
                                            Layout.preferredWidth: Theme.menuIconSize
                                            Layout.preferredHeight: Theme.menuIconSize
                                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-right.png"
                                        }
                                    }
                                    Text {
                                        id: types
                                        Layout.fillWidth: true
                                        visible: !finding.modelData.directory
                                        text: qsTrId("inspect.types").arg(finding.modelData.extension || qsTrId("analysis.noType"))
                                            .arg(!finding.modelData.scanned ? qsTrId("inspect.skipped") : finding.modelData.text ? qsTrId("inspect.text") : finding.modelData.kind || qsTrId("about.unknown"))
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        font.pixelSize: Theme.operationResultBodySize
                                        color: Theme.textSecondary
                                    }
                                    Text {
                                        id: evidence
                                        Layout.fillWidth: true
                                        visible: text.length > 0
                                        text: root.reasons(finding.modelData)
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        font.pixelSize: Theme.operationResultBodySize
                                        color: finding.modelData.facts.length ? Theme.menuDanger : Theme.resultWarningInk
                                    }
                                }
                            }
                        }
                    }
                    ReportCard {
                        visible: root.ready
                        Layout.fillWidth: true
                        implicitHeight: summaryRow.implicitHeight + 2 * inset
                        RowLayout {
                            id: summaryRow
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width
                            uniformCellSizes: true
                            spacing: 0
                            Repeater {
                                model: [qsTrId("analysis.original"), qsTrId("analysis.packed"), qsTrId("analysis.ratio")]
                                delegate: Item {
                                    id: metric
                                    required property int index
                                    required property string modelData
                                    Layout.fillWidth: true
                                    implicitHeight: metricBody.implicitHeight
                                    Rectangle { width: 1; height: parent.height; color: Theme.border; visible: metric.index > 0 }
                                    Column {
                                        id: metricBody
                                        x: 14
                                        width: parent.width - 28
                                        spacing: 5
                                        Caption {
                                            width: parent.width
                                            text: metric.modelData
                                            fontSizeMode: Text.HorizontalFit
                                            minimumPixelSize: 11
                                        }
                                        Caption {
                                            width: parent.width
                                            color: Theme.text
                                            font.family: Theme.userDataFontFamily
                                            font.pixelSize: Theme.operationMetricValueSize
                                            font.weight: Font.DemiBold
                                            fontSizeMode: Text.HorizontalFit
                                            minimumPixelSize: 12
                                            text: metric.index === 2 ? root.pct(root.summary.ratio_percent)
                                                : root.sizeLabel(metric.index === 0 ? root.summary.size : root.summary.packed_size)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    RowLayout {
                        visible: root.ready
                        Layout.fillWidth: true
                        spacing: 12
                        OperationSelect {
                            id: mode
                            objectName: "analysisMode"
                            Layout.preferredWidth: Math.min(implicitWidth + 24, 330)
                            Layout.minimumWidth: Math.min(210 * Theme.fontScale, 300)
                            implicitContentWidthPolicy: ComboBox.WidestText
                            model: [qsTrId("analysis.directories"), qsTrId("analysis.types"),
                                    qsTrId("analysis.largest"), qsTrId("analysis.low"), qsTrId("analysis.duplicates")]
                            Accessible.name: qsTrId("analysis.title")
                            onCurrentIndexChanged: {
                                const flick = scroll.contentItem as Flickable;
                                if (flick) flick.contentY = 0;
                            }
                        }
                        Text {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            horizontalAlignment: Text.AlignRight
                            font.pixelSize: Theme.operationResultNoteSize
                            color: Theme.textSecondary
                            textFormat: Text.PlainText
                            wrapMode: Text.Wrap
                            text: root.grouped ? qsTrId("analysis.mapNote") : mode.currentIndex === 3
                                ? qsTrId("analysis.lowNote") : mode.currentIndex === 4
                                ? qsTrId("analysis.duplicateNote") : qsTrId("analysis.rankNote")
                        }
                    }
                    Item {
                        id: chart
                        objectName: "analysisTreemap"
                        visible: root.grouped && root.ready && root.summary.known_size > 0
                        Layout.fillWidth: true
                        implicitHeight: Theme.operationAnalysisMapHeight
                        clip: true
                        Repeater {
                            model: chart.visible ? root.tiles(root.rows, chart.width + 4, chart.height + 4) : []
                            delegate: ItemDelegate {
                                id: tile
                                required property var modelData
                                readonly property var row: root.rows[modelData.index] || ({})
                                objectName: "analysisTile" + modelData.index
                                x: modelData.x
                                y: modelData.y
                                width: Math.max(0, modelData.w - 4)
                                height: Math.max(0, modelData.h - 4)
                                visible: width > 0 && height > 0
                                padding: 0
                                clip: true
                                enabled: !!row.id
                                Accessible.name: root.details(row)
                                onClicked: root.locate(row)
                                CommandTooltip {
                                    requested: tile.hovered
                                    singleLine: true
                                    userData: true
                                    text: tile.Accessible.name
                                }
                                background: Rectangle {
                                    radius: 5
                                    readonly property color swatch: root.paletteColors[tile.modelData.index % root.paletteColors.length]
                                    color: Qt.tint(Theme.surface, Qt.rgba(swatch.r, swatch.g, swatch.b,
                                                   (Theme.dark ? 0.32 : 0.16) + (tile.hovered ? 0.12 : 0)))
                                    border.color: tile.visualFocus ? Theme.accentIndicator : "transparent"
                                }
                                contentItem: Item {
                                    Column {
                                        anchors.verticalCenter: parent.verticalCenter
                                        x: 12
                                        width: Math.max(0, parent.width - 24)
                                        visible: width > 36 * Theme.fontScale && tile.height > tileName.implicitHeight + 6
                                        spacing: 3
                                        OperationPathText {
                                            verticalAlignment: Text.AlignVCenter
                                            font.pixelSize: Theme.operationResultBodySize
                                            id: tileName
                                            width: parent.width
                                            font.family: Theme.userDataFontFamily
                                            font.weight: Font.DemiBold
                                            text: root.label(tile.row)
                                            color: Theme.text
                                            elide: Text.ElideMiddle
                                        }
                                        Caption {
                                            width: parent.width
                                            visible: tile.height > tileName.implicitHeight + implicitHeight + 10 && implicitWidth <= width
                                            text: root.pct(tile.modelData.share)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Text {
                        visible: root.ready && !root.loading && !root.error && !root.rows.length
                        Layout.fillWidth: true
                        text: mode.currentIndex === 4 ? qsTrId("discover.noCandidates") : qsTrId("analysis.empty")
                        wrapMode: Text.Wrap
                        font.pixelSize: root.labelSize
                        color: Theme.textSecondary
                        horizontalAlignment: Text.AlignHCenter
                        padding: 20
                    }
                    OperationButton {
                        visible: !root.loading && (root.error.length > 0 || (root.ready && !root.rows.length && mode.currentIndex > 0))
                        Layout.alignment: Qt.AlignHCenter
                        text: root.error ? qsTrId("retry.action") : qsTrId("analysis.directories")
                        onClicked: { if (root.error) root.startAnalysis(); else mode.currentIndex = 0; }
                    }
                    ReportCard {
                        visible: root.ready && root.rows.length > 0
                        Layout.fillWidth: true
                        listSurface: true
                        implicitHeight: analysisList.implicitHeight + 2 * Theme.operationControlVerticalInset
                        Rectangle {
                            x: 1
                            y: 1
                            width: parent.width - 2
                            height: Theme.operationAnalysisRowHeight + Theme.operationControlVerticalInset - 1
                            radius: parent.radius - 1
                            bottomLeftRadius: 0
                            bottomRightRadius: 0
                            color: Theme.operationCard
                        }
                        ColumnLayout {
                            id: analysisList
                            readonly property real rowInset: Theme.operationControlHorizontalInset
                            readonly property real columnGap: Theme.operationAddingRowGap
                            readonly property real markerSize: 10
                            readonly property bool showMarker: root.grouped || mode.currentIndex === 4

                            anchors.fill: parent
                            anchors.margins: Theme.operationControlVerticalInset
                            spacing: 0
                            RowLayout {
                                objectName: "analysisListHeader"
                                Layout.fillWidth: true
                                Layout.preferredHeight: Theme.operationAnalysisRowHeight
                                Layout.leftMargin: analysisList.rowInset
                                Layout.rightMargin: analysisList.rowInset
                                spacing: analysisList.columnGap
                                Caption {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    leftPadding: analysisList.showMarker ? analysisList.markerSize + analysisList.columnGap : 0
                                    horizontalAlignment: Text.AlignLeft
                                    text: root.grouped ? mode.currentText : qsTrId("analysis.file")
                                }
                                Caption { Layout.preferredWidth: root.sizeWidth; text: qsTrId("analysis.original"); horizontalAlignment: Text.AlignRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 10 }
                                Caption { Layout.preferredWidth: root.ratioWidth; text: qsTrId("analysis.ratio"); horizontalAlignment: Text.AlignRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 10 }
                                Item { Layout.preferredWidth: Theme.menuIconSize }
                            }
                            Repeater {
                                model: root.rows
                                delegate: ItemDelegate {
                                    id: entry
                                    required property int index
                                    required property var modelData
                                    objectName: "analysisEntry" + index
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    implicitHeight: Math.max(Theme.operationAnalysisRowHeight, line.implicitHeight + 16)
                                    padding: 0
                                    leftPadding: analysisList.rowInset
                                    rightPadding: analysisList.rowInset
                                    enabled: !!modelData.id
                                    Accessible.name: root.details(modelData) + ", " + root.pct(modelData.ratio_percent)
                                    onClicked: root.locate(modelData)
                                    CommandTooltip {
                                        requested: entry.hovered
                                        singleLine: true
                                        userData: true
                                        text: entry.Accessible.name
                                    }
                                    background: Rectangle {
                                        radius: Theme.operationControlRadius
                                        color: entry.hovered || entry.visualFocus ? Theme.controlHover : "transparent"
                                        Rectangle { width: parent.width; height: 1; color: Theme.border }
                                    }
                                    contentItem: RowLayout {
                                        id: line
                                        spacing: analysisList.columnGap
                                        Rectangle {
                                            visible: analysisList.showMarker
                                            Layout.preferredWidth: analysisList.markerSize
                                            Layout.preferredHeight: analysisList.markerSize
                                            radius: 2
                                            color: root.paletteColors[(root.grouped ? entry.index : Math.floor(entry.index / 2)) % root.paletteColors.length]
                                        }
                                        Column {
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 0
                                            spacing: 3
                                            OperationPathText {
                                                verticalAlignment: Text.AlignVCenter
                                                font.pixelSize: Theme.operationResultBodySize
                                                width: parent.width
                                                text: root.label(entry.modelData)
                                                textFormat: Text.PlainText
                                                font.family: Theme.userDataFontFamily
                                                elide: Text.ElideMiddle
                                                horizontalAlignment: Text.AlignLeft
                                                color: Theme.text
                                            }
                                            Caption {
                                                width: parent.width
                                                visible: !root.grouped
                                                text: visible ? "#" + entry.modelData.id + (entry.modelData.crc ? "    CRC32 " + entry.modelData.crc
                                                    + "    " + qsTrId("analysis.files").arg(entry.modelData.count) : "") : ""
                                                font.pixelSize: Theme.operationResultNoteSize
                                            }
                                        }
                                        Caption { Layout.preferredWidth: root.sizeWidth; font.family: Theme.userDataFontFamily; text: root.sizeLabel(entry.modelData.size); horizontalAlignment: Text.AlignRight; color: Theme.text; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 10 }
                                        Caption { Layout.preferredWidth: root.ratioWidth; font.family: Theme.userDataFontFamily; text: root.pct(entry.modelData.ratio_percent); horizontalAlignment: Text.AlignRight; fontSizeMode: Text.HorizontalFit; minimumPixelSize: 10 }
                                        UiIcon {
                                            Layout.preferredWidth: Theme.menuIconSize
                                            Layout.preferredHeight: Theme.menuIconSize
                                            opacity: entry.enabled ? 1 : 0
                                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-right.png"
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        OperationFooter {
            id: footer
            Layout.fillWidth: true
            OperationFooterButton {
                objectName: "analysisInspect"
                visible: root.ready || root.inspecting
                enabled: !root.loading
                text: root.inspecting ? qsTrId("analysis.title") : qsTrId("inspect.title")
                onClicked: if (root.inspecting) root.startAnalysis(); else root.inspect(0)
            }
            OperationFooterButton {
                objectName: "analysisExport"
                visible: root.ready
                text: qsTrId("analysis.export")
                onClicked: if (!root.controller.exportAnalysis(root.session, root)) root.error = qsTrId("analysis.exportFailed")
            }
            OperationFooterButton {
                id: closeButton
                objectName: "analysisClose"
                text: root.loading ? qsTrId("common.cancel") : qsTrId("tabs.closeCommand")
                primary: true
                onClicked: root.close()
            }
        }
    }
}
