// Per editing session, outside the LaTeX tree. Every room starts a new file,
// so a torn final write on process exit can never poison subsequent records.
use crate::{
    auth::sha256_hex,
    error::{AppError, AppResult},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
struct Edit {
    at: i64,
    from: usize,
    to: usize,
    insert: String,
    hash: String,
}

impl Edit {
    fn between(old: &str, new: &str) -> Self {
        let from = old
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>();
        let common = old[from..]
            .chars()
            .rev()
            .zip(new[from..].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>();
        Self {
            at: chrono::Utc::now().timestamp_millis(),
            from,
            to: old.len() - common,
            insert: new[from..new.len() - common].into(),
            hash: sha256_hex(new),
        }
    }
}

// The caller holds the project gate. A failed append terminates this room.
pub fn record(dir: &Path, id: Uuid, revision: Uuid, path: &str, old: &str, new: &str) -> AppResult<()> {
    fs::create_dir_all(dir)?;
    let mut out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(id.to_string()))?;
    let mut row = Vec::new();
    if out.metadata()?.len() == 0 {
        writeln!(row, "{revision}\t{path}")?;
        serde_json::to_writer(&mut row, &Edit::between("", old)).map_err(anyhow::Error::from)?;
        row.push(b'\n');
    }
    serde_json::to_writer(&mut row, &Edit::between(old, new)).map_err(anyhow::Error::from)?;
    row.push(b'\n');
    out.write_all(&row)?;
    out.sync_data()?;
    Ok(())
}

// Legacy sessions have only a path. Keep them readable without granting overwrite rights.
fn identity(line: &mut String) -> Option<Uuid> {
    let (prefix, path) = line.split_once('\t')?;
    let revision = Uuid::parse_str(prefix).ok()?;
    *line = path.to_owned();
    Some(revision)
}

#[derive(Serialize)]
pub struct Session {
    id: String,
    path: String,
    at: chrono::DateTime<chrono::Utc>,
}
pub fn list(dir: &Path, paths: &std::collections::HashMap<Uuid,String>) -> AppResult<Vec<Session>> {
    let mut sessions = Vec::new();
    if !dir.exists() {
        return Ok(sessions);
    }
    for item in fs::read_dir(dir)? {
        let file = item?;
        let Ok(id) = Uuid::parse_str(&file.file_name().to_string_lossy()) else {
            continue;
        };
        let mut path = String::new();
        BufReader::new(fs::File::open(file.path())?).read_line(&mut path)?;
        if path.ends_with('\n') {
            path.pop();
            if let Some(current) = identity(&mut path).and_then(|id| paths.get(&id)) {
                path.clone_from(current);
            }
            sessions.push(Session {
                id: id.to_string(),
                path,
                at: file.metadata()?.modified()?.into(),
            });
        }
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.at));
    Ok(sessions)
}

#[derive(Serialize)]
pub struct Version {
    #[serde(skip)]
    pub revision: Option<Uuid>,
    pub path: String,
    pub content: String,
    at: i64,
    index: usize,
    count: usize,
    position: usize,
}
pub fn read(dir: &Path, id: Uuid, index: Option<usize>) -> AppResult<Version> {
    let mut reader = BufReader::new(fs::File::open(dir.join(id.to_string()))?);
    let mut path = String::new();
    reader.read_line(&mut path)?;
    let corrupt = || AppError::Conflict("这份记录不完整，请选择其他时间".into());
    if path.pop() != Some('\n') {
        return Err(corrupt());
    }
    let mut version = Version {
        revision: identity(&mut path),
        path,
        content: String::new(),
        at: 0,
        index: 0,
        count: 0,
        position: 0,
    };
    let mut row = Vec::new();
    let mut hash = String::new();
    loop {
        row.clear();
        reader.read_until(b'\n', &mut row)?;
        if !row.ends_with(b"\n") {
            break;
        }
        let i = version.count;
        version.count += 1;
        if index.is_some_and(|step| step < i) {
            continue;
        }
        let edit: Edit = serde_json::from_slice(&row).map_err(|_| corrupt())?;
        if version.content.get(edit.from..edit.to).is_none() {
            return Err(corrupt());
        }
        version
            .content
            .replace_range(edit.from..edit.to, &edit.insert);
        version.at = edit.at;
        version.index = i;
        version.position = edit.from;
        hash = edit.hash;
    }
    if index.is_some_and(|step| step >= version.count) || sha256_hex(&version.content) != hash {
        return Err(corrupt());
    }
    version.position = version.content[..version.position].encode_utf16().count();
    Ok(version)
}

#[test]
fn every_ack_including_unicode_can_be_replayed_after_a_torn_append() {
    let id = Uuid::new_v4();
    let root = std::env::temp_dir().join(id.to_string());
    let docs = ["a🦑80甲", "a🦖78甲", "🦖78甲", "", "行一\n行二\n"];
    for pair in docs.windows(2) {
        record(&root, id, id, "章节/一.tex", pair[0], pair[1]).unwrap();
    }
    fs::OpenOptions::new()
        .append(true)
        .open(root.join(id.to_string()))
        .unwrap()
        .write_all(b"{\xe4")
        .unwrap();
    let moved = std::collections::HashMap::from([(id, "new.tex".to_string())]);
    assert_eq!(list(&root, &moved).unwrap()[0].path, "new.tex");
    for (i, text) in docs.iter().enumerate() {
        assert_eq!(&read(&root, id, Some(i)).unwrap().content, text);
    }
    assert!(read(&root, id, Some(docs.len())).is_err());
    fs::remove_dir_all(root).unwrap();
}
