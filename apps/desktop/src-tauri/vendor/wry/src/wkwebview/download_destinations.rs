// Copyright 2020-2024 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::{
  collections::HashMap,
  path::{Path, PathBuf},
};

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Download {
  pub path: Option<PathBuf>,
  pub origin: Option<String>,
}

#[derive(Default)]
pub(crate) struct DownloadDestinations(HashMap<usize, Download>);

impl DownloadDestinations {
  pub(crate) fn begin(&mut self, download: usize, origin: Option<String>) {
    self.0.insert(download, Download { path: None, origin });
  }

  pub(crate) fn reserve(&mut self, download: usize, path: PathBuf) {
    self.0.entry(download).or_default().path = Some(path);
  }

  pub(crate) fn contains(&self, path: &Path) -> bool {
    self
      .0
      .values()
      .any(|download| download.path.as_deref() == Some(path))
  }

  pub(crate) fn remove(&mut self, download: usize) -> Option<Download> {
    self.0.remove(&download)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn destinations_follow_native_downloads_not_request_order() {
    let mut paths = DownloadDestinations::default();
    // These can be downloads of the same URL, with both files already on disk.
    paths.begin(1, Some("https://a.example.com".into()));
    paths.reserve(1, PathBuf::from("report.pdf"));
    paths.begin(2, Some("https://b.example.com".into()));
    paths.reserve(2, PathBuf::from("report (1).pdf"));
    let second = paths.remove(2).unwrap();
    assert_eq!(second.path.as_deref(), Some(Path::new("report (1).pdf")));
    assert_eq!(second.origin.as_deref(), Some("https://b.example.com"));
    let first = paths.remove(1).unwrap();
    assert_eq!(first.path.as_deref(), Some(Path::new("report.pdf")));
    assert_eq!(first.origin.as_deref(), Some("https://a.example.com"));
    assert_eq!(paths.remove(2), None);
  }

  #[test]
  fn failing_download_releases_only_its_own_destination() {
    let mut paths = DownloadDestinations::default();
    paths.begin(1, Some("https://a.example.com".into()));
    paths.reserve(1, PathBuf::from("report.pdf"));
    paths.reserve(2, PathBuf::from("report (1).pdf"));
    assert!(paths.contains(Path::new("report.pdf")));
    paths.remove(1);
    assert_eq!(paths.remove(1), None);
    assert!(!paths.contains(Path::new("report.pdf")));
    assert!(paths.contains(Path::new("report (1).pdf")));
  }
}
