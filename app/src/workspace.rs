//! A workspace records panel positions, never project data or input settings.
use super::*;

use egui::{pos2, vec2};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub(super) const PAGES: [Page; 4] = [Page::Arrange, Page::Create, Page::Mixer, Page::Export];
impl Page {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Arrange => "Arrange",
            Self::Create => "Create",
            Self::Mixer => "Mixer",
            Self::Export => "Export",
        }
    }
}

/// Origins are physical virtual-desktop pixels, including negative coordinates
/// to the left of the primary display. Client sizes are egui points so text
/// keeps the same apparent size across displays with different scaling.
#[derive(Serialize, Deserialize, Debug, Copy, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Panel {
    pub page: Page,
    pub origin: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Layout {
    version: u8,
    pub docked: Page,
    pub floats: Vec<Panel>,
}
impl Default for Layout {
    fn default() -> Self {
        Self {
            version: 1,
            docked: Page::Arrange,
            floats: vec![],
        }
    }
}

impl Layout {
    pub fn out(&self, page: Page) -> bool {
        self.floats.iter().any(|p| p.page == page)
    }
    pub fn float(&mut self, page: Page, origin: Pos2) -> Result<()> {
        if self.out(page) {
            return Err("That panel already has a window.".into());
        }
        if self.docked == page {
            self.docked = PAGES
                .into_iter()
                .find(|&p| p != page && !self.out(p))
                .ok_or("Keep one tab in the main window. Dock another panel first.")?;
        }
        self.floats.push(Panel {
            page,
            origin: origin.into(),
            size: [1120., 740.],
        });
        Ok(())
    }
    pub fn dock(&mut self, page: Page) {
        self.floats.retain(|p| p.page != page);
        self.docked = page;
    }
    /// Keep at least a title handle reachable. On failure to enumerate,
    /// return all panels to the main window instead of guessing a position.
    pub fn recover(&mut self, displays: &[Rect]) -> usize {
        let before = self.floats.len();
        self.floats.retain_mut(|p| {
            let corner = Pos2::from(p.origin);
            let Some(screen) = displays.iter().find(|d| {
                d.contains(corner + vec2(40., 26.)) && d.contains(corner + vec2(180., 86.))
            }) else {
                return false;
            };
            // A saved size is in points. The physical work area sets a safe
            // upper limit even before the new display reports its DPI.
            p.size[0] = p.size[0].min(screen.width());
            p.size[1] = p.size[1].min(screen.height());
            true
        });
        before - self.floats.len()
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 8192 {
            return Err("Layout is too large.".into());
        }
        let layout: Self =
            serde_json::from_slice(bytes).map_err(|_| "Choose a valid Tracknest layout.")?;
        if layout.version != 1 {
            return Err(format!(
                "Layout version {} is not supported. This build reads version 1.",
                layout.version
            ));
        }
        let mut seen = vec![layout.docked];
        for p in &layout.floats {
            if seen.contains(&p.page)
                || p.origin
                    .iter()
                    .any(|n| !(-1_000_000.0..=1_000_000.0).contains(n))
                || !(320.0..=32768.).contains(&p.size[0])
                || !(240.0..=32768.).contains(&p.size[1])
            {
                return Err(
                    "Duplicate panel or invalid window bounds. The current layout is unchanged."
                        .into(),
                );
            }
            seen.push(p.page);
        }
        Ok(layout)
    }
    pub fn load(path: &Path) -> Result<Self> {
        let mut data = Vec::new();
        std::fs::File::open(path)
            .map_err(err)?
            .take(8193)
            .read_to_end(&mut data)
            .map_err(err)?;
        Self::parse(&data)
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("tnlayout"))
        {
            return Err("Choose a .tnlayout file.".into());
        }
        let replacing = path.try_exists().map_err(err)?;
        if replacing {
            Self::load(path)
                .map_err(|_| "Existing file is not a compatible layout. Choose a new name.")?;
        }
        let payload = serde_json::to_vec_pretty(self).map_err(err)?;
        let write = |mut f: std::fs::File| f.write_all(&payload).map_err(err);
        let verify = |p: &Path| {
            if Self::load(p)? == *self {
                Ok(())
            } else {
                Err("Layout verification failed.".into())
            }
        };
        if replacing {
            storage::staged(path, write, verify)
        } else {
            storage::stage_new(path, write, verify)
        }
    }
}

#[cfg(windows)]
pub(super) fn displays() -> Vec<Rect> {
    use windows::UI::WindowManagement::WindowingEnvironment;
    let mut list = Vec::new();
    if let Ok(environments) = WindowingEnvironment::FindAll() {
        for environment in environments {
            if let Ok(regions) = environment.GetDisplayRegions() {
                for region in regions {
                    if !region.IsVisible().unwrap_or(false) {
                        continue;
                    }
                    if let (Ok(p), Ok(s)) = (region.WorkAreaOffset(), region.WorkAreaSize()) {
                        let r = Rect::from_min_size(pos2(p.X, p.Y), vec2(s.Width, s.Height));
                        if r.is_positive() && r.is_finite() && !list.contains(&r) {
                            list.push(r);
                        }
                    }
                }
            }
        }
    }
    list.sort_by(|a, b| {
        a.min
            .x
            .total_cmp(&b.min.x)
            .then(a.min.y.total_cmp(&b.min.y))
    });
    list
}
#[cfg(not(windows))]
pub(super) fn displays() -> Vec<Rect> {
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};
    fn displays() -> [Rect; 3] {
        [-2560., 0., 2560.].map(|x| Rect::from_min_size(pos2(x, 0.), vec2(2560., 1380.)))
    }
    fn line_up() -> Layout {
        let mut l = Layout::default();
        l.float(Page::Mixer, pos2(-2490., 65.)).unwrap();
        l.float(Page::Create, pos2(2660., 80.)).unwrap();
        l
    }
    #[cfg(windows)]
    #[test]
    fn desktop_work_areas_are_finite_or_the_workspace_can_recover() {
        // Detached and CI environments may expose no usable work areas.
        let screens = super::displays();
        eprintln!("{} visible Windows display regions", screens.len());
        assert!(screens.iter().all(|r| r.is_finite() && r.is_positive()));
        let mut restored = line_up();
        let removed = restored.recover(&screens);
        assert_eq!(removed + restored.floats.len(), 2);
        if screens.is_empty() {
            assert!(restored.floats.is_empty());
        }
    }
    #[test]
    fn a_small_display_does_not_restore_a_huge_window_from_a_larger_desktop() {
        let mut restored = line_up();
        restored.floats[0].size = [8192., 8192.];
        assert_eq!(restored.recover(&displays()), 0);
        assert!(restored.floats[0].size[0] <= 2560.);
        assert!(restored.floats[0].size[1] <= 1380.);
        assert_eq!(restored.floats[1].size, line_up().floats[1].size);
    }
    #[test]
    fn place_three_panels_then_restore_and_recover_a_missing_display() {
        let a = line_up();
        let data = serde_json::to_vec(&a).unwrap();
        let mut b = Layout::parse(&data).unwrap();
        assert_eq!(b.recover(&displays()), 0);
        assert_eq!(b, a);
        assert_eq!(b.recover(&displays()[1..]), 1);
        assert_eq!(b.docked, Page::Arrange);
        assert!(!b.out(Page::Mixer));
        assert!(b.out(Page::Create));
        b.dock(Page::Create);
        assert_eq!(b.docked, Page::Create);
        assert!(b.floats.is_empty());
        assert_eq!(Layout::parse(&data).unwrap(), a);
    }
    #[test]
    fn a_window_has_only_one_owner_and_the_last_tab_stays_available() {
        let mut l = line_up();
        assert!(l.float(Page::Create, pos2(0., 0.)).is_err());
        l.float(Page::Arrange, pos2(68., 70.)).unwrap();
        assert_eq!(l.docked, Page::Export);
        assert!(l.float(Page::Export, pos2(0., 0.)).is_err());
        assert_eq!(l.floats.len(), 3);
        l.dock(Page::Arrange);
        assert_eq!(l.docked, Page::Arrange);
        assert_eq!(l.floats.len(), 2);
    }
    #[test]
    fn malformed_and_future_layouts_do_not_get_partially_applied() {
        let good = line_up();
        let bad = |l: &Layout| assert!(Layout::parse(&serde_json::to_vec(l).unwrap()).is_err());
        let mut modified = good.clone();
        modified.version += 1;
        bad(&modified);
        modified = good.clone();
        modified.docked = Page::Mixer;
        bad(&modified);
        modified = good.clone();
        modified.floats.push(good.floats[1]);
        bad(&modified);
        modified = good.clone();
        modified.floats[0].size[0] = -1.;
        bad(&modified);
        assert!(Layout::parse(&vec![b' '; 9000]).is_err());
        assert!(
            Layout::parse(br#"{"version":1,"docked":"Arrange","floats":[],"path":"x"}"#).is_err()
        );
    }
    #[test]
    fn layout_storage_verifies_the_staged_file_and_protects_unrelated_bytes() {
        let name = format!(
            "Tracknest-layout-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir(&dir).unwrap();
        let p = dir.join("Two screens.tnlayout");
        let layout = line_up();
        layout.save(&p).unwrap();
        assert_eq!(Layout::load(&p).unwrap(), layout);
        Layout::default().save(&p).unwrap();
        assert_eq!(Layout::load(&p).unwrap(), Layout::default());
        let other = dir.join("Music.nest");
        assert!(layout.save(&other).is_err() && !other.exists());
        std::fs::write(&p, b"untouched").unwrap();
        assert!(layout.save(&p).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"untouched");
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
