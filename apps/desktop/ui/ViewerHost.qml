pragma ComponentBehavior: Bound
import QtQuick
import Xdzip.Native 1.0
import Xdzip.Settings 1.0

QtObject {
    id: host
    required property EntryViewDocument placeholder
    property EntryViewerWindow reserved: null
    property Component factory: Component {
        EntryViewerWindow {
            id: viewer
            reusablePlaceholder: host.reserved === viewer
                ? host.placeholder : null
        }
    }
    function prepare() {
        if (!reserved)
            reserved = factory.createObject(host, {document: placeholder, standby: true}) as EntryViewerWindow;
    }
    function attach(document: EntryViewDocument) {
        let viewer = reserved && reserved.standby && !document.hexOnly ? reserved : null;
        if (viewer) {
            viewer.document = document;
            viewer.standby = false;
        } else {
            viewer = factory.createObject(host, {document: document}) as EntryViewerWindow;
            if (!reserved && !document.hexOnly)
                reserved = viewer;
        }
        if (viewer)
            document.attachWindow(viewer);
    }
    Component.onCompleted: {
        Theme.dark = AppSettings.dark;
        Theme.fontScale = AppSettings.textScale;
    }
    property Connections appearance: Connections {
        target: AppSettings
        function onAppearanceChanged() {
            Theme.dark = AppSettings.dark;
            Theme.fontScale = AppSettings.textScale;
        }
    }
}
