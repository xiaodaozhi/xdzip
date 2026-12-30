# Synchronize the latest marketing assets

English | [简体中文](../zh-CN/engineering/marketing-archive.md)

## Publishing snapshots

Review a complete local export and push it to a private Cloudflare R2 bucket. Store CI only reads R2. Google Drive is optional for browsing and backup. Maintain separate manifests per platform. Keep images, ZIP files, credentials and export directories out of Git.

Enable R2 in the [Cloudflare dashboard](https://dash.cloudflare.com/). Create a private default-jurisdiction bucket named `xdzip-assets` and keep public access disabled. Under R2 Overview / API Tokens / Manage, [create two sets of S3 credentials](https://developers.cloudflare.com/r2/api/tokens/) scoped to this bucket. Use Object Read & Write locally and Object Read only for Store publishing. Save the Account ID and both pairs of Access Key ID and Secret Access Key. Avoid global API keys.

Use PowerShell 7 at the repository root with the project Python environment. Run `local` once to store the writer credential in local CLIXML encrypted for the current Windows user. Use `load` in subsequent sessions. Other platforms can set `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` and `R2_BUCKET` in the process. Use Python 3.11 or newer.

```powershell
$python = './build/toolchain/desktop-tools/Scripts/python.exe'
& $python -m pip install --require-hashes --only-binary=:all: -r scripts/store-requirements.txt
./scripts/configure-store.ps1 -Mode local
$source = 'build/store-listing/approved-windows'
& $python scripts/store-assets.py diff --platform windows --input $source
& $python scripts/store-assets.py push --platform windows --input $source
& $python scripts/store-assets.py pull-all --output build/store-listing/restored
```

Replace `$source` with the export directory. `push` and `archive` require ten languages with eight screenshots and eight promotional images each, Store copy, backgrounds, feature illustrations, and the banners, icons, posters and square art under `branding/`. Linux also requires the shared `snap-store/featured-banner.png`. The tool reuses identical objects and reads back the new snapshot manifest and all files. After verification, `push` conditionally advances `latest.json`. Use `--expected-latest` with the prior snapshot digest to pin the reviewed starting pointer. Use `--allow-removals` only after reviewing removals. Older snapshots remain available.

If a Windows capture review export lacks branding and backgrounds, render a separate artwork export and combine the two checked exports for upload. `prepare` keeps the review export's screenshots, copy and capture receipts and stops if an existing artwork path has different content.

```powershell
node scripts/build-windows-store-assets.cjs --backgrounds-only --output build/store-listing/windows-artwork
& $python scripts/store-assets.py prepare --platform windows --input $source --artwork build/store-listing/windows-artwork --output build/store-listing/windows-complete
```

`pull-all` restores complete materials to one new directory organized by platform and language. It preserves all asset categories and platform checksum files. To restore a single platform use `pull --platform windows --output build/store-listing/windows-restored`. The tool follows `latest.json` when present. For macOS or Linux without a pointer it uses the most recently archived complete snapshot. To restore a historical snapshot or an export reconstructed from the Store listing, use `pull --snapshot` with its 64-digit digest. That option restores the chosen snapshot as archived. Use a new output directory.

If only previous promotional artwork and live copy are available, run `./scripts/configure-store.ps1 -Mode partner` and `python scripts/store-bootstrap.py --product STORE_PRODUCT_ID --images build/approved --output build/store-listing/approved-windows`. This read-only procedure matches local artwork against public original hashes, imports published copy and captions and requires zero regional differences. This export is for submission only. Keep native captures, branding and render provenance separately. See [Store publishing](../market/windows/build.md).

Use `archive --platform windows --input $source` instead of `push` to create an independent snapshot and preserve `latest.json`. Both commands and Store initialization use the same per-platform R2 write lock. Use these commands for uploads so that expiry cannot race with a writer reusing an existing object.

## Retire expired material

After `push`, `archive`, or Store initialization commits a new upload, it checks the uploaded platform under the same write lock and removes content-addressed objects that are at least 30 days old and referenced by no snapshot. The upload reports how many objects and bytes were removed. If cleanup stops, the committed upload remains available and the error identifies its snapshot. Resume using a fresh cleanup plan or the next new upload.

Run a preview locally to inspect exact keys, resume interrupted cleanup, or explicitly retire a snapshot. To retire an obsolete snapshot, pass `--retire` for each reviewed 64-digit snapshot digest. Confirm the snapshot has no remaining external users and restore it with `pull --snapshot` first if you still need an offline copy. The latest pointer and newest dated snapshot remain protected. A retirement removes the manifest. Its payloads can only become deletion candidates after retirement, and remain protected while any retained manifest refers to them.

```powershell
./scripts/configure-store.ps1 -Mode load
$python = './build/toolchain/desktop-tools/Scripts/python.exe'
$plan = 'build/store-listing/macos-retention.json'
& $python scripts/store-asset-retention.py plan --platform macos > $plan
# Inspect the plan, then run explicitly when ready.
& $python scripts/store-asset-retention.py apply --platform macos --plan $plan
```

Set `--min-age-days` on the preview to change the age for that manual plan. Keep the complete JSON and generate a new plan if the inventory has changed or an operation stopped midway. Apply takes the write lock, checks the account, bucket and full inventory again, and verifies each deletion. An unrecognized manifest or a missing object referenced by any manifest stops cleanup. Pause legacy or manual bucket writers before running uploads or cleanup because they do not participate in the lock. After a crashed writer, confirm it has stopped before releasing its lock with `unlock --platform macos --token TOKEN_FROM_LOCK_ERROR`.

The lock uses conditional writes. R2 makes listings and deletions visible immediately. [R2 conditional writes](https://developers.cloudflare.com/r2/api/s3/conditional-operations/) and [consistency model](https://developers.cloudflare.com/r2/reference/consistency/).

## Initialize Windows assets remotely from the published listing

For the first upload you can use a mobile browser. This restores published promotional images, captions and managed listing copy. Keep separate backups of native captures, branding and render provenance. Use the incremental sync above for subsequent updates.

1. In GitHub Settings → Environments create `store-assets-init` restricted to the `main` branch. Set the environment variable `R2_BUCKET` to the same private bucket as `microsoft-store`. Keep the publishing environment read-only for R2.
2. Under Environment secrets in `store-assets-init`, add `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID` and `R2_SECRET_ACCESS_KEY`. Use Object Read & Write scoped to this bucket, preferably with a short expiry. Keep credentials out of workflow inputs, comments and chat.
3. Obtain the snapshot SHA-256 for the reviewed Windows export, for example from the `snapshot` field of `diff` above. In Actions choose [Initialize Windows Store assets](../../.github/workflows/windows-store-initialize.yml) on `main` and enter this digest as `snapshot`. The default preview downloads original artwork from Microsoft and checks the digest without a writer credential.
4. Run again with `initialize` selected. The first job checks the published submission, regional copy and captions. A separate job restores the public PNG files, checks the destination account, bucket and complete snapshot digest, creates missing objects and reads back each file. A different existing snapshot blocks initialization. Repeating the same snapshot verifies it again. Neither job creates or submits a Store draft.
5. Run [Store publishing](../../.github/workflows/windows-store-publish.yml) for the corresponding published version with `plan` and `latest`. Check for zero changes and delete the three temporary secrets from `store-assets-init`. Revoke any dedicated one-time token in Cloudflare as well. Retain the read-only credentials in the publishing environment.

## Optional Google Drive backup

Store the latest completed export directly in the primary Google Drive account under `xdzip/assets/windows/`, `xdzip/assets/macos/`, or `xdzip/assets/linux/`. Keep the export's language and asset-category directories, filenames, capture provenance, `manifest.json`, and `SHA256SUMS.txt`. Do not upload ZIP archives or create version directories. A background-only export contains no real screenshots; a capture export may include only a subset of languages. See the [Windows capture guide](../market/windows/capture.md) and [macOS and Linux guide](platform-marketing.md).

The local export does not connect to Drive. To synchronize it, use the connected Google Drive app and the intended account. For each platform:

1. List the existing folder tree, including all pages. Save an inventory under `build/` as JSON with a `files` array of objects containing `path` (relative to the platform folder) and the observed Drive file `id`. Stop on duplicate names within a folder. Download the last completed platform `manifest.json` under `build/` if present. Never infer an ID from a name.
2. Create a plan with the actual local export directory, observed inventory and previous manifest:

   ```sh
   python3 scripts/plan-marketing-sync.py --platform macos --input build/macos-marketing --remote-inventory build/drive-inventory.json --previous-manifest build/previous-manifest.json > build/marketing-sync-plan.json
   ```

   For an empty platform folder omit `--previous-manifest`. The command validates the export against its SHA-256 inventory and refuses to replace files not identified by the previous manifest. It emits `create`, `update` and `trash` operations and required directories; it does not upload or delete anything.
3. Create missing directories, then execute data-file creates and in-place updates with the observed file IDs. Do not create a second file with the same name. After all data uploads succeed, move obsolete files listed in the previous manifest to Trash; leave unrelated files alone. Only then update `manifest.json` and `SHA256SUMS.txt` in that order. If anything fails, stop, relist the affected folders and resume from observed state rather than blindly replaying creates.
4. List every affected directory and compare names, file IDs and sizes with the export; read back the manifest and checksum text. Verify remote hashes when the connector exposes them. Drive updates multiple files separately, so a reader may see a partial update while it is running; publish the final manifest only after data operations finish. Do not claim that size checks prove remote byte hashes.

To sync a later capture set, ensure it is the intended complete current export: files recorded in the previous manifest but absent from the new one will be removed. Do not commit generated files or Drive inventory to Git. Run `python3 scripts/test-plan-marketing-sync.py` for the focused planning checks.
