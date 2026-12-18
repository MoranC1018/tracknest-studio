//! One destination per song-level strip. Buses never contain arrangement
//! clips, so routing a group never changes its reusable definition.
use crate::project::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_BUSES: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Bus {
    pub id: Id,
    pub name: String,
    pub mix: Mix,
    #[serde(default, skip_serializing_if = "crate::automation::Volume::empty")]
    pub volume: crate::automation::Volume,
    #[serde(default, skip_serializing_if = "crate::automation::Motion::empty")]
    pub motion: crate::automation::Motion,
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Routing {
    buses: Vec<Bus>,
    routes: BTreeMap<Id, Id>,
}
impl Routing {
    pub(crate) fn empty(&self) -> bool {
        self.buses.is_empty() && self.routes.is_empty()
    }
}
impl Project {
    pub(crate) fn buses_mut(&mut self) -> &mut [Bus] {
        &mut self.routing.buses
    }
    pub fn buses(&self) -> &[Bus] {
        &self.routing.buses
    }
    pub fn bus(&self, id: Id) -> Option<&Bus> {
        self.buses().iter().find(|b| b.id == id)
    }
    pub(crate) fn bus_mut(&mut self, id: Id) -> Option<&mut Bus> {
        self.routing.buses.iter_mut().find(|b| b.id == id)
    }
    /// None means the stereo master.
    pub fn output(&self, strip: Id) -> Option<Id> {
        self.routing.routes.get(&strip).copied()
    }
    pub fn inputs(&self, bus: Id) -> impl Iterator<Item = Id> + '_ {
        self.routing
            .routes
            .iter()
            .filter_map(move |(&id, &destination)| (bus == destination).then_some(id))
    }
    fn root_strip(&self, id: Id) -> bool {
        self.tracks.iter().any(|t| t.id == id) || self.bus(id).is_some()
    }
    /// Bound the walk even while a deserialized project is being validated.
    pub fn can_route_to(&self, strip: Id, bus: Id) -> bool {
        if !self.root_strip(strip) || self.bus(bus).is_none() {
            return false;
        }
        let mut next = Some(bus);
        for _ in 0..=self.buses().len() {
            let Some(id) = next else { return true };
            if id == strip {
                return false;
            }
            next = self.output(id);
        }
        false
    }
    pub(crate) fn check_routing(&self, check_id: &mut impl FnMut(Id) -> Result<()>) -> Result<()> {
        if self.routing.empty() {
            return Ok(());
        }
        if self.buses().len() > MAX_BUSES
            || self.routing.routes.len() > self.tracks.len() + self.buses().len()
        {
            return Err("Too many mixer buses or outputs.".into());
        }
        for b in self.buses() {
            check_id(b.id)?;
            b.motion.check()?;
            if !b.volume.valid() {
                return Err("Use up to 4096 ordered bus levels between silence and 400%.".into());
            }
            if b.name.len() > 512 || !b.mix.valid() {
                return Err("Invalid bus name or settings.".into());
            }
        }
        if self
            .routing
            .routes
            .iter()
            .any(|(&i, &o)| !self.can_route_to(i, o))
        {
            return Err("Missing channel or feedback loop in the mixer outputs.".into());
        }
        Ok(())
    }
    pub(crate) fn route_to(&mut self, strip: Id, bus: Option<Id>) -> Result<Id> {
        if !self.root_strip(strip) {
            return Err("Only song tracks and buses have song outputs.".into());
        }
        if let Some(id) = bus {
            if !self.can_route_to(strip, id) {
                return Err(
                    "Choose an existing bus outside this signal path to avoid feedback.".into(),
                );
            }
            self.routing.routes.insert(strip, id);
        } else {
            self.disconnect(strip)
        }
        Ok(strip)
    }
    pub(crate) fn disconnect(&mut self, id: Id) {
        self.routing.routes.remove(&id);
    }
    pub(crate) fn inherit_output(&mut self, source: Id, dest: Id) {
        if let Some(id) = self.output(source) {
            self.routing.routes.insert(dest, id);
        }
    }
    pub(crate) fn new_bus(&mut self, name: String, inputs: Vec<Id>) -> Result<Id> {
        if self.buses().len() >= MAX_BUSES {
            return Err(format!("This song already has {MAX_BUSES} buses."));
        }
        let mut seen = BTreeSet::new();
        let parent = inputs.first().and_then(|&i| self.output(i));
        for &id in &inputs {
            if !self.root_strip(id) || !seen.insert(id) {
                return Err("Choose each input once, from the song mixer.".into());
            }
            if self.output(id) != parent {
                return Err(
                    "Choose channels with the same output, or route them one at a time.".into(),
                );
            }
        }
        let id = self.alloc();
        self.routing.buses.push(Bus {
            id,
            name,
            mix: Mix::default(),
            volume: Default::default(),
            motion: Default::default(),
        });
        if let Some(target) = parent {
            self.routing.routes.insert(id, target);
        }
        for src in inputs {
            self.routing.routes.insert(src, id);
        }
        Ok(id)
    }
    pub(crate) fn remove_bus(&mut self, id: Id) -> Result<Id> {
        if self.bus(id).is_none() {
            return Err("Select an existing bus.".into());
        }
        if self.inputs(id).next().is_some() {
            return Err(
                "Choose another output for every channel feeding this bus before removing it."
                    .into(),
            );
        }
        self.disconnect(id);
        self.routing.buses.retain(|b| b.id != id);
        Ok(0)
    }
}
