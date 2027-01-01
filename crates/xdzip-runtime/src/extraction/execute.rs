pub(crate) mod conversion;
use super::auxiliary::AuxiliaryBudget;
use super::names::Names;
use super::output_plan::Conditional;
use super::plan::Job;
use super::{ConflictPolicy, Control, Prompt, Snapshot, Status};
#[cfg(test)]
use super::{MAX_FILE_BYTES, MAX_TASK_BYTES};
use crate::task_interaction::{Interaction, decoding, emit};
use std::io::{Read, Seek, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use xdzip_codec_api::payload::{DecodeError, DecodedSink};

use xdzip_domain::path::PortablePath;
use xdzip_io::{ExtractionTarget, Grant, OutputError};

// Compare in bounded chunks without staging or opening a completed output for writing.
struct CompareOutput {
    reader: std::fs::File,
    matches: bool,
}
impl Write for CompareOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let mut buf = [0u8; 16384];
        let n = bytes.len().min(buf.len());
        self.reader.read_exact(&mut buf[..n])?;
        self.matches &= buf[..n] == bytes[..n];
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn output(error: OutputError) -> &'static str {
    error.code()
}
pub(crate) fn initial(job: &Job, id: u64) -> Snapshot {
    let mut snapshot = Snapshot {
        kind: super::TaskKind::Extract,
        source: String::new(),
        format: job.format.label(),
        creating: false,
        total_known: true,
        id,
        session: job.session,
        status: Status::Queued,
        target: job.options.target.clone(),
        open_path: job.open_path.clone(),
        open_sources: Vec::new(),
        open_identities: Vec::new(),
        replacement_entry: 0,
        replacement_identity: String::new(),
        current: String::new(),
        files: job
            .planned
            .iter()
            .skip(job.first_pending())
            .filter(|p| !job.rows[p.index].directory)
            .count() as u64,
        declared_bytes: job
            .planned
            .iter()
            .skip(job.first_pending())
            .filter(|p| !job.rows[p.index].directory)
            .map(|p| job.rows[p.index].size)
            .sum(),
        decoded_bytes: 0,
        read_bytes: 0,
        batch_processed: 0,
        batch_index: 0,
        batch_count: 0,
        physical_records: 0,
        verified_records: 0,
        verified_files: 0,
        verified_bytes: 0,
        written_bytes: 0,
        committed_bytes: 0,
        committed_files: 0,
        skipped_files: 0,
        created_directories: 0,
        elapsed_ms: 0,
        error: String::new(),
        cleanup_warning: false,
        outcome_uncertain: false,
        leftovers: 0,
        prompt: None,
        password_prompt: None,
        details: Default::default(),
        omitted_details: 0,
        retry: None,
        external_reader: false,
        output_parts: 0,
    };
    if let Some(batch) = &job.batches {
        (snapshot.files, snapshot.declared_bytes) = batch.totals(job.first_pending());
        snapshot.physical_records = (batch.ids.len() - job.first_pending()) as u64;
        snapshot.batch_count = batch.ends.len() as u64;
        snapshot.batch_index = 1 + batch
            .ends
            .partition_point(|end| *end <= job.first_pending())
            as u64;
    }
    snapshot
}
/// Finish cleanup and publish exactly one terminal snapshot even after a decode/output failure.
pub(crate) fn run(mut job: Job, id: u64, control: &Control, publish: &mut dyn FnMut(Snapshot)) {
    let start = Instant::now();
    let mut stats = initial(&job, id);
    stats.status = Status::Preparing;
    emit(&mut stats, start, publish);
    let mut next = job.first_pending();
    let mut names = None;
    let mut workspace = None;
    let mut grant = None;
    let mut pending_file = None;
    let mut precharged = 0u64;
    let mut output_bytes = 0u64;
    let mut auxiliary = AuxiliaryBudget::default();
    let (file_limit, task_limit) = job.rules.limits(job.format);
    let result = (|| -> Result<(), &'static str> {
        control.cancel.check().map_err(|_| "cancelled")?;
        job.source.validate().map_err(|_| "source_changed")?;
        #[cfg(windows)]
        let origin = job.source.origin_zone().map_err(|error| match error {
            xdzip_codec_api::ScanError::SourceChanged => "source_changed",
            _ => "source_io",
        })?;
        let mut interaction = Interaction::with_password(job.password.clone());
        let mut source = job.source.fork().map_err(|_| "source_changed")?;
        let mut indexed = None;
        let mut ordinary = None;
        if let Some(batch) = &job.batches {
            indexed = Some(
                xdzip_codec_zip::ZipCodec
                    .open_indexed_extraction(
                        source.file(),
                        batch.disk.len(),
                        &control.cancel,
                        job.rules.large(job.format),
                    )
                    .map_err(decoding)?,
            );
        } else {
            let opened = if job.rules.large(job.format) {
                xdzip_codec_zip::ZipCodec.open_large_payload(
                    source.file(),
                    &job.rows,
                    job.subset,
                    &control.cancel,
                )
            } else if job.subset {
                xdzip_codec_zip::ZipCodec.open_selected_payload(
                    source.file(),
                    &job.rows,
                    &control.cancel,
                )
            } else {
                crate::formats::open_payload(
                    job.format,
                    source.file(),
                    &job.rows,
                    &control.cancel,
                    job.password.as_ref(),
                )
            };
            ordinary = Some(opened.map_err(decoding)?);
        }
        job.source.validate().map_err(|_| "source_changed")?;
        if job.links_pending {
            let decoder = ordinary.as_mut().ok_or("unsupported_link")?;
            // Authentication and the complete graph precede even derived output folders.
            super::links::prepare_decoded(&job.rows, &mut job.planned, &control.cancel, |entry| {
                stats.current = entry.display_name.clone();
                interaction.decode(
                    entry,
                    control,
                    &mut stats,
                    start,
                    publish,
                    |password, stats, publish| {
                        let mut bytes = Vec::new();
                        let mut meter = Meter {
                            space: None,
                            writer: &mut bytes,
                            stats,
                            control,
                            precharged: &mut precharged,
                            output_bytes: &mut output_bytes,
                            auxiliary: &mut auxiliary,
                            file_bytes: 0,
                            file_limit: 4096,
                            task_limit,
                            count_written: false,
                            error: None,
                            start,
                            last: Instant::now(),
                            publish,
                        };
                        let decoded = decoder.decode_with_password(
                            entry,
                            &mut meter,
                            &control.cancel,
                            password,
                        );
                        let actual = meter.file_bytes;
                        let write_error = meter.error;
                        job.source.validate().map_err(|_| "source_changed")?;
                        decoded.map_err(|e| write_error.unwrap_or_else(|| decoding(e)))?;
                        if actual != entry.size {
                            return Err("integrity_error");
                        }
                        Ok(bytes)
                    },
                )
            })?;
        }
        job.planned.sort_by_key(|p| {
            p.link_target
                .as_ref()
                .map_or(0, super::links::LinkTarget::order)
        });
        let first_link = job.planned.partition_point(|p| p.link_target.is_none());
        let has_links = first_link < job.planned.len();
        let mut links = has_links.then(super::links::Output::default);
        names = if has_links || job.temporary.is_none() {
            Some(Names::new(&job, &control.cancel)?)
        } else {
            None
        };
        let source_ids = job.source.identities().map_err(|_| "source_changed")?;
        let target = if let Some(temporary) = &job.temporary {
            temporary.validate().map_err(output)?;
            temporary
                .require_identity(job.target_identity)
                .map_err(output)?;
            stats.leftovers = temporary.leftover_count() as u64;
            temporary.clone()
        } else if let Some(previous) = job.previous_target() {
            let root =
                ExtractionTarget::open(Path::new(&previous.path), &source_ids).map_err(output)?;
            root.require_identity(Some(previous.identity))
                .map_err(output)?;
            if job.batches.is_some() {
                super::plan::check_space(stats.declared_bytes, root.available_bytes())?;
            }
            root.output(None, false, || control.cancel.check().is_err())
                .map_err(output)?
        } else {
            let root = ExtractionTarget::open(Path::new(&job.options.target), &source_ids)
                .map_err(output)?;
            root.require_identity(job.target_identity).map_err(output)?;
            if job.rules.large(job.format) || job.batches.is_some() {
                // A queued job cannot rely on free space from the read-only review.
                super::plan::check_space(stats.declared_bytes, root.available_bytes())?;
            }
            stats.leftovers = root.leftover_count() as u64;
            let isolated = root.needs_isolated_folder(has_links);
            let smart_wrapper = job.options.shell_layout == 1 && !single_top_directory(&job);
            let wrapper = super::output_plan::wrapper(
                job.source.name(),
                &job.options,
                isolated,
                smart_wrapper,
            )?;
            if job.rules.mode == super::WriteMode::Update {
                let (_, existing) = root
                    .preview_folder(wrapper.as_ref(), false, || control.cancel.check().is_err())
                    .map_err(output)?;
                if existing.is_none() {
                    stats.skipped_files = stats.files;
                    return Ok(());
                }
            }
            let unique_wrapper = job.options.shell_layout != 0
                && (has_links || job.options.conflict != ConflictPolicy::Overwrite);
            root.output(wrapper.as_ref(), unique_wrapper, || {
                control.cancel.check().is_err()
            })
            .map_err(output)?
        };
        grant = Some(target.clone());
        stats.target = target.display_path().to_string_lossy().into_owned();
        workspace = Some(target.workspace(id).map_err(output)?);
        let workspace = workspace.as_mut().expect("workspace just created");
        let mut space = crate::space_guard::SpaceGuard::default();
        // Remember answers separately. A file decision cannot redirect later directory trees.
        let mut policy = job.options.conflict;
        let mut restricted = job.rules.conflicts.restricted(policy);
        let mut last_batch_update = Instant::now();
        let pages = job
            .batches
            .as_ref()
            .map_or(1, |b| b.disk.len().div_ceil(xdzip_codec_zip::CHECK_PAGE));
        for page_number in 0..pages {
            let page;
            let mut selected = Vec::new();
            let (rows, items, decoder): (
                &[xdzip_codec_api::Entry],
                &[super::plan::Planned],
                &mut dyn xdzip_codec_api::payload::PayloadReader,
            ) = if let Some(batch) = &job.batches {
                page = batch.page(page_number * xdzip_codec_zip::CHECK_PAGE, &control.cancel)?;
                for (index, entry) in page.iter().enumerate() {
                    if batch.ids.get(next + selected.len()) == Some(&entry.id.get()) {
                        selected.push(super::plan::Planned {
                            index,
                            path: batch.project(entry, &job.options, &job.rules)?,
                            link_target: None,
                        });
                    }
                }
                (
                    &page,
                    &selected,
                    indexed
                        .as_mut()
                        .ok_or("invalid_selection")?
                        .page(&page)
                        .map_err(decoding)?,
                )
            } else {
                (
                    &job.rows,
                    &job.planned[next..first_link],
                    ordinary.as_deref_mut().ok_or("invalid_selection")?,
                )
            };
            for planned in items {
                if let Some(batch) = &job.batches {
                    stats.batch_processed = (next - job.first_pending()) as u64;
                    let index = 1 + batch.ends.partition_point(|end| *end <= next) as u64;
                    if index != stats.batch_index {
                        stats.batch_index = index;
                        stats.current.clear();
                        emit(&mut stats, start, publish);
                    }
                }
                control.cancel.check().map_err(|_| "cancelled")?;
                job.source.validate().map_err(|_| "source_changed")?;
                let entry = &rows[planned.index];
                stats.current = entry.display_name.clone();
                stats.status = Status::Running;
                stats.prompt = None;
                stats.password_prompt = None;
                let directory_policy = if has_links {
                    ConflictPolicy::Rename
                } else {
                    job.options.conflict
                };
                if entry.directory {
                    // Validate even empty directory local headers/CRC before creating a visible directory.
                    interaction.decode(
                        entry,
                        control,
                        &mut stats,
                        start,
                        publish,
                        |password, stats, publish| {
                            let mut sink = Meter {
                                space: None,
                                writer: std::io::sink(),
                                stats,
                                control,
                                precharged: &mut precharged,
                                output_bytes: &mut output_bytes,
                                auxiliary: &mut auxiliary,
                                file_bytes: 0,
                                file_limit,
                                task_limit,
                                count_written: true,
                                error: None,
                                start,
                                last: Instant::now(),
                                publish,
                            };
                            let decoded = decoder.decode_with_password(
                                entry,
                                &mut sink,
                                &control.cancel,
                                password,
                            );
                            let write_error = sink.error;
                            job.source.validate().map_err(|_| "source_changed")?;
                            decoded.map_err(|e| write_error.unwrap_or_else(|| decoding(e)))
                        },
                    )?;
                    if let Some(names) = &mut names {
                        let path = match names.resolve(
                            &target,
                            &planned.path,
                            true,
                            directory_policy,
                            &control.cancel,
                            &mut stats,
                        ) {
                            Ok(path) => path,
                            Err("skip_conflict") => {
                                next += 1;
                                continue;
                            }
                            Err(reason) => return Err(reason),
                        };
                        if let Some(links) = &mut links {
                            links.entry(&planned.path, &path, true, None)?;
                        }
                    } else {
                        target.ensure_directory(&planned.path).map_err(output)?;
                    }
                    next += 1;
                    if job.batches.is_some()
                        && last_batch_update.elapsed() >= Duration::from_millis(150)
                    {
                        stats.batch_processed = (next - job.first_pending()) as u64;
                        emit(&mut stats, start, publish);
                        last_batch_update = Instant::now();
                    }
                    continue;
                }
                if job.rules.mode != super::WriteMode::All
                    && !super::output_plan::include_file(&target, &planned.path, job.rules.mode)?
                {
                    next += 1;
                    stats.skipped_files += 1;
                    stats.record(&entry.display_name, entry.size, "skipped", "");
                    emit(&mut stats, start, publish);
                    continue;
                }
                pending_file = Some(entry.size);
                let slot = (|| {
                    let candidate = if let Some(names) = &mut names {
                        names.resolve(
                            &target,
                            &planned.path,
                            false,
                            directory_policy,
                            &control.cancel,
                            &mut stats,
                        )?
                    } else {
                        planned.path.clone()
                    };
                    let parent_identity = names
                        .as_ref()
                        .and_then(|n| n.parent_identity(&planned.path));
                    if let Some(names) = &names {
                        names.file_slot(
                            &target,
                            &planned.path,
                            candidate,
                            parent_identity,
                            job.options.conflict,
                            &control.cancel,
                        )
                    } else {
                        let existing = target
                            .existing_with_parent(&candidate, parent_identity)
                            .map_err(output)?;
                        Ok((candidate, existing))
                    }
                })();
                let (mut path, existing) = match slot {
                    Ok(slot) => slot,
                    Err("skip_conflict") => {
                        stats.skipped_files += 1;
                        stats.record(&entry.display_name, entry.size, "skipped", "");
                        pending_file = None;
                        next += 1;
                        emit(&mut stats, start, publish);
                        continue;
                    }
                    Err(reason) => return Err(reason),
                };
                let parent_identity = names
                    .as_ref()
                    .and_then(|n| n.parent_identity(&planned.path));
                // Recheck the mode after resolution. A disappearing occupant cannot
                // turn an update into a create or redirect it to a generated name.
                if job.rules.mode == super::WriteMode::Update
                    && (existing.is_none() || path != planned.path)
                {
                    return Err("target_changed");
                }
                let mut overwrite = None;
                if let Some(existing) = existing {
                    if job.rules.reconcile {
                        if existing.version.length != entry.size || existing.source_protected {
                            return Err("target_changed");
                        }
                        interaction.decode(
                            entry,
                            control,
                            &mut stats,
                            start,
                            publish,
                            |password, stats, publish| {
                                let mut comparison = CompareOutput {
                                    reader: target
                                        .verification_input(&path, parent_identity, &existing)
                                        .map_err(output)?,
                                    matches: true,
                                };
                                let mut meter = Meter {
                                    space: None,
                                    writer: &mut comparison,
                                    stats,
                                    control,
                                    precharged: &mut precharged,
                                    output_bytes: &mut output_bytes,
                                    auxiliary: &mut auxiliary,
                                    file_bytes: 0,
                                    file_limit,
                                    task_limit,
                                    count_written: false,
                                    error: None,
                                    start,
                                    last: Instant::now(),
                                    publish,
                                };
                                let decoded = decoder.decode_with_password(
                                    entry,
                                    &mut meter,
                                    &control.cancel,
                                    password,
                                );
                                job.source.validate().map_err(|_| "source_changed")?;
                                decoded.map_err(|e| meter.error.unwrap_or_else(|| decoding(e)))?;
                                if meter.file_bytes != entry.size
                                    || !comparison.matches
                                    || target
                                        .existing_with_parent(&path, parent_identity)
                                        .map_err(output)?
                                        .is_none_or(|now| now.version != existing.version)
                                {
                                    return Err("target_changed");
                                }
                                Ok(())
                            },
                        )?;
                        stats.skipped_files += 1;
                        stats.record(&path.display(), entry.size, "skipped", "");
                        pending_file = None;
                        next += 1;
                        emit(&mut stats, start, publish);
                        continue;
                    }
                    if has_links && policy != ConflictPolicy::Rename {
                        return Err("output_conflict");
                    }
                    let protected = existing.source_protected || !target.allows_replacement();
                    let mut decision = if protected {
                        restricted
                    } else {
                        match job.rules.conflicts.files {
                            Conditional::None => policy,
                            Conditional::Content => ConflictPolicy::Overwrite,
                            Conditional::Newer => {
                                // DOS timestamps carry no zone. Only replace when even the
                                // earliest possible UTC instant is newer than the target.
                                let earliest = conversion::modified(entry.modified_dos) - 14 * 3600;
                                if earliest > 0
                                    && existing
                                        .version
                                        .modified
                                        .duration_since(std::time::UNIX_EPOCH)
                                        .is_ok_and(|t| t.as_secs() < earliest as u64)
                                {
                                    ConflictPolicy::Overwrite
                                } else {
                                    ConflictPolicy::Skip
                                }
                            }
                        }
                    };
                    if decision == ConflictPolicy::Ask {
                        let prompt_id = interaction.fresh_prompt()?;
                        control.arm(prompt_id);
                        stats.status = Status::Waiting;
                        stats.prompt = Some(Prompt {
                            id: prompt_id,
                            name: entry.display_name.clone(),
                            existing_bytes: existing.version.length,
                            incoming_bytes: entry.size,
                            existing_modified: existing
                                .version
                                .modified
                                .duration_since(std::time::UNIX_EPOCH)
                                .ok()
                                .map(|d| d.as_secs()),
                            incoming_modified_dos: entry.modified_dos,
                            rename_path: if let Some(names) = &names {
                                names.fresh_file(&target, &planned.path, &path, &control.cancel)
                            } else {
                                fresh_name(&target, &path, &control.cancel)
                            }
                            .map(|p| p.display())
                            .unwrap_or_default(),
                            overwrite_allowed: !existing.source_protected
                                && target.allows_replacement(),
                        });
                        emit(&mut stats, start, publish);
                        let (answer, all) = control.wait()?;
                        decision = answer;
                        if all {
                            if protected {
                                restricted = answer;
                            } else {
                                policy = answer;
                            }
                        }
                        stats.prompt = None;
                        stats.status = Status::Running;
                    }
                    match decision {
                        ConflictPolicy::Skip => {
                            next += 1;
                            stats.skipped_files += 1;
                            stats.record(&entry.display_name, entry.size, "skipped", "");
                            pending_file = None;
                            emit(&mut stats, start, publish);
                            continue;
                        }
                        ConflictPolicy::Rename => {
                            path = if let Some(names) = &names {
                                names.fresh_file(&target, &planned.path, &path, &control.cancel)?
                            } else {
                                fresh_name(&target, &path, &control.cancel)?
                            };
                        }
                        ConflictPolicy::Overwrite if existing.source_protected => {
                            return Err("protected_source");
                        }
                        ConflictPolicy::Overwrite if !target.allows_replacement() => {
                            return Err("output_conflict");
                        }
                        ConflictPolicy::Overwrite => overwrite = Some(existing),
                        ConflictPolicy::Ask => return Err("invalid_decision"),
                    }
                }
                stats.current = path.display();
                emit(&mut stats, start, publish);
                let (mut stage, actual) = interaction.decode(
                    entry,
                    control,
                    &mut stats,
                    start,
                    publish,
                    |password, stats, publish| {
                        let mut stage = workspace.stage().map_err(output)?;
                        let mut meter = Meter {
                            space: Some((&mut space, &target)),
                            writer: &mut stage,
                            stats,
                            control,
                            precharged: &mut precharged,
                            output_bytes: &mut output_bytes,
                            auxiliary: &mut auxiliary,
                            file_bytes: 0,
                            file_limit,
                            task_limit,
                            count_written: true,
                            error: None,
                            start,
                            last: Instant::now(),
                            publish,
                        };
                        let decoded = decoder.decode_with_password(
                            entry,
                            &mut meter,
                            &control.cancel,
                            password,
                        );
                        let actual = meter.file_bytes;
                        let write_error = meter.error;
                        // Source mutation takes precedence over derivative password/header failures.
                        job.source.validate().map_err(|_| "source_changed")?;
                        decoded.map_err(|e| write_error.unwrap_or_else(|| decoding(e)))?;
                        if actual != entry.size {
                            return Err("integrity_error");
                        }
                        Ok((stage, actual))
                    },
                )?;
                if job.rules.conflicts.files == Conditional::Content
                    && let Some(existing) = &overwrite
                    && actual == existing.version.length
                {
                    // Compare only after complete decoder verification, through the
                    // checked parent and file identity. The stage remains unpublished.
                    let mut previous = target
                        .verification_input(&path, parent_identity, existing)
                        .map_err(output)?;
                    stage.rewind().map_err(|_| "target_changed")?;
                    let mut left = [0; 16384];
                    let mut right = [0; 16384];
                    let mut remaining = actual;
                    while remaining > 0 {
                        control.cancel.check().map_err(|_| "cancelled")?;
                        let n = remaining.min(left.len() as u64) as usize;
                        previous
                            .read_exact(&mut left[..n])
                            .map_err(|_| "target_changed")?;
                        stage
                            .read_exact(&mut right[..n])
                            .map_err(|_| "target_changed")?;
                        if left[..n] != right[..n] {
                            break;
                        }
                        remaining -= n as u64;
                    }
                    drop(previous);
                    if remaining == 0 {
                        job.source.validate().map_err(|_| "source_changed")?;
                        if target
                            .existing_with_parent(&path, parent_identity)
                            .map_err(output)?
                            .is_none_or(|now| now.version != existing.version)
                        {
                            return Err("target_changed");
                        }
                        stats.skipped_files += 1;
                        stats.record(&path.display(), entry.size, "skipped", "");
                        next += 1;
                        pending_file = None;
                        emit(&mut stats, start, publish);
                        continue;
                    }
                }
                if entry.unix_mode != 0 {
                    stage.restore_mode(entry.unix_mode).map_err(output)?;
                }
                #[cfg(windows)]
                if let Some(zone) = origin {
                    stage.preserve_origin(zone).map_err(output)?;
                }
                let (committed, cancelled) = loop {
                    control.begin_commit()?;
                    stats.status = Status::Committing;
                    emit(&mut stats, start, publish);
                    let committed = job
                        .source
                        .validate()
                        .map_err(|_| "source_changed")
                        .and_then(|_| {
                            workspace
                                .commit_with_parent(
                                    &mut stage,
                                    &path,
                                    overwrite.as_ref(),
                                    parent_identity,
                                )
                                .map_err(output)
                        });
                    let cancelled = control.end_commit(false);
                    if let Err("unsafe_name") = committed
                        && let Some(names) = &names
                        && super::names::punctuation(&path)
                    {
                        cancelled?;
                        // The failed native operation published nothing. Keep the verified
                        // stage and reserve a replacement without granting overwrite.
                        path = names.replacement_file(
                            &target,
                            &planned.path,
                            &path,
                            &control.cancel,
                        )?;
                        stats.current = path.display();
                        overwrite = None;
                        continue;
                    }
                    break (committed, cancelled);
                };
                if let Ok(receipt) = &committed {
                    next += 1;
                    stats.committed_files += 1;
                    stats.committed_bytes += actual;
                    stats.cleanup_warning |= receipt.cleanup_warning;
                    let output = path.display();
                    let original = planned.path.display();
                    if names.is_some() && output != original {
                        stats.record_mapping(&original, &output, actual);
                    } else {
                        stats.record(&output, actual, "completed", "");
                    }
                    pending_file = None;
                }
                committed?;
                cancelled?;
                if let Some(links) = &mut links {
                    links.entry(&planned.path, &path, false, None)?;
                }
            }
        }
        if job.batches.as_ref().is_some_and(|b| next != b.ids.len()) {
            return Err("source_changed");
        }
        if let (Some(links), Some(names)) = (&mut links, &mut names) {
            let mut candidates = Vec::new();
            let mut candidate_bytes = 0usize;
            // A directory can be a link's target even if only another link uses it as a parent.
            // Claim all such directories before creating any symlink.
            for planned in &job.planned[first_link..] {
                job.source.validate().map_err(|_| "source_changed")?;
                let path = names.resolve(
                    &target,
                    &planned.path,
                    false,
                    ConflictPolicy::Rename,
                    &control.cancel,
                    &mut stats,
                )?;
                links.parents(&planned.path, &path)?;
                candidate_bytes += path
                    .parts()
                    .iter()
                    .map(|part| part.len() + 1)
                    .sum::<usize>();
                if candidate_bytes > 8 * 1024 * 1024 {
                    return Err("resource_limit");
                }
                candidates.push(path);
            }
            for (planned, mut path) in job.planned[first_link..].iter().zip(candidates) {
                control.cancel.check().map_err(|_| "cancelled")?;
                let entry = &job.rows[planned.index];
                stats.current = entry.display_name.clone();
                pending_file = Some(entry.size);
                path = match target.leaf_metadata(&path) {
                    Ok(None) => path,
                    Ok(Some(_)) if policy == ConflictPolicy::Rename => {
                        names.fresh_file(&target, &planned.path, &path, &control.cancel)?
                    }
                    Ok(Some(_)) => return Err("output_conflict"),
                    Err(OutputError::NameRejected) => {
                        names.replacement_file(&target, &planned.path, &path, &control.cancel)?
                    }
                    Err(error) => return Err(output(error)),
                };
                let parent = names.parent_identity(&planned.path);
                let data = links.target(
                    planned.link_target.as_ref().ok_or("unsupported_link")?,
                    &path,
                    &control.cancel,
                )?;
                let bytes = data.len() as u64;
                if stats.written_bytes + bytes > task_limit {
                    return Err("task_quota");
                }
                let (committed, cancelled) = loop {
                    stats.current = path.display();
                    control.begin_commit()?;
                    stats.status = Status::Committing;
                    emit(&mut stats, start, publish);
                    let committed = job
                        .source
                        .validate()
                        .map_err(|_| "source_changed")
                        .and_then(|_| {
                            workspace
                                .commit_symlink_with_parent(&path, &data, parent)
                                .map_err(output)
                        });
                    let cancelled = control.end_commit(false);
                    if let Err("unsafe_name") = committed
                        && super::names::punctuation(&path)
                    {
                        cancelled?;
                        path = names.replacement_file(
                            &target,
                            &planned.path,
                            &path,
                            &control.cancel,
                        )?;
                        continue;
                    }
                    break (committed, cancelled);
                };
                let receipt = committed?;
                next += 1;
                stats.committed_files += 1;
                if !job.links_pending {
                    stats.decoded_bytes += entry.size;
                }
                stats.written_bytes += bytes;
                stats.committed_bytes += bytes;
                stats.cleanup_warning |= receipt.cleanup_warning;
                if path != planned.path {
                    stats.record_mapping(&planned.path.display(), &path.display(), bytes);
                } else {
                    stats.record(&path.display(), bytes, "completed", "");
                }
                pending_file = None;
                cancelled?;
                links.entry(&planned.path, &path, false, Some(data))?;
                emit(&mut stats, start, publish);
            }
        }
        control.complete()
    })();
    stats.prompt = None;
    stats.password_prompt = None;
    if job.batches.is_some() {
        stats.batch_processed = (next - job.first_pending()) as u64;
    }
    stats.status = if control.cancel.check().is_err() {
        Status::Cancelling
    } else {
        Status::Cleaning
    };
    emit(&mut stats, start, publish);
    if let Some(root) = &grant {
        stats.created_directories = root.created_directories();
    }
    if let Some(workspace) = workspace {
        stats.cleanup_warning |= workspace.cleanup().is_err();
    }
    stats.status = match result {
        Ok(()) => Status::Succeeded,
        Err("cancelled") => Status::Cancelled,
        Err(_) => Status::Failed,
    };
    stats.error = result.err().unwrap_or_default().into();
    if stats.status == Status::Succeeded && !job.open_path.is_empty() {
        stats.open_sources = job
            .source
            .protected_paths()
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        stats.open_identities = job
            .source
            .identities()
            .unwrap_or_default()
            .into_iter()
            .map(|identity| identity.encode())
            .collect();
    }
    if let Some(size) = pending_file {
        let name = stats.current.clone();
        stats.record(
            &name,
            size,
            "unfinished",
            result.err().unwrap_or("internal_error"),
        );
    }
    stats.retry = super::Retry::capture(&job, &stats, next, grant.as_deref(), names);
    control.mark_terminal();
    emit(&mut stats, start, publish);
}
fn fresh_name(
    target: &Grant,
    path: &PortablePath,
    cancel: &xdzip_codec_api::Cancellation,
) -> Result<PortablePath, &'static str> {
    let leaf = path.parts().last().expect("nonempty portable path");
    let (stem, extension) = leaf
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(stem, extension)| (stem, format!(".{extension}")))
        .unwrap_or((leaf.as_str(), String::new()));
    for suffix in 1..=10_000 {
        cancel.check().map_err(|_| "cancelled")?;
        let mut parts = path.parts().to_vec();
        *parts.last_mut().expect("nonempty") = format!("{stem} ({suffix}){extension}");
        let candidate = PortablePath::parse(&parts.join("/")).ok_or("unsafe_name")?;
        if target.existing(&candidate).map_err(output)?.is_none() {
            return Ok(candidate);
        }
    }
    Err("rename_limit")
}
#[cfg(test)]
thread_local! { static TEST_WRITE_LIMIT: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) }; }
/// Meter before write and account partial writes. A quota cannot be raised by a declaration.
struct Meter<'a, W: Write> {
    space: Option<(&'a mut crate::space_guard::SpaceGuard, &'a Grant)>,
    writer: W,
    stats: &'a mut Snapshot,
    control: &'a Control,
    precharged: &'a mut u64,
    output_bytes: &'a mut u64,
    auxiliary: &'a mut AuxiliaryBudget,
    file_bytes: u64,
    file_limit: u64,
    task_limit: u64,
    count_written: bool,
    error: Option<&'static str>,
    start: Instant,
    last: Instant,
    publish: &'a mut dyn FnMut(Snapshot),
}
impl<W: Write> DecodedSink for Meter<'_, W> {
    fn charge_auxiliary(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.control
            .cancel
            .check()
            .map_err(|_| DecodeError::Cancelled)?;
        self.auxiliary.charge(bytes).inspect_err(|_| {
            self.error = Some("resource_limit");
        })
    }
    fn charge_skipped(&mut self, bytes: u64) -> Result<(), DecodeError> {
        self.control
            .cancel
            .check()
            .map_err(|_| DecodeError::Cancelled)?;
        let next = self
            .stats
            .decoded_bytes
            .checked_add(bytes)
            .filter(|n| *n <= self.task_limit)
            .ok_or_else(|| {
                self.error = Some("task_quota");
                DecodeError::Output
            })?;
        let credit = self
            .precharged
            .checked_add(bytes)
            .filter(|n| *n <= self.task_limit)
            .ok_or_else(|| {
                self.error = Some("task_quota");
                DecodeError::Output
            })?;
        self.stats.decoded_bytes = next;
        *self.precharged = credit;
        if self.last.elapsed() >= Duration::from_millis(100) {
            emit(self.stats, self.start, self.publish);
            self.last = Instant::now();
        }
        Ok(())
    }
    fn write_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.write(bytes, false)
    }
    fn write_precharged_chunk(&mut self, bytes: &[u8]) -> Result<(), DecodeError> {
        self.write(bytes, true)
    }
}
impl<W: Write> Meter<'_, W> {
    fn write(&mut self, bytes: &[u8], precharged: bool) -> Result<(), DecodeError> {
        if self.control.cancel.check().is_err() {
            return Err(DecodeError::Cancelled);
        }
        let n = bytes.len() as u64;
        if precharged && *self.precharged < n {
            return Err(DecodeError::Integrity);
        }
        if self
            .file_bytes
            .checked_add(n)
            .is_none_or(|n| n > self.file_limit)
        {
            self.error = Some("file_quota");
            return Err(DecodeError::Output);
        }
        if !precharged
            && self
                .stats
                .decoded_bytes
                .checked_add(n)
                .is_none_or(|n| n > self.task_limit)
        {
            self.error = Some("task_quota");
            return Err(DecodeError::Output);
        }
        let output = self
            .output_bytes
            .checked_add(n)
            .filter(|n| *n <= self.task_limit)
            .ok_or_else(|| {
                self.error = Some("task_quota");
                DecodeError::Output
            })?;
        if let Some((guard, target)) = &mut self.space {
            guard
                .before(
                    n,
                    || target.available_bytes(),
                    self.control,
                    self.stats,
                    self.publish,
                )
                .map_err(|reason| {
                    self.error = Some(reason);
                    DecodeError::Output
                })?;
        }
        self.file_bytes += n;
        *self.output_bytes = output;
        if precharged {
            *self.precharged -= n;
        } else {
            self.stats.decoded_bytes += n;
        }
        let mut rest = bytes;
        while !rest.is_empty() {
            if self.control.cancel.check().is_err() {
                return Err(DecodeError::Cancelled);
            }
            #[cfg(test)]
            let remaining = TEST_WRITE_LIMIT.with(|limit| limit.get());
            #[cfg(test)]
            if remaining == Some(0) {
                self.error = Some("disk_full");
                return Err(DecodeError::Output);
            }
            #[cfg(test)]
            let request = &rest[..remaining.map_or(rest.len(), |n| rest.len().min(n as usize))];
            #[cfg(not(test))]
            let request = rest;
            match self.writer.write(request) {
                Ok(0) => {
                    self.error = Some("output_io");
                    return Err(DecodeError::Output);
                }
                Ok(n) => {
                    #[cfg(test)]
                    TEST_WRITE_LIMIT.with(|limit| {
                        if let Some(remaining) = limit.get() {
                            limit.set(Some(remaining - n as u64));
                        }
                    });
                    if self.count_written {
                        self.stats.written_bytes += n as u64;
                    }
                    rest = &rest[n..];
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.error = Some(if e.kind() == std::io::ErrorKind::StorageFull {
                        "disk_full"
                    } else {
                        "output_io"
                    });
                    return Err(DecodeError::Output);
                }
            }
        }
        if self.last.elapsed() >= Duration::from_millis(100) {
            emit(self.stats, self.start, self.publish);
            self.last = Instant::now();
        }
        Ok(())
    }
}
#[cfg(test)]
pub(super) fn inject_disk_full(bytes: Option<u64>) {
    TEST_WRITE_LIMIT.with(|limit| limit.set(bytes));
}

/// Complete, validated output paths include implicit directories. A sole root
/// file is not a directory, and no prefix is stripped from archive contents.
fn single_top_directory(job: &Job) -> bool {
    let mut top: Option<&str> = None;
    for item in &job.planned {
        let parts = item.path.parts();
        if parts.len() == 1 && !job.rows[item.index].directory {
            return false;
        }
        match top {
            None => top = Some(&parts[0]),
            Some(value) if value != parts[0] => return false,
            _ => {}
        }
    }
    top.is_some()
}

#[cfg(test)]
mod meter_tests {
    use super::*;
    use crate::extraction::Password;
    use crate::extraction::auxiliary::MAX_AUXILIARY_BYTES;

    #[test]
    fn auxiliary_initialization_is_separate_from_small_file_bytes_progress_and_credit() {
        let mut stats = ArchiveForTest::snapshot();
        stats.declared_bytes = 87;
        let control = Control::default();
        let publications = std::cell::Cell::new(0);
        let mut publish = |_| publications.set(publications.get() + 1);
        let mut credit = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut output = Vec::new();
        let mut meter = Meter {
            space: None,
            writer: &mut output,
            stats: &mut stats,
            control: &control,
            precharged: &mut credit,
            output_bytes: &mut output_bytes,
            auxiliary: &mut auxiliary,
            file_bytes: 0,
            file_limit: 87,
            task_limit: MAX_TASK_BYTES,
            count_written: true,
            error: None,
            start: Instant::now(),
            last: Instant::now() - Duration::from_secs(1),
            publish: &mut publish,
        };
        let initialization = 64 * 1024 + 4 * 1024 * 1024;
        meter.charge_auxiliary(initialization).unwrap();
        assert_eq!(
            (
                meter.stats.decoded_bytes,
                meter.stats.written_bytes,
                meter.file_bytes,
                *meter.precharged,
                *meter.output_bytes
            ),
            (0, 0, 0, 0, 0)
        );
        assert_eq!(publications.get(), 0, "initialization is not file progress");
        assert_eq!(
            meter.write_precharged_chunk(b"x"),
            Err(DecodeError::Integrity)
        );
        meter.write_chunk(&[17; 87]).unwrap();
        assert_eq!(
            (
                meter.stats.decoded_bytes,
                meter.stats.written_bytes,
                meter.file_bytes
            ),
            (87, 87, 87)
        );
        assert_eq!(meter.auxiliary.used(), initialization);
        control.cancel();
        assert_eq!(meter.charge_auxiliary(1), Err(DecodeError::Cancelled));
        assert_eq!(meter.auxiliary.used(), initialization);
    }

    #[test]
    fn auxiliary_actual_repeated_packets_reach_independent_runtime_limit() {
        let mut stats = ArchiveForTest::snapshot();
        let control = Control::default();
        let mut publish = |_| {};
        let mut credit = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut meter = Meter {
            space: None,
            writer: std::io::sink(),
            stats: &mut stats,
            control: &control,
            precharged: &mut credit,
            output_bytes: &mut output_bytes,
            auxiliary: &mut auxiliary,
            file_bytes: 0,
            file_limit: 87,
            task_limit: MAX_TASK_BYTES,
            count_written: true,
            error: None,
            start: Instant::now(),
            last: Instant::now(),
            publish: &mut publish,
        };
        for _ in 0..MAX_AUXILIARY_BYTES / 65536 {
            meter.charge_auxiliary(65536).unwrap();
        }
        assert_eq!(meter.charge_auxiliary(1), Err(DecodeError::Limit));
        assert_eq!(meter.error, Some("resource_limit"));
        assert_eq!(meter.auxiliary.used(), MAX_AUXILIARY_BYTES);
        assert_eq!(
            (
                meter.stats.decoded_bytes,
                meter.stats.written_bytes,
                meter.stats.committed_bytes,
                *meter.precharged,
                *meter.output_bytes
            ),
            (0, 0, 0, 0, 0)
        );
    }

    #[test]
    fn auxiliary_failed_password_attempts_share_task_budget_without_refund_or_publication() {
        let mut stats = ArchiveForTest::snapshot();
        let mut entry = super::super::tests::archive("stored.zip").rows[0].clone();
        entry.encrypted = true;
        entry.password_supported = true;
        let control = Control::default();
        let mut interaction = Interaction::default();
        let mut attempts = 0;
        let mut prompts = 0;
        let mut credit = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        auxiliary.charge(MAX_AUXILIARY_BYTES - 5).unwrap();
        let mut publish = |snapshot: Snapshot| {
            if let Some(prompt) = snapshot.password_prompt {
                prompts += 1;
                control.respond_password(prompt.id, Password::new("answer".into()).unwrap());
            }
        };
        let result = interaction.decode(
            &entry,
            &control,
            &mut stats,
            Instant::now(),
            &mut publish,
            |_, stats, publish| {
                attempts += 1;
                let mut meter = Meter {
                    space: None,
                    writer: std::io::sink(),
                    stats,
                    control: &control,
                    precharged: &mut credit,
                    output_bytes: &mut output_bytes,
                    auxiliary: &mut auxiliary,
                    file_bytes: 0,
                    file_limit: 87,
                    task_limit: MAX_TASK_BYTES,
                    count_written: true,
                    error: None,
                    start: Instant::now(),
                    last: Instant::now(),
                    publish,
                };
                meter.charge_auxiliary(3).map_err(decoding)?;
                Err::<(), _>("wrong_password")
            },
        );
        assert_eq!(result, Err("resource_limit"));
        assert_eq!(
            (attempts, prompts, auxiliary.used()),
            (2, 1, MAX_AUXILIARY_BYTES - 2)
        );
        assert_eq!(
            (
                stats.decoded_bytes,
                stats.written_bytes,
                stats.committed_bytes,
                credit,
                output_bytes
            ),
            (0, 0, 0, 0, 0)
        );
    }
    #[test]
    fn precharged_meter_credit_survives_record_changes_and_is_consumed_once() {
        let mut stats = ArchiveForTest::snapshot();
        let control = Control::default();
        let mut publish = |_| {};
        let mut credit = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut output = Vec::new();
        for bytes in [b"ab", b"cd"] {
            let mut meter = Meter {
                space: None,
                writer: &mut output,
                stats: &mut stats,
                control: &control,
                precharged: &mut credit,
                output_bytes: &mut output_bytes,
                auxiliary: &mut auxiliary,
                file_bytes: 0,
                file_limit: 2,
                task_limit: MAX_TASK_BYTES,
                count_written: true,
                error: None,
                start: Instant::now(),
                last: Instant::now(),
                publish: &mut publish,
            };
            if meter.stats.decoded_bytes == 0 {
                meter.charge_skipped(4).unwrap();
            }
            meter.write_precharged_chunk(bytes).unwrap();
        }
        assert_eq!(output, b"abcd");
        assert_eq!(
            (
                stats.decoded_bytes,
                stats.written_bytes,
                credit,
                output_bytes
            ),
            (4, 4, 0, 4)
        );
        let mut meter = Meter {
            space: None,
            writer: &mut output,
            stats: &mut stats,
            control: &control,
            precharged: &mut credit,
            output_bytes: &mut output_bytes,
            auxiliary: &mut auxiliary,
            file_bytes: 0,
            file_limit: 4,
            task_limit: MAX_TASK_BYTES,
            count_written: true,
            error: None,
            start: Instant::now(),
            last: Instant::now(),
            publish: &mut publish,
        };
        assert_eq!(
            meter.write_precharged_chunk(b"x"),
            Err(DecodeError::Integrity)
        );
        assert_eq!(meter.file_bytes, 0);
        assert_eq!(meter.stats.written_bytes, 4);
    }

    #[test]
    fn precharged_meter_retains_work_file_and_cumulative_output_limits() {
        for (file_limit, task_limit) in [
            (MAX_FILE_BYTES, MAX_TASK_BYTES),
            (
                crate::extraction::LARGE_FILE_BYTES,
                crate::extraction::LARGE_TASK_BYTES,
            ),
        ] {
            let mut stats = ArchiveForTest::snapshot();
            stats.decoded_bytes = task_limit - 1;
            let control = Control::default();
            let mut publish = |_| {};
            let mut credit = 0;
            let mut output_bytes = 0;
            let mut auxiliary = AuxiliaryBudget::default();
            let mut meter = Meter {
                space: None,
                writer: std::io::sink(),
                stats: &mut stats,
                control: &control,
                precharged: &mut credit,
                output_bytes: &mut output_bytes,
                auxiliary: &mut auxiliary,
                file_bytes: 0,
                file_limit,
                task_limit,
                count_written: true,
                error: None,
                start: Instant::now(),
                last: Instant::now(),
                publish: &mut publish,
            };
            assert_eq!(meter.charge_skipped(2), Err(DecodeError::Output));
            assert_eq!(*meter.precharged, 0);
            assert_eq!(
                meter.write_precharged_chunk(b"x"),
                Err(DecodeError::Integrity)
            );
            meter.charge_skipped(1).unwrap();
            assert_eq!(
                meter.write_precharged_chunk(b"xx"),
                Err(DecodeError::Integrity)
            );
            meter.file_bytes = file_limit;
            assert_eq!(meter.write_precharged_chunk(b"x"), Err(DecodeError::Output));
            assert_eq!(meter.error, Some("file_quota"));
            assert_eq!(*meter.precharged, 1);
            meter.file_bytes = 0;
            *meter.output_bytes = task_limit;
            assert_eq!(meter.write_precharged_chunk(b"x"), Err(DecodeError::Output));
            assert_eq!(meter.error, Some("task_quota"));
            assert_eq!(*meter.precharged, 1);
            *meter.output_bytes = 0;
            meter.write_precharged_chunk(b"x").unwrap();
            assert_eq!(meter.stats.decoded_bytes, task_limit);
            assert_eq!(meter.stats.written_bytes, 1);
            assert_eq!(meter.write_chunk(b"x"), Err(DecodeError::Output));
            assert_eq!(meter.stats.written_bytes, 1);
        }
    }

    #[test]
    fn precharged_meter_partial_disk_failure_spends_full_credit_and_counts_actual_write() {
        struct Partial(bool);
        impl Write for Partial {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    Err(std::io::ErrorKind::StorageFull.into())
                } else {
                    self.0 = true;
                    Ok(bytes.len().min(2))
                }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut stats = ArchiveForTest::snapshot();
        let control = Control::default();
        let mut publish = |_| {};
        let mut credit = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut meter = Meter {
            space: None,
            writer: Partial(false),
            stats: &mut stats,
            control: &control,
            precharged: &mut credit,
            output_bytes: &mut output_bytes,
            auxiliary: &mut auxiliary,
            file_bytes: 0,
            file_limit: 4,
            task_limit: MAX_TASK_BYTES,
            count_written: true,
            error: None,
            start: Instant::now(),
            last: Instant::now(),
            publish: &mut publish,
        };
        meter.charge_skipped(4).unwrap();
        assert_eq!(
            meter.write_precharged_chunk(b"data"),
            Err(DecodeError::Output)
        );
        assert_eq!(meter.error, Some("disk_full"));
        assert_eq!(
            (
                meter.stats.decoded_bytes,
                meter.stats.written_bytes,
                *meter.precharged,
                *meter.output_bytes
            ),
            (4, 2, 0, 4)
        );
        assert_eq!(
            meter.write_precharged_chunk(b"data"),
            Err(DecodeError::Integrity)
        );
        assert_eq!(meter.stats.written_bytes, 2);
        control.cancel();
        assert_eq!(
            meter.write_precharged_chunk(b"x"),
            Err(DecodeError::Cancelled)
        );
    }
    #[test]
    fn quota_is_checked_before_write_and_partial_disk_full_is_counted() {
        struct Full(bool);
        impl Write for Full {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                if self.0 {
                    Err(std::io::ErrorKind::StorageFull.into())
                } else {
                    self.0 = true;
                    Ok(b.len().min(2))
                }
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let archive = ArchiveForTest::snapshot();
        let mut stats = archive;
        let control = Control::default();
        let mut publish = |_| {};
        let mut precharged = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut meter = Meter {
            space: None,
            writer: Full(false),
            stats: &mut stats,
            control: &control,
            precharged: &mut precharged,
            output_bytes: &mut output_bytes,
            auxiliary: &mut auxiliary,
            file_bytes: MAX_FILE_BYTES,
            file_limit: MAX_FILE_BYTES,
            task_limit: MAX_TASK_BYTES,
            count_written: true,
            error: None,
            start: Instant::now(),
            last: Instant::now(),
            publish: &mut publish,
        };
        assert_eq!(meter.write_chunk(b"data"), Err(DecodeError::Output));
        assert_eq!(meter.stats.decoded_bytes, 0);
        assert_eq!(meter.stats.written_bytes, 0);
        meter.file_bytes = 0;
        assert_eq!(meter.write_chunk(b"data"), Err(DecodeError::Output));
        assert_eq!(meter.error, Some("disk_full"));
        assert_eq!(meter.stats.decoded_bytes, 4);
        assert_eq!(meter.stats.written_bytes, 2);
    }
    #[test]
    fn failed_password_attempts_do_not_reset_actual_task_byte_quota() {
        let mut stats = ArchiveForTest::snapshot();
        stats.decoded_bytes = MAX_TASK_BYTES - 5;
        let mut entry = super::super::tests::archive("stored.zip").rows[0].clone();
        entry.encrypted = true;
        entry.password_supported = true;
        let control = Control::default();
        let mut interaction = Interaction::default();
        let mut attempts = 0;
        let mut prompts = 0;
        let mut precharged = 0;
        let mut output_bytes = 0;
        let mut auxiliary = AuxiliaryBudget::default();
        let mut publish = |snapshot: Snapshot| {
            if let Some(prompt) = snapshot.password_prompt {
                prompts += 1;
                control.respond_password(prompt.id, Password::new("answer".into()).unwrap());
            }
        };
        let result = interaction.decode(
            &entry,
            &control,
            &mut stats,
            Instant::now(),
            &mut publish,
            |_, stats, publish| {
                attempts += 1;
                let mut sink = Meter {
                    space: None,
                    writer: std::io::sink(),
                    stats,
                    control: &control,
                    precharged: &mut precharged,
                    output_bytes: &mut output_bytes,
                    auxiliary: &mut auxiliary,
                    file_bytes: 0,
                    file_limit: MAX_FILE_BYTES,
                    task_limit: MAX_TASK_BYTES,
                    count_written: true,
                    error: None,
                    start: Instant::now(),
                    last: Instant::now(),
                    publish,
                };
                let written = sink.write_chunk(b"123");
                written.map_err(|error| sink.error.unwrap_or_else(|| decoding(error)))?;
                Err::<(), _>("wrong_password")
            },
        );
        assert_eq!(result, Err("task_quota"));
        assert_eq!(attempts, 2);
        assert_eq!(prompts, 1);
        assert_eq!(stats.decoded_bytes, MAX_TASK_BYTES - 2);
        assert_eq!(stats.written_bytes, 3);
    }
    struct ArchiveForTest;
    impl ArchiveForTest {
        fn snapshot() -> Snapshot {
            let archive = crate::Archive::open(
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../tests/fixtures/extract/stored.zip"),
                &xdzip_codec_api::Cancellation::default(),
            )
            .unwrap();
            let job = archive
                .extraction_job(
                    super::super::Options {
                        target: std::env::temp_dir().to_string_lossy().into(),
                        all: true,
                        selected: vec![],
                        directory: String::new(),
                        create_folder: false,
                        shell_layout: 0,
                        conflict: ConflictPolicy::Ask,
                        allow_high_ratio: false,
                    },
                    &xdzip_codec_api::Cancellation::default(),
                )
                .unwrap();
            initial(&job, 1)
        }
    }
}
