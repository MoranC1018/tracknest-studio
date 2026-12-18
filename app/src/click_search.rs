//! Conservative impulse search. Report a possible short fault, never
//! modify samples on the strength of the detector alone.
use super::*;

pub struct ClickSearch(Plan);
pub struct Candidate {
    project: Id,
    rev: u64,
    block: Id,
    side: usize,
    range: Range<u64>,
}
impl Candidate {
    pub fn selection(&self, s: &Session) -> Result<(Id, usize, Range<u64>)> {
        if self.project != s.p.id || self.rev != s.rev {
            return Err("The song changed during the search. Check this range again.".into());
        }
        Ok((self.block, self.side, self.range.clone()))
    }
}

struct Span {
    wave: Vec<f64>,
    power: Vec<f64>,
}
impl Span {
    fn empty() -> Self {
        Self {
            wave: Vec::new(),
            power: Vec::new(),
        }
    }
    fn reset(&mut self) {
        self.wave.clear();
        self.power.clear();
    }
    fn push(&mut self, value: f32) {
        let x = f64::from(value);
        let diff = x - self.wave.last().copied().unwrap_or(x);
        self.wave.push(x);
        self.power
            .push(self.power.last().copied().unwrap_or(0.) + diff * diff);
    }
    /// A candidate must have two abrupt edges, comparatively quiet
    /// neighbors and a return close to the adjacent waveform. This rules
    /// out many level steps and musical attack transients.
    fn width(&self, i: usize, context: usize, window: usize) -> Option<usize> {
        let s = &self.wave;
        let enter = (s[i] - s[i - 1]).abs();
        const FLOOR: f64 = 0.035;
        if enter < FLOOR {
            return None;
        }
        let count = (context - 1) as f64;
        let left = (self.power[i - 1] - self.power[i - context]) / count;
        if enter * enter <= 64. * left {
            return None;
        }
        for w in 1..=window {
            let j = i + w;
            let exit = (s[j] - s[j - 1]).abs();
            if exit < FLOOR || exit < enter * 0.2 || enter < exit * 0.2 {
                continue;
            }
            let edge = enter.min(exit);
            let right = (self.power[j + context - 1] - self.power[j]) / count;
            if 64. * right.max(left) >= edge * edge {
                continue;
            }
            // A much louder central pair can otherwise pass the RMS test
            // even if the selection cuts through a multi-sample impulse.
            let isolated = |x: &[f64]| x.windows(2).all(|p| (p[1] - p[0]).abs() < edge * 0.25);
            if !isolated(&s[i - 4..i]) || !isolated(&s[j..j + 4]) {
                continue;
            }
            let movement = (s[j] - s[i - 1]).abs();
            let expected = 2.5 * left.max(right).sqrt() * (w + 1) as f64;
            if movement <= (expected + 0.012).min(edge * 0.65) {
                return Some(w);
            }
        }
        None
    }
}
impl ClickSearch {
    pub fn new(s: &Session, id: Id, side: Option<usize>, r: Range<u64>) -> Result<Self> {
        Plan::selection(s, id, side, r, Action::HealClick).map(Self)
    }
    pub fn run(self, cancel: &AtomicBool) -> Result<Option<Candidate>> {
        self.resume(cancel, false)
    }
    pub(crate) fn resume(
        self,
        cancel: &AtomicBool,
        skip_first_left: bool,
    ) -> Result<Option<Candidate>> {
        const PAGE: u64 = 16384;
        check_cancel(cancel)?;
        let p = self.0;
        let route = p.block.route().ok_or("Choose a recording")?;
        let mut reader = p.asset.reader()?;
        let margin = u64::from(p.asset.rate) / 1000;
        let limit = margin * 3 / 4;
        let end = p.range.end.min(p.asset.frames.saturating_sub(margin));
        let mut cursor = p.range.start.max(margin);
        let mut pair = [Span::empty(), Span::empty()];
        while cursor < end {
            check_cancel(cancel)?;
            let next = (cursor + PAGE).min(end);
            let first = cursor - margin;
            let last = (next + margin + limit).min(p.asset.frames);
            for x in &mut pair {
                x.reset();
            }
            for i in first..last {
                if i % 4096 == 0 {
                    check_cancel(cancel)?;
                }
                let value = route.repaired_sample(&mut reader, i)?;
                for side in 0..2 {
                    if p.lanes[side] {
                        if !value[side].is_finite() {
                            return Err("Restore this input before searching.".into());
                        }
                        pair[side].push(value[side])
                    }
                }
            }
            for t in cursor..next {
                let length = limit.min(end - t);
                for (side, samples) in pair.iter().enumerate() {
                    if !p.lanes[side] || (skip_first_left && t == p.range.start && side == 0) {
                        continue;
                    }
                    if let Some(width) =
                        samples.width((t - first) as usize, margin as usize, length as usize)
                    {
                        check_cancel(cancel)?;
                        return Ok(Some(Candidate {
                            project: p.project,
                            rev: p.rev,
                            block: p.block.id,
                            side,
                            range: t..t + width as u64,
                        }));
                    }
                }
            }
            cursor = next;
        }
        check_cancel(cancel)?;
        Ok(None)
    }
}
