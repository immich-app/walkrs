use std::fs;
use std::io::Read;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

struct Folder(PathBuf);

impl Folder {
  fn new() -> Self {
    static COUNT: AtomicU32 = AtomicU32::new(0);

    let name = format!(
      "walkrs-open-file-{}-{}",
      std::process::id(),
      COUNT.fetch_add(1, Ordering::Relaxed)
    );
    let folder = Self(std::env::temp_dir().join(name));
    fs::create_dir_all(folder.path("library/album")).unwrap();
    fs::create_dir_all(folder.path("outside")).unwrap();
    fs::write(folder.path("library/album/a.jpg"), "photo").unwrap();
    fs::write(folder.path("outside/a.jpg"), "secret").unwrap();
    symlink(folder.path("outside/a.jpg"), folder.path("library/file")).unwrap();
    symlink(folder.path("outside"), folder.path("library/folder")).unwrap();
    folder
  }

  fn path(&self, name: &str) -> PathBuf {
    self.0.join(name)
  }

  fn read(&self, name: &str, beneath: bool) -> SystemResult<String> {
    let file = open_beneath(&self.path("library"), &self.path(name), false, beneath)?;
    let mut content = String::new();
    fs::File::from(file).read_to_string(&mut content).unwrap();
    Ok(content)
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

#[test]
fn opens_the_path_as_usual_when_beneath_is_not_supported() {
  let folder = Folder::new();

  assert_eq!(folder.read("library/album/a.jpg", false).unwrap(), "photo");
  assert_eq!(folder.read("library/file", false).unwrap(), "secret");
  assert_eq!(folder.read("library/folder/a.jpg", false).unwrap(), "secret");
}

#[test]
fn checks_the_kind_and_prefix_without_beneath() {
  let folder = Folder::new();

  assert_eq!(folder.read("library/album", false), Err(Errno::INVAL));
  assert_eq!(folder.read("outside/a.jpg", false), Err(Errno::INVAL));
}

#[cfg(target_os = "linux")]
#[test]
fn refuses_symlinks_that_leave_the_root() {
  let folder = Folder::new();

  assert!(is_beneath_supported());
  assert_eq!(folder.read("library/album/a.jpg", true).unwrap(), "photo");
  assert_eq!(folder.read("library/file", true), Err(Errno::XDEV));
  assert_eq!(folder.read("library/folder/a.jpg", true), Err(Errno::XDEV));
}
