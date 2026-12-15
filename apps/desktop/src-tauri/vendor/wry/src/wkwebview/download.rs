use std::{cell::RefCell, env::current_dir, ptr::null_mut};

use objc2::{DeclaredClass, msg_send, rc::Retained, runtime::ProtocolObject, sel};
use objc2_foundation::{NSError, NSObjectProtocol, NSString, NSURL, NSURLResponse};
use objc2_web_kit::{WKDownload, WKFrameInfo, WKNavigationAction, WKNavigationResponse};

#[cfg(target_os = "ios")]
use crate::wkwebview::ios::WKWebView::WKWebView;
#[cfg(target_os = "macos")]
use objc2_web_kit::WKWebView;

use super::class::{
  wry_download_delegate::WryDownloadDelegate, wry_navigation_delegate::WryNavigationDelegate,
};

// WebKit passes the same WKDownload to the destination and terminal callbacks.
// The address is used only as an identity, never dereferenced or retained.
fn download_id(download: &WKDownload) -> usize {
  std::ptr::from_ref(download) as usize
}

thread_local! {
 static COMPLETING_ORIGIN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The browser-authenticated initiating origin inside a synchronous WKWebView download completion
/// callback. Kept out of the existing handler signature because Tauri owns the callback adapter.
pub fn current_download_origin() -> Option<String> {
  COMPLETING_ORIGIN.with(|origin| origin.borrow().clone())
}

fn with_completing_origin(origin: Option<String>, complete: impl FnOnce()) {
  struct Restore(Option<String>);
  impl Drop for Restore {
    fn drop(&mut self) {
      COMPLETING_ORIGIN.replace(self.0.take());
    }
  }
  let _restore = Restore(COMPLETING_ORIGIN.replace(origin));
  complete();
}

fn set_download_delegate(
  this: &WryNavigationDelegate,
  download: &WKDownload,
  action: Option<&WKNavigationAction>,
) {
  let Some(delegate) = &this.ivars().download_delegate else {
    return;
  };
  // originatingFrame was introduced in macOS 15.2 / iOS 18.2. Earlier versions expose
  // a source frame for action downloads, but not for downloads converted from a response.
  unsafe {
    let frame: Option<Retained<WKFrameInfo>> =
      if download.respondsToSelector(sel!(originatingFrame)) {
        msg_send![download, originatingFrame]
      } else {
        action.and_then(|action| action.sourceFrame())
      };
    let origin = frame.and_then(|frame| {
      let security = frame.securityOrigin();
      let scheme = security.protocol().to_string();
      let host = security.host().to_string();
      if !matches!(scheme.as_str(), "http" | "https") || host.is_empty() {
        return None;
      }
      let port = u16::try_from(security.port()).ok()?;
      let mut url = url::Url::parse(&format!("{scheme}://{host}")).ok()?;
      if port != 0 {
        url.set_port(Some(port)).ok()?;
      }
      Some(url.origin().ascii_serialization())
    });
    delegate
      .ivars()
      .destinations
      .borrow_mut()
      .begin(download_id(download), origin);
    download.setDelegate(Some(ProtocolObject::from_ref(&**delegate)));
  }
}

fn download_url(download: &WKDownload) -> Option<String> {
  unsafe {
    Some(
      download
        .originalRequest()?
        .URL()?
        .absoluteString()?
        .to_string(),
    )
  }
}

// Download action handler
pub(crate) fn navigation_download_action(
  this: &WryNavigationDelegate,
  _webview: &WKWebView,
  action: &WKNavigationAction,
  download: &WKDownload,
) {
  set_download_delegate(this, download, Some(action));
}

// Download response handler
pub(crate) fn navigation_download_response(
  this: &WryNavigationDelegate,
  _webview: &WKWebView,
  _response: &WKNavigationResponse,
  download: &WKDownload,
) {
  set_download_delegate(this, download, None);
}

pub(crate) fn download_policy(
  this: &WryDownloadDelegate,
  download: &WKDownload,
  _response: &NSURLResponse,
  suggested_filename: &NSString,
  completion_handler: &block2::Block<dyn Fn(*const NSURL)>,
) {
  let Some(url) = download_url(download) else {
    this
      .ivars()
      .destinations
      .borrow_mut()
      .remove(download_id(download));
    (*completion_handler).call((null_mut(),));
    return;
  };
  let suggested_filename = suggested_filename.to_string();
  let mut download_destination =
    dirs::download_dir().unwrap_or_else(|| current_dir().unwrap_or_default());

  download_destination.push(&suggested_filename);

  let (suggested_filename, ext) = suggested_filename
    .split_once('.')
    .map(|(base, ext)| (base, format!(".{ext}")))
    .unwrap_or((&suggested_filename, "".to_string()));

  // WebView2 does not overwrite files but appends numbers
  let mut counter = 1;
  // Another WKDownload can have accepted this path without creating the file yet.
  while download_destination.exists()
    || this
      .ivars()
      .destinations
      .borrow()
      .contains(&download_destination)
  {
    download_destination.set_file_name(format!("{suggested_filename} ({counter}){ext}"));
    counter += 1;
  }

  let started_fn = &this.ivars().started;
  if let Some(started_fn) = started_fn {
    let mut started_fn = started_fn.borrow_mut();
    match started_fn(url, &mut download_destination) {
      true => {
        let path = NSString::from_str(&download_destination.display().to_string());
        let ns_url = NSURL::fileURLWithPath_isDirectory(&path, false);
        this
          .ivars()
          .destinations
          .borrow_mut()
          .reserve(download_id(download), download_destination);
        (*completion_handler).call((Retained::as_ptr(&ns_url),))
      }
      false => {
        this
          .ivars()
          .destinations
          .borrow_mut()
          .remove(download_id(download));
        (*completion_handler).call((null_mut(),));
      }
    };
  } else {
    #[cfg(feature = "tracing")]
    tracing::warn!("WebView instance is dropped! This navigation handler shouldn't be called.");
    this
      .ivars()
      .destinations
      .borrow_mut()
      .remove(download_id(download));
    (*completion_handler).call((null_mut(),));
  }
}

pub(crate) fn download_did_finish(this: &WryDownloadDelegate, download: &WKDownload) {
  let record = this
    .ivars()
    .destinations
    .borrow_mut()
    .remove(download_id(download))
    .unwrap_or_default();
  if let (Some(completed), Some(url)) = (this.ivars().completed.clone(), download_url(download)) {
    with_completing_origin(record.origin, || completed(url, record.path, true));
  }
}

pub(crate) fn download_did_fail(
  this: &WryDownloadDelegate,
  download: &WKDownload,
  error: &NSError,
) {
  #[cfg(debug_assertions)]
  {
    let description = error.localizedDescription().to_string();
    eprintln!("Download failed with error: {description}");
  }

  this
    .ivars()
    .destinations
    .borrow_mut()
    .remove(download_id(download));
  if let (Some(completed), Some(url)) = (this.ivars().completed.clone(), download_url(download)) {
    with_completing_origin(None, || completed(url, None, false));
  }
}
