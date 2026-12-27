pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Settings 1.0

// Keep the temporary canvas outside the window. Window resizes only reproject
// the cached image. A larger screen may ask for a higher-resolution drawing.
Loader {
    id: renderer
    required property Window host
    readonly property real ratio: host.WindowPixelRatio.value
    readonly property int target: Math.min(4096, Math.max(1536, Math.ceil(ratio * Math.max(
        Screen.width, Screen.height * 1024 / 542))))
    readonly property bool available: host.visible && host.visibility !== Window.Minimized
    active: false
    x: -width
    function request() {
        if (available && !active && AppSettings.beginWallpaperRender(renderer, target))
            active = true;
    }
    function reset() {
        active = false;
        AppSettings.cancelWallpaperRender(renderer);
        Qt.callLater(request);
    }
    onTargetChanged: reset()
    onAvailableChanged: reset()
    Component.onCompleted: Qt.callLater(request)
    Connections {
        target: AppSettings
        function onWallpaperChanged() { renderer.reset(); }
        function onWallpaperRenderRequested() { Qt.callLater(renderer.request); }
    }
    Timer {
        running: renderer.active
        interval: 10000
        onTriggered: {
            AppSettings.failWallpaperRender(renderer);
            renderer.active = false;
        }
    }
    sourceComponent: Landscape {
        id: drawing
        property bool capturing: false
        landscape: AppSettings.wallpaperSource.slice(8)
        width: Math.ceil(renderer.target / renderer.ratio)
        height: Math.round(width * 542 / 1024)
        function complete(image) {
            if (renderer.item !== drawing)
                return;
            if (image)
                AppSettings.finishWallpaperRender(renderer, image);
            else
                AppSettings.failWallpaperRender(renderer);
            renderer.active = false;
        }
        onPainted: {
            if (!capturing) {
                capturing = true;
                if (!grabToImage(result => complete(result.image)))
                    complete(null);
            }
        }
    }
}
