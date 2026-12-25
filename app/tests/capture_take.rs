use tracknest::{capture::*, fixture};
#[test]
fn gated_synthetic_capture_to_30_notes() {
    let buf = Capture::new(48000, 4, 8).unwrap();
    buf.push(&[0.9f32; 8], 2);
    assert_eq!(buf.position(), 0);
    buf.arm();
    buf.push(&[0.9f32; 8], 2);
    buf.push(&[0.4f32, 0.2, 0.6, 0.4], 2);
    assert_eq!(
        buf.finish().unwrap().mono_region(0, 2).unwrap(),
        vec![0.3, 0.5]
    );
    let p = fixture::ode().unwrap();
    let b = p.blocks.values().find(|b| b.name == "Joy melody").unwrap();
    let notes = b.notes_ref();
    let expected = [
        64, 64, 65, 67, 67, 65, 64, 62, 60, 60, 62, 64, 64, 62, 62, 64, 64, 65, 67, 67, 65, 64, 62,
        60, 60, 62, 64, 62, 60, 60,
    ];
    assert_eq!(notes.iter().map(|n| n.key).collect::<Vec<_>>(), expected);
    assert!(notes.iter().all(|n| n.performance.is_some()));
    assert_eq!(notes[15].at, 15360);
    assert!(p.media.contains_key(b.source().unwrap()));
    assert_eq!(p.media[b.source().unwrap()].frames, 864000);
    assert_eq!(p.tempos.len(), 2);
}
