//! Private, per-reader history. Only the final, verified outer commit advances it.
use super::*;
use serde_json::json;
use std::{io::Write, sync::Mutex};
use xdzip_io::{FileIdentity, Stage, Workspace};
use zeroize::Zeroizing;

const LIMIT: usize = 128 << 20;
const STEPS: usize = 10;
type Image = Arc<Zeroizing<Vec<u8>>>;
type Result<T> = std::result::Result<T, &'static str>;
pub(crate) type Shared = Arc<Mutex<History>>;

struct Step {
    image: Image,
    kind: &'static str,
}
#[derive(Default)]
pub(crate) struct History {
    path: PathBuf,
    expected: Option<(FileIdentity, blake3::Hash)>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    revision: u64,
}
impl History {
    fn bytes(&self) -> usize {
        self.undo
            .iter()
            .chain(&self.redo)
            .map(|s| s.image.len())
            .sum()
    }
    fn matches(&self, src: &Source) -> bool {
        self.path == src.display_path()
            && self
                .expected
                .is_some_and(|(id, _)| src.identities().is_ok_and(|ids| ids == [id]))
    }
    pub(super) fn report(&mut self, src: &Source, clear: bool) -> serde_json::Value {
        if clear {
            *self = Self {
                revision: self.revision + 1,
                ..Default::default()
            };
        }
        let current = self.matches(src);
        let rows = |steps: &[Step]| {
            steps
                .iter()
                .rev()
                .map(|s| json!({"kind":s.kind,"size":s.image.len()}))
                .collect::<Vec<_>>()
        };
        json!({"undo":rows(&self.undo),"redo":rows(&self.redo),"current":current,"size":self.bytes(),"limit":LIMIT,"proof":self.revision.to_string()})
    }
    pub(super) fn check(&self, src: &Source, redo: bool, proof: &str) -> Result<()> {
        if !self.matches(src)
            || self.revision.to_string() != proof
            || if redo {
                self.redo.is_empty()
            } else {
                self.undo.is_empty()
            }
        {
            return Err("source_changed");
        }
        Ok(())
    }
}
fn image(mut reader: impl Read, size: u64, control: &Control) -> Result<Image> {
    if size > LIMIT as u64 {
        return Err("resource_limit");
    }
    let mut data = Zeroizing::new(vec![0; size as usize]);
    for chunk in data.chunks_mut(65536) {
        control.cancel.check().map_err(|_| "cancelled")?;
        reader.read_exact(chunk).map_err(|_| "source_changed")?;
    }
    Ok(Arc::new(data))
}
fn verify(stage: &mut Stage, control: &Control) -> Result<(FileIdentity, blake3::Hash)> {
    let mut reader = stage.verification_reader().map_err(output)?;
    let id = FileIdentity::read(&reader).map_err(|_| "output_io")?;
    let mut hash = blake3::Hasher::new();
    let mut buf = Zeroizing::new([0u8; 65536]);
    loop {
        control.cancel.check().map_err(|_| "cancelled")?;
        let n = reader.read(&mut *buf).map_err(|_| "output_io")?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok((id, hash.finalize()))
}
pub(super) struct Pending {
    shared: Shared,
    before: Option<Step>,
    path: PathBuf,
    continued: bool,
    expected: Option<(FileIdentity, blake3::Hash)>,
}
pub(super) fn prepare(
    job: &Job,
    stage: &mut Stage,
    control: &Control,
    kind: TaskKind,
) -> Result<Option<Pending>> {
    let Some(shared) = job.history.clone() else {
        return Ok(None);
    };
    let mut state = Pending {
        shared,
        before: None,
        path: job.source.display_path().into(),
        continued: false,
        expected: None,
    };
    let size = stage
        .verification_reader()
        .map_err(output)?
        .metadata()
        .map_err(|_| "output_io")?
        .len();
    if job.source.length().saturating_add(size) <= LIMIT as u64 {
        let data = image(
            job.source.fork().map_err(|_| "source_changed")?,
            job.source.length(),
            control,
        )?;
        let old_hash = blake3::hash(&data);
        let prior = state.shared.lock().unwrap();
        state.continued =
            prior.matches(&job.source) && prior.expected.is_some_and(|(_, hash)| hash == old_hash);
        drop(prior);
        state.before = Some(Step {
            image: data,
            kind: kind.code(),
        });
        state.expected = Some(verify(stage, control)?);
    }
    Ok(Some(state))
}
impl Pending {
    pub(super) fn publish(self) {
        let mut h = self.shared.lock().unwrap();
        h.revision += 1;
        h.redo.clear();
        if !self.continued {
            h.undo.clear();
        }
        h.expected = self.expected;
        h.path = self.path;
        if let Some(step) = self.before {
            h.undo.push(step);
        }
        while h.undo.len() > STEPS || h.bytes() > LIMIT {
            h.undo.remove(0);
        }
    }
}
pub(super) fn restore(
    job: &Job,
    redo: bool,
    control: &Control,
    w: &mut Workspace,
    authority: ArchiveUpdate,
    s: &mut Snapshot,
    emit: &mut dyn FnMut(&mut Snapshot),
) -> Result<LayerResult> {
    let shared = job.history.as_ref().ok_or("stale_session")?;
    let (target, revision, expected) = {
        let h = shared.lock().unwrap();
        let stack = if redo { &h.redo } else { &h.undo };
        (
            stack.last().ok_or("stale_session")?.image.clone(),
            h.revision,
            h.expected.ok_or("source_changed")?,
        )
    };
    let current = image(
        job.source.fork().map_err(|_| "source_changed")?,
        job.source.length(),
        control,
    )?;
    if expected.1 != blake3::hash(&current) {
        return Err("source_changed");
    }
    s.status = Status::Running;
    s.declared_bytes = target.len() as u64;
    s.total_known = true;
    s.files = 1;
    emit(s);
    let mut stage = w.stage().map_err(output)?;
    for chunk in target.chunks(65536) {
        control.cancel.check().map_err(|_| "cancelled")?;
        stage.write_all(chunk).map_err(|e| {
            if e.kind() == std::io::ErrorKind::StorageFull {
                "disk_full"
            } else {
                "output_io"
            }
        })?;
        s.written_bytes += chunk.len() as u64;
    }
    s.status = Status::Verifying;
    emit(s);
    let next = verify(&mut stage, control)?;
    if next.1 != blake3::hash(&target) {
        return Err("integrity_error");
    }
    #[cfg(windows)]
    if let Some(zone) = job.source.origin_zone().map_err(|_| "source_io")? {
        stage.preserve_origin(zone).map_err(output)?;
    }
    job.source.validate().map_err(|_| "source_changed")?;
    control.begin_commit()?;
    s.status = Status::Committing;
    emit(s);
    let mut h = shared.lock().unwrap();
    if revision != h.revision || !h.matches(&job.source) {
        return Err("source_changed");
    }
    let receipt = authority.commit(w, stage).map_err(output)?;
    let old = if redo { h.redo.pop() } else { h.undo.pop() }.expect("locked revision");
    let step = Step {
        image: current,
        kind: old.kind,
    };
    if redo {
        h.undo.push(step)
    } else {
        h.redo.push(step)
    }
    while h.bytes() > LIMIT {
        if redo {
            h.undo.remove(0);
        } else {
            h.redo.remove(0);
        }
    }
    h.expected = Some(next);
    h.revision += 1;
    control.mark_terminal();
    s.cleanup_warning |= receipt.cleanup_warning;
    s.committed_files = 1;
    s.committed_bytes = s.declared_bytes;
    s.output_parts = 1;
    Ok(LayerResult::Finished)
}
