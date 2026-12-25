//! Keep a reference that runs every channel on every sample. The production
//! scheduler must also preserve summation order, sends and meter decay.
use super::*;
use std::collections::HashSet;
use std::f32::consts::TAU;

impl Renderer {
    fn full_next_frame(&mut self) -> Result<Stereo> {
        if self.cursor >= self.end {
            return Ok([0.; 2]);
        }
        let frame = self.cursor;
        self.cursor += 1;
        while let Some(event) = self.events.get(self.next).filter(|e| e.start <= frame) {
            self.active.push(event.clone());
            self.next += 1;
        }
        self.active.retain(|e| e.until > frame);
        for e in &mut self.active {
            let v = e.frame(frame, &self.channels[e.channel])?;
            add(&mut self.channels[e.channel].input, v);
        }
        let mut sends = [0.; 2];
        let mut room = [0.; 2];
        let mut sum = [0.; 2];
        for i in (0..self.channels.len()).rev() {
            let ch = &mut self.channels[i];
            ch.through = self.clock + 1;
            let signal = ch.process();
            if ch.value.send > 0. && !ch.muted_by_parent {
                add(&mut sends, signal.map(|x| x * ch.value.send));
            }
            if ch.value.reverb > 0. && !ch.muted_by_parent {
                add(&mut room, signal.map(|x| x * ch.value.reverb));
            }
            add(&mut self.meter_frame[ch.meter], signal);
            if let Some(parent) = ch.parent {
                let target = &mut self.channels[parent];
                let balanced = target.pan.stereo(signal);
                add(&mut target.input, balanced);
            } else {
                self.direct[i] = signal;
                add(&mut sum, signal)
            }
        }
        for (meter, signal) in self.meters.iter_mut().zip(&mut self.meter_frame) {
            meter.push(std::mem::take(signal));
        }
        self.wet = self
            .return_gain
            .apply(self.effects.wet(sends, room, frame, &self.musical_time));
        add(&mut sum, self.wet);
        if let Some(bar) = self.legacy_bar {
            let fade = ((bar - frame % bar - 1) as f32 / (RATE as f32 * 0.004)).min(1.);
            sum = sum.map(|s| s.tanh() * fade);
        }
        let out = self.master.apply(sum);
        self.clock += 1;
        self.master_meter.push(out);
        Ok(out)
    }
}
fn phrase(instances: u64, fx: bool) -> (Project, Id, Id) {
    let mut p = Project::new();
    let mut samples = vec![[0.0; 2]; 240];
    samples[0] = [0.4, -0.7];
    samples[82] = [-0.15, 0.4];
    samples[239] = [0.9, 0.01];
    let wav = p
        .add_audio("Input", Asset::pcm(samples, RATE, 2).unwrap())
        .unwrap();
    let mut a = Track::new(p.alloc(), "A");
    let mut b = Track::new(p.alloc(), "B");
    let (first, second) = (a.id, b.id);
    if fx {
        a.mix.eq = [4., -7., 1.5];
        a.mix.compression = true;
        a.mix.send = 0.38;
        b.mix.pan = 0.6;
        b.mix.send = 0.25;
        b.mix.reverb = 0.34;
    }
    a.clips.push(Placement::new(p.alloc(), wav, 0));
    a.clips.push(Placement::new(p.alloc(), wav, 14));
    b.clips.push(Placement::new(p.alloc(), wav, 3));
    let phrase = p.add(Block {
        id: 0,
        name: "Phrase".into(),
        length: 50,
        kind: Kind::Group { tracks: vec![a, b] },
    });
    let mut wrap = Track::new(p.alloc(), "Pair");
    wrap.mix.pan = 0.10;
    wrap.clips.push(Placement::new(p.alloc(), phrase, 0));
    let wrapped = p.add(Block {
        id: 0,
        name: "Part".into(),
        length: 50,
        kind: Kind::Group { tracks: vec![wrap] },
    });
    let track = p.add_track(0, "Main").unwrap();
    let other = p.add_track(0, "Overlap").unwrap();
    for n in 0..instances {
        p.place(track, wrapped, n * 300).unwrap();
        if n % 3 == 0 {
            p.place(other, wrapped, n * 300 + 1).unwrap();
        }
    }
    p.refresh_locks(&Project::new());
    p.validate().unwrap();
    (p, first, second)
}

#[test]
fn idle_nested_copies_do_not_consume_audio_frames() {
    let (p, _, _) = phrase(500, false);
    let mut r = Renderer::new(&p, 0).unwrap();
    let mut out = [[0.; 2]; 1024];
    r.fill(&mut out).unwrap();
    let ticks: u64 = r
        .channels
        .iter()
        .filter(|c| c.parent.is_some())
        .map(|c| c.ticks)
        .sum();
    assert!(
        ticks > 0 && ticks < 7000,
        "{ticks} nested strip updates for two short active copies"
    );
    // Channels are grouped by root track in the plan, not by start time.
    let mut expected = HashSet::new();
    for event in r.events.iter().filter(|e| e.start < out.len() as u64) {
        let mut node = Some(event.channel);
        while let Some(i) = node {
            expected.insert(i);
            node = r.channels[i].parent;
        }
    }
    assert_eq!(expected.len(), 8);
    let outside: u64 = r
        .channels
        .iter()
        .enumerate()
        .filter(|(i, _)| !expected.contains(i))
        .map(|(_, c)| c.ticks)
        .sum();
    println!("Active channel updates {ticks}");
    assert_eq!(
        outside, 0,
        "A future group was processed during the first phrase"
    );
}

#[test]
fn overlapping_groups_match_full_mixer_through_ramps_loop_rewind_eq_and_delay() {
    let (mut p, first, second) = phrase(5, true);
    p.track_mut(first).unwrap().mix.chorus.on = true;
    let mut reference = Renderer::new(&p, 96000).unwrap();
    let mut live = Renderer::new(&p, 96000).unwrap();
    let a = reference.loop_origin();
    let b = live.loop_origin();
    let mut largest = 0.0_f32;
    let mut return_peak = 0.0_f32;
    let mut direct_peak = 0.0_f32;
    for t in 0..53500 {
        if t == 20250 {
            reference.rewind(&a);
            live.rewind(&b)
        }
        if [
            300, 500, 750, 9170, 9250, 9290, 9482, 9950, 12003, 19500, 20201, 20276, 29350, 29990,
        ]
        .contains(&t)
        {
            let mut m = p.track(first).unwrap().mix;
            m.db = if t % 3 == 0 { -13. } else { 3. };
            m.pan = if t % 2 == 0 { -0.62 } else { 0.23 };
            m.solo = t % 2 == 0;
            m.mute = t == 9482;
            let mut n = p.track(second).unwrap().mix;
            n.db = -5.;
            n.polarity = t % 2 == 1;
            n.chorus.on = t > 500 && t != 9170;
            m.chorus.rate_hz = if t > 9482 { 0.9 } else { 0.14 };
            for r in [&mut reference, &mut live] {
                r.set_mix(first, m);
                r.set_mix(second, n);
                r.set_master(-1., -5., 120);
            }
        }
        let expected = reference.full_next_frame().unwrap();
        let actual = live.next_frame().unwrap();
        for (x, y) in expected
            .into_iter()
            .zip(actual)
            .chain(reference.wet.into_iter().zip(live.wet))
            .chain(
                reference
                    .direct
                    .iter()
                    .flatten()
                    .copied()
                    .zip(live.direct.iter().flatten().copied()),
            )
        {
            assert!(y.is_finite());
            largest = largest.max((x - y).abs());
        }
        direct_peak = direct_peak.max(actual[0].abs());
        return_peak = return_peak.max(live.wet[1].abs());
    }
    assert!(
        direct_peak > 0.1 && return_peak > 0.01,
        "The test must exercise active groups and their wet return"
    );
    assert!(
        largest <= 1e-7,
        "Mismatch in mix, stems or return {largest}"
    );
    assert_eq!(live.master_meter.rms(), reference.master_meter.rms());
    for (u, v) in reference.meters.iter().zip(&live.meters) {
        assert_eq!(u.peak, v.peak);
        assert_eq!(u.rms(), v.rms());
        assert_eq!(u.clipped, v.clipped);
    }
}

#[test]
fn sequential_placements_can_use_more_than_four_thousand_lifetime_strips() {
    let (p, _, _) = phrase(1600, false);
    let mut r = Renderer::new(&p, 0)
        .expect("Non-overlapping future bars must not be counted as simultaneous input");
    assert!(r.channels.len() > 4096);
    let mut reference = Renderer::new(&phrase(2, false).0, 0).unwrap();
    for _ in 0..1024 {
        assert_eq!(
            r.next_frame().unwrap(),
            reference.full_next_frame().unwrap()
        );
    }
}

#[test]
fn sparse_index_is_ordered_deduplicated_and_reusable_across_machine_words() {
    let mut q = Ready::for_count(STRIP_LIMIT);
    let values = [
        0,
        1,
        62,
        63,
        64,
        65,
        127,
        128,
        4095,
        4096,
        4097,
        8191,
        8192,
        STRIP_LIMIT - 1,
    ];
    for _ in 0..3 {
        for &i in values.iter().rev().chain(&values) {
            q.add(i);
        }
        for &i in values.iter().rev() {
            assert_eq!(q.pop(), Some(i))
        }
        assert_eq!(q.pop(), None);
    }
}

#[test]
fn legacy_sounds_stream_the_original_samples_without_materializing_a_note() {
    fn fixed_state<T: Copy>(_: &T) {
        assert!(std::mem::size_of::<T>() <= 48);
    }
    for (k, tag, key) in [
        (0, "classic-lead", 65),
        (1, "classic-bass", 38),
        (2, "classic-keys", 54),
        (3, "classic-pluck", 72),
        (4, "classic-kit", 0),
        (4, "classic-kit", 1),
        (4, "classic-kit", 2),
    ] {
        let mut p = Project::new();
        let block = p.add(Block::notes(
            "Original",
            tag,
            BAR,
            vec![Note::new(key, 0, PPQ)],
        ));
        let track = p.add_track(0, "Track").unwrap();
        p.place(track, block, 0).unwrap();
        let r = Renderer::new(&p, 0).unwrap();
        let mut e = r.events[0].clone();
        e.mono_pan = None;
        let mut expected = vec![0.0; e.until as usize];
        if k == 4 {
            original_drum(&mut expected, RATE, key, 0.8)
        } else {
            original_tone(&mut expected, RATE, key, k, 0.8)
        }
        for (i, v) in expected.iter().enumerate() {
            let value = e.frame(i as u64, &r.channels[0]).unwrap();
            assert_eq!(value, [*v; 2], "Legacy voice {tag} key {key} frame {i}");
        }
        let Sound::Classic(v) = e.sound else {
            panic!("Expected a classic voice")
        };
        fixed_state(&v);
    }
}

// Frozen pre-streaming equations, independent of the renderer and its voice state.
fn original_tone(out: &mut [f32], hz: u32, midi: u8, sound: usize, gain: f32) {
    let f = 440. * 2f32.powf((midi as f32 - 69.) / 12.);
    let n = out.len();
    for (i, x) in out.iter_mut().enumerate() {
        let t = i as f32 / hz as f32;
        let p = t * TAU * f;
        let env = (t * 140.).min(1.) * ((n - i - 1) as f32 / (hz as f32 * 0.025)).min(1.);
        let v = match sound {
            0 => 0.56 * p.sin() + 0.36 * (p * 1.005).sin() + 0.08 * (2. * p).sin(),
            1 => (1.5 * p.sin() + 0.26 * (p * 2.).sin()).tanh() * (-1.5 * t).exp(),
            2 => (p.sin() + 0.22 * (2. * p).sin() + 0.12 * (3.003 * p).sin()) * (-2.6 * t).exp(),
            _ => (p.sin() + 0.35 * (p * 2.997).sin() * (-10. * t).exp()) * (-5.5 * t).exp(),
        };
        *x += v * env * gain * 0.52;
    }
}
fn original_drum(out: &mut [f32], hz: u32, kind: u8, gain: f32) {
    let mut seed = 42u32;
    let mut prev = 0.;
    for (i, x) in out.iter_mut().take(hz as usize / 2).enumerate() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = (seed as f32 / u32::MAX as f32) * 2. - 1.;
        let t = i as f32 / hz as f32;
        *x += gain
            * match kind {
                0 => (TAU * (47. * t + 2.6 * (1. - (-64. * t).exp()))).sin() * (-11. * t).exp(),
                1 => (0.6 * noise + 0.38 * (TAU * t * 185.).sin()) * (-19. * t).exp(),
                _ => 0.26 * (noise - prev) * (-55. * t).exp(),
            };
        prev = noise;
    }
}

#[test]
fn automation_recovers_its_musical_position_on_loop_and_live_fader_moves_remain_relative() {
    use crate::automation::{Point, Volume};
    let mut p = Project::new();
    p.master_db = 0.;
    let id = p.add_track(0, "Loop").unwrap();
    let b = p
        .add_audio(
            "Sustain",
            Asset::pcm(vec![[0.5, 0.125]; 120000], RATE, 2).unwrap(),
        )
        .unwrap();
    p.place(id, b, 0).unwrap();
    p.track_mut(id).unwrap().volume = Volume {
        bypass: false,
        points: vec![
            Point {
                at: PPQ,
                gain: 0.25,
            },
            Point {
                at: 2 * PPQ,
                gain: 0.5,
            },
            Point {
                at: 3 * PPQ,
                gain: 1.,
            },
        ]
        .into(),
    };
    let mut r = Renderer::new(&p, 0).unwrap();
    r.seek_forward(12345).unwrap();
    let start = r.loop_origin();
    let mut before = vec![[0.; 2]; 80000];
    let mut after = before.clone();
    r.fill(&mut before).unwrap();
    r.rewind(&start);
    r.fill(&mut after).unwrap();
    assert_eq!(before, after);
    r.rewind(&start);
    r.set_mix(
        id,
        Mix {
            db: -6.,
            ..Mix::default()
        },
    );
    r.fill(&mut after).unwrap();
    for (x, y) in before[240..].iter().zip(&after[240..]) {
        assert!((x[0] * 10_f32.powf(-0.3) - y[0]).abs() < 1e-7)
    }
}
