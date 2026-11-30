// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri's build step. The app's commands need a permission, which only the app's own page has (capabilities/default.json).

fn main() {
    let commands = tauri_build::AppManifest::new().commands(&[
        "status",
        "pick",
        "set_game",
        "set_settings",
        "open_module",
        "start_job",
        "cancel_job",
        "jobs",
        "publish",
        "update",
        "install_update",
        "character_blueprints",
        "character_open",
        "character_edit",
        "character_picture",
        "character_save",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("tauri's build step");
}
