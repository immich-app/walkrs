use std::os::fd::{AsRawFd, OwnedFd};
use std::path::Path;

use napi::bindgen_prelude::*;
use napi_derive::napi;
use rustix::fs::{FileType, Mode, OFlags, fstat, open};
use rustix::io::{Errno, Result as SystemResult};

#[cfg(target_os = "linux")]
const DIRECTORY_FLAGS: OFlags = OFlags::DIRECTORY.union(OFlags::PATH);
#[cfg(not(target_os = "linux"))]
const DIRECTORY_FLAGS: OFlags = OFlags::DIRECTORY;

#[napi(object)]
pub struct OpenFileOptions {
  #[napi(ts_type = "string")]
  pub root: String,

  #[napi(ts_type = "string")]
  pub path: String,

  #[napi(ts_type = "boolean | undefined")]
  pub directory: Option<bool>,
}

#[napi]
pub struct OpenFile(Option<OwnedFd>);

#[napi]
impl OpenFile {
  #[napi(getter)]
  pub fn fd(&self) -> Result<i32> {
    match &self.0 {
      Some(file) => Ok(file.as_raw_fd()),
      None => Err(Error::from_reason("The file is closed")),
    }
  }

  #[napi]
  pub fn close(&mut self) {
    self.0 = None;
  }
}

pub struct OpenFileTask(OpenFileOptions);

impl Task for OpenFileTask {
  type Output = SystemResult<OwnedFd>;
  type JsValue = Either<OpenFile, i32>;

  fn compute(&mut self) -> Result<Self::Output> {
    let OpenFileOptions { root, path, directory } = &self.0;
    let directory = directory.unwrap_or(false);
    Ok(open_beneath(
      Path::new(root),
      Path::new(path),
      directory,
      is_beneath_supported(),
    ))
  }

  fn resolve(&mut self, _env: Env, output: Self::Output) -> Result<Self::JsValue> {
    Ok(match output {
      Ok(file) => Either::A(OpenFile(Some(file))),
      Err(errno) => Either::B(errno.raw_os_error()),
    })
  }
}

#[napi(ts_return_type = "Promise<OpenFile | number>")]
pub fn open_file(options: OpenFileOptions) -> AsyncTask<OpenFileTask> {
  AsyncTask::new(OpenFileTask(options))
}

fn open_beneath(root: &Path, path: &Path, directory: bool, beneath: bool) -> SystemResult<OwnedFd> {
  let relative = path.strip_prefix(root).map_err(|_| Errno::INVAL)?;
  let flags = OFlags::CLOEXEC
    | match directory {
      true => DIRECTORY_FLAGS,
      false => OFlags::RDONLY | OFlags::NONBLOCK,
    };
  let file = match beneath {
    true => resolve_beneath(root, relative, flags)?,
    false => open(path, flags, Mode::empty())?,
  };
  if !directory && !FileType::from_raw_mode(fstat(&file)?.st_mode).is_file() {
    return Err(Errno::INVAL);
  }
  Ok(file)
}

#[cfg(target_os = "linux")]
fn resolve_beneath(root: &Path, relative: &Path, flags: OFlags) -> SystemResult<OwnedFd> {
  use rustix::fs::{ResolveFlags, openat2};

  const ATTEMPTS: usize = 16;

  let root = open(root, DIRECTORY_FLAGS | OFlags::CLOEXEC, Mode::empty())?;
  let relative = match relative.as_os_str().is_empty() {
    true => Path::new("."),
    false => relative,
  };
  for _ in 0..ATTEMPTS {
    match openat2(&root, relative, flags, Mode::empty(), ResolveFlags::BENEATH) {
      Err(Errno::AGAIN) => {}
      result => return result,
    }
  }
  Err(Errno::AGAIN)
}

#[cfg(not(target_os = "linux"))]
fn resolve_beneath(_root: &Path, _relative: &Path, _flags: OFlags) -> SystemResult<OwnedFd> {
  Err(Errno::NOSYS)
}

#[cfg(target_os = "linux")]
fn is_beneath_supported() -> bool {
  use std::sync::OnceLock;

  static SUPPORTED: OnceLock<bool> = OnceLock::new();

  *SUPPORTED.get_or_init(|| {
    let flags = DIRECTORY_FLAGS | OFlags::CLOEXEC;
    !matches!(
      resolve_beneath(Path::new("/"), Path::new("."), flags),
      Err(Errno::NOSYS | Errno::PERM)
    )
  })
}

#[cfg(not(target_os = "linux"))]
fn is_beneath_supported() -> bool {
  false
}

#[cfg(test)]
mod tests;
