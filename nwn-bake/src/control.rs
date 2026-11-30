// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a caller running a batch from another thread needs: a way to stop it ([`Cancel`]) and word of each stage of each area
//! ([`Event`]). Both batches take them in a [`Control`]: the area pictures' ([`crate::iso::batch::run_with`]) and the areas in 3D
//! ([`crate::area3d::batch::run_with`]).
//!
//! A cancelled batch stops at the next check: before an area starts, after its scene is built, before each view is drawn and before
//! its files are written. An area stopped there ends as cancelled, not failed, and writes nothing more; what it had written before
//! stays, each file whole (files go to a temporary name, then are renamed). An area already writing its files finishes them.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::iso::View;

/// A flag that stops a batch: clones share it, so the caller keeps one and the batch's workers check another.
#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// A flag not set.
    pub fn new() -> Cancel {
        Cancel::default()
    }

    /// Sets the flag: the batch stops at its next check. It cannot be cleared; a new batch takes a new flag.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether the flag is set.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A stage of one area's work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase", tag = "stage", content = "view")]
pub enum Stage {
    /// The scene is built: the area read, the models flattened, the textures decoded (for pictures, the exact key worked out too).
    Scene,
    /// The objects' placements are made and checked against the scene (3D only).
    Placements,
    /// A view is drawn and encoded (pictures only); its time is both.
    View(View),
    /// The new textures are encoded and the `.glb` built (3D only).
    Glb,
    /// The area's files are written.
    Written,
}

/// Word of a stage done: which area, which stage, and how long the stage took.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Event<'a> {
    /// The area's resref, lower case.
    pub area: &'a str,
    /// Its place in the list of areas the batch was given.
    pub index: usize,
    /// The stage done.
    #[serde(flatten)]
    pub stage: Stage,
    /// The stage's time in seconds.
    pub seconds: f64,
}

/// How a caller controls a batch: the flag that stops it and the function told of each stage. The default never stops and tells
/// nobody. `stage` is called from the worker thread that did the stage, so it should be quick; one that panics loses its event, not
/// the area.
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    /// Stops the batch when set; None for a batch that runs to its end.
    pub cancel: Option<&'a Cancel>,
    /// Told of each stage of each area; None for nobody.
    pub stage: Option<&'a (dyn Fn(&Event<'_>) + Sync)>,
}

impl Control<'_> {
    /// Whether the batch is to stop.
    pub fn cancelled(&self) -> bool {
        self.cancel.is_some_and(Cancel::is_cancelled)
    }

    /// Err([`Cancelled`]) when the batch is to stop.
    pub(crate) fn check(&self) -> anyhow::Result<()> {
        if self.cancelled() { Err(Cancelled.into()) } else { Ok(()) }
    }

    /// Tells the caller of a stage, then [`Control::check`]s.
    pub(crate) fn step(&self, area: &str, index: usize, stage: Stage, seconds: f64) -> anyhow::Result<()> {
        self.tell(area, index, stage, seconds);
        self.check()
    }

    /// Tells the caller of a stage.
    pub(crate) fn tell(&self, area: &str, index: usize, stage: Stage, seconds: f64) {
        if let Some(f) = self.stage {
            let _ = crate::sync::caught(|| f(&Event { area, index, stage, seconds }));
        }
    }
}

impl std::fmt::Debug for Control<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control").field("cancel", &self.cancel).field("stage", &self.stage.is_some()).finish()
    }
}

/// The error a cancelled area stops with, so the batch can tell it from a failure.
#[derive(Debug)]
pub(crate) struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// Whether `e` is (or was caused by) a cancelled area's stop.
pub(crate) fn is_cancelled(e: &anyhow::Error) -> bool {
    e.chain().any(<dyn std::error::Error>::is::<Cancelled>)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_the_flag() {
        let c = Cancel::new();
        let theirs = c.clone();
        assert!(!theirs.is_cancelled());
        c.cancel();
        assert!(theirs.is_cancelled());
        assert!(Control { cancel: Some(&theirs), stage: None }.cancelled());
        assert!(!Control::default().cancelled());
    }

    #[test]
    fn a_stage_that_panics_loses_its_event_only() {
        let f = |_: &Event<'_>| panic!("no");
        Control { cancel: None, stage: Some(&f) }.tell("a", 0, Stage::Scene, 1.0);
    }

    #[test]
    fn an_event_is_json_with_its_stage_and_view() {
        let e = Event { area: "a", index: 2, stage: Stage::View(View::Sw), seconds: 0.5 };
        assert_eq!(
            serde_json::to_value(e).unwrap(),
            serde_json::json!({"area": "a", "index": 2, "stage": "view", "view": "sw", "seconds": 0.5})
        );
        let e = Event { area: "a", index: 0, stage: Stage::Scene, seconds: 0.5 };
        assert_eq!(serde_json::to_value(e).unwrap(), serde_json::json!({"area": "a", "index": 0, "stage": "scene", "seconds": 0.5}));
    }
}
