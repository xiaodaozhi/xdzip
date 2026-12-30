pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0
import "ArchiveFormats.js" as ArchiveFormats

OperationWindow {
    id: root
    objectName: "settingsWindow"
    centerOnScreen: !owner
    title: qsTrId("settings.title")
    property int currentTab: 0
    property bool pageRequested: false
    property string pendingProxyMode: "system"
    property bool copiedVersion: false
    signal chooseWallpaperRequested()
    property var updater: typeof UpdateService === "undefined" ? null : UpdateService // qmllint disable unqualified
    property bool showAppUpdates: !BuildInfo.packaged
    readonly property var shellIntegration: typeof ShellIntegrationService === "undefined" ? null : ShellIntegrationService // qmllint disable unqualified
    readonly property var associations: typeof FileAssociationService === "undefined" ? null : FileAssociationService // qmllint disable unqualified
    readonly property string updateState: updater ? updater.state : "unavailable"
    property string updatePlatform: Qt.platform.os
    readonly property bool manualUpdate: updater && ["available", "downloaded"].includes(updateState) && !updater.canInstall
    readonly property bool macosManualUpdate: manualUpdate && updatePlatform === "osx"
    function macosManualMessage(reason) {
        const reasonText = reason === "macos_missing_appcast" ? qsTrId("update.manualMacosFeed") :
                           reason === "macos_proxy" ? qsTrId("update.manualMacosProxy") :
                           reason === "preview" ? qsTrId("update.manualMacosSession") : qsTrId("update.manualMacosIdentity");
        return qsTrId("update.manualMacos").arg(reasonText);
    }
    readonly property var sidebarLabels: [qsTrId("settings.tabAppearance"), qsTrId("settings.tabGeneral"),
                                           qsTrId("settings.tabPrivacy"), qsTrId("settings.tabAssociations"),
                                           qsTrId("settings.tabNetwork"), qsTrId("settings.tabAbout")]
    readonly property var accentLabels: ({
        blue: qsTrId("settings.accentBlue"),
        teal: qsTrId("settings.accentTeal"),
        green: qsTrId("settings.accentGreen"),
        violet: qsTrId("settings.accentViolet"),
        graphite: qsTrId("settings.accentGraphite"),
        orange: qsTrId("settings.accentOrange"),
        red: qsTrId("settings.accentRed"),
        yellow: qsTrId("settings.accentYellow")
    })
    readonly property real sidebarWordWidth: {
        if (sidebarWordMetrics.font.pixelSize <= 0) return 0;
        let widest = 0;
        for (const label of sidebarLabels)
            for (const word of label.split(/\s+/))
                widest = Math.max(widest, sidebarWordMetrics.advanceWidth(word));
        return Math.ceil(widest);
    }

    FontMetrics {
        id: sidebarWordMetrics
        font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
        font.bold: true
    }

    function configure() { configureTab(0); }
    function configureTab(tabIndex) {
        currentTab = tabIndex;
        pendingProxyMode = AppSettings.proxyMode;
        pageRequested = true;
        if (visible) { raise(); requestActivate(); return; }
        present();
    }
    function commit(theme, scale, language, density, recent, tray, openMode) {
        return AppSettings.applyDetails(theme, scale, language, density, recent, tray, openMode);
    }
    function chooseProxy(mode) {
        if (mode === "custom" && !AppSettings.proxyAddress.length) {
            pendingProxyMode = mode;
            return;
        }
        if (AppSettings.applyNetwork(mode, AppSettings.proxyAddress, AppSettings.mirrorAddress))
            pendingProxyMode = mode;
    }
    function associationErrorText(error) {
        switch (error) {
        case "settings.associationNoAlternative": return qsTrId("settings.associationNoAlternative");
        case "settings.associationHistoryFailed": return qsTrId("settings.associationHistoryFailed");
        default: return qsTrId("settings.associationFailed");
        }
    }
    function formatGroupLabel(groupId) {
        switch (groupId) {
        case "archives": return qsTrId("format.group.archives");
        case "compressed-tar": return qsTrId("format.group.compressed-tar");
        case "compressed-streams": return qsTrId("format.group.compressed-streams");
        case "text-envelopes": return qsTrId("format.group.text-envelopes");
        case "installer-metadata": return qsTrId("format.group.installer-metadata");
        default: return groupId;
        }
    }
    function updateMessage() {
        switch (updateState) {
        case "checking": return qsTrId("update.checking");
        case "up_to_date": return qsTrId("update.current");
        case "updated": return qsTrId("update.updated");
        case "available": return qsTrId("update.available").arg(updater.candidateVersion);
        case "downloading": return qsTrId("update.downloading");
        case "verifying": return qsTrId("update.verifying");
        case "downloaded": return qsTrId("update.downloaded");
        case "waiting_tasks": return qsTrId("update.waitingTasks");
        case "preparing": return qsTrId("update.preparing");
        case "installing": return qsTrId("update.installing");
        case "recovery_required": return qsTrId("update.recovery");
        case "error": {
            const code = updater.errorCode;
            if (code === "rate_limited") return qsTrId("update.rateLimited");
            if (code === "tls") return qsTrId("update.tls");
            if (code === "network" || code === "download") return qsTrId("update.network");
            if (code === "timeout" || code === "authorization_timeout") return qsTrId("update.timeout");
            if (code === "authorization_cancelled") return qsTrId("update.authorizationCancelled");
            if (code.startsWith("authorization_") || code === "helper_exit") return qsTrId("update.authorizationFailed");
            if (code === "disk" || code === "cache") return qsTrId("update.disk");
            if (code === "unsafe_installation") return qsTrId("update.unsafeInstallation");
            if (code === "minimum_system") return qsTrId("update.minimumSystem");
            if (code.includes("signature") || code.includes("hash") || code === "download_size") return qsTrId("update.verificationFailed");
            return qsTrId("update.failed");
        }
        case "unavailable": return qsTrId("update.preview");
        default: return qsTrId("update.idle");
        }
    }
    // Update action changes can transfer focus through the page Loader.
    // Mouse focus and automatic focus restoration must not reposition the page.
    onActiveFocusItemChanged: if (visible && activeFocusItem && activeFocusItem !== pageLoader) {
        const focusedItem = activeFocusItem;
        const updateButtonWithoutKeyboardNavigation = ["aboutCheckUpdate", "aboutCancelCheck", "aboutCancelUpdate",
            "aboutInstallUpdate", "aboutRecoveryUpdate", "aboutOpenDownload", "aboutOpenDownloadSecondary",
            "aboutOpenReleaseSecondary"].includes(focusedItem.objectName) &&
            (focusedItem.focusReason === Qt.MouseFocusReason || focusedItem.focusReason === Qt.OtherFocusReason);
        if (!updateButtonWithoutKeyboardNavigation) Qt.callLater(() => {
            if (root.visible && root.activeFocusItem === focusedItem) root.revealFocus(pageScroll);
        });
    }
    onCurrentTabChanged: if (currentTab === 3 && associations) associations.refresh()
    clientWidth: Theme.settingsLogicalWidth
    requestedHeight: Math.min(Theme.settingsClientHeight, root.screenAvailableHeight - 80)

    component SectionTitle: Text {
        Layout.fillWidth: true
        color: Theme.text
        font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
        font.bold: true
        wrapMode: Text.Wrap
    }
    component WallpaperProgress: ProgressBar {
        id: progress
        property bool delayed: false
        required property bool drawing
        onDrawingChanged: if (!drawing) delayed = false
        visible: drawing && delayed
        indeterminate: visible
        Timer {
            interval: Theme.settingsWallpaperProgressDelay
            running: progress.drawing
            onTriggered: progress.delayed = true
        }
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Theme.settingsWallpaperProgressHeight
        padding: 0
        background: Rectangle { color: Theme.taskTrack }
        contentItem: Item {
            Rectangle {
                id: beam
                width: parent.width * .32
                height: parent.height
                color: Theme.accent
                SequentialAnimation on x {
                    running: progress.visible
                    loops: Animation.Infinite
                    NumberAnimation { from: 0; to: Math.max(0, progress.availableWidth - beam.width); duration: 700; easing.type: Easing.InOutSine }
                    NumberAnimation { to: 0; duration: 700; easing.type: Easing.InOutSine }
                }
            }
        }
    }

    component PageNote: Text {
        Layout.fillWidth: true
        color: Theme.textSecondary
        font.pixelSize: Math.round(Theme.settingsNoteSize * Theme.fontScale)
        textFormat: Text.PlainText
        wrapMode: Text.Wrap
    }
    component VersionLabel: PageNote {
        Layout.fillWidth: false
    }
    component PageSeparator: Rectangle {
        Layout.fillWidth: true
        implicitHeight: 1
        color: Theme.border
    }
    component ProxyChoice: IntentRadioButton {
        id: proxyChoice
        required property string mode
        required property string label
        Layout.fillWidth: true
        implicitHeight: Math.max(28, proxyLabel.implicitHeight + 8)
        checked: root.pendingProxyMode === mode
        Accessible.name: label
        onSelectionRequested: root.chooseProxy(mode)
        contentItem: RowLayout {
            spacing: 8
            Rectangle {
                implicitWidth: 16; implicitHeight: 16; radius: 8
                color: "transparent"; border.width: 1
                border.color: proxyChoice.checked ? Theme.accentIndicator : Theme.textSecondary
                Rectangle { anchors.centerIn: parent; width: 10; height: 10; radius: 5; color: Theme.accentIndicator; visible: proxyChoice.checked }
            }
            Text {
                id: proxyLabel
                Layout.fillWidth: true
                text: proxyChoice.label; color: Theme.text
                font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                wrapMode: Text.Wrap
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Theme.operationHeaderBodyGap
        OperationHeader {
            Layout.fillWidth: true
            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark" : "light") + "/settings-tile.png"
            title: qsTrId("settings.title")
            subtitle: qsTrId("settings.subtitle")
            Rectangle {
                objectName: "settingsHeaderDivider"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: Theme.settingsHeaderDividerHeight
                color: Theme.border
            }
        }
        RowLayout {
            objectName: "operationHeaderBody"
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0
            Item {
                id: sidebar
                objectName: "settingsSidebar"
                Layout.preferredWidth: Math.max(Theme.settingsSidebarWidth,
                    Theme.settingsSidebarIconInset + Theme.settingsSidebarIconSize +
                    Theme.settingsSidebarIconGap + Theme.settingsSidebarLabelRightInset + root.sidebarWordWidth)
                Layout.fillHeight: true
                // Extend the other rounded corners past the rectangular clip.
                clip: true
                Rectangle {
                    y: -root.frameCornerRadius
                    width: parent.width + root.frameCornerRadius
                    height: parent.height + root.frameCornerRadius
                    radius: root.frameCornerRadius
                    color: Theme.sidebar
                    antialiasing: radius > 0
                }
                Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.border }
                ScrollView {
                    anchors.fill: sidebar
                    anchors.bottomMargin: root.frameCornerRadius
                    clip: true
                    contentWidth: availableWidth
                onContentHeightChanged: if (root.visible && root.activeFocusItem) {
                    const focusedItem = root.activeFocusItem;
                    Qt.callLater(() => {
                        if (root.visible && root.activeFocusItem === focusedItem) root.revealFocus(pageScroll);
                    });
                }
                    ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                    Column {
                        width: parent.width
                        Repeater {
                            model: root.sidebarLabels
                            delegate: Button {
                                id: tab
                                required property int index
                                required property string modelData
                                objectName: "settingsTab-" + index
                                width: parent ? parent.width : 0
                                implicitHeight: Math.max(Theme.settingsSidebarRowHeight, tabLabel.implicitHeight + 12)
                                leftPadding: Theme.settingsSidebarIconInset
                                rightPadding: 0
                                hoverEnabled: true
                                checkable: true
                                checked: root.currentTab === index
                                Accessible.role: Accessible.PageTab
                                Accessible.name: modelData
                                onClicked: root.currentTab = index
                                background: Rectangle {
                                    color: tab.checked ? Theme.selection : tab.hovered ? Theme.controlHover : "transparent"
                                    Rectangle { visible: tab.checked; width: Theme.settingsSidebarSelectionWidth; height: parent.height; color: Theme.accentIndicator }
                                }
                                contentItem: RowLayout {
                                    spacing: Theme.settingsSidebarIconGap
                                    UiIcon {
                                        id: tabIcon
                                        objectName: "settingsTabIcon-" + tab.index
                                        Layout.preferredWidth: Theme.settingsSidebarIconSize
                                        Layout.preferredHeight: Theme.settingsSidebarIconSize
                                        fillMode: Image.PreserveAspectFit
                                        source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") +
                                            ["view-list", "settings", "shield", "settings-associations", "external-open", "settings-about"][tab.index] + ".png"
                                        Accessible.ignored: true
                                    }
                                    Text {
                                        id: tabLabel
                                        objectName: "settingsTabLabel-" + tab.index
                                        Layout.fillWidth: true
                                        Layout.rightMargin: Theme.settingsSidebarLabelRightInset
                                        text: tab.modelData
                                        textFormat: Text.PlainText
                                        font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                                        font.bold: tab.checked
                                        color: tab.checked ? Theme.accentInk : Theme.text
                                        wrapMode: Text.Wrap
                                        readonly property rect glyphBounds: UiFonts.visualTextBounds(text, font, width)
                                        transform: Translate {
                                            y: tabLabel.glyphBounds.height > 0
                                               ? tabIcon.y + tabIcon.height / 2
                                                 - tabLabel.y - tabLabel.glyphBounds.y
                                                 - tabLabel.glyphBounds.height / 2
                                               : 0
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            ScrollView {
                id: pageScroll
                objectName: "settingsScroll"
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                contentWidth: availableWidth
                // Measure the About page independently of the changing update section.
                contentHeight: root.currentTab === 5 && pageLoader.item ?
                    pageLoader.item["stablePageHeight"] + Theme.settingsPageInset + Theme.settingsPageSectionGap + // qmllint disable missing-property
                        (settingsError.visible ? settingsError.implicitHeight + Theme.settingsPageSectionGap : 0) :
                    pageContent.implicitHeight
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                ScrollBar.vertical.objectName: "settingsVerticalScrollBar"
                ColumnLayout {
                    id: pageContent
                    objectName: "settingsPageContent"
                    width: pageScroll.availableWidth
                    spacing: Theme.settingsPageSectionGap
                    Item { Layout.preferredHeight: 0 }
                    Text {
                        id: settingsError
                        Layout.leftMargin: Theme.settingsPageInset
                        Layout.rightMargin: Theme.settingsPageInset
                        Layout.fillWidth: true
                        visible: AppSettings.error.length > 0
                        text: AppSettings.error
                        font.family: Theme.userDataFontFamily
                        textFormat: Text.PlainText
                        color: Theme.menuDanger
                        font.pixelSize: Math.round(Theme.settingsNoteSize * Theme.fontScale)
                        wrapMode: Text.Wrap
                        Accessible.role: Accessible.AlertMessage
                    }
                    Loader {
                        id: pageLoader
                        Layout.leftMargin: Theme.settingsPageInset
                        Layout.rightMargin: Theme.settingsPageInset
                        Layout.bottomMargin: Theme.settingsPageInset
                        Layout.fillWidth: true
                        active: root.visible || root.pageRequested
                        sourceComponent: [appearancePage, generalPage, privacyPage, associationsPage, networkPage, aboutPage][root.currentTab]
                    }
                }
            }
        }
    }

    Component {
        id: appearancePage
        ColumnLayout {
            objectName: "settingsPage-appearance"
            spacing: Theme.settingsPageSectionGap
            SectionTitle { text: qsTrId("settings.theme") }
            RowLayout {
                Layout.fillWidth: true
                spacing: Theme.settingsThemeCardGap
                Repeater {
                    model: ["system", "light", "dark"]
                    delegate: IntentRadioButton {
                        id: card
                        required property string modelData
                        required property int index
                        objectName: "settingsTheme-" + index
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        implicitHeight: Theme.settingsThemeArtworkHeight + choice.implicitHeight + Theme.settingsThemeCardVerticalInset
                        checked: AppSettings.savedTheme === modelData
                        Accessible.name: [qsTrId("settings.system"), qsTrId("settings.light"), qsTrId("settings.dark")][index]
                        onSelectionRequested: root.commit(modelData, AppSettings.savedTextScale, AppSettings.language, AppSettings.savedDensity, AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode)
                        background: OperationFrame {
                            control: card; hovered: card.hovered; pressed: card.down
                            color: card.down ? Theme.controlPressed : card.checked ? Theme.selection : card.hovered ? Theme.operationButtonSurface : Theme.surface
                            border.color: card.checked ? Theme.accentIndicator : Theme.operationFieldBorder
                        }
                        contentItem: Item {
                            Image {
                                anchors.horizontalCenter: parent.horizontalCenter; y: 8
                                width: Theme.settingsThemeArtworkWidth; height: Theme.settingsThemeArtworkHeight
                                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark" : "light") + "/theme-" + card.modelData + ".png"
                                fillMode: Image.PreserveAspectFit; Accessible.ignored: true
                            }
                            Row {
                                id: choice
                                anchors.horizontalCenter: parent.horizontalCenter
                                anchors.bottom: parent.bottom; anchors.bottomMargin: 10; spacing: 8
                                Rectangle {
                                    anchors.verticalCenter: parent.verticalCenter
                                    width: 16; height: 16; radius: 8; color: "transparent"
                                    border.width: 1; border.color: card.checked ? Theme.accentIndicator : Theme.textSecondary
                                    Rectangle { anchors.centerIn: parent; width: 10; height: 10; radius: 5; color: Theme.accentIndicator; visible: card.checked }
                                }
                                Text {
                                    width: Math.min(implicitWidth, card.width - 48)
                                    text: [qsTrId("settings.system"), qsTrId("settings.light"), qsTrId("settings.dark")][card.index]
                                    font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                                    color: Theme.text; wrapMode: Text.Wrap
                                }
                            }
                        }
                    }
                }
            }
            PageSeparator {}
            SectionTitle { text: qsTrId("settings.accentColor") }
            Flow {
                id: accentChoices
                objectName: "settingsAccentChoices"
                Layout.fillWidth: true
                spacing: Theme.settingsAccentGap
                Repeater {
                    model: Theme.accentPresetIds
                    delegate: IntentRadioButton {
                        id: accentChoice

                        required property string modelData
                        readonly property bool selected: AppSettings.accentPreset === modelData
                        objectName: "settingsAccent-" + modelData
                        text: root.accentLabels[modelData]
                        Accessible.name: text
                        width: Math.min(accentChoices.width, implicitWidth)
                        implicitWidth: accentLabel.implicitWidth + swatch.width + accentMark.width
                                       + 2 * Theme.settingsAccentGap + leftPadding + rightPadding
                        implicitHeight: Math.max(Theme.settingsAccentMinimumHeight,
                                                 accentLabel.implicitHeight + 2 * Theme.settingsAccentGap)
                        leftPadding: Theme.settingsAccentHorizontalInset
                        rightPadding: Theme.settingsAccentHorizontalInset
                        autoExclusive: false
                        focusPolicy: Qt.StrongFocus
                        hoverEnabled: true
                        checked: selected
                        onSelectionRequested: {
                            AppSettings.applyAccentPreset(modelData);
                            // Qt may toggle a radio internally before clicked. Restore the model on failure.
                            if (checked !== selected)
                                checked = Qt.binding(() => accentChoice.selected);
                        }
                        background: OperationFrame {
                            control: accentChoice
                            smoothBorder: true
                            fillColor: accentChoice.down ? Theme.controlPressed : accentChoice.selected ? Theme.selection
                                       : accentChoice.hovered ? Theme.controlHover : Theme.surface
                            outlineColor: accentChoice.selected ? Theme.accentInk : Theme.operationFieldBorder
                        }
                        contentItem: Item {
                            Rectangle {
                                id: swatch
                                anchors.left: parent.left
                                anchors.verticalCenter: parent.verticalCenter
                                width: Theme.settingsAccentSwatchSize
                                height: width
                                radius: width / 2
                                color: Theme.accentSwatch(accentChoice.modelData)
                            }
                            Text {
                                id: accentLabel
                                objectName: accentChoice.objectName + "Label"
                                anchors.left: swatch.right
                                anchors.right: accentMark.left
                                anchors.leftMargin: Theme.settingsAccentGap
                                anchors.rightMargin: Theme.settingsAccentGap
                                anchors.verticalCenter: parent.verticalCenter
                                text: accentChoice.text
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                color: Theme.text
                                font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                                Accessible.ignored: true
                            }
                            Text {
                                id: accentMark
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                width: Math.max(Theme.settingsAccentSwatchSize, Math.ceil(implicitWidth))
                                horizontalAlignment: Text.AlignHCenter
                                text: "\u2713"
                                visible: accentChoice.selected
                                color: Theme.accentInk
                                font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                                Accessible.ignored: true
                            }
                        }
                    }
                }
            }
            PageSeparator {}
            SectionTitle { text: qsTrId("wallpaper.title") }
            GridLayout {
                id: backgrounds
                Layout.fillWidth: true
                columnSpacing: Theme.settingsAccentGap
                rowSpacing: columnSpacing
                uniformCellWidths: true
                columns: Math.max(1, Math.min(3, Math.floor((width + columnSpacing)
                    / (Theme.settingsWallpaperCardMinimumWidth * Theme.fontScale + columnSpacing))))
                readonly property var labels: [qsTrId("wallpaper.theme"), qsTrId("wallpaper.mountains"),
                                               qsTrId("wallpaper.jade"), qsTrId("wallpaper.ember"),
                                               qsTrId("wallpaper.luna"), qsTrId("wallpaper.beacon"),
                                               qsTrId("wallpaper.harvest"), qsTrId("wallpaper.aurora"),
                                               qsTrId("wallpaper.custom")]
                Repeater {
                    model: ["none", "builtin:mountains", "builtin:jade", "builtin:ember",
                            "builtin:luna", "builtin:beacon", "builtin:harvest", "builtin:aurora", "custom"]
                    delegate: IntentRadioButton {
                        id: wallpaperChoice
                        required property int index
                        required property string modelData
                        readonly property bool selected: AppSettings.wallpaperSource === modelData
                        readonly property bool drawing: selected && AppSettings.wallpaperDrawing
                        readonly property bool custom: modelData === "custom"
                        readonly property bool browse: custom && !AppSettings.hasCustomWallpaper
                        objectName: "settingsWallpaper-" + modelData
                        text: backgrounds.labels[index]
                        Accessible.name: browse ? qsTrId("wallpaper.choose") : text
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        Layout.minimumWidth: 0
                        padding: Theme.settingsWallpaperCardInset
                        implicitHeight: preview.height + caption.implicitHeight + 3 * padding
                        autoExclusive: false
                        hoverEnabled: true
                        focusPolicy: Qt.StrongFocus
                        checked: selected
                        onSelectionRequested: {
                            if (browse)
                                root.chooseWallpaperRequested();
                            else
                                AppSettings.selectWallpaper(modelData);
                            if (checked !== selected)
                                checked = Qt.binding(() => wallpaperChoice.selected);
                        }
                        background: OperationFrame {
                            control: wallpaperChoice
                            smoothBorder: true
                            fillColor: wallpaperChoice.down ? Theme.controlPressed : wallpaperChoice.selected ? Theme.selection
                                       : wallpaperChoice.hovered ? Theme.controlHover : Theme.surface
                            outlineColor: wallpaperChoice.selected || wallpaperChoice.visualFocus || wallpaperChoice.hovered
                                          ? Theme.accentInk : Theme.operationFieldBorder
                        }
                        contentItem: Item {
                            Rectangle {
                                id: preview
                                width: parent.width
                                height: Math.round(width * 542 / 1024)
                                color: Theme.surface
                                border.width: wallpaperChoice.browse || wallpaperChoice.modelData === "none" ? 1 : 0
                                border.color: Theme.operationFieldBorder
                                Image {
                                    objectName: wallpaperChoice.objectName + "Thumbnail"
                                    anchors.fill: parent
                                    source: wallpaperChoice.modelData.startsWith("builtin:")
                                        ? "qrc:/xdzip/assets/wallpaper-thumbnails/" + wallpaperChoice.modelData.slice(8) + ".png" : ""
                                    Accessible.ignored: true
                                }
                                WallpaperView {
                                    anchors.fill: parent
                                    visible: wallpaperChoice.custom && !wallpaperChoice.browse
                                    source: AppSettings.customThumbnail
                                    Accessible.ignored: true
                                }
                                Rectangle {
                                    anchors.centerIn: parent
                                    visible: wallpaperChoice.modelData === "none"
                                    width: Theme.settingsWallpaperCheckSize
                                    height: width
                                    radius: width / 2
                                    border.width: 2
                                    border.color: Theme.textSecondary
                                    gradient: Gradient {
                                        orientation: Gradient.Horizontal
                                        GradientStop { position: 0.5; color: Theme.textSecondary }
                                        GradientStop { position: 0.501; color: Theme.surface }
                                    }
                                    Accessible.ignored: true
                                }
                                Text {
                                    anchors.centerIn: parent
                                    visible: wallpaperChoice.browse
                                    color: Theme.textSecondary
                                    text: "+"
                                    font.pixelSize: Theme.settingsWallpaperCheckSize
                                    Accessible.ignored: true
                                }
                                Rectangle {
                                    anchors.right: parent.right
                                    anchors.top: parent.top
                                    anchors.margins: wallpaperChoice.padding
                                    visible: wallpaperChoice.selected && !AppSettings.wallpaperPending && !landscapeProgress.drawing
                                    width: Theme.settingsWallpaperCheckSize
                                    height: width
                                    radius: width / 2
                                    color: Theme.accent
                                    Text {
                                        anchors.centerIn: parent
                                        color: Theme.accentText
                                        text: "\u2713"
                                        font.pixelSize: Theme.settingsBodySize
                                        Accessible.ignored: true
                                    }
                                }
                                WallpaperProgress {
                                    id: landscapeProgress
                                    objectName: wallpaperChoice.objectName + "Progress"
                                    drawing: wallpaperChoice.drawing
                                    Accessible.name: wallpaperChoice.text
                                }
                            }
                            Text {
                                id: caption
                                objectName: wallpaperChoice.objectName + "Label"
                                anchors.top: preview.bottom
                                anchors.topMargin: wallpaperChoice.padding
                                width: parent.width
                                text: wallpaperChoice.text
                                horizontalAlignment: Text.AlignHCenter
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                color: Theme.text
                                font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                                Accessible.ignored: true
                            }
                        }
                    }
                }
            }
            ColumnLayout {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                spacing: Theme.settingsAccentGap
                PageNote {
                    visible: AppSettings.wallpaperSource === "custom"
                    text: AppSettings.wallpaperName
                    font.family: Theme.userDataFontFamily
                    color: Theme.text
                }
                PageNote { text: AppSettings.wallpaperSource === "none" ? qsTrId("wallpaper.none") : qsTrId("wallpaper.applies") }
                Flow {
                    id: wallpaperActions
                    visible: AppSettings.wallpaperSource === "custom"
                    Layout.fillWidth: true
                    Layout.preferredHeight: implicitHeight
                    spacing: Theme.settingsAccentGap
                    OperationButton {
                        objectName: "settingsWallpaperChoose"
                        width: Math.min(implicitWidth, wallpaperActions.width)
                        text: qsTrId("wallpaper.replace")
                        onClicked: root.chooseWallpaperRequested()
                    }
                    OperationButton {
                        objectName: "settingsWallpaperRemove"
                        width: Math.min(implicitWidth, wallpaperActions.width)
                        text: qsTrId("wallpaper.remove")
                        onClicked: AppSettings.removeWallpaper()
                    }
                }
            }
            SettingsSelectRow {
                Layout.fillWidth: true
                visible: AppSettings.hasWallpaper
                controlName: "settingsWallpaperFit"
                label: qsTrId("wallpaper.display")
                options: [qsTrId("wallpaper.fill"), qsTrId("wallpaper.fit")]
                selectedIndex: AppSettings.wallpaperFit ? 1 : 0
                onSelectionRequested: index => AppSettings.applyWallpaperOptions(index === 1, AppSettings.wallpaperVisibility)
            }
            GridLayout {
                Layout.fillWidth: true
                visible: AppSettings.hasWallpaper
                columns: width >= Theme.settingsWallpaperVisibilityInlineWidth && Theme.fontScale <= 1.25 ? 2 : 1
                columnSpacing: Theme.settingsPageSectionGap
                SectionTitle { text: qsTrId("wallpaper.visibility") }
                RowLayout {
                    Layout.fillWidth: true
                    Slider {
                        id: wallpaperVisibility
                        objectName: "settingsWallpaperVisibility"
                        Layout.fillWidth: true
                        from: 10
                        to: Theme.wallpaperArchiveVisibilityMaximum
                        stepSize: 1
                        snapMode: Slider.SnapAlways
                        value: AppSettings.wallpaperVisibility
                        Accessible.name: qsTrId("wallpaper.visibility")
                        background: Rectangle {
                            x: wallpaperVisibility.leftPadding
                            y: (wallpaperVisibility.height - height) / 2
                            width: wallpaperVisibility.availableWidth
                            height: Theme.settingsWallpaperVisibilityTrackHeight
                            radius: height / 2
                            color: Theme.taskTrack
                            Rectangle {
                                width: parent.width * wallpaperVisibility.position
                                height: parent.height
                                radius: parent.radius
                                color: Theme.accent
                            }
                        }
                        handle: Rectangle {
                            x: wallpaperVisibility.leftPadding + wallpaperVisibility.visualPosition *
                                (wallpaperVisibility.availableWidth - width)
                            y: (wallpaperVisibility.height - height) / 2
                            width: Theme.settingsWallpaperVisibilityThumbSize
                            height: width
                            radius: width / 2
                            color: wallpaperVisibility.pressed ? Theme.controlPressed : Theme.surface
                            border.width: wallpaperVisibility.visualFocus ? 2 : 1
                            border.color: Theme.accentInk
                        }
                        function commitVisibility() {
                            AppSettings.applyWallpaperOptions(AppSettings.wallpaperFit, Math.round(value));
                            if (value !== AppSettings.wallpaperVisibility)
                                value = Qt.binding(() => AppSettings.wallpaperVisibility);
                        }
                        onMoved: if (!pressed) commitVisibility()
                        onPressedChanged: if (!pressed) commitVisibility()
                    }
                    Text {
                        text: qsTrId("wallpaper.percentage").arg(Math.round(wallpaperVisibility.value))
                        font.family: Theme.userDataFontFamily
                        font.pixelSize: Math.round(Theme.settingsBodySize * Theme.fontScale)
                        color: Theme.text
                    }
                }
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsDensity"
                label: qsTrId("settings.density"); description: qsTrId("settings.densityDescription")
                options: [qsTrId("settings.standard"), qsTrId("settings.compact")]
                selectedIndex: AppSettings.savedDensity === "compact" ? 1 : 0
                onSelectionRequested: index => root.commit(AppSettings.savedTheme, AppSettings.savedTextScale, AppSettings.language, index ? "compact" : "standard", AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode)
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsTextScale"
                label: qsTrId("settings.textSize"); description: qsTrId("settings.scaleDescription")
                options: ["100%", "125%", "150%"]
                selectedIndex: [1, 1.25, 1.5].indexOf(AppSettings.savedTextScale)
                onSelectionRequested: index => root.commit(AppSettings.savedTheme, [1, 1.25, 1.5][index], AppSettings.language, AppSettings.savedDensity, AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode)
            }
        }
    }
    Component {
        id: generalPage
        ColumnLayout {
            objectName: "settingsPage-general"
            spacing: Theme.settingsPageSectionGap
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsOpenMode"
                label: qsTrId("sessions.openMode"); description: qsTrId("settings.openDescription")
                options: [qsTrId("sessions.tabs"), qsTrId("sessions.windows")]
                selectedIndex: AppSettings.openMode === "windows" ? 1 : 0
                onSelectionRequested: index => root.commit(AppSettings.savedTheme, AppSettings.savedTextScale, AppSettings.language, AppSettings.savedDensity, AppSettings.recentEnabled, AppSettings.trayEnabled, index ? "windows" : "tabs")
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsTextOpenMode"
                label: qsTrId("entryView.settingsText"); description: qsTrId("entryView.textDescription")
                options: [qsTrId("entryView.textEditor"), qsTrId("entryView.systemProgram")]
                selectedIndex: AppSettings.builtinText ? 0 : 1
                onSelectionRequested: index => AppSettings.applyEntryOpenMode("text", index === 0)
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsImageOpenMode"
                label: qsTrId("entryView.settingsImage"); description: qsTrId("entryView.imageDescription")
                options: [qsTrId("entryView.imageViewer"), qsTrId("entryView.systemProgram")]
                selectedIndex: AppSettings.builtinImages ? 0 : 1
                onSelectionRequested: index => AppSettings.applyEntryOpenMode("image", index === 0)
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsPdfOpenMode"
                label: qsTrId("entryView.settingsPdf"); description: qsTrId("entryView.pdfDescription")
                options: [qsTrId("entryView.pdfViewer"), qsTrId("entryView.systemProgram")]
                selectedIndex: AppSettings.builtinPdf ? 0 : 1
                onSelectionRequested: index => AppSettings.applyEntryOpenMode("pdf", index === 0)
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsArchiveOpenMode"
                label: qsTrId("reader.archiveMode"); description: qsTrId("entryView.openDescription")
                options: [qsTrId("reader.browseHere"), qsTrId("reader.openApp"), qsTrId("entryView.systemProgram")]
                selectedIndex: ["browse", "xdzip", "system"].indexOf(AppSettings.archiveOpenMode)
                onSelectionRequested: index => AppSettings.applyArchiveOpenMode(["browse", "xdzip", "system"][index])
            }
            PageSeparator {}
            SettingsSelectRow {
                Layout.fillWidth: true; controlName: "settingsLanguage"
                label: qsTrId("settings.language"); description: qsTrId("settings.languageDescription")
                options: [qsTrId("language.auto")].concat(Array.from(AppSettings.languageNames))
                optionFonts: AppSettings.languageFonts
                selectedIndex: AppSettings.languageIds.indexOf(AppSettings.language)
                onSelectionRequested: index => root.commit(AppSettings.savedTheme, AppSettings.savedTextScale, AppSettings.languageIds[index], AppSettings.savedDensity, AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode)
            }
            PageSeparator {}
            SettingsToggle {
                Layout.fillWidth: true; objectName: "settingsShellIntegration"
                text: qsTrId("shell.integrationLabel")
                description: root.shellIntegration && root.shellIntegration.available ? qsTrId("shell.integrationDescription") : qsTrId("shell.integrationUnavailable")
                enabled: !!root.shellIntegration && root.shellIntegration.available
                value: root.shellIntegration ? root.shellIntegration.enabled : false
                onSelectionRequested: value => root.shellIntegration.setEnabled(value)
            }
            ColumnLayout {
                id: shortcuts
                objectName: "settingsShellMenu"
                Layout.fillWidth: true
                visible: !!root.shellIntegration && root.shellIntegration.available && root.shellIntegration.enabled
                spacing: Theme.operationControlGap
                readonly property var items: AppSettings.shellItems
                readonly property var shown: items.filter(row => row.shown).map(row => row.action)
                property string selected: ""
                readonly property int index: Math.max(0, items.findIndex(row => row.action === selected))
                readonly property var entry: items[index] || ({})
                property bool failed: false
                function change(action: string) {
                    const ids = shown.slice();
                    const key = entry.action;
                    const pos = ids.indexOf(key);
                    if (action === "reset") ids.length = 0;
                    else if (action === "toggle") {
                        if (pos >= 0) ids.splice(pos, 1);
                        else ids.push(key);
                    } else if (pos >= 0) {
                        ids.splice(pos, 1);
                        ids.splice(pos + (action === "up" ? -1 : 1), 0, key);
                    }
                    selected = action === "reset" ? "" : key;
                    failed = !AppSettings.setShellItems(ids);
                }
                SettingsSelectRow {
                    Layout.fillWidth: true
                    stacked: true
                    controlName: "settingsShellAction"
                    label: qsTrId("shortcut.title")
                    description: qsTrId("shortcut.hint")
                    options: shortcuts.items.map((row, i) => (row.shown ? (i + 1) + ". " : "") + row.title)
                    optionFonts: shortcuts.items.map(row => row.preset ? Theme.userDataFontFamily : "")
                    selectedIndex: shortcuts.index
                    onSelectionRequested: index => shortcuts.selected = shortcuts.items[index].action
                }
                GridLayout {
                    Layout.fillWidth: true
                    columns: width >= showItem.implicitWidth + up.implicitWidth + down.implicitWidth
                             + resetMenu.implicitWidth + 3 * columnSpacing ? 4 : 2
                    columnSpacing: Theme.operationControlGap
                    rowSpacing: columnSpacing
                    OperationButton {
                        id: showItem
                        objectName: "settingsShellToggle"
                        Layout.fillWidth: true
                        enabled: !shortcuts.entry.shown || shortcuts.shown.length > 1
                        text: shortcuts.entry.shown ? qsTrId("shortcut.hide") : qsTrId("shortcut.show")
                        onClicked: shortcuts.change("toggle")
                    }
                    OperationButton {
                        id: up
                        objectName: "settingsShellUp"
                        Layout.fillWidth: true
                        text: qsTrId("tasks.up")
                        enabled: shortcuts.entry.shown && shortcuts.index > 0
                        onClicked: shortcuts.change("up")
                    }
                    OperationButton {
                        id: down
                        objectName: "settingsShellDown"
                        Layout.fillWidth: true
                        text: qsTrId("tasks.down")
                        enabled: shortcuts.entry.shown && shortcuts.index < shortcuts.shown.length - 1
                        onClicked: shortcuts.change("down")
                    }
                    OperationButton {
                        id: resetMenu
                        objectName: "settingsShellReset"
                        Layout.fillWidth: true
                        text: qsTrId("nav.reset")
                        onClicked: shortcuts.change("reset")
                    }
                }
                PageNote { visible: shortcuts.failed; text: qsTrId("ui.c43b29d7cbdf"); color: Theme.menuDanger }
            }
            PageNote { visible: !!root.shellIntegration && root.shellIntegration.error.length > 0; text: root.shellIntegration ? root.shellIntegration.error : ""; font.family: Theme.userDataFontFamily; color: Theme.menuDanger }
            PageSeparator {}
            SettingsToggle {
                Layout.fillWidth: true; objectName: "settingsTray"
                text: qsTrId("settings.trayLabel"); description: qsTrId("settings.trayDescription")
                value: AppSettings.trayEnabled
                onSelectionRequested: value => root.commit(AppSettings.savedTheme, AppSettings.savedTextScale, AppSettings.language, AppSettings.savedDensity, AppSettings.recentEnabled, value, AppSettings.openMode)
            }
        }
    }
    Component {
        id: privacyPage
        ColumnLayout {
            objectName: "settingsPage-privacy"
            spacing: Theme.settingsPageSectionGap
            SettingsToggle {
                Layout.fillWidth: true
                objectName: "settingsPrivate"
                text: qsTrId("private.title")
                description: qsTrId("private.info")
                value: AppSettings.privateMode
                onSelectionRequested: value => AppSettings.setPrivateMode(value)
            }
            PageSeparator {}
            SettingsToggle {
                enabled: !AppSettings.privateMode
                Layout.fillWidth: true; objectName: "settingsRecent"
                text: qsTrId("settings.recent"); description: qsTrId("settings.recentDescription")
                value: AppSettings.recentEnabled && !AppSettings.privateMode
                onSelectionRequested: value => root.commit(AppSettings.savedTheme, AppSettings.savedTextScale, AppSettings.language, AppSettings.savedDensity, value, AppSettings.trayEnabled, AppSettings.openMode)
            }
            PageSeparator {}
            SettingsToggle {
                Layout.fillWidth: true
                objectName: "settingsRestoreFolder"
                text: qsTrId("recent.restore")
                description: qsTrId("recent.restoreHint")
                enabled: AppSettings.recentEnabled && !AppSettings.privateMode
                value: AppSettings.restoreRecentFolder && !AppSettings.privateMode
                onSelectionRequested: value => AppSettings.applyRestoreRecentFolder(value)
            }
            PageSeparator {}
            RowLayout {
                Layout.fillWidth: true
                ColumnLayout {
                    Layout.fillWidth: true
                    SectionTitle { text: qsTrId("settings.clearRecent") }
                    PageNote { text: qsTrId("settings.clearDescription") }
                }
                OperationButton { objectName: "settingsClearRecent"; text: qsTrId("settings.clearRecent"); onClicked: AppSettings.clearRecentArchives() }
            }
            PageSeparator {}
            RowLayout {
                Layout.fillWidth: true
                SectionTitle { text: qsTrId("search.saved") }
                OperationButton {
                    objectName: "privacyClearSearches"
                    text: qsTrId("welcome.recentClear")
                    Accessible.name: qsTrId("private.clear")
                    onClicked: AppSettings.clearSearches()
                }
            }
            PageSeparator { visible: AppSettings.credentials.length > 0 }
            SectionTitle { visible: AppSettings.credentials.length > 0; text: qsTrId("vault.title") }
            Repeater {
                model: AppSettings.credentials
                delegate: RowLayout {
                    id: credential
                    required property var modelData
                    Layout.fillWidth: true
                    SettingsToggle {
                        objectName: "credentialLink"
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        text: credential.modelData.name
                        description: credential.modelData.saved
                        value: credential.modelData.linked
                        onSelectionRequested: value => Qt.callLater(AppSettings.setCredentialLinked, credential.modelData.id, value)
                    }
                    OperationButton {
                        text: qsTrId("vault.forget")
                        onClicked: AppSettings.forgetCredential(credential.modelData.id)
                    }
                }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: privacyText.implicitHeight + 28
                radius: Theme.operationControlRadius; color: Theme.operationCard; border.color: Theme.taskBorder
                ColumnLayout {
                    id: privacyText
                    anchors.left: parent.left; anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14; anchors.rightMargin: 14
                    SectionTitle { text: qsTrId("settings.localTitle") }
                    PageNote { text: qsTrId("settings.localDescription") }
                    PageNote { text: qsTrId("private.cleanup") }
                }
            }
        }
    }
    Component {
        id: associationsPage
        ColumnLayout {
            objectName: "settingsPage-associations"
            spacing: Theme.settingsPageSectionGap
            PageNote { text: root.associations && root.associations.systemManaged ? qsTrId("settings.associationPackaged") : qsTrId("settings.associationDescription") }
            OperationButton {
                objectName: "settingsOpenDefaultApps"
                visible: root.associations && root.associations.systemManaged
                enabled: root.associations && root.associations.available && !root.associations.busy
                Layout.maximumWidth: parent.width
                wrapLabel: true
                text: qsTrId("settings.openDefaultApps")
                onClicked: root.associations.openSystemSettings()
            }
            Repeater {
                model: ArchiveFormats.associationGroups
                delegate: ColumnLayout {
                    id: associationGroup
                    required property var modelData
                    required property int index
                    objectName: "settingsAssociationGroup-" + modelData.id
                    Layout.fillWidth: true
                    spacing: 8
                    PageSeparator { visible: associationGroup.index > 0 }
                    SectionTitle { text: root.formatGroupLabel(associationGroup.modelData.id) }
                    GridLayout {
                        Layout.fillWidth: true
                        columns: 2
                        uniformCellWidths: true
                        columnSpacing: 12
                        rowSpacing: 8
                        Repeater {
                            model: associationGroup.modelData.suffixes
                            delegate: SettingsToggle {
                                required property string modelData
                                objectName: "settingsAssociation-" + modelData
                                Layout.fillWidth: true
                                text: modelData
                                enabled: root.associations && !root.associations.systemManaged
                                         && root.associations.available && root.associations.ready && !root.associations.busy
                                         && root.associations.supportsExtension(modelData)
                                description: root.associations && root.associations.errorExtension === modelData
                                             ? root.associationErrorText(root.associations.error) : ""
                                value: {
                                    const revision = root.associations ? root.associations.revision : 0;
                                    return root.associations && !root.associations.systemManaged
                                            && revision >= 0 && root.associations.isDefault(modelData);
                                }
                                onSelectionRequested: value => root.associations.requestChange(modelData, value)
                            }
                        }
                    }
                }
            }
            PageNote { visible: !root.associations || !root.associations.systemManaged; text: root.associations && root.associations.available ? qsTrId("settings.associationSystem") : qsTrId("settings.associationUnavailable") }
            PageNote { visible: root.associations && root.associations.error.length > 0 && !root.associations.errorExtension; text: qsTrId("settings.associationFailed"); color: Theme.menuDanger }
        }
    }
    Component {
        id: networkPage
        ColumnLayout {
            objectName: "settingsPage-network"
            spacing: Theme.settingsPageSectionGap
            SectionTitle { text: qsTrId("settings.proxy") }
            ColumnLayout {
                Layout.fillWidth: true; spacing: 2
                ProxyChoice { mode: "none"; label: qsTrId("settings.proxyNone"); objectName: "settingsProxy-none" }
                ProxyChoice { mode: "system"; label: qsTrId("settings.proxySystem"); objectName: "settingsProxy-system" }
                ProxyChoice { mode: "custom"; label: qsTrId("settings.proxyCustom"); objectName: "settingsProxy-custom" }
            }
            SectionTitle { visible: root.pendingProxyMode === "custom"; text: qsTrId("settings.proxyAddress") }
            OperationField {
                visible: root.pendingProxyMode === "custom"
                Layout.fillWidth: true
                objectName: "settingsProxyAddress"
                Accessible.name: qsTrId("settings.proxyAddress")
                text: AppSettings.proxyAddress
                placeholderText: "http://127.0.0.1:7890"
                onEditingFinished: AppSettings.applyNetwork(root.pendingProxyMode, text, AppSettings.mirrorAddress)
            }
            PageNote { visible: root.pendingProxyMode === "custom"; text: qsTrId("settings.proxyHint") }
            PageSeparator {}
            SectionTitle { text: qsTrId("settings.mirror") }
            PageNote { text: qsTrId("settings.mirrorDescription") }
            SectionTitle { text: qsTrId("settings.mirrorAddress") }
            OperationField {
                Layout.fillWidth: true
                objectName: "settingsMirrorAddress"
                Accessible.name: qsTrId("settings.mirrorAddress")
                text: AppSettings.mirrorAddress
                placeholderText: "https://mirror.example.com"
                onEditingFinished: AppSettings.applyNetwork(AppSettings.proxyMode, AppSettings.proxyAddress, text)
            }
            PageNote { text: qsTrId("settings.mirrorHint") }
        }
    }
    Component {
        id: aboutPage
        ColumnLayout {
            id: aboutColumn
            objectName: "settingsPage-about"
            spacing: Theme.settingsPageSectionGap
            readonly property real updateContentWidth: Math.max(1, pageScroll.availableWidth - Theme.settingsPageInset * 2)
            readonly property real stablePageHeight: aboutBeforeUpdate.implicitHeight +
                (root.showAppUpdates ? updateReserveHeight + Theme.settingsPageSectionGap : 0) +
                aboutAfterUpdate.implicitHeight + Theme.settingsPageSectionGap
            readonly property real updateActionHeight: Math.max(checkUpdate.baseHeight * checkUpdate.density,
                                                                  updateMeasurements.actionHeight)
            readonly property real updateReserveHeight: Math.max(
                Math.max(updateMeasurements.statusHeight, updateActionHeight)
                    + Theme.aboutUpdateProgressHeight + updateActionHeight + Theme.settingsPageSectionGap * 2,
                Math.max(updateMeasurements.installStatusHeight, updateActionHeight)
                    + updateMeasurements.noteHeight + updateActionHeight + Theme.settingsPageSectionGap * 2)
            Item {
                id: updateMeasurements
                visible: false
                Layout.fillWidth: true
                property int revision: 0
                readonly property real actionWidth: {
                    let width = revision * 0;
                    for (let i = 0; i < actionMeasures.count; ++i) {
                        const item = actionMeasures.itemAt(i);
                        if (item) width = Math.max(width, item.implicitWidth);
                    }
                    return Math.ceil(width) + checkUpdate.horizontalInset * 2 * checkUpdate.density;
                }
                readonly property real statusHeight: {
                    let height = revision * 0;
                    for (let i = 0; i < statusMeasures.count; ++i) {
                        const item = statusMeasures.itemAt(i);
                        if (item) height = Math.max(height, item.implicitHeight);
                    }
                    return height;
                }
                readonly property real actionHeight: {
                    let height = revision * 0;
                    for (let i = 0; i < actionMeasures.count; ++i) {
                        const item = actionMeasures.itemAt(i);
                        if (item) height = Math.max(height, item.implicitHeight);
                    }
                    return height + checkUpdate.verticalInset * 2 * checkUpdate.density;
                }
                function heightForAction(text) {
                    let height = revision * 0;
                    for (let i = 0; i < actionMeasures.count; ++i) {
                        const item = actionMeasures.itemAt(i);
                        if (item && item["text"] === text) height = Math.max(height, item.implicitHeight); // qmllint disable missing-property
                    }
                    return height + checkUpdate.verticalInset * 2 * checkUpdate.density;
                }
                readonly property real noteHeight: {
                    let height = revision * 0;
                    for (let i = 0; i < noteMeasures.count; ++i) {
                        const item = noteMeasures.itemAt(i);
                        if (item) height = Math.max(height, item.implicitHeight);
                    }
                    return height;
                }
                readonly property real installStatusHeight: {
                    let height = revision * 0;
                    for (let i = 0; i < installMeasures.count; ++i) {
                        const item = installMeasures.itemAt(i);
                        if (item) height = Math.max(height, item.implicitHeight);
                    }
                    return height;
                }
                Repeater {
                    id: actionMeasures
                    onItemAdded: updateMeasurements.revision++
                    onItemRemoved: updateMeasurements.revision++
                    model: [qsTrId("update.check"), qsTrId("update.cancelCheck"), qsTrId("update.cancelDownload"),
                            qsTrId("update.cancel"), qsTrId("update.install"), qsTrId("update.installNow"),
                            qsTrId("update.download"), qsTrId("update.release"), qsTrId("update.openDownload")]
                    delegate: Text {
                        required property string modelData
                        width: Math.max(1, updateActionSlot.implicitWidth - checkUpdate.horizontalInset * 2 * checkUpdate.density)
                        text: modelData
                        textFormat: Text.PlainText
                        font.pixelSize: checkUpdate.labelPixelSize
                        wrapMode: Text.Wrap
                    }
                }
                Repeater {
                    id: statusMeasures
                    onItemAdded: updateMeasurements.revision++
                    onItemRemoved: updateMeasurements.revision++
                    // Update manifests bound each version component to 65535.
                    model: [qsTrId("update.idle"), qsTrId("update.checking"), qsTrId("update.current"),
                            qsTrId("update.updated"), qsTrId("update.available").arg("65535.65535.65535-alpha.65535"),
                            qsTrId("update.downloading"), qsTrId("update.verifying"), qsTrId("update.downloaded"),
                            qsTrId("update.waitingTasks"), qsTrId("update.preparing"), qsTrId("update.installing"),
                            qsTrId("update.recovery"), qsTrId("update.rateLimited"), qsTrId("update.tls"),
                            qsTrId("update.network"), qsTrId("update.timeout"), qsTrId("update.authorizationCancelled"),
                            qsTrId("update.authorizationFailed"), qsTrId("update.disk"), qsTrId("update.unsafeInstallation"),
                            qsTrId("update.minimumSystem"), qsTrId("update.verificationFailed"), qsTrId("update.failed"),
                            qsTrId("update.preview")]
                    delegate: Text {
                        required property string modelData
                        width: Math.max(1, updateSection.width - updateActionSlot.implicitWidth - updateStatusRow.spacing)
                        text: modelData
                        font.pixelSize: Math.round(Theme.settingsNoteSize * Theme.fontScale)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                }
                Repeater {
                    id: installMeasures
                    onItemAdded: updateMeasurements.revision++
                    onItemRemoved: updateMeasurements.revision++
                    model: [qsTrId("update.available").arg("65535.65535.65535-alpha.65535"), qsTrId("update.downloaded")]
                    delegate: Text {
                        required property string modelData
                        width: Math.max(1, updateSection.width - updateActionSlot.implicitWidth - updateStatusRow.spacing)
                        text: modelData
                        font.pixelSize: Math.round(Theme.settingsNoteSize * Theme.fontScale)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                }
                Repeater {
                    id: noteMeasures
                    onItemAdded: updateMeasurements.revision++
                    onItemRemoved: updateMeasurements.revision++
                    model: [qsTrId("update.manual"), qsTrId("update.unsigned"),
                            root.macosManualMessage("manual_install"), root.macosManualMessage("macos_missing_appcast"),
                            root.macosManualMessage("macos_proxy"), root.macosManualMessage("preview")]
                    delegate: Text {
                        required property string modelData
                        width: Math.max(1, updateSection.width)
                        text: modelData
                        font.pixelSize: Math.round(Theme.settingsNoteSize * Theme.fontScale)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                }
            }
            ColumnLayout {
                id: aboutBeforeUpdate
                Layout.fillWidth: true
                spacing: Theme.settingsPageSectionGap
                RowLayout {
                    Layout.fillWidth: true; spacing: 16
                    UiIcon {
                        objectName: "aboutArtwork"
                        Layout.preferredWidth: 56; Layout.preferredHeight: 56
                        source: Qt.platform.os === "osx" ? "qrc:/xdzip/assets/app-icon-macos.png" : "qrc:/xdzip/assets/app-icon.png"
                        fillMode: Image.PreserveAspectFit; Accessible.ignored: true
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        Text { text: "xdzip"; color: Theme.text; font.bold: true; font.pixelSize: Math.round(Theme.settingsTitleSize * Theme.fontScale) }
                        PageNote { text: BuildInfo.version; font.family: Theme.userDataFontFamily }
                        PageNote { text: qsTrId("about.description") }
                        PageNote { visible: BuildInfo.channel !== "stable" || BuildInfo.dirty; text: (BuildInfo.channel !== "stable" ? qsTrId("about.development") : "") + (BuildInfo.dirty ? "\n" + qsTrId("about.modified") : "") }
                    }
                }
                PageSeparator { visible: root.showAppUpdates }
                SectionTitle { visible: root.showAppUpdates; text: qsTrId("settings.updateTitle") }
            }
            ColumnLayout {
                id: updateSection
                visible: root.showAppUpdates
                Layout.fillWidth: true
                spacing: Theme.settingsPageSectionGap
                RowLayout {
                    id: updateStatusRow
                    Layout.fillWidth: true
                    PageNote {
                        id: updateStatus
                        objectName: "aboutUpdateStatus"
                        text: root.updateMessage()
                        font.family: Theme.userDataFontFamily
                        Accessible.name: text
                        color: root.updateState === "error" || root.updateState === "recovery_required" ? Theme.menuDanger : Theme.textSecondary
                    }
                    Item {
                        id: updateActionSlot
                        readonly property real checkWidth: Math.max(checkUpdate.implicitWidth, cancelCheck.implicitWidth)
                        readonly property real activeWidth: {
                            if (installUpdate.visible) return Math.max(checkWidth, installUpdate.implicitWidth);
                            if (cancelUpdate.visible) return Math.max(checkWidth, cancelUpdate.implicitWidth);
                            if (recoveryUpdate.visible) return Math.max(checkWidth, recoveryUpdate.implicitWidth);
                            if (openUpdate.visible) return Math.max(checkWidth, openUpdate.implicitWidth);
                            return checkWidth;
                        }
                        Layout.preferredWidth: Math.min(activeWidth, implicitWidth)
                        Layout.preferredHeight: implicitHeight
                        Layout.alignment: Qt.AlignTop
                        implicitWidth: Math.min(Math.max(updateMeasurements.actionWidth, checkWidth),
                                                Math.max(1, aboutColumn.updateContentWidth / 2))
                        implicitHeight: Math.max(checkUpdate.baseHeight * checkUpdate.density,
                                                 updateMeasurements.heightForAction(checkUpdate.text),
                                                 updateMeasurements.heightForAction(cancelCheck.text),
                                                 updateMeasurements.heightForAction(
                                                     installUpdate.visible ? installUpdate.text :
                                                     cancelUpdate.visible ? cancelUpdate.text :
                                                     recoveryUpdate.visible ? recoveryUpdate.text :
                                                     openUpdate.visible ? openUpdate.text : ""))
                        OperationButton {
                            id: checkUpdate
                            wrapLabel: true
                            objectName: "aboutCheckUpdate"
                            anchors.fill: parent
                            visible: !["checking", "available", "downloaded", "downloading", "verifying",
                                       "waiting_tasks", "preparing", "installing", "recovery_required"].includes(root.updateState)
                            enabled: root.updater && !root.updater.busy
                            text: qsTrId("update.check")
                            onClicked: root.updater.check()
                        }
                        OperationButton {
                            id: cancelCheck
                            wrapLabel: true
                            objectName: "aboutCancelCheck"
                            anchors.fill: parent
                            visible: root.updater && root.updateState === "checking"
                            text: qsTrId("update.cancelCheck")
                            onClicked: root.updater.cancel()
                        }
                        OperationButton {
                            id: cancelUpdate
                            wrapLabel: true
                            objectName: "aboutCancelUpdate"
                            anchors.fill: parent
                            visible: root.updater && root.updater.busy && !["checking", "installing"].includes(root.updateState)
                            text: root.updateState === "downloading" ? qsTrId("update.cancelDownload") : qsTrId("update.cancel")
                            onClicked: root.updater.cancel()
                        }
                        OperationButton {
                            id: installUpdate
                            wrapLabel: true
                            objectName: "aboutInstallUpdate"
                            anchors.fill: parent
                            visible: root.updater && (root.updateState === "available" ||
                                (root.updateState === "downloaded" && (root.updater.canInstall || !root.updater.downloaded)))
                            text: root.updater && root.updater.canInstall ?
                                (root.updater.downloaded ? qsTrId("update.installNow") : qsTrId("update.install")) :
                                root.updater && root.updater.trusted ? qsTrId("update.download") : qsTrId("update.release")
                            onClicked: {
                                if (root.updater.canInstall) root.updater.downloadAndInstall();
                                else if (root.updater.trusted) root.updater.download();
                                else root.updater.openReleasePage();
                            }
                        }
                        OperationButton {
                            id: recoveryUpdate
                            wrapLabel: true
                            objectName: "aboutRecoveryUpdate"
                            anchors.fill: parent
                            visible: root.updater && root.updateState === "recovery_required"
                            text: qsTrId("update.release")
                            onClicked: root.updater.openReleasePage()
                        }
                        OperationButton {
                            id: openUpdate
                            wrapLabel: true
                            objectName: "aboutOpenDownload"
                            anchors.fill: parent
                            visible: root.updater && root.updateState === "downloaded" && root.updater.downloaded && !root.updater.canInstall
                            text: qsTrId("update.openDownload")
                            onClicked: root.updater.openDownloadFolder()
                        }
                    }
                }
                ProgressBar {
                    objectName: "aboutUpdateProgress"; Layout.fillWidth: true
                    Layout.preferredHeight: Theme.aboutUpdateProgressHeight
                    visible: root.updater && ["downloading", "verifying", "preparing"].includes(root.updateState)
                    indeterminate: !root.updater || root.updater.progress < 0 || root.updateState !== "downloading"
                    value: root.updater ? Math.max(0, root.updater.progress) : 0
                    palette.dark: Theme.accent
                    palette.midlight: Theme.taskTrack
                    Accessible.name: qsTrId("update.progress")
                }
                PageNote {
                    id: updateNote
                    objectName: "aboutUpdateNote"
                    visible: root.updater && ["available", "downloaded"].includes(root.updateState) && !root.updater.canInstall
                    text: root.updater && !root.updater.trusted ? qsTrId("update.unsigned") :
                          root.macosManualUpdate ? root.macosManualMessage(root.updater.installReason) : qsTrId("update.manual")
                }
                RowLayout {
                    objectName: "aboutUpdateActions"
                    Layout.fillWidth: true
                    visible: root.updater && root.updater.downloaded &&
                             !(root.updateState === "downloaded" && !root.updater.canInstall) ||
                             root.macosManualUpdate && root.updater.trusted
                    Item { Layout.fillWidth: true }
                    OperationButton {
                        id: openReleaseSecondary
                        Layout.maximumWidth: Math.max(1, (aboutColumn.updateContentWidth - parent.spacing) / 2)
                        wrapLabel: true
                        objectName: "aboutOpenReleaseSecondary"
                        visible: root.macosManualUpdate && root.updater.trusted
                        text: qsTrId("update.release")
                        onClicked: root.updater.openReleasePage()
                    }
                    OperationButton {
                        id: openUpdateSecondary
                        Layout.maximumWidth: Math.max(1, (aboutColumn.updateContentWidth - parent.spacing) / 2)
                        wrapLabel: true
                        objectName: "aboutOpenDownloadSecondary"
                        visible: root.updater && root.updater.downloaded &&
                                 !(root.updateState === "downloaded" && !root.updater.canInstall)
                        text: qsTrId("update.openDownload")
                        onClicked: root.updater.openDownloadFolder()
                    }
                }
            }
            ColumnLayout {
                id: aboutAfterUpdate
                Layout.fillWidth: true
                spacing: Theme.settingsPageSectionGap
                // Update messages can resize after keyboard focus has moved here.
                onYChanged: {
                    const item = root.activeFocusItem;
                    if (root.visible && item &&
                            (item.focusReason === Qt.TabFocusReason || item.focusReason === Qt.BacktabFocusReason)) {
                        let ancestor = item;
                        while (ancestor && ancestor !== aboutAfterUpdate) ancestor = ancestor.parent;
                        if (ancestor === aboutAfterUpdate) Qt.callLater(() => {
                            if (root.visible && root.activeFocusItem === item) root.revealFocus(pageScroll);
                        });
                    }
                }
                PageSeparator {}
                SectionTitle { text: qsTrId("settings.versionTitle") }
                GridLayout {
                    Layout.fillWidth: true; columns: 2; columnSpacing: 16; rowSpacing: 6
                    VersionLabel { objectName: "aboutLabel-version"; text: qsTrId("about.version") }
                    PageNote { objectName: "aboutValue-1"; text: BuildInfo.version; font.family: Theme.userDataFontFamily; color: Theme.text }
                    VersionLabel { objectName: "aboutLabel-build"; text: qsTrId("about.build") }
                    PageNote { text: String(BuildInfo.buildNumber); font.family: Theme.userDataFontFamily; color: Theme.text }
                    VersionLabel { objectName: "aboutLabel-revision"; text: qsTrId("about.revision") }
                    PageNote { text: BuildInfo.revision === "unknown" ? qsTrId("about.unknown") : BuildInfo.revision; font.family: Theme.userDataFontFamily; color: Theme.text }
                    VersionLabel { objectName: "aboutLabel-runtime"; text: qsTrId("about.runtime") }
                    PageNote { objectName: "aboutValue-runtime"; text: "Qt " + BuildInfo.qtVersion + ", " + BuildInfo.platform + ", " + BuildInfo.architecture; font.family: Theme.userDataFontFamily; color: Theme.text }
                }
                OperationButton {
                    objectName: "aboutCopy"
                    text: root.copiedVersion ? qsTrId("about.copied") : qsTrId("about.copy")
                    onClicked: { BuildInfo.copyVersionInfo(); root.copiedVersion = true; copyTimer.restart(); }
                }
                PageSeparator {}
                OperationButton { objectName: "aboutHomepage"; text: qsTrId("about.homepage"); onClicked: Qt.openUrlExternally("https://xdzip.xiaodaozhi.com") }
                PageNote { objectName: "aboutLicense"; text: qsTrId("about.license") }
            }
        }
    }
    Timer { id: copyTimer; interval: 2000; onTriggered: root.copiedVersion = false }
}
