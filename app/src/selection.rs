//! Select occurrences by their full placement paths. The same child ID can
//! occur under many linked groups with different audio anchors.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub(super) struct Selection<'a> {
    pub paths: &'a [Vec<Id>],
    pub include_muted: bool,
}
pub(super) struct Item {
    pub clip: Placement,
    pub path: Vec<Id>,
    pub tracks: Vec<Id>,
    pub parent_muted: bool,
}

impl Item {
    // Bypassing a track must not accidentally undo a mute higher up
    // in the same group occurrence.
    pub(super) fn printed(&self, include_muted: bool) -> Placement {
        let mut c = self.clip.clone();
        c.mute = (c.mute || self.parent_muted) && !include_muted;
        c
    }
    fn child(&self, t: &Track, c: &Placement) -> Self {
        let mut path = self.path.clone();
        path.push(c.id);
        let mut tracks = self.tracks.clone();
        tracks.push(t.id);
        Self {
            clip: self.clip.child(c),
            parent_muted: self.parent_muted || self.clip.mute,
            path,
            tracks,
        }
    }
    fn add(self, p: &Project, explode: bool, out: &mut Vec<Item>) {
        if let Kind::Group { tracks } = &p.blocks[&self.clip.block].kind {
            if explode {
                for t in tracks {
                    for c in &t.clips {
                        self.child(t, c).add(p, true, out);
                    }
                }
                return;
            }
        }
        out.push(self);
    }
}

#[derive(Default)]
struct Filter<'a> {
    wanted: BTreeSet<&'a [Id]>,
    parents: BTreeSet<&'a [Id]>,
    found: usize,
}
impl<'a> Filter<'a> {
    fn new(paths: &'a [Vec<Id>]) -> Result<Self> {
        if paths.is_empty() || paths.len() > 100_000 {
            return Err("Select one or more clips in the song.".into());
        }
        let mut result = Self::default();
        for path in paths {
            if !(1..=12).contains(&path.len()) || path.contains(&0) || !result.wanted.insert(path) {
                return Err("Choose distinct placements in the song.".into());
            }
            for n in 1..path.len() {
                result.parents.insert(&path[..n]);
            }
        }
        if result.parents.iter().any(|p| result.wanted.contains(p)) {
            return Err(
                "Select the group or its contents. A placement cannot be printed twice.".into(),
            );
        }
        Ok(result)
    }
    fn visit(&mut self, p: &Project, explode: bool, item: Item, out: &mut Vec<Item>) -> Result<()> {
        if self.wanted.contains(item.path.as_slice()) {
            self.found += 1;
            let old = out.len();
            item.add(p, explode, out);
            if old == out.len() {
                return Err("A selected group has no constituent clips.".into());
            }
        } else if self.parents.contains(item.path.as_slice()) {
            if let Kind::Group { tracks } = &p.blocks[&item.clip.block].kind {
                for track in tracks {
                    for c in &track.clips {
                        self.visit(p, explode, item.child(track, c), out)?;
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn items(p: &Project, explode: bool, paths: Option<&[Vec<Id>]>) -> Result<Vec<Item>> {
    let mut filter = paths.map(Filter::new).transpose()?;
    let mut out = Vec::new();
    for t in &p.tracks {
        for c in &t.clips {
            let item = Item {
                clip: c.clone(),
                path: vec![c.id],
                tracks: vec![t.id],
                parent_muted: false,
            };
            if let Some(f) = &mut filter {
                f.visit(p, explode, item, &mut out)?
            } else {
                item.add(p, explode, &mut out);
            }
        }
    }
    if filter.is_some_and(|f| f.found != f.wanted.len()) {
        return Err(
            "A selected clip moved or disappeared. Select the clips again in Arrange.".into(),
        );
    }
    Ok(out)
}

#[derive(Clone)]
pub(crate) struct SelectionInfo {
    pub count: usize,
    pub muted: usize,
    pub first: String,
}
pub(crate) fn selection_info(
    p: &Project,
    paths: &[Vec<Id>],
    explode: bool,
) -> Result<SelectionInfo> {
    let list = items(p, explode, Some(paths))?;
    let first = list.first().ok_or("These groups contain no placements.")?;
    Ok(SelectionInfo {
        count: list.len(),
        muted: list
            .iter()
            .filter(|it| it.clip.mute || it.parent_muted)
            .count(),
        first: p.blocks[&first.clip.block].name.clone(),
    })
}

pub(crate) fn preview_item(
    p: &Project,
    paths: &[Vec<Id>],
    explode: bool,
    include_muted: bool,
) -> Result<(Project, Excerpt)> {
    let list = items(p, explode, Some(paths))?;
    let [item] = list.as_slice() else {
        return Err("Choose one file to hear its audio.".into());
    };
    let c = item.printed(include_muted);
    Ok((isolated_project(p, &c)?, bounds(p, &c)))
}

pub(crate) fn bounds(p: &Project, c: &Placement) -> Excerpt {
    // A tempo change before a group can leave its dry voice earlier than
    // the musical start of the group. Match Renderer::isolated in this case.
    let start = c.locks.values().copied().fold(p.start(c), u64::min);
    Excerpt {
        start,
        end: p.end_frame(c, c.at, &c.locks, ""),
    }
}
pub fn selected_bounds(p: &Project, paths: &[Vec<Id>]) -> Result<Excerpt> {
    p.validate()?;
    items(p, false, Some(paths))?
        .iter()
        .map(|item| bounds(p, &item.clip))
        .reduce(|a, b| Excerpt {
            start: a.start.min(b.start),
            end: a.end.max(b.end),
        })
        .ok_or_else(|| "Select a placed clip in the song.".into())
}
