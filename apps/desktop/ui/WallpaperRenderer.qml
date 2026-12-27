pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0

// Window resizes reproject the cached image. Only a higher resolution screen
// can increase the requested pixel size for a given landscape.
Item {
    id: renderer
    required property Window host
    readonly property int target: Math.min(4096, Math.max(1536, Math.ceil(host.WindowPixelRatio.value
        * Math.max(Screen.width, Screen.height * 1024 / 542))))
    readonly property bool available: host.visible && host.visibility !== Window.Minimized
    function request() {
        if (available)
            AppSettings.requestWallpaper(target);
    }
    onTargetChanged: Qt.callLater(request)
    onAvailableChanged: Qt.callLater(request)
    Component.onCompleted: Qt.callLater(request)
    Connections {
        target: AppSettings
        function onWallpaperChanged() { Qt.callLater(renderer.request); }
        function onWallpaperRenderRequested() { Qt.callLater(renderer.request); }
    }
}
