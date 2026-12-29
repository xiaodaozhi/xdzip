// Run from the repository root with Qt 6.8.2 qml on a desktop at device pixel ratio 1.
// QT_SCREEN_SCALE_FACTORS=1 can override display scaling for this export.
// Regenerates the fixed-size PNGs from the same artwork as the full backgrounds.
import QtQuick
import "../../apps/desktop/ui/Landscapes.js" as Landscapes

Window {
    id: root
    width: 512
    height: 271
    visible: true
    readonly property var presets: ["mountains", "jade", "ember", "luna", "beacon", "harvest", "aurora"]
    property int index: 0
    Component.onCompleted: {
        if (Screen.devicePixelRatio !== 1) {
            console.error("Set QT_SCREEN_SCALE_FACTORS=1 before exporting thumbnails");
            Qt.exit(3);
        }
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        antialiasing: true
        onPaint: Landscapes.draw(getContext("2d"), root.presets[root.index], width, height)
        onPainted: saveFrame.restart()
    }
    Timer {
        id: saveFrame
        interval: 1
        onTriggered: {
            if (!canvas.save("design/assets/wallpaper-thumbnails/" + root.presets[root.index] + ".png")) {
                Qt.exit(1);
                return;
            }
            if (root.index + 1 >= root.presets.length)
                Qt.quit();
            else {
                ++root.index;
                canvas.requestPaint();
            }
        }
    }
    Timer { interval: 10000; running: true; onTriggered: Qt.exit(2) }
}
