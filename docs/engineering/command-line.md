# Command-line runtime contract

English | [简体中文](../zh-CN/engineering/command-line.md) | [繁體中文](../zh-TW/engineering/command-line.md) | [日本語](../ja-JP/engineering/command-line.md) | [한국어](../ko-KR/engineering/command-line.md) | [Français](../fr-FR/engineering/command-line.md) | [Deutsch](../de-DE/engineering/command-line.md) | [Español](../es-ES/engineering/command-line.md) | [Português (Brasil)](../pt-BR/engineering/command-line.md) | [Русский](../ru-RU/engineering/command-line.md)

The CLI is an independent Rust host that calls format and secure I/O services through the same `xdzip-runtime`; it does not depend on Qt, QML, or a display session. 7z, RAR, CAB, ISO, and UDF continue to use bundled isolated workers and do not search PATH for alternative extraction tools. Platform and architecture follow the [support policy](support-policy.md). The standalone Linux CLI does not require X11; running requires system OpenSSL 3 and certificates, while building additionally requires libssl-dev and pkg-config.

Starting with `v0.2.0`, official releases provide standalone CLI packages on three platforms, and desktop packages include a private CLI. Earlier release assets do not change retroactively. See the [releases](https://github.com/xiaodaozhi/xdzip/releases) for downloads and the sections below and [release protocol](release-protocol.md) for source build, installation, and update boundaries. Implementation and acceptance progress are tracked in [#254](https://github.com/xiaodaozhi/xdzip/issues/254).

For a successful create or add, `data.output` is the final archive path, including any conflict rename. Split creation returns the first volume. All numbered siblings reserve the group name. Renaming preserves the ZIP or 7z extension. Explicitly skipping the entire output succeeds with one skipped archive, zero output parts and an empty output path. Cancellation retains exit code 130. Text and JSON test results follow the format’s declared check capabilities.

## Usage and output

```sh
xdzip --help
xdzip version
xdzip list archive.zip --json
xdzip volumes data.zip.002 -C output
xdzip volumes data.7z.001 -C output --volume-size 10MiB
xdzip add data.zip.001 notes.txt --save-as edited.zip
xdzip add data.zip.001 notes.txt --conflict overwrite --save-as revised.zip
xdzip delete data.7z.002 notes.txt --save-as cleaned.7z
xdzip rename data.zip.001 old.txt new.txt --save-as renamed.zip
xdzip recover damaged.zip --json
xdzip recover damaged.zip -C output --json
xdzip analyze archive.zip --json
xdzip diff old.zip current.zip --text --json
xdzip diff ./baseline current.zip --extract-to ./changes
xdzip find archive.zip "ext:txt,md -draft" --in docs --limit 20 --json
xdzip search archive.zip "invoice" --filter ext:txt --depth 1 --jsonl
xdzip duplicates archive.zip --json
xdzip sync archive.zip ./source --dry-run --json
xdzip sync archive.zip ./source --apply --proof PREVIEW_PROOF
xdzip extract archive.zip docs/ -C output
xdzip extract archive.zip --entry-id 3 -C output
xdzip extract archive.zip -C output --dry-run --json
xdzip extract archive.zip -C output --exclude-type log --strip-components 1 --new-only
xdzip extract archive.zip -C output --flat --update-only --dry-run
xdzip create backup.7z docs/ --level normal
xdzip create data.iso docs/
xdzip create data.udf docs/
xdzip add data.iso extra.txt --into docs
xdzip create portable.sfx.exe docs/ --level normal
xdzip create private.zip docs/ --encrypt --password-stdin
xdzip create project.zip docs --method zstd --level best
xdzip create notes.txt.bz2 notes.txt
xdzip create docs.tar.bz2 docs
xdzip create notes.txt.br notes.txt
xdzip create docs.tar.br docs
xdzip add backup.zip notes.txt --into docs
xdzip add protected.7z notes.txt --password-stdin
xdzip test backup.zip
xdzip update --check
xdzip update --download --output downloads
xdzip update --yes
xdzip update --status
xdzip gui archive.zip
```

**Extraction preview**  With no selection, preview the entire archive. You can also select files and folders, including implicit folders. The expanded scope is limited to 100,000 records. The estimate includes the full size of replacements and excludes filesystem overhead. Unavailable values appear as unknown. Extraction rechecks the source, destination and conflicts. Changes or interactive decisions can affect final paths. Custom output rules do not restore links.

`--dry-run`  Preview without writing files. Add `--json` for planned actions in `data.entries` and totals in `summary`.

| Option | Effect |
| --- | --- |
| `--exclude-type log,tmp` | Exclude extensions |
| `--update-only` | Replace existing files only |
| `--new-only` | Add missing files only |
| `--strip-components 1` | Remove leading path components |
| `--flat` | Put files in one folder |

Entries with no remaining components are skipped. Flat output omits empty folders.

`--output` is available with `update --download`. Managed installation uses a private cache and verifies the signed package digest on the source actually decoded. An interrupted `setup` can resume a matching registration or remove its orphaned registration file.

With no arguments or with `--help`, xdzip shows help. The `version`, `--version` and `--version-json` forms report identity from `VERSION.json` and the build's Git state. `--version-json` emits a standalone object with product, version, build, revision, dirty, component, channel, configuration, distribution, platform and architecture. For help and messages, use `--language zh-CN|en-US`. The default checks `LC_ALL`, `LC_MESSAGES` and `LANG` in that order, and uses Chinese when the selected value starts with `zh`. Public identifiers and error codes are English. `l`, `x`, `c`, `a` and `t` alias `list`, `extract`, `create`, `add` and `test`. Use `--` to pass literal file arguments.

With `--json`, stdout emits exactly one JSON object with fixed fields schema_version (1), command, status, error_code, data, summary, and warnings. Unknown sizes use null, including children sharing a compressed TAR stream; raw DEB ar members retain their exact packed sizes. List data includes format and entries; each retains id, path, display_name, size, packed_size, method, effective_method, directory, link, payload_supported, encrypted, and warning. path is the frozen effective name; invalid or unresolved names are null. display_name is for escaped display only. Task summaries include actual read, decoded, verified, committed, skipped, directory, and volume counts, retaining cleanup warnings and uncertain outcomes.

For WinZip AES, method is the ZIP header identifier and effective_method is the inner compression identifier when available. The effective_method field is null when the entry has no separate inner method.

Progress, errors, and interactive prompts go to stderr. JSON, nonterminal, or `--non-interactive` calls do not prompt. When a password or conflict decision is missing, cancel the waiting task, wait for cleanup, and return interaction_required. Exit codes are 0 (success or explicit handoff), 1 (failure, partial completion, or cleanup warning), 2 (invalid arguments), 3 (missing interaction, authorization, or installation conditions), and 130 (confirmed cancellation). Explicit skip is an executed policy; skipped counts remain separately reported. If cancellation is not accepted and commit has finished, retain the actual completion result.

<a id="归档行为"></a>

## Archive behavior

`search` returns the first case-sensitive literal hit per text file. Narrow the scope with `--in` and `--filter`. `--depth` allows 0 to 8 nested levels (default 0). In JSON, line numbers start at 1 and UTF-16 column offsets at 0. `duplicates` groups files by verified content without modifying them. Incomplete checks return 1.

`sync ARCHIVE DIRECTORY` previews copying local contents into an existing archive. Use `--apply` to write and `--overwrite` to replace changed files. Archive-only files stay unless you preview with `--mirror` and apply with `--mirror --delete`. Missing authorization returns 3. Pass the preview’s `data.proof` as `--proof` when applying to reject a changed plan.

For `search`, `duplicates`, `sync`, `find`, `diff` and `analyze`, choose `--json` or `--jsonl`. The latter emits one record per element of each top-level array in `data`. `type` names the array. A final `summary` record includes `exit_code` even for empty results. Errors without a report go to `stderr` in this mode.

`diff` compares files in baseline and current order. One side can be a directory. `--exact` reads paired files, `--text` adds bounded text changes and `--extract-to` verifies before extracting from the second archive. A read failure returns exit code 1 and prevents extraction. Limits per side are 20,000 files and 4 MiB for names. Exact reads allow 64 MiB per file and 512 MiB per comparison.

`analyze` reads index metadata for regular files. The JSON `data` matches the desktop report. `ratio_percent` is packed size divided by original size as a percentage. Missing values, unattributable shared sizes and ratios with a zero denominator are `null`. Rankings show up to 20 entries or groups. Additional folders and types are combined under `other` (up to 8192 distinct labels and 4 MiB of labels per dimension).

`find` uses the desktop search rules. `--in` restricts the folder. `--offset` and `--limit` page through matches. Use `id` to select a duplicate. Wildcards apply to `find`, while `extract` takes exact paths. [Search and filter entries](../user-guide/browse.md)

`list` returns physical records and preserves duplicates. `extract` accepts full, exact and case-sensitive effective member paths using forward slashes. Directories expand recursively and retain hierarchy below the root. A duplicate path returns `ambiguous_member`. Pass the numeric ID returned by `list`, starting at 1, using `--entry-id`. Repeat the flag for multiple IDs. Explicit paths or IDs that cannot be resolved fail before destination directory creation. Reading an archive from stdin and writing extracted contents to stdout are unsupported.

Either `--limit` or `--offset` enables pagination. Offset starts at zero and must be at most 1,000,000. With `--limit` alone the offset is zero. With `--offset` alone the limit is 128. Valid limits are 1–4,096. JSON `data` includes `offset`, `total` and nullable `next_offset`. `summary.entries` counts rows actually returned. Ordinary single-file ZIP/ZIP64 can index a million entries, while unpaged listing rejects totals over 100,000. Both modes budget 16 MiB for serialized JSON rows plus rendered text. Exceeding a limit returns `resource_limit` without partial rows. Page boundaries do not change physical IDs. See [large archive indexing](large-index.md).

extract defaults to the current directory. If `-C` names a missing directory, obtain authorization component by component from the nearest existing safe parent rather than unconditionally creating directories recursively. Destination, source identity, links, Unicode/case collisions, staging, verification, and commit continue to follow [safe extraction](zip-safe-extraction.md) and [filename encoding](filename-encoding.md). Extraction defaults to renaming on conflict. `--conflict ask|skip|rename|overwrite` selects a policy explicitly. `--allow-high-ratio` confirms only the high compression ratio and does not remove hard resource limits.

`create` chooses its profile from the output [suffix](format-registry.md) and requires the destination parent to exist. `--level store|fast|normal|best` is validated against the selected profile. Omit the level or choose `store` for plain TAR and ISO. LHA (`.lzh` or `.lha`) uses LH5 levels 1, 6 and 9 for `fast`, `normal` and `best`. ZIP and 7z support `--encrypt` and `--volume-size`; 7z also supports `--encrypt-names` and `--solid` subject to its profile. Volume sizes accept positive integer bytes or the `KiB`, `MiB` and `GiB` suffixes. Arguments unsupported by the selected profile fail before writing.

ZIP defaults to Deflate. Select **ZIP (Zstandard)** or use `--method zstd` for method 93. The recipient needs a compatible reader. ZIP SFX supports Store and Deflate only.

Repeat `--exclude` for each [creation rule](zip-creation.md). Quote patterns to prevent shell expansion. Invalid rules return `invalid_exclusion`.

```sh
xdzip create project.zip project --exclude "*.tmp" --exclude "cache/" --json
```

Passwords are passed only through hidden terminal input or one UTF-8 line from `--password-stdin`, removing line endings without trimming the password itself. Interactive encrypted creation requires confirmation twice. Reject plaintext password arguments; do not read password environment variables or write passwords to settings or logs. Length and zeroization follow the [password contract](password-extraction.md) and [creation contract](zip-creation.md).

`add` submits a host update and defaults to the archive root. `--into` selects an existing safe directory by archive-relative name. An exact matching path aborts the addition. Internal moves are a desktop operation. The CLI shares the [archive modification](archive-transfers.md) checks for eligible formats and records, input protection, temporary rebuild and final replacement. `test` checks the full archive without producing member files. JSON `data.check_kind` reports the strength of a completed check, as defined in [archive checking](archive-checking.md).

`test` reports progress in an interactive terminal. JSON `summary.physical_records` counts all records, including explicit directories and duplicate names. `summary.verified_records` counts only completed records, even on failure or cancellation. `summary.verified_files` excludes directories.

Each CLI operation owns an independent runtime and does not join desktop browsing sessions. Ctrl+C/termination signals request cooperative cancellation and wait for terminal state, cleanup, and runtime join; previously committed files remain. Shared-service submit_wait serially acquires only a short state lock and does not wait for queue capacity or change GUI nonblocking admission. Catalog pages contain at most 128 physical entries. SelectMembers count and name budgets retain existing limits; all requests bind immutable session identity.

<a id="构建与命令安装"></a>

## Build and command installation

```sh
python3 scripts/cli.py build
python3 scripts/cli.py test
python3 scripts/cli.py package --output build/package/cli
build/cli/bin/xdzip --help
```

This entry point uses the repository-pinned Rust, CMake, platform C++ toolchain, and existing isolated worker without requiring Qt. Windows packaging also requires the existing prepare-windows-runtime.py to prepare the pinned app-local VC++ runtime with its original license. Qt's unified build entry point also builds the CLI into a private cli directory without renaming the GUI executable, application icon, or association entry points.

The bundled macOS CLI executable is in `Contents/Helpers/cli/`. Its ordinary context JSON is in `Contents/Resources/xdzip-cli-context.json`, sealed by the application resource signature. The CLI finds this resource only in the fixed Contents/Helpers/cli layout and continues to verify schema, desktop kind, and the fixed GUI relative path. Missing markers are treated as portable identity; invalid markers are rejected. Repeated builds remove obsolete generated markers under Helpers; do not relax signature verification to address a layout error.

New desktop bundles also declare `worker_relative` in this context and share the desktop format worker. Only fixed platform-relative paths are accepted: the adjacent desktop worker on Windows, `Contents/MacOS/xdzip-native-codec` on macOS, and the build-adjacent or deployed `bin/` worker on Linux. A missing, linked or unexpected worker rejects the context without searching PATH or another copy. Legacy contexts without this field and standalone/managed CLI packages retain sibling-worker lookup. Explicit developer worker overrides retain precedence. Verify deployed lookup with `scripts/check-cli.py --default-worker`; ordinary test overrides alone do not establish it.

After unpacking a standalone package, run bin/xdzip, adding .exe on Windows. Run `bin/xdzip setup` to explicitly install a user-level stable entry point and versioned runtime directory. The Unix default entry point is ~/.local/bin; on Windows it is under xdzip/cli/bin in user LocalAppData. Management directories use platform user-data locations. --bin-dir and --install-dir explicitly override locations. Users add the directory to PATH themselves; the tool does not modify shell startup files. Existing entry points or registration files are never overwritten.

Managed identity requires a valid installation.json. A directory merely named versions without a registration file is still portable.

When removing a running Windows launcher, move the owned copy whose hash still matches into the private .xdzip-retired subdirectory of the same command directory. Registration is immediately removed and the result records retained_launcher. A later explicit setup reaps only copies in bounded receipts that still match their hashes and have exited. Modified files remain and are not overwritten. The CLI retained in the versioned directory can run setup again to restore registration.

The distribution field distinguishes source from release identity. An ordinary source build, even clean and built in Release configuration, supports check and download only. Automatic replacement requires a distribution identity marked by the dedicated Release pipeline, a valid managed installation, and an authenticated target signature together.

The desktop installer's Windows PATH option is unchecked by default and rejects conflicts with other xdzip commands. Mac/Linux may run setup from the desktop package's private CLI; it registers only the CLI inside the desktop installation and does not copy out a separately upgradeable core. `setup --remove` removes only hash-verified entry points and registration files owned by this tool. Version directories and recovery materials remain; user inputs and runtime directories that may still be in use are not deleted.

The stable launcher does not use shell escaping. On Unix it execs the actual CLI; on Windows it waits for the console child and forwards cancellation and exit status. The current runtime directory is selected by an atomic current.json pointer. Initial installation, new-version self-check, or file-commit failure must not produce an installed-success result.

## Updates, desktop handoff, and recovery

update targets the current installation. A standalone CLI updates only the CLI; a CLI bundled in the desktop package updates the entire desktop edition. --check queries, --download downloads and verifies, default operation installs after confirmation, and --status checks receipts and actual identity. --yes confirms only this update and does not replace system authorization. Portable, dirty, source, or unknown-identity builds allow only check and download. Standalone automatic replacement requires a managed, clean Release installation.

The CLI uses fixed public GitHub Releases, channel, and monotonic build rules. Three-platform CLI assets use separate cli-release.json and cli-release.json.sig; the embedded public key verifies raw bytes before size and SHA-256 checks. Missing signatures or untrusted keys provide only manual acquisition information; an invalid signature fails explicitly. The six-package desktop release.json does not include CLI entries, and older clients continue using the original protocol.

On Windows, `xdzip update --download --output` can save to an ordinary local NTFS directory with shared write permissions. XDZip verifies the package before publishing it with its manifest and signature. If any of the three names is taken, the download preserves the existing files. On macOS, an explicit download can also save to an eligible [shared local APFS directory](zip-safe-extraction.md#macos-shared-output).

Networking uses system certificates and reads standard proxy environment variables by default. --proxy selects a credential-free HTTP/SOCKS5 proxy; --no-proxy connects directly; --mirror selects an HTTPS prefix without credentials, query, or fragment. Original GitHub URLs, redirect hosts, response sizes, timeouts, and download budgets remain bounded. Network, TLS, offline, rate-limit, and no-compatible-new-version outcomes are reported separately; there is no automatic polling or retry.

Standalone updates stage in a user-owned private directory, safely extract through the same archive runtime, verify the complete fixed file inventory and each file digest, check product, component, local platform/architecture, and signed-manifest channel, and run the new version's --version-json self-check before switching the version pointer. Transactions are mutually exclusive and receipts bind target identity. Failure preserves the old pointer or explicitly enters recovery; do not fabricate automatic rollback.

Desktop check and download query only the main program's non-GUI installation-identity entry point; they do not create QApplication or consume installation receipts. Installation intent passes through the existing same-user single-instance channel, accepting only a bounded request directory and candidate version, not arbitrary commands, packages, or trust roots. Request/result files reuse Rust native directory authorization and safe commits. The desktop controller independently rechecks and matches the candidate, reusing About, installer, Sparkle, and the all-task join barrier. Desktop CLI tasks also hold installation-occupancy protection; installation cannot destroy them.

A terminal receiving accepted reports only handed_off. Actual installation and recovery depend on desktop receipts and actual running identity; downloading or handing off does not mean installed. Non-interactive mode rejects desktop installation requiring GUI or system authorization. See the [update contract](software-update.md) for installation security and native acceptance boundaries. Automated, native, and manual acceptance remain distinct.

The `.iso` profile creates uncompressed ISO9660/Joliet data images at level 0. Omit `--level` or use `--level store`. The Windows x64 `.sfx.exe` profile wraps Store/Deflate ZIP using the bundled sibling `xdzip-sfx.exe`. It rejects encryption, solid mode and volumes. See [ISO creation](iso-creation.md) and [owned SFX creation](sfx-creation.md).

UDF 1.02 data image, single volume, files below 4 GiB. Each name is limited to 127 UCS-2 characters and 255 UTF-8 bytes. No boot images. Only ISO images that match the XDZip ISO9660/Joliet data layout can be edited. Other ISO images and existing UDF images stay read-only.

## Checksums and manifests

SHA-256 is the default. CRC32 uses SFV. Other formats use a hex digest, two spaces and a relative path. A single folder becomes the root. Multiple inputs retain their names. Verification accepts an optional local root folder. UTF-8 manifests must omit absolute paths, parent traversal, links and duplicate names. Missing files or mismatches return 1. Only new manifests can be saved. Creation publishes the archive and manifest together without replacing existing files.

```text
xdzip hash -a sha256 -o SHA256SUMS photos
xdzip hash --check SHA256SUMS photos
xdzip hash --archive backup.zip --member docs/ -a crc32 -o docs.sfv
xdzip hash --archive backup.zip --check docs.sfv
xdzip create backup.zip docs --sha256
```

`--algorithm` / `-a`  `crc32`, `md5`, `sha1`, `sha256`, `sha512`, `blake3`

In the desktop checksum window, choose a detected manifest and start verification. A neighboring manifest checks only the open archive. An internal manifest checks the listed files relative to its folder. A match does not authenticate the source.

## Archive recovery

7z and RAR need a readable index. Only ordinary unencrypted files with matching sizes and CRC-32 are exported. Damage may affect later files in a solid stream. TAR reports structure up to the first error without exporting files because it lacks per-file checksums.

`offset` = `null` (7z, RAR, TAR).

Without `-C` the scan is read-only. With `-C`, specify an existing directory. A unique `Recovered` folder is created only if some files qualify. Cancellation leaves already committed files intact. Exit code 1 if nothing qualifies or a write fails. Check each result even on success.

`data.entries[]` — `offset`, `name`, `size`, `status` (`verified`, `unverified`, `failed`), `reason`, `output`.

`summary` — `verified`, `unverified`, `failed`, `exported`, `write_failed`.

[ZIP recovery](zip-safe-extraction.md)

`volumes` joins by default. `--volume-size` writes numbered parts (up to 1,024 parts and 24 GiB total). `-C` selects an existing folder. Use `--source-password-stdin` for a password. Name conflicts get a new name. Batch conversion and `volumes` process each source set once.

`add`, `delete`, `rename` (`--save-as`) Give a new base name without the part number. `--conflict overwrite` replaces matching files in the copy only. It cannot overwrite existing parts. Use at least two consecutive parts starting at .001 with equal sizes except for a possibly shorter last part. The copy keeps the part size and supported encryption settings. XDZip verifies all original files, decodes the rebuilt archive and reads back every part. It publishes the first part last and rejects existing destination sets.

## Entry edits and pipelines

`rename` changes one name in place. Use a new name without a path. `delete` removes entries from one folder, including all descendants of selected directories. Use exact paths or `--entry-id` in editable archives. Collisions and failed verification leave the original unchanged.

```sh
xdzip rename sample.zip docs/notes.txt readme.txt
xdzip delete sample.zip docs/readme.txt
xdzip list sample.zip --include "*.txt" --exclude "temp/" --jsonl
```

Repeat `--include` and `--exclude` with `list`, `extract` or `convert`. Matching is case sensitive. Exclusions win. A single star matches within a name and two stars span directories. Filtered output selects files only. Do not combine filters with exact selectors. No match writes nothing.

Use `-` as input for `list`, `find`, `search`, `duplicates`, `test`, `analyze` or `extract`. For `create` and `add`, use `--stdin-name`. Input needs temporary storage, is limited to 24 GiB and cannot share `stdin` with passwords. `extract --stdout` requires one regular file and `create -` requires `--format`. Binary output starts after verification. Diagnostics use `stderr`. Streaming output excludes `--json`.

```sh
xdzip create - --format zip --stdin-name data.bin < data.bin > data.zip
xdzip extract - data.bin --stdout < data.zip > restored.bin
xdzip batch jobs.jsonl --fail-fast
```

`list --jsonl` prints one record per entry. `batch` reads a JSON array of argument strings per `line` from a file or `stdin` without a shell, up to 1 MiB per `line`. Jobs commit independently in order. Prompts, nesting and commands using the streams are disabled. Each result adds `line` and `exit_code`. Success returns 0, mixed results 1 and cancellation 130. `--fail-fast` returns the first failing exit code.

```jsonl
["list","data.zip","--include","*.bin"]
["test","data.zip"]
```
