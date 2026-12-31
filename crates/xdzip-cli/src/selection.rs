//! CLI selection resolves names once in the session that performs the operation.
use super::*;
use runtime::Runtime;
use xdzip_domain::pattern::Exclusions;
use xdzip_runtime::{
    catalog::PhysicalEntry,
    service::Payload,
    updating::{EntryEdit, EntryEditOptions},
};

pub struct Filters {
    include: Exclusions,
    exclude: Exclusions,
}
impl Filters {
    pub fn parse(args: &ArgMatches) -> Result<Option<Self>> {
        let parse = |key| {
            Exclusions::parse(
                args.get_many::<String>(key)
                    .into_iter()
                    .flatten()
                    .map(String::as_str),
            )
            .ok_or_else(|| Failure::usage("invalid_pattern"))
        };
        let include = parse("include")?;
        let exclude = parse("exclude")?;
        Ok((!include.is_empty() || !exclude.is_empty()).then_some(Self { include, exclude }))
    }
    pub fn matches(&self, entry: &PhysicalEntry) -> bool {
        let Some(path) = entry.path.as_deref() else {
            return false;
        };
        let path = path.trim_end_matches('/');
        let matches = |patterns: &Exclusions| {
            patterns.matches(path, entry.directory)
                || path
                    .match_indices('/')
                    .any(|(at, _)| patterns.matches(&path[..at], true))
        };
        !matches(&self.exclude) && (self.include.is_empty() || matches(&self.include))
    }
}
fn ids(args: &ArgMatches) -> Vec<u64> {
    args.get_many::<u64>("entry-id")
        .into_iter()
        .flatten()
        .copied()
        .collect()
}
impl Runtime {
    pub fn page(&mut self, offset: u64) -> Result<(Vec<PhysicalEntry>, u64)> {
        let replies = self.call(Command::Catalog {
            session: self.session,
            offset,
        })?;
        for reply in replies {
            if let Payload::Catalog { entries, total, .. } = reply {
                if offset < total && entries.is_empty() {
                    return Err("invalid_runtime_reply".into());
                }
                return Ok((entries, total));
            }
        }
        Err("invalid_runtime_reply".into())
    }

    pub fn physical(&mut self, id: u64) -> Result<PhysicalEntry> {
        let offset = id.checked_sub(1).ok_or("invalid_entry_id")?;
        self.page(offset)?
            .0
            .into_iter()
            .next()
            .filter(|e| e.id == id)
            .ok_or_else(|| "invalid_entry_id".into())
    }

    pub fn output_selection(&mut self, args: &ArgMatches, key: &str) -> Result<Vec<String>> {
        let members = strings(args, key);
        let mut ids = ids(args);
        if let Some(rules) = Filters::parse(args)? {
            if !members.is_empty() || !ids.is_empty() {
                return Err(Failure::usage("invalid_selection"));
            }
            // Sending a directory ID would expand its excluded descendants again.
            let mut offset = 0;
            loop {
                let (page, total) = self.page(offset)?;
                offset += page.len() as u64;
                for entry in page {
                    if !entry.directory && rules.matches(&entry) {
                        if entry.link {
                            return Err("unsupported_feature".into());
                        }
                        if ids.len() >= 100_000 {
                            return Err("resource_limit".into());
                        }
                        ids.push(entry.id);
                    }
                }
                if offset >= total {
                    break;
                }
            }
            if ids.is_empty() {
                return Err("member_not_found".into());
            }
        }
        Ok(self.select(members, ids, String::new())?.0)
    }

    pub fn submit_edit(
        &mut self,
        name: &str,
        args: &ArgMatches,
        edit: xdzip_runtime::updating::VolumeEdit,
    ) -> Result<Response> {
        use xdzip_runtime::updating::VolumeEdit;
        let session = self.session;
        let command = if let Some(path) = args.get_one::<String>("save-as") {
            let dest = absolute(path)?;
            let parent = dest.parent().ok_or("invalid_archive_name")?;
            let output = xdzip_runtime::creation::VolumeOutput {
                target: path_text(parent)?,
                name: dest
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("invalid_archive_name")?
                    .to_owned(),
                volume_bytes: 0,
                target_identity: Some(
                    xdzip_io::Grant::for_selected_creation(parent)
                        .map_err(xdzip_io::OutputError::code)?
                        .identity(),
                ),
            };
            Command::EditVolumes {
                session,
                output,
                edit,
            }
        } else {
            match edit {
                VolumeEdit::Add(options) => Command::Update { session, options },
                VolumeEdit::Entries(options) => Command::EditEntries { session, options },
            }
        };
        self.task(name, command)
    }

    pub fn edit(&mut self, command: &str, args: &ArgMatches) -> Result<Response> {
        let mut members = strings(args, "members");
        let ids = ids(args);
        let action = if command == "rename" {
            if members.len() + ids.len() != 2 {
                return Err(Failure::usage("invalid_selection"));
            }
            let name = members
                .pop()
                .ok_or_else(|| Failure::usage("invalid_selection"))?;
            if !xdzip_runtime::updating::valid_entry_name(&name) {
                return Err(Failure::usage("entry_name_invalid"));
            }
            EntryEdit::Rename(name)
        } else {
            EntryEdit::Delete
        };
        // A trailing slash explicitly requests a directory, never an ordinary file.
        for member in members.iter().filter(|s| s.ends_with('/')) {
            self.select(vec![], vec![], member.clone())?;
        }
        let selected = self.select(members.clone(), ids.clone(), String::new())?.0;
        if selected.is_empty() {
            return Err(Failure::usage("invalid_selection"));
        }
        // A synthetic directory has no catalog row. Derive the common parent
        // from the validated spelling or the first physical record. The edit
        // transaction also checks every selector against this exact directory.
        let path = if let Some(member) = members.first() {
            member.clone()
        } else {
            self.physical(ids[0])?.path.ok_or("unsafe_name")?
        };
        let parent = path
            .trim_end_matches('/')
            .rsplit_once('/')
            .map_or("", |(p, _)| p);
        let directory = self.select(vec![], vec![], parent.to_owned())?.1;
        self.submit_edit(
            command,
            args,
            xdzip_runtime::updating::VolumeEdit::Entries(EntryEditOptions {
                selected,
                directory,
                action,
            }),
        )
    }
}
