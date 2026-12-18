//! A window can remember a particular interface. Match its actual OS
//! endpoint and format again before starting either stream. None of this
//! state belongs to a song, a recording or an offline render.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Input,
    Output,
}
impl Side {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Output => "output",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Identity {
    // CPAL's WASAPI equality compares IMMDevice::GetId. A clone is used
    // only to check identity. Streams use newly discovered devices.
    #[cfg(windows)]
    Windows(cpal::platform::WasapiDevice),
    #[cfg(not(windows))]
    DefaultOnly,
    Generated(u32),
}
impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Endpoint")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Port {
    key: Identity,
    side: Side,
    name: String,
    rate: u32,
    channels: usize,
    format: SampleFormat,
}
impl Port {
    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || !(8000..=192000).contains(&self.rate)
            || !(1..=u16::MAX as usize).contains(&self.channels)
            || !matches!(
                self.format,
                SampleFormat::F32 | SampleFormat::I16 | SampleFormat::U16 | SampleFormat::I32
            )
        {
            return Err(format!(
                "Unsupported {}. Check the name, channel count and format in your sound settings.",
                self.side.label()
            ));
        }
        Ok(())
    }
    fn chosen(self, system: bool) -> Chosen {
        Chosen { port: self, system }
    }
    fn fixture(side: Side, number: u32, name: &str, rate: u32, channels: usize) -> Self {
        Self {
            side,
            key: Identity::Generated(number),
            name: name.to_owned(),
            rate,
            channels,
            format: SampleFormat::F32,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Chosen {
    port: Port,
    system: bool,
}
impl Chosen {
    pub(crate) fn description(&self) -> String {
        let p = &self.port;
        format!(
            "{} Hz  /  {} ch  /  {}  /  {}",
            p.rate, p.channels, p.format, p.name
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pair {
    input: Chosen,
    output: Chosen,
}
impl Pair {
    pub(crate) fn snapshot(&self) -> Endpoints {
        let (i, o) = (&self.input.port, &self.output.port);
        Endpoints {
            input: i.name.clone(),
            output: o.name.clone(),
            input_rate: i.rate,
            output_rate: o.rate,
            input_channels: i.channels,
            output_channels: o.channels,
            binding: Some(Arc::new(self.clone())),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) input: Option<Chosen>,
    pub(crate) output: Option<Chosen>,
}
impl From<&Pair> for Selection {
    fn from(pair: &Pair) -> Self {
        Self {
            input: Some(pair.input.clone()),
            output: Some(pair.output.clone()),
        }
    }
}
impl Selection {
    fn verify_pair<B: Backend>(&self, backend: &B) -> Result<Pair> {
        let (output, _) = resolve(backend, Side::Output, self.output.as_ref())?;
        let (input, _) = resolve(backend, Side::Input, self.input.as_ref())?;
        Ok(Pair { input, output })
    }
    pub(crate) fn check_devices(&self) -> Result<Endpoints> {
        Ok(self.verify_pair(&Native)?.snapshot())
    }
}

// Separate inspection from stream construction. Resolving a device gives
// us a handle and a format. Neither a check nor a scan calls play.
trait Backend {
    type Device;
    fn lookup(&self, side: Side, key: Option<&Identity>) -> Result<(Port, Self::Device)>;
    fn scan(&self, side: Side) -> Result<Vec<Port>>;

    fn accepts(&self, _key: &Identity) -> bool {
        true
    }
}
fn resolve<B: Backend>(
    backend: &B,
    side: Side,
    expected: Option<&Chosen>,
) -> Result<(Chosen, B::Device)> {
    let message = || {
        format!(
            "The checked {} changed or disconnected. Choose it again.",
            side.label()
        )
    };
    if expected.is_some_and(|e| e.port.side != side || !backend.accepts(&e.port.key)) {
        return Err(message());
    }
    let key = expected.filter(|e| !e.system).map(|e| &e.port.key);
    let (port, hardware) =
        backend
            .lookup(side, key)
            .map_err(|why| if expected.is_some() { message() } else { why })?;
    if port.side != side || expected.is_some_and(|e| e.port != port) {
        return Err(message());
    }
    port.validate()?;
    Ok((port.chosen(key.is_none()), hardware))
}
pub(super) struct Connections<D> {
    pub(super) output: D,
    pub(super) input: Option<(D, InputRoute)>,
}
fn connections<B: Backend>(
    backend: &B,
    output: Option<&Chosen>,
    record: Option<(&Endpoints, InputRoute)>,
) -> Result<Connections<B::Device>> {
    let Some((verified, route)) = record else {
        let (_, out) = resolve(backend, Side::Output, output)?;
        return Ok(Connections {
            output: out,
            input: None,
        });
    };
    let pair = verified
        .binding
        .as_deref()
        .ok_or("Check devices before recording.")?;
    if output.is_some_and(|o| o != &pair.output) {
        return Err("The output changed. Check devices again.".into());
    }
    verified.check_route(&pair.snapshot(), route)?;
    let (_, out) = resolve(backend, Side::Output, Some(&pair.output))?;
    let (_, mic) = resolve(backend, Side::Input, Some(&pair.input))?;
    Ok(Connections {
        output: out,
        input: Some((mic, route)),
    })
}
type Endpoint = (cpal::Device, cpal::SupportedStreamConfig);
pub(super) fn prepare(
    output: Option<&Chosen>,
    record: Option<(&Endpoints, InputRoute)>,
) -> Result<Connections<Endpoint>> {
    connections(&Native, output, record)
}
struct Native;
impl Native {
    #[cfg(windows)]
    fn key(dev: &cpal::Device) -> Result<Identity> {
        match dev.as_inner() {
            cpal::platform::DeviceInner::Wasapi(device) => Ok(Identity::Windows(device.clone())),
            #[allow(unreachable_patterns)]
            _ => Err("Use a Windows shared audio device.".into()),
        }
    }
    #[cfg(not(windows))]
    fn key(_dev: &cpal::Device) -> Result<Identity> {
        Ok(Identity::DefaultOnly)
    }
    fn probe(d: cpal::Device, side: Side) -> Result<(Port, Endpoint)> {
        // WASAPI checks the data flow before reading the mix format.
        // In particular, output inspection never requests an input config.
        let cfg = match side {
            Side::Input => d.default_input_config(),
            Side::Output => d.default_output_config(),
        }
        .map_err(err)?;
        let port = Port {
            key: Self::key(&d)?,
            side,
            name: d.name().map_err(err)?,
            rate: cfg.sample_rate().0,
            channels: cfg.channels() as usize,
            format: cfg.sample_format(),
        };
        port.validate()?;
        Ok((port, (d, cfg)))
    }
}
impl Backend for Native {
    type Device = Endpoint;
    fn scan(&self, side: Side) -> Result<Vec<Port>> {
        if !cfg!(windows) {
            return Ok(vec![]);
        }
        Ok(cpal::default_host()
            .devices()
            .map_err(err)?
            .filter_map(|d| Self::probe(d, side).ok().map(|(p, _)| p))
            .collect())
    }
    fn accepts(&self, key: &Identity) -> bool {
        !matches!(key, Identity::Generated(_))
    }
    fn lookup(&self, side: Side, key: Option<&Identity>) -> Result<(Port, Endpoint)> {
        let host = cpal::default_host();
        if let Some(wanted) = key {
            let mut found = None;
            for d in host.devices().map_err(err)? {
                if &Self::key(&d)? == wanted {
                    if found.is_some() {
                        return Err("Duplicate endpoint identity.".into());
                    }
                    found = Some(d);
                }
            }
            return Self::probe(found.ok_or("The selected device is unavailable.")?, side);
        }
        let d = match side {
            Side::Input => host.default_input_device(),
            Side::Output => host.default_output_device(),
        }
        .ok_or_else(|| format!("No default {}. Choose another device.", side.label()))?;
        Self::probe(d, side)
    }
}

#[path = "equipment.rs"]
mod equipment;
pub(crate) use equipment::{Choices, Devices, Inspection};
#[cfg(test)]
#[path = "port_tests.rs"]
mod tests;
