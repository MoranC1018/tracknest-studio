//! Device status and recovery controls for a single dry take.
use super::ui::*;
use super::*;
use egui::{pos2, vec2, Align, Align2, FontId, Layout, RichText, Sense, Stroke, Ui};

pub(super) fn dbfs(value: f32) -> String {
    if value <= 0.000001 {
        "−∞ dBFS".to_string()
    } else {
        format!("{:.1} dBFS", crate::render::db(value))
    }
}

fn meter(ui: &mut Ui, level: capture::InputLevel) -> Rect {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 49.), Sense::hover());
    let p = ui.painter_at(all);
    let bar = Rect::from_min_size(all.left_top() + vec2(13., 4.), vec2(all.width() - 26., 15.));
    let x = |db: f32| bar.left() + bar.width() * (1. + db / 60.).clamp(0., 1.);
    p.rect_filled(bar, 2., ROW);
    for (v, h, intensity) in [
        (level.live, bar.height(), 0.52),
        (level.rms, bar.height() * 0.48, 1.),
    ] {
        for (a, b, color) in [(-60., -12., MINT), (-12., -3., GOLD), (-3., 0., CORAL)] {
            let l = x(a);
            let r = x(crate::render::db(v).min(b));
            if r > l {
                p.rect_filled(
                    Rect::from_min_size(pos2(l, bar.center().y - h / 2.), vec2(r - l, h)),
                    0.,
                    color.gamma_multiply(intensity),
                );
            }
        }
    }
    for mark in [-60, -48, -36, -24, -18, -12, -6, -3, 0] {
        let at = x(mark as f32);
        p.vline(
            at,
            bar.bottom()..=bar.bottom() + 4.,
            Stroke::new(1.0_f32, MUTED),
        );
        p.text(
            pos2(at, bar.bottom() + 8.),
            Align2::CENTER_TOP,
            mark.to_string(),
            FontId::monospace(11.),
            MUTED,
        );
    }
    if level.peak > 0. {
        p.vline(
            x(crate::render::db(level.peak)),
            bar.expand(3.).y_range(),
            Stroke::new(2.0_f32, TEXT),
        );
    }
    all
}

/// Manual delay is a draft in the current window. File data contains the
/// original start and later the confirmed placement. Device settings stay local.
#[derive(Clone, Default)]
pub(super) struct TakeCue {
    pub delay: i64,
    pub accepted: Option<u64>,
    pub measured: Option<i64>,
}
impl Studio {
    pub(super) fn cue_row(&mut self, ui: &mut Ui, block: &Block) {
        if self.scope() != 0 {
            return;
        }
        let Some(original) = self.session.p.pending_takes.get(&block.id) else {
            return;
        };
        let mut cue = self.take_cues.get(&block.id).cloned().unwrap_or_default();
        let Kind::Audio {
            source,
            from,
            speed,
            ..
        } = &block.kind
        else {
            return;
        };
        if source != &original.source || *speed != 1. {
            return;
        }
        let Some(media) = self.session.p.media.get(source) else {
            return;
        };
        let origin = original.frame
            + (*from * u64::from(RATE) + u64::from(media.rate) / 2) / u64::from(media.rate);
        let length = block.audio_frames(&self.session.p).unwrap_or_default();
        let mut place = None;
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui|{
            ui.label(RichText::new(format!("Take start   {}",editor::source_time(origin,RATE))).color(LILAC));
            ui.separator();
            hint(ui,"Input delay");
            let delay=ui.add(egui::DragValue::new(&mut cue.delay)
                .range(-(RATE as i64)..=RATE as i64)
                .speed(1.)
                .custom_formatter(|v,_|format!("{:.3} ms",v/48.))
                .custom_parser(|s|s.trim().trim_end_matches("ms").trim().parse::<f64>().ok().filter(|n|n.is_finite()).map(|n|(n*48.).round()))
                .update_while_editing(false));
            self.mark("take-delay",delay.rect);
            if delay.changed(){cue.accepted=None}
            delay.on_hover_text("Type a known delay in milliseconds. Positive values place the take earlier. Drag by one project frame. The recorded source remains intact.");
            self.offer_timing(ui,&mut cue);
            let shifted=origin as i64-cue.delay;
            let frame=shifted.max(0) as u64;
            let trim=(-shifted).max(0) as u64;
            if trim>0&&trim<length{
                let mut allow=cue.accepted==Some(trim);
                let button=ui.checkbox(&mut allow,format!("Trim {trim} frames before zero"));
                self.mark("accept-trim",button.rect);
                if button.changed(){cue.accepted=allow.then_some(trim)}
            }
            let ok=trim<length&&(trim==0||cue.accepted==Some(trim));
            let button=ui.add_enabled(ok,egui::Button::new(RichText::new("Place take").strong().color(BASE)).fill(LILAC));
            self.mark("place-recorded",button.rect);
            if button.on_hover_text("Put this take on its own track at the recorded time. The project keeps the original cue until the first placement.").clicked(){
                place=Some((frame,trim))
            }
            if trim>=length{
                ui.colored_label(CORAL,"This would trim the entire take. Reduce the delay.");
            }else if cue.delay!=0&&trim==0{
                hint(ui,format!("At {}",editor::source_time(frame,RATE)))
            }
        });
        self.take_cues.insert(block.id, cue);
        if let Some((frame, trim)) = place {
            if let Some(id) = self.apply(Command::PlaceAudio {
                block: block.id,
                frame,
                trim,
            }) {
                self.select_clip(id, false);
                self.page = Page::Arrange;
                self.view.volume = false;
                self.view.cursor = self.session.p.tick(frame);
                self.view.first = self.view.cursor.saturating_sub(BAR);
                self.tell(format!(
                    "Placed at {} on a new track. Undo keeps the original take in Blocks.",
                    editor::source_time(frame, RATE)
                ));
            }
        }
    }
}

impl Studio {
    pub(crate) fn checked_ports(&mut self, info: Endpoints) {
        if self.endpoint.as_ref() != Some(&info)
            || self.input_route.validate(info.input_channels).is_err()
        {
            self.changed_io();
            self.input_route = Default::default()
        }
        self.clear_test_setup();
        self.endpoint = Some(info);
    }
    pub(crate) fn simulate_checked_take(&mut self, samples: &[f32]) -> Result<()> {
        if !self.silent || self.active() || self.page != Page::Create || self.focus != 0 {
            return Err("Use a silent input rehearsal from the Create screen.".into());
        }
        let verified = self.endpoint.as_ref().ok_or("No simulated layout")?;
        verified.check_route(verified, self.input_route)?;
        let at = self.view.at + self.view.cursor;
        let plan = self.punch.map(|setup| setup.validate(self)).transpose()?;
        let (start, lead, duration) = if let Some(guide) = plan {
            (guide.range.from, guide.lead(), guide.duration())
        } else {
            let (lead, duration) = device::record_range(&self.session.p, at, self.bars)?;
            (self.session.p.frame(at), lead, duration)
        };
        let mut device = Device::fixture_channels(
            start,
            lead,
            duration,
            verified.input_rate,
            verified.input_channels,
            self.input_route,
            samples,
        )?;
        device.passage = plan;
        self.reset_at = self.view.cursor;
        self.start_audio(Ok(device), Transport::Recording);
        Ok(())
    }
    pub(super) fn capture_panel(&mut self, ui: &mut Ui) {
        let Some(device) = &self.device else { return };
        let Some(snapshot) = device.input_snapshot((ui.available_width() / 2.) as usize) else {
            return;
        };
        let timing = self.transport == Transport::Timing;
        let cue = device.elapsed() < device.lead;
        let passage = device.passage;
        let backing = passage.is_some_and(|plan| plan.range.lead == crate::punch::Lead::Backing);
        let level = snapshot.lanes[0].0;
        let pair = snapshot.lanes.len() == 2;
        let start = self.view.at + self.reset_at;
        let frames = level.frames as u64 * RATE as u64 / level.rate as u64;
        let total = level.capacity as u64 * RATE as u64 / level.rate as u64;
        let progress = level.frames as f32 / level.capacity as f32;
        ui.add_space(8.);
        ui.horizontal(|ui| {
            if timing {
                let title = ui.heading("Wired timing");
                self.mark("timing-live", title.rect);
                ui.separator();
                hint(
                    ui,
                    format!(
                        "{} Hz   /   {}   /   Waveform +20 dB",
                        level.rate,
                        snapshot.route.title()
                    ),
                );
            } else if let Some(plan) = passage {
                let current = plan
                    .boundaries(level.rate)
                    .unwrap_or_default()
                    .partition_point(|cut| *cut <= level.frames)
                    .min(plan.range.passes as usize);
                ui.heading(format!("Pass {current} of {}", plan.range.passes));
                ui.separator();
                hint(
                    ui,
                    format!(
                        "{} Hz   /   {}   /   {} per pass",
                        level.rate,
                        snapshot.route.title(),
                        time(plan.period())
                    ),
                );
            } else {
                ui.heading(format!("Take {:02}", self.session.p.media.len() + 1));
                ui.separator();
                hint(
                    ui,
                    format!(
                        "{} Hz   /   {}   /   {}   /   From {}",
                        level.rate,
                        snapshot.route.title(),
                        plural(self.bars as usize, "bar"),
                        bars(start)
                    ),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}  /  {}", time(frames), time(total)))
                        .size(18.)
                        .monospace()
                        .color(if cue { GOLD } else { CORAL }),
                );
            });
        });
        ui.add_space(14.);
        let h = (ui.available_height() * 0.54).clamp(173., 364.);
        let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        self.mark("take-wave", outer);
        let p = ui.painter_at(outer);
        let wave = Rect::from_min_max(outer.min + vec2(0., 24.), outer.max);
        p.rect_filled(outer, 2., PANEL);
        let now = wave.left() + progress * wave.width();
        p.rect_filled(
            Rect::from_min_max(wave.min, pos2(now, wave.bottom())),
            0.,
            egui::Color32::from_rgb(44, 34, 41),
        );
        p.hline(outer.x_range(), wave.top(), Stroke::new(1.0_f32, EDGE));
        if timing {
            for i in 0..5 {
                let pulse = wave.left() + wave.width() * (0.1 + i as f32 * 0.2);
                let ink = if pulse <= now { MINT } else { MUTED };
                p.vline(pulse, wave.y_range(), Stroke::new(1.0_f32, EDGE));
                p.text(
                    pos2(pulse, outer.top() + 12.),
                    Align2::CENTER_CENTER,
                    format!("Pulse {}", i + 1),
                    FontId::proportional(12.),
                    ink,
                );
            }
        } else if let Some(plan) = passage {
            for i in 0..plan.range.passes {
                let width = wave.width() / f32::from(plan.range.passes);
                let at = wave.left() + width * f32::from(i);
                let band = Rect::from_min_size(pos2(at, outer.top()), vec2(width, 24.));
                self.mark(format!("punch-progress-{}", i + 1), band);
                let active = now >= at && now < at + width;
                let color = if active {
                    CORAL
                } else if now >= at + width {
                    MINT
                } else {
                    MUTED
                };
                p.rect_filled(band.shrink2(vec2(1., 2.)), 3., color.gamma_multiply(0.12));
                p.vline(at, wave.y_range(), Stroke::new(1.0_f32, EDGE));
                p.text(
                    band.center(),
                    Align2::CENTER_CENTER,
                    format!("Pass {}", i + 1),
                    FontId::proportional(13.),
                    color,
                );
            }
        } else {
            let origin = self.session.p.frame(start);
            for i in 0..self.bars {
                let tick = start + i * BAR;
                let offset = self.session.p.frame(tick).saturating_sub(origin);
                let at = wave.left() + wave.width() * offset as f32 / total.max(1) as f32;
                if at >= wave.right() {
                    break;
                }
                p.vline(at, wave.y_range(), Stroke::new(1.0_f32, EDGE));
                if self.bars <= 16 || i % 2 == 0 {
                    p.text(
                        pos2(at + 6., outer.top() + 12.),
                        Align2::LEFT_CENTER,
                        format!("{}", tick / BAR + 1),
                        FontId::monospace(12.),
                        MUTED,
                    );
                }
            }
        }
        for (index, (_, peaks)) in snapshot.lanes.iter().enumerate() {
            let dy = wave.height() / snapshot.lanes.len() as f32;
            let lane = Rect::from_min_size(
                wave.min + vec2(0., dy * index as f32),
                vec2(wave.width(), dy),
            );
            if index > 0 {
                p.hline(lane.x_range(), lane.top(), Stroke::new(1.0_f32, EDGE));
            }
            p.hline(lane.x_range(), lane.center().y, Stroke::new(1.0_f32, EDGE));
            let color = if index == 0 { CORAL } else { LILAC };
            let dx = lane.width() / peaks.len() as f32;
            for (n, peak) in peaks.iter().copied().enumerate() {
                let x = lane.left() + (n as f32 + 0.5) * dx;
                if x > now + dx {
                    break;
                }
                // The probe is quiet. Enlarge the drawing only. Meters and return PCM stay dry.
                let shown = if timing { peak * 10. } else { peak };
                let size = (shown.min(1.) * (lane.height() * 0.46)).max(0.6);
                if peak > 0. {
                    p.vline(
                        x,
                        (lane.center().y - size)..=(lane.center().y + size),
                        Stroke::new(dx.max(1.), if peak >= 1. { GOLD } else { color }),
                    );
                }
            }
            if pair {
                let tag = Rect::from_min_size(lane.min + vec2(5., 4.), vec2(19., 18.));
                p.rect_filled(tag, 2., BASE);
                p.text(
                    tag.center(),
                    Align2::CENTER_CENTER,
                    if index == 0 { "L" } else { "R" },
                    FontId::monospace(12.),
                    color,
                );
                self.mark(
                    if index == 0 {
                        "take-wave-l"
                    } else {
                        "take-wave-r"
                    },
                    lane,
                );
            }
        }
        p.vline(
            now.clamp(wave.left() + 1., wave.right() - 1.),
            outer.y_range(),
            Stroke::new(2.0_f32, CORAL),
        );
        if cue {
            p.text(
                wave.center(),
                Align2::CENTER_CENTER,
                if backing {
                    "Backing lead-in"
                } else {
                    "Start singing after four beats"
                },
                FontId::proportional(25.),
                TEXT,
            );
        }
        ui.add_space(15.);
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 24.;
        ui.columns(snapshot.lanes.len(), |columns| {
            for (i, ui) in columns.iter_mut().enumerate() {
                ui.spacing_mut().item_spacing.x = spacing;
                let level = snapshot.lanes[i].0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if !pair {
                            "Input level"
                        } else if i == 0 {
                            "Left"
                        } else {
                            "Right"
                        })
                        .strong(),
                    );
                    hint(ui, format!("RMS   {}", dbfs(level.rms)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let label = if cue {
                            if backing {
                                "Waiting for In"
                            } else {
                                "Waiting for downbeat"
                            }
                            .to_owned()
                        } else {
                            format!(
                                "{} peak   {}",
                                if timing { "Return" } else { "Take" },
                                dbfs(level.peak)
                            )
                        };
                        let r = ui.label(
                            RichText::new(label)
                                .monospace()
                                .strong()
                                .color(if level.clipped { CORAL } else { MINT }),
                        );
                        if i == 0 {
                            self.mark("input-peak", r.rect);
                        }
                    });
                });
                let bar = meter(ui, level);
                if i == 0 {
                    self.mark("input-level", bar);
                }
                if pair {
                    self.mark(
                        if i == 0 {
                            "input-level-l"
                        } else {
                            "input-level-r"
                        },
                        bar,
                    )
                }
            }
        });
        ui.spacing_mut().item_spacing.x = spacing;
        let mut issues = vec![];
        for (i, (status, _)) in snapshot.lanes.iter().enumerate() {
            let label = if !pair {
                "Input"
            } else if i == 0 {
                "Left"
            } else {
                "Right"
            };
            if status.invalid {
                issues.push(format!("{label} sent invalid samples. Check the device."));
            } else if status.clipped {
                issues.push(format!("{label} reached full scale. Lower its gain."));
            } else if frames > RATE as u64 && status.peak < 0.001 {
                issues.push(format!("{label} has very little signal. Check the input."));
            }
        }
        if issues.is_empty() {
            hint(
                ui,
                if timing {
                    "The return stays in memory during the test. It is never sent to the output."
                } else if pair {
                    "Dry stereo recording. Neither input is sent to the speakers."
                } else {
                    "Dry mono recording. The microphone is never sent to the speakers."
                },
            );
        } else {
            ui.colored_label(GOLD, issues.join("  "));
        }
        ui.add_space(6.);
        hint(
            ui,
            if timing {
                "Stop test or press Esc to cancel. All temporary audio is discarded."
            } else if passage.is_some() {
                "Stop + keep saves each pass on a new track, including a partial last pass. The lead-in is excluded."
            } else {
                "Stop + keep adds a separate block. The count-in stays out of the recording."
            },
        );
    }

    pub(super) fn rescue_prompt(&mut self, ctx: &egui::Context) {
        let Some(held) = self.held_take.as_ref() else {
            return;
        };
        let duration = held.audio.frames as f64 / held.audio.rate as f64;
        let reason = held.reason.clone();
        egui::Window::new("Take still in memory")
            .id(egui::Id::new("take-rescue"))
            .anchor(Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .default_width(430.)
            .show(ctx, |ui| {
                ui.set_min_width(430.);
                ui.label(format!("This {duration:.2} s recording could not be added to the project."));
                hint(ui, reason);
                ui.add_space(8.);
                ui.label("Save the original take as a new WAV with all recorded channels. You can import it into a different project later.");
                if self.warning {
                    ui.add_space(4.);
                    ui.colored_label(GOLD, &self.alert);
                }
                ui.add_space(8.);
                ui.horizontal(|ui| self.rescue_buttons(ui));
            });
    }

    fn rescue_buttons(&mut self, ui: &mut Ui) {
        if self.discard_pending {
            let back = primary(ui, "Back to save", MINT);
            self.mark("rescue-keep", back.rect);
            if back.clicked() {
                self.discard_pending = false;
            }
            // Keep the final destructive target away from the initiating click.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let confirm = ui.button(RichText::new("Discard permanently").color(CORAL));
                self.mark("rescue-confirm", confirm.rect);
                if confirm.clicked() {
                    self.held_take = None;
                    self.discard_pending = false;
                    self.tell("Unplaced recording discarded.");
                }
            });
        } else {
            let save = primary(ui, "Save take as WAV", MINT);
            self.mark("rescue-wave", save.rect);
            if save.clicked() {
                self.save_held_take();
            }
            let discard = ui.button("Discard take");
            self.mark("rescue-discard", discard.rect);
            if discard.clicked() {
                self.discard_pending = true;
            }
        }
    }
}

#[cfg(test)]
mod input_routing {
    use super::*;
    use crate::{capture::InputRoute as Route, check::Rig};
    fn ports(inputs: usize) -> Endpoints {
        Endpoints {
            input: "Test interface".into(),
            output: "Headphones".into(),
            input_rate: 44100,
            output_rate: 48000,
            input_channels: inputs,
            output_channels: 2,
            binding: None,
        }
    }
    #[test]
    fn changing_ports_requires_a_fresh_check_before_any_take() {
        let verified = ports(4);
        let route = Route::Stereo(3, 1);
        assert!(verified.check_route(&verified, route).is_ok());
        for change in [
            ports(6),
            Endpoints {
                input: "Second interface".into(),
                ..ports(4)
            },
            Endpoints {
                output_channels: 6,
                ..ports(4)
            },
            Endpoints {
                input_rate: 48000,
                ..ports(4)
            },
            Endpoints {
                output: "Elsewhere".into(),
                ..ports(4)
            },
        ] {
            assert!(verified.check_route(&change, route).is_err())
        }
        assert!(verified.check_route(&verified, Route::Mono(4)).is_err());
    }
    fn snapshot(r: &mut Rig, name: &str) {
        if let Some(folder) = std::env::var_os("TRACKNEST_CHANNEL_VIEWS") {
            let path = PathBuf::from(folder).join(name);
            assert!(!path.exists());
            r.screenshot(&path).unwrap();
        }
    }

    #[test]
    fn unplaced_take_retains_its_clock_across_reopen_then_transfers_to_the_clip() {
        let mut r = setup();
        r.app.view.cursor = 2 * BAR;
        r.app.simulate_checked_take(&[0.125; 44100 * 4]).unwrap();
        r.frame(vec![]);
        r.press("transport-play").unwrap();
        let block = r.app.focus();
        let file =
            std::env::temp_dir().join(format!("Tracknest-pending-{}.nest", r.app.session.p.id));
        let placed = file.with_extension("placed.nest");
        r.app
            .session
            .apply(Command::Tempo { at: 0, bpm: 120000 })
            .unwrap();
        storage::save(&r.app.session.p, &file).unwrap();
        let mut revived = Rig::new(980., 640.);
        revived.app.launch_file(file.clone());
        revived.await_job().unwrap();
        revived.app.edit(block);
        revived.frame(vec![]);
        revived.frame(vec![]);
        assert!(revived.app.session.p.tracks.is_empty());
        revived.press("place-recorded").unwrap();
        let p = &revived.app.session.p;
        assert_eq!(p.start(&p.tracks[0].clips[0]), 240000);
        assert_eq!(&std::fs::read(&file).unwrap()[..8], b"TRACKN07");
        storage::save(p, &placed).unwrap();
        assert_eq!(&std::fs::read(&placed).unwrap()[..8], b"TRACKN02");
        let second = storage::open(&placed).unwrap();
        assert_eq!(second.start(&second.tracks[0].clips[0]), 240000);
        assert!(revived.app.session.undo());
        revived.app.edit(block);
        revived.frame(vec![]);
        revived.frame(vec![]);
        assert!(revived.hit("place-recorded").is_ok());
        drop(second);
        drop(revived);
        drop(r);
        let mut changed = std::fs::read(&file).unwrap();
        for old in [b"TRACKN02", b"TRACKN06", b"LOOPRM02"] {
            changed[..8].copy_from_slice(old);
            let fake = file.with_extension(format!("{}.nest", old[7]));
            std::fs::write(&fake, &changed).unwrap();
            assert!(storage::open(&fake).is_err());
            assert_eq!(std::fs::read(&fake).unwrap(), changed);
            std::fs::remove_file(fake).unwrap();
        }
        std::fs::remove_file(file).unwrap();
        std::fs::remove_file(placed).unwrap();
    }
    fn setup() -> Rig {
        let mut r = Rig::new(980., 640.);
        r.frame(vec![]);
        r.frame(vec![]);
        r.press("blank-record").unwrap();
        assert!(r.hit("input-stereo").is_err());
        r.app.checked_ports(ports(4));
        r.frame(vec![]);
        r.frame(vec![]);
        r
    }
    #[test]
    fn choose_pair_and_swap_then_recheck_without_opening_any_stream() {
        let mut r = setup();
        assert_eq!(r.app.input_route, Route::Mix);
        r.press("input-one").unwrap();
        assert_eq!(r.app.input_route, Route::Mono(0));
        r.press("input-stereo").unwrap();
        assert_eq!(r.app.input_route, Route::Stereo(0, 1));
        r.press("input-swap").unwrap();
        assert_eq!(r.app.input_route, Route::Stereo(1, 0));
        assert!(r.hit("record-confirm").unwrap().bottom() < 605.);
        snapshot(&mut r, "Prepare.png");
        r.press("record-confirm").unwrap();
        assert!(!r.app.active());
        r.app.checked_ports(ports(4));
        assert_eq!(r.app.input_route, Route::Stereo(1, 0));
        r.app.checked_ports(ports(1));
        r.frame(vec![]);
        assert_eq!(r.app.input_route, Route::Mix);
        assert!(r.hit("input-stereo").is_err() && !r.app.active());
    }
    #[test]
    fn both_meters_and_retained_stereo_survive_an_early_stop() {
        let mut r = setup();
        r.press("input-stereo").unwrap();
        let data = [0.28f32, -0.67, 0.99, 0.99].repeat(44100);
        r.app.simulate_checked_take(&data).unwrap();
        r.frame(vec![]);
        r.frame(vec![]);
        snapshot(&mut r, "Recording.png");
        let left = r.hit("input-level-l").unwrap();
        let right = r.hit("input-level-r").unwrap();
        assert!(left.right() <= right.left() && right.bottom() < 600.);
        assert!(r.hit("input-stereo").is_err());
        assert!(r.hit("simulated-input").is_ok());
        r.press("transport-play").unwrap();
        r.frame(vec![]);
        assert!(!r.app.active());
        let a = r.app.session.p.media.values().next().unwrap();
        assert_eq!((a.rate, a.channels, a.frames), (44100, 2, 44100));
        assert_eq!(a.reader().unwrap().get(215).unwrap(), [0.28, -0.67]);
        assert!(r.app.session.p.tracks.is_empty());
    }

    use egui::{Event, Key, Modifiers};
    fn key(r: &mut Rig, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            r.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        r.frame(vec![]);
    }
    #[test]
    fn placing_a_take_keeps_its_original_clock_after_seeking_and_changing_tempo() {
        let mut r = setup();
        r.app.view.cursor = BAR;
        r.app.simulate_checked_take(&[0.125; 44100 * 4]).unwrap();
        r.frame(vec![]);
        r.press("transport-play").unwrap();
        let id = r.app.focus();
        let hash = r.app.session.p.blocks[&id].source().unwrap().to_owned();
        let cue = 120000;
        r.app.view.cursor = 0;
        r.app
            .session
            .apply(Command::Tempo { at: 0, bpm: 120000 })
            .unwrap();
        r.frame(vec![]);
        let field = r.hit("take-delay").unwrap();
        r.click(field.center());
        key(&mut r, Key::A, Modifiers::COMMAND);
        r.frame(vec![egui::Event::Text("2".into())]);
        key(&mut r, Key::Enter, Modifiers::NONE);
        r.frame(vec![]);
        snapshot(&mut r, "Cue.png");
        r.press("place-recorded").unwrap();
        let placed = r.app.selected()[0];
        assert_eq!(
            r.app.session.p.start(r.app.session.p.clip(placed).unwrap()),
            cue - 96
        );
        r.press("audio-later").unwrap();
        assert_eq!(
            r.app.session.p.start(r.app.session.p.clip(placed).unwrap()),
            cue - 95
        );
        r.press("audio-earlier").unwrap();
        snapshot(&mut r, "Timing.png");
        assert_eq!(
            r.app.session.p.start(r.app.session.p.clip(placed).unwrap()),
            cue - 96
        );
        assert!(r.app.session.undo() && r.app.session.undo() && r.app.session.undo());
        assert!(r.app.session.p.tracks.is_empty());
        assert_eq!(r.app.session.p.media[&hash].hash().unwrap(), hash);
        assert!(r.app.session.redo() && r.app.session.p.tracks.len() == 1);
    }
    #[test]
    fn pre_zero_shift_requires_an_explicit_non_destructive_trim() {
        let mut r = setup();
        r.app.simulate_checked_take(&[0.125; 44100 * 4]).unwrap();
        r.frame(vec![]);
        r.press("transport-play").unwrap();
        let field = r.hit("take-delay").unwrap();
        r.click(field.center());
        key(&mut r, Key::A, Modifiers::COMMAND);
        r.frame(vec![egui::Event::Text("25".into())]);
        key(&mut r, Key::Enter, Modifiers::NONE);
        r.frame(vec![]);
        r.press("place-recorded").unwrap();
        assert!(r.app.session.p.tracks.is_empty());
        r.press("accept-trim").unwrap();
        r.press("place-recorded").unwrap();
        let c = r.app.session.p.clip(r.app.selected()[0]).unwrap();
        assert_eq!((r.app.session.p.start(c), c.offset), (0, 1200));
        assert_eq!(r.app.session.p.media.values().next().unwrap().frames, 44100);
    }
}
