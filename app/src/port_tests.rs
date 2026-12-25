//! Simulated endpoint tests. No OS device, stream, chooser or clock.
use super::*;
use std::cell::Cell;

fn port(side: Side, number: u32, name: &str) -> Port {
    Port::fixture(
        side,
        number,
        name,
        if side == Side::Input { 44100 } else { 48000 },
        if side == Side::Input { 4 } else { 2 },
    )
}
fn simulated_pair(input: u32, output: u32) -> Endpoints {
    Pair {
        input: port(Side::Input, input, "Twin USB").chosen(true),
        output: port(Side::Output, output, "Headphones").chosen(true),
    }
    .snapshot()
}

#[test]
fn visually_identical_replacement_still_requires_a_fresh_recording_check() {
    let checked = simulated_pair(41, 7);
    let replacement = simulated_pair(42, 7);
    assert_eq!(checked.input, replacement.input);
    assert_eq!(checked.input_rate, replacement.input_rate);
    assert_eq!(checked.input_channels, replacement.input_channels);
    assert!(checked
        .check_route(&checked, InputRoute::Stereo(1, 0))
        .is_ok());
    assert!(
        checked
            .check_route(&replacement, InputRoute::Stereo(1, 0))
            .is_err(),
        "An identical model must not become the new microphone"
    );
    let elsewhere = simulated_pair(41, 8);
    assert!(
        checked.check_route(&elsewhere, InputRoute::Mix).is_err(),
        "Backing must not jump to another pair of speakers"
    );
}

struct Fake {
    list: Vec<Port>,
    input: Option<u32>,
    output: Option<u32>,
    input_reads: Cell<usize>,
    output_reads: Cell<usize>,
}
impl Fake {
    fn new() -> Self {
        Self {
            list: vec![
                port(Side::Input, 41, "Twin USB"),
                port(Side::Output, 7, "Headphones"),
                port(Side::Input, 42, "Twin USB"),
                port(Side::Output, 8, "Headphones"),
            ],
            input: Some(41),
            output: Some(7),
            input_reads: Cell::new(0),
            output_reads: Cell::new(0),
        }
    }
    fn read(&self, side: Side) {
        let n = match side {
            Side::Input => &self.input_reads,
            Side::Output => &self.output_reads,
        };
        n.set(n.get() + 1);
    }
    fn counts(&self) -> (usize, usize) {
        (self.input_reads.get(), self.output_reads.get())
    }
    fn pin(&self) -> Selection {
        Selection {
            input: Some(self.list[2].clone().chosen(false)),
            output: Some(self.list[3].clone().chosen(false)),
        }
    }
    fn get(&mut self, code: u32) -> &mut Port {
        self.list
            .iter_mut()
            .find(|p| p.key == Identity::Generated(code))
            .unwrap()
    }
}
impl Backend for Fake {
    type Device = u32;
    fn lookup(&self, side: Side, key: Option<&Identity>) -> Result<(Port, u32)> {
        self.read(side);
        let id = match key {
            None => match side {
                Side::Input => self.input,
                Side::Output => self.output,
            }
            .ok_or("Default unavailable")?,
            Some(Identity::Generated(n)) => *n,
            _ => return Err("Unknown".into()),
        };
        let mut found = self
            .list
            .iter()
            .filter(|p| p.side == side && p.key == Identity::Generated(id));
        let p = found.next().ok_or("Missing endpoint")?;
        if found.next().is_some() {
            return Err("Ambiguous identity".into());
        }
        Ok((p.clone(), id))
    }
    fn scan(&self, side: Side) -> Result<Vec<Port>> {
        self.read(side);
        Ok(self
            .list
            .iter()
            .filter(|p| p.side == side)
            .cloned()
            .collect())
    }
}

#[test]
fn monitor_never_looks_up_any_input_even_when_there_is_no_microphone() {
    let mut f = Fake::new();
    let pins = f.pin();
    f.list.retain(|p| p.side == Side::Output);
    f.input = None;
    let menu = Choices::read(&f, Side::Output, pins.output.as_ref()).unwrap();
    assert_eq!(menu.rows.len(), 3); // default plus two numbered pins
    assert_ne!(menu.rows[1].title(), menu.rows[2].title());
    assert_eq!(menu.chosen().unwrap(), pins.output.as_ref().unwrap());
    assert_eq!(connections(&f, None, None).unwrap().output, 7);
    assert_eq!(
        connections(&f, pins.output.as_ref(), None).unwrap().output,
        8
    );
    assert_eq!(f.counts().0, 0);
    assert!(pins.verify_pair(&f).is_err());
}

#[test]
fn the_confirmed_pair_survives_reordering_and_changing_the_system_default() {
    let mut f = Fake::new();
    let pins = f.pin();
    let pair = pins.verify_pair(&f).unwrap();
    let checked = pair.snapshot();
    let route = InputRoute::Stereo(3, 1);
    f.list.reverse();
    f.output = None;
    f.input = None;
    let devices = connections(&f, None, Some((&checked, route))).unwrap();
    assert_eq!(devices.output, 8);
    assert_eq!(devices.input, Some((42, route)));
    assert!(connections(&f, None, Some((&checked, InputRoute::Stereo(4, 0)))).is_err());
    let menu = Choices::read(&f, Side::Input, pins.input.as_ref()).unwrap();
    assert_eq!(menu.rows.len(), 2);
    assert_eq!(menu.chosen().unwrap(), pins.input.as_ref().unwrap());
    assert!(Choices::read(&f, Side::Input, None)
        .unwrap()
        .chosen()
        .is_err());
    assert!(connections(&f, None, None).is_err());
}

#[test]
fn an_unplugged_pin_blocks_use_until_the_user_makes_another_choice() {
    let mut f = Fake::new();
    let pins = f.pin();
    let verified = pins.verify_pair(&f).unwrap().snapshot();
    f.list.retain(|p| p.key != Identity::Generated(42));
    assert!(connections(&f, None, Some((&verified, InputRoute::Mix))).is_err());
    let menu = Choices::read(&f, Side::Input, pins.input.as_ref()).unwrap();
    assert!(menu.chosen().is_err());
    assert!(pins.verify_pair(&f).is_err());
    f.list.retain(|p| p.key != Identity::Generated(8));
    assert!(connections(&f, pins.output.as_ref(), None).is_err());
    assert_eq!(connections(&f, None, None).unwrap().output, 7);
}

#[test]
fn verified_default_is_a_checked_endpoint_not_a_dynamic_redirect() {
    let mut f = Fake::new();
    let pair = Selection::default().verify_pair(&f).unwrap();
    let checked = pair.snapshot();
    let selected = Selection::from(&pair);
    assert_eq!(checked, simulated_pair(41, 7));
    f.input = Some(42);
    assert!(connections(&f, None, Some((&checked, InputRoute::Mix))).is_err());
    assert!(selected.verify_pair(&f).is_err());
    f.input = Some(41);
    f.output = Some(8);
    assert!(connections(&f, selected.output.as_ref(), None).is_err());
    assert!(connections(&f, None, Some((&checked, InputRoute::Mix))).is_err());
    let mut menu = Choices::read(&f, Side::Output, selected.output.as_ref()).unwrap();
    assert!(
        menu.chosen().is_err(),
        "a changed default is not silently selected"
    );
    menu.selected = Some(0);
    assert!(menu.chosen().unwrap().system);
    assert_eq!(
        connections(&f, Some(menu.chosen().unwrap()), None)
            .unwrap()
            .output,
        8
    );
}

#[test]
fn wrong_direction_formats_rates_and_channel_changes_fail_before_a_stream_can_open() {
    let mut f = Fake::new();
    let mut pins = f.pin();
    pins.output = pins.input.clone();
    assert!(connections(&f, pins.output.as_ref(), None).is_err());
    assert!(pins.verify_pair(&f).is_err());
    let checked = f.pin().verify_pair(&f).unwrap().snapshot();
    let old = f.get(42).clone();
    for field in 0..7 {
        let input = f.get(42);
        *input = old.clone();
        match field {
            0 => input.rate = 96000,
            1 => input.channels = 6,
            2 => input.format = SampleFormat::I16,
            3 => input.name = "Other".into(),
            4 => input.side = Side::Output,
            5 => input.rate = 0,
            _ => input.format = SampleFormat::I8,
        }
        assert!(connections(&f, None, Some((&checked, InputRoute::Mix))).is_err());
    }
    for bad in [0, 1, 2, 3] {
        let mut port = port(Side::Output, 7, "Speakers");
        match bad {
            0 => port.rate = 7999,
            1 => port.rate = 192001,
            2 => port.channels = 0,
            _ => port.format = SampleFormat::F64,
        }
        assert!(port.validate().is_err())
    }
}

#[test]
fn a_mismatched_or_missing_proof_never_opens_a_default_device() {
    let f = Fake::new();
    let pair = f.pin().verify_pair(&f).unwrap();
    let mut checked = pair.snapshot();
    checked.input_rate = 48000;
    assert!(connections(&f, None, Some((&checked, InputRoute::Mono(0)))).is_err());
    checked = pair.snapshot();
    checked.binding = None;
    let before = f.counts();
    assert!(connections(&f, None, Some((&checked, InputRoute::Mix))).is_err());
    assert_eq!(before, f.counts());
}
