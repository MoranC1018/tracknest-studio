//! Native source coordinates. No device frames, beats or resampling here.
use super::*;
use eframe::egui::{pos2, Color32, Painter, Stroke as Line};

const BINS: u64 = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Window {
    pub start: u64,
    pub end: u64,
}
impl Window {
    pub fn width(self) -> u64 {
        self.end - self.start
    }
    pub fn all(total: u64) -> Self {
        Self {
            start: 0,
            end: total,
        }
    }
    pub fn at(total: u64, center: u64, length: u64) -> Self {
        let len = length.clamp(1, total);
        let start = center.saturating_sub(len / 2).min(total - len);
        Self {
            start,
            end: start + len,
        }
    }
    pub fn pan(self, total: u64, start: u64) -> Self {
        let start = start.min(total - self.width());
        Self {
            start,
            end: start + self.width(),
        }
    }
    pub fn center(self) -> u64 {
        self.start + self.width() / 2
    }
    pub fn x(self, r: Rect, frame: u64) -> f32 {
        let local = frame.clamp(self.start, self.end) - self.start;
        r.left() + r.width() * (local as f64 / self.width() as f64) as f32
    }
    pub fn frame(self, r: Rect, pos: Pos2, cell: bool) -> u64 {
        let local = (f64::from(pos.x - r.left()) / f64::from(r.width())).clamp(0., 1.)
            * self.width() as f64;
        if cell {
            self.start + (local as u64).min(self.width() - 1)
        } else {
            self.start + local.round() as u64
        }
    }
    pub fn visible(self, frame: u64) -> bool {
        (self.start..=self.end).contains(&frame)
    }
    pub fn shows_points(self, r: Rect) -> bool {
        self.width() <= BINS && (self.width() as f32) * 1.5 <= r.width()
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub(super) struct Peak {
    pub frame: u64,
    pub magnitude: f32,
}
#[derive(Default)]
pub(super) struct Overview {
    pub bins: PeakBins,
    pub peaks: [Peak; 2],
}

// Equal temporal bins keep the partial final bin from stretching the plot.
// For short views each four-value row holds one original L/R sample exactly.
#[cfg(test)]
fn analyse(a: &Asset, window: Window, cancel: &AtomicBool) -> Result<Overview> {
    analyse_input(a, &crate::channels::Route::default(), window, cancel)
}
pub(super) fn analyse_input(
    a: &Asset,
    route: &crate::channels::Route,
    window: Window,
    cancel: &AtomicBool,
) -> Result<Overview> {
    if window.start >= window.end || window.end > a.frames {
        return Err("Invalid source window".into());
    }
    let mut reader = a.reader()?;
    let width = window.width();
    let n = width.min(BINS);
    let mut out = Vec::with_capacity(n as usize);
    let mut peaks = [Peak {
        frame: window.start,
        magnitude: 0.,
    }; 2];
    let mut sample = |frame| -> Result<[f32; 2]> {
        let value = route.repaired_sample(&mut reader, frame)?;
        for i in 0..2 {
            let magnitude = value[i].abs();
            if magnitude > peaks[i].magnitude {
                peaks[i] = Peak { frame, magnitude }
            }
        }
        Ok(value)
    };
    for i in 0..n {
        let from = window.start + i * width / n;
        let to = window.start + (i + 1) * width / n;
        if cancel.load(Ordering::Relaxed) {
            return Err("Detail cancelled".into());
        }
        let [l, r] = sample(from)?;
        let mut v = [l, l, r, r];
        for f in from + 1..to {
            if f.is_multiple_of(4096) && cancel.load(Ordering::Relaxed) {
                return Err("Detail cancelled".into());
            }
            let [l, r] = sample(f)?;
            v = [v[0].min(l), v[1].max(l), v[2].min(r), v[3].max(r)];
        }
        out.push(v)
    }
    Ok(Overview { bins: out, peaks })
}

struct Reading {
    window: Window,
    abort: Arc<AtomicBool>,
    task: JoinHandle<Result<PeakBins>>,
}
#[derive(Default)]
pub(super) struct Detail {
    task: Option<Reading>,
    ready: Option<(Window, Result<PeakBins>)>,
}
impl Drop for Detail {
    fn drop(&mut self) {
        self.cancel()
    }
}
impl Detail {
    fn cancel(&self) {
        if let Some(reading) = &self.task {
            reading.abort.store(true, Ordering::Relaxed)
        }
    }
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub fn poll(&mut self) {
        if self.task.as_ref().is_some_and(|r| r.task.is_finished()) {
            let r = self.task.take().unwrap();
            let data = r
                .task
                .join()
                .unwrap_or_else(|_| Err("Could not read this region".into()));
            if !r.abort.load(Ordering::Relaxed) {
                self.ready = Some((r.window, data));
            }
        }
    }
    pub fn get(&self, window: Window) -> Option<&Result<PeakBins>> {
        self.ready
            .as_ref()
            .filter(|(w, _)| *w == window)
            .map(|(_, data)| data)
    }
    #[cfg(test)]
    fn request(&mut self, a: &Asset, window: Window) {
        self.request_input(a, &Arc::default(), window)
    }
    pub fn request_input(
        &mut self,
        a: &Asset,
        route: &Arc<crate::channels::Route>,
        window: Window,
    ) {
        if window == Window::all(a.frames)
            || self.get(window).is_some()
            || matches!(a.data, Content::Offline)
        {
            self.cancel();
            return;
        }
        if let Some(t) = &self.task {
            if t.window != window {
                self.cancel()
            }
            return;
        }
        let asset = a.clone();
        let route = route.clone();
        let abort = Arc::new(AtomicBool::new(false));
        let stop = abort.clone();
        match thread::Builder::new()
            .name("Tracknest waveform".into())
            .spawn(move || analyse_input(&asset, &route, window, &stop).map(|result| result.bins))
        {
            Ok(task) => {
                self.task = Some(Reading {
                    window,
                    abort,
                    task,
                })
            }
            Err(e) => self.ready = Some((window, Err(err(e)))),
        }
    }
}

pub(super) fn plot_samples(p: &Painter, r: Rect, data: &PeakBins, ch: usize, color: Color32) {
    let spacing = r.width() / data.len() as f32;
    let y = r.center().y;
    let mut points = Vec::with_capacity(data.len());
    for (ix, row) in data.iter().enumerate() {
        let x = r.left() + (ix as f32 + 0.5) * spacing;
        let v = row[ch * 2];
        let pos = pos2(x, y - r.height() * 0.48 * v.clamp(-1., 1.));
        points.push(pos);
        if spacing >= 4. || data.len() == 1 {
            p.circle_filled(
                pos,
                (spacing * 0.23).clamp(1.5, 3.),
                if v.abs() >= 1. { ui::GOLD } else { color },
            );
        }
    }
    if points.len() > 1 {
        p.add(egui::Shape::line(points, Line::new(1.35_f32, color)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn long_source_last_window_keeps_every_sample_addressable() {
        let total = 1_382_400_000;
        let window = Window::at(total, total, 64);
        let r = Rect::from_min_max(pos2(351., 65.), pos2(863., 224.));
        assert_eq!(window.start, total - 64);
        assert_eq!(window.pan(total, u64::MAX), window);
        for n in window.start..window.end {
            let x = window.x(r, n);
            assert_eq!(window.frame(r, pos2(x, r.center().y), false), n);
            assert_eq!(window.frame(r, pos2(x + 7.99, r.center().y), true), n);
        }
        assert_eq!(window.frame(r, r.right_center(), true), total - 1);
        assert_eq!(window.frame(r, r.right_center(), false), total);
        assert_eq!(Window::at(total, 0, 64).start, 0);
        assert_eq!(Window::at(1, 0, 64), Window::all(1));
    }
    #[test]
    fn every_native_sample_reaches_one_bin_and_a_single_frame_remains_signed() {
        let frames = 97_003usize;
        let mut input = vec![[0.125, 0.25]; frames];
        input[frames - 1] = [-0.875, 0.65];
        input[frames / 3] = [0.99, -0.97];
        let a = Asset::pcm(input, 44100, 2).unwrap();
        let cancel = AtomicBool::new(false);
        let view = analyse(&a, Window::all(a.frames), &cancel).unwrap();
        assert_eq!(view.peaks[0].frame, (frames / 3) as u64);
        assert_eq!(view.peaks[1].frame, (frames / 3) as u64);
        let view = view.bins;
        assert_eq!(view.len(), 4096);
        assert_eq!(view[4095], [-0.875, 0.125, 0.25, 0.65]);
        assert_eq!(view[1365], [0.125, 0.99, -0.97, 0.25]);
        let last = analyse(&a, Window::at(a.frames, a.frames, 64), &cancel).unwrap();
        assert_eq!(last.peaks[0].frame, a.frames - 1);
        let last = last.bins;
        assert_eq!(last[63], [-0.875, -0.875, 0.65, 0.65]);
        assert_eq!(last[0], [0.125, 0.125, 0.25, 0.25]);
        assert!(analyse(
            &a,
            Window {
                start: 2,
                end: a.frames + 1
            },
            &cancel
        )
        .is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(analyse(&a, Window::all(a.frames), &cancel).is_err());
    }
    #[test]
    fn a_stale_detail_read_is_never_reused_for_a_different_window() {
        let a = Asset::mono(vec![0.36; 96_000], 48000).unwrap();
        let mut state = Detail::default();
        let first = Window::at(a.frames, 24000, 48000);
        let last = Window::at(a.frames, 95999, 64);
        state.request(&a, first);
        state.request(&a, last);
        while state.busy() {
            state.poll();
            thread::yield_now()
        }
        assert!(state.get(first).is_none());
        state.request(&a, last);
        while state.busy() {
            state.poll();
            thread::yield_now()
        }
        assert_eq!(state.get(last).unwrap().as_ref().unwrap().len(), 64);
        assert!(state.get(first).is_none());
    }
}
