//! EpicCMS administration (Leptos CSR).
mod api;
mod app;
mod editor;
mod epic;
mod framing;
mod library;
mod pages;
mod projects;
mod search;
mod state;
mod templates;
mod ui;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
