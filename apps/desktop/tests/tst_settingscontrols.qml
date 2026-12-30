import QtQuick
import QtTest
import Xdzip.Settings 1.0
import "../ui" as Ui

Item {
    id: surface
    width: 640; height: 620
    Ui.OperationSelect {
        id: select
        objectName: "settingsSelectRegression"
        x: 460; y: 40; width: 100
        model: ["标准", "English (US)"]
    }
    Ui.OperationFooter {
        id: footer
        width: 612
        anchors.bottom: parent.bottom
        Ui.OperationFooterButton { id: defaults; text: "恢复默认" }
        Ui.OperationFooterButton { id: cancel; text: "取消" }
        Ui.OperationFooterButton { id: done; text: "完成" }
    }
    Component { id: settingsComponent; Ui.SettingsWindow { owner: null } }
    Component { id: selectionCheckComponent; Ui.SelectionCheck { checkState: Qt.PartiallyChecked } }
    Component { id: fieldComponent; Ui.OperationField { width: 240; text: "abcdef" } }
    Component { id: editableComponent; Ui.OperationSelect { width: 240; editable: true; model: ["abcdef"]; editText: "abcdef" } }
    Component {
        id: toolbarComponent
        Ui.ArchiveToolbar { width: 640; canOpen: true; canSearch: true; canInspect: false; hasSelection: false }
    }
    TestCase {
        name: "SettingsControls"
        when: windowShown
        function cleanup() { select.popup.close(); Ui.Theme.fontScale = 1; Ui.Theme.dark = false; select.model = ["标准", "English (US)"]; }
        function test_partial_selection_mark_is_centered() {
            const check = createTemporaryObject(selectionCheckComponent, surface);
            verify(check !== null);
            const box = check.indicator;
            const mark = findChild(box, "partialSelectionMark");
            verify(mark !== null && mark.visible);
            const center = mark.mapToItem(box, mark.width / 2, mark.height / 2);
            verify(Math.abs(center.x - box.width / 2) < 0.001,
                   "The mixed mark's horizontal center is " + (center.x - box.width / 2) + " logical units off");
            verify(Math.abs(center.y - box.height / 2) < 0.001,
                   "The mixed mark's vertical center is " + (center.y - box.height / 2) + " logical units off");
        }
        function test_shared_checkboxes_data() {
            const rows = [];
            for (const dark of [false, true])
                for (const scale of [1, 1.25, 1.5])
                    rows.push({tag: dark + "-" + scale, dark, scale});
            return rows;
        }
        function test_shared_checkboxes(data) {
            const settings = createTemporaryObject(settingsComponent, surface);
            verify(settings !== null);
            compare(AppSettings.language, "zh-CN", "The component fixture selects its language explicitly");
            Ui.Theme.dark = data.dark;
            Ui.Theme.fontScale = data.scale;
            settings.show();
            verify(waitForRendering(settings.contentItem));
            for (const name of ["Tray", "Recent"]) {
                settings.currentTab = name === "Tray" ? 1 : 2;
                tryVerify(() => findChild(settings.contentItem, "settings" + name) !== null);
                const control = findChild(settings.contentItem, "settings" + name);
                const before = control.value;
                verify(control.Accessible.name.length > 0);
                control.requestToggle();
                compare(AppSettings.error, "", name + " change failed");
                tryCompare(control, "value", !before);
                compare(TestFixture.storedBoolean(name), !before, name + " persisted change");
                compare(control.checked, !before);
                control.requestToggle();
                compare(AppSettings.error, "", name + " restore failed");
                tryCompare(control, "value", before);
                compare(TestFixture.storedBoolean(name), before, name + " persisted restore");
                compare(control.checked, before);
            }
            settings.close();
        }
        function test_settings_select_heights_data() {
            const rows = [];
            for (const dark of [false, true])
                for (const scale of [1, 1.25, 1.5])
                    rows.push({tag: dark + "-" + scale, dark, scale});
            return rows;
        }
        function test_settings_select_heights(data) {
            Ui.Theme.dark = data.dark;
            Ui.Theme.fontScale = data.scale;
            const settings = createTemporaryObject(settingsComponent, surface);
            verify(settings !== null);
            settings.show();
            verify(waitForRendering(settings.contentItem));
            const names = ["settingsDensity", "settingsTextScale", "settingsLanguage", "settingsOpenMode"];
            let firstHeight = 0;
            for (const name of names) {
                settings.currentTab = name === "settingsLanguage" || name === "settingsOpenMode" ? 1 : 0;
                tryVerify(() => findChild(settings.contentItem, name) !== null);
                const control = findChild(settings.contentItem, name);
                tryVerify(() => control.font.pixelSize === Math.round(Ui.Theme.settingsBodySize * data.scale));
                tryVerify(() => Math.abs(control.height - control.implicitHeight) < 1);
                if (!firstHeight) firstHeight = control.height;
                tryVerify(() => Math.abs(control.height - firstHeight) < 1);
                verify(control.contentItem.implicitHeight <= control.height, name + " text fits");
                verify(control.indicator.y >= 0 && control.indicator.y + control.indicator.height <= control.height,
                       name + " indicator fits");
            }
            settings.close();
        }
        function test_shell_menu_selection_survives_changes() {
            const settings = createTemporaryObject(settingsComponent, surface);
            verify(settings !== null);
            verify(AppSettings.setShellItems([]));
            settings.configureTab(1);
            tryVerify(() => findChild(settings.contentItem, "settingsShellMenu") !== null);
            const menu = findChild(settings.contentItem, "settingsShellMenu");
            // QuickTest runs without the platform shell integration service.
            menu.visible = true;
            const selector = findChild(menu, "settingsShellAction");
            const up = findChild(menu, "settingsShellUp");
            const down = findChild(menu, "settingsShellDown");
            const toggle = findChild(menu, "settingsShellToggle");
            const reset = findChild(menu, "settingsShellReset");
            verify(selector && up && down && toggle && reset);

            const action = "7z";
            selector.activateOption(AppSettings.shellItems.findIndex(row => row.action === action));
            const steps = [
                {button: up, index: 0, shown: true},
                {button: down, index: 1, shown: true},
                {button: toggle, index: AppSettings.shellItems.length - 1, shown: false},
                {button: toggle, index: AppSettings.shellItems.length - 1, shown: true}
            ];
            for (const step of steps) {
                verify(step.button.enabled);
                step.button.click();
                const row = AppSettings.shellItems[step.index];
                compare(row.action, action);
                compare(row.shown, step.shown);
                tryCompare(selector, "currentIndex", step.index);
                compare(selector.displayText, (row.shown ? (step.index + 1) + ". " : "") + row.title);
                selector.popup.open();
                const checked = selector.popup.contentItem.itemAtIndex(step.index);
                verify(checked && checked.checked);
                selector.popup.close();
            }
            reset.click();
            compare(AppSettings.shellMenu, "");
            tryCompare(selector, "currentIndex", 0);
            settings.close();
        }
        function test_select_first_viewport_contains_selected_row() {
            select.model = Array.from({length: 48}, (_, index) => "Option " + index);
            select.currentIndex = 42;
            for (let opening = 0; opening < 2; ++opening) {
                select.popup.open();
                const choices = select.popup.contentItem;
                compare(choices.count, select.count);
                const selected = choices.itemAtIndex(select.currentIndex);
                verify(selected !== null);
                verify(selected.y >= choices.contentY);
                verify(selected.y + selected.height <= choices.contentY + choices.height);
                select.popup.close();
                tryCompare(select.popup, "visible", false);
                compare(choices.count, 0);
            }
        }
        function test_input_selection_colors_data() {
            return [{tag:"light",dark:false}, {tag:"dark",dark:true}];
        }
        function test_input_selection_colors(data) {
            Ui.Theme.dark = data.dark;
            const field = createTemporaryObject(fieldComponent, surface, {x: 10, y: 100});
            const combo = createTemporaryObject(editableComponent, surface, {x: 10, y: 150});
            // Keep the search field inside the captured physical-pixel region at DPR 2.
            const toolbar = createTemporaryObject(toolbarComponent, surface, {x: -300, y: 200});
            verify(field && combo && toolbar);
            const editor = combo.contentItem;
            const search = findChild(toolbar, "archiveSearch");
            verify(editor && search);
            search.text = "abcdef";
            for (const input of [field, editor, search]) {
                input.forceActiveFocus();
                input.select(1, 4);
                compare(input.selectedText, "bcd");
                compare(input.selectedTextColor.toString(), Ui.Theme.accentText.toString());
                compare(input.selectionColor.toString(), Ui.Theme.accent.toString());
                verify(input.selectByMouse);
                const start = input.positionToRectangle(1);
                const end = input.positionToRectangle(4);
                const inset = input.leftPadding || 0;
                mousePress(input, start.x + inset + 1, input.height / 2, Qt.LeftButton);
                mouseMove(input, end.x + inset + 1, input.height / 2, 20);
                mouseRelease(input, end.x + inset + 1, input.height / 2, Qt.LeftButton);
                verify(input.selectedText.length > 0, "Pointer drag selects text: " + input.objectName +
                       " start=" + start.x + " end=" + end.x + " width=" + input.width);
                keyClick(Qt.Key_A, Qt.ControlModifier);
                compare(input.selectedText, "abcdef");
                // QtTest captures physical pixels but clips to the logical item bounds.
                // Grab the shared fixture and convert the input rectangle at its real DPR.
                verify(waitForRendering(surface));
                const image = grabImage(surface);
                const origin = input.mapToItem(surface, 0, 0);
                const pixelScale = Screen.devicePixelRatio;
                const left = Math.max(1, Math.floor((origin.x + input.positionToRectangle(0).x + inset) * pixelScale));
                const right = Math.min(image.width - 2, Math.ceil((origin.x + input.positionToRectangle(6).x + inset) * pixelScale));
                const top = Math.max(0, Math.floor(origin.y * pixelScale));
                const bottom = Math.min(image.height - 1, Math.ceil((origin.y + input.height) * pixelScale));
                const accent = Ui.Theme.accent;
                function isAccent(x, y) {
                    return Math.abs(image.red(x, y) - Math.round(accent.r * 255)) < 5 &&
                           Math.abs(image.green(x, y) - Math.round(accent.g * 255)) < 5 &&
                           Math.abs(image.blue(x, y) - Math.round(accent.b * 255)) < 5;
                }
                let backgroundPixels = 0;
                let whiteGlyphPixels = 0;
                for (let y = top; y <= bottom; ++y) {
                    for (let x = left; x <= right; ++x) {
                        if (isAccent(x, y)) ++backgroundPixels;
                        if (image.red(x, y) > 185 && image.green(x, y) > 185 && image.blue(x, y) > 185 &&
                            (isAccent(x - 1, y) || isAccent(x + 1, y))) ++whiteGlyphPixels;
                    }
                }
                verify(backgroundPixels > 10, "Selected background was painted: " + input.objectName +
                       " left=" + left + " right=" + right + " size=" + image.width + "x" + image.height +
                       " inset=" + inset + " selected=" + input.selectedText);
                verify(whiteGlyphPixels > 0, "Selected white text was painted: " + input.objectName);
                keyClick(Qt.Key_X);
                compare(input.text, "x");
            }
            field.text = "abcdef";
            field.echoMode = TextInput.Password;
            field.selectAll();
            compare(field.text, "abcdef");
            field.echoMode = TextInput.Normal;
            compare(field.text, "abcdef");
        }
        function test_dropdown_data() { return [{tag:"100",scale:1},{tag:"125",scale:1.25},{tag:"150",scale:1.5},{tag:"legacy200",scale:2}]; }
        function test_dropdown(data) {
            Ui.Theme.fontScale = data.scale;
            select.popup.open();
            tryCompare(select.popup.contentItem, "count", 2);
            waitForRendering(select.popup.contentItem);
            verify(select.popup.width >= select.width);
            verify(select.popup.width <= Ui.Theme.selectPopupMaxWidth);
            verify(Math.abs(select.popup.x + select.popup.width - select.width) <= 1);
            // ListView count can update before its asynchronous delegates exist.
            tryVerify(() => findChild(select.popup.contentItem, "settingsSelectRegressionOption-1") !== null);
            const option = findChild(select.popup.contentItem, "settingsSelectRegressionOption-1");
            verify(option !== null);
            const label = findChild(option, option.objectName + "Label");
            verify(label !== null);
            verify(!label.truncated, "Full language option fits beside the check column");
            const y = done.mapToItem(surface, 0, 0).y;
            verify(Math.abs(defaults.mapToItem(surface,0,0).y-y) <= 1);
            verify(Math.abs(cancel.mapToItem(surface,0,0).y-y) <= 1);
            verify(done.mapToItem(surface,done.width,0).x <= footer.width);
        }
        function test_long_option_is_bounded() {
            select.model = ["x".repeat(300)];
            select.popup.open();
            tryCompare(select.popup.contentItem, "count", 1);
            tryCompare(select.popup, "width", Ui.Theme.selectPopupMaxWidth);
        }
    }
}
