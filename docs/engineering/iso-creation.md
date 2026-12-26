# Data images (ISO / UDF)

English | [简体中文](../zh-CN/engineering/iso-creation.md) | [繁體中文](../zh-TW/engineering/iso-creation.md) | [日本語](../ja-JP/engineering/iso-creation.md) | [한국어](../ko-KR/engineering/iso-creation.md) | [Français](../fr-FR/engineering/iso-creation.md) | [Deutsch](../de-DE/engineering/iso-creation.md) | [Español](../es-ES/engineering/iso-creation.md) | [Português (Brasil)](../pt-BR/engineering/iso-creation.md) | [Русский](../ru-RU/engineering/iso-creation.md)

The first writer creates a single non-bootable data image with 2048-byte sectors, an ISO9660 primary namespace and a Joliet supplementary namespace. It follows [ECMA-119, fifth edition](https://ecma-international.org/wp-content/uploads/ECMA-119_5th_edition_december_2024.pdf), including the Joliet specification reproduced in Annex C. No external image authoring engine is linked or launched.

Only ordinary files and explicit directories are admitted. The Joliet namespace preserves names exactly, using big-endian UCS-2, at most 64 characters per component. The full encoded Joliet path, including file-version bytes and the parent-directory count, is limited to 240 bytes. Supplementary-plane characters, `*`, `?`, `;`, unsafe relative paths, duplicate paths, missing parents and file/directory collisions are rejected before writing. Primary identifiers are deterministic unique ASCII aliases, not replacement names in the Joliet view. The initial profile limits directory hierarchy to eight levels including root, directory count to 65535 including root, file size to less than 4 GiB, total image size to 20 GiB and planned metadata to 64 MiB. Timestamps use UTC and are bounded to the representable on-disc range.

The writer plans both directory trees and little/big-endian path tables before streaming file contents. Directory records never cross sectors, every sector is zero-padded and both numerical representations agree. Frozen input indices grant stream access, never filesystem paths. Cancellation, short/growing input, output errors and exhausted budgets stop encoding; only the host can publish the staging file.

Creation reopens the complete image, matches records by decoded Joliet name rather than enumeration order, and compares decoded file bytes to the frozen source before final publication. Structural checks of arbitrary ISO images remain distinct from this source comparison: ISO does not supply ordinary-file checksums. Independent readers must verify both primary aliases and exact Joliet names and file bytes.

## UDF 1.02

UDF 1.02 data image, single volume, files below 4 GiB. Each name is limited to 127 UCS-2 characters and 255 UTF-8 bytes. No boot images. UDF uses one physical partition, 2048-byte sectors and OSTA compressed Unicode. It accepts regular files and directories, at most eight levels including the root and at most 20 GiB per image. Use level 0 without compression, encryption or splitting.

## ISO9660 / Joliet

Only ISO images that match the XDZip ISO9660/Joliet data layout can be edited. Other ISO images and existing UDF images stay read-only. Before editing, XDZip reproduces and compares both namespaces, path tables, timestamps and padding. Boot information, Rock Ridge, hybrid layouts, additional data and any other mismatch prevent rewriting. Primary ASCII aliases are regenerated. XDZip reopens the staged image and checks names and file bytes against their sources before replacing the original. Cancellation or verification failure leaves the original intact.
