//! Every page and every file that a page loads must have a route (issue 74).
//! The test reads the files in `web/` and looks for the paths in them.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::string::{String, ToString};
use std::vec::Vec;

use super::*;
use crate::testing::{FakeSink, FakeStore};

/// The files that the browser opens. They can load more files.
const ROOTS: [&str; 3] = ["index.html", "mapping.html", "preview.html"];

/// The paths of the WASM package. `scripts/wasm-size.sh` makes the files.
const PKG_PATHS: [&str; 2] = ["/pkg/tree_web.js", "/pkg/tree_web_bg.wasm"];

fn web_file(name: &str) -> String {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "../../web", name]
        .iter()
        .collect();
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Return the text between the quotes that follow `marker`, for each marker in `text`.
fn quoted_after<'a>(text: &'a str, marker: &str) -> Vec<&'a str> {
    text.split(marker)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// Return the local paths that a file loads or links to.
fn local_paths(text: &str) -> Vec<&str> {
    ["src=\"", "href=\"", "from \""]
        .iter()
        .flat_map(|marker| quoted_after(text, marker))
        .filter(|path| path.starts_with('/'))
        .collect()
}

/// Return the name of a script that a path gives, if the file is in `web/`.
/// The WASM package is not in `web/`.
fn web_name(path: &str) -> Option<&str> {
    let name = path.strip_prefix('/')?;
    (name.ends_with(".js") && !name.contains('/')).then_some(name)
}

/// Follow the paths from the root files. Return all paths that the pages use.
fn reachable() -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<String> = ROOTS.iter().map(|name| web_file(name)).collect();
    while let Some(text) = todo.pop() {
        for path in local_paths(&text) {
            if seen.insert(path.to_string()) {
                todo.extend(web_name(path).map(web_file));
            }
        }
    }
    seen
}

fn status_of(path: &str) -> u16 {
    let mut engine = Engine::new(FakeSink::default(), FakeStore::default(), &[]);
    let mut out = Buffer::default();
    let request = Request {
        method: Method::Get,
        path,
        body: b"",
        authorization: None,
    };
    handle(&mut engine, &request, &mut out).status
}

#[test]
fn the_scan_finds_the_known_files() {
    let paths = reachable();
    for path in [
        "/app.css",
        "/app.js",
        "/mapping.js",
        "/wizard.js",
        "/preview.js",
    ] {
        assert!(paths.contains(path), "{path}");
    }
    assert!(paths.contains("/pkg/tree_web.js"));
}

#[test]
fn the_main_page_links_to_mapping_and_preview() {
    let page = web_file("index.html");
    let paths = local_paths(&page);
    assert!(paths.contains(&"/mapping"));
    assert!(paths.contains(&"/preview"));
}

#[test]
fn every_path_that_a_page_uses_has_a_route() {
    for path in reachable() {
        assert_eq!(status_of(&path), 200, "{path}");
    }
}

#[test]
fn the_wasm_package_has_routes() {
    for path in PKG_PATHS {
        assert_eq!(status_of(path), 200, "{path}");
    }
}

#[test]
fn each_page_has_a_unique_path() {
    let paths: BTreeSet<_> = Page::ALL.iter().map(|page| page.path()).collect();
    assert_eq!(paths.len(), Page::ALL.len());
}

#[test]
fn the_list_of_pages_has_the_order_of_the_enum() {
    for (index, page) in Page::ALL.iter().enumerate() {
        assert_eq!(*page as usize, index);
    }
}
