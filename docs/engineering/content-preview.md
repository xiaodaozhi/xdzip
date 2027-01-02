# Content preview

English | [简体中文](../zh-CN/engineering/content-preview.md) | [繁體中文](../zh-TW/engineering/content-preview.md) | [日本語](../ja-JP/engineering/content-preview.md) | [한국어](../ko-KR/engineering/content-preview.md) | [Français](../fr-FR/engineering/content-preview.md) | [Deutsch](../de-DE/engineering/content-preview.md) | [Español](../es-ES/engineering/content-preview.md) | [Português (Brasil)](../pt-BR/engineering/content-preview.md) | [Русский](../ru-RU/engineering/content-preview.md)

Property previews wait for a stable session, query and entry for 120 ms. Hiding properties or entering full-text search cancels the request. Stale results are discarded. Viewers receive opaque reading keys. At most 100 text records are kept. Clearing history prevents old windows from restoring stale records. The host resolves adjacent files against the current query. External updates recheck source versions and the copy digest before submission and retain runtime checks at commit.

When the properties card is visible, selecting one supported file starts a preview after the selection settles. The refresh icon appears at the upper right when the pointer is over the preview or the button receives keyboard focus. It reloads the selected file. The card reports read or decode failures and shows a selection message for multiple items. The main window and standalone properties viewer share these behaviors and the existing password window. File metadata remains available independently.

The standalone viewer uses a separate process with a 15-second timeout per request. PDF preview accepts up to 32 MiB and 500 pages. It renders static pages without running scripts or actions and extracts text only for search or text view. The UTF-8 limit is 1 MiB for Markdown and 4 MiB for CSV, TSV, JSON and XML. Tables display at most 20,000 records. XML rejects DTDs.

## Capabilities and budgets

TTF and OTF files are limited to 16 MiB. An isolated process draws individual glyphs at 12 to 48 pixels for up to 48 UTF-16 code units, without installing fonts or substituting system glyphs. Complex shaping may differ. Switching files or closing Properties releases the preview.

WAV, FLAC, MP3, MP4, M4A, M4V and MOV files are read on demand up to 64 MiB and verified before Rust parses metadata. The MP4 family is limited to 8192 boxes and 32 tracks. Frame rate is an average when available. Only properties are returned, without decoding streams or loading external resources.

Only readable regular files with known sizes and no dangerous names are supported. The file preview and built-in text editor share the same rules for identifying text candidates by filename. They recognize files such as GPX and check the contents of files with no extension or an unrecognized extension. PowerShell files use the same text recognition on every platform. For known text types, the preview and editor can also detect unmarked UTF-16, GB18030, Big5, Shift_JIS and Windows-1252. A supported XML declaration is used before guessing a legacy encoding. Unknown types still require valid UTF-8 or BOM-marked UTF-16. Input and converted UTF-8 are each limited to 256 KiB. Binary headers and decoded control characters such as NUL are rejected. Content is displayed as plain text, so tags, URLs, program text and macros stay inert.

| Image type | Scope and actual semantics across three platforms |
| --- | --- |
| PNG, JPEG (jpg, jpeg, jfif, jpe) | Fully read one static image and apply available transformation metadata for orientation |
| GIF, WebP | Static image or first animation frame; animations do not play |
| BMP, ICO/CUR | Ordinary image or decoder-default image; CUR does not activate a system cursor |
| ICNS | PNG or JPEG2000 embedded images supported by an available system decoder, at most 256 blocks; unknown embedded types and legacy raw bitmap/RLE icons are explicitly rejected |
| TGA | Uncompressed true-color 16/24/32-bit images without color map or image ID, originating on the left; pad a missing legacy footer for the same layout; no RLE/indexed color |
| TIFF (tif, tiff) | First page only; pages are not automatically traversed |
| SVG | UTF-8 static vector rasterized after restricted parsing; see the subset below |
| HEIC/HEIF | macOS only, using the official Qt plugin with system ImageIO; explicitly rejected elsewhere |

AVIF, RAW, PSD, EXR, PDF, Office, and independent third-party decoder libraries are not added. File extension, Rust signature checks, and fixed Qt decoders jointly determine admission. Extra system-installed plugins do not become product capabilities, and other decoders are not automatically probed.

Encoded image content is limited to 16 MiB. Rust event queues and the Qt mailbox each have a 32 MiB limit; the command budget remains 8 MiB. Original width and height are each at most 16,384, with at most 33,554,432 total pixels. Source admission and output thumbnail are accounted separately: final output width and height are each at most 512, aspect ratio is preserved, and RGBA8 is at most 1 MiB. Photos such as 12 MP images can be read as thumbnails within budgets. Some decoders read the original before scaling, so thumbnail size does not prove internal usage of only 1 MiB. Available color profiles are converted to sRGB; unknown profiles retain decoder results. Professional color proofing is not promised.

The Qt asynchronous image provider receives only random tokens, not system paths or network URLs. At most 32 MiB of encoded content is retained globally and at most two decode tasks run in parallel. Canceled tasks still being reclaimed may each retain at most one 16 MiB input. Each task launches the fixed adjacent private `xdzip-image-preview` worker, without passing archive paths, passwords, destination handles, or application credentials. Worker output permits only a fixed-size header and RGBA8 whose width, height, and length strictly match, with no extra output. Failure, crash, invalid frames, timeout, and late results cannot be displayed.

The host imposes a five-second total deadline from launch and checks request validity every 50 ms. Closing, canceling, or changing entries terminates and reaps the worker. The worker limits QImage allocation to 128 MiB. Windows uses a Job with 512 MiB process commit memory and three seconds of user CPU. Unix uses three seconds of CPU, disables core dumps, and bounds file descriptors. Linux limits address space to 512 MiB and regular-file size to zero. macOS adds a 512 MiB address-space allowance beyond existing dyld virtual reservations; this is not an RSS hard limit. System ImageIO may use file-backed runtime resources, so each regular file is limited to 16 MiB; overages still terminate decoding. The application exports no archive-entry copy; system runtime resources and entry output are managed separately. This is crash and resource isolation for a private decoder, not a kernel permission sandbox for arbitrary third-party programs.

Each preview can read up to 256 MiB from the archive and use up to 256 MiB of auxiliary algorithm work. Automatic preview allows up to 64 MiB of decoding and sequential skipping. If a solid or sequential archive exceeds that decoding budget, **Continue reading** starts a cancelable preview with a 512 MiB decoding budget. File, image, source, and backend limits still apply. The message in the card distinguishes an oversized item, exceeded read or decoding budgets, and a busy image preview.

ZIP and ZIP64 revalidate the central directory and selected entry bounds and read only the selected payload. Plain TAR revalidates its headers and structure before reading the selected entry by offset. Compressed TAR charges directory verification and sequential decoding to reach the selected entry to the same budget. Where preview cannot continue, the property card can start extraction of the selected file.

## Static SVG subset

SVG uses the same Qt Svg rendering path on all three desktop platforms. Before rendering, a streaming XML parser reconstructs supported static graphics, text, styles, internal definitions, gradients, and clipping. Limits are 8,192 elements, 64 levels, 64 attributes per element, 1 MiB per attribute, and 16 MiB total output. Metadata does not participate in rendering. Style elements accept text only; combine XML text segments and CDATA before checking the complete CSS so segmentation cannot bypass external-reference restrictions.

Reject DTDs, entities, processing instructions, scripts, events, animation, foreignObject, image elements, font files, external styles, and external resource references. href and CSS url accept only simple fragment identities in the current document. xml:base, src, CSS imports, and escaped forms are forbidden. Embedded bitmaps and SVGZ are outside this subset. Unknown drawing elements or forbidden content fail the whole preview instead of being silently dropped and presented as complete. This supports ordinary static SVG without claiming all SVG/browser capabilities. SVG patterns, markers, masks, and filters are outside the preview subset.

## Integrity, passwords, and lifecycle

Preview reuses frozen physical identity, source version, payload location, and existing decoders. Content must be completely decoded to EOF and complete the format's available integrity and authentication checks before text or encoded images reach preview. Formats such as TAR without per-file content checksums retain only their existing structure and readability guarantees. Disk-backed large indexes use bounded selected-payload reads without downloading all metadata to Qt.

Passwords bind only to the current request and use the existing zeroizing container; errors, authentication ambiguity, and cancellation follow existing categories, with at most ten attempts. Closing the password window cancels only preview and retains the usable directory. Opening, navigating, and other foreground reader commands take priority over a pending preview read. Closing preview, changing entries, hiding an archive page, or closing a session clears content; invalidated requests and decode results cannot restore old content. Failure and cancellation discard unverified partial content, do not write an entry copy, and do not launch a system application. Double-click temporary opening follows its [separate flow](archive-opening.md).

## Toolchain and acceptance

`desktop.py prepare --install-qt` adds the pinned Qt 6.8.2 qtimageformats to new or existing SDKs; doctor checks Svg and required plugins before building. Official sources, digests, notices, and SDK correspondence are included in shared configuration. Qt's bundled libwebp/libtiff and separately added format libraries are managed independently. `check-image-preview.py` verifies the actual worker, plugins, and minimal decoding in default tests, Windows/Linux deployment verification, and authorized Mac packaging. Mac explicitly includes offscreen and clears SDK search overrides before self-check; development SDK plugin directories cannot substitute for testing the actual runtime package.

The desktop build uses Qt 6.8.2 with QtGui rebuilt against libpng 1.6.59 and the TIFF plugin rebuilt against libtiff 4.7.2. The SDK receipt associates those binaries with the pinned source and license texts. Deployment verification decodes owned PNG and TIFF images and checks the resulting pixels.

Regression uses project-owned images covering each type, first animation frames, first TIFF pages, transparency, 12 MP photos, macOS HEIC and rejection on other platforms, SVG internal definitions and external-resource rejection, damaged input, pixel overages, invalid frames, timeouts, and cancellation. Real archive paths continue covering passwords, integrity, source identity, and UI invalidation cleanup. Layout follows the [visual standard](../visual/design-standard.md#主动内容预览); reuse unchanged layout evidence under [verification](../../developers/qa/README.md) and observe actual display of newly added images.
