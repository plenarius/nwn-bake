// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! The app's settings file (`settings.json` in the app's config folder): the game's folders when the person chose them, the
//! threads and memory a job may use, and the modules opened last. An app started from a menu does not see a variable set in a
//! shell, so the game's folder found once is kept here.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many modules the recent list keeps.
const RECENT: usize = 10;

/// What the settings file holds. A field it lacks takes its default, so an older file still reads.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The game install the person chose; None to find it as the command does.
    pub root: Option<PathBuf>,
    /// The user folder (`hak/`, `tlk/`, `override/`); None to find it as the command does.
    pub user: Option<PathBuf>,
    /// Areas drawn at a time (`--jobs`).
    pub jobs: usize,
    /// What the model and texture caches keep between jobs, in MiB (`--cache-mb`).
    pub cache_mb: u64,
    /// The modules opened last, the last first.
    pub recent: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        // (Lower than the command's 4096: the app keeps its caches between jobs, often on a laptop. DESIGN-app.md, "Risks".)
        Settings { root: None, user: None, jobs: nwn_bake::iso::batch::default_jobs(), cache_mb: 1024, recent: Vec::new() }
    }
}

impl Settings {
    /// The settings in `file`; the defaults when it is not there or does not read.
    pub fn load(file: &Path) -> Settings {
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Writes them to `file`, through a temporary name.
    pub fn save(&self, file: &Path) -> anyhow::Result<()> {
        nwn_bake::area3d::write_atomic(file, &serde_json::to_vec_pretty(self)?)
    }

    /// Puts `module` first in the recent list.
    pub fn opened(&mut self, module: &Path) {
        self.recent.retain(|m| m != module);
        self.recent.insert(0, module.to_path_buf());
        self.recent.truncate(RECENT);
    }
}

/// Where the game is and how it was found.
#[derive(Clone, Debug, Serialize)]
pub struct Found {
    /// The install; None when it was not found.
    pub root: Option<PathBuf>,
    /// `settings`, `NWN_ROOT` or `search` (the usual places).
    pub by: Option<&'static str>,
    /// Why a folder that was named is not the game.
    pub problem: Option<String>,
}

/// Why `root` is not a game install, or None when it is one: what the library needs to open it (a folder with a talk table in
/// `lang/<language>/data/`), so a folder the command takes with `--root` is taken here too.
pub fn why_not_game(root: &Path) -> Option<String> {
    if !root.is_dir() {
        return Some(format!("{} is not a folder", root.display()));
    }
    let talk_table =
        std::fs::read_dir(root.join("lang")).into_iter().flatten().flatten().any(|l| l.path().join("data/dialog.tlk").is_file());
    if talk_table {
        return None;
    }
    Some(mg_resman::GameInstall::why_not(root).unwrap_or_else(|| "no lang/<language>/data/dialog.tlk in it".into()))
}

/// The game: the settings' folder, else `NWN_ROOT`, else where the game is usually installed, as the command looks.
pub fn find_game(settings: &Settings) -> Found {
    if let Some(r) = &settings.root {
        return match why_not_game(r) {
            None => Found { root: Some(r.clone()), by: Some("settings"), problem: None },
            Some(why) => Found { root: None, by: None, problem: Some(format!("the folder in the settings: {why}")) },
        };
    }
    if let Some(r) = std::env::var_os("NWN_ROOT").map(PathBuf::from) {
        return match why_not_game(&r) {
            None => Found { root: Some(r), by: Some("NWN_ROOT"), problem: None },
            Some(why) => Found { root: None, by: None, problem: Some(format!("NWN_ROOT is {}: {why}", r.display())) },
        };
    }
    match mg_resman::GameInstall::detect() {
        Some(gi) => Found { root: Some(gi.root), by: Some("search"), problem: None },
        None => Found { root: None, by: None, problem: None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recent_list_keeps_the_last_first_and_once() {
        let mut s = Settings::default();
        for m in ["a.mod", "b.mod", "a.mod"] {
            s.opened(Path::new(m));
        }
        assert_eq!(s.recent, [PathBuf::from("a.mod"), PathBuf::from("b.mod")]);
        for i in 0..20 {
            s.opened(Path::new(&format!("{i}.mod")));
        }
        assert_eq!(s.recent.len(), RECENT);
    }

    #[test]
    fn a_settings_file_round_trips_and_an_old_one_reads() {
        let dir = std::env::temp_dir().join(format!("nwn-bake-app-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let mut s = Settings { root: Some("/games/nwn".into()), jobs: 3, cache_mb: 512, ..Settings::default() };
        s.opened(Path::new("/m/x.mod"));
        s.save(&file).unwrap();
        let back = Settings::load(&file);
        assert_eq!((back.root, back.jobs, back.cache_mb, back.recent), (s.root, 3, 512, s.recent));
        std::fs::write(&file, br#"{"jobs": 2}"#).unwrap();
        assert_eq!(Settings::load(&file).cache_mb, Settings::default().cache_mb);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_that_is_not_the_game_says_why() {
        assert!(why_not_game(Path::new("/no/such/folder")).is_some());
    }
}
