use looproom_mixer::{Compressor, Eq};
use tracknest::{
    commands::*,
    device,
    project::*,
    render::{amp, Renderer},
};

struct Song {
    s: Session,
    lead: Id,
    double: Id,
    bed: Id,
    voices: Id,
    band: Id,
}
fn pair() -> Song {
    let mut s = Session::new();
    s.p.master_db = 0.;
    s.p.return_db = 0.;
    let mut add = |name: &str, x: [f32; 2]| {
        let block =
            s.p.add_audio(name, Asset::pcm(vec![x; 13600], RATE, 2).unwrap())
                .unwrap();
        let clip = s
            .apply(Command::PlaceAudio {
                block,
                frame: 0,
                trim: 0,
            })
            .unwrap();
        s.p.owner(clip).unwrap().id
    };
    let lead = add("Lead", [0.25, 0.125]);
    let double = add("Double", [0.5, -0.25]);
    let bed = add("Keys", [0.03125, 0.0625]);
    let band = s
        .apply(Command::Bus {
            name: "Section".into(),
            inputs: vec![lead, double],
        })
        .unwrap();
    let voices = s
        .apply(Command::Bus {
            name: "Voices".into(),
            inputs: vec![lead, double],
        })
        .unwrap();
    assert_eq!(s.p.output(voices), Some(band));
    Song {
        s,
        lead,
        double,
        bed,
        voices,
        band,
    }
}
fn close(actual: [f32; 2], expected: [f32; 2]) {
    for i in 0..2 {
        assert!(
            (actual[i] - expected[i]).abs() < 1e-6,
            "{actual:?} vs {expected:?}"
        );
    }
}
fn mix(s: &mut Session, id: Id, value: Mix) {
    s.apply(Command::Mix { track: id, value }).unwrap();
}
fn render(s: &Session) -> Vec<[f32; 2]> {
    let mut r = Renderer::new(&s.p, 0).unwrap();
    let mut v = vec![[0.; 2]; r.end as usize];
    r.fill(&mut v).unwrap();
    v
}
#[test]
fn cascaded_balance_inversion_and_faders_are_applied_exactly_once() {
    let Song {
        mut s,
        voices,
        band,
        ..
    } = pair();
    close(render(&s)[0], [0.78125, -0.0625]);
    mix(
        &mut s,
        voices,
        Mix {
            db: -6.,
            pan: 1.,
            polarity: true,
            ..Default::default()
        },
    );
    mix(
        &mut s,
        band,
        Mix {
            db: 3.,
            ..Default::default()
        },
    );
    let frames = render(&s);
    let expected = [0.03125, 0.0625 + 0.125 * amp(-6.) * amp(3.)];
    for x in frames.iter().copied() {
        close(x, expected);
    }
    let mut r = Renderer::new(&s.p, 0).unwrap();
    r.next_frame().unwrap();
    assert_eq!(
        r.direct,
        vec![[0.25, 0.125], [0.5, -0.25], [0.03125, 0.0625]]
    );
    assert_eq!(r.meters.len(), 5);
    close(r.meters[3].peak, [0., expected[1] - 0.0625]);
    close(r.meters[4].peak, [0., 0.125 * amp(-6.)]);
    for n in [1, 257, 1024] {
        assert_eq!(frames, device::rehearse(&s.p, RATE, n).unwrap());
    }
}
#[test]
fn a_bus_compressor_detects_the_combined_signal_after_equalization() {
    let Song {
        mut s, voices, bed, ..
    } = pair();
    let db = [2., -3., 4.];
    mix(
        &mut s,
        bed,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    mix(
        &mut s,
        voices,
        Mix {
            eq: db,
            threshold: -12.,
            compression: true,
            ..Default::default()
        },
    );
    let mut eq = Eq::new(RATE);
    eq.set_db(db);
    let mut comp = Compressor::new(RATE);
    comp.set(-12., 3., 10., 140.);
    let sound = render(&s);
    for sample in sound {
        close(sample, comp.apply(eq.apply([0.75, -0.125])));
    }
    assert!(comp.gain_reduction_db() > 6.);
}
#[test]
fn solo_follows_only_the_selected_paths_and_ancestors() {
    let Song {
        mut s,
        lead,
        double,
        voices,
        band,
        bed,
    } = pair();
    let solo = Mix {
        solo: true,
        ..Default::default()
    };
    mix(&mut s, lead, solo);
    close(render(&s)[0], [0.25, 0.125]);
    mix(&mut s, bed, solo);
    close(render(&s)[0], [0.28125, 0.1875]);
    mix(&mut s, lead, Mix::default());
    mix(&mut s, bed, Mix::default());
    mix(&mut s, voices, solo);
    close(render(&s)[0], [0.75, -0.125]);
    mix(
        &mut s,
        band,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    close(render(&s)[0], [0.; 2]);
    mix(&mut s, voices, Mix::default());
    mix(&mut s, band, solo);
    mix(
        &mut s,
        double,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    close(render(&s)[0], [0.25, 0.125]);
    mix(&mut s, lead, Mix { mute: true, ..solo });
    close(render(&s)[0], [0.; 2]);
}
#[test]
fn one_wet_return_includes_track_and_bus_sends_and_a_muted_parent_blocks_both() {
    let Song {
        mut s,
        lead,
        double,
        bed,
        voices,
        band,
    } = pair();
    let group = s
        .apply(Command::Group {
            clips: vec![
                s.p.track(lead).unwrap().clips[0].id,
                s.p.track(double).unwrap().clips[0].id,
            ],
            name: "Stack".into(),
        })
        .unwrap();
    let gid = s.p.clip(group).unwrap().block;
    let child = s.p.tracks_in(gid).unwrap()[0].id;
    mix(
        &mut s,
        bed,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    mix(
        &mut s,
        child,
        Mix {
            send: 0.5,
            ..Default::default()
        },
    );
    mix(
        &mut s,
        voices,
        Mix {
            send: 0.25,
            ..Default::default()
        },
    );
    mix(
        &mut s,
        band,
        Mix {
            send: 0.125,
            ..Default::default()
        },
    );
    let samples = render(&s);
    close(samples[11999], [0.75, -0.125]);
    close(
        samples[12000],
        [
            0.75 + 0.25 * 0.5 + 0.75 * 0.375,
            -0.125 + 0.125 * 0.5 - 0.125 * 0.375,
        ],
    );
    mix(
        &mut s,
        band,
        Mix {
            mute: true,
            send: 1.,
            ..Default::default()
        },
    );
    assert!(render(&s).iter().all(|x| *x == [0.; 2]));
}
#[test]
fn live_bus_mute_and_fader_changes_are_smoothed_in_the_render_worker() {
    let Song {
        mut s, voices, bed, ..
    } = pair();
    mix(
        &mut s,
        bed,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    let mut r = Renderer::new(&s.p, 0).unwrap();
    let x = r.next_frame().unwrap()[0];
    r.set_mix(
        voices,
        Mix {
            mute: true,
            ..Default::default()
        },
    );
    let mut last = x;
    for _ in 0..240 {
        let next = r.next_frame().unwrap()[0];
        assert!(next <= last && last - next < 0.004);
        last = next;
    }
    assert!(last.abs() < 1e-6);
    r.set_mix(
        voices,
        Mix {
            db: -6.,
            ..Default::default()
        },
    );
    r.fill(&mut [[0.; 2]; 250]).unwrap();
    close(
        r.next_frame().unwrap(),
        [0.75 * amp(-6.), -0.125 * amp(-6.)],
    );
}
