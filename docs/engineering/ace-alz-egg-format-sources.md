# ACE, ALZ and EGG source and licensing gates

English | [简体中文](../zh-CN/engineering/ace-alz-egg-format-sources.md) | [繁體中文](../zh-TW/engineering/ace-alz-egg-format-sources.md) | [日本語](../ja-JP/engineering/ace-alz-egg-format-sources.md) | [한국어](../ko-KR/engineering/ace-alz-egg-format-sources.md) | [Français](../fr-FR/engineering/ace-alz-egg-format-sources.md) | [Deutsch](../de-DE/engineering/ace-alz-egg-format-sources.md) | [Español](../es-ES/engineering/ace-alz-egg-format-sources.md) | [Português (Brasil)](../pt-BR/engineering/ace-alz-egg-format-sources.md) | [Русский](../ru-RU/engineering/ace-alz-egg-format-sources.md)

This page describes xdzip support for ACE, ALZ, and EGG, along with the public technical references and licensing restrictions behind those decisions. Reference files remain in `build/toolchain/references` and are not product dependencies.

## ACE

- Technical note: Marcel Lemke, *Technical information of the archiver ACE v1.2*, retrieved from `wdlkmpx/unace`, SHA-256 `F645C91348D5DCD560A19CA21DEF849D25C304EFFAACF65B03EFBB0A893E51F9`.
- Independent implementation: `droe/acefile`, commit `11ed076ae19e8228148731cfbc05f019a395b3b9`, BSD-2-Clause implementation license SHA-256 `AD376BD9695F0E355F5C523443ABF822BB896999A3252AAA614D313CC4F1F5B5`, implementation SHA-256 `BC701569AD8521964C62256472AB44976AC57FB46E52B147A21018BC96348F1F`.
- The implementation states that it reads ACE 1.0 and 2.0, including LZ77, DELTA, EXE, PIC, SOUND, passwords and volumes. Its license covers the Python implementation only and expressly does not claim rights over ACE technology.

The technical record is enough to define block headers, CRCs, stored members and the old LZ77 family. It is not a commercial clearance for the ACE technology, and the implementation's reference to WinAce and unace is not an independent interoperability corpus. The product decision is now permanent exclusion: xdzip will not implement or register ACE, and no ACE suffix, detector, MIME type or association may be added.

## ALZ

- Format specification: `alkegi/docs`, commit `36230c34d3056604cc63519e9855a79e894496b7`, CC0 license SHA-256 `F4E7F373B9B996950337E8D41A4A2939C2D90B7725E9BAF3D5084A22717AD328`.
- `alz.md` SHA-256 `CBD35E77AB53CFD08C0FF192FA2793438150E4935522608936B1A0942560E237`.
- The document specifies the ALZ and local-file signatures, variable-width sizes, CRC-32, UTF-8/CP949 names, Store, raw RFC 1951 Deflate and an ALZ-modified BZip2 stream. It also specifies PKWARE traditional encryption and split-volume layout.

ALZ supports ZipCrypto with Store, raw Deflate and ALZ-modified BZip2. The codec, runtime, CLI and association paths are covered by automatic tests. ALZ can read a same-directory volume set named `.alz`, `.a00`, `.a01` and onward. Opening any part selects the full set. Missing volumes prevent extraction. A CC0 document does not by itself prove that every implementation detail is free of third-party patent or trademark obligations.

## EGG

- Public format document: `alkegi/docs`, same commit `36230c34d3056604cc63519e9855a79e894496b7`, CC0 license above.
- `egg.md` SHA-256 `4CA2CB6E8FA9A4F40C30EDE05A5E977BE113A96E1527E28A7B1ED0836D8A43A3`.
- Reference module: `dterracino/UnEgg`, commit `f21e653b02f7ab467bbc16af879e68a48dabcb2b`, EGG specification PDF SHA-256 `0BB7E6F174CAFB9F6726D70B7DEE8DBF33C034717058B1B0EB2B372D9A8FBB37`.
- The UnEGG source license SHA-256 values are `9B012928756D9243CC549FA0A7D7B5742ED8F69B00A2BE1C964F42EF21F1D8D6` for the source package and `30F2E45148D43D7A77574403807C13AA359EE9ACE841A00B6A5348AD961423F0` for the module package.

The UnEGG license says commercial use requires ESTsoft approval, redistribution is non-commercial, and the module cannot be used to develop an EGG compressor. It also states that ESTsoft retains all rights. The module is therefore test-only evidence and cannot be copied, linked, or treated as a product dependency.

EGG reads Store, raw Deflate, BZip2, AZO and LZMA blocks in non-solid archives, including ZipCrypto and AES-128/256, LEA-128/256 profiles. Open any part of a same-directory EGG volume set. XDZip follows linked IDs recorded in the volume headers.

Solid EGG supports Store, Deflate, BZip2, AZO and LZMA. XDZip verifies the declared CRC of each block before publishing a selected file. Within a solid group, ZipCrypto, AES-128/256 and LEA-128/256 may protect different portions of the shared stream. One password must open all encrypted portions. The reserved global encryption field remains unsupported.

AZO v1 admits raw and range-coded blocks, including the x86 filter. Decoded blocks are limited to 64 MiB.

EGG resolves UTF-8 and declared Shift-JIS (932) or CP949 names. Relative names use the directory referenced by the file ID. If a name cannot be decoded or its parent cannot be resolved to an unambiguous directory, the entry stays visible and cannot be extracted.

ALZ and EGG independently validate container headers and resolve physical entries against their metadata snapshots. After admission, both use the same bounded reader for Store and raw Deflate. It checks the declared length and CRC-32 and accounts for input, decoded bytes and work across members.

## Required implementation gates

1. Keep these references outside the product tree and verify the pinned hashes before use.
2. Build independent complete samples for every admitted method. A header-only or Store-only sample cannot establish method interoperability.
3. Add container, runtime, CLI and desktop entries together, with unknown methods visible but without payload authority.
4. Keep passwords, volumes, solid state and special-object semantics disabled until their own source, security and cancellation tests pass.
5. Record the legal decision and sample identities in the issue before changing the public capability registry.
