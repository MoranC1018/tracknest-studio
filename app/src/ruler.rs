//! Drawing, trimming and fading use the same continuous timeline as the audio.
use crate::automation::Clock;
use crate::project::PPQ;
use std::ops::Range;

/// The origin is an absolute tick, including a group's position in the song.
/// Keep the subtraction in f64 so late pages preserve subpixel timing.
#[derive(Clone, Copy)]
pub(super) struct Ruler<'a> {
    clock: &'a Clock,
    left: f32,
    first: f64,
    pixels_per_tick: f64,
}
impl<'a> Ruler<'a> {
    pub(super) fn new(clock: &'a Clock, left: f32, first: u64, zoom: f32) -> Self {
        Self {
            clock,
            left,
            first: first as f64,
            pixels_per_tick: f64::from(zoom) / PPQ as f64,
        }
    }
    pub(super) fn tick(self, x: f32) -> f64 {
        (self.first + f64::from(x - self.left) / self.pixels_per_tick).max(0.)
    }
    pub(super) fn at_tick(self, tick: u64) -> f32 {
        self.left + ((tick as f64 - self.first) * self.pixels_per_tick) as f32
    }
    pub(super) fn frame(self, x: f32) -> u64 {
        self.clock.frame_at(self.tick(x)).round() as u64
    }
    pub(super) fn x(self, sample: u64) -> f32 {
        self.left + ((self.clock.tick_at(sample) - self.first) * self.pixels_per_tick) as f32
    }
    pub(super) fn source(self, x: f32, duration: Range<u64>, region: Range<f64>) -> f64 {
        let pos = self.frame(x) as f64;
        let t = ((pos - duration.start as f64) / (duration.end - duration.start).max(1) as f64)
            .clamp(0., 1.);
        region.start + (region.end - region.start) * t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{Project, Tempo, BAR};

    #[test]
    fn the_drawn_vocal_peaks_land_on_the_audible_transients() {
        use super::super::{ui::CORAL, wave};
        use crate::{check::Rig, project::*};
        use std::sync::atomic::AtomicBool;
        let mut r = Rig::new(1200., 760.);
        let p = &mut r.app.session.p;
        p.tempos.push(Tempo {
            at: BAR,
            bpm: 120000,
        });
        let mut pcm = vec![0.; 216000];
        for sample in [60000, 120000, 168000] {
            pcm[sample] = 0.94;
        }
        let b = p
            .add_audio("Clicks", Asset::mono(pcm, RATE).unwrap())
            .unwrap();
        let track = p.add_track(0, "Clicks").unwrap();
        let id = p.place(track, b, 0).unwrap();
        p.refresh_locks(&Project::new());
        if let Kind::Audio {
            source, channels, ..
        } = &p.blocks[&b].kind
        {
            r.app.peaks.values.insert(
                channels.waveform_key(source),
                wave::analyse_input(
                    &p.media[source],
                    channels,
                    wave::Window::all(216000),
                    &AtomicBool::new(false),
                )
                .unwrap(),
            );
        }
        r.app.zoom = 80.;
        for scroll in [0, PPQ] {
            r.app.view.first = scroll;
            r.frame(vec![]);
            let out = r.frame(vec![]);
            let clip = r.hit(&format!("clip-{id}")).unwrap();
            let left = r.hit("drop-0").unwrap().left();
            let xs = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    eframe::egui::Shape::LineSegment {
                        points: [a, b],
                        stroke,
                    } if stroke.color == CORAL
                        && clip.contains(*a)
                        && clip.contains(*b)
                        && a.x == b.x
                        && (a.y - b.y).abs() > 8. =>
                    {
                        Some(a.x)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>();
            for beat in [2, 4, 6] {
                let expected = left + (beat as f32 - scroll as f32 / PPQ as f32) * 80.;
                assert!(
                    xs.iter().any(|x| (x - expected).abs() <= 1.1),
                    "expected peak at {expected}, observed {xs:?}"
                );
            }
        }
    }

    #[test]
    fn a_time_locked_transient_has_the_same_pixel_as_the_ruler_at_the_tempo_change() {
        let mut p = Project::new();
        p.tempos.push(Tempo {
            at: BAR,
            bpm: 120000,
        });
        let map = Clock::new(&p);
        let view = Ruler::new(&map, 376., 0, 80.);
        // First bar lasts 2.5 s and the second lasts 2 s. A uniform preview
        // over all 4.5 s would put the first downbeat about 36 px too late.
        assert_eq!(view.frame(696.), 120000);
        assert_eq!(view.frame(856.), 168000);
        assert_eq!(view.frame(1016.), 216000);
        assert_eq!(view.x(120000), 696.);
        assert_eq!(view.x(168000), 856.);
        assert_eq!(view.x(216000), 1016.);
        assert!((view.source(696., 0..216000, 0.0..1.0) - 2.5 / 4.5).abs() < 1e-9);
        // A trimmed half of an existing recording, starting inside the bar.
        assert!((view.source(696., 90000..150000, 0.25..0.75) - 0.5).abs() < 1e-9);
        assert_eq!(view.source(376., 90000..150000, 0.25..0.75), 0.25);
        assert_eq!(view.source(1016., 90000..150000, 0.25..0.75), 0.75);
    }
    #[test]
    fn fractional_ticks_survive_an_odd_tempo_and_respect_the_offset_of_a_scrolled_nested_view() {
        let mut p = Project::new();
        p.tempos[0].bpm = 99391;
        for i in 1..179 {
            p.tempos.push(Tempo {
                at: i * BAR + 43,
                bpm: 76007 + ((i * 27117) % 227099) as u32,
            });
        }
        let clock = Clock::new(&p);
        for t in [0, 1, 8 * BAR - 45, 23 * BAR + 7, 129 * BAR, 167 * BAR] {
            let view = Ruler::new(&clock, 377., t, 231.5);
            for pos in [t, t + 87, t + 960, t + 3840, t + 4498] {
                let sample = p.frame(pos);
                assert_eq!(view.frame(view.at_tick(pos)), sample);
                assert_eq!(view.frame(view.x(sample + 1)), sample + 1);
            }
        }
    }
}
