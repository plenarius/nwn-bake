// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Debug builds only: `NWN_BAKE_APP_UI=<folder>` serves the page from that folder instead of the copy built into the app, and
//! reloads the window when a file in it changes, so an edit to `ui/` shows without a rebuild. A file missing from the folder
//! falls back to the built-in one.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tauri::utils::assets::{AssetKey, AssetsIter, CspHash};
use tauri::{AppHandle, Assets, Manager, Runtime};

struct DiskAssets<R: Runtime> {
    root: PathBuf,
    built_in: Box<dyn Assets<R>>,
}

impl<R: Runtime> Assets<R> for DiskAssets<R> {
    fn get(&self, key: &AssetKey) -> Option<Cow<'_, [u8]>> {
        let rel = key.as_ref().trim_start_matches('/');
        // The key comes from the page's URL: no way out of the folder.
        if rel.split('/').any(|c| c == "..") {
            return None;
        }
        std::fs::read(self.root.join(rel)).ok().map(Cow::Owned).or_else(|| self.built_in.get(key))
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        self.built_in.iter()
    }

    fn csp_hashes(&self, html_path: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        self.built_in.csp_hashes(html_path)
    }
}

/// Swaps the built-in page for the folder in `NWN_BAKE_APP_UI`, when it is set.
pub fn use_folder<R: Runtime>(context: &mut tauri::Context<R>) {
    let Some(root) = std::env::var_os("NWN_BAKE_APP_UI").map(PathBuf::from) else { return };
    println!("page: from {}", root.display());
    let placeholder: Box<dyn Assets<R>> = Box::new(DiskAssets { root: PathBuf::new(), built_in: Box::new(Empty) });
    let built_in = context.set_assets(placeholder);
    context.set_assets(Box::new(DiskAssets { root, built_in }));
}

/// Reloads the window whenever a file in the folder changes (WebKitGTK has no reload key).
pub fn watch<R: Runtime>(app: &AppHandle<R>) {
    let Some(root) = std::env::var_os("NWN_BAKE_APP_UI").map(PathBuf::from) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let mut seen = newest(&root);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = newest(&root);
            if now != seen {
                seen = now;
                if let Some(w) = app.get_webview_window("main") {
                    println!("page: changed, reloading");
                    let _ = w.eval("location.reload()");
                }
            }
        }
    });
}

/// The newest change time of any file under `dir`.
fn newest(dir: &Path) -> Option<SystemTime> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if m.is_dir() { newest(&e.path()) } else { m.modified().ok() }
        })
        .max()
}

struct Empty;

impl<R: Runtime> Assets<R> for Empty {
    fn get(&self, _: &AssetKey) -> Option<Cow<'_, [u8]>> {
        None
    }

    fn iter(&self) -> Box<AssetsIter<'_>> {
        Box::new(std::iter::empty())
    }

    fn csp_hashes(&self, _: &AssetKey) -> Box<dyn Iterator<Item = CspHash<'_>> + '_> {
        Box::new(std::iter::empty())
    }
}
