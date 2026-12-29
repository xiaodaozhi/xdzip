# Repository content and history management

English | [简体中文](../zh-CN/engineering/repository-hygiene.md)

The source repository retains durable inputs needed to understand, build, and maintain the product. Issues manage task progress and acceptance conclusions; local or CI artifacts manage execution output. “Generated” alone is not a reason to commit.

<a id="product-version"></a>

## Choosing and merging versions

Classify each commit by its effect on the desktop app, CLI, codecs, updates or other shipped behavior. Include the [product version](../../docs/engineering/versioning.md) and build increment in that commit. Apply the highest applicable increment once for mixed changes. Follow-up fixes and reverts of integrated functionality get new versions too. Keep both numbers for documentation, tests, release procedures or refactoring alone when behavior stays the same.

| Change | Option | Starting at 1.2.9, build 40 |
| --- | --- | --- |
| Fix or improvement to existing behavior | `--bump patch` | 1.2.10, build 41 |
| New compatible feature | `--bump minor` | 1.3.0, build 41 |
| Incompatible change after compatibility and migration review | `--bump major` | 2.0.0, build 41 |

Before committing, run `python3 scripts/sync-version.py --bump patch` with the appropriate option. This keeps the channel and restarts any explicit prerelease sequence at 1. It updates the sole version source `VERSION.json`, root `Cargo.toml` and `Cargo.lock`. Review dependency changes, run `python3 scripts/sync-version.py --check` and `cargo check --workspace --locked`, and commit all three files with the code. If the offline lockfile update fails, populate the cache and retry only `cargo update --workspace --offline`. Stop and review the range before exceeding 65535. Never wrap the build number.

### Compare both sides before merging

1. Fetch the latest target and find the common ancestor with `git merge-base HEAD origin/main`. Read `git show <commit>:VERSION.json` for the ancestor and both tips, even after a clean automatic merge.
2. Keep unchanged values or carry forward the only side that advanced. If both advanced independently, prefer replaying unpublished commits on the latest target and recomputing each increment against its new parent. For a squash, calculate once from the latest target and the combined change. Preserve shared history.
3. To retain two independently advanced histories, inspect the result before committing with `git merge --no-commit --no-ff origin/main`. Increment the higher base version by one patch and the higher build by one. Two tips at 1.2.10, build 41 produce 1.2.11, build 42. Apply a larger increment if the merge itself adds a feature or breaks compatibility. Confirm the target channel if the channels differ. A merge must never implicitly promote a channel.
4. Reconcile actual dependency edits, resolve `VERSION.json`, then run `python3 scripts/sync-version.py` and `cargo update --workspace --offline` to regenerate derived values. For lockfile conflicts restore a parseable baseline and preserve both sides’ intended dependency choices. Review the diff, repeat the checks above and affected tests, and include the resolution in the merge commit. Avoid overwriting dependency changes by accepting either file wholesale.

### Check commits and release exceptions

After committing and before pushing, run `python3 scripts/check-version-commits.py origin/main` with Python 3.11+. The check covers incoming commits through HEAD, including merged history. Each functional commit takes one step from the table and increments the build by one. After checking Cargo versions, the script ignores the derived version fields while counting real dependency changes as product inputs. Correct missed or unnecessary increments in the original unpublished commits and recompute later versions.

Reuse the existing version when preparing notes, creating a Release or retrying an unpublished candidate. For a necessary release transition without product changes, add exactly one of the following trailers in a separate final paragraph of the commit message and increase the build by one.

| Trailer | Required conditions |
| --- | --- |
| `Version-Reason: channel-promotion` | Keep the base version and advance in the order development, alpha, beta, rc, stable. |
| `Version-Reason: release-reissue` | The previous release is public on GitHub. Its tag points to the parent or an ancestor with matching version and build. Keep the channel and increment the stable patch or the prerelease sequence by one. |

A reissue requires the prior tag locally and confirmation from the public GitHub API. Stop and investigate missing data, an unavailable API or a draft before retrying. Preserve public assets under the [release protocol](../../docs/engineering/release-protocol.md). Omit these trailers for functional and merge commits. Merges use the parents and common ancestor. Reserve `No-Product-Change: specific reason` for false positives that keep the version unchanged. Never combine it with a release exception.

## Content ownership

| Content | Location | Git rule |
| --- | --- | --- |
| Product source, test code, project-owned minimal regression fixtures | apps, crates, tools, tests, resources | Retain; fixtures need explicit purposes and redistribution basis |
| Design sources, runtime assets, font source declarations, parameters, necessary provenance inventories | design, specs | Retain as maintainable inputs, not execution evidence; generated UI font subsets remain in build directories |
| User manual, product design, technical contracts, build and contribution guides | docs | Retain durable reader documentation |
| Release, verification, repository operations and handoff procedures | developers | Retain reusable methods and necessary assets |
| Task scope, progress, acceptance summaries, approvals, blockers, follow-up ownership | GitHub Issues, Milestones | Cite exact commits and Actions runs; separate completed work packages from new defects |
| Screenshots, measurements, logs, stage reports, generated reading editions, builds, development packages | build, target, dist, Actions artifacts | Do not commit; follow evidence retention periods |
| Approved release packages, notices, SBOMs, checksums | GitHub Release attachments | Deliver after explicit publication authorization; do not commit large release artifacts to source; do not provide corresponding-source archives |

`docs/` and `developers/` hold Markdown and necessary image assets. Machine-readable visual parameters, terminology, and dependency inventories are centralized in `specs/` and read by relevant generation/check entry points. `scripts/repository_contents.py` checks Git index directory boundaries.

Use the corresponding-source collector for local review and rebuild verification only when the user separately and explicitly requests source collection. Routine release and acceptance do not run it; it is not a GitHub Release or Actions download attachment. See the [release protocol](../../docs/engineering/release-protocol.md).

`design/hifi` contains static design references and `design/assets` contains maintained assets. The Markdown-derived reading edition is generated under `build/docs-html/` by default. Historical design originals and durable dependency provenance materials are not categorically deleted merely because they are binary or generated.

## Routine checks

Before adding documentation, decide whether it will still guide developers after the task. If it answers only what ran, how many passed, or who remains responsible for one execution, record conclusions in an issue with necessary summaries and evidence links; extract reusable methods into specifications. Blank report templates may be retained, but completed instances are not committed.

`check-docs.py` checks content boundaries against the Git index to prevent force-staging generated output. Documentation changes also check local links, JSON, generated design output, and relevant tests. Renaming large files does not bypass rules: explain necessary product assets; put others in artifacts or release attachments. Records contain no credentials, complete private paths, or user files.

When maintaining capabilities, resource limits, window dimensions, or build flows, check README and engineering entry points against code, pinned configuration, and authoritative specifications, clearly distinguishing implementation from future design. Existing manual acceptance is not reset by generating pending templates; work-package completion does not replace release licensing review. After removing execution reports, update links to actual issues/artifacts or general verification methods rather than continuing to label method pages as a particular report. Prefer references to authoritative configuration for constants instead of duplicating sizes or capability tables.

<a id="one-issue-per-problem"></a>

## One issue per problem

Before creating an issue, search open and closed issues by symptom, affected component, and intended outcome. Check related PRs. Reuse the original issue when it covers the same problem. Reopen it when the problem persists or recurs after closure.

Record design iterations, follow-up feedback, further fixes, verification on other platforms, and handoffs in the same issue. An additional commit or PR, a merge, or a change of branch or assignee does not justify a new issue. Create a separate issue only for a distinct problem with its own acceptance criteria.

If duplicate issues already exist, retain the original, bring over relevant findings and evidence, and follow [issue closeout](#issue-closeout) to link and close the duplicates.

## Branch handoff for issue fixes

When starting or resuming work, inspect the issue body and latest progress, related open/merged PRs, branches, and remote state, then compare current code to identify completed and remaining scope. Continue from usable fixes rather than reimplementing because context was interrupted, devices changed, or commit SHAs differ. Before verification, inspect applicable existing builds, artifacts, and checks. Continue authorized work without introducing separate approvals or fixed forms for these checks.

Each work package has one primary executor and delivery branch. Reuse an existing PR where needed; related issues may share an entry point but record scope and results separately. For cross-device parallel work, record necessary roles, delivery entry points, and handoff status in issues, for example one party fixes/integrates while another verifies a platform. If verification reveals overlapping changes are needed, synchronize progress first to avoid duplicate implementations. Issue comments are not cross-device locks; if duplication occurs, stop overlapping work and compare/integrate existing results.

When a new or split branch/PR is actually needed, explain why, organize it on existing work, and compare code, tests, documentation, and applicable evidence to confirm complete migration before closing superseded entry points. Different commit hashes alone do not imply different functionality. Synchronize and assess concurrent remote changes before proceeding so other devices' progress is not overwritten. Update related records on handoff, scope, or status changes only; logs and reports keep conclusions and necessary evidence links without repeatedly pasting full output.

For bounded source, test, configuration or documentation work, use a short-lived `coding/` branch named for the issue or scope when isolation or handoff is useful. Preserve existing work in the primary checkout. Related issues can share one delivery entry and retain separate scope, verification and commit records.

Complete the relevant local checks, commit the changes and integrate them into `main` under the repository's protection rules. Push `main` and fetch or query the remote to verify it contains the final change. Record the actual merged commit, checks and evidence in the issue. A branch push or PR can provide a recoverable checkpoint during this process.

Continue through integration, remote verification and [artifact cleanup](#研发周期工件收尾) before closing the issue as completed or reporting delivery complete. Pause at an explicit local, branch or PR-only boundary, or when required external acceptance is unavailable. Record the recoverable revision, completed steps, exact blocker and remaining work, then apply the issue status rules below. Follow [AGENTS.md](../../AGENTS.md) for the delivery agreement.

## Issue closeout

Review the issue status when ending a work cycle. Keep an issue open only when work is in progress or there is a concrete follow-up plan. Record the owner and next action. For an external blocker, also record what will let work resume. If an issue has no concrete follow-up plan, close it before ending the cycle. This includes work the maintainer stops and issues with remaining limitations the maintainer accepts.

- Close the issue as **Completed** once the agreed delivery and acceptance are complete. Record any known limitations accepted for this delivery.
- Close the issue as **Not planned** when work is stopped or set aside with outstanding requirements. Record the reason, unfinished scope and available evidence.
- When follow-up moves to an existing issue, link that issue and close the superseded one. Use **Duplicate** when both issues track the same work.

Record unmet requirements and unperformed checks as such. A closed issue can be reopened when follow-up is scheduled.

<a id="研发周期工件收尾"></a>

## Development-cycle artifact cleanup

`build/` holds only local/CI builds, tests, diagnostics, tool caches, and evidence; it is not source input. At each development-cycle start, record newly created `build/` paths in the issue or work record. On completion:

1. Confirm that remote `main` contains the final change. For a squash or rebase, use the landed revision when verifying the remote and recording the issue.
2. Delete merged local and remote branches and remove unused Git worktrees; directories still referenced by `git worktree list` must not be cleaned.
3. Remove this cycle's dedicated `build/` temporary directories and files, retaining receipts still needed for reverification, pinned local toolchains, and build directories explicitly reused next cycle.
4. Run `git status --short` again to ensure temporary output, logs, and credentials were not left in the source directory.

Inspect `git worktree list` and keep any receipts still needed. Preview exact cycle-owned paths first, then apply the selected cleanup. The helper protects shared directories such as `build/toolchain/`, rejects active worktrees, and never removes the whole `build/` tree.

```sh
python3 scripts/cleanup-build.py --path build/docs-review-scratch
python3 scripts/cleanup-build.py --path build/docs-review-scratch --apply --yes
```

For directories not cleaned at cycle end, manually scan by age as a fallback. Scans select only named temporary pipeline directories not used by active worktrees and not protected shared directories; default is preview:

```sh
python3 scripts/cleanup-build.py --stale-days 30
python3 scripts/cleanup-build.py --stale-days 30 --apply --yes
```

Protected directories include `build/desktop`, `build/package`, `build/review`, `build/toolchain`, and `build/test-tmp`. The script refuses to clean these and parents of active worktrees. Use explicit `--path` for temporary directories automatic scans cannot identify. Do not use `rm -rf build`, `Remove-Item -Recurse build`, or equivalent whole-directory deletion. GitHub-hosted runners are temporary and manual Actions runs cannot clean a developer's local `build/`; the local script is this fallback's entry point.

## History cleanup

Rewrite history only with explicit owner authorization, as an exception to the shared-main no-force-push policy; routine commits still prohibit force pushes. First synchronize remote, save the original tip, create a recoverable Git bundle of all refs and a latest file-tree backup, then organize current content. Verify object hashes and modes file by file for source, tests, resources, and design inputs and check the allowlist of changes; passing builds do not prove file completeness.

Use an independent clone to check the complete new main tree, reachable objects, documentation, and required checks. Remote updates require `--force-with-lease` using the exact old tip. If concurrent remote commits appear, stop overwriting, back up, and integrate first. Do not use unconditional `--force` or delete other unauthorized branches incidentally.

Record the new starting point, old tip, backup digests, content migration destinations, and verification conclusions in the maintenance issue; do not recommit cleanup reports to docs. Retain original identities for historical evidence rather than globally replacing old SHAs with new ones. Other branches, PR refs, server caches, and existing clones may still reference old objects; do not claim a main rewrite physically erased all remote copies.

## Migrating existing clones

Prefer recloning in another directory, first retaining the old clone and uncommitted work. Do not merge old main back into new main or removed history returns. For unmerged work, back up, replay individual changes or apply patches, and reverify. Do not directly push old branches over the new starting point.

Reclaim local old objects or reflogs separately and only after confirming backups are recoverable. Backups are not new public branches, tags, or Release attachments and should not be reuploaded to the cleaned repository.

An unpublished stable candidate whose formal release workflow failed may advance to the next patch using `Version-Reason: failed-release-retry` and `Failed-Release-Run: <run ID>`. The checker uses authenticated GitHub API evidence for the previous tag, source ancestry, failed formal workflow, successful resolve and draft jobs, and its sole unpublished draft. Missing evidence fails closed. This transition does not move the old tag or approve the next release.
