import QtQuick
import QtTest
import "../ui" as Ui

Item {
    Image { id: icon }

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

        function cleanup() {
            Ui.Theme.dark = false;
            icon.source = "";
        }
    }
}
