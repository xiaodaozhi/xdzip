import QtQuick
import QtQuick.Controls
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    id: fixture
    width: 600; height: 400
    Rectangle { anchors.fill: parent; color: Ui.Theme.surface; z: -1 }
    Window { id: ownerWindow; visible: true; width: 900; height: 760 }
    Ui.OperationButton { id: primary; x: 20; y: 20; text: "创建压缩包"; primary: true }
    Ui.OperationSegmentedGroup {
        id: segments; x: 20; y: 80; width: 300
        objectName: "formats"
        options: [{text: "ZIP"}, {text: "TAR"}, {text: "TAR.GZ"}, {text: "7z"}]
    }
    Ui.InspectorPanel {
        id: inspector; x: 330; width: 260; height: 380
        detail: ({id: "1", name: "a.txt", size: "1", packed: "1", method: "Store"})
        selectionCount: 0; canExtract: true
        previewSelectionEntries: []
        sizeFormatter: value => value + " B"
        iconForFile: () => "qrc:/xdzip/assets/light/file-text.png"
    }
    QtObject {
        id: controller
        property var extractionIntent: ({session: "s", archive: "a.zip", all: true, archiveCount: 9, selectedCount: 2, samples: []})
        property var targetCheck: ({valid: true})
        property bool busy: false
        property bool inputActionsEnabled: true
        property string sessionId: "s"
        function validOutputTypes(text, includeOnly) { return !includeOnly || text.length > 0; }
        function targetMatches(path) { return true; }
        function checkTarget(path) {}
        function invalidateTarget() {}
        function chooseTarget(path) { return path; }
    }
    Ui.OperationWindow { id: positioningWindow; centerOnScreen: true; requestedHeight: 240 }
    Component {
        id: resultFileRow
        Ui.ResultFileRow { width: 440; height: implicitHeight }
    }
    Component {
        id: destinationField
        Ui.OperationDestinationField {
            x: 20; y: 220; width: 410; height: implicitHeight
            density: Ui.Theme.operationCreateDensity
            fieldAccessibleName: "Destination"
        }
    }
    Ui.ExtractWindow { id: extract; owner: ownerWindow; controller: controller }
    Ui.ConflictWindow {
        id: conflict; owner: ownerWindow
        task: ({id: "1", status: "waiting", promptId: "1", promptName: "a.txt", overwriteAllowed: true, existingBytes: "1", incomingBytes: "1"})
        sizeFormatter: value => value + " B"
    }
    TestCase {
        name: "OperationRevisions"; when: windowShown
        function test_result_path_depends_on_outcome() {
            const path = "docs/项目/report.txt";
            const output = Qt.platform.os === "windows" ? "docs\\项目\\report.txt" : path;
            const row = createTemporaryObject(resultFileRow, fixture, {entry: {name: path, status: "completed"}});
            const label = findChild(row, "resultFileName");
            compare(label.text, path);
            row.diskOutput = true;
            compare(label.text, output);
            compare(label.fullPath, output);
            row.entry = {name: path, status: "unfinished"};
            compare(label.text, path);
        }
        function test_correct_extraction() {
            const original = controller.extractionIntent;
            controller.extractionIntent = Object.assign({}, original, {revision: "2", target: "Work"});
            extract.configure("");
            const types = findChild(extract, "outputExcludedTypes");
            const ratio = findChild(extract, "extractHighRatio");
            types.text = "tmp";
            ratio.checked = true;
            extract.submittedTask = "10";
            extract.submittedRevision = "1";
            extract.close();
            extract.correct();
            verify(!extract.visible);
            extract.submittedRevision = "2";
            extract.correct();
            verify(extract.visible);
            compare(types.text, "tmp");
            compare(extract.submittedTask, "");
            verify(!ratio.checked);
            extract.close();
            controller.extractionIntent = original;
        }
        function test_overwrite_scope() {
            conflict.show();
            const check = findChild(conflict, "conflictApplyAll");
            const notice = findChild(conflict, "conflictNotice");
            const single = notice.text;
            check.click();
            compare(notice.text, qsTrId("conflict.overwriteAll"));
            verify(notice.text !== single);
            check.click();
            compare(notice.text, single);
            conflict.hide();
        }
        function test_long_conflict_path() {
            const previous = conflict.task;
            try {
                const path = "documents/".repeat(45) + "notes.txt";
                conflict.task = Object.assign({}, previous, {promptName: path});
                conflict.show();
                const label = findChild(conflict, "conflictPath");
                tryVerify(() => label.truncated);
                compare(label.lineCount, 1);
                compare(label.Accessible.name, path);
            } finally {
                conflict.hide();
                conflict.task = previous;
            }
        }
        function init() { Ui.Theme.dark = false; Ui.Theme.fontScale = 1; primary.enabled = true; segments.width = 300; }
        function cleanup() { positioningWindow.close(); positioningWindow.requestedHeight = 240; extract.close(); extract.shellMode = false; conflict.close(); Ui.Theme.fontScale = 1; }
        function test_visible_window_keeps_position_after_resize() {
            if (positioningWindow.waylandFrame) skip("The compositor places Wayland windows");
            const dialog = positioningWindow;
            dialog.present();
            tryVerify(() => dialog.visible && !dialog.centerPending);
            const centerX = dialog.x + dialog.width / 2;
            const centerY = dialog.y + dialog.height / 2;
            for (const next of [360, 240]) {
                dialog.x += 30;
                dialog.y += 20;
                const movedX = dialog.x;
                const movedY = dialog.y;
                dialog.present();
                compare(dialog.x, movedX);
                compare(dialog.y, movedY);
                dialog.requestedHeight = next;
                tryCompare(dialog, "height", next);
                compare(dialog.x, movedX);
                compare(dialog.y, movedY);
                dialog.requestCenter();
                tryVerify(() => !dialog.centerPending && Math.abs(dialog.x + dialog.width / 2 - centerX) <= 1
                    && Math.abs(dialog.y + dialog.height / 2 - centerY) <= 1);
            }
        }
        function test_extract_window_title_is_distinct_from_toolbar_action() {
            compare(extract.title, qsTrId("extract.windowTitle"));
            compare(extract.title, "解压文件");
            const heading=findChild(extract,"extractWindowHeading");
            verify(heading!==null); compare(heading.text,extract.title);
        }
        function test_destination_uses_native_separators_data() {
            return [
                {tag: "drive", path: "C:/用户/Downloads", joined: "C:/用户/Downloads/bundle", nativePath: "C:\\用户\\Downloads", nativeJoined: "C:\\用户\\Downloads\\bundle"},
                {tag: "unc", path: "//server/share/", joined: "//server/share/bundle", nativePath: "\\\\server\\share\\", nativeJoined: "\\\\server\\share\\bundle"}
            ];
        }
        function test_destination_uses_native_separators(data) {
            const originalIntent = controller.extractionIntent;
            const windows = Qt.platform.os === "windows";
            const base = windows ? data.nativePath : data.path;
            try {
                controller.extractionIntent = Object.assign({}, originalIntent, {target: data.path, folder: "bundle"});
                extract.configure();
                const field = findChild(extract, "extractTarget");
                const sameFolder = findChild(extract, "extractSameFolder");
                verify(field && sameFolder);
                compare(field.text, base);
                compare(field.previewText, windows ? data.nativeJoined : data.joined);
                field.text = data.path;
                field.editingFinished();
                compare(field.text, base);
                sameFolder.checked = false;
                compare(field.previewText, base);
            } finally {
                controller.extractionIntent = originalIntent;
            }
        }
        function test_destination_text_keeps_vertical_position_data() {
            return [{tag: "100", scale: 1}, {tag: "125", scale: 1.25}, {tag: "150", scale: 1.5}];
        }
        function test_destination_text_keeps_vertical_position(data) {
            fixture.Window.window.requestActivate();
            tryCompare(fixture.Window.window, "active", true);
            Ui.Theme.fontScale = data.scale;
            const destination = createTemporaryObject(destinationField, fixture);
            verify(destination);
            destination.setPath("C:/资料/Downloads/gy");
            const field = destination.input;
            fixture.forceActiveFocus();
            tryCompare(field, "activeFocus", false);
            verify(!field.showPreview);
            verify(waitForRendering(field));
            function textGeometry() {
                const first = field.positionToRectangle(0);
                const last = field.positionToRectangle(field.length);
                return {
                    first: field.mapToItem(fixture, first.x, first.y),
                    last: field.mapToItem(fixture, last.x, last.y),
                    baseline: field.mapToItem(fixture, 0, field.baselineOffset).y
                };
            }
            // The short path uses the same TextField to draw the text in every
            // focus state. Check its text positions in scene coordinates.
            const preview = textGeometry();
            verify(preview.last.x > preview.first.x);
            mouseClick(field, field.width / 2, field.height / 2);
            tryCompare(field, "activeFocus", true);
            field.cursorPosition = field.length;
            verify(waitForRendering(field));
            compare(textGeometry(), preview);

            fixture.forceActiveFocus();
            tryCompare(field, "activeFocus", false);
            verify(waitForRendering(field));
            compare(textGeometry(), preview);

            destination.previewText = field.text + "/resolved";
            tryCompare(field, "showPreview", true);
            destination.previewText = field.text;
            tryCompare(field, "showPreview", false);
            destination.setPath("C:/" + "long-directory/".repeat(20) + "leaf");
            destination.previewText = field.text;
            tryCompare(field, "showPreview", true);
        }
        function test_primary_states_data() { return [{tag: "light", dark: false}, {tag: "dark", dark: true}]; }
        function test_primary_states(data) {
            // A preceding dialog can leave the offscreen keyboard on its owner.
            fixture.Window.window.requestActivate();
            tryCompare(fixture.Window.window, "active", true);
            Ui.Theme.dark = data.dark;
            const bg = primary.background;
            mouseMove(fixture, 590, 390);
            compare(bg.color, Ui.Theme.accent);
            mouseMove(primary, primary.width / 2, primary.height / 2);
            compare(bg.color, Ui.Theme.accentHover);
            mousePress(primary, primary.width / 2, primary.height / 2);
            compare(bg.color, Ui.Theme.accentPressed);
            mouseRelease(primary, primary.width / 2, primary.height / 2);
            const normalBorder = bg.border.color;
            const normalWidth = bg.border.width;
            primary.forceActiveFocus();
            tryCompare(primary, "activeFocus", true);
            compare(bg.border.color, normalBorder);
            compare(bg.border.width, normalWidth);
            keyPress(Qt.Key_Space);
            compare(bg.color, Ui.Theme.accentPressed);
            keyRelease(Qt.Key_Space);
            primary.enabled = false;
            compare(bg.color, Ui.Theme.accentDisabled);
            compare(primary.contentItem.color, Ui.Theme.accentDisabledText);
            verify(TestFixture.screenshotReady(fixture));
            grabImage(fixture).save("operation-controls-" + data.tag + ".png");
        }
        function test_segment_painted_corners_data() {
            const rows = [];
            for (const dark of [false, true])
                for (const index of [0, segments.options.length - 1])
                    for (const state of ["normal", "hover", "pressed"])
                        rows.push({tag: (dark ? "dark" : "light") + "-" + index + "-" + state, index: index, dark: dark, state: state});
            return rows;
        }
        function test_segment_painted_corners(data) {
            Ui.Theme.dark = data.dark;
            segments.width = 200;
            segments.currentIndex = data.index;
            mouseMove(fixture, 590, 390);
            const button = findChild(segments, "formats-" + data.index);
            if (data.state !== "normal") mouseMove(button, button.width / 2, button.height / 2);
            if (data.state === "pressed") mousePress(button, button.width / 2, button.height / 2);
            const bg = findChild(segments, "formats-" + data.index + "Background");
            verify(waitForRendering(bg));
            const image = grabImage(fixture);
            if (data.state === "pressed") mouseRelease(button, button.width / 2, button.height / 2);
            const origin = bg.mapToItem(fixture, 0, 0);
            // QtTest grabs physical pixels but crops to the item logical bounds.
            // Keep the fixture region inside that crop at DPR 1 and 2.
            const ratio = Screen.devicePixelRatio;
            const edgeX = Math.round((origin.x + (data.index === 0 ? 0 : bg.width)) * ratio);
            const seamX = Math.round((origin.x + (data.index === 0 ? bg.width : 0)) * ratio) - (data.index === 0 ? 1 : 0);
            const top = Math.round(origin.y * ratio);
            const read = (x, y) => data.dark ? image.blue(x, y) : image.red(x, y);
            const fillColor = data.state === "pressed" ? Ui.Theme.accentPressed : data.state === "hover" ? Ui.Theme.accentHover : Ui.Theme.accent;
            const fill = Math.round((data.dark ? fillColor.b : fillColor.r) * 255);
            const backdrop = Math.round((data.dark ? Ui.Theme.operationCard.b : Ui.Theme.operationCard.r) * 255);
            let blended = 0;
            for (let y = 0; y < Math.ceil(4 * ratio); ++y) {
                for (let dx = 0; dx < Math.ceil(4 * ratio); ++dx) {
                    const x = data.index === 0 ? edgeX + dx : edgeX - dx - 1;
                    const value = read(x, top + y);
                    if (value > Math.min(fill, backdrop) + 12 && value < Math.max(fill, backdrop) - 12) ++blended;
                }
            }
            verify(blended > 0, "Outer corner must blend the selected fill into the track");
            verify(Math.abs(read(seamX, top) - fill) <= 1, "Inner seam must stay square");
            verify(TestFixture.screenshotReady(fixture));
            image.save("segment-corner-" + data.tag + ".png");
        }
        function test_empty_inspector_and_extract_states() {
            inspector.selectionCount = 0;
            const action = findChild(inspector, "inspectorExtract");
            verify(!action.visible);
            inspector.selectionCount = 1;
            verify(action.visible);
            mouseMove(action, action.width / 2, action.height / 2);
            compare(action.background.color, Ui.Theme.controlHover);
            mousePress(action, action.width / 2, action.height / 2);
            compare(action.background.color, Ui.Theme.controlPressed);
            mouseRelease(action, action.width / 2, action.height / 2);
        }
        function test_result_status_glyph_alignment_data() {
            const rows = [];
            for (const scale of [1, 1.25, 1.5]) {
                rows.push({tag: "zh-default-" + scale, scale, text: "", multiline: false});
                rows.push({tag: "zh-" + scale, scale, text: "已完成", multiline: false});
                rows.push({tag: "en-" + scale, scale, text: "Completed", multiline: false});
                rows.push({tag: "wrapped-" + scale, scale, text: "The target file could not be written.", multiline: true});
            }
            return rows;
        }
        function test_result_status_glyph_alignment(data) {
            Ui.Theme.fontScale = data.scale;
            const row = createTemporaryObject(resultFileRow, fixture, {entry: {
                name: "entry.txt",
                status: data.multiline ? "unfinished" : "completed",
                statusLabel: data.text
            }});
            verify(row && waitForRendering(row));
            const icon = findChild(row, "resultFileStatusIcon");
            const label = findChild(row, "resultFileStatusLabel");
            verify(icon && label);
            compare(label.text, data.text || "已完成");
            compare(label.lineCount > 1, data.multiline);
            const bounds = UiFonts.visualTextBounds(label.text, label.font, label.width, data.multiline);
            verify(bounds.height > 0);
            const glyphCenter = label.mapToItem(row, 0, bounds.y + bounds.height / 2).y;
            const iconCenter = icon.mapToItem(row, 0, icon.height / 2).y;
            verify(Math.abs(glyphCenter - iconCenter) <= 0.5, "Status glyph center: " + glyphCenter + ", icon center: " + iconCenter);
        }
        function test_preview_recovery_data() {
            return test_preview_loading_message_stays_in_place_data();
        }
        function test_preview_recovery(data) {
            const original = inspector.detail;
            const language = AppSettings.language;
            const setLanguage = lang => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, lang, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                inspector.selectionCount = 1;
                inspector.previewActive = true;
                inspector.canPreview = true;
                const card = findChild(inspector, "previewContent");
                const button = findChild(card, "contentPreviewRecovery");
                const status = findChild(card, "contentPreviewStatus");
                for (const dark of [false, true]) {
                    Ui.Theme.dark = dark;
                    inspector.detail = Object.assign({}, original, {canView: true});
                    tryCompare(button, "visible", true);
                    compare(status.text, qsTrId("preview.unsupported"));
                    compare(button.actionKind, "view");
                    inspector.detail = Object.assign({}, original, {canView: false});
                    compare(button.actionKind, "extract");
                    inspector.detail = Object.assign({}, original, {previewSupported: true});
                    inspector.preview = {state: "password"};
                    compare(button.visible, false);
                    compare(status.text, qsTrId("preview.passwordDescription"));
                    inspector.preview = {state: "cancelled"};
                    compare(button.actionKind, "retry");
                    inspector.preview = {state: "error", message: qsTrId("preview.damaged")};
                    compare(button.actionKind, "extract");
                    verify(waitForRendering(button));
                    verify(button.mapToItem(card, 0, button.height).y <= card.height);
                    verify(status.mapToItem(card, 0, 0).y >= 0);
                    inspector.preview = {};
                }
            } finally {
                inspector.detail = original;
                inspector.selectionCount = 0;
                inspector.previewActive = false;
                inspector.canPreview = false;
                inspector.preview = {};
                Ui.Theme.dark = false;
                verify(setLanguage(language));
            }
        }
        function test_preview_loading_message_stays_in_place_data() {
            const cases = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    cases.push({tag: language + "-" + scale, language, scale});
            return cases;
        }
        function test_preview_loading_message_stays_in_place(data) {
            const detail = inspector.detail;
            const originalLanguage = AppSettings.language;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                inspector.detail = Object.assign({}, detail, {previewSupported: true});
                inspector.selectionCount = 1;
                inspector.previewActive = true;
                const card = findChild(inspector, "previewContent");
                const status = findChild(card, "contentPreviewStatus");
                const cancel = findChild(card, "contentPreviewCancel");
                compare(status.text, qsTrId("preview.loading"));
                verify(waitForRendering(status));
                const initial = status.mapToItem(card, 0, 0);
                const spinner = findChild(card, "contentPreviewSpinner");
                const spinnerWasRunning = spinner && spinner.visible && spinner.item && spinner.item.running;
                verify(!cancel.visible);

                inspector.preview = {state: "loading"};
                verify(waitForRendering(status));
                compare(status.mapToItem(card, 0, 0), initial);
                verify(spinnerWasRunning);
                verify(cancel.visible);

                inspector.preview = {state: "cancelled"};
                compare(status.text, qsTrId("preview.cancelled"));
                verify(!spinner.visible && !cancel.visible);
                compare(spinner.item, null);
            } finally {
                inspector.detail = detail;
                inspector.selectionCount = 0;
                inspector.previewActive = false;
                inspector.preview = {};
                verify(setLanguage(originalLanguage));
            }
        }
        function test_text_preview_uses_editor_font_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale}));
        }

        function test_text_preview_uses_editor_font(data) {
            const detail = inspector.detail;
            const preview = inspector.preview;
            const count = inspector.selectionCount;
            const scale = Ui.Theme.fontScale;
            try {
                Ui.Theme.fontScale = data.scale;
                inspector.detail = Object.assign({}, detail, {previewSupported: true});
                inspector.selectionCount = 1;
                const text = findChild(inspector, "contentPreviewText");
                const mixed = "iiWW 0123 <b>中文</b>，".repeat(9);
                inspector.preview = {state: "text", text: mixed};
                tryVerify(() => text.visible && text.lineCount > 1);
                compare(text.font.family, "Xdzip Editor Mono");
                compare(text.font.pixelSize, Math.round(Ui.Theme.mainPropertySize));
                const narrow = text.positionToRectangle(1).x - text.positionToRectangle(0).x;
                const wide = text.positionToRectangle(3).x - text.positionToRectangle(2).x;
                verify(narrow > 0 && Math.abs(narrow - wide) <= 0.5);
                verify(text.readOnly);
                text.selectAll();
                compare(text.selectedText, mixed);

                const columns = Math.floor(text.width / narrow);
                const prefix = "aa ".repeat(Math.floor(columns / 6));
                const word = "W".repeat(Math.floor(columns * 0.75));
                inspector.preview = {state: "text", text: prefix + word};
                tryCompare(text, "lineCount", 2);
                const firstLine = text.positionToRectangle(0).y;
                compare(text.positionToRectangle(prefix.length).y, firstLine);
                verify(text.positionToRectangle(prefix.length + word.length - 1).y > firstLine);

                inspector.preview = {state: "loading"};
                compare(text.text, "");
                inspector.preview = {state: "text", text: "é|第二个文件|ASCII"};
                compare(text.font.family, "Xdzip Editor Mono");
                text.selectAll();
                compare(text.selectedText, inspector.preview.text);
            } finally {
                inspector.detail = detail;
                inspector.preview = preview;
                inspector.selectionCount = count;
                Ui.Theme.fontScale = scale;
            }
        }

        function test_inspector_single_line_summary_height_data() {
            const rows = [];
            for (const language of ["zh-CN", "en-US"])
                for (const scale of [1, 1.25, 1.5])
                    rows.push({tag: language + "-" + scale, language, scale});
            return rows;
        }
        function test_inspector_single_line_summary_height(data) {
            const originalDetail = inspector.detail;
            const originalLanguage = AppSettings.language;
            const setLanguage = language => AppSettings.applyDetails(
                AppSettings.savedTheme, AppSettings.savedTextScale, language, AppSettings.savedDensity,
                AppSettings.recentEnabled, AppSettings.trayEnabled, AppSettings.openMode);
            try {
                verify(setLanguage(data.language));
                Ui.Theme.fontScale = data.scale;
                inspector.selectionCount = 0;
                inspector.detail = {};
                const title = findChild(inspector, "inspectorDetailTitle");
                const type = findChild(inspector, "inspectorDetailType");
                const divider = findChild(inspector, "inspectorDetailsDivider");
                verify(title && type && divider && waitForRendering(inspector));
                const geometry = () => [title.y, title.height, type.y, type.height, divider.y];
                compare(title.lineCount, 1);
                compare(type.lineCount, 1);
                const empty = geometry();

                inspector.selectionCount = 1;
                inspector.detail = {id: "1", name: "agents", directory: true,
                                    type: data.language === "zh-CN" ? "文件夹" : "Folder"};
                verify(waitForRendering(inspector));
                compare(title.lineCount, 1);
                compare(type.lineCount, 1);
                compare(geometry(), empty);

                inspector.detail = Object.assign({}, inspector.detail, {name: "目录 agents ".repeat(6)});
                tryVerify(() => title.lineCount > 1 && title.height > empty[1] && divider.y > empty[4]);

                inspector.standalone = true;
                tryVerify(() => title.lineCount === 1 && title.truncated);
                compare(title.Accessible.name, inspector.detail.name);
                compare(title.elide, Text.ElideMiddle);
                tryCompare(divider, "y", empty[4]);
            } finally {
                inspector.standalone = false;
                inspector.detail = originalDetail;
                inspector.selectionCount = 0;
                verify(setLanguage(originalLanguage));
            }
        }
        function test_inspector_optional_properties_data() {
            return [{tag: "normal", scale: 1}, {tag: "large", scale: 1.25}, {tag: "larger", scale: 1.5}];
        }
        function test_inspector_optional_properties(data) {
            Ui.Theme.fontScale = data.scale;
            inspector.selectionCount = 1;
            inspector.detail = {id: "1", name: "a.txt", method: "Store", encryptionMethod: "AES-256", crc: "00000000", attributes: "D___", comment: "hello"};
            for (let i = 0; i < 4; ++i) {
                const value = findChild(inspector, "inspectorPropertyValue" + (i + 4));
                verify(value !== null);
                compare(value.text, ["AES-256", "00000000", "D___", "hello"][i]);
            }
            inspector.detail = {id: "2", name: "b.txt", method: "Store"};
            for (let i = 4; i < 8; ++i)
                compare(findChild(inspector, "inspectorPropertyValue" + i).text, "");
            inspector.selectionCount = 0;
        }
        function test_shell_extract_layout_data() {
            return [{tag: "normal", scale: 1}, {tag: "large", scale: 1.25}, {tag: "larger", scale: 1.5}];
        }
        function test_shell_extract_layout(data) {
            Ui.Theme.fontScale = data.scale;
            extract.shellMode = true;
            extract.configure();
            extract.present();
            tryCompare(extract, "visible", true);
            verify(waitForRendering(extract.contentItem));
            const layout = findChild(extract, "extractShellLayout");
            const policy = findChild(extract, "extractConflictPolicy");
            verify(layout && policy);
            compare(policy.currentIndex, 2);
            compare(layout.density, policy.density);
            compare(layout.font.pixelSize, policy.font.pixelSize);
            compare(layout.height, policy.height);
            layout.popup.open();
            tryCompare(layout.popup, "opened", true);
            const options = layout.popup.contentItem;
            tryCompare(options, "count", 3);
            for (let i = 0; i < options.count; ++i) {
                options.positionViewAtIndex(i, ListView.Contain);
                tryVerify(() => options.itemAtIndex(i) !== null, 5000, "Missing option " + i);
                const option = options.itemAtIndex(i);
                compare(option.objectName, "extractShellLayoutOption-" + i);
                const label = findChild(option, option.objectName + "Label");
                verify(label !== null);
                compare(label.font.pixelSize, layout.font.pixelSize);
            }
            layout.popup.close();
            const scroll = findChild(extract, "extractScrollView");
            const lastControl = findChild(extract, "extractHighRatio");
            tryCompare(extract, "height", extract.requestedHeight);
            const gap = scroll.height - lastControl.mapToItem(scroll, 0, lastControl.height).y;
            verify(gap <= extract.unit(20) + 1, "Unexpected space between the last control and footer: " + gap);

            extract.shellMode = false;
        }
        function test_extraction_levels_data() {
            return [1, 1.25, 1.5].map(scale => ({tag: String(scale), scale}));
        }
        function test_extraction_levels(data) {
            const language = AppSettings.language;
            const previousScale = Ui.Theme.fontScale;
            const layout = findChild(extract, "outputLayout");
            const levels = findChild(extract, "outputLevels");
            const previousIndex = layout.currentIndex;
            function changeLanguage(value) {
                verify(AppSettings.applyDetails(AppSettings.savedTheme, AppSettings.savedTextScale,
                    value, AppSettings.savedDensity, AppSettings.recentEnabled,
                    AppSettings.trayEnabled, AppSettings.openMode));
            }
            function baseline(item) {
                return item.mapToItem(extract.contentItem, 0, item.baselineOffset).y;
            }
            try {
                changeLanguage("en-US");
                Ui.Theme.fontScale = data.scale;
                extract.configure();
                layout.currentIndex = 1;
                tryVerify(() => levels.visible && levels.width > 0);
                // Wait for both the newly visible field and its deferred text padding.
                waitForPolish(layout.parent);
                verify(waitForRendering(extract.contentItem));
                wait(0);
                compare(layout.height, levels.height);
                compare(layout.contentItem.font.pixelSize, levels.font.pixelSize);
                // Each editor rounds its padding independently after measuring its own font.
                tryVerify(() => Math.abs(baseline(layout.contentItem) - baseline(levels)) <= 1, 500);
                const label = findChild(extract, "extractAllScopeLabel");
                const count = findChild(extract, "extractAllScopeCount");
                const icon = findChild(extract, "extractAllScopeIndicator");
                const ink = UiFonts.visualTextBounds(label.text[0], label.font, label.width, false);
                const center = label.mapToItem(icon, 0, ink.y + ink.height / 2).y;
                verify(Math.abs(center - icon.height / 2) <= 0.5);
                verify(Math.abs(baseline(label) - baseline(count)) <= 0.5);
            } finally {
                layout.currentIndex = previousIndex;
                changeLanguage(language);
                Ui.Theme.fontScale = previousScale;
            }
        }
        function test_scope_counts() {
            extract.present();
            const scope = findChild(extract, "extractAllScope");
            compare(scope.text, "全部内容");
            compare(findChild(extract, "extractAllScopeCount").text, "9 条记录");
            compare(findChild(extract, "extractSelectedScopeCount").text, "2 项");
        }
        function test_scope_bottom_inset_data() {
            return [
                {tag: "all_only", scale: 1, selected: false},
                {tag: "both_options", scale: 1.25, selected: true},
                {tag: "selected_samples", scale: 1.5, selected: true, showSamples: true}
            ];
        }
        function test_scope_bottom_inset(data) {
            Ui.Theme.fontScale = data.scale;
            const originalIntent = controller.extractionIntent;
            controller.extractionIntent = Object.assign({}, originalIntent, {
                all: !data.showSamples,
                selectedCount: data.selected ? 2 : 0,
                samples: [{name: "test.txt", directory: false}]
            });
            try {
                extract.configure();
                const card = findChild(extract, "extractScopeCard");
                const lastOption = findChild(extract, "extractAllScope");
                const selectedOption = findChild(extract, "extractSelectedScope");
                verify(card && lastOption && selectedOption);
                const policy = findChild(extract, "extractConflictPolicy");
                for (const name of ["extractAllScopeLabel", "extractAllScopeCount"])
                    compare(findChild(extract, name).font.pixelSize, policy.font.pixelSize, name);
                compare(selectedOption.visible, data.selected);
                compare(extract.allFiles, !data.showSamples);
                tryVerify(() => {
                    const gap = card.height - lastOption.mapToItem(card, 0, lastOption.height).y;
                    return Math.abs(gap - 5.6) <= 1;
                }, 1000, "The last option should end about 5.6 logical pixels above the card bottom");
            } finally {
                controller.extractionIntent = originalIntent;
                extract.allFiles = true;
            }
        }
        function test_conflict_normal_density() {
            conflict.presentPrompt(true); waitForRendering(conflict.contentItem);
            const client = findChild(conflict, "operationClientArea");
            compare(client.width, 491);
            verify(client.height <= Math.min(560, Screen.desktopAvailableHeight - 80));
            const rename = findChild(conflict, "conflictRename");
            compare(rename.contentItem.font.pixelSize, 13);
            compare(rename.background.radius, 5);
            const notice = findChild(conflict, "conflictNotice");
            const applyAll = findChild(conflict, "conflictApplyAll");
            compare(notice.labelItem.font.pixelSize, 12);
            compare(notice.parent, applyAll.parent);
            verify(notice.y >= applyAll.y + applyAll.height);
            verify(TestFixture.screenshotReady(conflict.contentItem));
            grabImage(conflict.contentItem).save("conflict-normal-density.png");
            Ui.Theme.fontScale = 2;
            waitForRendering(conflict.contentItem);
            verify(client.height <= Math.min(560, Screen.desktopAvailableHeight - 80));
            const p = rename.mapToItem(client, 0, rename.height);
            verify(p.y <= client.height + 1);
        }
    }
}
