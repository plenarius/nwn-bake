// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! A turntable: frames of the camera turning round its target, the scene built once and only the camera moved, and the frames as
//! an animated WebP.

use anyhow::{Result, ensure};
use serde::Deserialize;

/// The most frames a turntable has.
pub const MAX_FRAMES: u32 = 720;

/// The most pixels in all a turntable's frames hold (1 GiB of RGBA): they are kept for the animation's encoder.
pub const MAX_PIXELS: u64 = 1 << 28;

/// The camera turning round its target, `frames` pictures over `degrees`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turntable {
    /// How many pictures, 2 to [`MAX_FRAMES`].
    pub frames: u32,
    /// How far the camera turns over them, degrees counter-clockwise seen from above (360, a whole turn, when left out). Frame `i`
    /// is `i` times `degrees / frames` round, so a whole turn loops without showing a frame twice.
    #[serde(default = "whole_turn")]
    pub degrees: f32,
    /// How long each frame shows in the animation, milliseconds (100 when left out).
    #[serde(default = "tenth")]
    pub delay: u32,
    /// Whether each object's animation plays with the frames: frame `i` is `i` delays into it from the object's `t`. Left out, every
    /// frame has the object's own `t`.
    #[serde(default)]
    pub animate: bool,
    /// The animation's WebP quality, 0 to 100 (90 when left out); not used when lossless.
    #[serde(default = "ninety")]
    pub quality: f32,
    /// A lossless WebP: larger, every pixel kept.
    #[serde(default)]
    pub lossless: bool,
}

fn whole_turn() -> f32 {
    360.0
}

fn tenth() -> u32 {
    100
}

fn ninety() -> f32 {
    90.0
}

/// The longest a frame shows, milliseconds: WebP keeps a frame's duration in 24 bits.
const MAX_DELAY: u32 = (1 << 24) - 1;

impl Turntable {
    /// Checks the numbers, for pictures `width` by `height`.
    pub fn check(&self, width: u32, height: u32) -> Result<()> {
        ensure!((2..=MAX_FRAMES).contains(&self.frames), "turntable: frames is 2 to {MAX_FRAMES}");
        ensure!(self.degrees.is_finite() && self.degrees != 0.0, "turntable: degrees is a number, not 0");
        ensure!((1..=MAX_DELAY).contains(&self.delay), "turntable: delay is 1 to {MAX_DELAY} milliseconds");
        ensure!((0.0..=100.0).contains(&self.quality), "turntable: quality is 0 to 100");
        let pixels = u64::from(self.frames) * u64::from(width) * u64::from(height);
        ensure!(pixels <= MAX_PIXELS, "turntable: {} frames of {width} by {height} is more than {MAX_PIXELS} pixels in all", self.frames);
        Ok(())
    }

    /// The camera's turn at frame `i`, degrees.
    pub fn turn(&self, i: u32) -> f32 {
        self.degrees * i as f32 / self.frames as f32
    }

    /// The seconds frame `i` adds to each object's `t`.
    pub fn time(&self, i: u32) -> f32 {
        if self.animate { i as f32 * self.delay as f32 / 1000.0 } else { 0.0 }
    }
}

/// `frames`, RGBA rows top first, each `width` by `height`, as an animated WebP that loops, each frame shown `delay` milliseconds.
pub fn animated_webp(frames: &[Vec<u8>], width: u32, height: u32, t: &Turntable) -> Result<Vec<u8>> {
    ensure!(frames.len() >= 2, "an animation is 2 frames or more");
    let mut config = webp::WebPConfig::new().map_err(|()| anyhow::anyhow!("libwebp: no configuration"))?;
    config.lossless = i32::from(t.lossless);
    config.quality = t.quality;
    // (Effort 4 of 6: libwebp's default, as `cwebp` gives it.)
    config.method = 4;
    // (A transparent picture's alpha kept whole, as the area pictures keep it.)
    config.alpha_quality = 100;
    let mut enc = webp::AnimEncoder::new(width, height, &config);
    enc.set_loop_count(0);
    for (i, f) in frames.iter().enumerate() {
        ensure!(f.len() == width as usize * height as usize * 4, "frame {i} is not {width} by {height} RGBA");
        let at = i32::try_from(i as u64 * u64::from(t.delay)).map_err(|_| anyhow::anyhow!("the animation is too long"))?;
        enc.add_frame(webp::AnimFrame::from_rgba(f, width, height, at));
    }
    // (libwebp gives the last frame the frames' average duration: the delay.)
    let memory = enc.try_encode().map_err(|e| anyhow::anyhow!("libwebp: {e:?}"))?;
    Ok(memory.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(json: &str) -> Turntable {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_defaults_are_a_whole_turn_at_ten_frames_a_second() {
        let t = table(r#"{"frames": 36}"#);
        assert_eq!((t.degrees, t.delay, t.animate, t.lossless), (360.0, 100, false, false));
        assert_eq!(t.turn(9), 90.0);
        assert_eq!(t.time(9), 0.0, "still unless animated");
        assert_eq!(table(r#"{"frames": 36, "animate": true}"#).time(10), 1.0);
        t.check(1024, 768).unwrap();
    }

    #[test]
    fn the_numbers_are_checked() {
        for bad in [
            r#"{"frames": 1}"#,
            r#"{"frames": 721}"#,
            r#"{"frames": 4, "degrees": 0}"#,
            r#"{"frames": 4, "delay": 0}"#,
            r#"{"frames": 4, "quality": 101}"#,
        ] {
            assert!(table(bad).check(64, 64).is_err(), "{bad} passed");
        }
        assert!(table(r#"{"frames": 720}"#).check(8192, 8192).is_err(), "too many pixels in all");
        assert!(serde_json::from_str::<Turntable>(r#"{"frames": 4, "fps": 10}"#).is_err(), "an unknown field");
    }

    #[test]
    fn an_animation_has_every_frame_at_its_delay_and_loops() {
        let (w, h) = (16, 8);
        let frames: Vec<Vec<u8>> = (0..5u8).map(|i| [i * 50, 0, 255 - i * 50, 255].repeat(w * h)).collect();
        for lossless in [false, true] {
            let t = Turntable { lossless, delay: 80, ..table(r#"{"frames": 5}"#) };
            let bytes = animated_webp(&frames, w as u32, h as u32, &t).unwrap();
            let anim = webp::AnimDecoder::new(&bytes).decode().unwrap();
            assert_eq!(anim.len(), 5, "lossless {lossless}");
            assert_eq!(anim.loop_count, 0, "loops for ever");
            let times: Vec<i32> = (&anim).into_iter().map(|f| f.get_time_ms()).collect();
            // (The decoder gives each frame's end.)
            assert_eq!(times, [80, 160, 240, 320, 400], "lossless {lossless}");
        }
        let lossless = Turntable { lossless: true, ..table(r#"{"frames": 5}"#) };
        let anim = webp::AnimDecoder::new(&animated_webp(&frames, 16, 8, &lossless).unwrap()).decode().unwrap();
        let third = anim.get_frame(2).unwrap();
        assert_eq!(&third.get_image()[..4], &[100, 0, 155, 255], "lossless keeps the pixels");
        assert!(animated_webp(&frames[..1], 16, 8, &lossless).is_err(), "one frame is no animation");
    }
}
