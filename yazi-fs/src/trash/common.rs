use std::{fs, io::{self, ErrorKind}, path::Path};

use super::{Trash, TrashEntry};

impl Trash {
	pub(crate) fn rename(entry: &TrashEntry, to: &Path) -> io::Result<()> {
		fs::rename(&entry.backing, to)?;
		if entry.has_rel() {
			return Ok(());
		}

		// Renaming onto the same file can succeed without removing the source name.
		match fs::symlink_metadata(&entry.backing) {
			Err(e) if e.kind() == ErrorKind::NotFound => Self::forget(entry),
			Err(e) => Err(e),
			Ok(_) => Ok(()),
		}
	}

	#[cfg(trash_unix)]
	pub(super) fn restore_item(from: &Path, to: &Path) -> io::Result<()> {
		let meta = fs::symlink_metadata(from)?;
		let is_dir = meta.is_dir();
		if let Some(parent) = to.parent() {
			fs::create_dir_all(parent)?;
		}

		match if is_dir { fs::create_dir(to) } else { fs::File::create_new(to).map(drop) } {
			Ok(()) => {}
			Err(e) if e.kind() == ErrorKind::AlreadyExists => {
				return Err(io::Error::new(
					ErrorKind::AlreadyExists,
					format!("restore target already exists: {to:?}"),
				));
			}
			Err(e) => return Err(e),
		}

		let reserved = scopeguard::guard(to, |to| {
			_ = if is_dir { fs::remove_dir_all(to) } else { fs::remove_file(to) };
		});

		match fs::rename(from, to) {
			Ok(()) => {
				scopeguard::ScopeGuard::into_inner(reserved);
				Ok(())
			}
			Err(e) if e.kind() == ErrorKind::CrossesDevices => {
				if meta.is_symlink() {
					fs::remove_file(to)?;
				}
				Self::copy_tree(from, to, &meta)?;
				scopeguard::ScopeGuard::into_inner(reserved);
				if is_dir { fs::remove_dir_all(from) } else { fs::remove_file(from) }
			}
			Err(e) => Err(e),
		}
	}

	#[cfg(trash_unix)]
	fn copy_tree(from: &Path, to: &Path, meta: &fs::Metadata) -> io::Result<()> {
		if meta.is_symlink() {
			return std::os::unix::fs::symlink(fs::read_link(from)?, to);
		} else if meta.is_dir() {
			for dent in fs::read_dir(from)? {
				let dent = dent?;
				let (child, dst) = (dent.metadata()?, to.join(dent.file_name()));
				if child.is_dir() {
					fs::create_dir(&dst)?;
				}
				Self::copy_tree(&dent.path(), &dst, &child)?;
			}
		} else if meta.is_file() {
			fs::copy(from, to)?;
		} else {
			return Err(io::Error::new(
				ErrorKind::Unsupported,
				format!("cannot restore special file across filesystems: {from:?}"),
			));
		}

		let times = fs::FileTimes::new().set_accessed(meta.accessed()?).set_modified(meta.modified()?);
		fs::File::open(to)?.set_times(times)?;
		fs::set_permissions(to, meta.permissions())
	}

	pub(crate) fn set_original(entry: &TrashEntry, original: &Path) -> io::Result<()> {
		if entry.has_rel() {
			return Err(io::Error::new(ErrorKind::InvalidInput, "not a top-level trash item"));
		}
		if original.as_os_str().as_encoded_bytes().contains(&0) {
			return Err(io::Error::new(ErrorKind::InvalidInput, "invalid trash original path"));
		}
		if !original.is_absolute() || original.file_name().is_none() {
			return Err(io::Error::new(ErrorKind::InvalidInput, "invalid trash original path"));
		}

		entry.file_type()?;
		Self::write_info(entry, original, None)
	}
}
