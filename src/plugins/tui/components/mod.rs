pub mod app;
mod json_navigator;
mod list;
mod log_viewer;
mod modal;
mod objects;

fn filter_hint(active: bool) -> &'static str {
    if active {
        "Clear filter"
    } else {
        "Filter packets"
    }
}
