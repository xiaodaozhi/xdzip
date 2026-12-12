pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0

// Keep the layout slot independent of the decoded image's implicit size.
Item {
    id: root
    property url source
    property alias fillMode: raster.fillMode
    property alias mirror: raster.mirror
    readonly property real pixelRatio: Window.window?.WindowPixelRatio.value ?? 1
    readonly property alias status: raster.status
    readonly property alias sourceSize: raster.sourceSize
    readonly property alias paintedWidth: raster.paintedWidth
    readonly property alias paintedHeight: raster.paintedHeight

    Image {
        id: raster
        objectName: "iconRaster"
        anchors.fill: parent
        source: width > 0 && height > 0 ? root.source : ""
        sourceSize: Qt.size(Math.max(1, Math.round(width * root.pixelRatio)),
                            Math.max(1, Math.round(height * root.pixelRatio)))
        Accessible.ignored: true
    }
}
