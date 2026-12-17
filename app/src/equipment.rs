//! Explicit device discovery. The output chooser never queries an input
//! format or name. A tentative selection cannot create a stream.
use super::*;

#[derive(Clone, Copy, Default)]
pub(crate) enum Inspection {
    Native,
    #[default]
    Disabled,
    Rehearsal {
        unplugged: bool,
    },
}

impl Inspection {
    pub(crate) fn hardware(self) -> bool {
        matches!(self, Self::Native)
    }
    pub(crate) fn check(self, prefs: &Selection) -> Result<Endpoints> {
        Ok(prefs.verify_pair(&self)?.snapshot())
    }
    pub(crate) fn output(self, prefs: &Selection) -> Result<Chosen> {
        Ok(resolve(&self, Side::Output, prefs.output.as_ref())?.0)
    }
}

impl Backend for Inspection {
    type Device = ();
    fn accepts(&self, key: &Identity) -> bool {
        match self {
            Self::Native => Native.accepts(key),
            Self::Rehearsal { .. } => matches!(key, Identity::Generated(_)),
            Self::Disabled => false,
        }
    }
    fn lookup(&self, side: Side, key: Option<&Identity>) -> Result<(Port, ())> {
        if self.hardware() {
            return Native.lookup(side, key).map(|(p, _)| (p, ()));
        }
        let p = self
            .scan(side)?
            .into_iter()
            .find(|p| key.is_none_or(|k| k == &p.key))
            .ok_or("The example device is disconnected.")?;
        Ok((p, ()))
    }
    fn scan(&self, side: Side) -> Result<Vec<Port>> {
        match self {
            Self::Native => Native.scan(side),
            Self::Disabled => Err("Audio devices are off in this check.".into()),
            Self::Rehearsal { unplugged } => Ok(match side {
                Side::Input => {
                    let mut inputs = vec![Port::fixture(side, 1, "Built-in microphone", 48000, 1)];
                    if !unplugged {
                        inputs.push(Port::fixture(side, 2, "Four channel interface", 44100, 4));
                    }
                    inputs
                }
                Side::Output => vec![
                    Port::fixture(side, 3, "Built-in speakers", 48000, 2),
                    Port::fixture(side, 4, "Headphones", 48000, 2),
                ],
            }),
        }
    }
}

pub(crate) struct Devices {
    pub(crate) input: Option<Choices>,
    pub(crate) output: Choices,
}
impl Devices {
    pub(crate) fn read(source: Inspection, prefs: &Selection, pair: bool) -> Result<Self> {
        let output = Choices::read(&source, Side::Output, prefs.output.as_ref())?;
        let input = pair
            .then(|| Choices::read(&source, Side::Input, prefs.input.as_ref()))
            .transpose()?;
        Ok(Self { output, input })
    }
    /// With only the output list visible the saved input preference must
    /// not be lost, looked up or rearmed.
    pub(crate) fn selection(&self, prefs: &Selection) -> Result<Selection> {
        Ok(Selection {
            input: match &self.input {
                Some(row) => Some(row.chosen()?.clone()),
                None => prefs.input.clone(),
            },
            output: Some(self.output.chosen()?.clone()),
        })
    }
}

pub(crate) struct Choices {
    pub(crate) side: Side,
    pub(crate) rows: Vec<Row>,
    pub(crate) selected: Option<usize>,
    pub(crate) duplicate_names: bool,
}
pub(crate) struct Row {
    choice: Chosen,
    number: usize,
}
impl Row {
    pub(crate) fn title(&self) -> String {
        let name = &self.choice.port.name;
        if self.choice.system {
            format!("Windows default  /  {name}")
        } else {
            format!("{}  /  {name}", self.number)
        }
    }
    pub(crate) fn details(&self) -> String {
        let p = &self.choice.port;
        let plural = if p.channels == 1 {
            "channel"
        } else {
            "channels"
        };
        format!(
            "{} Hz    /    {} {plural}    /    {}",
            p.rate, p.channels, p.format
        )
    }
}
impl Choices {
    pub(super) fn read<B: Backend>(
        backend: &B,
        side: Side,
        active: Option<&Chosen>,
    ) -> Result<Self> {
        let mut rows = vec![];
        if let Ok((choice, _)) = resolve(backend, side, None) {
            rows.push(Row { choice, number: 0 });
        }
        let mut names = std::collections::BTreeSet::new();
        let mut duplicate_names = false;
        for (index, p) in backend.scan(side)?.into_iter().enumerate() {
            if p.side != side || p.validate().is_err() {
                continue;
            }
            if rows
                .iter()
                .any(|r| !r.choice.system && r.choice.port.key == p.key)
            {
                return Err(format!("Ambiguous {} list. Refresh devices.", side.label()));
            }
            if !names.insert(p.name.trim().to_lowercase()) {
                duplicate_names = true;
            }
            rows.push(Row {
                number: index + 1,
                choice: p.chosen(false),
            });
        }
        // Never silently switch a missing or changed choice, including
        // a default that now points to different hardware.
        let selected = rows.iter().position(|r| match active {
            Some(prev) => prev == &r.choice,
            None => r.choice.system,
        });
        Ok(Self {
            side,
            rows,
            selected,
            duplicate_names,
        })
    }
    pub(crate) fn chosen(&self) -> Result<&Chosen> {
        self.selected
            .and_then(|i| self.rows.get(i))
            .map(|r| &r.choice)
            .ok_or_else(|| format!("Choose an {}.", self.side.label()))
    }
    pub(crate) fn step(&mut self, forward: bool) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() - 1;
        self.selected = Some(match (self.selected, forward) {
            (None, true) => 0,
            (None, false) => last,
            (Some(n), true) => (n + 1).min(last),
            (Some(n), false) => n.saturating_sub(1),
        });
    }
}
