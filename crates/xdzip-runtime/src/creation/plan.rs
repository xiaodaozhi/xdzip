//! Read-only creation planning, using the encoder's exact source admission.
use super::*;
use serde_json::{Value, json};
use xdzip_domain::pattern::Exclusions;

type Result<T> = std::result::Result<T, &'static str>;

fn check(stop: &dyn Fn() -> bool) -> Result<()> {
    if stop() { Err("cancelled") } else { Ok(()) }
}

// Ignore directory timestamps: creating our private staging directory may
// legitimately change them. Membership, identities and file versions still bind.
pub(super) fn fingerprint(tree: &InputTree, stop: &dyn Fn() -> bool) -> Result<String> {
    let mut hash = Sha256::new();
    for (i, e) in tree.entries().iter().enumerate() {
        check(stop)?;
        hash.update((e.name.len() as u64).to_le_bytes());
        hash.update(e.name.as_bytes());
        hash.update(tree.plan_identity(i).encode());
        hash.update([e.directory as u8]);
        if !e.directory {
            hash.update(e.size.to_le_bytes());
            hash.update(format!("{:?}", e.modified));
        }
    }
    for (name, contents) in tree.plan_inputs() {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name);
        hash.update((contents.len() as u64).to_le_bytes());
        hash.update(contents);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn settings(mut rules: Exclusions, v: &Value) -> Option<Exclusions> {
    rules.project = v["project"].as_str()?.to_owned();
    if rules.project.len() > 255 {
        return None;
    }
    for name in v["omit"].as_array()? {
        let name = name.as_str()?;
        if name.is_empty() || name.len() > 4096 || rules.omitted.len() >= 4096 {
            return None;
        }
        rules.omitted.insert(name.to_owned());
    }
    (rules.retained_bytes() <= 1024 * 1024).then_some(rules)
}

/// A reviewed request carries only options and a comparison token. It never
/// authorizes file access or supplies entries directly to an encoder.
pub fn reviewed(rules: Exclusions, input: &str) -> Option<Exclusions> {
    if input.is_empty() {
        return Some(rules);
    }
    if input.len() > 1024 * 1024 {
        return None;
    }
    let v: Value = serde_json::from_str(input).ok()?;
    let mut rules = settings(rules, &v)?;
    let stamp = v["stamp"].as_str()?;
    if stamp.len() != 64 || !stamp.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    rules.expected = stamp.into();
    Some(rules)
}

fn sensitive(name: &str, dir: bool) -> &'static str {
    let leaf = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    if dir {
        return if matches!(leaf.as_str(), ".git" | ".svn" | ".hg") {
            "repo"
        } else {
            ""
        };
    }
    if leaf == ".env"
        || leaf.starts_with(".env.")
        || matches!(
            leaf.as_str(),
            ".npmrc"
                | ".pypirc"
                | ".netrc"
                | "credentials"
                | "credentials.json"
                | "secrets.json"
                | "appsettings.production.json"
                | "auth.json"
        )
    {
        "config"
    } else if matches!(
        leaf.as_str(),
        "id_rsa" | "id_dsa" | "id_ecdsa" | "id_ed25519"
    ) || [".key", ".pem", ".pfx", ".p12", ".ppk"]
        .iter()
        .any(|s| leaf.ends_with(s))
    {
        "key"
    } else {
        ""
    }
}

fn inspect(request: &str, stop: &dyn Fn() -> bool) -> Result<Value> {
    if request.len() > 8 * 1024 * 1024 {
        return Err("resource_limit");
    }
    let v: Value = serde_json::from_str(request).map_err(|_| "invalid_creation_options")?;
    let paths = v["paths"]
        .as_array()
        .ok_or("invalid_path")?
        .iter()
        .map(|p| p.as_str().map(PathBuf::from).ok_or("invalid_path"))
        .collect::<Result<Vec<_>>>()?;
    let names = v["names"].as_array().ok_or("unsafe_name")?;
    let separate = v["separate"] == true;
    if paths.is_empty()
        || paths.len() > 100_000
        || names.len() > 1024
        || names.len() != if separate { paths.len() } else { 1 }
    {
        return Err("resource_limit");
    }
    let target = Path::new(v["target"].as_str().ok_or("invalid_path")?);
    if !target.is_absolute() {
        return Err("invalid_path");
    }
    let manual = v["manual"].as_str().unwrap_or_default();
    let base = Exclusions::parse(manual.split([';', '；']).filter(|s| !s.trim().is_empty()))
        .ok_or("invalid_rules")?;
    let volume = v["volume"].as_u64().ok_or("invalid_creation_options")?;
    if volume > 24 * 1024 * 1024 * 1024 {
        return Err("invalid_creation_options");
    }
    // Look for tails of previous groups as well as the first volume. The
    // publication grant still rechecks all names when the job commits.
    let mut tails = std::collections::HashSet::new();
    if volume > 0 {
        for (i, item) in std::fs::read_dir(target)
            .map_err(|_| "source_io")?
            .enumerate()
        {
            check(stop)?;
            if i >= 100_000 {
                return Err("resource_limit");
            }
            let leaf = item.map_err(|_| "source_io")?.file_name();
            if let Some((base, _)) = leaf.to_str().and_then(crate::source::numbered_volume_name) {
                tails.insert(base.to_ascii_lowercase());
            }
        }
    }
    let mut unique = std::collections::HashSet::new();
    let mut rows = Vec::new();
    let mut outputs = Vec::new();
    let mut bytes = 0u64;
    let mut count = 0;
    let mut risks = 0;
    let mut skipped = 0;
    let mut used = 0;
    for (index, item) in names.iter().enumerate() {
        check(stop)?;
        let name = item.as_str().ok_or("unsafe_name")?;
        let format = creation_format(name).ok_or("unsafe_name")?;
        if name.len() > if volume > 0 { 250 } else { 255 }
            || !PortablePath::parse(name).is_some_and(|p| p.parts().len() == 1)
            || !unique.insert(name.to_lowercase())
        {
            return Err("unsafe_name");
        }
        let group = if separate {
            &paths[index..=index]
        } else {
            &paths
        };
        let mut policy = json!({"project":v["project"],"omit":v["omitted"].get(index.to_string()).cloned().unwrap_or(json!([]))});
        let mut rules = settings(base.clone(), &policy).ok_or("invalid_rules")?;
        rules.review = true;
        let tree = InputTree::scan_selected_for_archive(
            group,
            None,
            vec![],
            stop,
            format.descriptor().container != "single-file",
            rules,
        )
        .map_err(|e| e.code())?;
        policy["stamp"] = json!(fingerprint(&tree, stop)?);
        bytes += tree.total_bytes();
        let parts = if volume > 0 {
            tree.total_bytes().div_ceil(volume).max(1)
        } else {
            0
        };
        let conflict = if volume > 0 {
            tails.contains(&name.to_ascii_lowercase())
        } else {
            target.join(name).symlink_metadata().is_ok()
        };
        outputs.push(json!({"name":name,"policy":policy,"size":tree.total_bytes(),"count":tree.entries().len(),"parts":parts,"conflict":conflict}));
        for e in tree.entries() {
            check(stop)?;
            used += e.name.len();
            if used > 16 * 1024 * 1024 || rows.len() >= 100_000 {
                return Err("resource_limit");
            }
            let risk = sensitive(&e.name, e.directory);
            risks += usize::from(!risk.is_empty());
            rows.push(
                json!({"path":e.name,"size":e.size,"dir":e.directory,"risk":risk,"index":index}),
            );
            count += 1;
        }
        for (path, why) in tree.omissions() {
            check(stop)?;
            used += path.len() + why.len();
            if used > 16 * 1024 * 1024 || rows.len() >= 100_000 {
                return Err("resource_limit");
            }
            rows.push(json!({"path":path,"why":why,"index":index}));
            skipped += 1;
        }
    }
    Ok(
        json!({"rows":rows,"outputs":outputs,"size":bytes,"count":count,"risks":risks,"skipped":skipped}),
    )
}

/// The desktop worker owns both buffers. No file contents or OS errors are returned.
pub fn preview(request: &str, stop: &dyn Fn() -> bool) -> String {
    match inspect(request, stop) {
        Ok(report) => report.to_string(),
        Err(error) => json!({"error":error}).to_string(),
    }
}
