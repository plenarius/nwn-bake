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
        // Screens 7 and 8 (capabilities/objects.json).
        "assets_index",
        "assets_textures",
        "assets_texture",
        "assets_palettes",
        "assets_icons",
        "assets_thumbs",
        "assets_thumbs_cancel",
        "scene_draw",
        "scene_pick",
        "scene_save",
        "scene_load",
        "scene_batch",
        "scene_batch_cancel",
        "git_refs",
        "start_compare",
        "comparison",
        "compare_pictures",
        "save_png",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands)).expect("tauri's build step");
}
