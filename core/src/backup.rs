//! Library backup in one file: the database and the images chosen by the user.
//! The SteamGridDB key is left out, in the Windows vault.

use crate::db::Db;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

const DB: &str = "clauncher.db";
const COVERS: &str = "covers/";
/// No cover gets close to this; it protects against a file made to fill the disk.
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;

fn err(e: impl std::fmt::Display) -> String {
    format!("Backup: {e}")
}

/// Writes beside it and renames at the end: an error halfway does not damage an earlier backup.
pub fn export(db: &Db, covers: &Path, out: &Path) -> Result<(), String> {
    let copy = out.with_extension("db-part");
    let partial = out.with_extension("part");
    fs::remove_file(&copy).ok();
    let write = || -> Result<(), String> {
        db.copy_to(&copy)?;
        let mut zip = zip::ZipWriter::new(fs::File::create(&partial).map_err(err)?);
        let options = zip::write::SimpleFileOptions::default();
        let mut add = |name: String, path: &Path| -> Result<(), String> {
            zip.start_file(name, options).map_err(err)?;
            std::io::copy(&mut fs::File::open(path).map_err(err)?, &mut zip).map(|_| ()).map_err(err)
        };
        add(DB.into(), &copy)?;
        for file in fs::read_dir(covers).into_iter().flatten().flatten().filter(|f| f.path().is_file()) {
            add(format!("{COVERS}{}", file.file_name().to_string_lossy()), &file.path())?;
        }
        zip.finish().map_err(err)?.flush().map_err(err)
    };
    let done = write().and_then(|_| fs::rename(&partial, out).map_err(err));
    fs::remove_file(&copy).ok();
    fs::remove_file(&partial).ok();
    done
}

/// Opens the backup in an empty folder and checks the database. Covers then point to
/// `final_covers`, where they will live: on another PC, the user folder is different.
pub fn unpack(file: &Path, dir: &Path, final_covers: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(file).map_err(err)?)
        .map_err(|_| "This file is not a launcher backup".to_string())?;
    fs::create_dir_all(dir.join("covers")).map_err(err)?;
    let mut has_db = false;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(err)?;
        let name = entry.name().map_err(err)?.to_string();
        // Only the names the backup itself uses: nothing escapes the folder.
        let target = match name.strip_prefix(COVERS) {
            _ if name == DB => {
                has_db = true;
                dir.join(DB)
            }
            Some(cover) if !cover.is_empty() && !cover.contains(['/', '\\', ':']) && cover != ".." => dir.join("covers").join(cover),
            _ => continue,
        };
        let mut out = fs::File::create(target).map_err(err)?;
        std::io::copy(&mut entry.take(MAX_FILE), &mut out).map_err(err)?;
    }
    if !has_db {
        return Err("This file is not a launcher backup".into());
    }
    Db::open(&dir.join(DB))?.move_covers(final_covers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shortcut::tests::site;
    use crate::shortcut::Shortcut;

    #[test]
    fn restores_on_another_pc() {
        let root = std::env::temp_dir().join(format!("clauncher-backup-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        let (old, new) = (root.join("old").join("covers"), root.join("new").join("covers"));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("a.png"), b"cover").unwrap();
        let cover = old.join("a.png").to_string_lossy().into_owned();
        let db = Db::open(&root.join("old").join(DB)).unwrap();
        db.save_shortcut(&Shortcut { cover: Some(cover.clone()), ..site() }).unwrap();
        db.set_edit("steam:1", Some("My name"), Some(&cover)).unwrap();
        db.set_setting("ui", &format!(r#"{{"look":{{"image":{}}}}}"#, serde_json::json!(cover))).unwrap();

        let file = root.join("b.clbackup");
        export(&db, &old, &file).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2, "no temporary files are left");
        let staged = root.join("opened");
        unpack(&file, &staged, &new).unwrap();
        assert_eq!(fs::read(staged.join("covers").join("a.png")).unwrap(), b"cover");
        let db = Db::open(&staged.join(DB)).unwrap();
        let expected = new.join("a.png").to_string_lossy().into_owned();
        assert_eq!(db.shortcuts().unwrap()[0].cover.as_ref(), Some(&expected));
        let edit = db.overrides().unwrap().remove("steam:1").unwrap();
        assert_eq!((edit.name.as_deref(), edit.cover.as_ref()), (Some("My name"), Some(&expected)));
        assert!(db.setting("ui").unwrap().unwrap().contains("new"));

        fs::write(&file, b"something else").unwrap();
        assert!(unpack(&file, &root.join("x"), &new).is_err());
        drop(db);
        fs::remove_dir_all(root).ok();
    }
}
