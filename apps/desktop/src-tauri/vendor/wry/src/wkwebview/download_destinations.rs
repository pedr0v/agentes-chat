// Copyright 2020-2024 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::{
  collections::HashMap,
  path::{Path, PathBuf},
};

#[derive(Default)]
pub(crate) struct DownloadDestinations(HashMap<usize, PathBuf>);

impl DownloadDestinations {
  pub(crate) fn insert(&mut self, download: usize, path: PathBuf) {
    self.0.insert(download, path);
  }

  pub(crate) fn contains(&self, path: &Path) -> bool {
    self.0.values().any(|reserved| reserved == path)
  }

  pub(crate) fn remove(&mut self, download: usize) -> Option<PathBuf> {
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
    paths.insert(1, PathBuf::from("report.pdf"));
    paths.insert(2, PathBuf::from("report (1).pdf"));
    assert_eq!(
      paths.remove(2).as_deref(),
      Some(Path::new("report (1).pdf"))
    );
    assert_eq!(paths.remove(1).as_deref(), Some(Path::new("report.pdf")));
    assert_eq!(paths.remove(2), None);
  }

  #[test]
  fn failing_download_releases_only_its_own_destination() {
    let mut paths = DownloadDestinations::default();
    paths.insert(1, PathBuf::from("report.pdf"));
    paths.insert(2, PathBuf::from("report (1).pdf"));
    assert!(paths.contains(Path::new("report.pdf")));
    paths.remove(1);
    assert!(!paths.contains(Path::new("report.pdf")));
    assert!(paths.contains(Path::new("report (1).pdf")));
  }
}
