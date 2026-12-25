//! Insert a whole-bar lead-in before an existing song. Called inside the
//! session transaction so capacity and validation errors leave it untouched.
use crate::{
    automation::{Curve, Motion, Point},
    project::*,
    regions::Span,
};
use std::sync::Arc;

fn move_lanes(volume: &mut Curve, motion: &mut Motion, ticks: u64) {
    // A first volume point away from zero ramps from unity. Keep that
    // implicit origin with the music. Pan and send hold their first value.
    let initial = volume
        .points
        .first()
        .is_some_and(|p| p.at != 0 && p.gain != 1.);
    for lane in [&mut *volume, &mut motion.pan, &mut motion.delay] {
        if !lane.points.is_empty() {
            for v in Arc::make_mut(&mut lane.points) {
                v.at += ticks;
            }
        }
    }
    if initial {
        Arc::make_mut(&mut volume.points).insert(
            0,
            Point {
                at: ticks,
                gain: 1.,
            },
        );
    }
}

pub(crate) fn insert(p: &mut Project, bars: u64) -> Result<Id> {
    if bars == 0 || bars >= END / BAR {
        return Err("Choose a positive number of bars within the song limit.".into());
    }
    if p.tracks.iter().all(|t| t.clips.is_empty()) {
        return Err("Place a block before adding opening bars.".into());
    }
    let ticks = bars * BAR;
    if p.song_frames() > p.frame(END - ticks) {
        return Err("There is not enough room before the timeline limit. Try fewer bars.".into());
    }
    // The original first point moves too. A later change in the intro's
    // tempo must stop at the original first beat.
    let initial = p.tempos[0];
    for tempo in &mut p.tempos {
        tempo.at += ticks;
    }
    p.tempos.insert(0, initial);
    let frames = p.frame(ticks);
    for t in &mut p.tracks {
        move_lanes(&mut t.volume, &mut t.motion, ticks);
        for clip in &mut t.clips {
            clip.at += ticks;
            // One offset per root occurrence including its absolute child
            // anchors. Local positions and all shared definitions stay put.
            for frame in clip.locks.values_mut() {
                *frame += frames;
            }
        }
    }
    for bus in p.buses_mut() {
        move_lanes(&mut bus.volume, &mut bus.motion, ticks);
    }
    for region in &mut p.regions {
        let (start, end, offset) = match &mut region.span {
            Span::Beats { start, end } => (start, end, ticks),
            Span::Time { start, end } => (start, end, frames),
        };
        *start += offset;
        *end += offset;
    }
    for take in p.pending_takes.values_mut() {
        take.frame += frames;
    }
    for saved in &mut p.comp_drafts {
        Arc::make_mut(saved).shift(frames);
    }
    Ok(0)
}
