//! Xen, an Android X client written in Rust.
#[cfg(all(target_os = "android", not(target_arch = "aarch64")))]
compile_error!("Xen requires the arm64-v8a Android target.");

mod api;
mod auth;
mod decode;
mod http;
mod model;
mod sample;
mod site;
mod store;
mod ui;
use nsh_core::prelude::*;

#[native_module("xen")]
fn native(registry: &mut Registry) {
    registry.assets(assets!());
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    ui::root()
}
