# Wry 0.57.4

This is the buildable library source of the [Wry 0.57.4 crates.io release](https://crates.io/crates/wry/0.57.4), under MIT or Apache-2.0. The original licenses and source revision are included in `wry/`.

The local patch is limited to the WKWebView download delegate. WebKit gives the delegate the same `WKDownload` at destination selection and at completion, but Wry 0.57.4 (also 0.58.2) reports no destination in the success callback. The delegate now tracks the accepted destination for each native download, releases it on success or failure, and passes it into the existing completion callback on success. URL, callback order and file existence cannot identify a download when requests overlap. Windows and Linux keep their existing implementations.

When an upstream Wry release reports the destination, remove this directory and the `[patch.crates-io]` entry, update the desktop lockfile, and re-test concurrent downloads of the same URL on macOS.
