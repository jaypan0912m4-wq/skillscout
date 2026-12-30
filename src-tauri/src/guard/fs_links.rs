use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    Symlink,
    Junction,
}

#[derive(Debug, Clone)]
pub struct LinkInfo {
    pub kind: LinkKind,
    pub target: PathBuf,
}

pub fn link_info(path: &Path) -> io::Result<Option<LinkInfo>> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };

    if !is_link_metadata(&metadata) {
        return Ok(None);
    }

    let target = fs::read_link(path)?;
    Ok(Some(LinkInfo {
        kind: detect_link_kind(path, &metadata),
        target,
    }))
}

pub fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| is_link_metadata(&metadata))
        .unwrap_or(false)
}

pub fn resolve_link_target(path: &Path, target: &Path) -> PathBuf {
    if target.is_absolute() {
        target.to_path_buf()
    } else {
        path.parent().unwrap_or_else(|| Path::new(".")).join(target)
    }
}

pub fn create_link(
    link: &Path,
    target: &Path,
    kind: LinkKind,
    target_is_dir: bool,
) -> io::Result<()> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    if path_exists(link) {
        remove_path(link)?;
    }

    match kind {
        LinkKind::Junction => create_junction(link, target),
        LinkKind::Symlink => create_symlink(link, target, target_is_dir),
    }
}

pub fn copy_preserving_links(source: &Path, destination: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    if is_link_metadata(&metadata) {
        let info = link_info(source)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "expected a link"))?;
        let resolved = resolve_link_target(source, &info.target);
        let target_is_dir = resolved.is_dir() || metadata.is_dir();
        return create_link(destination, &info.target, info.kind, target_is_dir);
    }

    if metadata.is_dir() {
        fs::create_dir_all(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_preserving_links(&entry.path(), &destination.join(entry.file_name()))?;
        }
        return Ok(());
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(source, destination)?;
    Ok(())
}

pub fn remove_path(path: &Path) -> io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };

    if is_link_metadata(&metadata) {
        return remove_link(path, &metadata);
    }
    if metadata.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn path_exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_link_metadata(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        return metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn detect_link_kind(path: &Path, metadata: &fs::Metadata) -> LinkKind {
    #[cfg(windows)]
    {
        if is_windows_junction(path, metadata) {
            return LinkKind::Junction;
        }
    }
    let _ = (path, metadata);
    LinkKind::Symlink
}

#[cfg(windows)]
fn is_windows_junction(path: &Path, metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return false;
    }
    // Directory junctions report as directories and as reparse points.
    // A true directory symlink also does; prefer junction recreation on Windows
    // because `npx skills` creates junctions there.
    let _ = path;
    metadata.is_dir() || metadata.file_type().is_symlink()
}

fn create_symlink(link: &Path, target: &Path, target_is_dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = target_is_dir;
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        if target_is_dir {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (link, target, target_is_dir);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symlink restore is not supported on this platform",
        ))
    }
}

fn create_junction(link: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        junction::create(target, link)
    }
    #[cfg(not(windows))]
    {
        create_symlink(link, target, true)
    }
}

fn remove_link(path: &Path, metadata: &fs::Metadata) -> io::Result<()> {
    #[cfg(windows)]
    {
        // Directory junctions and directory symlinks must be removed with
        // remove_dir. symlink_metadata().is_dir() is not reliable for every
        // reparse point, and remove_file on a directory junction returns
        // Access is denied (os error 5).
        let _ = metadata;
        match fs::remove_dir(path) {
            Ok(()) => Ok(()),
            Err(dir_error) => fs::remove_file(path).map_err(|_| dir_error),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = metadata;
        fs::remove_file(path)
    }
}
