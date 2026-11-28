//! File loading and crash-safe saving.
//!
//! Saves write a temporary file in the destination directory, synchronise it,
//! then atomically rename it over the target. A failure at any point leaves
//! the original file untouched.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use thiserror::Error;

use crate::editor::Buffer;

#[derive(Debug, Error)]
pub enum FileError {
    #[error("cannot read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{path}: not valid UTF-8")]
    InvalidUtf8 { path: PathBuf },
    #[error("cannot save {path}: {message}")]
    Save { path: PathBuf, message: String },
    #[error("cannot resolve symbolic link {path}: {message}")]
    Symlink { path: PathBuf, message: String },
}

#[derive(Clone, Copy, Debug)]
pub struct SaveOptions {
    pub atomic: bool,
    pub backup: bool,
}

impl Default for SaveOptions {
    fn default() -> Self {
        Self {
            atomic: true,
            backup: false,
        }
    }
}

/// Reads a UTF-8 file into a buffer, preserving its line endings.
pub fn read(path: &Path) -> Result<Buffer, FileError> {
    let bytes = fs::read(path).map_err(|source| FileError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let text = String::from_utf8(bytes).map_err(|_| FileError::InvalidUtf8 {
        path: path.to_path_buf(),
    })?;
    Ok(Buffer::from_text(&text).with_path(path.to_path_buf()))
}

/// Saves `buffer` to `path`. Symlinks are followed to their target so the
/// link itself is never replaced by a regular file.
pub fn save(buffer: &Buffer, path: &Path, options: &SaveOptions) -> Result<(), FileError> {
    save_with(path, options, |file| write_contents(file, buffer, path))
}

/// Shared save path. `write` is injectable so failed writes can be tested
/// without relying on environmental faults such as a full filesystem.
fn save_with<F>(path: &Path, options: &SaveOptions, mut write: F) -> Result<(), FileError>
where
    F: FnMut(&mut dyn Write) -> Result<(), FileError>,
{
    let target = resolve_target(path)?;
    let parent = target
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(FileError::Save {
            path: target.clone(),
            message: format!(
                "parent directory '{}' does not exist or is not a directory",
                parent.display()
            ),
        });
    }

    // Temporary files are private while their contents are incomplete. The
    // final mode is applied only after writing: existing targets reuse their
    // exact mode (including special bits), while new targets use the umask.
    let existing_mode = match fs::metadata(&target) {
        Ok(metadata) => Some(metadata.permissions().mode() & 0o7777),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            return Err(FileError::Save {
                path: target.clone(),
                message: error.to_string(),
            });
        }
    };

    if options.backup && target.exists() {
        make_backup(&target)?;
    }

    if options.atomic {
        let temp = write_temp(&target, parent, existing_mode, &mut write)?;
        if let Err(error) = fs::rename(&temp, &target) {
            let _ = fs::remove_file(&temp);
            return Err(FileError::Save {
                path: target,
                message: format!("rename failed: {error}"),
            });
        }
    } else {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(existing_mode.unwrap_or(0o666))
            .open(&target)
            .map_err(|error| FileError::Save {
                path: target.clone(),
                message: error.to_string(),
            })?;
        write(&mut file)?;
    }

    // Directory fsync makes the rename durable. If the filesystem refuses it
    // the document is already saved correctly, so this is only a warning.
    if let Ok(directory) = File::open(parent) {
        if let Err(error) = directory.sync_all() {
            log::warn!("could not sync directory {}: {error}", parent.display());
        }
    }
    Ok(())
}

fn resolve_target(path: &Path) -> Result<PathBuf, FileError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).map_err(|error| FileError::Symlink {
                path: path.to_path_buf(),
                message: format!("broken or unresolvable link: {error}"),
            })
        }
        Ok(_) => Ok(path.to_path_buf()),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(path.to_path_buf())
        }
        Err(error) => Err(FileError::Save {
            path: path.to_path_buf(),
            message: error.to_string(),
        }),
    }
}

fn make_backup(target: &Path) -> Result<(), FileError> {
    let mut name = target
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| OsString::from("vellum"));
    name.push("~");
    let backup = target.with_file_name(name);
    let parent = backup
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let contents = fs::read(target).map_err(|error| FileError::Save {
        path: target.to_path_buf(),
        message: format!("backup failed: {error}"),
    })?;
    let mode = fs::metadata(target)
        .map_err(|error| FileError::Save {
            path: target.to_path_buf(),
            message: error.to_string(),
        })?
        .permissions()
        .mode()
        & 0o7777;

    // Write through a temp file and rename it over the backup name. This
    // replaces symlinks and hard links instead of following or truncating them,
    // and keeps the backup private until its contents are complete.
    let temp = write_temp(&backup, parent, Some(mode), &mut |file: &mut dyn Write| {
        file.write_all(&contents)
            .and_then(|()| file.flush())
            .map_err(|error| FileError::Save {
                path: backup.clone(),
                message: format!("backup write failed: {error}"),
            })
    })?;
    if let Err(error) = fs::rename(&temp, &backup) {
        let _ = fs::remove_file(&temp);
        return Err(FileError::Save {
            path: backup,
            message: format!("backup rename failed: {error}"),
        });
    }
    Ok(())
}

/// Mode for a newly created file: `0o666` filtered by the process umask.
fn new_file_mode(target: &Path) -> Result<u32, FileError> {
    let status = fs::read_to_string("/proc/self/status").map_err(|error| FileError::Save {
        path: target.to_path_buf(),
        message: format!("cannot read process umask: {error}"),
    })?;
    let umask = status
        .lines()
        .find_map(|line| line.strip_prefix("Umask:").map(str::trim))
        .and_then(|value| u32::from_str_radix(value, 8).ok())
        .ok_or_else(|| FileError::Save {
            path: target.to_path_buf(),
            message: "cannot parse process umask".to_owned(),
        })?;
    Ok(0o666 & !umask)
}

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

fn write_temp<F>(
    target: &Path,
    parent: &Path,
    existing_mode: Option<u32>,
    mut write: F,
) -> Result<PathBuf, FileError>
where
    F: FnMut(&mut dyn Write) -> Result<(), FileError>,
{
    let final_mode = match existing_mode {
        Some(mode) => mode,
        None => new_file_mode(target)?,
    };
    for attempt in 0..64 {
        let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!(".vellum-{}-{}-{attempt}.tmp", std::process::id(), sequence);
        let temp = parent.join(name);
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
        {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(FileError::Save {
                    path: target.to_path_buf(),
                    message: format!("cannot create temporary file: {error}"),
                });
            }
        };
        if let Err(error) = write(&mut file) {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(error);
        }
        // Apply the final mode only after all bytes have been written and
        // flushed. Writing after a chmod can clear setuid/setgid bits on some
        // systems and can expose partially written data with a permissive mode.
        if let Err(error) = file.set_permissions(fs::Permissions::from_mode(final_mode)) {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(FileError::Save {
                path: target.to_path_buf(),
                message: format!("cannot set temporary file permissions: {error}"),
            });
        }
        if let Err(error) = file.sync_all() {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(FileError::Save {
                path: target.to_path_buf(),
                message: format!("cannot sync temporary file: {error}"),
            });
        }
        return Ok(temp);
    }
    Err(FileError::Save {
        path: target.to_path_buf(),
        message: "could not create a unique temporary file".to_owned(),
    })
}

fn write_contents<W: Write + ?Sized>(
    file: &mut W,
    buffer: &Buffer,
    path: &Path,
) -> Result<(), FileError> {
    let contents = buffer.text();
    file.write_all(contents.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|error| FileError::Save {
            path: path.to_path_buf(),
            message: format!("write failed: {error}"),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::{ffi::OsStringExt, fs::symlink},
        sync::{Mutex, atomic::AtomicUsize},
    };

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);
    // `umask` is process-wide: serialise the tests that change it.
    static UMASK_LOCK: Mutex<()> = Mutex::new(());

    unsafe extern "C" {
        fn umask(mask: u32) -> u32;
    }

    struct UmaskGuard(u32);

    impl UmaskGuard {
        fn set(mask: u32) -> Self {
            Self(unsafe { umask(mask) })
        }
    }

    impl Drop for UmaskGuard {
        fn drop(&mut self) {
            unsafe {
                umask(self.0);
            }
        }
    }

    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let sequence = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "vellum-file-test-{}-{sequence}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn join(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn round_trip_preserves_mixed_line_endings() {
        let dir = TestDir::new();
        let path = dir.join("mixed.txt");
        fs::write(&path, "a\nb\r\nc").unwrap();
        let buffer = read(&path).unwrap();
        assert_eq!(buffer.line_count(), 3);
        save(&buffer, &path, &SaveOptions::default()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\nb\r\nc");
    }

    #[test]
    fn save_creates_new_files_and_clears_no_data() {
        let dir = TestDir::new();
        let path = dir.join("new file ü.txt");
        let buffer = Buffer::from_text("hello\n");
        save(&buffer, &path, &SaveOptions::default()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"hello\n");
        assert!(!dir.join(".vellum-1-0-0.tmp").exists());
    }

    #[test]
    fn symlink_target_is_written_not_replaced() {
        let dir = TestDir::new();
        let target = dir.join("target.txt");
        let link = dir.join("link.txt");
        fs::write(&target, "old").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut buffer = read(&link).unwrap();
        buffer.set_path(link.clone());
        save(&buffer, &link, &SaveOptions::default()).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&link).unwrap(), b"old");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );

        // Editing the resolved buffer writes through to the target.
        let mut resolved = read(&fs::canonicalize(&link).unwrap()).unwrap();
        let end = resolved.line_end_pos(0);
        resolved.insert(end, "!");
        save(&resolved, &link, &SaveOptions::default()).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"old!");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn backup_is_created_before_overwrite() {
        let dir = TestDir::new();
        let path = dir.join("notes.txt");
        fs::write(&path, "original").unwrap();
        let buffer = Buffer::from_text("changed");
        save(
            &buffer,
            &path,
            &SaveOptions {
                atomic: true,
                backup: true,
            },
        )
        .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"changed");
        assert_eq!(fs::read(dir.join("notes.txt~")).unwrap(), b"original");
    }

    #[test]
    fn backup_name_preserves_non_utf8_filename_bytes() {
        let dir = TestDir::new();
        let raw_name = OsString::from_vec(b"vellum-\xff-name.txt".to_vec());
        let path = dir.0.join(&raw_name);
        fs::write(&path, "original").unwrap();

        save(
            &Buffer::from_text("changed"),
            &path,
            &SaveOptions {
                atomic: true,
                backup: true,
            },
        )
        .unwrap();

        let mut backup_name = raw_name;
        backup_name.push("~");
        assert_eq!(fs::read(dir.0.join(backup_name)).unwrap(), b"original");
        assert_eq!(fs::read(&path).unwrap(), b"changed");
    }

    #[test]
    fn backup_does_not_follow_a_symlink() {
        let dir = TestDir::new();
        let path = dir.join("notes.txt");
        let victim = dir.join("victim.txt");
        let backup = dir.join("notes.txt~");
        fs::write(&path, "original").unwrap();
        fs::write(&victim, "do not touch").unwrap();
        symlink(&victim, &backup).unwrap();

        save(
            &Buffer::from_text("changed"),
            &path,
            &SaveOptions {
                atomic: true,
                backup: true,
            },
        )
        .unwrap();

        assert_eq!(fs::read(&victim).unwrap(), b"do not touch");
        assert!(
            !fs::symlink_metadata(&backup)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&backup).unwrap(), b"original");
        assert_eq!(fs::read(&path).unwrap(), b"changed");
    }

    #[test]
    fn backup_does_not_truncate_a_hard_linked_target() {
        let dir = TestDir::new();
        let path = dir.join("notes.txt");
        let backup = dir.join("notes.txt~");
        fs::write(&path, "original").unwrap();
        fs::hard_link(&path, &backup).unwrap();

        save(
            &Buffer::from_text("changed"),
            &path,
            &SaveOptions {
                atomic: true,
                backup: true,
            },
        )
        .unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"changed");
        assert_eq!(fs::read(&backup).unwrap(), b"original");
    }

    #[test]
    fn failed_save_leaves_original_intact() {
        let dir = TestDir::new();
        let blocker = dir.join("blocker");
        fs::write(&blocker, "not a directory").unwrap();
        let path = blocker.join("child.txt");
        let buffer = Buffer::from_text("data");
        let error = save(&buffer, &path, &SaveOptions::default()).unwrap_err();
        assert!(error.to_string().contains("parent directory"));
        assert_eq!(fs::read(&blocker).unwrap(), b"not a directory");
    }

    #[test]
    fn invalid_utf8_is_reported() {
        let dir = TestDir::new();
        let path = dir.join("binary.bin");
        fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(matches!(read(&path), Err(FileError::InvalidUtf8 { .. })));
    }

    #[test]
    fn permissions_are_preserved() {
        let dir = TestDir::new();
        let path = dir.join("script.sh");
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        save(
            &Buffer::from_text("#!/bin/bash\n"),
            &path,
            &SaveOptions::default(),
        )
        .unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[test]
    fn existing_permissions_survive_restrictive_umask() {
        let _lock = UMASK_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = TestDir::new();
        let path = dir.join("script.sh");
        fs::write(&path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let _umask = UmaskGuard::set(0o077);

        save(
            &Buffer::from_text("#!/bin/bash\n"),
            &path,
            &SaveOptions::default(),
        )
        .unwrap();

        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }

    #[test]
    fn new_files_still_respect_umask() {
        let _lock = UMASK_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = TestDir::new();
        let path = dir.join("new.txt");
        let _umask = UmaskGuard::set(0o027);

        save(
            &Buffer::from_text("hello\n"),
            &path,
            &SaveOptions::default(),
        )
        .unwrap();

        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
    }

    fn temp_files(dir: &TestDir) -> Vec<PathBuf> {
        fs::read_dir(&dir.0)
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(".vellum-") && name.ends_with(".tmp"))
            })
            .collect()
    }

    #[test]
    fn temporary_file_is_private_while_writing() {
        let _lock = UMASK_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = TestDir::new();
        let path = dir.join("script.sh");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        let mut checked = false;

        save_with(&path, &SaveOptions::default(), |file| {
            file.write_all(b"new").unwrap();
            file.flush().unwrap();
            let temps = temp_files(&dir);
            assert_eq!(temps.len(), 1);
            assert_eq!(
                fs::metadata(&temps[0]).unwrap().permissions().mode() & 0o7777,
                0o600
            );
            checked = true;
            Ok(())
        })
        .unwrap();

        assert!(checked);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
            0o755
        );
        assert!(temp_files(&dir).is_empty());
    }

    #[test]
    fn new_temporary_file_is_private_while_writing() {
        let _lock = UMASK_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = TestDir::new();
        let path = dir.join("new.txt");
        let _umask = UmaskGuard::set(0o027);
        let mut checked = false;

        save_with(&path, &SaveOptions::default(), |file| {
            file.write_all(b"new").unwrap();
            file.flush().unwrap();
            let temps = temp_files(&dir);
            assert_eq!(temps.len(), 1);
            assert_eq!(
                fs::metadata(&temps[0]).unwrap().permissions().mode() & 0o7777,
                0o600
            );
            checked = true;
            Ok(())
        })
        .unwrap();

        assert!(checked);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert!(temp_files(&dir).is_empty());
    }

    #[test]
    fn special_permission_bits_are_preserved_when_supported() {
        let dir = TestDir::new();
        let path = dir.join("special.sh");
        fs::write(&path, "old").unwrap();
        if fs::set_permissions(&path, fs::Permissions::from_mode(0o4755)).is_err() {
            eprintln!("skipping special-bit test: filesystem refused setuid mode");
            return;
        }
        let before = fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
        if before & 0o4000 == 0 {
            eprintln!("skipping special-bit test: filesystem cleared setuid mode");
            return;
        }

        save(&Buffer::from_text("new"), &path, &SaveOptions::default()).unwrap();

        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o7777,
            before
        );
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn failed_write_leaves_original_and_removes_temp() {
        let dir = TestDir::new();
        let path = dir.join("notes.txt");
        fs::write(&path, "original").unwrap();

        let error = save_with(&path, &SaveOptions::default(), |_| {
            Err(FileError::Save {
                path: path.clone(),
                message: "injected write failure".to_owned(),
            })
        })
        .unwrap_err();

        assert!(error.to_string().contains("injected write failure"));
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert!(temp_files(&dir).is_empty());
    }

    #[test]
    fn failed_rename_leaves_original_and_removes_temp() {
        let dir = TestDir::new();
        let target = dir.join("directory");
        fs::create_dir(&target).unwrap();

        let error = save(&Buffer::from_text("data"), &target, &SaveOptions::default()).unwrap_err();

        assert!(error.to_string().contains("rename failed"));
        assert!(target.is_dir());
        assert!(temp_files(&dir).is_empty());
    }

    #[test]
    fn successful_atomic_save_replaces_content_without_leaving_temp_files() {
        let dir = TestDir::new();
        let path = dir.join("notes.txt");
        fs::write(&path, "old").unwrap();

        save(&Buffer::from_text("new\n"), &path, &SaveOptions::default()).unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"new\n");
        assert!(temp_files(&dir).is_empty());
    }
}
