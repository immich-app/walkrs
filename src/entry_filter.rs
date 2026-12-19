use std::borrow::Cow;
use std::fmt::Display;
use std::path::{Path, PathBuf};

use globset::{Candidate, Glob, GlobSet};
use napi::bindgen_prelude::*;
use regex_automata::hybrid::dfa::{Cache, Config, DFA};
use regex_automata::util::pool::Pool;
use regex_automata::util::{start, syntax};
use regex_automata::{Anchored, MatchKind};

use crate::extension_filter::ExtensionFilter;
use crate::pattern::{self, PatternList};

pub(crate) struct EntryFilter {
  exclusion_set: GlobSet,
  pruning_set: GlobSet,
  inclusion: Option<Inclusion>,
  extension_filter: ExtensionFilter,
}

type CachePool = Pool<Cache, Box<dyn Fn() -> Cache + Send + Sync>>;

struct Inclusion {
  set: GlobSet,
  dfa: DFA,
  caches: CachePool,
}

impl Inclusion {
  fn new(patterns: &[String]) -> Result<Option<Self>> {
    if patterns.is_empty() {
      return Ok(None);
    }
    let globs = compile(patterns, PatternList::Inclusion)?;
    let set = build_set(&globs, PatternList::Inclusion)?;
    let regexes: Vec<&str> = globs.iter().map(Glob::regex).collect();
    let dfa = DFA::builder() // globset's own syntax
      .syntax(syntax::Config::new().utf8(false).dot_matches_new_line(true))
      .configure(Config::new().match_kind(MatchKind::All).skip_cache_capacity_check(true))
      .build_many(&regexes)
      .map_err(|err| build_error(PatternList::Inclusion, err))?;
    let template = dfa.clone();
    let caches: CachePool = Pool::new(Box::new(move || Cache::new(&template)));
    Ok(Some(Self { set, dfa, caches }))
  }

  fn is_dead_end(&self, folder: &Path) -> bool {
    let mut cache = self.caches.get();
    let Ok(mut state) = self
      .dfa
      .start_state(&mut cache, &start::Config::new().anchored(Anchored::Yes))
    else {
      return false;
    };
    let folder = folder.as_os_str().as_encoded_bytes();
    for &byte in folder.strip_suffix(b"/").unwrap_or(folder).iter().chain(b"/") {
      match self.dfa.next_state(&mut cache, state, byte) {
        Ok(next) if next.is_dead() => return true,
        Ok(next) => state = next,
        Err(_) => return false,
      }
    }
    false
  }
}

impl EntryFilter {
  pub fn new(exclusion_patterns: &[String], inclusion_patterns: &[String], extensions: &[String]) -> Result<Self> {
    let exclusion = compile(exclusion_patterns, PatternList::Exclusion)?;
    let directories = compile(
      exclusion_patterns
        .iter()
        .filter_map(|pattern| directory_pattern(pattern)),
      PatternList::Exclusion,
    )?;
    Ok(Self {
      exclusion_set: build_set(&exclusion, PatternList::Exclusion)?,
      pruning_set: build_set(exclusion.iter().chain(&directories), PatternList::Exclusion)?,
      inclusion: Inclusion::new(inclusion_patterns)?,
      extension_filter: ExtensionFilter::new(extensions),
    })
  }

  pub fn excludes_root(&self, path: &Path) -> bool {
    self.exclusion_set.is_match_candidate(&Candidate::new(&fold_path(path)))
  }

  pub fn excludes_directory(&self, path: &Path) -> bool {
    self.pruning_set.is_match_candidate(&Candidate::new(&fold_path(path)))
  }

  pub fn skips_root(&self, path: &Path) -> bool {
    let folded = fold_path(path);
    self.exclusion_set.is_match_candidate(&Candidate::new(&folded)) || self.is_dead_end(&folded)
  }

  pub fn skips_directory(&self, path: &Path) -> bool {
    let folded = fold_path(path);
    self.pruning_set.is_match_candidate(&Candidate::new(&folded)) || self.is_dead_end(&folded)
  }

  pub fn includes_file(&self, path: &Path) -> bool {
    if !self.extension_filter.is_match(path) {
      return false;
    }
    let folded = fold_path(path);
    let candidate = Candidate::new(&folded);
    !self.pruning_set.is_match_candidate(&candidate)
      && self
        .inclusion
        .as_ref()
        .is_none_or(|inclusion| inclusion.set.is_match_candidate(&candidate))
  }

  fn is_dead_end(&self, folder: &Path) -> bool {
    self
      .inclusion
      .as_ref()
      .is_some_and(|inclusion| inclusion.is_dead_end(folder))
  }
}

fn directory_pattern(pattern: &str) -> Option<&str> {
  let directory = pattern.strip_suffix("/**")?;
  Some(directory_pattern(directory).unwrap_or(directory))
}

fn fold_path(path: &Path) -> Cow<'_, Path> {
  match path.to_str().map(pattern::fold_case) {
    Some(Cow::Owned(folded)) => Cow::Owned(PathBuf::from(folded)),
    _ => Cow::Borrowed(path),
  }
}

fn compile(patterns: impl IntoIterator<Item = impl AsRef<str>>, list: PatternList) -> Result<Vec<Glob>> {
  patterns
    .into_iter()
    .map(|pattern| pattern::compile(pattern.as_ref(), list))
    .collect()
}

fn build_set<'a>(globs: impl IntoIterator<Item = &'a Glob>, list: PatternList) -> Result<GlobSet> {
  GlobSet::new(globs).map_err(|err| build_error(list, err))
}

fn build_error(list: PatternList, err: impl Display) -> Error {
  Error::new(Status::InvalidArg, format!("Failed to build {list} patterns: {err}"))
}

#[cfg(test)]
mod tests;
