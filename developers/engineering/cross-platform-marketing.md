# Single-source screenshots for cross-platform marketing

English | [简体中文](../zh-CN/engineering/cross-platform-marketing.md)

Capture the real application once for all ten languages to produce platform-styled promotional images for a website or other presentation. The Windows and Ubuntu exports derived from macOS are labeled as composites in the manifest. Use separate target-platform validation for functionality, native visual acceptance, and store submissions. All platforms use the same [150% capture scale](marketing-screenshot-scale.md). Capture the normal window and preserve its source density.

## Capture once

The composite entry points accept a complete [macOS capture receipt](platform-marketing.md) from a clean build with a full source revision. Use the default light appearance and text size and a measured 200% Retina capture. The expected main window is 1024 × 622 logical pixels and the create window is 491 × 736 plus a 32-pixel macOS titlebar. Keep the original window PNGs and receipt in the capture directory. The [native Windows Store workflow](../market/windows/capture.md) keeps its own candidate and evidence requirements.

Capture all [eight scenes and their window pairs](platform-marketing.md#capture-real-application-windows). Use one tab for welcome and dual-pane, and two for search and the browser behind each foreground window. Use a controlled demo path for creation. Pass `--capture-scale 2 --source-revision FULL_COMMIT` to the Mac recorder.

Record a JSON region map under `build/` with `schema_version: 1`, the `source_receipt_sha256` of `capture-session.json`, and a `regions` object keyed by all ten language IDs. Each language has two rectangles under `shortcuts` in Open/Create order and one under `path` for the creation destination. Each rectangle contains `[x, y, width, height]` in physical source pixels from the PNG's upper-left corner. Include the old label and enough blank padding for the replacement. The compositor verifies the bounds, background and intact padding.

For eight-scene receipts, add `viewers` to each language's map, keyed by `03-preview` and `04-workspace`. Each entry contains `source_sha256` for the corresponding foreground PNG and an `audit` object in the same Qt geometry format as the [viewer titlebar refresh](platform-marketing.md#archived-image-viewer-and-text-editor-campaign). Use the measured geometry of that foreground with `dpr: 2`. Include the titlebar, the direct row containing the wordmark and filename, and its visible command buttons. The renderer checks the audit's source hash and dimensions before moving the wordmark, filename and command group. The target controls take the place of the Cocoa traffic lights.

To localize the demo paths in scenes 05 through 08, put their measured text rectangles in the language's `demo_paths`. Keys identify the scene or its `-back` window. Values are arrays of objects with a `box` rectangle and an optional relative `suffix`, such as `Field notes.zip`. Include the whole original path and its blank padding. The replacement uses the target platform's demo directory and separators.

## Title region parameters

The following are logical coordinates. Multiply by 1.5 and round final pixel boundaries; do not change product component dimensions.

| Window | Confirmed implementation | Conversion requirement |
| --- | --- | --- |
| Windows main window | Title height 48, three right-side buttons of width 46, icons of size 18; `ArchiveTabs.qml` lays out the tabs and brand. | Rebuild the title region or retain the Windows original, with minimize, maximize and close on the right. |
| Ubuntu main window | Title height 48, right inset 6, three buttons of width 36 with 28-diameter circular backgrounds; main-window radius 10. | Use the repository's `WindowCaptionButton.qml` and existing light/dark icons and colors; relayout settings and tabs. |
| macOS main window | Title height 48; brand x approximately 78.057 and first tab x approximately 180.589. The native buttons are on the left and `MacTitlebar.mm` aligns their centers to the title's vertical center. | Rebuild the title region and place the buttons using native measurements; overlaying traffic lights on the Windows brand is insufficient. |
| Create and other operation windows | `OperationWindow.qml` uses native window decorations and requests a title and close button, but does not request minimize or maximize by default. | Treat operation windows separately, distinguish frame from client content, and do not invent enabled actions. |

The exporter repositions the captured brand, tabs and settings using the shared visual parameters. It draws the Windows and Ubuntu main-window controls using the repository's application icons and dimensions. For creation, extraction preview and integrity check it replaces the macOS decoration with a localized Windows or Ubuntu-style header, using the modeled light appearance in [cross-platform-frames.json](../../specs/marketing/cross-platform-frames.json). The Ubuntu operation frame models Yaru. Installed window-manager themes can vary. [Yaru theme](https://github.com/ubuntu/yaru) and [GTK X11 window decorations](https://gnome.pages.gitlab.gnome.org/gtk/gtk3/class.Window.html).

AppKit and system appearance determine the macOS buttons' exact geometry. The independent probe can be compiled and run on a Mac without capturing desktop contents:

```sh
mkdir -p build/marketing-probe
clang -fobjc-arc -framework Cocoa scripts/measure-macos-marketing-titlebar.m -o build/marketing-probe/titlebar
build/marketing-probe/titlebar
```

In one macOS 27.2.1 probe, the initial button x coordinates were 9, 32 and 55, each 14 × 14; the latter two operation-window buttons were disabled. Coordinates are relative to the client area, so operation-window buttons above it have a negative top offset. The probe records AppKit's initial button geometry; the main window's final vertical center must also be measured against `MacTitlebar.mm`. It does not establish button pixels, system appearance or behavior on other system versions. Prepare platform graphics from owned controls or verified local native references and record the reference platform, appearance and version. Remeasure when the system appearance changes; do not treat one measurement as a universal macOS fact.

## Export and publish

Run these commands from the repository root with the same [image renderer](platform-marketing.md#prepare-the-image-renderer) as the native marketing exporters. Use fresh output directories.

```sh
node scripts/build-windows-store-assets.cjs --composite-from-macos build/macos-captures --composition-layout build/regions.json --output build/windows-marketing
node scripts/build-linux-store-assets.cjs --composite-from-macos build/macos-captures --composition-layout build/regions.json --output build/linux-marketing
```

Each command produces eight screenshots and eight 1920 × 1080 promotional images per language from an eight-scene receipt. The manifest labels them `cross-platform-composites` and records the source of each window and the region-map and template digests. The compositor replaces window controls, welcome shortcuts and the creation destination. Keep the complete Mac originals and capture receipt. The same commands can restore historic four-scene artwork from the corresponding receipt and region map.

The promotional layer retains the actual window silhouette of each platform and window type. The renderer casts the shadow from that silhouette at its final size and places the complete layer on the clean background.

For a preview or workspace obscured by a breadcrumb tooltip, use a reviewed alternate Mac capture of the same version and build. Add `alternate_capture` to the region map, with the alternate `source_receipt_sha256` and a `scenes` array of `{ "language": "en-US", "scene": "04-workspace" }` entries. Pass `--alternate-macos DIR` to both commands. When exporting eight scenes, take both windows of an alternate scene from the same alternate receipt and use that viewer's audit. Each layer keeps the corresponding digest and revision.

Review each scene and language, the changes outside the registered areas, and the output checksums. Compare the platform chrome with the visual specifications and available target references, and record gaps in the issue. Run `node scripts/test-platform-store-assets.cjs` for synthetic regressions. After review, follow the [marketing archive workflow](marketing-archive.md). The original workflow evidence is in [issue #409](https://github.com/xiaodaozhi/xdzip/issues/409).

## Export macOS and Linux artwork from Windows captures

Use a verified Windows eight-scene export at 150% display scale. Keep its `manifest.json`, `SHA256SUMS.txt`, all ten language manifests, and the `windows/` layers under each language. Measure the shortcut and path regions in each language and save the region map alongside the Windows source.

Set `schema_version` to `1`, `source_receipt_sha256` to the Windows export manifest digest, and `regions` to an object indexed by language and scene. Each scene contains the subject window's `source_sha256` and `boxes`, an array of pixel rectangles `[left, top, width, height]`. Use two rectangles in `01-welcome` (open, then create), three result paths in `06-search`, and one path in each of `02-create`, `05-dual-pane`, `07-extract`, and `08-check`. Leave an unbroken background margin around each label. When the paths include demo file or folder names, enter them in `suffixes`, with one string for each rectangle.

```sh
node scripts/build-macos-store-assets.cjs --composite-from-windows build/windows-export --windows-regions build/windows-regions.json --output build/macos-from-windows
node scripts/build-linux-store-assets.cjs --composite-from-windows build/windows-export --windows-regions build/windows-regions.json --output build/linux-from-windows
```

Each export contains eight screenshots and eight 1920 × 1080 promotional images per language. The compositor applies the target window controls, localized operation titles, welcome shortcuts and demo paths before rendering the window borders and shadows. The manifest records the Windows source build and layer digest for every window, and labels the exported screenshots as composites. Use native platform capture for native desktop acceptance.
