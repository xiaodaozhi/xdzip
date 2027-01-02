pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0

Rectangle {
    id: panel
    required property var detail
    required property var sizeFormatter
    required property var iconForFile
    property var preview: ({})
    property bool previewActive: false
    property bool previewDeferred: false
    property bool canPreview: false
    readonly property bool imageProviderReady: PreviewImages.ready()
    readonly property bool supportsPreview: selectionCount === 1 && Boolean(detail.previewSupported)
    readonly property bool previewPending: preview.state === "loading" || preview.state === "password"
    signal fontRequested(string id, string sample, int pixels, bool dark)
    readonly property bool mediaPrompt: supportsPreview && !!detail.media && !preview.state
    readonly property bool specialPreview: preview.state === "font" || preview.state === "media" || mediaPrompt
    signal previewRequested(string id)
    signal previewContinued(string id)
    signal previewCancelled
    property int selectionCount: 0
    required property var previewSelectionEntries
    property bool standalone: false
    readonly property bool showCloseAction: !standalone
    property bool closeHoverEnabled: true
    property bool canExtract: false
    property WallpaperView wallpaperBackdrop: null
    readonly property real previewTintOpacity: 1 - Theme.wallpaperArchiveExposure * Theme.wallpaperArchivePreviewExposure
    readonly property color secondaryInk: wallpaperBackdrop ? Theme.wallpaperGlassInk : Theme.textSecondary
    readonly property color dangerInk: wallpaperBackdrop ? Theme.wallpaperGlassDangerInk : Theme.menuDanger
    readonly property color dividerColor: wallpaperBackdrop ? Theme.wallpaperGlassBorder : Theme.border
    property point wallpaperOrigin
    signal viewRequested(string id)
    signal extractRequested(string id)
    signal closeRequested

    function previewBackdropPosition(item, inset, scrollPosition) {
        // Track the Flickable's position so the photo stays aligned during scrolling.
        const offset = item.mapToItem(panel, inset, inset);
        return Qt.point(wallpaperOrigin.x + offset.x, wallpaperOrigin.y + offset.y);
    }

    component Caption: Text {
        Layout.fillWidth: true
        Layout.minimumWidth: 0
        color: panel.secondaryInk
        font.pixelSize: Theme.mainPropertySize
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }
    Component {
        id: mediaStart
        ColumnLayout {
            spacing: Theme.contentPreviewGap
            UiIcon {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: Theme.contentPreviewIconSize
                Layout.preferredHeight: Theme.contentPreviewIconSize
                source: panel.iconForFile(panel.detail.name || "", false)
                fillMode: Image.PreserveAspectFit
            }
            OperationButton {
                objectName: "readMediaInfo"
                Layout.alignment: Qt.AlignHCenter
                Layout.maximumWidth: special.width
                text: qsTrId("asset.read")
                enabled: panel.canPreview
                onClicked: panel.previewRequested(String(panel.detail.id))
            }
        }
    }
    Component {
        id: mediaInfo
        ColumnLayout {
            id: media
            objectName: "mediaInfo"
            spacing: Theme.contentPreviewGap
            readonly property var dataMap: panel.preview.info || ({})
            function time(ms: real): string {
                const seconds = Math.floor(ms / 1000);
                const base = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60]
                    .map(n => String(n).padStart(2, "0")).join(":");
                return ms % 1000 ? base + "." + String(ms % 1000).padStart(3, "0") : base;
            }
            RowLayout {
                spacing: Theme.contentPreviewGap
                Caption {
                    objectName: "mediaContainer"
                    text: media.dataMap.format || ""
                    color: Theme.text
                    font.weight: Font.DemiBold
                }
                Caption {
                    objectName: "mediaDuration"
                    visible: !!media.dataMap.ms
                    Layout.fillWidth: false
                    text: visible ? media.time(media.dataMap.ms) : ""
                    Accessible.name: qsTrId("asset.duration") + " " + text
                }
            }
            Repeater {
                model: media.dataMap.tracks || []
                ColumnLayout {
                    id: track
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    spacing: Theme.mainToolbarContentGap
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: 1
                        color: panel.dividerColor
                    }
                    RowLayout {
                        spacing: Theme.contentPreviewGap
                        Caption {
                            text: (track.modelData.type === "video" ? qsTrId("asset.video")
                                : track.modelData.type === "audio" ? qsTrId("asset.audio")
                                : qsTrId("asset.subtitles")) + " " + (track.index + 1)
                            color: Theme.text
                        }
                        Caption {
                            Layout.fillWidth: false
                            text: track.modelData.codec || ""
                            color: Theme.accentInk
                        }
                    }
                    Caption {
                        objectName: "mediaTrack" + track.index
                        visible: text.length > 0
                        text: {
                            const t = track.modelData;
                            const parts = [];
                            if (t.width && t.height) parts.push(t.width + " × " + t.height);
                            if (t.fps) parts.push(t.fps + " fps");
                            if (t.rate) parts.push(t.rate + " Hz");
                            if (t.channels) parts.push(qsTrId("asset.channels").arg(t.channels));
                            if (t.bitrate) parts.push(Math.round(t.bitrate / 100) / 10 + " kbit/s");
                            return parts.join(Qt.locale().name.startsWith("zh") ? "，" : ", ");
                        }
                    }
                }
            }
        }
    }
    Component {
        id: fontInfo
        ColumnLayout {
            id: specimen
            objectName: "fontInfo"
            spacing: Theme.contentPreviewGap
            readonly property bool dark: Theme.dark
            readonly property string entry: String(panel.detail.id || "")
            onDarkChanged: redraw.restart()
            Timer {
                id: redraw
                interval: 240
                onTriggered: if (panel.previewActive && panel.preview.state === "font")
                    panel.fontRequested(specimen.entry, example.text, Number(sizeChoice.currentText), specimen.dark)
            }
            Component.onCompleted: redraw.start()
            Caption {
                objectName: "fontFamily"
                text: panel.preview.family || panel.detail.name || ""
                font.weight: Font.DemiBold
                color: Theme.text
                maximumLineCount: 2
                elide: Text.ElideRight
            }
            Caption {
                objectName: "fontStyle"
                visible: text.length > 0
                text: [panel.preview.style, panel.preview.weight ? qsTrId("asset.weight").arg(panel.preview.weight) : ""]
                    .filter(v => !!v).join("  ")
            }
            Flickable {
                id: strip
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Theme.contentPreviewIconSize, glyphs.height) + Theme.contentPreviewGap
                clip: true
                contentWidth: Math.max(width, glyphs.width)
                contentHeight: height
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.horizontal: ScrollBar { policy: strip.contentWidth > strip.width ? ScrollBar.AlwaysOn : ScrollBar.AlwaysOff }
                Image {
                    id: glyphs
                    objectName: "fontGlyphs"
                    x: Math.max(0, (strip.width - width) / 2)
                    y: (strip.height - height - Theme.contentPreviewGap) / 2
                    source: panel.preview.image || ""
                    width: implicitWidth / 2
                    height: implicitHeight / 2
                    asynchronous: true
                    cache: false
                    smooth: true
                    onSourceChanged: strip.contentX = 0
                    Accessible.role: Accessible.Graphic
                    Accessible.name: example.text || example.placeholderText
                }
                BusyIndicator {
                    anchors.centerIn: parent
                    width: Theme.contentPreviewSpinnerSize
                    height: width
                    running: !!panel.preview.pending && !panel.preview.image
                    visible: running
                }
            }
            RowLayout {
                spacing: Theme.mainToolbarContentGap
                readonly property real controlHeight: Math.max(example.implicitHeight, sizeChoice.implicitHeight)
                OperationField {
                    id: example
                    Layout.preferredHeight: parent.controlHeight
                    objectName: "fontExample"
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    maximumLength: 48
                    placeholderText: "Aa Bb 123"
                    Accessible.name: qsTrId("asset.sample")
                    onTextChanged: redraw.restart()
                    onAccepted: { redraw.stop(); redraw.triggered(); }
                }
                OperationSelect {
                    id: sizeChoice
                    Layout.preferredHeight: parent.controlHeight
                    objectName: "fontPixelSize"
                    model: ["12", "16", "20", "24", "28", "32", "36", "40", "48"]
                    currentIndex: 5
                    Layout.preferredWidth: Math.ceil(widestOption) + leftPadding + rightPadding + Theme.mainToolbarContentGap
                    Accessible.name: qsTrId("asset.size")
                    onActivated: redraw.restart()
                }
            }
            Caption {
                objectName: "fontMissing"
                visible: text.length > 0
                color: panel.dangerInk
                text: panel.preview.message || (glyphs.status === Image.Error ? qsTrId("preview.failed")
                    : panel.preview.missing ? qsTrId("asset.missing").arg(panel.preview.missing) : "")
            }
        }
    }

    color: Theme.inspector
    Rectangle {
        objectName: "inspectorDivider"
        width: 1
        height: parent.height
        color: panel.dividerColor
    }
    PaneHeader {
        id: header
        objectName: "inspectorPaneHeader"
        anchors.top: parent.top
        anchors.left: parent.left
        anchors.right: parent.right
        height: implicitHeight
        leftInset: Theme.mainInspectorLeftInset
        rightInset: Theme.mainInspectorRightInset
        actionInset: panel.showCloseAction ? Theme.mainIconButtonSize + Theme.mainUnits(10) : 0
        Text {
            objectName: "inspectorPaneTitle"
            Layout.fillWidth: true
            Layout.fillHeight: true
            text: qsTrId("ui.f3c5fe4dd2da")
            font.pixelSize: Theme.mainPaneTitleSize
            font.weight: Font.DemiBold
            color: Theme.text
            elide: Text.ElideRight
            verticalAlignment: Text.AlignVCenter
        }
        ArchiveAction {
            objectName: "inspectorClose"
            parent: header
            anchors.right: parent.right
            anchors.rightMargin: header.rightInset
            anchors.verticalCenter: parent.verticalCenter
            width: Theme.mainIconButtonSize
            height: Theme.mainIconButtonSize
            visible: panel.showCloseAction
            leftPadding: 0
            rightPadding: 0
            asset: "close"
            hoverEnabled: panel.closeHoverEnabled
            hoverColor: panel.wallpaperBackdrop ? Theme.wallpaperArchiveSelection : Theme.selection
            Accessible.name: qsTrId("ui.0b4ff2491b1d")
            explanation: Accessible.name
            onClicked: panel.closeRequested()
        }
    }
    ScrollView {
        id: scroll
        objectName: "inspectorScroll"
        readonly property var flickable: contentItem
        anchors.top: header.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: Theme.mainInspectorLeftInset
        anchors.rightMargin: Theme.mainInspectorScrollbarRightInset
        anchors.bottomMargin: Theme.mainUnits(20)
        rightPadding: Theme.mainInspectorRightInset - anchors.rightMargin
        contentWidth: availableWidth
        ScrollBar.vertical.objectName: "inspectorVerticalScrollBar"
        ColumnLayout {
            width: scroll.availableWidth
            spacing: 0
            Rectangle {
                id: previewCard
                objectName: "previewContent"
                Layout.fillWidth: true
                implicitHeight: Math.max(Math.round(Theme.mainPreviewHeight),
                    special.item ? (special.item as Item).implicitHeight + 2 * Theme.contentPreviewInset : 0,
                    recovery.visible ? previewStatus.implicitHeight + 2 * Theme.contentPreviewInset : 0)
                radius: Theme.mainPreviewRadius
                color: panel.wallpaperBackdrop ? "transparent" : Theme.canvas
                border.color: panel.dividerColor
                HoverHandler { id: previewHover; acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad }
                WallpaperView {
                    objectName: "contentPreviewGlass"
                    anchors.fill: parent
                    anchors.margins: previewCard.border.width
                    visible: !!panel.wallpaperBackdrop
                    backdrop: visible ? panel.wallpaperBackdrop : null
                    backdropOffset: visible ? panel.previewBackdropPosition(previewCard, anchors.margins,
                        scroll.flickable.contentY + scroll.y + previewCard.y) : Qt.point(0, 0)
                    radius: previewCard.radius - anchors.margins
                    tint: Qt.rgba(Theme.canvas.r, Theme.canvas.g, Theme.canvas.b, panel.previewTintOpacity)
                }
                Loader {
                    id: special
                    active: panel.specialPreview && panel.previewActive
                    anchors.centerIn: parent
                    width: parent.width - Theme.contentPreviewInset * 2
                    sourceComponent: panel.mediaPrompt ? mediaStart : panel.preview.state === "media" ? mediaInfo : fontInfo
                }
                ColumnLayout {
                    visible: !panel.specialPreview
                    anchors.fill: parent
                    anchors.margins: Theme.contentPreviewInset
                    spacing: Theme.contentPreviewGap
                    Item {
                        id: previewBody
                        readonly property bool imageFailed: panel.preview.state === "image" &&
                            (contentImage.status === Image.Error || !panel.imageProviderReady)
                        readonly property bool decodingImage: panel.preview.state === "image" && contentImage.status === Image.Loading
                        readonly property bool showingLoading: (!panel.preview.state && panel.supportsPreview && !panel.mediaPrompt)
                            || panel.preview.state === "loading" || decodingImage
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        ColumnLayout {
                            id: previewStatus
                            anchors.centerIn: parent
                            width: parent.width
                            spacing: Theme.contentPreviewGap
                            visible: panel.preview.state !== "text" && (panel.preview.state !== "image" || previewBody.decodingImage || previewBody.imageFailed)
                            UiIcon {
                                visible: !panel.preview.state && !panel.supportsPreview && panel.selectionCount <= 1
                                Layout.alignment: Qt.AlignHCenter
                                Layout.preferredWidth: Theme.contentPreviewIconSize
                                Layout.preferredHeight: Theme.contentPreviewIconSize
                                source: panel.iconForFile(panel.detail.name || "", panel.detail.directory || false)
                                fillMode: Image.PreserveAspectFit
                            }
                            Item {
                                objectName: "contentPreviewSelectionIcons"
                                visible: panel.selectionCount > 1
                                Layout.alignment: Qt.AlignHCenter
                                implicitWidth: Theme.contentPreviewIconSize + Theme.contentPreviewStackOffsetX
                                implicitHeight: Theme.contentPreviewIconSize + Theme.contentPreviewStackOffsetY
                                Repeater {
                                    model: panel.selectionCount > 1 ? 2 : 0
                                    UiIcon {
                                        required property int index
                                        readonly property var entry: panel.previewSelectionEntries[index] || ({})
                                        objectName: index === 0 ? "contentPreviewBackIcon" : "contentPreviewFrontIcon"
                                        x: index * Theme.contentPreviewStackOffsetX
                                        y: index * Theme.contentPreviewStackOffsetY
                                        width: Theme.contentPreviewIconSize
                                        height: width
                                        source: panel.iconForFile(entry.name || "", entry.directory || false)
                                        fillMode: Image.PreserveAspectFit
                                        Accessible.ignored: true
                                    }
                                }
                            }
                            Loader {
                                objectName: "contentPreviewSpinner"
                                Layout.alignment: Qt.AlignHCenter
                                Layout.preferredWidth: Theme.contentPreviewSpinnerSize
                                Layout.preferredHeight: Theme.contentPreviewSpinnerSize
                                visible: previewBody.showingLoading
                                // Reserve the space while deferred. Unload when done so the
                                // indicator's fade cannot keep rendering behind the editor.
                                readonly property bool running: visible && (!panel.previewDeferred || !!panel.preview.state)
                                active: running
                                sourceComponent: BusyIndicator {
                                    running: true
                                    Accessible.name: qsTrId("preview.loading")
                                }
                            }
                            Text {
                                objectName: previewBody.imageFailed ? "contentPreviewImageError" : "contentPreviewStatus"
                                Layout.fillWidth: true
                                text: {
                                    if (panel.selectionCount > 1) return qsTrId("preview.multiple");
                                    if (previewBody.imageFailed) return qsTrId("preview.imageFailed");
                                    if (panel.preview.message) return panel.preview.message;
                                    if (panel.preview.state === "password") return qsTrId("preview.passwordDescription");
                                    if (panel.preview.state === "cancelled") return qsTrId("preview.cancelled");
                                    if (panel.supportsPreview) return panel.previewDeferred && !panel.preview.state ? "" : qsTrId("preview.loading");
                                    if (panel.detail.directory) return qsTrId("preview.folder");
                                    if (panel.detail.id) return qsTrId("preview.unsupported");
                                    return qsTrId("ui.3d997d4452fc");
                                }
                                textFormat: Text.PlainText
                                font.pixelSize: Theme.mainPropertySize
                                color: previewBody.imageFailed || (panel.preview.state === "error" && !panel.preview.action)
                                       ? panel.dangerInk
                                       : panel.secondaryInk
                                horizontalAlignment: Text.AlignHCenter
                                wrapMode: Text.Wrap
                            }
                            ArchiveAction {
                                id: recovery
                                objectName: "contentPreviewRecovery"
                                readonly property string actionKind: {
                                    if (!panel.detail.id || panel.selectionCount !== 1 || panel.detail.directory) return "";
                                    if (previewBody.imageFailed) return "extract";
                                    if (panel.preview.action) return panel.preview.action;
                                    if (panel.preview.state === "cancelled") return "retry";
                                    if (panel.preview.state !== "error" && (panel.preview.state || panel.supportsPreview)) return "";
                                    return panel.detail.canView ? "view" : "extract";
                                }
                                Layout.alignment: Qt.AlignHCenter
                                visible: panel.previewActive && actionKind !== ""
                                background: Rectangle {
                                    radius: Theme.mainControlRadius
                                    border.color: recovery.visualFocus ? Theme.accent : panel.dividerColor
                                    color: recovery.down ? Theme.controlPressed : recovery.hovered ? Theme.controlHover : Theme.surface
                                }
                                enabled: actionKind === "extract" || actionKind === "view" ? panel.canExtract : panel.canPreview
                                text: actionKind === "view" ? qsTrId("entry.open")
                                      : actionKind === "continue" ? qsTrId("preview.extendRead")
                                      : actionKind === "retry" ? qsTrId("preview.refresh")
                                      : qsTrId("preview.extract")
                                onClicked: {
                                    const id = String(panel.detail.id)
                                    if (actionKind === "view")
                                        panel.viewRequested(id)
                                    else if (actionKind === "continue")
                                        panel.previewContinued(id)
                                    else if (actionKind === "retry")
                                        panel.previewRequested(id)
                                    else if (actionKind === "extract")
                                        panel.extractRequested(id)
                                }
                            }
                        }
                        ScrollView {
                            objectName: "contentPreviewTextScroll"
                            anchors.fill: parent
                            visible: panel.preview.state === "text"
                            contentWidth: availableWidth
                            TextArea {
                                objectName: "contentPreviewText"
                                text: visible ? panel.preview.text || "" : ""
                                textFormat: TextEdit.PlainText
                                readOnly: true
                                selectByMouse: true
                                wrapMode: TextEdit.WrapAnywhere
                                color: Theme.text
                                selectionColor: Theme.accent
                                selectedTextColor: Theme.accentText
                                font: UiFonts.editorTextFont(Theme.mainPropertySize)
                                Component.onCompleted: UiFonts.prepareReviewText(textDocument)
                                padding: 0
                                background: null
                                Accessible.name: qsTrId("preview.action")
                            }
                        }
                        Rectangle {
                            objectName: "contentPreviewImageMatte"
                            anchors.centerIn: contentImage
                            width: contentImage.paintedWidth
                            height: contentImage.paintedHeight
                            visible: !!panel.wallpaperBackdrop && contentImage.visible && contentImage.status === Image.Ready
                            color: Theme.canvas
                        }
                        Image {
                            id: contentImage
                            objectName: "contentPreviewImage"
                            anchors.fill: parent
                            visible: panel.preview.state === "image"
                            source: panel.previewActive && visible && panel.imageProviderReady ? panel.preview.image || "" : ""
                            sourceSize: Qt.size(Theme.contentPreviewImageSample, Theme.contentPreviewImageSample)
                            asynchronous: true
                            cache: false
                            fillMode: Image.PreserveAspectFit
                            Accessible.name: panel.detail.name || qsTrId("preview.action")
                        }

                    }
                    Item {
                        Layout.alignment: Qt.AlignHCenter
                        // Keep the loading message centered in the same area before a read can be cancelled.
                        visible: previewBody.showingLoading || panel.previewPending
                        implicitWidth: cancelPreview.implicitWidth
                        implicitHeight: cancelPreview.implicitHeight
                        ArchiveAction {
                            id: cancelPreview
                            objectName: "contentPreviewCancel"
                            anchors.fill: parent
                            visible: panel.previewPending
                            text: qsTrId("common.cancel")
                            onClicked: panel.previewCancelled()
                        }
                    }
                }
                ArchiveAction {
                    id: refresh
                    objectName: "contentPreviewRefresh"
                    anchors.top: parent.top
                    anchors.right: parent.right
                    anchors.margins: Theme.contentPreviewRefreshInset
                    width: Theme.contentPreviewRefreshSize
                    height: width
                    visible: panel.supportsPreview && !panel.previewPending && !panel.specialPreview
                    focusPolicy: Qt.TabFocus
                    opacity: previewHover.hovered || visualFocus ? 1 : 0
                    enabled: panel.canPreview
                    Accessible.name: qsTrId("preview.refresh")
                    explanation: Accessible.name
                    onClicked: panel.previewRequested(String(panel.detail.id))
                    background: Rectangle {
                        id: refreshBackground
                        readonly property color fill: refresh.down ? Theme.controlPressed : refresh.hovered ? Theme.controlHover : Theme.surface
                        color: panel.wallpaperBackdrop ? "transparent" : fill
                        radius: Theme.contentPreviewRefreshRadius
                        border.color: refresh.visualFocus ? Theme.accent : panel.dividerColor
                        WallpaperView {
                            objectName: "contentPreviewRefreshGlass"
                            anchors.fill: parent
                            anchors.margins: refreshBackground.border.width
                            visible: !!panel.wallpaperBackdrop && refresh.opacity > 0
                            backdrop: visible ? panel.wallpaperBackdrop : null
                            backdropOffset: visible ? panel.previewBackdropPosition(refreshBackground, anchors.margins,
                                scroll.flickable.contentY + scroll.y + previewCard.y + refresh.x + refresh.y) : Qt.point(0, 0)
                            radius: refreshBackground.radius - anchors.margins
                            tint: Qt.rgba(refreshBackground.fill.r, refreshBackground.fill.g, refreshBackground.fill.b, panel.previewTintOpacity)
                        }
                    }
                    Canvas {
                        objectName: "contentPreviewRefreshGlyph"
                        anchors.centerIn: parent
                        width: Theme.contentPreviewRefreshGlyphSize
                        height: width
                        readonly property color stroke: refresh.enabled ? Theme.text : panel.secondaryInk
                        onStrokeChanged: requestPaint()
                        onPaint: {
                            const ctx = getContext("2d");
                            const center = 8;
                            const ringRadius = 5.25;
                            const endAngle = 2 * Math.PI - Math.PI / 6;
                            const tipX = center + ringRadius * Math.cos(endAngle);
                            const tipY = center + ringRadius * Math.sin(endAngle);
                            ctx.reset();
                            ctx.scale(width / 16, height / 16);
                            ctx.strokeStyle = stroke;
                            ctx.lineWidth = Theme.contentPreviewRefreshGlyphStrokeWidth;
                            ctx.lineCap = "round";
                            ctx.lineJoin = "round";
                            ctx.beginPath();
                            ctx.arc(center, center, ringRadius, Math.PI / 4, endAngle);
                            ctx.moveTo(tipX - 3, tipY);
                            ctx.lineTo(tipX, tipY);
                            ctx.lineTo(tipX, tipY - 3);
                            ctx.stroke();
                        }
                    }
                }
            }
            OperationPathText {
                objectName: "inspectorDetailTitle"
                Layout.fillWidth: true
                Layout.topMargin: Theme.mainUnits(14)
                Layout.preferredHeight: Math.max(1, lineCount) * lineHeight
                text: panel.selectionCount > 1 ? qsTrId("ui.aeb126abb448", Number(panel.selectionCount)) : panel.detail.name || qsTrId("ui.ce2a58ab4ccf")
                textFormat: Text.PlainText
                pathActions: panel.selectionCount === 1 && Boolean(panel.detail.name)
                pathMode: pathActions && (panel.standalone || text.includes("/") || text.includes("\\"))
                verticalAlignment: Text.AlignVCenter
                font.family: panel.selectionCount > 1 || panel.detail.name ? Theme.userDataFontFamily : Theme.uiFontFamily
                font.pixelSize: Theme.mainDetailTitleSize
                font.weight: Font.DemiBold
                // Reserve the same line height for system filenames and UI labels.
                lineHeight: Math.ceil(UiFonts.maxUiLineHeight(UiFonts.useFamily(font, Theme.userDataFontFamily)))
                lineHeightMode: Text.FixedHeight
                color: Theme.text
            }
            Text {
                objectName: "inspectorDetailType"
                Layout.fillWidth: true
                Layout.topMargin: Theme.mainUnits(6)
                Layout.preferredHeight: Math.max(1, lineCount) * lineHeight
                text: panel.selectionCount > 1 ? qsTrId("ui.43850dc99c15") : panel.detail.type ? panel.detail.type + (panel.detail.directory ? "" : qsTrId("ui.8915e82b0e8f")) : qsTrId("ui.a853163f3d9c")
                color: panel.secondaryInk
                font.pixelSize: Theme.mainDetailTypeSize
                wrapMode: Text.Wrap
                verticalAlignment: Text.AlignVCenter
                lineHeight: Math.ceil(UiFonts.maxUiLineHeight(font))
                lineHeightMode: Text.FixedHeight
            }
            Rectangle {
                objectName: "inspectorDetailsDivider"
                Layout.fillWidth: true
                Layout.topMargin: Theme.mainUnits(16)
                Layout.bottomMargin: Theme.mainUnits(10)
                implicitHeight: 1
                color: panel.dividerColor
            }
            Text {
                visible: panel.detail.attention || false
                Layout.fillWidth: true
                Layout.bottomMargin: visible ? Theme.mainUnits(8) : 0
                text: panel.detail.status || ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                font.pixelSize: Theme.mainPropertySize
                color: panel.dangerInk
            }
            Repeater {
                model: [
                    {
                        label: qsTrId("ui.301a69c74dfc"),
                        value: panel.detail.size ? panel.sizeFormatter(panel.detail.size) : ""
                    },
                    {
                        label: qsTrId("ui.2582e6a2c9e2"),
                        value: panel.detail.packed ? panel.sizeFormatter(panel.detail.packed) : ""
                    },
                    {
                        label: qsTrId("ui.2cbced881b2d"),
                        value: panel.detail.modified || ""
                    },
                    {
                        label: qsTrId("ui.9e9d1bfc0746"),
                        value: panel.detail.method || ""
                    },
                    {
                        label: qsTrId("inspector.encryptionMethod"),
                        value: panel.detail.encryptionMethod || ""
                    },
                    {
                        label: qsTrId("inspector.crc"),
                        value: panel.detail.crc || ""
                    },
                    {
                        label: qsTrId("inspector.attributes"),
                        value: panel.detail.attributes || ""
                    },
                    {
                        label: qsTrId("inspector.comment"),
                        value: panel.detail.comment || ""
                    }
                ]
                GridLayout {
                    required property var modelData
                    required property int index
                    objectName: "inspectorPropertyRow" + index
                    columns: Theme.fontScale > 1.3 ? 1 : 2
                    rowSpacing: Theme.mainUnits(4)
                    columnSpacing: Theme.mainUnits(10)
                    Layout.fillWidth: true
                    visible: panel.selectionCount > 0
                    Layout.minimumHeight: Math.max(Theme.contentPreviewSpinnerSize, Theme.mainPropertySize * 1.6 + Theme.mainUnits(8))
                    Text {
                        text: parent.modelData.label
                        Layout.preferredWidth: parent.columns === 2 ? Math.max(0, (scroll.availableWidth - parent.columnSpacing) / 2) : scroll.availableWidth
                        Layout.maximumWidth: Layout.preferredWidth
                        wrapMode: Text.Wrap
                        color: panel.secondaryInk
                        font.pixelSize: Theme.mainPropertySize
                    }
                    Text {
                        objectName: "inspectorPropertyValue" + parent.index
                        Layout.fillWidth: true
                        text: parent.modelData.value
                        textFormat: Text.PlainText
                        wrapMode: Text.WrapAnywhere
                        horizontalAlignment: Text.AlignRight
                        color: Theme.text
                        font.pixelSize: Theme.mainPropertySize
                        font.family: Theme.userDataFontFamily
                    }
                }
            }
            ArchiveAction {
                id: extractAction
                objectName: "inspectorExtract"
                visible: panel.selectionCount > 0
                Layout.fillWidth: true
                Layout.topMargin: Theme.mainUnits(12)
                implicitHeight: Math.max(Theme.mainUnits(47), Theme.mainHeaderSize * 1.6 + Theme.mainUnits(16))
                asset: "external-open"
                text: qsTrId("ui.236df7227118")
                enabled: panel.canExtract && Boolean(panel.detail.id)
                explanation: qsTrId("ui.9abb78dabe17")
                onClicked: panel.extractRequested(String(panel.detail.id))
                background: Rectangle {
                    objectName: "inspectorExtractBackground"
                    readonly property color fill: !panel.canExtract ? Theme.surface : extractAction.down ? Theme.controlPressed : extractAction.hovered ? Theme.controlHover : Theme.surface
                    radius: Theme.mainUnits(6)
                    color: panel.wallpaperBackdrop ? Theme.wallpaperArchiveHighlight(fill) : fill
                    border.color: panel.dividerColor
                    border.width: 1
                }
            }
        }
    }
}
