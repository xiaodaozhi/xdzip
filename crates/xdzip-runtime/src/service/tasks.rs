//! Task lane shares only short state locks and the receiver wakeup with metadata commands.
use super::*;
use crate::extraction::{self, ConflictPolicy, Control, Snapshot, Status};

pub(super) enum Job {
    ExportCopy(crate::exporting::Job),
    Update(crate::updating::Job),
    Comment(crate::updating::comment::Job),
    Export(extraction::Job),
    Extract(extraction::Job),
    Create(crate::creation::Job),
    Convert(Box<(crate::creation::Job, extraction::Job)>),
    Check(crate::checking::Job),
}
impl Job {
    fn retained_bytes(&self) -> usize {
        match self {
            Self::ExportCopy(j) => j.retained_bytes(),
            Self::Update(j) => j.retained_bytes(),
            Self::Comment(j) => j.retained_bytes(),
            Self::Export(j) => j.retained_bytes(),
            Self::Extract(j) => j.retained_bytes(),
            Self::Convert(j) => j.0.retained_bytes() + j.1.retained_bytes(),
            Self::Create(j) => j.retained_bytes(),
            Self::Check(j) => j.retained_bytes(),
        }
    }
    fn initial(&self, id: u64) -> Snapshot {
        match self {
            Self::ExportCopy(j) => crate::exporting::initial(j, id),
            Self::Update(j) => crate::updating::initial(j, id),
            Self::Comment(j) => crate::updating::comment::initial(j, id),
            Self::Export(j) => {
                let mut s = extraction::initial(j, id);
                s.kind = extraction::TaskKind::Export;
                s
            }
            Self::Extract(j) => extraction::initial(j, id),
            Self::Convert(j) => crate::creation::initial_conversion(&j.0, id),
            Self::Create(j) => crate::creation::initial(j, id),
            Self::Check(j) => crate::checking::initial(j, id),
        }
    }
    fn run(self, id: u64, control: &Control, publish: &mut dyn FnMut(Snapshot)) {
        match self {
            Self::ExportCopy(j) => crate::exporting::run(j, id, control, publish),
            Self::Update(j) => crate::updating::run(j, id, control, publish),
            Self::Comment(j) => crate::updating::comment::run(j, id, control, publish),
            Self::Export(j) => extraction::run(j, id, control, &mut |mut s| {
                s.kind = extraction::TaskKind::Export;
                publish(s);
            }),
            Self::Extract(j) => extraction::run(j, id, control, publish),
            Self::Convert(j) => {
                crate::creation::run_with_input(j.0, Some(j.1), id, control, publish)
            }
            Self::Create(j) => crate::creation::run(j, id, control, publish),
            Self::Check(j) => crate::checking::run(j, id, control, publish),
        }
    }
}
#[derive(Default)]
pub(super) struct Queue {
    retries: BTreeMap<u64, Arc<extraction::Retry>>,
    export_leases: BTreeMap<u64, Arc<xdzip_io::Grant>>,
    next_id: u64,
    retained: BTreeMap<u64, usize>,
    requests: BTreeMap<u64, u64>,
    jobs: VecDeque<(u64, Job, Arc<Control>)>,
    controls: BTreeMap<u64, Arc<Control>>,
    latest: BTreeMap<u64, Snapshot>,
    pub(super) pending: BTreeMap<u64, Snapshot>,
    pub done: bool,
}
impl Queue {
    pub fn cancel_all(&self) {
        for c in self.controls.values() {
            c.cancel();
        }
    }
    pub fn take_event(&mut self) -> Option<(u64, Payload)> {
        let (id, snapshot) = self.pending.pop_first()?;
        let request = self.requests[&id];
        if snapshot.status.terminal() {
            // Only verified exports can have external readers. A failed or
            // cancelled task never publishes a URL and has no consumer to
            // release its lease, so reclaim its admission slot here.
            if snapshot.status != Status::Succeeded {
                self.export_leases.remove(&id);
            }
            self.controls.remove(&id);
            self.retained.remove(&id);
            self.latest.remove(&id);
            self.requests.remove(&id);
        }
        Some((request, Payload::Task(Box::new(snapshot))))
    }
}
impl Shared {
    pub(super) fn enqueue_task(&self, request: u64, job: Job) -> Result<u64, &'static str> {
        // Reserve a bounded control slot/cache even though secrets bypass the ordinary queue.
        let bytes = job.retained_bytes() + 2 * extraction::MAX_PASSWORD_BYTES;
        let mut state = self.lock();
        if state.shutdown.is_some() || !state.receiver_alive {
            return Err("runtime_closed");
        }
        if bytes > 64 * 1024 * 1024 {
            return Err("resource_limit");
        }
        if state.tasks.controls.len() >= extraction::MAX_TASKS
            || state.tasks.retained.values().sum::<usize>() + bytes > 64 * 1024 * 1024
        {
            return Err("task_busy");
        }
        if matches!(&job, Job::Export(_))
            && state.tasks.export_leases.len() >= extraction::MAX_TASKS
        {
            return Err("task_busy");
        }
        let id = state.tasks.next_id.checked_add(1).ok_or("resource_limit")?;
        if let Job::Export(j) = &job
            && let Some(grant) = &j.temporary
        {
            state.tasks.export_leases.insert(id, Arc::clone(grant));
        }
        state.tasks.next_id = id;
        state.tasks.retained.insert(id, bytes);
        state.tasks.requests.insert(id, request);
        let control = Arc::new(Control::interactive(state.interactive_space));
        let snapshot = job.initial(id);
        state.tasks.controls.insert(id, Arc::clone(&control));
        state.tasks.latest.insert(id, snapshot.clone());
        state.tasks.pending.insert(id, snapshot);
        state.tasks.jobs.push_back((id, job, control));
        self.changed.notify_all();
        Ok(id)
    }
    pub(super) fn retry_extraction(
        &self,
        request: u64,
        task: u64,
        archive: &Archive,
        target: String,
        identity: Option<TargetIdentity>,
        cancel: &Cancellation,
    ) -> Result<u64, &'static str> {
        // Commands execute on one metadata worker. Validate outside the queue
        // lock and consume the checkpoint only once a new task owns it.
        let retry = self
            .lock()
            .tasks
            .retries
            .get(&task)
            .cloned()
            .ok_or("retry_expired")?;
        let job = retry.prepare(archive, target, identity, cancel)?;
        let id = self.enqueue_task(request, Job::Extract(job))?;
        self.lock().tasks.retries.remove(&task);
        Ok(id)
    }
    fn publish_task(&self, mut snapshot: Snapshot) {
        let mut state = self.lock();
        if !state.receiver_alive {
            return;
        }
        if !snapshot.status.terminal()
            && snapshot.status != Status::Cleaning
            && state
                .tasks
                .controls
                .get(&snapshot.id)
                .is_some_and(|c| c.cancel.check().is_err())
        {
            snapshot.status = Status::Cancelling;
            snapshot.prompt = None;
            snapshot.password_prompt = None;
        }
        if let Some(retry) = &snapshot.retry {
            let history = &mut state.tasks.retries;
            const LIMIT: usize = 64 * 1024 * 1024;
            if retry.bytes() <= LIMIT {
                let mut total = history.values().map(|r| r.bytes()).sum::<usize>() + retry.bytes();
                while history.len() >= 128 || total > LIMIT {
                    let Some((_, old)) = history.pop_first() else {
                        break;
                    };
                    total -= old.bytes();
                }
                history.insert(snapshot.id, Arc::clone(retry));
            } else {
                snapshot.retry = None;
            }
        }
        // At most 32 tasks, bounded 128-record display history (1024-byte names).
        // Arc-backed records are shared by latest/pending snapshots; chunks do
        // not append events or history. No secret ever enters a snapshot.
        let id = snapshot.id;
        let park = snapshot.status == Status::Paused
            || state
                .tasks
                .latest
                .get(&id)
                .is_some_and(|s| s.status == Status::Pausing)
                && snapshot.can_pause();
        if park {
            snapshot.status = Status::Paused;
        }
        state.tasks.latest.insert(id, snapshot.clone());
        state.tasks.pending.insert(id, snapshot);
        self.changed.notify_all();
        // Only the task worker parks here. The condvar releases the state lock,
        // leaving browsing, prompt responses, cancellation and shutdown live.
        while park
            && state.shutdown.is_none()
            && state.receiver_alive
            && state
                .tasks
                .latest
                .get(&id)
                .is_some_and(|s| s.status == Status::Paused)
        {
            state = self.changed.wait(state).expect("runtime mutex poisoned");
        }
    }
}
pub(super) fn worker(shared: Arc<Shared>) {
    loop {
        let next = {
            let mut state = shared.lock();
            loop {
                if let Some(job) = state.tasks.jobs.pop_front() {
                    break Some(job);
                }
                if state.shutdown.is_some() || !state.receiver_alive {
                    break None;
                }
                state = shared.changed.wait(state).expect("runtime mutex poisoned");
            }
        };
        let Some((id, job, control)) = next else {
            break;
        };
        let mut fallback = job.initial(id);
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut last_progress = std::time::Instant::now();
            let mut unknown_space = false;
            job.run(id, &control, &mut |s| {
                if matches!(
                    s.status,
                    Status::Running | Status::Committing | Status::Verifying
                ) {
                    let changed = unknown_space != (s.error == "space_unavailable");
                    unknown_space = s.error == "space_unavailable";
                    if !changed && last_progress.elapsed() < std::time::Duration::from_millis(100) {
                        return;
                    }
                    last_progress = std::time::Instant::now();
                }
                // Prompt, cancellation, cleanup and final outcome bypass progress throttling.
                shared.publish_task(s);
            });
        }))
        .is_err()
        {
            shared.stop(false);
            fallback = shared
                .lock()
                .tasks
                .latest
                .get(&id)
                .cloned()
                .unwrap_or(fallback);
            fallback.status = Status::Failed;
            fallback.outcome_uncertain = true;
            fallback.error = "task_abandoned".into();
            // Unwind drops private stages. A panic is not proof of successful cleanup.
            fallback.cleanup_warning = fallback.kind != extraction::TaskKind::Check;
            fallback.prompt = None;
            fallback.password_prompt = None;
            control.mark_terminal();
            shared.publish_task(fallback);
            let mut state = shared.lock();
            state.failed = true;
            state.fault_pending = true;
        }
    }
    let mut state = shared.lock();
    state.tasks.done = true;
    shared.changed.notify_all();
}
impl Client {
    /// Release a completed export's cache lease after all native consumers have
    /// finished. It never deletes data; the normal grace-period sweep owns cleanup.
    pub fn release_export(&self, id: u64) -> bool {
        self.0.lock().tasks.export_leases.remove(&id).is_some()
    }

    /// Request a pause at the next running checkpoint, or release a parked worker.
    /// A change of phase before the checkpoint supersedes a pending request.
    pub fn set_task_paused(&self, id: u64, paused: bool) -> Result<(), Rejection> {
        let mut state = self.0.lock();
        if state.shutdown.is_some() || !state.receiver_alive {
            return Err(Rejection::Closed);
        }
        let current = state.tasks.latest.get_mut(&id).ok_or(Rejection::Invalid)?;
        current.status = match (paused, current.status) {
            (true, _) if current.can_pause() => Status::Pausing,
            (false, Status::Pausing | Status::Paused) => Status::Running,
            _ => return Err(Rejection::Invalid),
        };
        if !paused && current.error == "space_low" {
            current.error.clear();
        }
        let update = current.clone();
        state.tasks.pending.insert(id, update);
        self.0.changed.notify_all();
        Ok(())
    }

    /// Independent task cancellation; accepted tasks survive closing their source session.
    pub fn cancel_task(&self, id: u64) -> Result<(), Rejection> {
        let mut state = self.0.lock();
        if state
            .tasks
            .latest
            .get(&id)
            .is_some_and(|s| s.status.terminal())
        {
            return Ok(());
        }
        let Some(control) = state.tasks.controls.get(&id) else {
            return Err(Rejection::Invalid);
        };
        if control.cancel()
            && let Some(mut current) = state.tasks.latest.get(&id).cloned()
        {
            current.status = Status::Cancelling;
            current.prompt = None;
            current.password_prompt = None;
            state.tasks.latest.insert(id, current.clone());
            state.tasks.pending.insert(id, current);
            self.0.changed.notify_all();
        }
        Ok(())
    }
    /// Resolve the currently waiting prompt, rejecting stale or duplicate responses.
    pub fn decide_task(
        &self,
        id: u64,
        prompt: u64,
        policy: ConflictPolicy,
        all: bool,
    ) -> Result<(), Rejection> {
        let state = self.0.lock();
        let control = state.tasks.controls.get(&id).ok_or(Rejection::Invalid)?;
        if control.decide(prompt, policy, all) {
            Ok(())
        } else {
            Err(Rejection::Invalid)
        }
    }
    /// Deliver a bounded secret directly to the current one-use password control slot.
    pub fn respond_password(
        &self,
        id: u64,
        prompt: u64,
        password: extraction::Password,
    ) -> Result<(), Rejection> {
        let state = self.0.lock();
        let control = state.tasks.controls.get(&id).ok_or(Rejection::Invalid)?;
        if control.respond_password(prompt, password) {
            Ok(())
        } else {
            Err(Rejection::Invalid)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};
    fn submit(client: &Client, mut command: impl FnMut() -> Command) -> u64 {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            match client.submit(command()) {
                Ok(id) => return id,
                Err(Rejection::Busy) if Instant::now() < end => thread::yield_now(),
                other => panic!("{other:?}"),
            }
        }
    }
    #[test]
    fn pause_keeps_committed_files_and_wakes_for_resume_cancel_and_shutdown() {
        for action in [
            "resume",
            "cancel",
            "shutdown",
            "space-resume",
            "space-cancel",
        ] {
            let target =
                std::env::temp_dir().join(format!("xdzip-park-{action}-{}", std::process::id()));
            std::fs::create_dir(&target).unwrap();
            let shared = Arc::new(Shared {
                external_leases: Default::default(),
                selections: Default::default(),
                history: Default::default(),
                state: Mutex::new(State::default()),
                changed: Condvar::new(),
                admission_closed: AtomicBool::new(false),
            });
            let client = Arc::new(Client(shared.clone(), Weak::new()));
            let input =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/tree.zip");
            let archive = Archive::open(&input, &Cancellation::default()).unwrap();
            let options = extraction::Options {
                target: target.to_string_lossy().into(),
                all: true,
                selected: vec![],
                directory: String::new(),
                create_folder: false,
                shell_layout: 0,
                conflict: ConflictPolicy::Ask,
                allow_high_ratio: false,
            };
            let job = archive
                .extraction_job(options, &Cancellation::default())
                .unwrap();
            let low = action.starts_with("space-");
            if low {
                client.enable_space_prompts();
            }
            let id = shared.enqueue_task(1, Job::Extract(job)).unwrap();
            assert!(client.set_task_paused(id, true).is_err());
            let (_, job, control) = shared.lock().tasks.jobs.pop_front().unwrap();
            let worker = shared.clone();
            let requester = client.clone();
            let handle = thread::spawn(move || {
                let mut requested = false;
                if low {
                    // The first file fits exactly. The empty file needs no data write.
                    crate::space_guard::TEST_FREE
                        .with(|v| v.borrow_mut().extend([Some(1900), Some(0), Some(u64::MAX)]));
                }
                job.run(id, &control, &mut |s| {
                    // Force the request between two checkpoints, independent of disk speed.
                    if !low && !requested && s.committed_files == 1 && s.can_pause() {
                        worker.publish_task(s.clone());
                        requester.set_task_paused(id, true).unwrap();
                        requested = true;
                    }
                    worker.publish_task(s);
                });
            });
            let (state, timeout) = shared
                .changed
                .wait_timeout_while(shared.lock(), Duration::from_secs(10), |state| {
                    state.tasks.latest[&id].status != Status::Paused
                })
                .unwrap();
            let checkpoint = state.tasks.latest[&id].clone();
            drop(state);
            assert!(!timeout.timed_out(), "{checkpoint:?}");
            let saved = if low { 2 } else { 1 };
            assert_eq!(checkpoint.committed_files, saved);
            if low {
                assert_eq!(checkpoint.error, "space_low");
            }
            assert!(client.set_task_paused(id, true).is_err());
            match action {
                "resume" | "space-resume" => client.set_task_paused(id, false).unwrap(),
                "cancel" | "space-cancel" => client.cancel_task(id).unwrap(),
                _ => {
                    client.shutdown();
                }
            }
            handle.join().unwrap();
            let result = shared.lock().tasks.latest[&id].clone();
            let resumed = action.ends_with("resume");
            assert_eq!(
                result.status,
                if resumed {
                    Status::Succeeded
                } else {
                    Status::Cancelled
                }
            );
            assert_eq!(result.committed_files, if resumed { 3 } else { saved });
            assert!(target.join("照片/说明.txt").is_file());
            assert_eq!(target.join("data.bin").exists(), resumed);
            assert!(!result.cleanup_warning);
            assert_eq!(
                std::fs::read_dir(&target).unwrap().count(),
                if resumed { 3 } else { saved as usize }
            );
            assert!(client.set_task_paused(id, false).is_err());
            std::fs::remove_dir_all(target).unwrap();
        }
    }

    #[test]
    fn waiting_task_allows_browsing_and_session_close_then_shutdown_wakes_prompt() {
        let target =
            std::env::temp_dir().join(format!("xdzip-task-service-{}", std::process::id()));
        std::fs::create_dir(&target).unwrap();
        let input =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip");
        let a = Archive::open(&input, &Cancellation::default()).unwrap();
        std::fs::write(
            target.join(std::str::from_utf8(&a.rows[0].raw_name).unwrap()),
            b"keep",
        )
        .unwrap();
        let (client, mut receiver) = start().unwrap();
        let (tx, rx) = mpsc::channel();
        let recv = thread::spawn(move || {
            while let Some(e) = receiver.receive() {
                tx.send(e).unwrap();
            }
        });
        let open = submit(&client, || Command::Open(input.to_string_lossy().into()));
        let mut session = 0;
        loop {
            let e = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if let Payload::Page { session: s, .. } = e.payload {
                session = s;
            }
            if e.request == open && matches!(e.payload, Payload::Finished("")) {
                break;
            }
        }
        assert_ne!(session, 0);
        let options = extraction::Options {
            target: target.to_string_lossy().into(),
            all: true,
            selected: vec![],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        };
        let extract = submit(&client, || Command::Extract {
            target_identity: None,
            session,
            options: options.clone(),
        });
        let mut task = 0;
        let mut waiting = false;
        let mut accepted = false;
        while !waiting || !accepted {
            let e = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            match e.payload {
                Payload::TaskAccepted(id) if e.request == extract => {
                    task = id;
                    accepted = true;
                }
                Payload::Task(s) if s.status == Status::Waiting => waiting = true,
                _ => {}
            }
        }
        assert!(client.set_task_paused(task, true).is_err());
        let close = submit(&client, || Command::CloseSession(session));
        loop {
            let e = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if e.request == close && matches!(e.payload, Payload::Finished("")) {
                break;
            }
        }
        // No source session remains, but task cancellation is still independently addressable.
        assert!(client.cancel_task(task).is_ok());
        let shutdown = client.shutdown();
        let mut terminal = 0;
        let mut last = 0;
        loop {
            let e = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(e.sequence > last);
            last = e.sequence;
            if let Payload::Task(ref s) = e.payload
                && s.id == task
                && s.status.terminal()
            {
                terminal += 1;
                assert_eq!(s.status, Status::Cancelled);
            }
            if matches!(e.payload, Payload::ShutdownReady) {
                assert_eq!(e.request, shutdown);
                break;
            }
        }
        recv.join().unwrap();
        assert_eq!(terminal, 1);
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1);
        std::fs::remove_dir_all(target).unwrap();
    }
    #[test]
    fn only_successful_exports_keep_a_lease_for_delayed_readers() {
        let input =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip");
        let archive = Archive::open(&input, &Cancellation::default()).unwrap();
        let cache = std::env::temp_dir().join(format!("xdzip-lease-{}", std::process::id()));
        std::fs::create_dir(&cache).unwrap();
        let options = extraction::Options {
            target: cache.to_string_lossy().into(),
            all: false,
            selected: vec![archive.rows[0].id.get().to_string()],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        };
        let shared = Arc::new(Shared {
            history: Default::default(),
            external_leases: Default::default(),
            selections: Default::default(),
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            admission_closed: AtomicBool::new(false),
        });
        let client = Client(shared.clone(), Weak::new());
        for status in [Status::Cancelled, Status::Failed, Status::Succeeded] {
            let job = archive
                .export_job(options.clone(), &Cancellation::default())
                .unwrap();
            let id = shared.enqueue_task(1, Job::Export(job)).unwrap();
            {
                let mut state = shared.lock();
                assert!(state.tasks.export_leases.contains_key(&id));
                state.tasks.jobs.pop_front().unwrap();
                state.tasks.pending.get_mut(&id).unwrap().status = status;
                state.tasks.take_event().unwrap();
            }
            assert_eq!(client.release_export(id), status == Status::Succeeded);
        }
        std::fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn task_queue_counts_undelivered_terminals_and_command_bytes_are_bounded() {
        let shared = Shared {
            history: Default::default(),
            external_leases: Default::default(),
            selections: Default::default(),
            state: Mutex::new(State::default()),
            changed: Condvar::new(),
            admission_closed: AtomicBool::new(false),
        };
        let input =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/extract/stored.zip");
        let a = Archive::open(&input, &Cancellation::default()).unwrap();
        let options = extraction::Options {
            target: std::env::temp_dir().to_string_lossy().into(),
            all: true,
            selected: vec![],
            directory: String::new(),
            create_folder: false,
            shell_layout: 0,
            conflict: ConflictPolicy::Ask,
            allow_high_ratio: false,
        };
        for index in 0..extraction::MAX_TASKS {
            shared
                .enqueue_task(
                    101 + index as u64,
                    Job::Extract(
                        a.extraction_job(options.clone(), &Cancellation::default())
                            .unwrap(),
                    ),
                )
                .unwrap();
        }
        assert_eq!(
            shared.enqueue_task(
                1,
                Job::Extract(a.extraction_job(options, &Cancellation::default()).unwrap())
            ),
            Err("task_busy")
        );
        let mut state = shared.lock();
        assert_eq!(state.tasks.pending.len(), extraction::MAX_TASKS);
        assert_eq!(state.tasks.requests.len(), extraction::MAX_TASKS);
        assert!(state.tasks.retained.values().sum::<usize>() <= 64 * 1024 * 1024);
        // Initial updates are already receivable before an acceptance payload is
        // published, and ordinary request completion must not erase this relation.
        for id in 1..=extraction::MAX_TASKS as u64 {
            let (request, payload) = state.tasks.take_event().unwrap();
            assert_eq!(request, 100 + id);
            let Payload::Task(snapshot) = payload else {
                panic!("expected task snapshot")
            };
            assert_eq!(snapshot.id, id);
            assert_eq!(snapshot.session, a.key().session.get());
        }
        assert_eq!(state.tasks.requests.len(), extraction::MAX_TASKS);
        let mut terminal = state.tasks.latest[&1].clone();
        terminal.status = Status::Cancelled;
        drop(state);
        shared.publish_task(terminal);
        let mut state = shared.lock();
        let (request, payload) = state.tasks.take_event().unwrap();
        assert_eq!(request, 101);
        assert!(matches!(payload, Payload::Task(s) if s.id == 1 && s.status.terminal()));
        assert_eq!(state.tasks.requests.len(), extraction::MAX_TASKS - 1);
        assert!(!state.tasks.requests.contains_key(&1));
    }
}
