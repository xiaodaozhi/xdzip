pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

FocusScope {
    id: root
    objectName: "entryFindBar"
    property alias query: queryField.text
    readonly property alias replacement: replacementField.text
    property bool editable: false
    property bool editEnabled: false
    property bool replacing: false
    readonly property bool showReplacement: editable && replacing
    property bool caseSensitive: false
    property bool wholeWord: false
    property bool regex: false
    property bool preserveCase: false
    property bool pending: false
    property bool failed: false
    property real current: 0
    property real total: 0
    readonly property bool noMatch: query.length > 0 && !pending && !failed && total === 0
    readonly property bool canNavigate: !pending && !failed && total > 0
    readonly property bool canReplace: editEnabled && canNavigate && current > 0
    readonly property real controlHeight: Math.max(Theme.mainTabControlSize, Theme.mainToolbarSize + 14)
    signal navigate(bool forward)
    signal replaceRequested(bool all)
    signal dismiss()

    implicitHeight: rows.implicitHeight + 2 * Theme.entryViewerFindPanelInset
    implicitWidth: Theme.entryViewerFindWidth
    onEditableChanged: if (!editable) replacing = false

    function focusQuery() {
        queryField.forceActiveFocus();
        queryField.selectAll();
    }

    function acceptQuery(event) {
        root.navigate((event.modifiers & Qt.ShiftModifier) === 0);
        event.accepted = true;
    }

    component FindIcon: ArchiveAction {
        implicitHeight: root.controlHeight
        implicitWidth: Theme.mainTabControlSize
        glyphSize: Theme.mainViewIconSize
        Accessible.name: explanation
    }

    component FindField: OperationField {
        alignCapHeight: true
        implicitHeight: root.controlHeight
        font.pixelSize: Theme.mainToolbarSize
        leftPadding: 8
        rightPadding: 8
        background: OperationFrame {
            control: parent
            outlineColor: parent.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
        }
    }

    component FindToggle: IntentCheckBox {
        id: toggle
        required property string asset
        anchors.verticalCenter: parent.verticalCenter
        height: Math.min(Theme.mainTabControlSize, root.controlHeight - 2 * Theme.entryViewerFindToggleInset)
        width: height
        focusPolicy: Qt.TabFocus
        hoverEnabled: true
        padding: 0
        indicator: null
        background: Rectangle {
            radius: Theme.mainControlRadius
            color: toggle.checked ? Theme.selection : "transparent"
            border.width: 0
        }
        contentItem: Item {
            UiIcon {
                objectName: toggle.objectName + "Glyph"
                anchors.centerIn: parent
                width: Theme.mainViewIconSize
                height: width
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + toggle.asset + ".png"
                opacity: toggle.activeFocus || toggle.hovered || toggle.checked ? 1 : 0.8
            }
        }
        CommandTooltip {
            requested: toggle.hovered && !toggle.down
            text: toggle.Accessible.name
        }
    }

    CommandMenuBackground { anchors.fill: parent }
    HoverHandler {
        id: panelHover
        blocking: false
    }

    GridLayout {
        id: rows
        anchors.left: parent.left
        anchors.leftMargin: Theme.entryViewerFindPanelInset
        anchors.right: parent.right
        anchors.rightMargin: Theme.entryViewerFindPanelInset
        anchors.verticalCenter: parent.verticalCenter
        columns: 4
        columnSpacing: Theme.entryViewerFindGap
        rowSpacing: Theme.entryViewerFindPanelInset
        FindIcon {
            visible: root.editable
            objectName: "entryFindToggleReplace"
            Layout.row: 0
            Layout.column: 0
            asset: root.replacing ? "chevron-down" : "chevron-right"
            explanation: root.replacing ? qsTrId("entryView.hideReplace") : qsTrId("entryView.showReplace")
            onClicked: {
                root.replacing = !root.replacing;
                if (root.replacing)
                    replacementField.forceActiveFocus();
                else
                    root.focusQuery();
            }
        }
        FindField {
            id: queryField
            objectName: "entryFindQuery"
            Layout.row: 0
            Layout.column: 1
            readonly property bool keepFocusOnEnter: true
            Layout.fillWidth: true
            leftPadding: searchIcon.width + 2 * Theme.entryViewerFindFieldInset
            rightPadding: trailing.width + 2 * Theme.entryViewerFindFieldInset
            placeholderText: qsTrId("entryView.find")
            Accessible.name: placeholderText
            Accessible.description: counter.Accessible.name
            Keys.onReturnPressed: event => root.acceptQuery(event)
            Keys.onEnterPressed: event => root.acceptQuery(event)
            background: OperationFrame {
                control: queryField
                outlineColor: root.noMatch || root.failed ? Theme.menuDanger
                    : queryField.activeFocus ? Theme.accentInk : Theme.operationFieldBorder
            }
            UiIcon {
                id: searchIcon
                x: Theme.entryViewerFindFieldInset
                anchors.verticalCenter: parent.verticalCenter
                width: Theme.mainViewIconSize
                height: width
                source: "qrc:/xdzip/assets/" + (Theme.dark ? "dark/" : "light/") + "entry-find.png"
            }
            Row {
                id: trailing
                anchors.right: parent.right
                anchors.rightMargin: Theme.entryViewerFindFieldInset
                anchors.verticalCenter: parent.verticalCenter
                spacing: Theme.entryViewerFindGap
                FindToggle {
                    objectName: "editorCaseSensitive"
                    asset: "entry-match-case"
                    checked: root.caseSensitive
                    Accessible.name: qsTrId("editor.matchCase")
                    onClicked: root.caseSensitive = checked
                }
                FindToggle {
                    objectName: "editorWholeWord"
                    asset: "entry-whole-word"
                    checked: root.wholeWord
                    Accessible.name: qsTrId("editor.wholeWord")
                    onClicked: root.wholeWord = checked
                }
                FindToggle {
                    objectName: "editorRegex"
                    asset: "entry-regex"
                    checked: root.regex
                    Accessible.name: qsTrId("editor.regex")
                    onClicked: root.regex = checked
                }
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 1
                    height: counter.implicitHeight
                    visible: counter.visible
                    color: Theme.border
                }
                Text {
                    id: counter
                    objectName: "entryFindCounter"
                    anchors.verticalCenter: parent.verticalCenter
                    visible: root.query.length > 0
                    text: !root.query.length ? "" : root.pending ? "…" : root.failed ? "—"
                        : qsTrId("entryView.findCount").arg(String(root.current)).arg(String(root.total))
                    font.pixelSize: Theme.mainStatusSize
                    font.features: ({ "tnum": 1 })
                    color: root.noMatch || root.failed ? Theme.menuDanger : Theme.textSecondary
                    Accessible.name: !visible ? "" : root.failed ? (root.regex ? qsTrId("editor.regexError") : qsTrId("entryView.readFailed"))
                        : root.pending ? qsTrId("entryView.finding")
                        : root.noMatch ? qsTrId("entryView.noMatch") : text
                    CommandTooltip {
                        requested: counterHover.hovered && (root.noMatch || root.failed || root.pending)
                        text: counter.Accessible.name
                    }
                    HoverHandler { id: counterHover }
                }
            }
        }
        FindIcon {
            objectName: "entryFindPrevious"
            Layout.row: 0
            Layout.column: 2
            enabled: root.canNavigate && (root.total > 1 || root.current === 0)
            asset: "chevron-up"
            explanation: qsTrId("entryView.findPrevious")
            onClicked: root.navigate(false)
        }
        FindIcon {
            id: nextButton
            objectName: "entryFindNext"
            Layout.row: 0
            Layout.column: 3
            enabled: root.canNavigate && (root.total > 1 || root.current === 0)
            asset: "chevron-down"
            explanation: qsTrId("entryView.findNext")
            onClicked: root.navigate(true)
            containmentMask: QtObject {
                function contains(p: point): bool {
                    return p.x >= 0 && p.x < nextButton.width && p.y >= 0 && p.y < nextButton.height
                        && !closeHitArea.contains(nextButton.mapToItem(closeButton, p.x, p.y));
                }
            }
        }
        FindField {
            id: replacementField
            objectName: "entryFindReplacement"
            visible: root.showReplacement
            Layout.row: 1
            Layout.column: 1
            Layout.fillWidth: true
            placeholderText: qsTrId("entryView.replaceWith")
            Accessible.name: placeholderText
            rightPadding: preserveCaseButton.width + Theme.entryViewerFindToggleInset + Theme.entryViewerFindFieldInset
            onAccepted: if (root.canReplace) root.replaceRequested(false)
            FindToggle {
                id: preserveCaseButton
                objectName: "editorPreserveCase"
                asset: "entry-preserve-case"
                anchors.right: parent.right
                anchors.rightMargin: Theme.entryViewerFindToggleInset
                checked: root.preserveCase
                Accessible.name: qsTrId("editor.preserveCase")
                onClicked: root.preserveCase = checked
            }
        }
        FindIcon {
            objectName: "entryFindReplace"
            visible: root.showReplacement
            Layout.row: 1
            Layout.column: 2
            enabled: root.canReplace
            asset: "entry-replace"
            explanation: qsTrId("entryView.replace")
            onClicked: root.replaceRequested(false)
        }
        FindIcon {
            objectName: "entryFindReplaceAll"
            visible: root.showReplacement
            Layout.row: 1
            Layout.column: 3
            enabled: root.editEnabled && root.canNavigate
            asset: "entry-replace-all"
            explanation: qsTrId("entryView.replaceAll")
            onClicked: root.replaceRequested(true)
        }
    }

    FindIcon {
        id: closeButton
        objectName: "entryFindClose"
        anchors.top: parent.top
        anchors.right: parent.right
        anchors.topMargin: -Theme.entryViewerFindPanelInset
        anchors.rightMargin: -Theme.entryViewerFindPanelInset
        width: glyphSize + 2 * Theme.entryViewerFindToggleInset
        height: width
        focusPolicy: Qt.TabFocus
        opacity: panelHover.hovered || hovered || activeFocus ? 1 : 0
        asset: "close"
        explanation: qsTrId("entryView.closeFind")
        onClicked: root.dismiss()
        containmentMask: QtObject {
            id: closeHitArea
            function contains(p: point): bool {
                const radius = closeButton.width / 2;
                const dx = p.x - radius;
                const dy = p.y - radius;
                return dx * dx + dy * dy <= radius * radius;
            }
        }
        background: Rectangle {
            radius: width / 2
            color: closeButton.down ? Theme.controlPressed : closeButton.hovered ? Theme.controlHover : Theme.menuSurface
            border.color: Theme.menuBorder
        }
    }
}
