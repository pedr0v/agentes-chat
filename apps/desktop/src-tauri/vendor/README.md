# Wry 0.57.4

This is the buildable library source of the [Wry 0.57.4 crates.io release](https://crates.io/crates/wry/0.57.4), under MIT or Apache-2.0. The original licenses and source revision are included in `wry/`.

The patch tracks the accepted destination and the WebKit initiating origin on each `WKDownload` and drops the record on success, failure or rejection. In Wry 0.57.4 (also 0.58.2), the success callback on macOS receives no destination. Neither request URL nor callback order identifies a file when downloads overlap. The origin comes from `WKDownload.originatingFrame` (macOS 15.2+), or the navigation action's source frame when the older API supplies one. The public `current_download_origin` accessor exposes that metadata only for the synchronous completion callback, without changing Tauri's handler signature.

Without a verifiable initiator, the app keeps the system notification and sends no download data to the page. This includes Windows and Linux, whose current native download callbacks do not identify the initiating document, and some downloads on older macOS.

Remove this patch once upstream supplies both the destination and a trusted initiator, update the desktop lockfile, and re-test same-URL concurrent downloads and a server switch during completion.
