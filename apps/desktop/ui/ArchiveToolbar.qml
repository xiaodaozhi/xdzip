pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0

Rectangle {
    id: root
    required property bool canOpen
    property bool canSelect: canSearch
    required property bool canSearch
    required property bool canInspect
    required property bool hasSelection
    signal extractRequested(bool all)
    signal newRequested
    signal openRequested
    property bool canTest: false
    signal testRequested
    signal resetSortRequested
    signal inspectRequested
    signal discoveryRequested(string filter, bool inventory)
    signal searchRequested(string query)
    property string appliedSearch: ""
    property var queryParser: null
    readonly property string draft: searchField.text
    readonly property var conditions: queryParser && draft.length && !searchField.inputMethodComposing
        ? queryParser.searchConditions(draft).ranges : undefined
    property bool editingQuery: false
    function editCondition(span) {
        delay.stop();
        searchField.forceActiveFocus(Qt.ShortcutFocusReason);
        searchField.select(span[0], span[1]);
    }
    function removeCondition(span) {
        const left = draft.slice(0, span[0]).trim();
        const right = draft.slice(span[1]).trim();
        applySearch(left + (left && right ? " " : "") + right);
        searchField.forceActiveFocus();
    }
    function submitDraft() {
        if (searchField.inputMethodComposing) return;
        delay.stop();
        editingQuery = false;
        searchRequested(draft);
    }
    Timer {
        id: delay
        interval: 240
        onTriggered: {
            if (root.visible && root.canSearch && (!root.draft || root.conditions !== undefined))
                root.submitDraft();
        }
    }
    property bool hasMatches: false
    signal extractMatchesRequested()
    function showSearch(query) {
        delay.stop();
        editingQuery = false;
        searchField.text = query;
        searchField.cursorPosition = query.length;
    }
    function applySearch(query) {
        showSearch(query);
        searchRequested(query);
    }
    function addCondition(prefix, example) {
        const draft = searchField.text.trim();
        const start = (draft.length ? draft + " " : "") + prefix;
        if (start.length + example.length > searchField.maximumLength)
            return;
        showSearch(start + example);
        Qt.callLater(function () {
            searchField.forceActiveFocus(Qt.ShortcutFocusReason);
            searchField.select(start.length, start.length + example.length);
        });
    }
    signal selectAllRequested
    signal manageRequested(int mode)
    property bool dual: false
    property bool navigation: false
    signal clearSelectionRequested
    signal detailsRequested
    signal settingsRequested
    property int selectionCount: 0
    property int protectionMode: 0
    signal protectionRequested()
    property bool canEditSelection: false
    signal editSelectionRequested(bool rename)
    signal saveSelectionRequested()
    property bool canCreateEntry: false
    property string editReason: ""
    signal createEntryRequested(bool folder)
    signal explainEditingRequested()
    signal archiveCommentRequested
    property bool canCompare: false
    signal compareRequested(bool folder)
    signal analysisRequested
    signal hashRequested(bool archive)
    signal volumesRequested
    property bool canManageVolumes: false
    signal convertRequested(bool batch)
    property bool canConvertBatch: false
    property bool archiveCommentSupported: false
    property bool canOpenArchiveComment: false
    property bool filenameEncodingSupported: false
    property string filenameEncoding: ""
    signal filenameEncodingRequested(string encoding)
    property bool preserveActionAppearance: false
    property bool wallpaperGlass: false
    readonly property color dividerColor: wallpaperGlass ? Theme.wallpaperGlassBorder : Theme.border
    function focusMore() { moreButton.forceActiveFocus(Qt.OtherFocusReason); }
    signal recentArchiveRequested(string path)
    signal revealRequested
    signal quickExtractRequested(string destination)
    property string archiveFolder: ""
    property bool canQuickExtract: false
    property bool canReveal: false
    function focusSearch() {
        searchField.forceActiveFocus(Qt.ShortcutFocusReason);
        searchField.selectAll();
    }
    function clearSearch() {
        showSearch("");
    }
    color: Theme.surface
    // Keep source-measured logical geometry at 100%; grow for accessible text sizes.
    readonly property real controlHeight: Math.max(Theme.mainToolbarControlHeight, openAction.implicitHeight, searchField.implicitHeight)
    implicitHeight: Math.round(controlHeight + Theme.mainToolbarHeight - Theme.mainToolbarControlHeight)
    RowLayout {
        id: actions
        height: root.controlHeight
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: Theme.mainToolbarLeftInset
        // Enlarged text can round intrinsic widths upward; preserve the outer inset.
        anchors.rightMargin: Theme.fontScale > 1 ? Math.ceil(Theme.mainToolbarRightInset) : Theme.mainToolbarRightInset
        spacing: Math.round(Theme.mainToolbarGroupGap)
        RowLayout {
            Layout.preferredHeight: root.controlHeight
            spacing: 0
            FocusScope {
                id: openGroup
                objectName: "toolbarOpenSplit"
                readonly property real disclosureWidth: Math.round(Theme.welcomeRecentDisclosureWidth * Theme.fontScale) * Theme.mainToolbarRecentWidthFactor
                readonly property bool splitVisible: enabled && (openAction.hovered || recentButton.hovered
                    || recentButton.visualFocus || history.visible)
                enabled: root.canOpen
                implicitWidth: Math.max(Theme.mainToolbarActionWidth, openAction.implicitWidth + disclosureWidth)
                Layout.preferredWidth: implicitWidth
                Layout.minimumHeight: root.controlHeight
                Layout.maximumHeight: root.controlHeight
                Layout.rightMargin: Math.floor(Theme.mainToolbarOpenGap)
                onVisibleChanged: if (!visible) history.close()
                onEnabledChanged: if (!enabled) history.close()

                function showHistory() {
                    recentButton.forceActiveFocus(Qt.OtherFocusReason);
                    history.openRecent();
                }
                ArchiveAction {
                    id: openAction
                    objectName: "archiveOpen"
                    anchors.left: parent.left
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.right: recentButton.left
                    toolbarStyle: true
                    tooltipEnabled: false
                    appearanceEnabled: root.preserveActionAppearance || enabled
                    leftPadding: Theme.mainToolbarActionInset
                    rightPadding: Math.round(Theme.mainToolbarContentGap * Theme.fontScale) * Theme.mainToolbarRecentLabelGapFactor
                    text: qsTrId("ui.c771248e511f")
                    asset: "open"
                    onClicked: root.openRequested()
                    Keys.onDownPressed: event => {
                        if (event.modifiers & Qt.AltModifier) {
                            openGroup.showHistory();
                            event.accepted = true;
                        }
                    }
                    background: Rectangle {
                        objectName: "toolbarOpenBackground"
                        width: openGroup.splitVisible ? openAction.width : openGroup.width
                        height: openAction.height
                        radius: Theme.mainToolbarRadius
                        topRightRadius: openGroup.splitVisible ? 0 : radius
                        bottomRightRadius: topRightRadius
                        color: !openAction.enabled ? "transparent" : openAction.down ? Theme.controlPressed
                            : openAction.hovered ? Theme.controlHover : "transparent"
                        border.color: Theme.accentInk
                        border.width: openAction.visualFocus ? 1 : 0
                    }
                }
                Button {
                    id: recentButton
                    objectName: "toolbarRecentToggle"
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    width: openGroup.disclosureWidth
                    hoverEnabled: true
                    focusPolicy: Qt.StrongFocus
                    Accessible.name: qsTrId("desktop.recent")
                    onClicked: openGroup.showHistory()
                    Keys.onDownPressed: openGroup.showHistory()
                    Keys.onReturnPressed: openGroup.showHistory()
                    padding: 0
                    contentItem: Item {
                        UiIcon {
                            anchors.centerIn: parent
                            width: Theme.welcomeRecentDisclosureIconSize
                            height: width
                            visible: openGroup.splitVisible
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-down.png"
                            fillMode: Image.PreserveAspectFit
                        }
                    }
                    background: Rectangle {
                        objectName: "toolbarRecentBackground"
                        visible: openGroup.splitVisible
                        radius: Theme.mainToolbarRadius
                        topLeftRadius: 0
                        bottomLeftRadius: 0
                        color: recentButton.down || history.visible ? Theme.controlPressed
                            : recentButton.hovered || openAction.hovered ? Theme.controlHover : "transparent"
                        border.color: Theme.accentInk
                        border.width: recentButton.visualFocus ? 1 : 0
                        Rectangle {
                            width: 1
                            height: parent.height
                            color: Theme.border
                            opacity: 0.8
                        }
                    }
                }
                WelcomeRecentPopup {
                    id: history
                    objectName: "toolbarRecentMenu"
                    parent: openGroup
                    focusReturn: recentButton
                    x: 0
                    onRecentSelected: path => root.recentArchiveRequested(path)
                    onClearRequested: AppSettings.clearRecentArchives()
                }
            }
            ArchiveAction {
                toolbarStyle: true
                tooltipEnabled: false
                Layout.minimumHeight: root.controlHeight
                Layout.maximumHeight: root.controlHeight
                objectName: "archiveNew"
                Layout.preferredWidth: Math.max(Theme.mainToolbarActionWidth, implicitWidth)
                Layout.rightMargin: Math.floor(Theme.mainToolbarNewGap)
                leftPadding: Theme.mainToolbarActionInset
                rightPadding: 0
                text: qsTrId("ui.50ef2f4cf6a4")
                asset: "new"
                enabled: root.canOpen
                appearanceEnabled: root.preserveActionAppearance || enabled
                onClicked: root.newRequested()
            }
            Rectangle {
                objectName: "archiveToolbarGroupDivider"
                Layout.preferredWidth: 1
                Layout.preferredHeight: Theme.mainToolbarIconSize
                color: root.dividerColor
                Layout.leftMargin: Theme.mainToolbarActionInset
                Layout.rightMargin: Theme.mainToolbarSeparatorGap
            }
            ArchiveAction {
                toolbarStyle: true
                tooltipEnabled: false
                Layout.minimumHeight: root.controlHeight
                Layout.maximumHeight: root.controlHeight
                objectName: "archiveTest"
                Layout.preferredWidth: Math.max(Theme.mainToolbarActionWidth, implicitWidth)
                Layout.rightMargin: Theme.mainToolbarTestGap
                leftPadding: Theme.mainToolbarActionInset
                rightPadding: 0
                text: qsTrId("ui.6aa8f49cc992")
                asset: "archive-test"
                enabled: root.canTest
                appearanceEnabled: root.preserveActionAppearance || enabled
                explanation: qsTrId("desktop.testArchive")
                onClicked: root.testRequested()
            }
            ArchiveAction {
                toolbarStyle: true
                tooltipEnabled: false
                Layout.minimumHeight: root.controlHeight
                Layout.maximumHeight: root.controlHeight
                id: moreButton
                objectName: "archiveMore"
                Layout.minimumWidth: root.controlHeight
                Layout.maximumWidth: root.controlHeight
                leftPadding: Theme.mainToolbarActionInset
                rightPadding: Theme.mainToolbarActionInset
                asset: "more"
                Accessible.name: qsTrId("ui.124e56e8a623")
                explanation: qsTrId("ui.124e56e8a623")
                onClicked: more.open()
                CommandMenu {
                    id: more
                    y: parent.height + Theme.mainPopupGap
                    objectName: "archiveMoreMenu"
                    CommandMenuItem {
                        objectName: "toolbarRevealArchive"
                        text: qsTrId("desktop.revealArchive")
                        enabled: root.canReveal
                        onTriggered: root.revealRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarPassword"
                        commandVisible: root.protectionMode !== 0
                        text: root.protectionMode === 2 ? qsTrId("protection.change") : qsTrId("protection.add")
                        onTriggered: root.protectionRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarVolumes"
                        text: qsTrId("volumes.title")
                        commandVisible: root.canManageVolumes
                        enabled: root.canTest
                        onTriggered: root.volumesRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarDual"
                        text: qsTrId("nav.dual")
                        checkable: true
                        checked: root.dual
                        onTriggered: root.manageRequested(10)
                    }
                    CommandMenuItem {
                        objectName: "toolbarNavigation"
                        text: qsTrId("nav.bookmarks")
                        checkable: true
                        checked: root.navigation
                        onTriggered: root.manageRequested(11)
                    }
                    CommandMenu {
                        title: qsTrId("manage.title")
                        objectName: "toolbarManage"
                        CommandMenuItem {
                            text: qsTrId("manage.history")
                            onTriggered: root.manageRequested(0)
                        }
                        CommandMenuItem {
                            text: qsTrId("desktop.undo")
                            shortcutLabel: Qt.platform.os === "osx" ? "⌘Z" : "Ctrl+Z"
                            enabled: root.canEditSelection
                            onTriggered: root.manageRequested(1)
                        }
                        CommandMenuItem {
                            text: qsTrId("desktop.redo")
                            shortcutLabel: Qt.platform.os === "osx" ? "Shift+⌘Z" : "Ctrl+Y"
                            enabled: root.canEditSelection
                            onTriggered: root.manageRequested(2)
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            text: qsTrId("desktop.find")
                            shortcutLabel: Qt.platform.os === "osx" ? "⌘F" : "Ctrl+F"
                            enabled: root.canSearch
                            onTriggered: root.focusSearch()
                        }
                        CommandMenuItem {
                            text: qsTrId("manage.invert")
                            shortcutLabel: Qt.platform.os === "osx" ? "Shift+⌘I" : "Ctrl+I"
                            onTriggered: root.manageRequested(9)
                        }
                        CommandMenuItem {
                            text: qsTrId("manage.rule")
                            shortcutLabel: Qt.platform.os === "osx" ? "Shift+⌘S" : "Ctrl+Shift+S"
                            onTriggered: root.manageRequested(7)
                        }
                        CommandMenuSeparator {}
                        CommandMenuItem {
                            text: qsTrId("manage.duplicates")
                            enabled: root.canEditSelection
                            onTriggered: root.manageRequested(4)
                        }
                        CommandMenuItem {
                            text: qsTrId("manage.sync")
                            enabled: root.canEditSelection
                            onTriggered: root.manageRequested(5)
                        }
                        CommandMenuItem {
                            text: qsTrId("manage.storage")
                            onTriggered: root.manageRequested(8)
                        }
                    }
                    CommandMenuItem {
                        shortcutLabel: "F2"
                        objectName: "toolbarRenameSelection"
                        commandVisible: root.selectionCount > 0 && root.canEditSelection
                        text: root.selectionCount > 1 ? qsTrId("editing.batch") : qsTrId("entry.edit.rename")
                        onTriggered: root.editSelectionRequested(true)
                    }
                    CommandMenuItem {
                        objectName: "toolbarDeleteSelection"
                        shortcutLabel: Qt.platform.os === "osx" ? "Delete" : "Del"
                        commandVisible: root.selectionCount > 0 && root.canEditSelection
                        text: qsTrId("entry.edit.delete")
                        dangerous: true
                        onTriggered: root.editSelectionRequested(false)
                    }
                    CommandMenuItem {
                        objectName: "toolbarSaveSelection"
                        commandVisible: root.selectionCount > 0 && root.canTest
                        text: qsTrId("convert.selection")
                        onTriggered: root.saveSelectionRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarNewFolder"
                        text: qsTrId("editing.folder")
                        asset: "folder"
                        commandVisible: root.canCreateEntry
                        onTriggered: root.createEntryRequested(true)
                    }
                    CommandMenuItem {
                        objectName: "toolbarNewFile"
                        text: qsTrId("editing.file")
                        commandVisible: root.canCreateEntry
                        onTriggered: root.createEntryRequested(false)
                    }
                    CommandMenuItem {
                        text: qsTrId("editing.why")
                        Accessible.description: root.editReason
                        commandVisible: !root.canCreateEntry && root.editReason.length > 0
                        onTriggered: root.explainEditingRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarConvert"
                        text: qsTrId("convert.archive")
                        enabled: root.canTest
                        onTriggered: root.convertRequested(false)
                    }
                    CommandMenuItem {
                        objectName: "toolbarConvertTabs"
                        text: qsTrId("convert.tabs")
                        commandVisible: root.canConvertBatch
                        enabled: root.canTest
                        onTriggered: root.convertRequested(true)
                    }
                    CommandMenu {
                        objectName: "toolbarHash"
                        title: qsTrId("hash.title")
                        enabled: root.canCompare
                        CommandMenuItem {
                            objectName: "hashArchiveAction"
                            text: qsTrId("hash.archive")
                            onTriggered: root.hashRequested(true)
                        }
                        CommandMenuItem {
                            objectName: "hashLocalAction"
                            text: qsTrId("hash.local")
                            onTriggered: root.hashRequested(false)
                        }
                    }
                    CommandMenu {
                        objectName: "toolbarCompare"
                        title: qsTrId("compare.title")
                        enabled: root.canCompare
                        CommandMenuItem {
                            objectName: "compareArchiveAction"
                            text: qsTrId("compare.archive")
                            onTriggered: root.compareRequested(false)
                        }
                        CommandMenuItem {
                            objectName: "compareFolderAction"
                            text: qsTrId("compare.folder")
                            onTriggered: root.compareRequested(true)
                        }
                    }
                    CommandMenuItem {
                        objectName: "toolbarAnalysis"
                        text: qsTrId("analysis.title")
                        enabled: root.canTest
                        onTriggered: root.analysisRequested()
                    }
                    CommandMenuItem {
                        objectName: "toolbarArchiveComment"
                        text: qsTrId("archive.comment.view")
                        commandVisible: root.archiveCommentSupported
                        enabled: root.canOpenArchiveComment
                        onTriggered: root.archiveCommentRequested()
                    }
                    CommandMenu {
                        id: encodingMenu
                        objectName: "toolbarFilenameEncodingMenu"
                        title: qsTrId("archive.filenameEncoding")
                        commandVisible: root.filenameEncodingSupported
                        enabled: root.canSelect
                        Instantiator {
                            model: ["", "UTF-8", "GB18030", "Big5", "Shift_JIS", "EUC-KR",
                                    "windows-1251", "windows-1252", "CP437"]
                            delegate: CommandMenuItem {
                                required property string modelData
                                text: modelData || qsTrId("archive.filenameEncodingAutomatic")
                                checkable: true
                                checked: root.filenameEncoding === modelData
                                onTriggered: root.filenameEncodingRequested(modelData)
                            }
                            onObjectAdded: (index, item) => encodingMenu.insertItem(index, item)
                            onObjectRemoved: (index, item) => encodingMenu.removeItem(item)
                        }
                    }
                    CommandMenuItem {
                        text: qsTrId("settings.title")
                        onTriggered: root.settingsRequested()
                    }
                }
            }
        }
        Item {
            Layout.fillWidth: true
        }
        OperationField {
            id: searchField
            Layout.minimumHeight: root.controlHeight
            Layout.maximumHeight: root.controlHeight
            objectName: "archiveSearch"
            Layout.preferredWidth: Theme.mainSearchWidth
            Layout.minimumWidth: Theme.mainUnits(180)
            Layout.fillWidth: true
            Layout.maximumWidth: Theme.mainSearchWidth
            implicitHeight: Math.max(Theme.mainToolbarControlHeight, fieldLineHeight + Theme.mainUnits(12))
            leftPadding: filters.x + filters.width + Theme.mainUnits(10)
            rightPadding: text.length ? Theme.mainUnits(42) : Theme.mainUnits(12)
            font.pixelSize: Theme.mainToolbarSize
            font.family: Theme.userDataFontFamily
            placeholderText: qsTrId("ui.1cd2322e6ab6")
            maximumLength: 256
            enabled: root.canSearch
            onTextEdited: {
                root.editingQuery = true;
                if (inputMethodComposing) delay.stop();
                else if (!length) root.submitDraft();
                else delay.restart();
            }
            onInputMethodComposingChanged: {
                if (inputMethodComposing) delay.stop();
                else if (root.editingQuery) delay.restart();
            }
            onAccepted: root.submitDraft()
            // Escape is handled by FocusDismissPolicy. Never send an abandoned draft.
            onActiveFocusChanged: if (!activeFocus) delay.stop()
            color: Theme.text
            placeholderTextColor: Theme.textSecondary
            selectionColor: Theme.accent
            selectedTextColor: Theme.accentText
            Accessible.name: placeholderText
            background: Rectangle {
                color: Theme.canvas
                radius: Theme.mainToolbarRadius
                border.color: Theme.border
            }
            ToolButton {
                id: filters
                objectName: "archiveFilters"
                Accessible.name: qsTrId("search.filters")
                anchors.left: parent.left
                anchors.leftMargin: Theme.mainUnits(4)
                anchors.verticalCenter: parent.verticalCenter
                width: filterIcons.implicitWidth + Theme.mainUnits(12)
                height: parent.height - 2 * Theme.mainUnits(4)
                padding: 0
                focusPolicy: Qt.StrongFocus
                Keys.onReturnPressed: filterMenu.open()
                Keys.onDownPressed: filterMenu.open()
                onClicked: filterMenu.open()
                background: Rectangle {
                    radius: Theme.mainToolbarRadius
                    color: filters.down || filterMenu.opened ? Theme.controlPressed : filters.hovered ? Theme.controlHover : "transparent"
                }
                contentItem: Item {
                    Row {
                        id: filterIcons
                        objectName: "archiveFilterIcons"
                        anchors.centerIn: parent
                        spacing: Theme.mainUnits(3)
                        UiIcon {
                            width: Theme.mainSearchIconSize
                            height: width
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "search.png"
                        }
                        UiIcon {
                            anchors.verticalCenter: parent.verticalCenter
                            width: Theme.taskIndicatorGlyphSize
                            height: width
                            source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "chevron-down.png"
                            fillMode: Image.PreserveAspectFit
                        }
                    }
                }
                CommandTooltip {
                    requested: filters.hovered && !filterMenu.visible
                    text: filters.Accessible.name
                }
                CommandMenu {
                    id: filterMenu
                    objectName: "archiveFilterMenu"
                    x: -filters.x
                    y: searchField.height - filters.y + Theme.mainPopupGap
                    property real anchorBottom: 0
                    onAboutToShow: {
                        anchorBottom = searchField.mapToItem(null, 0, searchField.height).y + Theme.mainPopupGap;
                        height = fittedHeight();
                        (contentItem as ListView).positionViewAtBeginning();
                    }
                    // Measure after the menu has populated its delegates. A height binding
                    // would depend on the scrollbar layout that it controls.
                    function fittedHeight(): real {
                        const available = Math.max(0, root.Window.height - anchorBottom - margins);
                        let used = topPadding + bottomPadding;
                        for (let i = 0; i < count; ++i) {
                            const rowHeight = itemAt(i)?.implicitHeight ?? 0;
                            if (used + rowHeight > available)
                                return used > topPadding + bottomPadding ? used : available;
                            used += rowHeight;
                        }
                        return used;
                    }
                    Instantiator {
                        id: activeConditions
                        model: root.conditions ?? []
                        delegate: CommandMenuItem {
                            id: condition
                            required property var modelData
                            objectName: "editSearchCondition"
                            userData: true
                            text: root.draft.slice(modelData[0], modelData[1])
                            rightPadding: remove.width + Theme.menuLabelInset + filterMenu.viewportScrollBarWidth
                            onTriggered: Qt.callLater(root.editCondition, modelData)
                            function discard() {
                                // Defer changes to the menu model until the popup releases focus.
                                Qt.callLater(root.removeCondition, modelData);
                                filterMenu.close();
                            }
                            Keys.onDeletePressed: discard()
                            ArchiveAction {
                                id: remove
                                objectName: "removeSearchCondition"
                                anchors.right: parent.right
                                anchors.rightMargin: Theme.menuPadding + filterMenu.viewportScrollBarWidth
                                anchors.verticalCenter: parent.verticalCenter
                                height: parent.height - Theme.menuPadding
                                width: height
                                asset: "close"
                                glyphSize: Theme.menuIconSize
                                explanation: qsTrId("ui.b6f00afa6537") + " " + condition.text
                                Accessible.name: explanation
                                onClicked: condition.discard()
                            }
                        }
                        onObjectAdded: (index, item) => filterMenu.insertItem(index, item)
                        onObjectRemoved: (index, item) => filterMenu.removeItem(item)
                    }
                    CommandMenuSeparator { commandVisible: activeConditions.count > 0 }
                    CommandMenu {
                        title: qsTrId("search.add")
                        objectName: "searchConditions"
                        CommandMenuItem {
                            text: qsTrId("search.extensions")
                            onTriggered: root.addCondition("ext:", "jpg,png")
                        }
                        CommandMenuItem {
                            text: qsTrId("search.size")
                            onTriggered: root.addCondition("size:", "1M..10M")
                        }
                        CommandMenuItem {
                            text: qsTrId("search.date")
                            onTriggered: root.addCondition("date:", ">=" + Qt.formatDate(new Date(), "yyyy-MM-dd"))
                        }
                        CommandMenuItem {
                            text: qsTrId("search.exclude")
                            onTriggered: root.addCondition("-", "*.tmp")
                        }
                        CommandMenuItem {
                            text: qsTrId("search.encrypted")
                            onTriggered: root.addCondition("encrypted:", "yes")
                        }
                        CommandMenuItem {
                            text: qsTrId("search.stored")
                            onTriggered: root.addCondition("method:", "store")
                        }
                        CommandMenuItem {
                            text: qsTrId("search.warning")
                            onTriggered: root.addCondition("warning:", "yes")
                        }
                    }
                    CommandMenuItem {
                        objectName: "openDiscovery"
                        text: qsTrId("discover.title")
                        onTriggered: root.discoveryRequested(searchField.text.trim(), false)
                    }
                    CommandMenuItem {
                        objectName: "openInventory"
                        text: qsTrId("discover.export")
                        onTriggered: root.discoveryRequested(searchField.text.trim(), true)
                    }
                    CommandMenuSeparator {}
                    CommandMenuItem {
                        objectName: "filterImages"
                        text: qsTrId("search.images")
                        onTriggered: root.applySearch("ext:jpg,jpeg,png,gif,bmp,webp,svg,heic,avif,tif,tiff")
                    }
                    CommandMenuItem {
                        text: qsTrId("search.documents")
                        onTriggered: root.applySearch("ext:pdf,doc,docx,xls,xlsx,ppt,pptx,txt,md,rtf,odt")
                    }
                    CommandMenuItem {
                        text: qsTrId("search.large")
                        onTriggered: root.applySearch("size:>=100M")
                    }
                    CommandMenuItem {
                        text: qsTrId("search.encrypted")
                        onTriggered: root.applySearch("encrypted:yes")
                    }
                    CommandMenuItem {
                        text: qsTrId("search.stored")
                        onTriggered: root.applySearch("method:store")
                    }
                    CommandMenuItem {
                        text: qsTrId("search.warning")
                        onTriggered: root.applySearch("warning:yes")
                    }
                    CommandMenuSeparator {}
                    CommandMenuItem {
                        objectName: "saveSearch"
                        readonly property bool saved: AppSettings.savedSearches.includes(searchField.text)
                        text: saved ? qsTrId("search.remove") : qsTrId("search.save")
                        enabled: !AppSettings.privateMode && (saved || (root.appliedSearch.length > 0 && root.appliedSearch === searchField.text && AppSettings.savedSearches.length < 12))
                        onTriggered: AppSettings.setSearchSaved(searchField.text, !saved)
                    }
                    CommandMenu {
                        id: savedMenu
                        objectName: "savedSearchMenu"
                        title: qsTrId("search.saved")
                        enabled: AppSettings.savedSearches.length > 0
                        Instantiator {
                            model: AppSettings.savedSearches
                            delegate: CommandMenuItem {
                                required property string modelData
                                userData: true
                                text: modelData
                                onTriggered: root.applySearch(modelData)
                            }
                            onObjectAdded: (index, item) => savedMenu.insertItem(index, item)
                            onObjectRemoved: (index, item) => savedMenu.removeItem(item)
                        }
                    }
                }
            }
            ToolButton {
                id: searchClear
                objectName: "archiveSearchClear"
                visible: searchField.text.length > 0
                anchors.right: parent.right
                anchors.rightMargin: Theme.mainUnits(8)
                anchors.verticalCenter: parent.verticalCenter
                width: Theme.mainUnits(28)
                height: Theme.mainUnits(28)
                Accessible.name: qsTrId("ui.b6f00afa6537")
                onClicked: {
                    root.applySearch("");
                    searchField.forceActiveFocus();
                }
                contentItem: UiIcon {
                    source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "close.png"
                    fillMode: Image.PreserveAspectFit
                }
                padding: 5
                background: Rectangle {
                    radius: Theme.mainUnits(4)
                    color: searchClear.down ? Theme.controlPressed : searchClear.hovered ? Theme.controlHover : "transparent"
                }
            }
        }
        Item {
            Layout.preferredWidth: Math.max(Theme.mainExtractWidth, extractAction.implicitWidth)
            Layout.minimumHeight: root.controlHeight
            Layout.maximumHeight: root.controlHeight
            implicitHeight: root.controlHeight
            ArchiveAction {
                id: extractAction
                anchors.fill: parent
                toolbarStyle: true
                tooltipEnabled: false
                text: root.hasSelection ? qsTrId("ui.a1fca7bde5d2")
                      : root.appliedSearch.length ? qsTrId("search.extract") : qsTrId("ui.0af5cbabf545")
                objectName: "archiveExtract"
                primary: true
                splitIndicator: true
                explanation: qsTrId("ui.96eaa0499c11")
                enabled: root.canSearch && root.canSelect && (!root.appliedSearch.length || root.hasMatches)
                appearanceEnabled: root.preserveActionAppearance || enabled
                onClicked: {
                    if (root.appliedSearch.length && !root.hasSelection)
                        root.extractMatchesRequested();
                    else
                        root.extractRequested(!root.hasSelection);
                }
            }
            ToolButton {
                id: scopeButton
                objectName: "archiveExtractMenuButton"
                anchors.right: parent.right
                width: Theme.mainSplitWidth
                height: parent.height
                enabled: root.canSearch
                Accessible.name: qsTrId("ui.509e71a51467")
                contentItem: Item {}
                background: Rectangle {
                    radius: Theme.mainToolbarRadius
                    color: Qt.rgba(Theme.accentText.r, Theme.accentText.g, Theme.accentText.b,
                                   (scopeButton.down ? 48 : scopeButton.hovered ? 24 : 0) / 255)
                    border.width: 0
                    border.color: Theme.accentInk
                }
                onClicked: scopes.open()
                CommandMenu {
                    id: scopes
                    objectName: "archiveExtractMenu"
                    x: parent.width - width
                    y: parent.height + Theme.mainPopupGap
                    Instantiator {
                        model: root.appliedSearch.length > 0 ? 1 : 0
                        delegate: CommandMenuItem {
                            objectName: "extractSearchMatches"
                            text: qsTrId("search.extract")
                            enabled: root.canSearch && root.canSelect && root.hasMatches
                            onTriggered: root.extractMatchesRequested()
                        }
                        onObjectAdded: (index, item) => scopes.insertItem(index, item)
                        onObjectRemoved: (index, item) => scopes.removeItem(item)
                    }
                    CommandMenuItem {
                        text: qsTrId("ui.0af5cbabf545")
                        enabled: root.canSearch && root.canSelect
                        onTriggered: root.extractRequested(true)
                    }
                    CommandMenuItem {
                        text: qsTrId("ui.a1fca7bde5d2")
                        enabled: root.canSearch && root.canSelect && root.hasSelection
                        onTriggered: root.extractRequested(false)
                    }
                    CommandMenu {
                        objectName: "toolbarQuickMenu"
                        title: qsTrId("desktop.quickExtract")
                        enabled: root.canQuickExtract
                        CommandMenuItem {
                            objectName: "toolbarQuickCurrent"
                            text: qsTrId("desktop.quickExtractHere")
                            onTriggered: root.quickExtractRequested("here")
                        }
                        CommandMenuItem {
                            objectName: "toolbarQuickSameName"
                            text: qsTrId("desktop.quickExtractSameName").arg(root.archiveFolder)
                            userData: true
                            onTriggered: root.quickExtractRequested("sameName")
                        }
                        CommandMenuItem {
                            objectName: "toolbarQuickDesktop"
                            text: qsTrId("desktop.quickExtractDesktop")
                            onTriggered: root.quickExtractRequested("desktop")
                        }
                        CommandMenuItem {
                            objectName: "toolbarQuickDocuments"
                            text: qsTrId("desktop.quickExtractDocuments")
                            onTriggered: root.quickExtractRequested("documents")
                        }
                        CommandMenuItem {
                            objectName: "toolbarQuickDownloads"
                            text: qsTrId("desktop.quickExtractDownloads")
                            onTriggered: root.quickExtractRequested("downloads")
                        }
                    }
                    CommandMenuSeparator {}
                    CommandMenuItem {
                        text: qsTrId("ui.994e3891e9d5")
                        enabled: root.canInspect
                        onTriggered: root.inspectRequested()
                    }
                }
            }
        }
    }
    Rectangle {
        objectName: "archiveToolbarDivider"
        anchors.bottom: parent.bottom
        width: parent.width
        height: 1
        color: root.dividerColor
    }
}
