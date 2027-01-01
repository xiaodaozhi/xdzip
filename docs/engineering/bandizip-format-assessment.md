# Bandizip format inventory and xdzip feasibility

English | [简体中文](../zh-CN/engineering/bandizip-format-assessment.md) | [繁體中文](../zh-TW/engineering/bandizip-format-assessment.md) | [日本語](../ja-JP/engineering/bandizip-format-assessment.md) | [한국어](../ko-KR/engineering/bandizip-format-assessment.md) | [Français](../fr-FR/engineering/bandizip-format-assessment.md) | [Deutsch](../de-DE/engineering/bandizip-format-assessment.md) | [Español](../es-ES/engineering/bandizip-format-assessment.md) | [Português (Brasil)](../pt-BR/engineering/bandizip-format-assessment.md) | [Русский](../ru-RU/engineering/bandizip-format-assessment.md)

This assessment compares the formats listed by Bandizip with xdzip’s implementation scope and identifies capabilities that require source, fixture and automated verification. The inventory is taken from the Bandizip product page and its format-help pages, checked on 2026-11-15:

- [Bandizip product page](https://www.bandisoft.com/bandizip/) lists: `7Z`, `ACE`, `AES`, `ALZ`, `ARJ`, `BH`, `BIN`, `BR`, `BZ`, `BZ2`, `CAB`, `Compound(MSI)`, `DAA(1.0)`, `DEB`, `EGG`, `GZ`, `IMG`, `ISO`, `ISZ`, `LHA`, `LZ`, `LZH`, `LZMA`, `PMA`, `RAR`, `RAR5`, `SFX(EXE)`, `TAR`, `TBZ/TBZ2`, `TGZ`, `TLZ`, `TXZ`, `UDF`, `WIM`, `XPI`, `XZ`, `Z`, `ZIP`, `ZIPX`, `ZPAQ`, `PEA`, `UU`, `UUE`, `XXE`, `ASAR`, `ZSTD`, `NSIS`, and `LZ4`.
- The same page states that Bandizip creates `ZIP`, `7Z`, `ZIPX`, `EXE (SFX)`, `TAR`, `TGZ`, `LZH`, `ISO`, `GZ`, and `XZ`; the longer list is primarily an extraction list.
- [Bandizip ALZ and EGG help](https://www.bandisoft.com/bandizip/help/how-to-open-alz-and-egg-files/) describes ALZ Deflate/obfuscated Deflate/BZip2 and ZipCrypto, and EGG Deflate/BZip2/LZMA/AZO with AES/LEA encryption, solid blocks and split archives.
- [Bandizip ZPAQ help](https://www.bandisoft.com/bandizip/help/what-is-a-zpaq/) describes ZPAQ as its own journaling archive format, and lists the compression methods Bandizip can handle.
- The [disk-image and other archive format source guide](disk-image-archive-format-sources.md) records the public-source, license, corpus and clean-room checks for DAA, ISZ, ZPAQ, PEA, BOND and J2J. BOND and J2J are not confirmed as current official Bandizip archive entries and remain historical leads only.

## Current xdzip disposition

The table uses the following meanings. **Admitted** means the current registry, runtime, CLI and desktop path have automated evidence for the stated profile. **Alias/profile** means the extension is admitted through an existing container only after content validation. **Candidate** means the suffix is useful as a future entry point but no decoder is claimed. **Blocked** means that the format cannot be admitted responsibly until a public, independently testable wire specification and compatible implementation or owned algorithm are available. **Excluded** means the project has explicitly decided not to support the format; it receives no registry entry or detector unless that product decision is revisited.

| Bandizip name | xdzip status | Defensible current scope or reason |
| --- | --- | --- |
| 7Z | Admitted | Independent Rust 7z backend, including the declared password, solid and split profiles. |
| ACE | Excluded | Product decision: permanently abandon ACE support; no decoder, detector, suffix, MIME or association entry will be added. |
| AES | Admitted | AES Crypt v0–v3, password and HMAC profile; this is the `.aes` envelope, not arbitrary encrypted archives. |
| ALZ | Admitted | ALZ supports ZipCrypto with Store and raw Deflate. |
| ARJ | Admitted | ARJ supports classic XOR, GOST-40, and both GOST-256 password profiles with Store and methods 1–4. |
| BH | Admitted | Read-only `BH 05 07` ordinary members, method 8 raw Deflate, exact sizes and CRC-32. Store, encryption, volumes and other methods are excluded. |
| BIN | Candidate | Extension is ambiguous across disk, executable and data formats. Detect only a validated inner format; never register generic BIN as an archive decoder. |
| BR | Admitted | Bounded Brotli stream and TAR.BR profiles. |
| BZ / BZ2 | Admitted | BZip2 single-file streams and the declared TAR.BZ2 aliases. |
| CAB | Admitted | Independent Rust CAB backend with Store, MSZip, Quantum, LZX and authorized cabinet sets. |
| Compound(MSI) | Admitted | Read-only CFB structure, storage/stream names and bounded raw stream copying for validated `.msi` content. MSI tables, embedded CAB interpretation, transforms, custom actions and installation remain outside the capability. |
| DAA(1.0) | Excluded | Permanently unsupported by product decision; no detector, codec, registry entry, reader or writer is admitted. |
| DEB | Admitted | Common `ar` envelope, control/data views and admitted compressed members. |
| EGG | Admitted | EGG reads Store, raw Deflate, BZip2, AZO and LZMA blocks in non-solid archives, including ZipCrypto and AES-128/256, LEA-128/256 profiles. Open any part of a same-directory EGG volume set. XDZip follows linked IDs recorded in the volume headers. Solid groups support the same compression and password profiles when all encrypted portions share a password. |
| GZ | Admitted | GZIP members, including concatenated streams and TAR.GZ. |
| IMG | Candidate | Ambiguous disk-image suffix. ISO/UDF admission is content based and does not imply generic IMG support. |
| ISO | Admitted | ISO9660/Joliet/Rock Ridge reading and ordinary ISO9660 + Joliet data-image creation. Only [ISO](iso-creation.md) images matching the XDZip data layout can be edited. |
| ISZ | Excluded | Product decision: abandon ISZ support; no detector, registry entry or key-handling work will be added. |
| LHA / LZH | Admitted | LHA levels 0–3, Store, LH1–LH7, LZS/LZ5, plus LH5 creation. |
| LZ | Admitted | Lzip v1 and TAR.LZ. |
| LZMA | Admitted | LZMA Alone and TAR.LZMA. |
| PMA | Admitted | PM0/PM1/PM2 read-only profiles with CP/M framing and CRC checks. |
| RAR / RAR5 | Admitted | Independent Rust RAR backend, including legacy, RAR5, RAR7 extensions, passwords, solid and split profiles within the declared scope. |
| SFX(EXE) | Alias/profile | ZIP SFX prefixes are validated by the ZIP reader. Generic executable extraction or execution is never granted. Owned Windows x64 Store/Deflate ZIP creation is available through the explicit `.sfx.exe` profile, without auto-run. |
| TAR | Admitted | TAR and filtered TAR.GZ/TAR.BZ2/TAR.LZMA/TAR.LZ/TAR.XZ/TAR.Z/TAR.BR/TAR.LZ4/TAR.ZST profiles as listed by the registry. |
| TBZ / TBZ2 | Alias/profile | BZip2-filtered TAR aliases. |
| TGZ | Alias/profile | GZIP-filtered TAR alias. |
| TLZ | Alias/profile | LZMA-filtered TAR alias. |
| TXZ | Alias/profile | XZ-filtered TAR alias. |
| UDF | Admitted | Create [UDF 1.02](iso-creation.md) data images. Existing UDF and hybrid images are read-only. |
| WIM | Admitted | WIM and SWM, Store, 32 KiB XPRESS/LZX, LZMS and single solid LZMS packs in ESD. Image labels can include name, architecture and version. The desktop lists images first and loads directories on selection. Root search and verification use a paged index of up to 8,388,608 entries. Large indexes require private temporary storage. |
| XPI | Alias/profile | ZIP content under the XPI suffix; content validation remains authoritative. |
| XZ | Admitted | XZ and TAR.XZ with LZMA2, declared checks and admitted filters. |
| Z | Admitted | Unix compress LZW and TAR.Z/TAZ aliases. |
| ZIP | Admitted | ZIP/ZIP64, AES-256 and supported volumes, methods and rewrite profiles. |
| ZIPX | Alias/profile | ZIPX is admitted for validated ZIP methods such as XZ; it is not a separate container implementation. ZIPX creation is not currently exposed. |
| ZPAQ | Excluded | Product decision: do not implement the ZPAQL virtual machine required by this solid, journaled format. |
| PEA | Admitted | PEA 1.x single volume or numbered set, UTF-8 and legacy names and PCOMPRESS0–3. Password support covers AES, Twofish and Serpent EAX at 128 and 256 bits, plus AES-128 HMAC-SHA1. Triple EAX also supports PBKDF2, scrypt and hybrid key derivation. Volume, stream and object integrity checks are supported. |
| UU / UUE | Admitted | Bounded UU/UUE envelopes with physical member and line validation. |
| XXE | Admitted | Bounded XXE envelope profile. |
| ASAR | Admitted | Ordered metadata, stored ranges and declared SHA-256 checks. |
| ZSTD | Admitted | Standard Zstandard frames and TAR.ZST/TZST profiles. |
| NSIS | Admitted | Browse, check and extract ordinary files from supported NSIS 3 Unicode installers. |
| LZ4 | Admitted | Standard LZ4 frames and TAR.LZ4. |

The inventory therefore does not justify adding generic handlers for `BIN`, `IMG` or `SFX(EXE)`. These names can describe executable, disk or installer data, and a suffix alone cannot establish an archive capability. XDZip identifies NSIS 3 Unicode installers by content and reads supported ordinary files without running installation scripts. The `.exe` suffix is excluded from drag and drop and system file associations. Compound(MSI) now has a content-validated CFB reader; the `.msi` suffix still grants no execution authority.

See [disk image and archive format sources](disk-image-archive-format-sources.md) for DAA, ISZ, ZPAQ, PEA, BOND and J2J. PEA is available in the documented conservative read-only profile. ACE, DAA, ISZ and ZPAQ are excluded by product decision. BOND and J2J are excluded because their identities as Bandizip archive formats are unconfirmed.

## Delivery plan

1. **Inventory and registry gate.** Keep one machine-readable entry per admitted profile in `specs/engineering/archive-formats.json`. Generate the Rust, C++, JavaScript and association consumers, then run both registry checks. Every new format gets a format contract and a corresponding acceptance paragraph.
2. **Wire contract before code.** Pin public source revisions and SHA-256 values, document header fields, name encoding, physical termination, methods, checksums, duplicate identity and resource limits. A reference tool is evidence only when it produces complete owned samples; a crash or a single Store sample is recorded as a limitation.
3. **Raw algorithm tests.** Implement the bounded reader independently of Qt. Cover empty and boundary payloads, every admitted method, exact input/output/work/memory budgets, cancellation, typed I/O, source mutation, truncation, trailing bytes, CRC and terminal poisoning. Unknown methods stay visible without payload authority.
4. **Container and product admission.** Add the codec crate, runtime weak/strong discovery, CLI list/test/extract, desktop labels and association fixtures. Verify frozen metadata and physical duplicate selection, then run the relevant automatic Qt and layout checks. No manual visual acceptance is needed for this research/format slice.
5. **Priority queue.** ALZ's conservative Store/raw-Deflate slice, EGG's non-encrypted, non-solid Store/raw-Deflate slice, the CFB/Compound(MSI) metadata slice, PEA's conservative stored profile and NSIS are admitted. ACE, DAA, ISZ, ZPAQ, BOND and J2J are permanently excluded by product decision. ZIPX creation remains excluded from the current writers. The [owned SFX writer](sfx-creation.md) is separately implemented and does not follow from read alias support.
6. **Release boundary.** Keep all candidate formats out of the public capability table until the codec, runtime, CLI and desktop evidence is complete. Record unsupported methods and reference-tool limitations in the issue rather than silently falling back to Store or a different container.

The current BH slice follows this plan. It is read only, has no password or volume path, and uses an independently bounded Deflate reader with mandatory CRC-32 and exact physical termination. The Compound(MSI) slice follows the same boundary: CFB FAT/DIFAT, directory-tree, mini-stream and cycle validation are independent of Qt, and raw streams are copied only after the immutable metadata snapshot matches. NSIS verifies readable file records and the installer CRC when present. No MSI installer behavior or NSIS installer behavior is executed.
