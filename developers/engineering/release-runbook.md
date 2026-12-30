# Release runbook

English | [简体中文](../zh-CN/engineering/release-runbook.md)

Cross-platform stable releases and prereleases use [release protocol v1](../../docs/engineering/release-protocol.md), freezing source by complete tag and assembling six platform package types, update materials, notices, licenses, SBOMs, and deployment/verification materials in a draft. Releases do not generate or attach corresponding-source archives. Routine releases and acceptance do not run the source-delivery collector; it may be used for local review only when the user separately and explicitly requests source collection. Each platform builds once in a manual Release run. Package verification, signing, publication, and public download checks use artifacts from that run. Complete the matching preflight before creating the tag. After all checks pass, stable is a normal Release marked Latest; alpha/beta/rc are Pre-releases. Redownload retained attachments and verify hashes after publication. Explain unperformed manual acceptance within the candidate's actual scope; automation does not replace its conclusions.

Development acceptance, [release license review](../qa/release-review.md) and release execution are recorded separately. License conclusions bind the actual candidate. Before publication, resolve concrete gaps in provenance, notices and applicable source and replacement obligations.

## Choose the minimum release runs

The Release workflow builds Windows x86 in a separate Windows job when the frozen source contains its release entry point. To verify this job on a branch, dispatch Release with `candidate=true` and `windows_x86_probe=true`. It compiles the full i686 Rust test suite before any Qt rebuild, checks the pinned Qt Network and image security builds, and verifies packages and update fixtures on a disposable runner. The x86 installer uses its own install directory and registry identity. Its signed desktop and CLI manifests are `release-windows-x86.json` and `cli-release-windows-x86.json`. This job verifies 32-bit binaries on Windows x64. Explorer extensions and Microsoft Store packages use the x64 build.

Before dispatching a long release or pre-release workflow, check the intended outcome, the actual entry points and their default inputs, and existing runs, source revisions, package identities, environments and evidence. Record the necessary checks and any remaining risk in the release issue. Reuse evidence whose identity, environment and coverage still apply; do not turn optional diagnostics, previous recommendations or an executor's preference into release gates.

For an authorized ordinary release, complete the applicable local preflight and reviewed notes, freeze the version and dispatch **one formal Release run directly**. Do not first run the complete `candidate=true` rehearsal, a separate three-platform packaging workflow or another equivalent full build merely for confidence, habit, or to confirm that the formal run is likely to pass. The formal run itself builds and verifies all required platforms before signing and publication. Investigate known risks first with the smallest checks that cover the actual entry point and inputs.

A separate candidate rehearsal is allowed only when the user explicitly requests it, an applicable specification requires it, or a concrete change or failure creates a risk that the required targeted checks cannot resolve. Before starting it, record the specific condition, its scope, why smaller checks are insufficient and whether a formal release is intended. A rehearsal is not release approval and must not be added as a new default prerequisite.

The current workflow cannot promote another run's candidate packages into a formal release: formal verification, signing and publication accept artifacts from their own run. Check this limitation **before** selecting a rehearsal. A successful rehearsal can supply applicable evidence, but it cannot replace verification of the actual formal packages or eliminate the formal run's builds. Do not start a rehearsal first and then discover that this rule forces a second full build. Cross-run promotion requires a separately implemented and verified workflow; do not bypass same-run identity, package hashes, signatures, licensing review or release authorization to avoid repetition.

When a job fails, preserve its logs and passing artifacts, diagnose the affected boundary, and first rerun the failed job within the original run when its frozen source and inputs remain valid and the workflow supports it. If changed source, configuration, environment, missing artifacts or another actual constraint invalidates that retry, explain the reason in the issue and rerun the affected checks using a suitable new run. Never mix artifacts from different commits or runs in violation of the handoff contract, and never treat a failed or unperformed check as passed.

Each platform runs native session checks in a separate job using the compiled runtime from that same release run. If a session job fails, rerun that job after the run stops; it restores the existing handoff instead of rebuilding the application. The signing and candidate-assembly gates require the session result and verified package to match the current build receipt. If a native build is rerun, rerun the affected package verification and native session job against the new build before proceeding.

## Recover a release stage

Use matching workflow and frozen source revisions that both support receipt schema 3. Older tags lack the new preflight and handoff code. Keep their original workflow and receipts together.

1. After source resolution, `licenses` checks every text before native and contract builds. Reproduce with `python scripts/preflight-qt-licenses.py`, then repeat with `--offline`. The Ubuntu cache key combines `qt-license-v1-` and the hash of `scripts/qt-license-sources.json`. The manifest includes Qt version and upstream commits. The texts are platform independent. Every consumer checks the same-run artifact by ID and recomputes each SHA-256. A missing file on a hit, an unexpected entry or a bad digest blocks the build. Preserve the error, investigate the pin and quarantine a confirmed bad cache before a fresh preflight. Never copy new hashes from a failing response.
2. For transient HTTP or connection failures, inspect the license ID, attempt and status. The downloader tries up to four times per text, with 1, 2 and 4 second backoff, honoring longer Retry-After delays within a 90 second retry budget. The job has a ten minute limit. Retry an exhausted transient failure at `licenses`. Investigate permanent failures such as 404 before retrying.
3. Each native job builds, tests and packages the desktop once. Its own package verification and native sessions can then run in parallel. Inspect job creation, start and step timestamps separately. A queued Intel runner has no test result. For a started job, inspect the failing browser or shell group and its log. Keep real native sessions, all cases, 150 second browser and 90 second shell group limits and the separate Cocoa checks. Retry the affected session job in full. A build retry requires both checks again on that platform even if the bytes match.
4. Record the run ID, per-platform producer attempt, artifact IDs and receipt hashes. A later consumer attempt may reuse an earlier successful producer in this run. Assembly and signing require twelve distinct artifacts from successful jobs and the additional x86 acceptance artifact when Windows x86 is enabled. Each platform must agree on repository, run, revision, version and build, architecture, Rust channel, license pins, Qt and build fingerprints, producer attempt and package hash. The gate also checks the session archive identity and replays coverage checks on the hashed report. Package collection checks every asset. Missing, replaced or expired IDs require recovery from the affected producer. Never substitute diagnostic artifacts or another run.
5. Retry signing, publication or public verification at its own failed boundary after checking the draft and public state. Preserve existing update signatures, public asset checks, Snap verification and the Store handoff. Never replace published bytes. A candidate retry probe can exercise the Windows verification boundary before a separately authorized formal run.

### Retry standalone CLI packaging

The native producer still builds the CLI, runs its full test suite and checks the executable identity and worker hashes. After desktop packaging, `cli.py stage-package` collects those binaries, the tested report, notices from the locked offline Cargo graph and, on Windows, verified app-local runtime files. The handoff covers every staged file. The producer sends the package and session receipt SHA-256 values through separate job outputs. The formal consumers must match the appropriate output before extraction. The diagnostics workflow can unpack the archived session for investigation only and cannot issue an acceptance receipt.

On the same platform, `release_handoff.py finish-cli` rechecks the producer, input inventory, identity, required programs, notices and report before creating the standalone archive and receipt. The original install and package checks still run. A failed archive or verification step can retry its verify job on a fresh checkout, using the original artifact ID and receipt hash without rebuilding. A missing or corrupt handoff requires producer recovery. Never rerun over a partially packaged tree.

Only the CLI packaging inputs use relative paths independent of the original workspace. The desktop CMake/Ninja build, tests and deployment stay on their producer. Session restoration still requires matching original workspace and SDK paths. Keep the original toolchain fingerprints for each build. Changing the toolchain requires a new producer and new verification.

## Optional private dependency mirror

The default is off. This is a private cache of reviewed original bytes. It cannot authorize a release. The [R2 S3 API](https://developers.cloudflare.com/r2/api/s3/api/) supports atomic create-only PUT. Use the existing private `xdzip-assets` bucket and the fixed prefix `ci-cache/`. Every byte object has one content key shared across runs. Keep original Store paths and receipts separate from the cache. Cache only reviewed dependencies. Exclude signing material and application builds. Confirm upstream caching terms before seeding. Keep public access disabled.

- Use [bucket-scoped tokens](https://developers.cloudflare.com/r2/api/tokens/). Use the existing bucket-scoped writer on a trusted maintenance machine or in the explicitly dispatched main-only license seed job. The script only writes with `If-None-Match: *` and rechecks collisions. The service's writer role is broader than the script. Pass it only to the seed step. Use a separate Object Read only token for consumption. Do not put secrets on the command line.
- In a clean Python 3.11+ virtual environment run `python -m pip install --only-binary=:all: --require-hashes --no-deps -r scripts/ci-r2-requirements.txt`. Run `python scripts/test-ci-r2.py` offline. The operator supplies the account ID in `XDZIP_CI_R2_ACCOUNT` and the dedicated seed pair in `XDZIP_CI_R2_SEED_KEY` and `XDZIP_CI_R2_SEED_SECRET`. After a reviewed normal preparation, run `python scripts/ci_r2.py --mode seed --scope licenses` or `--scope native` only for approved inputs. Only present, hash-verified files are seeded. Review absent-local counts. The main-only [R2 dependency cache](../../.github/workflows/dependency-cache.yml) dispatch seeds only pinned licenses, then checks every hit from a fresh checkout using the existing read-only bucket role.
- Enable reads with repository variable `XDZIP_CI_R2_READ=true`. For an automatic formal dispatch on main in this repository, with the frozen revision equal to the dispatch SHA, only the reader step receives the existing read-only R2 credentials from the protected `microsoft-store` environment. That environment only accepts main. The cache jobs do not create deployments. Candidate and forced-cold runs bypass R2. Disable the reader variable to stop reuse. For a local read replace `seed` with `read` and use the read-only credentials.
- To fill the cache automatically, set `XDZIP_CI_R2_FILL=true` and reuse the bucket writer from the existing main-only `store-assets-init` environment. No prefill is required. A trusted formal main dispatch fills after successful upstream validation. An isolated job checks the staged inputs and writes new keys only. When R2 is unavailable, release stages continue. Integrity failures reject the cache input. The supported inputs are pinned license texts, Cargo crates and Qt source archives already present, plus reviewed Qt SDK archives when `XDZIP_CI_R2_QT=true`. Python wheels and compiled Qt and Sparkle dependencies do not use this fill path. Compiled dependency reuse continues through existing Actions artifacts.

- A canonical manifest binds source URL, version, type, size and reviewed SHA-256. Content keys use SHA-256 alone. The local pin and per-type size cap remain authoritative. Missing credentials, optional SDK setup failure, absent manifest or service outage leave upstream preparation in charge. Each request gets up to three tries, with a shared 90 second read budget and a three minute step timeout. Bad content, missing referenced objects or mismatched manifests fail closed. Investigate the producer and pin before recovery. Never rewrite the pin to accept cache bytes.
- The native scope covers Qt source submodules and crates.io archives in the standard sparse registry cache. The license scope fills only a cold license cache. Qt SDK archives have a separate opt-in. Never share extracted SDKs or compiled binaries across architectures. Keep existing validated Qt Network, ImageFormats and Sparkle producer and toolchain checks. General Python packages without wheel hashes, apt indexes, signing inputs and Store data are excluded.
- Inspect per-platform JSON for hit bytes, local files, misses, unavailable lookups, hit ratio and elapsed seconds. These measure the mirror, excluding subsequent upstream traffic. Budget 3–5 GB for growth against roughly 2.4 GB per cold four-host run. Plan retention by referenced digest, current and rollback pins and active run windows. Review unreferenced objects and orphaned writes separately before authorized cleanup. This script has no deletion or lifecycle operations.

### Qt 6.8.2 archive pilot

1. Confirm Qt terms, entitlement and internal retention rights first. Keep the bucket private to entitled builders. Check the Qt `.mirrorlist` path, byte count and SHA-256 for each of the 22 original URLs in `scripts/qt-sdk-archives.json`. On a trusted maintenance host run `python scripts/qt_sdk.py` and compare both official Updates.xml packages and all records by URL against the lock. Stop on differences, missing metadata or custom extraction paths. Never auto-refresh pins.
2. Prepare with aqtinstall 3.3.0 without writer credentials. For example run `python -m aqt install-qt linux desktop 6.8.2 linux_gcc_64 -O build/seed-qt --modules qtimageformats --keep --archive-dest build/qt-sdk-cache/linux`. Also use windows with win64_msvc2022_64 and mac with clang_64, changing the final directory accordingly. Separately run `python scripts/ci_r2.py --mode seed --scope sdk-linux` in the writer environment. Repeat with sdk-windows and sdk-mac. Require zero absent files and counts of 8, 8 and 6 respectively. Both Macs use one set of Universal archives.
3. In addition to the reader conditions above, separately approve and set variable `XDZIP_CI_R2_QT=true`. Native reads add `--with-qt`. SDK reads run first within the shared 90 second budget and report separate transfer metrics. Only a complete set enables `XDZIP_PINNED_QT` in subsequent steps. A missing manifest or timeout leaves the entire install to stock upstream aqt. Partial sets are never mixed. Corruption or verification failure stops the job. Disable the variable to roll back SDK reuse.
4. Recheck size and SHA-256 before installation. The temporary aqt configuration restricts the index, archives, SHA-256 and fallback to the same loopback port on 127.0.0.1 with an exact path allowlist. Each runner installs, patches paths and verifies its own SDK. Run `python scripts/test-qt-sdk-cache.py` with aqtinstall 3.3.0 and the reader test dependencies in isolation. Verify actual installations on all four hosts, licenses, disk, throughput and fallback before production use. Candidate rehearsals bypass production caches.

## Dispatch and verify the release

Before creating the version tag, run the relevant local checks with the candidate's pinned inputs. Validate synchronized version files and the reviewed notes from the repository root:

```sh
python3 scripts/sync-version.py --check
python3 scripts/check-version-commits.py --release-candidate
python3 scripts/publish-release.py --check-notes
```

When QML has changed since the preceding release, also run the complete `qmllint` invocation from `scripts/desktop.py test` before freezing: use the pinned Qt SDK, `--max-warnings 0`, the configured `build/desktop/qml` imports and every `apps/desktop/ui/*.qml` file. Reuse a compatible configured build; an offscreen rendering check does not exercise this lint entry point.

Changes to shared controls, window interactions, or their tests since the previous release require the full affected component suites on the final source commit intended for the release tag. Run the same CTest entries as the formal Release, with the pinned Qt SDK and the same test environment and time limits. For Qt Quick component changes, run the full `qt_task_components` entry at the default scale and with `QT_SCALE_FACTOR=1.25` and `2`, as in the release visual audit. This covers the suite's test order and shared state at each scale. Add other complete suites when the affected interaction is covered there, such as `qt_zip_browser` for browser and window interactions.

Reuse passing evidence for the final candidate when the commit, platform, environment, and suite coverage match. Fill any gaps locally or with a targeted CI run before freezing. Record the source SHA, platform, suite names, and passing logs or run links in the release issue. If a subsequent change affects the tested inputs, rerun the affected suites against the updated candidate. Lint, contract checks, and individual test cases do not establish a full component-suite pass.

The [Release component checks workflow](../../.github/workflows/release-components.yml) checks out the full candidate SHA, builds the affected test targets, and records logs for the selected platforms. For example, to check both suites on Ubuntu:

```sh
gh workflow run release-components.yml --ref main -f revision=FULL_CANDIDATE_SHA -f platform=ubuntu-24.04 -f browser=true
```

Version preflight requires Python 3.11+ and full Git history. It rechecks the commit that established the current version through HEAD, including subsequent tests and release preparation, under the [version rules](repository-hygiene.md#product-version). The formal workflow takes the checker from the dispatch revision on `main` and verifies the complete tag and its target before freezing the source. The draft step refuses to overwrite public releases. Retry an unpublished candidate without incrementing its version.

For an explicitly authorized release, push the existing version tag for the intended source commit. Dispatch [Release](../../.github/workflows/release.yml) from `main`. Replace `vX.Y.Z` with the complete tag, including the prerelease suffix when applicable:

```sh
python3 scripts/check-version-commits.py --release-tag vX.Y.Z
gh workflow run release.yml --ref main -f tag=vX.Y.Z
```

The workflow takes product code from the tag and reviewed notes from the dispatch revision. Record both SHAs and the run ID. Verify the draft, native builds and deployment receipts, and the release contract checks for that run. Confirm the six desktop assets and three standalone CLI packages before final assembly. The protected `release-signing` environment supplies the update-signing authority. Its signatures and macOS ad-hoc package integrity serve different purposes. See [candidate materials](release-candidate.md) and the [signing contract](../../docs/engineering/release-protocol.md#trusted-update-attachments).

For a stable release, configure the [Snap Store publishing credential](../market/linux/snap-store.md#prepare-and-publish-a-revision) in `release-signing` before dispatch. The approved publication job also sends the verified same-run amd64 Snap to `latest/stable` and `latest/beta` and records the shared Store revision. If only the Snap step fails after GitHub publication, rerun the failed job in the same run. It verifies the public GitHub release before retrying the Snap upload.

After publication, check the public release state, notes, asset inventory and verified re-downloads against `SHA256SUMS`. The workflow's `verify-public` job calls the [publisher](../../scripts/publish-release.py) to perform the separate download. Keep the original assets for each published version and use a new version for corrected packages. Record the published version in the [changelog](../../CHANGELOG.md), keep pending changes under [Unreleased](../../CHANGELOG.md#unreleased), and update all changelog languages together.

When the release includes Microsoft Store, record the verified submission as successful when Partner Center returns `CommitStarted`. End active Store follow-up and close the release issue once the other release checks pass. Report Store public availability only after `Published` has been verified. [Microsoft Store procedure](../market/windows/build.md)

## Candidate review

GitHub packages use the project's distribution policy. The Windows installer is unsigned. macOS packages use the necessary Apple Silicon ad-hoc integrity signature. Developer ID, notarization, and paid signing accounts are outside the current policy. Release still requires a specific authorization and checks on versions, commits, package hashes, actual licensing obligations and security.

1. Verify the [version and derived values](../../docs/engineering/versioning.md) from the functional commits. Reuse the unpublished candidate for the Release. Follow the [version rules](repository-hygiene.md#product-version) for channel promotions or a new delivery after publication. Confirm scope and capability matrix, disabling or labeling features that have not met gates. Prepare `release-notes/<full-version>.md` with consistent version/build metadata and Chinese/English notes citing actual platform/commit acceptance. Run `python3 scripts/publish-release.py --check-notes`; missing notes cannot inherit old content.
2. Verify that the run supplies desktop and standalone CLI packages, SBOMs, notices, dependency licenses and verification records from the specified commit. The `sign` job on Linux adds the update signatures after package verification. Do not generate or upload corresponding-source archives as release attachments.
3. Record toolchains, hashes, features, targets, and benchmark environments; verify source can rebuild unsigned portions.
4. Verify delivery without formal signatures: check macOS ad-hoc integrity, explicitly state the Windows installer is unsigned, and accurately describe potential system warnings and verified installation limits in notes. Do not require users to disable system protection or claim platform publisher trust.
5. Check installation, first open, associations, upgrade/uninstall, and dependency checks actually executed by the release workflow. Select additional desktop or clean-environment checks based on the change and record uncovered areas.
6. Review security, interoperability, and defect regression results, recording executed scope and known limitations.
7. Review version-specific notes, known limitations, complete installed/download sizes, and checksums, then upload after release-owner confirmation. Stop when draft and notes differ; explicitly align reviewed inputs first rather than automatically overwriting manual draft edits.
8. After release, confirm downloaded artifacts match verified hashes. If problems occur, withdraw the affected channel, explain impact, and retain diagnostic evidence.

Desktop GitHub builds check for updates from About. Eligible installations download and hand off a verified candidate. Portable builds and builds without the required installation identity or trust use manual installation. The standalone CLI and bundled CLI have distinct update targets. Windows and Linux store builds use their respective stores for publication and updates. Follow the [Microsoft Store](../market/windows/build.md) or [Snap Store](../market/linux/snap-store.md) procedure. When active tasks delay installation, users can cancel the wait. Before rollback, verify settings-schema compatibility and keep an older runnable version. See the [desktop update contract](../../docs/engineering/software-update.md) and [CLI update contract](../../docs/engineering/command-line.md).

Choose desktop checks for the actual candidate under [desktop verification](../qa/private-test-manual.md). Link prior evidence only when the identity and scope still apply. Review the [deployment SBOM and file inventory](../../docs/engineering/deployment-audit.md) against the final packages and investigate concrete component, notice and redistribution gaps. Check installed and portable behavior against the applicable platform requirements. On macOS, verify the delivered app and DMG deployment and ad-hoc integrity separately from SDK-mode validation.

A local Mac can produce a [development DMG](../../docs/engineering/macos-deployment.md) at the user's explicit request. Run the [source-delivery collector](../../docs/engineering/source-delivery.md) only at the owner's separate explicit request for local review. Before publishing affected binaries, resolve the actual component obligations through the [release review](../qa/release-review.md). The project uses ad-hoc integrity signing on the Mac. Developer ID and notarization are outside the current GitHub distribution policy.

## Rehearse and resume the release workflow

To check Qt Network preparation alone, dispatch the unsigned candidate probe from the branch being tested:

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f qt_network_probe=true
```

The probe runs on Windows x64 and both native Mac architectures. It uses the update-regression Qt Network lookup and stops after Qt Network validation. `qt-network-prepare.json` records whether the matching dependency was restored or built from source. Use `-f dependencies=cold` to force a source build.

Candidates and formal builds use the same native preparation on Windows x64, both Mac architectures and Ubuntu x64. Seed Qt Network, Qt ImageFormats and the Mac Sparkle SDK without building the application, then check cross-run hits on fresh runners after the producer commit is on `main`.

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f native_dependencies=seed
gh workflow run release.yml --ref main -f candidate=true -f native_dependencies=hit
```

The default `dependencies=auto` admits exact dependency keys from successful native producer jobs at a commit contained in `main`. The archive digest, stock Qt SDK, ABI and native architecture are checked before use. Sparkle also requires its pinned framework receipt and strict code signature. Ubuntu release jobs use a native-runner artifact. Missing or rejected bundles fall back to the pinned source build. `dependencies=cold` forces the source path. `dependencies.json` records each result. The probe runs the PNG and TIFF pixel checks, while normal candidates and formal packages still build, deploy and verify their own same-run application and CLI packages.

When a formal `dependencies=auto` build uses the exact `main` dispatch commit, it saves freshly compiled dependencies for 30 days. Only successful native jobs with a successful matching upload can supply a later build. Cached hits, candidate builds and forced cold builds do not refresh the artifacts. The optional upload can fail without blocking publication. Use the seed command to replace missing artifacts before a release.

To benchmark Qt ImageFormats reuse on Windows x64 and native macOS Intel, dispatch the image module probe:

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f qt_image_probe=true
```

Each platform builds the patched QtGui and TIFF plugin from source, verifies them with the preview worker, then restores the two modules and their licenses on a fresh runner in the same run. The restore requires matching Qt SDK binaries, image build inputs and toolchain. The worker checks PNG and TIFF pixels and confirms that TIFF loaded from the selected SDK. Compare `image-timing.json` for module preparation and the download step for artifact transfer. This probe ends before desktop and CLI packaging. Reuse is enabled for the probe.

Only when the selection criteria above require a rehearsal, run the dedicated Release workflow from the branch containing the proposed workflow change or other candidate under investigation:

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true
```

### Isolated four-platform retry rehearsal

Wait for the active formal release to finish and for the agreed start time. Use a dedicated non-main branch with the reviewed commit, no tag and no PR. Verify the branch SHA and that only the intended workflow will run. The [manual dispatch workflow](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow) must already exist on the default branch. Select the isolated ref explicitly. A new branch-only workflow is insufficient. The operator needs repository write access and the fine-grained API permission Actions write for [dispatch](https://docs.github.com/en/rest/actions/workflows) and [targeted rerun](https://docs.github.com/en/rest/actions/workflow-runs). Branch creation also requires permission to write contents and workflow changes. Do not broaden the workflow token. If dispatch is unavailable, stop and separately arrange a private sandbox repository with this workflow on its default branch, no production credentials, and a separate candidate ref.

After authorization use these commands, replacing placeholders with the verified non-main branch, run ID and failed Windows job ID. Check the first run before issuing the rerun.

```sh
gh workflow run release.yml --repo xiaodaozhi/xdzip --ref BRANCH -f candidate=true -f retry_probe=true -f publish_store=false -f dependencies=auto
gh run view RUN_ID --repo xiaodaozhi/xdzip --attempt 1 --json headSha,headBranch,conclusion,jobs
gh run rerun RUN_ID --repo xiaodaozhi/xdzip --job JOB_ID
gh run view RUN_ID --repo xiaodaozhi/xdzip --attempt 2 --json headSha,headBranch,conclusion,jobs
gh api repos/xiaodaozhi/xdzip/actions/runs/RUN_ID/artifacts --paginate
```

1. Confirm the isolated cold 503 fixture recovers and repeats offline with zero requests. The real license preflight must still pass. R2 is off. Check Windows x64, Ubuntu x64 and both Mac builds and sessions, all non-Windows package checks and contracts. Only the deliberate Windows verify interruption between unpack and CLI packaging should fail. If an unrelated failure occurs, investigate it separately. A different attempt sequence cannot prove this exact probe.
2. After the run stops, rerun only that Windows verify job. GitHub also schedules its dependents. Check reuse of the same Windows artifact ID, receipt and archive hash. The CLI packaging, installation tests, assembly and candidate redownload must pass. Inspect `candidate-retry-audit-2` against both attempts and the artifact API. Check producer attempt 1 for all platforms, session attempts 1, Windows verification 2 and other verifications 1. Compare every asset digest to candidate bytes, and check group coverage and report hashes. Save job IDs, timestamps and conclusions. Runner queue time is separate from test duration.
3. Require no draft, production signatures, publication, Store MSIX/ready or Snap upload. Mac ad-hoc integrity checks remain mandatory. Candidate bytes never enter a formal release.

The assembled rehearsal is available as `release-candidate` in the Actions run. The `candidate-download` job checks every file after download. The candidate has no release update signatures, and this rehearsal does not create a draft or public release. A formal run takes the authorized tag on `main` and uses its own verified assets.

### Intel desktop recovery rehearsal

Keep `intel_checkpoint=false` until separately testing the exact candidate revision. This opt-in creates a read-only Intel compilation job after preflight. Only a successful producer can supply a checkpoint. Store the archive for seven days with an attempt-specific name and download by immutable ID. The consumer prepares dependencies again and verifies source, ref, tag, mode, version, runner paths, toolchain, SDK, archive and CTest plan. Absolute paths must match. Never edit CMake paths, substitute a diagnostic archive or reuse another run. A mismatch, expired archive or conflicting producer requires a new clean build.

Use two separate runs after authorization. Run the Windows CLI rehearsal above first. On the same isolated commit issue the following desktop-only probe.

```sh
gh workflow run release.yml --repo xiaodaozhi/xdzip --ref BRANCH -f candidate=true -f intel_checkpoint=true -f retry_probe=false -f publish_store=false -f dependencies=auto
```

1. Require a successful Intel compile and the deliberate first-attempt stop in native (macos-15-intel) **after** checkpoint restoration. Require the other platforms to pass. Check the source and the release-build-evidence Intel restore report. There must be no signing, publishing, production cache or Store submission.
2. For each rehearsal, snapshot both attempts with the run view commands above and `gh api --paginate --slurp repos/xiaodaozhi/xdzip/actions/runs/RUN_ID/artifacts > artifacts-ATTEMPT.json` before and after retry. Record run, head SHA, ref, job IDs, producer attempt, artifact ID, name, digest, size_in_bytes, created_at, expires_at and expired for every class, including diagnostics. Require unexpired, unchanged successful inputs. Compare inner archive SHA-256 separately from the Actions ZIP digest.
3. Target only the failed Intel native job with the rerun command above. Verify the compile job and all previously successful platform jobs and artifacts remain unchanged. Compare both intel-restore.json reports, including CTest plans and hashes. Require producer 1, consumer 2, the same checkpoint ID and digest, desktop-restore timing and no desktop build invocation on retry. Require all component tests, unchanged 900 second browser deadline, native sessions, packaging, verification and candidate assembly. Reject extra attempts as rehearsal evidence. A timeout still fails the run. Elapsed shard times are observations at process wait completion. Missing exits remain unknown.
4. This pilot does not migrate Ninja builds, avoid dependency setup or eliminate Rust workspace test compilation. Do not enable it on formal builds until the above succeeds and the extra Intel runner cost is reviewed. Disable the input on a new dispatch for rollback. Existing runs retain their original workflow.
