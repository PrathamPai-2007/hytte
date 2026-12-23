//! Portable local backup and offline restore of Hytte's user data.

use crate::shelf::ShelfItem;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const DATA_LIMIT: usize = 32 * 1024 * 1024;
const ARCHIVE_LIMIT: usize = 70 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    format: u8,
    config: Option<String>,
    jots: Option<serde_json::Value>,
    projects: Option<serde_json::Value>,
    shelf: Option<Vec<BackupItem>>,
}

#[derive(Serialize, Deserialize)]
struct BackupItem {
    item: ShelfItem,
    content: Option<String>,
}

fn io_error(detail: impl ToString) -> io::Error {
    io::Error::other(detail.to_string())
}

fn read_limited(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)?;
    if data.len() > limit {
        return Err(io_error(format!(
            "{} exceeds the backup size limit",
            path.display()
        )));
    }
    Ok(data)
}

fn optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match read_limited(path, DATA_LIMIT) {
        Ok(data) => Ok(Some(data)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn optional_json<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    optional(path)?
        .map(|data| serde_json::from_slice(&data).map_err(io_error))
        .transpose()
}

fn encode(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        result.push(char::from(HEX[(byte >> 4) as usize]));
        result.push(char::from(HEX[(byte & 15) as usize]));
    }
    result
}

fn decode(value: &str) -> io::Result<Vec<u8>> {
    fn digit(b: u8) -> io::Result<u8> {
        match b {
            b'0'..=b'9' => Ok(b - b'0'),
            b'a'..=b'f' => Ok(b - b'a' + 10),
            _ => Err(io_error("Invalid Shelf file data")),
        }
    }
    if !value.len().is_multiple_of(2) {
        return Err(io_error("Invalid Shelf file data"));
    }
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| Ok(digit(b[0])? * 16 + digit(b[1])?))
        .collect()
}

fn backup_at(root: &Path, items: Option<Vec<ShelfItem>>) -> io::Result<Backup> {
    let config = optional(&root.join("config.toml"))?
        .map(String::from_utf8)
        .transpose()
        .map_err(io_error)?;
    let jots = optional_json(&root.join("jot.json"))?;
    let projects = optional_json(&root.join("projects.json"))?;
    let shelf = if let Some(items) = items {
        let mut remaining = DATA_LIMIT;
        let mut archived = Vec::new();
        for item in items {
            let content = if !item.is_dir && item.path.is_file() {
                let bytes = read_limited(&item.path, remaining)?;
                remaining -= bytes.len();
                Some(encode(&bytes))
            } else {
                None
            };
            archived.push(BackupItem { item, content });
        }
        Some(archived)
    } else {
        None
    };
    Ok(Backup {
        format: 1,
        config,
        jots,
        projects,
        shelf,
    })
}

fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().create_new(true).write(true).open(path)?;
    if let Err(error) = file.write_all(data).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

pub fn export(path: &Path, include_shelf: bool) -> io::Result<()> {
    let shelf = if include_shelf {
        Some(optional_json(&crate::config::data_dir().join("shelf.json"))?.unwrap_or_default())
    } else {
        None
    };
    export_shelf(path, shelf)
}

pub fn export_shelf(path: &Path, shelf: Option<Vec<ShelfItem>>) -> io::Result<()> {
    let data =
        serde_json::to_vec(&backup_at(&crate::config::data_dir(), shelf)?).map_err(io_error)?;
    if data.len() > ARCHIVE_LIMIT {
        return Err(io_error("Backup exceeds its total size limit"));
    }
    write_new(path, &data)
}

pub fn dated_path(dir: &Path, prefix: &str) -> PathBuf {
    dir.join(format!("{prefix}-{}.hytte.json", crate::timer::now_ms()))
}

struct RestoreResult {
    safety: PathBuf,
    missing: Vec<PathBuf>,
    unlinked: usize,
}

impl std::fmt::Display for RestoreResult {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(
            out,
            "Restored. Previous settings and lists: {}",
            self.safety.display()
        )?;
        if self.unlinked > 0 {
            writeln!(
                out,
                "{} project attachment links are unavailable.",
                self.unlinked
            )?;
        }
        for path in &self.missing {
            writeln!(out, "Unavailable Shelf path: {}", path.display())?;
        }
        Ok(())
    }
}

fn restore_at(root: &Path, path: &Path) -> io::Result<RestoreResult> {
    let archive: Backup =
        serde_json::from_slice(&read_limited(path, ARCHIVE_LIMIT)?).map_err(io_error)?;
    if archive.format != 1 {
        return Err(io_error("Unsupported backup format"));
    }
    if archive
        .config
        .as_deref()
        .is_some_and(|text| crate::config::parse(text).is_none())
    {
        return Err(io_error("Backup contains invalid settings"));
    }
    if archive
        .jots
        .as_ref()
        .is_some_and(|value| !crate::jot::validate_backup(value))
    {
        return Err(io_error("Backup contains an invalid notes and to-do list"));
    }
    let projects = archive
        .projects
        .as_ref()
        .map(|value| {
            serde_json::from_value::<crate::ui_state::ProjectStore>(value.clone()).map_err(io_error)
        })
        .transpose()?;
    let mut shelf: Vec<ShelfItem> = optional_json(&root.join("shelf.json"))?.unwrap_or_default();
    let mut missing: Vec<PathBuf> = shelf
        .iter()
        .filter(|item| !item.path.exists())
        .map(|item| item.path.clone())
        .collect();
    shelf.retain(|item| item.path.exists());
    let mut created = Vec::new();
    let mut changes = Vec::new();
    if let Some(config) = archive.config {
        changes.push(("config.toml", config.into_bytes()));
    }
    let empty_jots = serde_json::json!({"next": 0, "items": []});
    changes.push((
        "jot.json",
        serde_json::to_vec(archive.jots.as_ref().unwrap_or(&empty_jots)).map_err(io_error)?,
    ));
    let empty_projects = crate::ui_state::ProjectStore::default();
    changes.push((
        "projects.json",
        serde_json::to_vec(projects.as_ref().unwrap_or(&empty_projects)).map_err(io_error)?,
    ));

    fs::create_dir_all(root)?;
    let safety = dated_path(root, "before-restore");
    let original = backup_at(root, None)?;
    write_new(&safety, &serde_json::to_vec(&original).map_err(io_error)?)?;

    let result = (|| -> io::Result<()> {
        if let Some(items) = archive.shelf {
            let dir = root.join("shelf");
            fs::create_dir_all(&dir)?;
            if items.len() > 128 {
                return Err(io_error("Too many Shelf items in backup"));
            }
            let mut bytes = 0usize;
            for BackupItem { mut item, content } in items {
                if shelf.iter().any(|saved| saved.id == item.id) {
                    continue;
                }
                if let Some(content) = content {
                    let data = decode(&content)?;
                    bytes = bytes.saturating_add(data.len());
                    if bytes > DATA_LIMIT {
                        return Err(io_error("Shelf files exceed the backup size limit"));
                    }
                    let ext = item
                        .path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .filter(|ext| {
                            !ext.is_empty()
                                && ext.len() <= 12
                                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                        })
                        .unwrap_or("bin");
                    let target = dir.join(format!(
                        "restored-{}-{}.{ext}",
                        crate::timer::now_ms(),
                        item.id
                    ));
                    write_new(&target, &data)?;
                    created.push(target.clone());
                    item.path = target;
                    item.owned = true;
                    item.is_dir = false;
                } else if !item.path.is_absolute() || !item.path.exists() {
                    missing.push(item.path);
                    continue;
                } else {
                    item.owned = false;
                }
                shelf.push(item);
            }
            changes.push(("shelf.json", serde_json::to_vec(&shelf).map_err(io_error)?));
        }

        let before = changes
            .iter()
            .map(|(name, _)| {
                let path = root.join(name);
                Ok((path.clone(), optional(&path)?))
            })
            .collect::<io::Result<Vec<_>>>()?;
        for (index, ((_, data), (target, _))) in changes.iter().zip(&before).enumerate() {
            if let Err(write_error) = crate::setup::write_file(target, data) {
                for (path, data) in before[..index].iter().rev() {
                    let reversal = match data {
                        Some(data) => crate::setup::write_file(path, data),
                        None => fs::remove_file(path),
                    };
                    if reversal.is_err() {
                        return Err(io_error(format!("Could not finish or reverse the restore. Previous settings and lists: {}", safety.display())));
                    }
                }
                return Err(write_error);
            }
        }
        Ok(())
    })();
    if let Err(error) = result {
        // Shelf is written last. Its staged copies are unreferenced if any write failed.
        for file in created {
            let _ = fs::remove_file(file);
        }
        return Err(error);
    }
    let notes = archive.jots;
    let mut unlinked = 0;
    if let Some(projects) = projects {
        for item in projects.pins.values().flatten() {
            let exists = match item {
                crate::ui_state::Attachment::File(id) => shelf.iter().any(|item| item.id == *id),
                crate::ui_state::Attachment::Note(id) => notes
                    .as_ref()
                    .and_then(|notes| notes["items"].as_array())
                    .is_some_and(|items| items.iter().any(|item| item["id"].as_u64() == Some(*id))),
            };
            if !exists {
                unlinked += 1;
            }
        }
    }
    Ok(RestoreResult {
        safety,
        missing,
        unlinked,
    })
}

fn restore(path: &Path, wait: bool) -> io::Result<RestoreResult> {
    let mutex = format!("HytteSingleInstance{}", hytte_proto::instance_suffix());
    let mut guard = crate::single_instance::acquire(&mutex);
    if wait {
        for _ in 0..100 {
            if guard.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            guard = crate::single_instance::acquire(&mutex);
        }
    }
    let _guard = guard.map_err(|_| io_error("Quit Hytte before restoring its data"))?;
    restore_at(&crate::config::data_dir(), path)
}

pub fn cli(args: &[String]) -> Result<String, String> {
    let result = match args {
        [command, path] if command == "export" => export(Path::new(path), false).map(|()| format!("Backup written to {path}")),
        [command, path, flag] if command == "export" && flag == "--shelf" => export(Path::new(path), true).map(|()| format!("Backup written to {path}")),
        [command, path, flag] if command == "restore" && flag == "--yes" => restore(Path::new(path), false).map(|result| result.to_string()),
        _ => return Err("Usage: hytte backup export FILE [--shelf] or hytte backup restore FILE --yes (quit Hytte and use a trusted backup)".into()),
    };
    result.map_err(|error| error.to_string())
}

#[cfg(windows)]
pub fn restore_and_restart(source: &Path) {
    let status = match restore(source, true) {
        Ok(result) => result.to_string(),
        Err(error) => format!("Restore failed: {error}"),
    };
    let root = crate::config::data_dir();
    let _ = crate::setup::write_file(&root.join("restore-status.txt"), status.as_bytes());
    if let Ok(exe) = std::env::current_exe() {
        let _ = crate::spawn_detached(&exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_keeps_local_shelf_copies_and_restores_archive_data() {
        let dir = std::env::temp_dir().join(format!("hytte-backup-test-{}", std::process::id()));
        let root = dir.join("profile");
        fs::create_dir_all(root.join("shelf")).unwrap();
        let original = root.join("shelf").join("existing.txt");
        fs::write(&original, b"existing").unwrap();
        fs::write(
            root.join("shelf.json"),
            serde_json::to_vec(&[ShelfItem {
                id: 9,
                path: original.clone(),
                name: "existing.txt".into(),
                is_dir: false,
                owned: true,
                pinned: false,
                collection: None,
            }])
            .unwrap(),
        )
        .unwrap();
        let archive = dir.join("portable.json");
        let data = Backup {
            format: 1,
            config: Some("[general]\nautostart = false\n".into()),
            jots: Some(serde_json::json!({"next": 0, "items": []})),
            projects: None,
            shelf: Some(vec![BackupItem {
                item: ShelfItem {
                    id: 10,
                    path: "missing.txt".into(),
                    name: "restored.txt".into(),
                    is_dir: false,
                    owned: true,
                    pinned: false,
                    collection: None,
                },
                content: Some(encode(b"portable")),
            }]),
        };
        fs::write(&archive, serde_json::to_vec(&data).unwrap()).unwrap();
        let result = restore_at(&root, &archive).unwrap();
        assert!(result.safety.exists());
        let shelf: Vec<ShelfItem> = optional_json(&root.join("shelf.json")).unwrap().unwrap();
        assert_eq!(shelf.len(), 2);
        assert_eq!(fs::read(&original).unwrap(), b"existing");
        assert_eq!(fs::read(&shelf[1].path).unwrap(), b"portable");
        assert!(result.missing.is_empty());
        let mut data = data;
        data.config = Some("broken [".into());
        fs::write(&archive, serde_json::to_vec(&data).unwrap()).unwrap();
        assert!(restore_at(&root, &archive).is_err());
        assert_eq!(
            fs::read_to_string(root.join("config.toml")).unwrap(),
            "[general]\nautostart = false\n"
        );
        assert_eq!(dir.parent(), Some(std::env::temp_dir().as_path()));
        fs::remove_dir_all(dir).unwrap();
    }
}
