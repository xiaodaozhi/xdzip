# Verification and evidence management

English | [简体中文](../zh-CN/qa/README.md)

These guides help developers choose appropriate checks, prepare test samples, and understand what the results establish.

- [Product acceptance requirements](acceptance.md)
- [Samples and fixtures](fixtures.md)
- [Runtime tests through the real worker](runtime-worker-tests.md)
- [On-demand desktop verification](private-test-manual.md)
- [Release review process](release-review.md)
- [CI policy](../engineering/ci-policy.md)
- [Deployment dependencies and SBOM contract](../../docs/engineering/deployment-audit.md)

<a id="验收范围证据和收口"></a>

## Acceptance scope, evidence and closure

At the start, determine the minimum sufficient checks, pass criteria and platforms that verify actual behavior based on explicit user delivery requirements, mandatory applicable specifications and the risks of this change. Reuse existing evidence applicable to the current commit; reverify affected parts when source or environment changes affect results. An executor may add diagnostic checks but must not automatically elevate self-imposed recordings, screenshot counts, manual matrices, repeat runs or workflows into conditions for merging, closing an issue or releasing. Suggestions in historical progress comments are not automatically mandatory either. User requirements and applicable specification conditions remain binding and cannot be removed or lowered for closure.

Before building, downloading artifacts or rerunning workflows, check the source commit or affected tree, artifact identity, environment, coverage and availability of existing evidence. Wait for a build or download to finish, then check artifact size and digest before running or packaging it. Reuse still-applicable results after branch or device changes. If source, environment or candidate bytes changed, recheck the affected scope and retry the failed check first. Record automated, native and manual evidence separately.

For a small UI change that preserves business logic, file writes and task semantics, user-confirmed screenshots can satisfy visual acceptance when the user explicitly chooses that method. Record the approved region, platform and state. Reuse applicable builds and keep any necessary focused checks. This approval covers the shown result and grants no acceptance for other platforms, unobserved interaction or release publication.

| Acceptance type | Necessary checks and evidence boundaries |
| --- | --- |
| Documentation and static resources | Check affected links, JSON and generated outputs; for the Bandizip assessment, run `python scripts/test-bandizip-format-inventory.py` to keep the checked 44-row bilingual inventory complete and ordered. Documentation changes do not automatically require real-device product acceptance. |
| Product, domain and bridge | Build and verify affected paths and corresponding failure, cancellation and protection behavior under the [CI policy](../engineering/ci-policy.md). Automated tests establish only their actual coverage. |
| UI and native desktop | Run applicable window, shared-control and bilingual multiple-font-size checks. Operate actual windows and observe relevant states when required by the user or applicable specifications. Functional tests cannot replace required visual checks; static screenshots cannot establish transient behavior not observed. Recording is not a default requirement and is used only when explicitly requested or other suitable evidence cannot verify the issue. |
| System interactions, installation and updates | Check affected system operations, identities, failures and recovery against the actual changes and contracts. Record isolated fixtures, test keys and controlled services separately from production. |
| Cross-platform and release | Check only platforms needed by user requirements, support commitments or affected contracts. Release still verifies version, signatures, assets and release permission under the [release protocol](../../docs/engineering/release-protocol.md); ordinary CI does not replace it. |

The desktop language inventory is maintained in [ui-languages.json](../../resources/ui-languages.json) and currently contains ten languages. Run `python3 scripts/check-ui-i18n.py` for catalog completeness, placeholders and source coverage when changing UI translations. A check described as bilingual covers its specified Chinese and English cases only; it does not establish layout, meaning or native integration for the other languages. Select additional language checks according to the affected translations and record their actual coverage.

Record commit, environment, checks performed, results and limitations relevant to conclusions. On failure, diagnose, fix and reverify affected scope while retaining historical failures. After passing, do not repeatedly expand scope for optional checks. Once required conditions are met, continue merging and cleanup; pause only when necessary conditions cannot be met or a user-required external condition is actually unavailable, without repeatedly seeking confirmation at internal checkpoints. Report unexecuted checks honestly, neither marking them passed nor creating new blockers when inapplicable.

## Snap candidate runtime dependencies

The Linux runtime includes Qt's XDG desktop portal platform theme. Its launcher and the Snap launcher select it by default while preserving an explicit `QT_QPA_PLATFORMTHEME`. Verify file, folder and save dialogs through the desktop portal, including selection, cancellation and the parent window. The desktop portal backend determines the dialog's appearance. When a portal is unavailable, Qt falls back to its available platform dialog.

Build a clean Ubuntu 24.04 amd64 runtime with the shared Qt SDK prepared by `scripts/desktop.py`. Collect notices with `scripts/collect-notices.py` and `scripts/prepare-runtime-notices.py`, then deploy the native runtime with `scripts/deploy_linux.py --experimental-wayland`. Run `scripts/build-linux-snap.py --runtime <runtime> --qt-prefix <sdk> --core24 <base.snap> --package-cache <cache> --output <directory>`. The recipe uses the locked Ubuntu packages and checks the application revision, patched Qt modules, desktop file and all ELF imports against the pinned core24 base. The manifest and report accompany the generated package. Pass `--grade stable` for a store candidate with the required Qt image-library receipt.

The Snap's About page leaves upgrades to the Store. `snapLeavesUpdatesToTheStore` verifies that the updater rejects a Snap request without reaching the update service and that the regular Linux path can still issue a request.

The upstream Qt SDK enables ICU, fontconfig, XCB, Wayland and the AT-SPI accessibility bridge. When preparing the pinned image-library recipe on Ubuntu, install the matching development headers, including `libicu-dev`, `libfontconfig-dev`, `libdbus-1-dev`, `libatspi2.0-dev`, `libdrm-dev`, `libgbm-dev`, `libwayland-dev` and the XCB headers including `libxcb-glx0-dev`. Check the QtGui configure log when a required feature is missing. The rebuilt module must match the SDK's features and symbols.

When preparing an experimental strict Snap, compare the final payload's runtime dependencies with both the libraries included in the Snap and those available from its declared base, such as `core24`. The standalone Linux runtime's `share/deployment.json` lists system dependencies; it does not establish that the Snap base supplies them. Check the application, workers, Qt platform plugins and other packaged native plugins, including their transitive dependencies. For example, an application may need `libXext.so.6` while a packaged Nautilus plugin may need `libnautilus-extension.so.4`; use the actual payload rather than treating these examples as a complete fixed list. For bundled system libraries, record their package versions, hashes and license notices.

Host `ldd` and `--version` can succeed using host libraries that a strict Snap cannot access; `--version` also exits before the GUI is initialized. Check the final package against the declared base without host-library fallback, and run the application’s offscreen `--smoke-test` to exercise GUI initialization. Dependency inspection cannot establish every library loaded dynamically at runtime. Record these checks separately from installation and interaction in an actual strict Snap desktop session; neither an isolated loader check nor an offscreen smoke test establishes desktop acceptance.

For an experimental Wayland candidate, `scripts/deploy_linux.py --experimental-wayland` includes the Qt Wayland platform, shell and decoration plugins alongside X11. The Snap must also declare the `wayland` interface and select the appropriate Qt platform for the desktop session. Inspect the additional plugin dependencies in the final Snap and record actual Wayland startup and drag-and-drop separately; including the plugins does not establish Wayland support. The default standalone deployment remains X11.

Check that the packaged launcher sets libxkbcommon's `XKB_CONFIG_ROOT` to the bundled XKB data. A Wayland smoke test on a host with its own XKB data can mask a launcher that falls back to `/usr/share/X11/xkb`. In the installed Snap, `XKB_LOG_LEVEL=debug snap run xdzip` reports the include paths used during keyboard initialization.

Snap applications use a private `XDG_RUNTIME_DIR`, while the compositor socket can be in its parent. `apps/desktop/packaging/linux/snap-launch.sh` bridges an existing socket into that private directory without replacing existing paths, and falls back to X11 if the socket is unavailable. Run `python3 scripts/test-snap-launch.py` on Linux to exercise socket connection, fallback and explicit platform selection. An offscreen smoke test cannot check the compositor connection, and the socket test does not replace strict Snap desktop acceptance.

The main window uses the same integrated titlebar, outline and shadow on X11 and native Wayland. On a Wayland compositor, run the `linuxMainFrameOutline` browser test with `QT_QPA_PLATFORM=wayland` to check caption visibility, restored content size, the shadow's input region and maximize and restore transitions. In the installed Snap, also verify titlebar movement, edge resizing and dragging an archive entry into Files in the same session.

Run `waylandOperationWindowsUseFixedCloseOnlyFrame` with the same backend to check the shared operation-dialog titlebar, close glyph and action, shadow input region and fixed size hints. Compare the shadow pixels in all four rounded cutouts with the shadow asset in both themes. Inspect the outline and shadow over a contrasting desktop background. Measure each dialog's client area inside the frame and recheck content-driven height changes, scrolling and footer placement. In the installed Snap, try dragging a dialog border and double-clicking the titlebar.

## UI comparison regressions

First-frame menu layout regressions locate sequence and status tags by object name and verify actual text metrics and shared padding scaled with font size. Cover Chinese and English, light and dark themes, 100%/125%/150% font scales, all eight combinations of sequence, status and shortcuts, and submenu arrows. Assert the first rendered frame after popup and font changes directly, without extra waits or wider tolerances to eliminate layout failures.

Task-entry icons use the approved 16 logical-pixel revision, strictly measuring actual SVG size, vertical center and position between button and text; old artwork ink is retained as review history without rewriting the target. Qt logical dimensions and DPR matrices check main-window/menu proportions.

On Windows, after building Qt browser tests, optionally run `scripts/check-windows-update-uia.ps1` with `-TestExecutable`, `-QtBin` and a nonexistent `-OutputDirectory`. It checks whether Windows UI Automation can read bilingual update text in an isolated test process with simulated update states; output stays under `build/`. It does not connect to a real update service or replace real screen-reader or other-platform checks.

The native Windows settings-sidebar hover regression first confirms the target font size and sidebar geometry are in effect and waits for pending Qt layout polish, then checks whether its test window receives the target position. If obscured, it temporarily raises only its own window to topmost, without operating other applications. It still verifies actual system pointer position, window hit, and hover states on entry, switching and exit. Topmost is test setup and does not change product window policy. An owned obstruction window separately verifies the fallback. On failure, `XDZIP_SETTINGS_HOVER_FAILURE_AUDIT` can retain screenshots and diagnostics of the test window itself.

Editor actions and preview refresh also require a verified system pointer hit before checking background color and opacity. If a locked or obscured desktop prevents the hit, retain the failure and retry when the desktop is available. Report system clipboard publication, in-process copy and offscreen interaction separately.

## Desktop responsiveness

Run each `textViewerActivation` case in a fresh Windows process for double-click, Open and Open with the built-in app. Compare immediate open, first open after idle preparation and open after closing a reusable editor. Set `XDZIP_REQUIRE_EDITOR_PRERENDER=1` in the native D3D11 run to require a hidden window with an initialized scene graph. Verify that the warm-up expose is cloaked, excluded from the taskbar and cannot acquire focus. On reuse, check that the window and native handle survive, the scene graph stays initialized, and the previous text, undo, selection and search state are gone. Measure input to the first frame containing the document and the longest UI timer gaps separately during preparation and opening. The `xdzip.editor.preparation` debug category records native preparation, the blank-frame show and the subsequent hide. Record whether the fixture preloaded Chinese glyphs and check fallback with mixed Chinese and English text.

Record the window attachment, decoded data and ready signal timestamps separately from test polling and frame delivery. For a large editable file, verify an initial read-only excerpt, then jump to the last viewport, check that intervening paragraphs have no shaped lines, return to the beginning, edit, resize and undo. Verify that find controls and save confirmation are created on demand. Submit an invalid line number and correct it using the same focused field.

On Windows the built-in editor uses one monospace face for ASCII and assigns a system or Chinese face to non-ASCII runs during layout. Loading the text must not require a scan of installed families. Check that a few bytes of text reach the actual editor, inspect the first Chinese glyphs on initial load, and verify mixed scripts, editing, replacement, undo, paging and change review. Run deliberate missing-glyph probes after timing so they cannot prime Qt’s fallback cache.

Input preparation must allow cancellation. Late results must never start a cancelled task or replace a later request. Drag hints for additions check local paths and transport limits. The runtime must still check file types, links and identities before confirmation. Verify that bursts of progress share a refresh while input requests and terminal states appear immediately. External edits require a fingerprint before launch and another check before write-back. Also test draft retention after failed saves, paging, missing recent files, wallpaper switching and preservation of the previous image on failure.

## Status and evidence locations

For CLI updates, verify both download destinations and managed installation using an owned fixture. Confirm that archive decoding uses a source checked against the signed digest. Cover setup resume and removal of a matching partial registration. Test that canceling a desktop update check releases its CLI request. Record Windows EFS admission and macOS Finder directory opening on their respective platforms.

Check legal TAR filenames with prefixes resembling other formats and extract both a nested Compound File and a selected stream. Cover the declared single-stream compression ratio and cancellation of native worker writes. After saving and reopening text containing nonbreaking spaces and Unicode line separators, compare the exported UTF-8 bytes. Verify original-byte export for files containing U+2029. Exercise ordinary static SVG preview and its restricted element set.

Record specific work, acceptance conclusions, uncovered items and blockers in [GitHub Issues](https://github.com/xiaodaozhi/xdzip/issues). Track work packages, defects and release permission reviews separately; reuse existing issues for the same problem rather than accumulating batch-completion documents. Historical WP-12 acceptance is in [#5](https://github.com/xiaodaozhi/xdzip/issues/5), and historical `v0.1.0` release permission reviews are in [#4](https://github.com/xiaodaozhi/xdzip/issues/4) and [#53](https://github.com/xiaodaozhi/xdzip/issues/53). Directory reorganization does not require repeating user acceptance; future candidates require a new release issue.

Screenshots, logs, individual measurements and machine reports go to `build/` or `dist/` and may be uploaded as [Actions artifacts](https://github.com/xiaodaozhi/xdzip/actions) under CI retention policy. Issues cite actual runs, commits, artifact summaries and limitations, without pasting entire generated reports or presenting expired artifacts or successful configuration as passed verification. Long-term release materials accompany the actual Release; publication still requires explicit authorization.

Choose desktop checks based on the changes and available environment; maintainers need not fill out a fixed manual acceptance form for every commit. If an unobstructed local foreground is temporarily unavailable, manually dispatch the [Windows native visual diagnostic](../../.github/workflows/windows-native-visual.yml) to collect menu and owned-window images on a disposable hosted runner. See the [CI policy](../engineering/ci-policy.md) for method and limitations. It records an independent automation source and retains native capture safeguards. Do not report unattended results as human clicks or virtual screens as physical multi-monitor acceptance.

When the local screen is locked, run `gh workflow run windows-native-visual.yml --ref main -f input_checks=true`. This mode is mutually exclusive with `focused_failures`. It builds only the browser tests and their dependencies. The hosted Windows desktop checks the system clipboard, editor actions, preview refresh and bilingual preview layouts in separate groups. Each copy must acquire Windows clipboard ownership and return names and a valid selection identifier. In-process paste alone cannot establish system publication. In the `windows-native-input` artifact for the tested commit, review `input/review.json`, each Qt log, the screenshots and the display restoration result.

`design/hifi/` holds original designs, `design/assets/` product assets, and `tests/fixtures/` owned redistributable regression inputs. These are durable inputs, distinct from screenshots and measurements generated by actual runs. See [repository hygiene](../engineering/repository-hygiene.md) for content boundaries and historical cleanup.

## Operation dialog measurements

Inspect an existing dialog of the same kind and its design first. Use CreateWindow and UpdateWindow for forms, OperationConfirmationWindow for decisions and TaskWindow for progress and results. Check each role against its own parameters in specs/visual/layout-scale.json. Define missing roles, regenerate Theme and add regression coverage before use. Never infer body dimensions from the footer.

- Inventory new windows and new states of existing windows. Check actual font sizes, line heights, bounds and alignment for headings, body text, notes, fields, selects, lists, icons and actions in English and Chinese, both themes and 100%, 125% and 150% text. Keep read-only paths on one line with middle elision. Check long labels, scrolling, reopening and state transitions.
- Measure OperationFooter in client coordinates. Its height is the greater of 52 and the tallest required button height plus 20. Include the 1-unit top rule. Leave 10 above and below the row, 18 on the right, at least 18 on the left and 10 between buttons. Primary actions are at least 94 wide and others at least 77. All buttons in a row share a height of at least 32, with base font size 13, horizontal padding 12, vertical padding 4 and radius 5. Verify that wrapped translations grow the buttons and footer together without clipping.
- Run scripts/check-operation-components.py, scripts/check-window-contracts.py, the theme generator with --check, tst_confirmationwindows.qml and the affected layout tests. Retain actual captures and logical measurements. Identify native, offscreen and manual results separately.

## Screenshot text integrity

Call `test_fonts::prepare()` and `test_fonts::install()` in desktop tests to preserve the platform and UI font roles. Windows offscreen tests load system fonts. Restore missing font coverage in the test environment. Use `test_fonts::capture` or `visual_audit::save` for windows and verify `TestFixture.screenshotReady` before saving QML screenshots. Reject captures with missing glyphs. Log only the font and code point. Inspect Chinese instructions, filenames, digits and punctuation in the original image. Glyph checks cannot detect clipping, occlusion or incorrect wording. Offscreen checks do not establish native desktop acceptance.
