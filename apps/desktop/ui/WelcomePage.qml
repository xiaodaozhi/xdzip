pragma ComponentBehavior: Bound
import QtQuick
import "ArchiveFormats.js" as ArchiveFormats
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0

Rectangle {
    id: root
    objectName: "welcomePage"
    property bool canOpen: true
    property bool canCreate: true
    property bool busy: false
    property bool waitingForUpdate: false
    property alias cancellingOpening: openingOverlay.cancelling
    property bool externalOpening: false
    property string message: ""
    property string openingName: ""
    property bool dropSupported: false
    property string dropMessage: ""
    property WallpaperView wallpaperBackdrop: null
    readonly property bool wallpaperActive: !!wallpaperBackdrop
    readonly property point wallpaperOrigin: wallpaperBackdrop && parent
        ? parent.mapToItem(wallpaperBackdrop, x, y) : Qt.point(0, 0)
    readonly property int readableFormatCount: new Set(ArchiveFormats.formatGroups
        .filter(group => group.id !== "installer-metadata")
        .reduce((labels, group) => labels.concat(group.labels), [])).size
    signal openRequested
    signal recentArchiveRequested(string path)
    signal createRequested
    signal recoveryRequested
    signal hashRequested
    signal formatsRequested
    signal cancelRequested
    signal dragEntered(var urls)
    signal archiveDropped(var urls)
    function focusCreate() {
        createAction.forceActiveFocus(Qt.TabFocusReason);
    }
    function revealAction(action) {
        const point = action.mapToItem(scroller.contentItem, 0, 0);
        if (point.y < scroller.contentY)
            scroller.contentY = Math.max(0, point.y - 6);
        else if (point.y + action.height > scroller.contentY + scroller.height)
            scroller.contentY = Math.min(scroller.contentHeight - scroller.height, point.y + action.height + 6 - scroller.height);
    }
    function focusOpen() {
        openAction.focusOpen();
    }
    function backdropPosition(item, inset, scrollPosition, verticalInset = 0) {
        // Map the displayed region, including the current Flickable offset, to the photo.
        const point = item.mapToItem(root, inset, verticalInset);
        return Qt.point(wallpaperOrigin.x + point.x, wallpaperOrigin.y + point.y);
    }
    function wallpaperInk(item, role, centered) {
        const backdrop = wallpaperBackdrop;
        if (!backdrop || backdrop.revision === 0)
            return null;
        const width = Math.min(item.width, item.implicitWidth || item.width);
        // These layout values also invalidate the sample when the controls wrap or move.
        const layoutKey = item.x + item.y + item.parent.x + item.parent.y + contentColumn.x + contentColumn.height + scroller.contentY;
        const point = backdropPosition(item, centered ? (item.width - width) / 2 : 0, layoutKey);
        const accent = Theme.accentPalettes[AppSettings.accentPreset];
        const light = role === "accent" ? (accent ? accent.light.accentInk : Theme.wallpaperLightAccentInk)
            : role === "secondary" ? Theme.wallpaperLightTextSecondary : Theme.wallpaperLightText;
        const dark = role === "accent" ? (accent ? accent.dark.accentInk : Theme.wallpaperDarkAccentInk)
            : role === "secondary" ? Theme.wallpaperDarkTextSecondary : Theme.wallpaperDarkText;
        return backdrop.inkFor(Qt.rect(point.x, point.y, width, item.height), Theme.wallpaperLightText,
                                Theme.wallpaperDarkText, light, dark, Theme.wallpaperPreferredContrast);
    }
    component WallpaperLabel: Text {
        property var wallpaperStyle: null
        property color normalInk: Theme.text
        color: wallpaperStyle ? wallpaperStyle.color : normalInk
        style: wallpaperStyle && wallpaperStyle.outline ? Text.Outline : Text.Normal
        styleColor: wallpaperStyle ? Qt.rgba(wallpaperStyle.edge.r, wallpaperStyle.edge.g, wallpaperStyle.edge.b, 0.7) : "transparent"
    }
    component FormatTextButton: OperationButton {
        id: control
        horizontalInset: 0
        leftPadding: 0
        rightPadding: 0
        background: Rectangle {
            color: "transparent"
            border.color: Theme.accentInk
            border.width: control.visualFocus ? 1 : 0
            radius: control.cornerRadius
        }
    }
    color: root.wallpaperActive ? "transparent" : Theme.surface
    WallpaperView {
        objectName: "welcomeWallpaper"
        anchors.fill: parent
        visible: root.wallpaperActive
        backdrop: root.wallpaperBackdrop
        backdropOffset: root.wallpaperOrigin
        blurred: false
    }
    ScrollView {
        objectName: "welcomeContent"
        visible: !root.externalOpening
        enabled: !root.busy
        anchors.fill: parent
        clip: true
        ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
        Flickable {
            id: scroller
            contentWidth: width
            contentHeight: Math.max(height, contentColumn.y + contentColumn.implicitHeight + Theme.welcomeContentTopInset)
            ColumnLayout {
                id: contentColumn
                height: implicitHeight
                width: Math.min(Theme.welcomeContentWidth, root.width - 64)
                x: (root.width - width) / 2
                y: Theme.welcomeContentTopInset
                spacing: 0
                BrandWordmark {
                    id: brand
                    objectName: "welcomeBrandWordmark"
                    readonly property var wallpaperStyle: root.wallpaperInk(brand, "primary", false)
                    darkArtwork: wallpaperStyle ? wallpaperStyle.dark : Theme.dark
                    Layout.alignment: Qt.AlignHCenter
                    iconHeight: Theme.welcomeWordmarkHeight
                }
                WallpaperLabel {
                    id: headline
                    objectName: "welcomeHeadline"
                    Layout.topMargin: root.width < 900 ? 12 : 17
                    Layout.fillWidth: true
                    text: qsTrId("ui.431ebe9b36de")
                    font.pixelSize: (root.width < 900 ? Theme.welcomeNarrowHeadlineSize : Theme.welcomeHeadlineSize) * Theme.fontScale
                    font.weight: Font.DemiBold
                    lineHeightMode: Text.FixedHeight
                    lineHeight: font.pixelSize * 1.45
                    horizontalAlignment: Text.AlignHCenter
                    wallpaperStyle: root.wallpaperInk(headline, "primary", true)
                    wrapMode: Text.Wrap
                }
                WallpaperLabel {
                    id: intro
                    Layout.topMargin: 8
                    Layout.fillWidth: true
                    text: qsTrId("ui.785a4505c2ba")
                    font.pixelSize: Theme.welcomeMainBodySize * Theme.fontScale
                    lineHeightMode: Text.FixedHeight
                    lineHeight: 22 * Theme.fontScale
                    horizontalAlignment: Text.AlignHCenter
                    normalInk: Theme.textSecondary
                    wallpaperStyle: root.wallpaperInk(intro, "secondary", true)
                    wrapMode: Text.Wrap
                }
                RowLayout {
                    Layout.topMargin: root.width < 900 ? 24 : 30
                    Layout.fillWidth: true
                    spacing: Theme.welcomeActionGap
                    WelcomeOpenSplit {
                        objectName: "welcomeOpenCard"
                        id: openAction
                        Layout.fillWidth: true
                        Layout.preferredWidth: (Theme.welcomeContentWidth - Theme.welcomeActionGap) / 2
                        Layout.fillHeight: true
                        busy: root.busy
                        enabled: root.canOpen
                        onClicked: root.openRequested()
                        onRecentSelected: path => root.recentArchiveRequested(path)
                        onActiveFocusChanged: if (activeFocus)
                            root.revealAction(openAction)
                    }
                    WelcomeAction {
                        id: createAction
                        objectName: "welcomeCreate"
                        Layout.fillWidth: true
                        Layout.preferredWidth: (Theme.welcomeContentWidth - Theme.welcomeActionGap) / 2
                        Layout.fillHeight: true
                        title: qsTrId("ui.fe189b616c1d")
                        description: qsTrId("ui.b0d96542deee")
                        shortcutText: (Qt.platform.os === "osx" ? "⌘ " : "Ctrl+") + "N"
                        asset: "new"
                        wallpaper: root.wallpaperActive ? root.wallpaperBackdrop : null
                        wallpaperOffset: root.wallpaperActive ? root.backdropPosition(createAction, 0, createAction.y + createAction.parent.y + scroller.contentY) : Qt.point(0, 0)
                        enabled: root.canCreate
                        onClicked: root.createRequested()
                        onActiveFocusChanged: if (activeFocus)
                            root.revealAction(createAction)
                    }
                }
                Rectangle {
                    id: dropZone
                    objectName: "welcomeDropZone"
                    Layout.topMargin: Theme.welcomeDropGap
                    Layout.fillWidth: true
                    implicitHeight: Math.max(Theme.welcomeDropHeight, dropText.implicitHeight + 24)
                    radius: 8
                    readonly property bool acceptingDrop: dropArea.containsDrag && root.dropSupported
                    readonly property color backgroundTint: acceptingDrop ? Theme.selection : Theme.canvas
                    color: root.wallpaperActive ? "transparent" : backgroundTint
                    border.color: acceptingDrop ? Theme.accentInk : root.wallpaperActive ? Theme.wallpaperGlassBorder : Theme.operationFieldBorder
                    border.width: acceptingDrop ? 2 : root.wallpaperActive ? Theme.wallpaperDropBorderWidth : 0
                    WallpaperView {
                        objectName: "welcomeDropGlass"
                        anchors.fill: parent
                        anchors.margins: dropZone.border.width
                        visible: root.wallpaperActive
                        backdrop: visible ? root.wallpaperBackdrop : null
                        backdropOffset: visible ? root.backdropPosition(dropZone, dropZone.border.width,
                            dropZone.y + scroller.contentY, dropZone.border.width) : Qt.point(0, 0)
                        radius: dropZone.radius - dropZone.border.width
                        tint: Qt.rgba(dropZone.backgroundTint.r, dropZone.backgroundTint.g, dropZone.backgroundTint.b,
                                      dropZone.acceptingDrop ? 0.9 : Theme.wallpaperDropTint)
                    }
                    Canvas {
                        objectName: "welcomeDropDashedOutline"
                        anchors.fill: parent
                        visible: !root.wallpaperActive && !dropZone.acceptingDrop
                        property color strokeColor: Theme.operationFieldBorder
                        onStrokeColorChanged: requestPaint()
                        onWidthChanged: requestPaint()
                        onHeightChanged: requestPaint()
                        onPaint: {
                            const ctx = getContext("2d");
                            ctx.reset();
                            ctx.strokeStyle = strokeColor;
                            ctx.lineWidth = 1;
                            ctx.setLineDash([4, 3]);
                            const r = 8, x = .5, y = .5, w = width - 1, h = height - 1;
                            ctx.beginPath();
                            ctx.moveTo(x + r, y);
                            ctx.lineTo(x + w - r, y);
                            ctx.quadraticCurveTo(x + w, y, x + w, y + r);
                            ctx.lineTo(x + w, y + h - r);
                            ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
                            ctx.lineTo(x + r, y + h);
                            ctx.quadraticCurveTo(x, y + h, x, y + h - r);
                            ctx.lineTo(x, y + r);
                            ctx.quadraticCurveTo(x, y, x + r, y);
                            ctx.closePath();
                            ctx.stroke();
                        }
                    }
                    RowLayout {
                        anchors.centerIn: parent
                        width: Math.min(implicitWidth, parent.width - 24)
                        spacing: 10
                        UiIcon {
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "archive-grey.png"
                            Layout.preferredWidth: 20
                            Layout.preferredHeight: 20
                            fillMode: Image.PreserveAspectFit
                        }
                        Text {
                            id: dropText
                            Layout.fillWidth: true
                            text: dropArea.containsDrag ? root.dropMessage : qsTrId("ui.4a11171118b0")
                            font.pixelSize: Theme.welcomeMainBodySize * Theme.fontScale
                            color: dropZone.acceptingDrop ? Theme.accentInk : root.wallpaperActive ? Theme.wallpaperGlassInk : Theme.textSecondary
                            wrapMode: Text.Wrap
                        }
                    }
                }
                RowLayout {
                    objectName: "welcomeFormats"
                    Layout.topMargin: root.width < 900 ? 18 : 22
                    Layout.fillWidth: true
                    spacing: Theme.welcomeFormatGap
                    WallpaperLabel {
                        id: formatSummary
                        objectName: "welcomeFormatSummary"
                        Layout.fillWidth: true
                        font.pixelSize: Math.round(Theme.welcomeFormatTitleSize * Theme.fontScale)
                        normalInk: Theme.textSecondary
                        wallpaperStyle: root.wallpaperInk(formatSummary, "secondary", false)
                        style: Text.Normal
                        wrapMode: Text.WordWrap
                        textFormat: Text.PlainText
                        text: qsTrId("welcome.formatSummary", root.readableFormatCount)
                        font.family: Theme.userDataFontFamily
                    }
                    FormatTextButton {
                        id: recoveryButton
                        objectName: "welcomeRecovery"
                        enabled: root.canOpen
                        text: qsTrId("recovery.title")
                        labelSize: Theme.welcomeFormatFontSize * Theme.fontScale
                        horizontalInset: Theme.welcomeFormatLinkInset
                        leftPadding: Theme.welcomeFormatLinkInset
                        rightPadding: Theme.welcomeFormatLinkInset
                        onClicked: root.recoveryRequested()
                        onActiveFocusChanged: if (activeFocus) root.revealAction(recoveryButton)
                        contentItem: WallpaperLabel {
                            text: recoveryButton.text
                            font.pixelSize: Math.round(recoveryButton.labelPixelSize)
                            normalInk: Theme.accentInk
                            wallpaperStyle: root.wallpaperInk(this, "accent", false)
                            verticalAlignment: Text.AlignVCenter
                            Accessible.ignored: true
                        }
                    }
                    FormatTextButton {
                        id: checksumButton
                        objectName: "welcomeHash"
                        enabled: root.canOpen
                        text: qsTrId("hash.title")
                        labelSize: Theme.welcomeFormatFontSize * Theme.fontScale
                        horizontalInset: Theme.welcomeFormatLinkInset
                        leftPadding: Theme.welcomeFormatLinkInset
                        rightPadding: Theme.welcomeFormatLinkInset
                        onClicked: root.hashRequested()
                        onActiveFocusChanged: if (activeFocus) root.revealAction(checksumButton)
                        contentItem: WallpaperLabel {
                            text: checksumButton.text
                            font.pixelSize: Math.round(checksumButton.labelPixelSize)
                            normalInk: Theme.accentInk
                            wallpaperStyle: root.wallpaperInk(this, "accent", false)
                            verticalAlignment: Text.AlignVCenter
                            Accessible.ignored: true
                        }
                    }
                    FormatTextButton {
                        id: formatsSettingsButton
                        readonly property var wallpaperStyle: root.wallpaperInk(formatLink, "accent", false)
                        objectName: "welcomeFormatsSettings"
                        text: qsTrId("welcome.formatsOpenSettings")
                        labelSize: Theme.welcomeFormatFontSize * Theme.fontScale
                        horizontalInset: Theme.welcomeFormatLinkInset
                        leftPadding: Theme.welcomeFormatLinkInset
                        rightPadding: Theme.welcomeFormatLinkInset
                        background: Rectangle {
                            objectName: "welcomeFormatsSettingsBackground"
                            radius: formatsSettingsButton.cornerRadius
                            color: {
                                const button = formatsSettingsButton;
                                if (!button.enabled || (!button.down && !button.hovered))
                                    return "transparent";
                                if (button.wallpaperStyle) {
                                    const edge = button.wallpaperStyle.edge;
                                    return Qt.rgba(edge.r, edge.g, edge.b, button.down ? 0.4 : 0.24);
                                }
                                return button.down ? Theme.controlPressed
                                    : Qt.rgba(Theme.controlHover.r, Theme.controlHover.g, Theme.controlHover.b, 0.5);
                            }
                        }
                        onClicked: root.formatsRequested()
                        onActiveFocusChanged: if (activeFocus)
                            root.revealAction(formatsSettingsButton)
                        contentItem: RowLayout {
                            id: formatLink
                            spacing: Theme.welcomeFormatLinkGap
                            WallpaperLabel {
                                text: formatsSettingsButton.text
                                font.pixelSize: Math.round(formatsSettingsButton.labelPixelSize)
                                normalInk: Theme.accentInk
                                wallpaperStyle: formatsSettingsButton.wallpaperStyle
                                Accessible.ignored: true
                            }
                            UiIcon {
                                Layout.preferredWidth: Theme.welcomeFormatTitleSize
                                Layout.preferredHeight: Theme.welcomeFormatTitleSize
                                source: "qrc:/xdzip/assets/" + ((formatsSettingsButton.wallpaperStyle ? formatsSettingsButton.wallpaperStyle.dark : Theme.dark) ? "dark/" : "light/") + "chevron-right.png"
                            }
                        }
                    }
                }
                RowLayout {
                    objectName: "welcomeFeedbackRow"
                    Layout.topMargin: visible ? Theme.welcomeFeedbackTopGap : 0
                    Layout.fillWidth: true
                    visible: root.message.length > 0
                    spacing: Theme.welcomeFeedbackGap
                    UiIcon {
                        objectName: "welcomeFeedbackIcon"
                        Layout.preferredWidth: Theme.welcomeFeedbackIconSize
                        Layout.preferredHeight: Theme.welcomeFeedbackIconSize
                        Layout.alignment: Qt.AlignTop
                        source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "status-warning.png"
                        fillMode: Image.PreserveAspectFit
                        Accessible.ignored: true
                    }
                    Text {
                        objectName: "welcomeFeedback"
                        Layout.fillWidth: true
                        text: root.message
                        font.family: Theme.userDataFontFamily
                        textFormat: Text.PlainText
                        font.pixelSize: 12 * Theme.fontScale
                        wrapMode: Text.Wrap
                        color: Theme.menuDanger
                        Accessible.role: Accessible.AlertMessage
                    }
                }

            }
        }
    }

    BrowserBusyOverlay {
        id: openingOverlay
        anchors.fill: parent
        wallpaperBackdrop: root.wallpaperBackdrop
        wallpaperOffset: root.wallpaperOrigin
        busy: root.busy
        archiveName: root.openingName
        titleLabel: root.waitingForUpdate ? qsTrId("sessions.waitForArchive") : qsTrId("ui.821ffb8cd6a2")
        noteLabel: root.waitingForUpdate ? qsTrId("sessions.waitForArchiveNote") : qsTrId("welcome.opening.note")
        progressLabel: root.waitingForUpdate ? qsTrId("sessions.waitForArchive") : qsTrId("welcome.opening.progress")
        onCancelRequested: root.cancelRequested()
        onDismissed: Qt.callLater(function () { if (root.visible && root.canOpen) root.focusOpen(); })
    }

    DropArea {
        id: dropArea
        anchors.fill: parent
        enabled: root.canOpen
        onEntered: drag => {
            drag.accepted = drag.hasUrls;
            root.dragEntered(drag.urls);
        }
        onDropped: drop => {
            if (drop.hasUrls) {
                root.archiveDropped(drop.urls);
                drop.acceptProposedAction();
            }
        }
    }
}
