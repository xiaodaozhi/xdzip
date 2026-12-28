pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Xdzip.Settings 1.0

Button {
    id: root
    focusPolicy: Qt.StrongFocus
    required property string title
    required property string description
    required property string asset
    property string shortcutText: ""
    property bool primary: false
    property bool busy: false
    readonly property bool lightForegroundIcon: primary ? !enabled || !Theme.accentUsesDarkForeground : Theme.dark
    property WallpaperView wallpaper: null
    property point wallpaperOffset
    hoverEnabled: true
    padding: Theme.welcomeActionInset
    implicitHeight: Math.max(Theme.welcomeActionHeight, labels.implicitHeight + 2 * padding)
    implicitWidth: (Theme.welcomeContentWidth - Theme.welcomeActionGap) / 2
    Accessible.name: title
    Accessible.description: description + (shortcutText.length ? ", " + shortcutText : "")
    contentItem: RowLayout {
        spacing: 14
        Item {
            id: iconSlot
            Layout.alignment: Qt.AlignTop
            Layout.preferredWidth: Theme.welcomeActionIcon
            Layout.preferredHeight: Theme.welcomeActionIcon
            transform: Translate {
                y: labels.y + titleText.y + titleText.firstLineCenter - iconSlot.y - iconSlot.height / 2
            }
            // Retire the animation with the welcome page. Stopping the Basic
            // indicator otherwise keeps its opacity animator running after hide.
            Loader {
                anchors.fill: parent
                active: root.busy
                sourceComponent: BusyIndicator {
                    objectName: "welcomeBusyIndicator"
                    running: true
                }
            }
            UiIcon {
                objectName: "welcomeActionIcon"
                anchors.fill: parent
                visible: !root.busy
                source: "qrc:/xdzip/assets/" + (root.lightForegroundIcon ? "dark/" : "light/") + root.asset + ".png"
                fillMode: Image.PreserveAspectFit
            }
        }
        ColumnLayout {
            id: labels
            Layout.alignment: Qt.AlignTop
            Layout.fillWidth: true
            spacing: 0
            Text {
                id: titleText
                objectName: "welcomeActionTitle"
                property real firstLineCenter: 0
                Layout.fillWidth: true
                text: root.busy ? qsTrId("ui.821ffb8cd6a2") : root.title
                textFormat: Text.PlainText
                font.pixelSize: Theme.welcomeActionTitleSize * Theme.fontScale
                font.weight: Font.DemiBold
                color: !root.enabled ? Theme.accentDisabledText : root.primary ? Theme.accentText : Theme.text
                wrapMode: Text.Wrap
                onLineLaidOut: line => {
                    if (line.number === 0)
                        firstLineCenter = line.y + line.height / 2;
                }
            }
            Text {
                Layout.topMargin: 7
                Layout.fillWidth: true
                text: root.description
                textFormat: Text.PlainText
                font.pixelSize: Theme.welcomeActionBodySize * Theme.fontScale
                lineHeightMode: Text.FixedHeight
                lineHeight: 20 * Theme.fontScale
                color: !root.enabled ? Theme.accentDisabledText : root.primary ? Theme.accentText : root.wallpaper ? Theme.wallpaperGlassInk : Theme.textSecondary
                opacity: root.enabled && root.primary && !Theme.accentUsesDarkForeground ? .86 : 1
                wrapMode: Text.Wrap
            }
            Text {
                Layout.topMargin: 13
                text: root.shortcutText
                font.pixelSize: 11 * Theme.fontScale
                color: !root.enabled ? Theme.accentDisabledText : root.primary ? Theme.accentText : root.wallpaper ? Theme.wallpaperGlassInk : Theme.textSecondary
                opacity: root.wallpaper || root.enabled && root.primary && Theme.accentUsesDarkForeground ? 1 : .7
            }
        }
    }
    background: Rectangle {
        id: cardBackground
        readonly property color surface: !root.enabled ? Theme.accentDisabled : root.primary ? (root.down ? Theme.accentPressed : root.hovered ? Theme.accentHover : Theme.accent) : root.down ? Theme.selection : root.hovered ? Theme.canvas : Theme.surface
        radius: Theme.welcomeActionRadius
        color: root.wallpaper ? "transparent" : surface
        border.color: root.wallpaper ? Theme.wallpaperGlassBorder
            : !root.enabled ? Theme.accentDisabled : root.primary ? color : root.hovered ? Theme.operationFieldBorder : Theme.border
        WallpaperView {
            objectName: "welcomeCreateGlass"
            visible: root.wallpaper !== null
            anchors.fill: parent
            anchors.margins: 1
            radius: cardBackground.radius - 1
            backdrop: root.wallpaper
            backdropOffset: Qt.point(root.wallpaperOffset.x + 1, root.wallpaperOffset.y + 1)
            tint: Qt.rgba(cardBackground.surface.r, cardBackground.surface.g, cardBackground.surface.b,
                          root.hovered || root.down ? Math.min(1, Theme.wallpaperCreateTint + 0.1) : Theme.wallpaperCreateTint)
        }
    }
}
