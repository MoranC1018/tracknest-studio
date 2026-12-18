//! A repeated verse with a user-edited kick, independent replacement, and
//! separate non-destructive bounce. Every source here is synthesized locally.
use crate::{
    commands::*,
    formats::{self, Output},
    project::*,
    render::Renderer,
    storage,
};
use serde_json::{json, Value};
use std::{fs, path::Path, sync::atomic::AtomicBool};
fn check(ok: bool, msg: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(msg.into())
    }
}
fn inner(p: &Project, clip: Id) -> Result<Id> {
    let group = p.clip(clip).ok_or("Missing verse placement")?.block;
    let tr = p.tracks_in(group).ok_or("Missing editable verse")?;
    Ok(tr
        .first()
        .and_then(|t| t.clips.first())
        .ok_or("Empty kick track")?
        .block)
}
fn note_count(p: &Project, clip: Id) -> Result<usize> {
    Ok(p.blocks[&inner(p, clip)?].notes_ref().len())
}
fn add_kick(s: &mut Session, clip: Id, tick: u64) -> Result<()> {
    let mut b = s.p.blocks[&inner(&s.p, clip)?].clone();
    b.notes_mut()
        .ok_or("Kick was flattened")?
        .push(Note::new(36, tick, 190));
    s.apply(Command::Edit(b))?;
    Ok(())
}
pub fn reconstruction(p: &Project, folder: &Path, tail: u64) -> Result<f32> {
    let data: Value = serde_json::from_slice(&fs::read(folder.join("manifest.json")).map_err(err)?)
        .map_err(err)?;
    let entries = data["files"].as_array().ok_or("Missing stems")?;
    let mut tracks = p
        .tracks
        .iter()
        .map(|t| t.id)
        .filter(|&id| p.output(id).is_none())
        .collect::<std::collections::BTreeSet<_>>();
    let mut buses = p
        .buses()
        .iter()
        .map(|b| b.id)
        .filter(|&id| p.output(id).is_none())
        .collect::<std::collections::BTreeSet<_>>();
    let mut wet = false;
    for entry in entries {
        let valid = match (entry["track"].as_u64(), entry["bus"].as_u64()) {
            (Some(id), None) => tracks.remove(&id),
            (None, Some(id)) => buses.remove(&id),
            (None, None) if !wet && entry["file"] == "return-delay.wav" => {
                wet = true;
                true
            }
            _ => false,
        };
        check(valid, "Unexpected or duplicate mix input")?;
    }
    check(
        tracks.is_empty() && buses.is_empty() && wet,
        "Missing master input or shared return",
    )?;
    let mut readers = Vec::new();
    let mut render = Renderer::new(p, tail)?;
    for e in entries {
        let f = folder.join(e["file"].as_str().ok_or("No stem name")?);
        let w = hound::WavReader::open(f).map_err(err)?;
        check(
            w.duration() as u64 == render.end,
            "Stem duration differs from mix",
        )?;
        readers.push(w);
    }
    let mut max_error = 0f32;
    let multiplier = crate::render::amp(p.master_db);
    for _ in 0..render.end {
        let frame = render.next_frame()?;
        for sample in frame {
            let mut sum = 0.;
            for w in &mut readers {
                sum += w
                    .samples::<f32>()
                    .next()
                    .ok_or("Incomplete stem")?
                    .map_err(err)?;
            }
            max_error = max_error.max((sample - sum * multiplier).abs());
        }
    }
    check(
        max_error < 2e-6,
        "Stems do not reconstruct the linear master",
    )?;
    Ok(max_error)
}
pub fn verses(dir: &Path) -> Result<Value> {
    let mut s = Session::new();
    s.apply(Command::Name("Two verses".into()))?;
    s.apply(Command::Tempo {
        at: BAR + 2 * PPQ,
        bpm: 120_000,
    })?;
    let mut ids = vec![];
    for (name, preset, keys) in [
        ("Kick", "deep-kick", [36, 36]),
        ("Bass", "round-bass", [36, 43]),
    ] {
        let b = s.apply(Command::Create(Block::notes(
            name,
            preset,
            BAR,
            vec![Note::new(keys[0], 0, 420), Note::new(keys[1], 2 * PPQ, 420)],
        )))?;
        let t = s.apply(Command::Track {
            scope: 0,
            name: name.into(),
        })?;
        s.apply(Command::Mix {
            track: t,
            value: Mix {
                db: -6.,
                pan: if name == "Kick" { -0.13 } else { 0.16 },
                send: 0.12,
                ..Mix::default()
            },
        })?;
        ids.push(s.apply(Command::Place {
            block: b,
            track: t,
            at: 0,
        })?);
    }
    let a = s.apply(Command::Group {
        clips: ids,
        name: "Verse A".into(),
    })?;
    let link = s.apply(Command::Copy {
        clip: a,
        deep: false,
        at: BAR,
    })?;
    add_kick(&mut s, a, PPQ)?;
    check(
        inner(&s.p, a)? == inner(&s.p, link)? && note_count(&s.p, link)? == 3,
        "Shared kick edit did not propagate",
    )?;
    // This is Deep Copy and Remove in one undoable transaction.
    let b = s.isolate(link)?;
    check(
        s.p.clip(link).is_none() && s.p.clip(b).unwrap().at == BAR,
        "Independent replacement moved a verse",
    )?;
    check(
        s.undo() && s.p.clip(link).is_some() && s.p.clip(b).is_none(),
        "Undo did not restore the linked arrangement",
    )?;
    check(
        s.redo() && s.p.clip(b).is_some(),
        "Redo lost the independent placement",
    )?;
    add_kick(&mut s, b, 3 * PPQ)?;
    let original = inner(&s.p, a)?;
    let copy = inner(&s.p, b)?;
    check(
        original != copy && note_count(&s.p, a)? == 3 && note_count(&s.p, b)? == 4,
        "Deep Copy leaked a content edit",
    )?;
    check(
        s.p.blocks[&original].notes_ref()[0].id != s.p.blocks[&copy].notes_ref()[0].id,
        "Deep Copy reused note IDs",
    )?;
    let doc = dir.join("Two verses.nest");
    storage::save(&s.p, &doc)?;
    let mut opened = Session::from_project(storage::open(&doc)?);
    check(
        inner(&opened.p, a)? == original
            && inner(&opened.p, b)? == copy
            && note_count(&opened.p, a)? == 3
            && note_count(&opened.p, b)? == 4,
        "Reload lost the independent kick edit",
    )?;
    let mut edit = opened.p.blocks[&copy].clone();
    edit.notes_mut().unwrap()[0].velocity = 0.52;
    opened.apply(Command::Edit(edit))?;
    check(
        opened.p.blocks[&original].notes_ref()[0].velocity != 0.52,
        "Reloaded edits still linked to the first verse",
    )?;
    let clip = opened.p.clip(b).ok_or("Verse B was lost")?.clone();
    let frozen = formats::bounce(&opened.p, &clip, 0)?;
    let frames = frozen.frames;
    check(frames == 108000, "The second verse lost its tempo change")?;
    let frozen_id = opened.transaction(|p| p.add_audio("Verse B bounce", frozen))?;
    let mut solo = opened.p.clone();
    solo.tracks.clear();
    solo.master_db = 0.;
    let t = solo.add_track(0, "Verse B bounce")?;
    solo.place(t, frozen_id, 0)?;
    let cancel = AtomicBool::new(false);
    formats::export(&solo, &dir.join("Verse B.wav"), Output::Float, 0, &cancel)?;
    storage::save(&opened.p, &doc)?;
    let p = storage::open(&doc)?;
    let editable =
        note_count(&p, b)? == 4 && note_count(&p, a)? == 3 && p.blocks[&frozen_id].is_audio();
    check(editable, "Bounce removed editable content")?;
    let stems = dir.join("Stems");
    let tracks = formats::export(&p, &stems, Output::Stems, 0, &cancel)?;
    let error = reconstruction(&p, &stems, 0)?;
    let groups = formats::export(&p, &dir.join("Groups"), Output::Blocks, 0, &cancel)?;
    let parts = formats::export(&p, &dir.join("Parts"), Output::Explode, 0, &cancel)?;
    let manifest = fs::read(dir.join("Groups").join("manifest.json")).map_err(err)?;
    let data: Value = serde_json::from_slice(&manifest).map_err(err)?;
    check(
        data["files"][1]["start_frame"] == 120000 && data["files"][1]["frames"] == 108000,
        "Block timing metadata is wrong",
    )?;
    Ok(
        json!({"a_hits":note_count(&p,a)?,"b_hits":note_count(&p,b)?,"a_placement":a,"b_placement":b,"a_kick":original,"b_kick":copy,"bounce_frames":frames,"aligned_frames":tracks.frames,"groups":groups.files,"exploded":parts.files,"stem_error":error,"editable_after_bounce":editable}),
    )
}
