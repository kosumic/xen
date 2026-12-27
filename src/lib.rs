//! Xen hosts X's mobile website in one Android WebView.
#[cfg(all(target_os = "android", not(target_arch = "aarch64")))]
compile_error!("Xen requires the arm64-v8a Android target.");

mod site;
use nsh_core::prelude::*;

#[native_module("xen")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    site::root()
}
