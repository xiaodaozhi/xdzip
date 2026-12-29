# Build and submit the Microsoft Store MSIX

English | [简体中文](../../zh-CN/market/windows/build.md)

Set `XDZIP_STORE_MSIX_NAME`, `XDZIP_STORE_MSIX_PUBLISHER` and `XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME` in the GitHub repository's **Settings / Secrets and variables / Actions / Variables**, using the values from **Product identity** in Partner Center. The workflow stops before building if any value is missing.

After the Windows Release build and package verification pass, the same run's `store-msix` job reuses the verified Windows runtime to create a separate Store MSIX. Download the `windows-store-msix-<package-version>-<attempt>` Actions artifact for the unsigned `xdzip-windows-x64.msix`, MSIX and runtime receipts, and native handoff receipt. The MSIX is not included in GitHub Release assets. Actions artifacts are downloadable by users with repository read access and are not private storage.

If the Store job fails, rerun the failed job in the same Release run to reuse its Windows build artifact. To package an existing commit on `main` separately, the manual [Windows Store MSIX](../../../.github/workflows/windows-store-msix.yml) workflow remains available. Use the published version without incrementing it solely for Store packaging.

## Automated publishing

Prepare an [R2 snapshot](../../engineering/marketing-archive.md). Restrict the GitHub environment `microsoft-store` to the `main` branch. Set its `XDZIP_STORE_PRODUCT_ID` variable to the 12-character Store ID and `R2_BUCKET` to the private bucket. Environment secrets include `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY` and the three Partner Center credentials below. Give the publishing workflow only the read-only R2 key. Set the repository variable `XDZIP_STORE_MONITOR=true` for scheduled verification.

On Windows with an existing local `build/store-api.local.clixml`, run `./scripts/configure-store.ps1 -Mode ci` and enter the read-only key ID and secret. The helper checks branch restrictions, sets the six secrets via GitHub CLI standard input and configures the bucket name and monitor switch. To set up the Microsoft credential in PowerShell 7, substitute both IDs in `Get-Credential -UserName 'TENANT_ID/CLIENT_ID' -Message 'Partner Center' | Export-Clixml -LiteralPath build/store-api.local.clixml` and enter the client secret value as the password. Keep credentials and upload URLs out of artifacts.

Select `publish_store` on a formal stable Release to authorize the [Store workflow](../../../.github/workflows/windows-store-publish.yml) after public download verification and MSIX packaging succeed. The option defaults to off. Candidates, prereleases and forks never trigger automatic publication. Reuse the same package after a Store failure. Dispatch manually only from `main`.

| Mode | Effect |
| --- | --- |
| `plan` | Read-only default. Compare listings for the current published build. Supplying a build run also checks the package. |
| `draft` | Upload and verify a new package and keep the draft. |
| `publish` | Submit a new package for certification and immediate publication upon approval. |
| `listing-only` | Submit changed listings for the already published version without replacing its package. |
| `resume` | Set `store_run_id` to a previous Store publish run. Verify the owned draft and original plan before continuing through certification submission. |

`release_tag` defaults to the latest stable tag. Set `release_run_id` to a formal Release or a standalone packaging run. After 30 days, rebuild expired artifacts as described above. `materials` resolves `latest` once or accepts a digest. Only `keep-existing` bypasses R2. Resuming pins the original snapshot and package. Never delete, take over or recreate unrelated drafts. Inspect server state if a timed-out create lacks an ownership receipt. Only use the API to edit API drafts.

CI manages description, short description, features, keywords and copyright under each locale's `text/`. It reads captions from `scenes.json` or `screenshot-captions.csv` and rejects conflicting copies. Use the eight approved `promotional/` images per source language in the order of `publication_scenes`. Historical four-image snapshots remain readable. Mixed counts across locales and shrinking a published eight-image listing to four are rejected. On a four-to-eight update, add the four new positions and upload only new or changed PNGs. Release notes come from that version's ten changelog sections on the workflow's main revision. Keep pricing, availability, branding and unmanaged fields. Compare original images for ten source markets and upload changed files only. Check every draft locale's order, relative paths, captions and fields against the intended submission before certification.

Once Partner Center reports `CommitStarted` for the verified submission, record the submission ID and workflow run in the release issue, mark the Microsoft Store delivery successful, and complete the release closeout when its other checks pass. End active Store follow-up at that point. `CommitStarted` means Microsoft accepted the submission for certification. Report public Store availability only after `Published` has been verified.

The [Store verification workflow](../../../.github/workflows/windows-store-verify.yml) tracks certification independently and verifies the published package, regional listings, and public image hashes, positions, and captions across ten source markets. Its CI-owned issue tracks public availability. Receipts last 90 days.

## Manual operations

Check the commit, package version and SHA-256 in `package-msix.json` and `windows-msix.json` before uploading the MSIX to Partner Center. Confirm that the package version is higher than the published Store version. Upload the package, wait for validation to finish, and then update the Store listings.

See the [Store materials guide](README.md) for listing fields and artwork.

When working in Partner Center, prefer the browser extension plugin for submissions, listing fields and material uploads. Use the computer use plugin when the extension does not support the required operation.

## Listing review and certification

1. Use the [locale rules and materials guide](README.md) to list the locales to update and their text and artwork sources. Confirm that the materials match this version; existing images may be retained when still accurate. Use the eight 1920 × 1080 combined promotional images per language from the reviewed R2 snapshot.
2. For each target locale, check the description, release notes, product features, short description, keywords and other fields required for the submission. Verify the artwork language and keep the eight desktop screenshots in this order: **1. Welcome, 2. Create archive, 3. Image preview, 4. Workspace, 5. Dual pane, 6. Full-text search, 7. Extraction preview, 8. Integrity check**. Keep each caption paired with its image. When reusing materials across a language family, confirm the mappings for Simplified Chinese, Traditional Chinese and other languages.
3. Use a full-field CSV for bulk imports. Pilot new import behavior on a small number of locales, then verify intended changes and existing fields before expanding it. A previous import with only caption rows cleared product features and keywords and left the captions unwritten. Restore and recheck any lost data before submitting.
4. Save in batches and record completed locales, failures and remaining work. Confirm that each save succeeds before moving to the next batch. After a timeout or interruption, read the actual state before correcting and resuming, so captions are not assigned to the wrong images.
5. After the last save or import, run the applicable readback check below for the exact draft. Certification requires exit code `0` for the full locale set. A missing locale, unreadable response, wrong image count, different order, or mismatched image or caption stops submission. After it passes, check the package version, validation status and publishing choice, then submit for certification. Confirm that the page enters certification and report later progress from its actual status.

For manual publishing, select **Publish now** after certification. Microsoft signs and distributes the package, and the installed Store build can then be checked on Windows.

At closeout, record the published package version, listing verification results and any known limitations in the GitHub issue. If the maintainer decides to end follow-up on a Store discrepancy, record the decision and close the issue during the current cycle according to the [issue closeout rules](../../engineering/repository-hygiene.md#issue-closeout).

## Bulk listing updates

The legacy CSV generator still prepares the original four scenes. For an eight-scene update, use the R2 automated plan above rather than a legacy CSV; the API readback command accepts four or eight contiguous caption positions.

The [locale map](../../../specs/marketing/windows-store-locales.json) records the 337 observed listings by source language. Reconcile any difference against the draft export and the Partner Center language selector before changing the map. The generator also checks the source languages against the MSIX manifest and the marketing specification.

Export the entire draft to a UTF-8 CSV and keep that file for recovery. Use the [listing generator](../../../scripts/prepare-windows-store-listings.py) with the verified MSIX. It preserves all populated field rows, default values and properties it does not own. For a full listing, supply `--release-notes` with the corresponding MSIX release notes keyed by the ten source locales. `--materials` optionally verifies the source artwork in a reviewed export against its manifest. The plan records the changes and input hashes under `build/`.

```sh
python scripts/prepare-windows-store-listings.py prepare --baseline build/store-before.csv --package build/xdzip-windows-x64.msix --release-notes build/store-release-notes.json --output build/store-listing-update
python scripts/prepare-windows-store-listings.py verify --baseline build/store-before.csv --intended build/store-listing-update/listing.csv --actual build/store-after.csv --product-id STORE_PRODUCT_ID --submission-id DRAFT_SUBMISSION_ID
```

Import the generated `listing.csv` into the draft. The default updates text and captions using the screenshot URLs in the export. To update only captions, add `--images-only`. This option still includes all field rows in the CSV. To pilot an update in a few locales, add `--only` with their locale codes. If the artwork changes, upload the four reviewed promotional images for each affected listing, check the images and their order, then export again before generating the text and caption update. Use a fresh export as the baseline for each operation and resolve any locale mismatch or missing image URLs before generating the CSV. Keep the output CSV and JSON in the local work directory.

The [three-locale draft pilot](https://github.com/xiaodaozhi/xdzip/issues/440) confirmed that the full-field CSV preserved existing listing data and saved a changed caption. With `--reuse-source-urls`, Partner Center saved four new URLs for `fr-ca`, which served the same images as `fr-fr`. The exported URLs for `zh-hant-hk` and `zh-hans-sg` stayed the same. Keep URL reuse limited to draft experiments. Verify the actual images and their order when testing this option, since the exported URLs alone do not show which images are displayed.

Re-export after the import. Put each image reference and caption in matching `DesktopScreenshot1` through `4` and `DesktopScreenshotCaption1` through `4` slots. Use `verify` to compare all CSV fields and read the same draft through the MSIX API. The check includes locales omitted from the upload. CSV slots can retain their original values while the portal displays a different order. For a draft edited in Partner Center, reorder affected cards by dragging them, save, reopen the listing to verify the order, and run the check again using a fresh export. [Microsoft's import and export guide](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/import-and-export-store-listings) and [screenshot ordering guide](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images) describe these operations.

## Submission API and independent verification

The Windows Store submission API requires a [Microsoft Entra application associated with Partner Center](https://learn.microsoft.com/en-us/windows/uwp/monetize/create-and-manage-submissions-using-windows-store-services#how-to-associate-an-azure-ad-application-with-your-partner-center-account) with the Manager role. For an individual developer account without an associated tenant, confirm eligibility with [Microsoft Store developer support](https://learn.microsoft.com/en-us/windows/apps/publish/partner-center/open-a-developer-account#need-help-contact-us) before setting up a tenant or application. The CSV workflow can be used while API access is being evaluated.

Load `PARTNER_CENTER_TENANT_ID`, `PARTNER_CENTER_CLIENT_ID` and `PARTNER_CENTER_CLIENT_SECRET` from protected storage for `verify` and `api-report`. For an API update, use the full intended listing CSV, prepared before the write, as the reference. Put all desktop `Screenshot` entries in the intended order in each `baseListing.images` array. Read back the exact draft before committing.

```sh
python scripts/prepare-windows-store-listings.py api-report --export build/store-listing-update/listing.csv --product-id STORE_PRODUCT_ID --submission-id DRAFT_SUBMISSION_ID
```

Both checks compare the count, uploaded filenames and matching captions in the API's actual array order. Keep `<scene>-1920x1080.png` filenames in the `publication_scenes` order. Historical four-image listings use the first four. The API reports image metadata. Verify the PNG content and language against the reviewed materials when changing the artwork. To replay a raw MSIX GET response for diagnosis, pass `--submission-json` instead of `--product-id`. Release acceptance uses a fresh readback after the final edit.

The report also checks region codes and text and records whether the API reports `runFullTrust`. Check inputs with the read-only plan first. Reserve real writes for authorized releases. Only resume a pending API draft with a matching ownership receipt. The top-level `msstore publish` command can replace a pending draft. [Microsoft's submission API guide](https://learn.microsoft.com/en-us/windows/uwp/monetize/manage-app-submissions) and [CLI commands](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/commands) describe the available operations.
