use tracknest::{check::Rig, project::*, studio::Page};

#[test]
fn first_selection_never_moves_the_list_or_activates_an_action() {
    for (w, h) in [(980., 640.), (1400., 840.)] {
        let mut r = Rig::new(w, h);
        let mut rows = vec![];
        for name in ["Lead", "Harmony"] {
            let id = r
                .app
                .session
                .p
                .add_audio(name, Asset::pcm(vec![[0.25, -0.5]; 4800], RATE, 2).unwrap())
                .unwrap();
            rows.push((id, format!("bin-{id}")));
        }
        r.frame(vec![]);
        r.frame(vec![]);
        rows.sort_by(|a, b| {
            r.hit(&a.1)
                .unwrap()
                .top()
                .total_cmp(&r.hit(&b.1).unwrap().top())
        });
        let [(top, first), (bottom, second)] = rows.as_slice() else {
            unreachable!()
        };
        let before = [r.hit(first).unwrap(), r.hit(second).unwrap()];
        assert_eq!(r.app.focus(), 0);
        r.press(first).unwrap();
        r.frame(vec![]);
        assert_eq!(r.app.focus(), *top);
        assert_eq!(before, [r.hit(first).unwrap(), r.hit(second).unwrap()]);
        assert_eq!(r.app.page, Page::Arrange);
        r.double(second).unwrap();
        r.await_job().unwrap();
        assert_eq!(r.app.focus(), *bottom);
        assert_eq!(r.app.page, Page::Create);
        assert!(r.app.session.p.tracks.is_empty());
        assert!(!r.app.active());
    }
}
