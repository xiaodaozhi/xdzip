// crates/xdzip-runtime/src/exporting.rs

//! Native file-promise publication, serialized with other heavy tasks and shutdown.
use crate::{
    creation,
    extraction::{Control, Snapshot, Status, TaskKind},
};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};
use xdzip_domain::path::PortablePath;
use xdzip_io::{FileIdentity, Grant, InputTree};
pub(crate) struct ExactFile {
    pub session: u64,
    pub protected: Vec<FileIdentity>,
    pub protected_paths: Vec<String>,
    pub overwrite: bool,
    #[cfg(windows)]
    pub original: String,
}
pub(crate) struct Job {
    pub source: String,
    pub local: Vec<String>,
    pub target: String,
    pub exact: Option<ExactFile>,
}
impl Job {
    pub fn retained_bytes(&self) -> usize {
        self.source.capacity()
            + self.local.iter().map(|s| s.capacity() + 24).sum::<usize>()
            + self.target.capacity()
            + self.exact.as_ref().map_or(0, |intent| {
                intent.protected.capacity() * std::mem::size_of::<FileIdentity>()
                    + intent
                        .protected_paths
                        .iter()
                        .map(|p| p.capacity() + std::mem::size_of::<String>())
                        .sum::<usize>()
                    + origin_bytes(intent)
            })
    }
}
fn origin_bytes(intent: &ExactFile) -> usize {
    #[cfg(windows)]
    return intent.original.capacity();
    #[cfg(not(windows))]
    {
        let _ = intent;
        0
    }
}
pub(crate) fn initial(job: &Job, id: u64) -> Snapshot {
    let target = Path::new(&job.target);
    let mut s = creation::initial(
        &creation::Job {
            target_identity: None,
            input_selection: None,
            options: creation::Options {
                exclusions: Default::default(),
                inputs: vec![],
                target: target.parent().unwrap_or(target).to_string_lossy().into(),
                name: target
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into(),
                method: 8,
                level: 6,
                conflict: crate::extraction::ConflictPolicy::Ask,
                sha256_manifest: false,
                volume_bytes: 0,
                solid: false,
                encrypt_headers: false,
                password: None,
            },
        },
        id,
    );
    if !job.local.is_empty() {
        s.target.clone_from(&job.target);
    }
    s.kind = TaskKind::ExportCopy;
    s.creating = false;
    s.source = job
        .exact
        .as_ref()
        .and_then(|intent| intent.protected_paths.first())
        .unwrap_or(&job.source)
        .clone();
    s.session = job.exact.as_ref().map_or(0, |intent| intent.session);
    s
}
pub(crate) fn run(job: Job, id: u64, control: &Control, publish: &mut dyn FnMut(Snapshot)) {
    let start = Instant::now();
    let mut s = initial(&job, id);
    let mut workspace = None;
    let result = (|| -> Result<(), &'static str> {
        s.status = Status::Preparing;
        publish(s.clone());
        let stopped = || control.cancel.check().is_err();
        let target = PathBuf::from(&job.target);
        let local = !job.local.is_empty();
        let inputs = if local {
            job.local.iter().map(PathBuf::from).collect()
        } else {
            vec![PathBuf::from(&job.source)]
        };
        let directory = if local {
            let dest = target.canonicalize().map_err(|_| "unsafe_target")?;
            for input in &inputs {
                let path = input.canonicalize().map_err(|_| "source_io")?;
                if dest.starts_with(&path) || path.parent() == Some(dest.as_path()) {
                    return Err("protected_source");
                }
                if std::fs::symlink_metadata(dest.join(input.file_name().ok_or("unsafe_name")?))
                    .is_ok()
                {
                    return Err("output_conflict");
                }
            }
            target.as_path()
        } else {
            target.parent().ok_or("unsafe_target")?
        };
        let tree = InputTree::scan(&inputs, vec![], &stopped).map_err(|e| e.code())?;
        if job.exact.is_some() && (tree.entries().len() != 1 || tree.entries()[0].directory) {
            return Err("invalid_selection");
        }
        let source_name = tree
            .entries()
            .first()
            .ok_or("invalid_selection")?
            .name
            .split('/')
            .next()
            .ok_or("unsafe_name")?
            .to_string();
        let mut protected = Vec::new();
        #[cfg(windows)]
        let mut origin = None;
        if let Some(intent) = &job.exact {
            protected.extend(&intent.protected);
            for raw in &intent.protected_paths {
                let path = Path::new(raw);
                if path == target {
                    return Err("protected_source");
                }
                match std::fs::File::open(path).and_then(|file| FileIdentity::read(&file)) {
                    Ok(identity) => protected.push(identity),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return Err("source_io"),
                }
            }
            #[cfg(windows)]
            {
                let original =
                    InputTree::scan(&[PathBuf::from(&intent.original)], vec![], &stopped)
                        .map_err(|error| error.code())?;
                origin = original
                    .open(0)
                    .map_err(|error| error.code())?
                    .origin_zone()
                    .map_err(|_| "source_io")?;
            }
        }
        let grant = Grant::for_selected_creation_with_sources(directory, &protected)
            .map_err(xdzip_io::OutputError::code)?;
        workspace = Some(grant.workspace(id).map_err(xdzip_io::OutputError::code)?);
        let w = workspace.as_mut().expect("created workspace");
        s.total_known = true;
        s.files = tree.entries().iter().filter(|e| !e.directory).count() as u64;
        s.declared_bytes = tree.total_bytes();
        let mut buffer = [0u8; 64 * 1024];
        for (index, entry) in tree.entries().iter().enumerate() {
            control.cancel.check().map_err(|_| "cancelled")?;
            let path = if local {
                PortablePath::parse(&entry.name).ok_or("unsafe_name")?
            } else {
                let basename = target
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or("unsafe_name")?;
                let root = PortablePath::parse(basename)
                    .filter(|p| p.parts().len() == 1)
                    .ok_or("unsafe_name")?;
                let suffix = entry.name.strip_prefix(&source_name).ok_or("unsafe_name")?;
                PortablePath::parse(&format!("{}{suffix}", root.display())).ok_or("unsafe_name")?
            };
            s.current = path.display();
            s.status = Status::Running;
            publish(s.clone());
            if entry.directory {
                grant
                    .ensure_directory(&path)
                    .map_err(xdzip_io::OutputError::code)?;
                continue;
            }
            let old = grant.existing(&path).map_err(xdzip_io::OutputError::code)?;
            if let Some(old) = &old {
                if tree.contains_identity(old.version.identity) {
                    return Err("protected_source");
                }
                if !job.exact.as_ref().is_some_and(|intent| intent.overwrite) {
                    return Err("output_conflict");
                }
            }
            let mut stage = w.stage().map_err(|_| "output_io")?;
            let mut reader = tree.open(index).map_err(|e| e.code())?;
            let mut bytes = 0u64;
            loop {
                control.cancel.check().map_err(|_| "cancelled")?;
                let n = reader.read(&mut buffer).map_err(|_| "source_changed")?;
                if n == 0 {
                    break;
                }
                bytes += n as u64;
                if bytes > entry.size {
                    return Err("source_changed");
                }
                stage.write_all(&buffer[..n]).map_err(|_| "output_io")?;
                s.decoded_bytes += n as u64;
                s.written_bytes += n as u64;
            }
            if bytes != entry.size {
                return Err("source_changed");
            }
            let _ = tree.open(index).map_err(|e| e.code())?;
            #[cfg(unix)]
            stage
                .restore_mode(reader.portable_mode().map_err(|e| e.code())?)
                .map_err(|_| "output_io")?;
            #[cfg(windows)]
            if let Some(zone) = if local {
                reader.origin_zone().map_err(|_| "source_io")?
            } else {
                origin
            } {
                stage
                    .preserve_origin(zone)
                    .map_err(xdzip_io::OutputError::code)?;
            }
            control.begin_commit()?;
            let receipt = w
                .commit(stage, &path, old.as_ref())
                .map_err(xdzip_io::OutputError::code)?;
            s.cleanup_warning |= receipt.cleanup_warning;
            s.committed_files += 1;
            s.committed_bytes += bytes;
            s.record(&path.display(), bytes, "completed", "");
            control.end_commit(false)?;
        }
        s.created_directories = tree.entries().iter().filter(|e| e.directory).count() as u64;
        tree.validate(&stopped).map_err(|e| e.code())?;
        control.complete()?;
        Ok(())
    })();
    s.status = Status::Cleaning;
    publish(s.clone());
    if let Some(w) = workspace {
        s.cleanup_warning |= w.cleanup().is_err();
    }
    s.status = if result.is_ok() {
        Status::Succeeded
    } else if control.cancel.check().is_err() {
        Status::Cancelled
    } else {
        Status::Failed
    };
    s.error = result.err().unwrap_or_default().into();
    s.elapsed_ms = start.elapsed().as_millis() as u64;
    control.mark_terminal();
    publish(s);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "xdzip-promise-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(p.join("source/root/empty")).unwrap();
            fs::create_dir(p.join("target")).unwrap();
            fs::write(p.join("source/root/file.txt"), b"verified contents").unwrap();
            Self(p)
        }
        fn job(&self) -> Job {
            Job {
                source: self.0.join("source/root").to_string_lossy().into(),
                target: self.0.join("target/renamed").to_string_lossy().into(),
                local: vec![],
                exact: None,
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn pane_copy_keeps_selection_and_refuses_descendants_and_name_conflicts() {
        let f = Fixture::new();
        fs::write(f.0.join("source/extra.txt"), b"extra").unwrap();
        let copy = |folder: &str, control: &Control| {
            let mut job = f.job();
            job.local = vec![
                job.source.clone(),
                f.0.join("source/extra.txt").to_string_lossy().into(),
            ];
            job.target = f.0.join(folder).to_string_lossy().into();
            let mut status = None;
            run(job, 1, control, &mut |s| status = Some(s.status));
            status.unwrap()
        };
        let ctl = Control::default();
        ctl.cancel.cancel();
        assert_eq!(copy("target", &ctl), Status::Cancelled);
        assert_eq!(
            copy("source/root/empty", &Control::default()),
            Status::Failed
        );
        assert_eq!(copy("target", &Control::default()), Status::Succeeded);
        assert!(f.0.join("target/root/empty").is_dir());
        assert_eq!(
            fs::read(f.0.join("target/root/file.txt")).unwrap(),
            b"verified contents"
        );
        assert_eq!(fs::read(f.0.join("target/extra.txt")).unwrap(), b"extra");
        fs::write(f.0.join("target/extra.txt"), b"keep").unwrap();
        assert_eq!(copy("target", &Control::default()), Status::Failed);
        assert_eq!(fs::read(f.0.join("target/extra.txt")).unwrap(), b"keep");
        assert_eq!(fs::read(f.0.join("source/extra.txt")).unwrap(), b"extra");
    }
    #[test]
    fn file_promise_preserves_tree_and_empty_directory_under_destination_name() {
        let f = Fixture::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(
                f.0.join("source/root/file.txt"),
                fs::Permissions::from_mode(0o751),
            )
            .unwrap();
        }
        let mut last = None;
        run(f.job(), 1, &Control::default(), &mut |s| {
            if s.status.terminal() {
                last = Some(s)
            }
        });
        let result = last.unwrap();
        assert_eq!(result.status, Status::Succeeded, "{}", result.error);
        assert_eq!(
            fs::read(f.0.join("target/renamed/file.txt")).unwrap(),
            b"verified contents"
        );
        assert!(f.0.join("target/renamed/empty").is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(f.0.join("target/renamed/file.txt"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o751
            );
        }
    }
    #[test]
    fn file_promise_refuses_overwrite_and_cancel_keeps_existing_bytes() {
        let f = Fixture::new();
        fs::create_dir(f.0.join("target/renamed")).unwrap();
        fs::write(f.0.join("target/renamed/file.txt"), b"user bytes").unwrap();
        let mut last = None;
        run(f.job(), 1, &Control::default(), &mut |s| {
            if s.status.terminal() {
                last = Some(s)
            }
        });
        assert_eq!(last.unwrap().status, Status::Failed);
        assert_eq!(
            fs::read(f.0.join("target/renamed/file.txt")).unwrap(),
            b"user bytes"
        );
        let control = Control::default();
        control.cancel();
        let mut last = None;
        run(f.job(), 2, &control, &mut |s| {
            if s.status.terminal() {
                last = Some(s)
            }
        });
        assert_eq!(last.unwrap().status, Status::Cancelled);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn file_promises_publish_in_shared_apfs_without_inheriting_write_access() {
        use std::{os::unix::fs::PermissionsExt, process::Command};

        let fixture = Fixture::new();
        let root = fixture.0.join("target");
        assert!(Command::new("/bin/chmod")
            .args(["+a", "group:everyone allow add_file,add_subdirectory,delete_child,file_inherit,directory_inherit"])
            .arg(&root)
            .status().unwrap().success());
        let (client, mut receiver) = crate::service::start().unwrap();
        let mut publish = |job: Job| {
            use crate::service::{Command, Payload};
            let request = client
                .submit_wait(Command::PublishExport {
                    source: job.source,
                    target: job.target,
                })
                .unwrap();
            loop {
                let event = receiver.receive().unwrap();
                if event.request != request {
                    continue;
                }
                match event.payload {
                    Payload::Task(snapshot) if snapshot.status.terminal() => break snapshot,
                    Payload::Finished(error) => assert!(error.is_empty(), "{error}"),
                    _ => (),
                }
            }
        };
        assert_eq!(publish(fixture.job()).status, Status::Succeeded);
        assert_eq!(
            fs::read(root.join("renamed/file.txt")).unwrap(),
            b"verified contents"
        );
        assert_eq!(fs::read_dir(root.join("renamed/empty")).unwrap().count(), 0);
        let single = || Job {
            local: vec![],
            exact: None,
            source: fixture
                .0
                .join("source/root/file.txt")
                .to_string_lossy()
                .into(),
            target: root.join("selected-name.txt").to_string_lossy().into(),
        };
        assert_eq!(publish(single()).status, Status::Succeeded);
        assert_eq!(
            fs::read(root.join("selected-name.txt")).unwrap(),
            b"verified contents"
        );
        fs::write(root.join("selected-name.txt"), b"existing bytes").unwrap();
        assert_eq!(publish(single()).error, "output_conflict");
        assert_eq!(
            fs::read(root.join("selected-name.txt")).unwrap(),
            b"existing bytes"
        );
        let denied = fixture.0.join("denied");
        fs::create_dir(&denied).unwrap();
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o500)).unwrap();
        assert_eq!(
            publish(Job {
                target: denied.join("no-output.txt").to_string_lossy().into(),
                ..single()
            })
            .error,
            "destination_access_denied"
        );
        assert_eq!(fs::read_dir(&denied).unwrap().count(), 0);
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        client.shutdown();
        while receiver.receive().is_some() {}
    }
}
