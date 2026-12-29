# macOS and Linux marketing assets

English | [简体中文](../zh-CN/engineering/platform-marketing.md)

This workflow exports screenshots, backgrounds and promotional images for all eight scenes in the ten [product languages](../../resources/ui-languages.json). It uses the [approved artwork copy](../../specs/marketing/eight-scene-artwork.json) with the [macOS listing and fonts](../../specs/marketing/macos-store.json) or the [Linux listing and fonts](../../specs/marketing/linux-store.json). Export and store submission are separate operations.

For Windows- or Ubuntu-styled artwork using the same Mac originals, see [cross-platform marketing screenshots](cross-platform-marketing.md).

## Archived image viewer and text editor campaign

The [candidate copy](../../specs/marketing/entry-tools-campaign.json) covers all ten product languages. The four scenes show the start page, a password-protected ZIP, the built-in image viewer and the built-in text editor. Keep both archive tabs visible behind the editor, with a find result, replacement text and Save available. Use a writable sample archive. The accompanying listing copy describes saving in eligible archives and temporary copies opened by associated apps.

Arrange the reviewed scene images as `<platform>/<language>/<scene>.png`, using the scene IDs below. Add `scenes.json` with schema version 1, the full candidate `source_revision` and an `images` array. Each image records its relative `file`, `sha256` and `method` (`native-window`, `macos-cocoa-composite` or `platform-composite`). Export the candidate set to a new directory.

```sh
node scripts/build-entry-tools-campaign.cjs build/candidate-scenes build/entry-tools-campaign
```

The export includes 1920 × 1080 artwork, the screenshots, listing additions and captions, an English Snap listing draft and the source manifest. Use the [Windows capture workflow](../market/windows/capture.md) and [Snap Store workflow](../market/linux/snap-store.md) for submission media after the channel's verified package includes both features.

To refresh the Windows and Linux foreground titlebars for the image viewer and text editor, pass the campaign export and the two original viewer-capture directories. Each capture directory holds the language subdirectories and the matching `03-preview-viewer` or `04-workspace-viewer` PNG and Qt audit JSON. The renderer keeps the measured application buttons, reserves the target window controls and exports the affected screenshots and artwork at their existing sizes.

```sh
node scripts/refresh-entry-viewer-marketing.cjs build/campaign-export build/viewer-captures build/editor-captures build/viewer-titlebar-refresh
node scripts/test-marketing-viewer-frame.cjs
```

## Prepare the image renderer

Node.js and the same pinned `sharp` dependency as the Windows generator are required. Install suitable system fonts for the selected languages, including region-specific Chinese, Japanese and Korean fonts when needed, and review the rendered glyphs before use. Install it once in the shared local toolchain:

```sh
npm install --prefix build/toolchain/windows-store-tools --no-save --no-package-lock sharp@0.34.5
```

For backgrounds and illustrations without screenshots, run either or both commands from the repository root. Output directories must not already exist.

```sh
node scripts/build-macos-store-assets.cjs --output build/macos-marketing
node scripts/build-linux-store-assets.cjs --output build/linux-marketing
```

Omit `--output` for a timestamped directory under `build/<platform>-store-assets/`. Add `--4k` for additional 3840 × 2160 backgrounds, illustrations and composites. Artwork includes text, backgrounds with screenshot frames, feature illustrations, icons, avatars, posters, square artwork and heroes. A background-only export contains no screenshots or composites.

All three platforms use the [150% native screenshot scale](marketing-screenshot-scale.md); measure the actual client geometry before recording.

## Capture real application windows

Capture on the target OS using the actual xdzip build. By default the recorder requests all ten languages. Use `--languages ja-JP fr-FR` to select only the languages needed. Prepare each scene and language in the application, using non-sensitive demonstration data. Review each window for correct content and unobstructed presentation. On macOS, interactive capture uses `screencapture` and asks you to select a window. On Linux it uses `gnome-screenshot`; install it if necessary and activate the desired window during the countdown. Scene preparation and window selection are manual; this workflow does not run the Windows UI automation on other platforms.

| Scene | Prepare in the application |
| --- | --- |
| `01-welcome` | Show the start page before opening an archive. |
| `02-create` | Add two demonstration files, choose ZIP and set a demonstration destination. Scroll to the top so the title, files and destination are visible. |
| `03-preview` | Capture the archive browser with two tabs, then its image viewer with the photo enlarged. |
| `04-workspace` | Capture the archive browser with two tabs, then the text editor with Find and Replace open and an unsaved edit. |
| `05-dual-pane` | Show a demo archive on the left and a local demo folder on the right. |
| `06-search` | Search text across opened archives. Show highlighted matches and line and column positions. |
| `07-extract` | Capture the browser with the files selected, then the extraction preview showing the destination and the selection. |
| `08-check` | Capture the browser on the demo archive, then the completed integrity check with the result and counts visible. |

Calculate the executable's SHA-256 (`shasum -a 256 /path/to/xdzip` on macOS, `sha256sum /path/to/xdzip` on Linux). Then use the matching platform and executable path, replacing the placeholders:

```sh
python3 scripts/capture-platform-store-assets.py --platform macos --executable /path/to/xdzip --expected-sha256 LOWERCASE_SHA256 --capture-scale 2 --interactive --output build/macos-captures
python3 scripts/capture-platform-store-assets.py --platform linux --executable /path/to/xdzip --expected-sha256 LOWERCASE_SHA256 --capture-scale 1.5 --interactive --output build/linux-captures
```

On macOS select the executable inside the `.app/Contents/MacOS/` bundle. The recorder reads its `--version-json` identity, checks the digest before and after capture, and records the operating system, architecture, scene, language, PNG dimensions and digest. `--source-revision` optionally records a full commit matching the executable's abbreviated revision. The identity belongs to the chosen executable: it does not prove which window was captured. The operator must verify the screenshot subject and scene.

Use the measured native scale for each capture run. Record eight subject windows and four background windows per language. For each two-window scene, capture the browser first and then capture the foreground window separately. Include the complete native titlebar of each window. One recording therefore yields twelve original PNGs per language.

To import native PNGs, place the subject at `<language>/<scene>.png` and the corresponding background at `<language>/<scene>-back.png`. Replace `--interactive` with `--from-directory /path/to/images` and run on the corresponding OS with the actual executable. The receipt records the files as operator-supplied. Use `--legacy-four-scenes` to record or import the historical four-scene set.

To synchronize a completed export, see [publishing snapshots and backup](marketing-archive.md).

## Export and review

```sh
node scripts/build-macos-store-assets.cjs --captures build/macos-captures --output build/macos-marketing-with-screenshots
node scripts/build-linux-store-assets.cjs --captures build/linux-captures --output build/linux-marketing-with-screenshots
```

If `02-create` contains only the client area, append `--create-client-only` to the export command. It adds a synthetic target-platform titlebar at 150% and records the transformation while preserving the source PNG. Interactive window captures include the titlebar by default. For imported PNGs, pass `--create-window` when the creation image already includes the titlebar, or `--create-client-only` when it does not; the exporter refuses to guess an undeclared input scope.

The exporter verifies each captured language's complete scene and layer inventory, PNG dimensions and hashes. An eight-scene input produces eight presentation screenshots and eight promotional images per captured language. Two-window scenes retain their relative sizes, use separate rounded borders and shadows, and keep the foreground clear of the background window's right and bottom edges. The original receipt and source PNGs remain under `capture-source/`.

Each language uses `screenshots/`, `backgrounds/`, `promotional/`, `feature-illustrations/`, `branding/` and `text/`. The manifest records the source and placement of each window. `SHA256SUMS.txt` covers the whole export, including the manifest. Output directories are exclusive. Four-scene receipts automatically select the historic exporter profile. Use `--legacy-four-scenes` with a background-only command to reproduce its earlier inventory.

For each promotion, retain the screenshot's window alpha where available. For opaque screenshots use the radius of the relevant platform and window type. Resize the window to fit, derive its shadow from that final alpha, and place the prepared window and shadow as one layer on the background. Check all four corners on the finished artwork along with the straight edges and shadow fade. Do not enlarge screenshots or commit captures and exports.

Run `python3 scripts/test-platform-store-captures.py` and `node scripts/test-platform-store-assets.cjs` for focused capture and rendering checks. Render tests use synthetic fixtures. Review the actual captures and localized window geometry on the intended desktop before using them publicly.
