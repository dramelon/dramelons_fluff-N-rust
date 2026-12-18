//! Reading files from `WEB_ROOT` without letting a path escape it.

use std::{
    io,
    path::{Component, Path},
};

use hyper::StatusCode;

use crate::web::response::{self, HttpResponse};

/// Reads `relative_path` under `root`, refusing absolute paths, `..`, and
/// symlinks that lead outside `root`. `root` must already be canonical.
pub fn read_confined(root: &Path, relative_path: &str) -> io::Result<Vec<u8>> {
    let relative = Path::new(relative_path);
    if relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "configured file path must stay inside the web root",
        ));
    }

    let file = root.join(relative).canonicalize()?;
    if !file.starts_with(root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "configured file path escaped the web root",
        ));
    }
    std::fs::read(file)
}

/// Responds with an allowlisted file, guessing its content type. Browsers
/// may cache it under `cache_control` (see `response::cached`).
pub fn serve(root: &Path, relative_path: &str, cache_control: &'static str) -> HttpResponse {
    match read_confined(root, relative_path) {
        Ok(contents) => response::cached(
            response::content_type(relative_path),
            contents,
            cache_control,
        ),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!("Allowlisted file is missing: {relative_path} ({error})");
            response::text(StatusCode::NOT_FOUND, "Allowlisted file was not found")
        }
        Err(error) => {
            eprintln!("Could not read allowlisted file '{relative_path}': {error}");
            response::text(StatusCode::INTERNAL_SERVER_ERROR, "Could not read file")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_paths_that_leave_the_root() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        for path in ["../etc/passwd", "/etc/passwd", "a/../../b", "./x"] {
            let error = read_confined(&root, path).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied, "{path}");
        }
    }
}
