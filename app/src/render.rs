//! Frame-accurate stereo scheduling. Render on a worker, never on a device callback.
use crate::{
    automation::{Clock, Curve, Motion, Parameter, Reader as LaneReader},
    media::Reader,
    project::*,
};
use looproom_instruments::{preset, Voice, Voicing};
use looproom_mixer::{polarity, Chorus, Compressor, Eq, Fader, Meter, Pan, Stereo};
use std::collections::BTreeMap;
use std::sync::Arc;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Excerpt {
    /// Inclusive start and exclusive end in 48 kHz song frames.
    pub start: u64,
    pub end: u64,
}

impl Excerpt {
    pub(crate) fn length(self, limit: u64, tail: u64) -> Result<u64> {
        if self.start >= self.end || self.end > limit {
            return Err("Set In before Out, within the length of the song.".into());
        }
        if tail > 60 * u64::from(RATE) || self.end.checked_add(tail).is_none() {
            return Err("Choose an effect tail up to one minute.".into());
        }
        Ok(self.end - self.start + tail)
    }
}

pub fn amp(db: f32) -> f32 {
    if db <= -90. {
        0.
    } else {
        10_f32.powf(db / 20.)
    }
}
pub fn db(peak: f32) -> f32 {
    20. * peak.max(0.000001).log10()
}
fn add(dest: &mut Stereo, s: Stereo) {
    dest[0] += s[0];
    dest[1] += s[1]
}
/// Bounded work list of nested strips. Parent indices always precede their
/// children. Taking the highest set bit therefore preserves the original
/// summation order, including when two children wake the same parent.
// Bound preallocated work by the same order of magnitude as expanded
// project validation. Empty track rows count toward this independent limit.
const STRIP_LIMIT: usize = 100_000;
struct Ready {
    top: u64,
    pages: Vec<u64>,
    words: Vec<u64>,
}
impl Ready {
    fn for_count(count: usize) -> Self {
        let words = count.div_ceil(64);
        Self {
            top: 0,
            pages: vec![0; words.div_ceil(64)],
            words: vec![0; words],
        }
    }
    #[inline]
    fn add(&mut self, index: usize) {
        let page = index / 64;
        let block = page / 64;
        self.top |= 1 << block;
        self.pages[block] |= 1 << (page % 64);
        self.words[page] |= 1 << (index % 64);
    }
    #[inline]
    fn pop(&mut self) -> Option<usize> {
        if self.top == 0 {
            return None;
        }
        let block = 63 - self.top.leading_zeros() as usize;
        let pages = &mut self.pages[block];
        let high = 63 - pages.leading_zeros() as usize;
        let page = block * 64 + high;
        let word = &mut self.words[page];
        let at = 63 - word.leading_zeros() as usize;
        *word &= !(1 << at);
        if *word == 0 {
            *pages &= !(1 << high);
            if *pages == 0 {
                self.top &= !(1 << block)
            }
        }
        Some(page * 64 + at)
    }
}
struct Channel {
    through: u64,
    id: Id,
    parent: Option<usize>,
    value: Mix,
    volume: Option<Box<LaneReader>>,
    balance: Option<Box<LaneReader>>,
    send: Option<Box<LaneReader>>,
    pan_frame: u64,
    position: f32,
    pan: Pan,
    eq: Eq,
    comp: Compressor,
    chorus: Option<Box<Chorus>>,
    fade: Fader,
    meter: usize,
    gated: bool,
    muted_by_parent: bool,
    solo_inside: bool,
    input: Stereo,
    #[cfg(test)]
    ticks: u64,
}
impl Channel {
    fn new(t: &Track, parent: Option<usize>, origin: u64) -> Self {
        Self::strip(t.id, t.mix, parent, &t.volume, &t.motion, origin)
    }
    fn strip(
        id: Id,
        value: Mix,
        parent: Option<usize>,
        volume: &Curve,
        motion: &Motion,
        origin: u64,
    ) -> Self {
        let mut ch = Self {
            through: 0,
            id,
            parent,
            value,
            volume: LaneReader::new(volume, Parameter::Volume, origin),
            balance: LaneReader::new(&motion.pan, Parameter::Pan, origin),
            send: LaneReader::new(&motion.delay, Parameter::Delay, origin),
            pan_frame: u64::MAX,
            position: 0.,
            pan: Pan::new(0.),
            eq: Eq::new(RATE),
            comp: Compressor::new(RATE),
            chorus: None,
            fade: Fader::default(),
            meter: 0,
            gated: false,
            muted_by_parent: false,
            solo_inside: false,
            input: [0.; 2],
            #[cfg(test)]
            ticks: 0,
        };
        ch.configure(value, false);
        ch
    }
    fn configure(&mut self, m: Mix, live: bool) {
        let fx = m.chorus;
        let wet = if fx.on { fx.wet } else { 0. };
        if let Some(line) = &mut self.chorus {
            line.set(fx.rate_hz, fx.depth_ms, wet);
        } else if wet > 0. {
            // Only active inserts need a tape. Configuration runs on the
            // render worker. Keep the hardware callback free of DSP work.
            let mut line = Box::new(Chorus::new(
                RATE,
                fx.rate_hz,
                fx.depth_ms,
                if live { 0. } else { wet },
            ));
            if live {
                line.advance_silent(self.through);
                line.set(fx.rate_hz, fx.depth_ms, wet);
            }
            self.chorus = Some(line);
        }
        if self.value.eq_bypass != m.eq_bypass || (m.eq == [0.; 3] && self.value.eq != m.eq) {
            self.eq = Eq::new(RATE);
        }
        if self.value.compression != m.compression {
            self.comp = Compressor::new(RATE);
        }
        self.value = m;
        self.pan_frame = u64::MAX;
        self.position = m.pan;
        self.pan = Pan::new(m.pan);
        self.eq.set_db(m.eq);
        self.comp.set(m.threshold, 3., 10., 140.);
        self.comp.set_bypass(!m.compression);
    }
    /// Resolve the position before mixing a source or child strip, once
    /// per active frame even when several voices feed the same channel.
    fn prepare_pan(&mut self, frame: u64, clock: &Clock) {
        let Some(lane) = self.balance.as_deref_mut() else {
            return;
        };
        if self.pan_frame != frame {
            self.pan_frame = frame;
            let next = lane.sample(frame, clock);
            if self.position != next {
                self.position = next;
                self.pan = Pan::new(next);
            }
        }
    }
    fn advance_strip(&mut self, clock: u64) {
        let skipped = clock - self.through;
        self.fade.advance_silent(skipped);
        if let Some(line) = &mut self.chorus {
            line.advance_silent(skipped);
        }
        self.through = clock;
    }
    fn ringing(&self) -> bool {
        (!self.value.eq_bypass && self.value.eq != [0.; 3] && self.eq.has_tail())
            || (self.value.compression && self.comp.recovering())
            || self.chorus.as_ref().is_some_and(|line| line.ringing())
    }
    fn process(&mut self) -> Stereo {
        #[cfg(test)]
        {
            self.ticks += 1;
        }
        let old = std::mem::replace(&mut self.input, [0.; 2]);
        let mut x = polarity(old, self.value.polarity);
        if self.value.compression && self.value.compress_first {
            x = self.comp.apply(x)
        }
        if !self.value.eq_bypass && self.value.eq != [0.; 3] {
            x = self.eq.apply(x)
        }
        if self.value.compression && !self.value.compress_first {
            x = self.comp.apply(x)
        }
        if let Some(line) = &mut self.chorus {
            x = line.apply(x);
        }
        self.fade.apply(x)
    }
}
#[derive(Clone)]
enum Sound {
    Synth(Voice),
    Sample(Box<crate::instrument::Voice>),
    Classic(crate::song::ClassicVoice),
    Elastic(Box<crate::elastic::Playback>),
    Audio {
        reader: Reader,
        processor: crate::channels::Processor,
        from: f64,
        until: u64,
        step: f64,
    },
}
#[derive(Clone, Copy)]
struct Envelope {
    start: u64,
    end: u64,
    i: u32,
    o: u32,
    gain: f32,
    pan: f32,
}
// Keep the audible envelope and its arrangement preview on one frame scale.
#[inline]
pub(crate) fn fade(mut g: f32, frame: u64, start: u64, end: u64, i: u32, o: u32) -> f32 {
    if i > 0 {
        g *= ((frame.saturating_sub(start)) as f32 / i as f32).min(1.);
    }
    if o > 0 {
        g *= (end.saturating_sub(frame + 1) as f32 / o as f32).min(1.);
    }
    g
}
impl Envelope {
    fn apply(&self, frame: u64, s: Stereo) -> Stereo {
        let g = fade(self.gain, frame, self.start, self.end, self.i, self.o);
        let v = [s[0] * g, s[1] * g];
        if self.pan != 0. {
            Pan::new(self.pan).stereo(v)
        } else {
            v
        }
    }
}
#[derive(Clone)]
struct Event {
    channel: usize,
    start: u64,
    off: u64,
    until: u64,
    sound: Sound,
    touch: Option<crate::playing::Shape>,
    env: Arc<[Envelope]>,
    // Mono sources use equal-power positioning. The stereo bus is invariant
    // when another clip changes format, mute or pan.
    mono_pan: Option<(f32, f32, Stereo)>,
}
impl Event {
    fn frame(&mut self, frame: u64, strip: &Channel) -> Result<Stereo> {
        let age = frame - self.start;
        let mut out = match &mut self.sound {
            Sound::Synth(v) => {
                if frame == self.off {
                    v.release()
                }
                let x = v.next_frame();
                if v.finished() {
                    self.until = frame + 1
                }
                x
            }
            Sound::Sample(v) => v.frame(age, self.off - self.start)?,
            Sound::Classic(v) => [v.sample(age as usize); 2],
            Sound::Elastic(v) => v.frame(age)?,
            Sound::Audio {
                reader,
                processor,
                from,
                until,
                step,
            } => processor.read(reader, *from + age as f64 * *step, *until)?,
        };
        if let Some(touch) = &mut self.touch {
            out = touch.frame(out);
        }
        for e in self.env.iter().rev() {
            out = e.apply(frame, out)
        }
        if let Some((clip, previous, gains)) = &mut self.mono_pan {
            if *previous != strip.position {
                *previous = strip.position;
                *gains = if *clip == 0. {
                    strip.pan.mono(1.)
                } else {
                    Pan::new(*clip + *previous).mono(1.)
                };
            }
            Ok([out[0] * gains[0], out[1] * gains[1]])
        } else {
            Ok(strip.pan.stereo(out))
        }
    }
}
/// Only playback position and live voices rewind. The mixer, fader ramps,
/// meters and delay line stay live across the downbeat.
pub(crate) struct LoopOrigin {
    pub(crate) at: u64,
    next: usize,
    voices: Vec<Event>,
}
// Root song strips have a fixed processing order. Input tracks keep the
// existing summation order. Child buses run before the buses they feed.
// Group channels are still scheduled sparsely and keep local solo scope.
struct Outputs {
    order: Vec<usize>,
    to: Vec<Option<usize>>,
    audible: Vec<bool>,
}
impl Outputs {
    fn compile(p: &Project) -> Self {
        let n = p.tracks.len();
        let buses: BTreeMap<_, _> = p
            .buses()
            .iter()
            .enumerate()
            .map(|(i, b)| (b.id, n + i))
            .collect();
        let to: Vec<_> = p
            .tracks
            .iter()
            .map(|t| t.id)
            .chain(p.buses().iter().map(|b| b.id))
            .map(|id| p.output(id).map(|bus| buses[&bus]))
            .collect();
        let mut order: Vec<_> = (0..n).rev().chain(n..to.len()).collect();
        // Project validation checked all endpoints and rejected cycles.
        order[n..].sort_by_cached_key(|&i| {
            let depth = std::iter::successors(to[i], |&parent| to[parent]).count();
            std::cmp::Reverse(depth)
        });
        Self {
            audible: vec![true; to.len()],
            order,
            to,
        }
    }
    fn solos(&mut self, channels: &[Channel]) {
        let any = channels[..self.to.len()].iter().any(|c| c.value.solo);
        if !any {
            self.audible.fill(true);
            return;
        }
        // Solo includes descendants of the chosen buses. Then open just
        // the paths to the master, without admitting unrelated siblings.
        for &i in self.order.iter().rev() {
            self.audible[i] = channels[i].value.solo || self.to[i].is_some_and(|j| self.audible[j]);
        }
        for &i in &self.order {
            if self.audible[i] {
                if let Some(j) = self.to[i] {
                    self.audible[j] = true;
                }
            }
        }
    }
}
pub struct Renderer {
    outputs: Outputs,
    // This counter advances while looping. A playhead rewind must not
    // reverse gain smoothing or clear the shared effects.
    clock: u64,
    musical_time: crate::automation::Clock,
    ready: Ready,
    tailing: Vec<usize>,
    pub end: u64,
    pub cursor: u64,
    /// Post-fader track taps, before any song bus.
    pub direct: Vec<Stereo>,
    /// Post-fader bus taps in project order. Only destinations feeding
    /// the master should be summed when reconstructing a mix.
    pub bus_out: Vec<Stereo>,
    pub wet: Stereo,
    pub meters: Vec<Meter>,
    pub(crate) meter_ids: Vec<Id>,
    meter_frame: Vec<Stereo>,
    pub master_meter: Meter,
    channels: Vec<Channel>,
    events: Vec<Event>,
    next: usize,
    active: Vec<Event>,
    effects: crate::effects::Rack,
    pub(crate) tail: u64,
    master: Fader,
    return_gain: Fader,
    legacy_bar: Option<u64>,
}
impl Renderer {
    pub fn new(p: &Project, tail: u64) -> Result<Self> {
        Self::build(p, tail, false, None)
    }
    /// Keep the original timeline and process pre-roll in the worker. Trimming
    /// the source clips would shift fades, delay history and note phases.
    pub(crate) fn excerpt(p: &Project, span: Excerpt, tail: u64) -> Result<Self> {
        let mut r = Self::new(p, 0)?;
        span.length(r.end, tail)?;
        r.end = span.end + tail;
        r.events
            .truncate(r.events.partition_point(|e| e.start < span.end));
        if tail > 0 {
            for e in &mut r.events {
                match &e.sound {
                    Sound::Synth(_) if e.until == e.off && span.end <= e.off => {
                        // The next note is outside this export. Let the last
                        // included voice release even at an exact legato join.
                        e.off = span.end;
                        e.until = span.end + tail;
                    }
                    Sound::Synth(_) | Sound::Sample(_) => e.off = e.off.min(span.end),
                    Sound::Classic(_) | Sound::Elastic(_) | Sound::Audio { .. } => {
                        e.until = e.until.min(span.end)
                    }
                }
            }
        }
        Ok(r)
    }
    /// Isolated block renders start at the item's audible boundary without song-length pre-roll.
    pub fn isolated(p: &Project, tail: u64) -> Result<Self> {
        Self::build(p, tail, true, None)
    }
    /// Silence only the selected song event at the punch boundary. Building
    /// a new placement or shortening its span would move the original fades.
    pub(crate) fn guide(p: &Project, main: Option<Id>, at: u64) -> Result<Self> {
        Self::build(p, 0, true, main.map(|id| (id, at)))
    }
    fn build(p: &Project, tail: u64, isolated: bool, cut: Option<(Id, u64)>) -> Result<Self> {
        p.validate()?;
        let classic = p.legacy;
        let mut plan = Plan {
            p,
            cut,
            channels: vec![],
            events: vec![],
            first: u64::MAX,
            end: 0,
        };
        for t in &p.tracks {
            plan.channels.push(Channel::new(t, None, 0));
        }
        for bus in p.buses() {
            plan.channels.push(Channel::strip(
                bus.id,
                bus.mix,
                None,
                &bus.volume,
                &bus.motion,
                0,
            ));
        }
        let outputs = Outputs::compile(p);
        for (index, t) in p.tracks.iter().enumerate() {
            for c in &t.clips {
                // Even muted groups reserve the time of their earliest locked
                // child. Muting must not shorten or shift an isolated file.
                plan.first = c.locks.values().copied().fold(plan.first, u64::min);
                plan.clip(index, c, c.at, &c.locks, "", &[])?;
            }
        }
        plan.events.sort_by_key(|e| e.start);
        let count = p.tracks.len();
        let mut meter_ids = Vec::new();
        let mut slots = BTreeMap::new();
        for ch in &mut plan.channels {
            ch.meter = *slots.entry(ch.id).or_insert_with(|| {
                meter_ids.push(ch.id);
                meter_ids.len() - 1
            });
        }
        let start = if isolated {
            plan.first.min(plan.end)
        } else {
            0
        };
        let mut r = Self {
            clock: start,
            musical_time: crate::automation::Clock::new(p),
            ready: Ready::for_count(plan.channels.len()),
            tailing: Vec::with_capacity(plan.channels.len() - outputs.to.len()),
            outputs,
            bus_out: vec![[0.; 2]; p.buses().len()],
            end: plan.end.saturating_add(tail),
            cursor: start,
            direct: vec![[0.; 2]; count],
            wet: [0.; 2],
            meters: (0..meter_ids.len()).map(|_| Meter::default()).collect(),
            meter_frame: vec![[0.; 2]; meter_ids.len()],
            meter_ids,
            master_meter: Meter::default(),
            channels: plan.channels,
            events: plan.events,
            next: 0,
            active: Vec::with_capacity(256),
            effects: crate::effects::Rack::new(p.effects),
            tail,
            master: Fader::default(),
            return_gain: Fader::default(),
            legacy_bar: classic.then(|| p.frame(BAR)),
        };
        r.route(0);
        r.set_master(p.master_db, p.return_db, 0);
        Ok(r)
    }
    fn route(&mut self, ramp: u32) {
        self.outputs.solos(&self.channels);
        for c in &mut self.channels {
            c.solo_inside = false;
        }
        let count = self.outputs.to.len();
        for i in count..self.channels.len() {
            if self.channels[i].value.solo {
                if let Some(group) = self.channels[i].parent {
                    self.channels[group].solo_inside = true;
                }
            }
        }
        // Calculate inherited send mutes from the destination towards
        // the sources. Pre-bus track taps retain their own fader levels.
        let top = self.outputs.order.iter().rev().copied();
        for i in top.chain(count..self.channels.len()) {
            let parent = if i < count {
                self.outputs.to[i]
            } else {
                self.channels[i].parent
            };
            let parent_muted =
                parent.is_some_and(|x| self.channels[x].gated || self.channels[x].muted_by_parent);
            let audible = if i < count {
                self.outputs.audible[i]
            } else {
                self.channels[i].value.solo || !parent.is_some_and(|x| self.channels[x].solo_inside)
            };
            let c = &mut self.channels[i];
            c.advance_strip(self.clock);
            if c.parent.is_some() && c.ringing() {
                self.ready.add(i);
            }
            c.muted_by_parent = parent_muted;
            c.gated = c.value.mute || !audible;
            c.fade.set_db(
                if c.gated || c.value.db <= -90. {
                    f32::NEG_INFINITY
                } else {
                    c.value.db
                },
                ramp,
            )
        }
    }
    pub fn set_mix(&mut self, id: Id, val: Mix) {
        for ch in &mut self.channels {
            if ch.id == id {
                // Finish the idle portion at the old rate before applying
                // this change. An unrelated fader edit leaves the sweep intact.
                ch.advance_strip(self.clock);
                ch.configure(val, true)
            }
        }
        self.route(240);
    }
    pub(crate) fn set_effects(&mut self, s: crate::effects::Settings) {
        self.effects.configure(s)
    }
    pub fn set_master(&mut self, main: f32, ret: f32, ramp: u32) {
        self.master.set_db(
            if main <= -90. {
                f32::NEG_INFINITY
            } else {
                main
            },
            ramp,
        );
        self.return_gain
            .set_db(if ret <= -90. { f32::NEG_INFINITY } else { ret }, ramp);
    }
    pub fn next_frame(&mut self) -> Result<Stereo> {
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
        for i in self.tailing.drain(..) {
            self.ready.add(i);
        }
        let root_count = self.outputs.to.len();
        for e in &mut self.active {
            if e.channel >= root_count {
                self.ready.add(e.channel)
            }
            let channel = &mut self.channels[e.channel];
            channel.prepare_pan(frame, &self.musical_time);
            let v = e.frame(frame, channel)?;
            add(&mut channel.input, v);
        }
        let mut sends = [0.; 2];
        let mut room = [0.; 2];
        let mut sum = [0.; 2];
        // Every root still produces a stem sample, including silent roots.
        // The mixer and meter path is unchanged for each scheduled strip.
        let mut roots = self.outputs.order.iter().copied();
        while let Some(i) = self.ready.pop().or_else(|| roots.next()) {
            let ch = &mut self.channels[i];
            if ch.through != self.clock {
                ch.advance_strip(self.clock);
            }
            ch.through = self.clock + 1;
            let mut signal = ch.process();
            if let Some(reader) = &mut ch.volume {
                let gain = reader.sample(frame, &self.musical_time);
                signal = signal.map(|x| x * gain);
            }
            if ch.parent.is_some() && ch.ringing() {
                self.tailing.push(i)
            }
            let amount = ch
                .send
                .as_mut()
                .map_or(ch.value.send, |lane| lane.sample(frame, &self.musical_time));
            if amount > 0. && !ch.muted_by_parent {
                add(&mut sends, signal.map(|x| x * amount));
            }
            if ch.value.reverb > 0. && !ch.muted_by_parent {
                add(&mut room, signal.map(|x| x * ch.value.reverb));
            }
            add(&mut self.meter_frame[ch.meter], signal);
            let output = if let Some(group) = ch.parent {
                Some(group)
            } else {
                if i < self.direct.len() {
                    self.direct[i] = signal;
                } else {
                    self.bus_out[i - self.direct.len()] = signal;
                }
                self.outputs.to[i]
            };
            if let Some(parent) = output {
                if parent >= root_count {
                    self.ready.add(parent)
                }
                let target = &mut self.channels[parent];
                target.prepare_pan(frame, &self.musical_time);
                let balanced = target.pan.stereo(signal);
                add(&mut target.input, balanced);
            } else {
                add(&mut sum, signal)
            }
        }
        self.clock += 1;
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
        self.master_meter.push(out);
        Ok(out)
    }
    pub fn fill(&mut self, out: &mut [Stereo]) -> Result<()> {
        for sample in out {
            *sample = self.next_frame()?;
        }
        Ok(())
    }
    pub(crate) fn loop_origin(&self) -> LoopOrigin {
        LoopOrigin {
            at: self.cursor,
            next: self.next,
            voices: self.active.clone(),
        }
    }
    pub(crate) fn rewind(&mut self, origin: &LoopOrigin) {
        self.cursor = origin.at;
        self.next = origin.next;
        self.active.clone_from(&origin.voices);
    }
    pub fn seek_forward(&mut self, to: u64) -> Result<()> {
        while self.cursor < to.min(self.end) {
            self.next_frame()?;
        }
        Ok(())
    }
}
struct Plan<'a> {
    p: &'a Project,
    cut: Option<(Id, u64)>,
    channels: Vec<Channel>,
    events: Vec<Event>,
    first: u64,
    end: u64,
}
impl Plan<'_> {
    fn clip(
        &mut self,
        channel: usize,
        c: &Placement,
        at: u64,
        locks: &BTreeMap<String, u64>,
        path: &str,
        parents: &[Envelope],
    ) -> Result<()> {
        let p = self.p;
        let b = &p.blocks[&c.block];
        let start = locks.get(path).copied().unwrap_or_else(|| p.frame(at));
        let length = c.span.unwrap_or_else(|| {
            b.audio_frames(p)
                .unwrap_or(b.length)
                .saturating_sub(c.offset)
        });
        let end = p.end_frame(c, at, locks, path);
        self.first = self.first.min(start);
        self.end = self.end.max(end);
        if c.mute {
            return Ok(());
        }
        let mono = !p.legacy
            && match &b.kind {
                Kind::Audio {
                    source, channels, ..
                } => channels.output_mono(p.media[source].channels),
                Kind::Notes { preset: id, .. } => p.sampled.get(id).map_or_else(
                    || !preset(id).is_some_and(|s| s.stereo()),
                    |map| map.mono(p),
                ),
                Kind::Group { .. } => false,
            };
        let mono_pan = mono.then_some((c.pan, f32::NAN, [0.; 2]));
        let mut env = parents.to_vec();
        if c.gain != 0. || c.pan != 0. || c.fade_in > 0 || c.fade_out > 0 {
            env.push(Envelope {
                start,
                end,
                i: c.fade_in,
                o: c.fade_out,
                gain: amp(c.gain),
                pan: if mono { 0. } else { c.pan },
            });
        }
        let env: Arc<[Envelope]> = env.into();
        match &b.kind {
            Kind::Group { tracks } => {
                if c.offset != 0 || c.span.is_some() {
                    return Err("Use the group editor to change its arrangement length".into());
                }
                for track in tracks {
                    if self.channels.len() >= STRIP_LIMIT {
                        return Err("Too many routing strips in the expanded arrangement".into());
                    }
                    let child_id = self.channels.len();
                    self.channels.push(Channel::new(track, Some(channel), at));
                    for child in &track.clips {
                        self.clip(
                            child_id,
                            child,
                            at + child.at,
                            locks,
                            &format!("{path}/{}", child.id),
                            &env,
                        )?;
                    }
                }
            }
            Kind::Audio {
                source,
                from,
                to,
                speed,
                channels,
                elastic,
                reduction,
            } => {
                let key = reduction.as_ref().map_or(source, |x| &x.output);
                let a = &p.media[key];
                let sound = if let Some(map) = elastic {
                    Sound::Elastic(Box::new(crate::elastic::Playback::new(
                        a,
                        channels,
                        map.clone(),
                        *from..*to,
                        *speed,
                        c.offset,
                    )?))
                } else {
                    let step = a.rate as f64 / RATE as f64 * (*speed as f64);
                    Sound::Audio {
                        reader: a.reader()?,
                        processor: channels.processor(a)?,
                        from: *from as f64 + c.offset as f64 * step,
                        until: *to,
                        step,
                    }
                };
                self.events.push(Event {
                    channel,
                    start,
                    off: end,
                    until: self
                        .cut
                        .filter(|(id, _)| *id == c.id && path.is_empty())
                        .map_or(end, |(_, at)| at.min(end)),
                    sound,
                    touch: None,
                    mono_pan,
                    env,
                })
            }
            Kind::Notes {
                preset: id,
                notes,
                strum_ms,
                playing,
                ..
            } => {
                let instrument = preset(id);
                let sampled = p.sampled.get(id);
                let timing = crate::instrument::offsets(notes, *strum_ms);
                let first_note = self.events.len();
                for n in notes {
                    let on = n.at.max(c.offset);
                    let off = (n.at + n.len).min(c.offset + length);
                    if off <= on {
                        continue;
                    }
                    let pos = p.frame(at + on - c.offset);
                    let release = p.frame(at + off - c.offset);
                    let delay = if n.at == on {
                        timing.get(&(on, n.key)).copied().unwrap_or(0)
                    } else {
                        0
                    };
                    let pos = pos + delay.min((release - pos) / 2);
                    let touch = c.playing.over(n.playing).over(*playing);
                    let cents = touch.cents.unwrap_or_default();
                    let (sound, until) = if let Some(map) = sampled {
                        let voice = crate::instrument::Voice::new(map, p, n, cents)?;
                        let until = pos + voice.duration(release - pos);
                        (Sound::Sample(Box::new(voice)), until)
                    } else if let Some(inst) = instrument {
                        let voice = Voice::voiced(
                            inst,
                            n.key,
                            n.velocity,
                            RATE,
                            (pos as u32)
                                .wrapping_add(n.key as u32 * 197)
                                .wrapping_add(1),
                            Voicing {
                                cents,
                                octave_ring: touch.octave_ring.unwrap_or_default(),
                                drum_body: touch.drum_body.unwrap_or_default(),
                                string_contact: touch.string_contact.unwrap_or_default(),
                            },
                        )
                        .ok_or("Unable to start voice")?;
                        (Sound::Synth(voice), release + RATE as u64 * 4)
                    } else {
                        let kind = match id.as_str() {
                            "classic-lead" => 0,
                            "classic-bass" => 1,
                            "classic-keys" => 2,
                            "classic-pluck" => 3,
                            "classic-kit" => 4,
                            _ => return Err("Unsupported sound".into()),
                        };
                        let stop = if kind == 4 {
                            end.min(pos + RATE as u64 / 2)
                        } else {
                            release
                        };
                        (
                            Sound::Classic(
                                (if kind == 4 {
                                    crate::song::ClassicVoice::drum(RATE, n.key, n.velocity)
                                } else {
                                    crate::song::ClassicVoice::pitched(
                                        RATE,
                                        n.key,
                                        kind,
                                        n.velocity,
                                        (stop - pos).min(RATE as u64 * 8) as usize,
                                    )
                                })
                                .tuned(cents),
                            ),
                            stop,
                        )
                    };
                    if self.events.len() >= 500_000 {
                        return Err("Too many simultaneous arrangement events".into());
                    }
                    self.events.push(Event {
                        channel,
                        start: pos,
                        off: release,
                        until,
                        sound,
                        touch: crate::playing::Shape::new(touch),
                        mono_pan,
                        env: env.clone(),
                    })
                }
                if instrument.is_some_and(|s| s.legato()) {
                    join_solo_notes(&mut self.events[first_note..]);
                }
            }
        }
        Ok(())
    }
}

/// Only a single held line may glide. Work from played frame times within
/// this placement, independent of drawing order, duplicate IDs and tempo.
fn join_solo_notes(events: &mut [Event]) {
    events.sort_by_key(|e| e.start);
    let mut earlier_end = 0;
    for i in 1..events.len() {
        let (before, after) = events.split_at_mut(i);
        let a = &mut before[i - 1];
        let (b, rest) = after.split_first_mut().unwrap();
        let solo = earlier_end <= a.start
            && a.off == b.start
            && rest.first().is_none_or(|c| b.off <= c.start);
        earlier_end = earlier_end.max(a.off);
        if solo {
            if let (Sound::Synth(previous), Sound::Synth(next)) = (&a.sound, &mut b.sound) {
                if next.join(previous, a.off - a.start, b.off - b.start) {
                    a.until = a.off;
                    crate::playing::Shape::join(
                        &mut b.touch,
                        a.touch.as_ref(),
                        a.off - a.start,
                        b.off - b.start,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "schedule_checks.rs"]
mod schedule_checks;
