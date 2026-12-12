import QtQuick
import QtQuick.Layouts
import QtTest
import "../ui" as Ui

Item {
    id: fixture
    Image { id: icon }
    Component {
        id: iconWindow
        Window {
            width: 280
            height: 180
            property alias headerIcon: heading.iconItem
            property alias fileIcon: folder
            Ui.OperationHeader {
                id: heading
                width: parent.width
                height: implicitHeight
                title: "Integrity check"
                source: "qrc:/xdzip/assets/success-large.png"
            }
            RowLayout {
                y: heading.height
                Ui.UiIcon {
                    id: folder
                    Layout.preferredWidth: 25.6
                    Layout.preferredHeight: 25.6
                    source: Ui.AssetLibrary.fileIcon("", true, false)
                }
            }
        }
    }

    TestCase {
        name: "FileIcons"
        when: windowShown

        function test_extension_hints_data() {
            return [
                {tag: "jfif", name: "photo.JFIF", kind: "image-file"},
                {tag: "jpe", name: "photo.jpe", kind: "image-file"},
                {tag: "cursor", name: "cursor.cur", kind: "image-file"},
                {tag: "targa", name: "texture.tga", kind: "image-file"},
                {tag: "mac-icon", name: "app.icns", kind: "image-file"},
                {tag: "raw-image", name: "negative.dng", kind: "image-file"},
                {tag: "document", name: "letter.docm", kind: "file-document"},
                {tag: "spreadsheet", name: "budget.xlsb", kind: "file-spreadsheet"},
                {tag: "presentation", name: "slides.pptm", kind: "file-presentation"},
                {tag: "markdown", name: "notes.mkdn", kind: "file-markdown"},
                {tag: "code", name: "script.lua", kind: "file-code"},
                {tag: "audio", name: "track.oga", kind: "file-audio"},
                {tag: "video", name: "movie.m2ts", kind: "file-video"},
                {tag: "archive", name: "backup.tar.lz4", kind: "file-archive"},
                {tag: "installer", name: "setup.msixbundle", kind: "file-installer"},
                {tag: "font", name: "font.otc", kind: "file-font"},
                {tag: "disk", name: "disk.vdi", kind: "file-disk"},
                {tag: "unknown", name: "unknown.xyz", kind: "file-text"},
                {tag: "extensionless", name: "README", kind: "file-text"}
            ];
        }

        function test_extension_hints(data) {
            for (const dark of [false, true]) {
                Ui.Theme.dark = dark;
                const theme = dark ? "dark" : "light";
                for (const large of [false, true]) {
                    const suffix = large ? "-large.png" : ".png";
                    const source = Ui.AssetLibrary.fileIcon(data.name, false, large);
                    compare(source, "qrc:/xdzip/assets/" + theme + "/" + data.kind + suffix);
                    icon.source = source;
                    tryCompare(icon, "status", Image.Ready);
                }
            }
        }

        function test_directory_takes_precedence() {
            compare(Ui.AssetLibrary.iconKind("folder.jfif", true), "folder");
        }

        function checkSamples(window, ratio) {
            const header = window.headerIcon;
            const folder = window.fileIcon;
            tryCompare(header, "pixelRatio", ratio);
            tryCompare(folder, "pixelRatio", ratio);
            tryCompare(header, "status", Image.Ready);
            tryCompare(folder, "status", Image.Ready);
            compare(header.width, 48);
            compare(header.height, 48);
            compare(folder.width, 25.6);
            compare(folder.height, 25.6);
            const expectedHeader = Math.round(48 * ratio);
            const expectedFolder = Math.round(25.6 * ratio);
            compare(header.sourceSize, Qt.size(expectedHeader, expectedHeader));
            compare(folder.sourceSize, Qt.size(expectedFolder, expectedFolder));
            compare(findChild(header, "iconRaster").implicitWidth, Math.min(216, expectedHeader));
            compare(findChild(folder, "iconRaster").implicitWidth, Math.min(72, expectedFolder));
        }

        function test_window_pixel_ratio() {
            failOnWarning(/Binding loop detected for property "sourceSize"/);
            const window = createTemporaryObject(iconWindow, fixture);
            verify(window);
            window.show();
            checkSamples(window, window.screen.devicePixelRatio);
            Ui.Theme.dark = true;
            tryCompare(window.fileIcon, "status", Image.Ready);
            checkSamples(window, window.screen.devicePixelRatio);
        }

        function test_icon_window_moves_between_different_dpi_screens() {
            const first = Qt.application.screens[0];
            const other = Qt.application.screens.find(screen => screen.devicePixelRatio !== first.devicePixelRatio);
            if (!other)
                skip("Requires two screens with different device pixel ratios");
            const window = createTemporaryObject(iconWindow, fixture, {screen: first});
            verify(window);
            window.show();
            for (const screen of [first, other, first]) {
                window.screen = screen;
                checkSamples(window, screen.devicePixelRatio);
            }
        }

        function cleanup() {
            Ui.Theme.dark = false;
            icon.source = "";
        }
    }
}
