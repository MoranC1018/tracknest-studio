# Tracknest Studio changelog

## Unreleased

- Try two mono sounds under **Lead**. **Brass Saw** softens as a note rings. **Drift Lead** glides between touching solo notes and brightens with velocity. Both require format 26. Save an older project under a new name.
- Connected Picked Bass and Air Lead notes now ease into changes in **Tone**, **Attack** and **Damping** to prevent clicks at the join.

- **String contact** on Picked Bass brings out the sound of a pluck or a sliding finger. A note, pattern or placement can have its own setting. The original sound stays at 0%. Save contact changes to a new format 25 file.
- Adjust **Drum body** on Stage Kick, Live Snare, Rim Click, Loose Hat and Air Clap. A row, hit or clip can carry its own setting. Older sessions keep their sound. Use a new filename to save an override in format 24.
- Shape the upper strings and release of **Bright Upright** with **Performance > Octave ring**. Adjust a pattern, one note or a single placement. Earlier parts keep their sound. Saving an override requires format 23 and a new filename for an upgrade.

- In **Create**, connect bass notes with **Picked Bass**. In **Beat grid > Drum sounds**, try **Stage Kick**, **Live Snare**, **Loose Hat** and **Rim Click** without redrawing hits. These sounds use project format 22. Choose a new filename to preserve the earlier session.

- Try **Bright Upright**, **Air Lead**, **Unison Saw** and **Air Clap** in Create. Join two different Air Lead notes for a continuous slide, or leave a gap for a fresh attack. Change an existing clap in **Beat grid > Drum sounds**. Sessions using these sounds require project format 21.

- Windows can group Tracknest projects across build folders. Floating tools stay in the project’s **Window** menu without separate taskbar buttons. Existing projects and Windows settings are unchanged.

- Play **Paired Strings** in Create for a bright double-strung part. Velocity changes the strength and colour of the pick. This instrument uses project format 20.

- Use **Mixer > Stereo chorus** or open **Chorus** on a track or bus to blend a moving double into one channel. Adjust rate, depth and mix, then bypass to compare. Custom settings need project format 19.

- Drop a block, move a clip or trim an edge in a quick drag. Arrange now uses the point where you released the button even if the pointer has moved on. Undo and Redo replace stale edit feedback and leave warnings visible.
- Edit the last note you drew without selecting it again. Quick piano drags now start from the note or edge you pressed. Holding still keeps the note and its original timing.
- Choose a new kick, snare or hi-hat in **Beat grid > Drum sounds** while keeping timing, accents and linked repeats. Projects with Punch Kick, Wire Snare or Pedal Hat need format 18.
- Make space before a song with **Arrange > Add opening bars…**. Move recordings, tempo, named ranges, saved takes and automation together, with one undo.
- Adjust tuning, tone, attack and damping on an instrument pattern, note, drum, hit or individual clip. Right-click to compare a change, apply it or restore inherited settings. These overrides use project format 17. Right-drag still erases notes and hits.
- Keep the fitted timeline in view during the effects tail. At the end of playback, Arrange shows the starting cue again.
- Prepare playback at a resting song cursor, including earlier echo and reverb. Samples at their recorded pitch and the project rate now read directly.
- Correct the pitch of one recorded note or move a phrase within a gap. Compare dry and edited sound, recall an edit on the waveform, and reset it without changing the original take. Saved corrections require project format 16.
- Drag Arrange, Create, Mixer and Export tabs into independent windows. Dock them by the header or use Window to save, restore or reset the layout. Each window shares playback, edits and undo.
- Closing a menu with Escape keeps the selection and the automation lane open. Delete no longer reaches clips underneath a menu.
- Open tools from the menu bar or with Find. Press F10 for menu navigation and F1 for the offline feature guide.
- Keep the opened project intact when an edit requires a newer format. Save As asks for a separate name. Unknown future formats show both versions before any editable load.
- Set room decay, pre-delay and damping, and adjust delay time, tempo sync and feedback in Mixer. Route both effects in parallel or series. Separate sends, processor levels, EQ bypass and compressor order use project format 15. Tail-enabled exports follow the effects up to one minute.
- Play seven more synthesized sounds with velocity-sensitive resonances. Brush Snare and Frame Drum also work in the drum grid. Earlier instruments keep their original IDs and sound.
- Load key-mapped WAV recordings as playable instruments in Create. Apply them to editable melodies, set strum time and direction, then save the samples with the song. These features require project format 14.
- Dragging a note straight up or down now keeps its exact start time, including the small timing differences in a sung phrase. Moving it sideways still snaps it to the grid.
- Fixed missed Save, Undo and Redo shortcuts when you release the modifier before the next screen refresh. Text fields keep their own undo history.
- Find now uses the Shift key state at the moment you press Enter. A quick Shift+Enter on Deep Copy replaces the selected clip or group without leaving a second part playing over it.

## 0.2.0-rc27 | Private Windows x64 candidate | 17 December 2026

- Choose a recording input and a listening output in Create. Use Monitor to change just the headphones or speakers. Playback, auditions and previews use the same output in this window.
- Check Windows device identity and audio format before opening either stream. If a checked device changes, choose it again. A different microphone with the same name cannot silently take over.
- Keep captured sound on interruption and require a fresh check before another recording. Device choices stay out of projects. No change to the project format.
- Separate runs of late callbacks from missing samples in silent playback diagnostics.

## 0.2.0-rc26 | Private Windows x64 candidate | 17 December 2026

- Keep named vocal drafts, compare versions and resume the same phrases after reopening a song. **Create track** remains a separate action.
- Distinguish unavailable takes from valid versions and preserve the last choices across undo, removal, recovery and Save As. Projects with a kept draft need version 13. Keep an earlier copy for older builds.
- Preserve the timing of a moved recording when a later tempo change arrives in the same edit batch.
- Include grouped mixer automation, buses, named ranges and vocal drafts in the project size check. An oversized edit now fails before it can leave the song too large to save.

## 0.2.0-rc25 | Private Windows x64 candidate | 17 December 2026

- Find **Check wired timing** in recording setup or search for **input delay**. A separate acknowledgement starts each optional six-second test. No temporary recording enters the song.
- Compare the last ten wired runs. Review a measured delay on a subsequent single take, reset it or confirm its placement. The source, other clips and existing project format stay unchanged.
- Open **Between Lines.nest** to check a generated guide against two markers across tempo changes. Windows hardware timing and listening still need hands-on validation.

## 0.2.0-rc24 | Private Windows x64 candidate | 17 December 2026

- Set headphone level, mute playback or listen in mono from **Monitor**. Each window remembers these controls across project changes. Use Find and type **headphones**.
- Check the default output when stopped. Inspect the first missed playback frame, longest gap, excess level and invalid samples. Incomplete or invalid output frames produce silence.
- Compare a full timed software playback with its offline render. The diagnostic writes anonymous measurements and uses no speakers or microphone.
- Project compatibility is unchanged. Monitor settings stay outside the song and do not affect recording, export or undo.

## 0.2.0-rc23 | Private Windows x64 candidate | 17 December 2026

- Drag the ruler to repeat a section, resize either end or press Ctrl+L to repeat selected clips. Press L to toggle repeat. A nested group has its own temporary range.
- Save a named passage in beats or exact time. Named ranges need project version 12. Opening a project keeps repeat off. Use Save As to keep an earlier copy.
- Use the Arrange mark for a punch, master or aligned stems. Rehearse **Window Seat rehearsal** across two tempo changes. After recording passes the take controls are visible immediately.
- Holding Shift alone no longer scrolls the timeline during precise edits.

## 0.2.0-rc22 | Private Windows x64 candidate | 17 December 2026

- Trim a recording or pattern on the timeline. The far end stays in place. Hold Shift for free timing and Esc to cancel. Drag the gold triangles to fade clips or groups.
- Find four playhead actions for trimming and fading. Bracket keys trim. Shift with a bracket fades.
- Align waveform timing to the musical ruler across tempo changes. Block exports now list both fade lengths.
- Try **Window Seat**. A dry synthetic guide leads into a plucked melody and a beat. Two placements share the source and keep different trims and fades. Existing project versions still apply.

## 0.2.0-rc21 | Private Windows x64 candidate | 17 December 2026

- Draw a beat from blank, Blocks or Find. Paint a row in one gesture. Use the keyboard, set individual hit strengths, adjust timing, add swing or repeat a bar.
- Keep each used drum on its own editable track inside a group. Link the groove and make a separate fill with Deep Copy. Existing project versions can represent these notes.
- Export kit keys on MIDI channel 10 or keep the written pitches. Other instruments skip the percussion channel. Import the supported kit sounds into separate tracks.
- Try **Switchback**. The checks cover independent kick and snare prints, optional releases across a tempo change and two MIDI files with 87 notes each.

## 0.2.0-rc20 | Private Windows x64 candidate | 17 December 2026

- Draw pan and delay send changes on tracks, inside reusable groups and on mixer buses. Buses also gain volume automation. Select **Automation** in Arrange or **Automate** on a mixer strip. Find offers 45 actions.
- Type a pan position or percentage. Nudge points, bypass one curve and switch back to the fixed control. Use the same mix for playback, stems and the master.
- Use project version 11 for the new curves. Keep earlier compatible projects at their previous minimum format. Aligned manifests with new curves describe the automation separately from fixed sends.
- Try **Side Street** for a beat, bass, generated guide and a change in tempo. The Windows checks reconstruct the master independently from individual parts.

## 0.2.0-rc19 | Private Windows x64 candidate | 17 December 2026

- Open **Find** or press Ctrl+K to reach 43 actions by name, task or shortcut. Search for a sound edit, a mix control or a specific export. Unavailable results explain the next step.
- Enter a new song tempo at the playhead without changing the map on every keystroke. Esc keeps the old tempo and selected clip. Holding Enter to choose a command no longer activates the following screen.
- Try **Opening phrase** for a generated guide, a matching instrument, linked repeats and an independent ending at a slower tempo. Its existing project format remains compatible.
- Large audio tests now remove their own scratch output after success. Failed cases keep their evidence.

## 0.2.0-rc18 | Private Windows x64 candidate | 17 December 2026

- Create named stereo buses in Mixer. Route channels together for shared levels, pan, EQ, compression and sends. Trace each destination, search by channel name and undo routing changes.
- Export aligned master inputs to recreate the mix, or choose Tracks before buses for separate parts. Each mode includes a single wet delay file. Projects with buses use version 10.
- Try Ribbon Choir, a generated vocal-led exercise with a later harmony, a tempo change, two buses and a direct drum part.

## 0.2.0-rc17 | Private Windows x64 candidate | 17 December 2026

- Reduce steady noise on a chosen input in Create. Sample a quiet passage and hear the original, proposed change and removed sound before applying.
- Keep each recording dry. Linked uses share one processed result. Reset by input, undo or rebuild a missing result from the original with a hash check. Only projects using this edit need version 9.
- Try Room Light, a generated stereo duet with a click on one side and steady room noise on the other. Export checks measure each side and compare the background with a held note.

## 0.2.0-rc16 | Private Windows x64 candidate | 17 December 2026

- Search a selection for one possible click at a time. Return to the previous zoom or continue on either input, including simultaneous faults.
- Preview up to 3 ms of repaired audio in context. Compare the untouched source, current edits and proposed repair before applying one undoable change. Existing version 5 source maps store it.
- Add **Quiet Interval**, a generated stereo example with two linked phrases and a muted independent original. Compare five corrected samples after reopening, monitor playback, aligned stems and block delivery.

## 0.2.0-rc15 | Private Windows x64 candidate | 17 December 2026

- Adjust the pitch or duration of an audio block independently. Fit beats across tempo changes, type a target time or frame count and compare both versions before applying.
- Keep the original take in a version 8 project. Undo, reset and reuse the edit through linked placements. Reject changes that would cut an existing slice or exceed the native metadata budget.
- Open **Answering Lines.nest** to compare the edited phrase, a linked repeat and an independent harmony. Check the pitches in the individual files and compare the master, aligned stems and shared return.
- Review the sound on real vocals, bass and percussion before relying on a large shift. Formant correction and automatic tuning remain open.

## 0.2.0-rc14 | Private Windows x64 candidate | 17 December 2026

- Export a selected take, individual nested clips or a whole group. Audition one file and optionally unmute it for export while keeping the song unchanged.
- Choose a time range for WAV, FLAC and aligned stems. Use the selection, type exact frames, hear the transition and check its loudness. Keep a hard cut or let instruments and effects decay for two seconds.
- Keep the original dither, automation and delay history when cutting a passage. Preserve muted parent choices in constituent files and the earliest locked vocal in a muted group. Record exact placement and range details in the folder manifest.
- Reopen the generated vocal arrangement and check the chosen take and full transition against the original source and complete mix. Native file choosers, live devices and listening still require hands-on review.

## 0.2.0-rc13 | Private Windows x64 candidate | 17 December 2026

- Use **Punch in** on a song recording or **Punch / repeat** from Create. Drag a range, snap to beats or type exact boundaries. Rehearse a four-click or backing lead-in and record up to eight passes with one explicit start.
- Keep every pass, including an early stop, on an independent track at the same song frame. The original stays intact. Open **Comp takes** with the stack selected. Undo the entire recording operation or recover a failed insertion as one continuous float WAV.
- Keep the stereo input clock continuous between passes. Correct an end-of-window rounding error and preserve even one remaining sample at high input rates.
- Keep unused take controls from overlapping later waveforms. Use the same short, unique names throughout comping and show the number of selected placements on Remove.
- Compare **Morning Signal passes.nest** with **Morning Signal punch.nest**. The project format is unchanged. Live device timing and listening remain open checks.

## 0.2.0-rc12 | Private Windows x64 candidate | 17 December 2026

- Combine phrases from overlapping song clips in **Comp takes**. Compare against the main performance, with or without backing. Drag, type exact positions or use Tab and Enter. Choose cuts or short crossfades.
- Create an editable track in one undo step. Use original linked blocks or independent copies. Keep the backing recordings intact. Draft choices last until creation or cancellation.
- Show clip mute status in words. Fit the common audio actions at compact widths and give repeated independent comps distinct names.
- Use **Two performances.nest** and **Morning Signal.nest** to inspect the input and output of the recording rehearsal. The native .nest format is unchanged.

## 0.2.0-rc11 | Private Windows x64 candidate | 17 December 2026

- Choose a mono mix, an individual input or a stereo pair. Inspect both waveforms and held peaks. Emergency WAVs preserve the selected channels.
- Keep a song recording's original cue through save and reopen. Use **Place take** to restore it to its own track with optional manual delay correction. Adjust song-level audio by one frame or one millisecond. Unplaced cues require version 7.
- Keep the block list stationary on first selection so a double-click opens the intended block.
- Compare the two synthetic recording examples before and after placement. Physical device timing, Windows interaction and listening require separate review.

## 0.2.0-rc10 | Private Windows x64 candidate | 17 December 2026

- Choose **Volume lane** in Arrange or **Volume** on a mixer strip. Draw a fade, shape the backing between vocal lines or edit a precise level by beat. Bypass, clear and undo are available per track. Playback reads the curve. Fader moves remain manual.
- Keep repeats together with group-local automation. Deep Copy gives an independent curve. The fader, meters, direct stems and post-fader sends use the same level changes. Reusable blocks retain their internal mix.
- Use the version 6 project header for volume lanes including bypassed curves. Keep the older compatible format for projects without lanes.
- Preserve signed silence when capturing a mono take. **Tidal Lines.nest** checks the dry recording, note extraction, volume points across tempo changes, a separate wet return, reusable files and matching WAV and FLAC delivery.

## 0.2.0-rc9 | Private Windows x64 candidate | 17 December 2026

- In **Create → Repair**, reverse an interval, remove a constant offset or set a sample peak. Work on one input or both. Compare the range before and after the repairs. Each operation is reversible. Linked placements follow the edit.
- Follow the repaired waveform through transcription, peak navigation, volume curves and exported files. Originals remain embedded once. Sessions with these repairs use the version 5 header. Earlier readers reject them safely.
- Reduce processing between notes on long arrangements with nested groups. Keep fader ramps, EQ tails and return timing. Classic instruments now produce each note as it plays.
- Add **Restored phrase.nest** with a test of the dry recording, the bounce, the master, a stem and a block. Exercise old versions and keep legacy project imports read-only.

## 0.2.0-rc8 | Private Windows x64 candidate | 17 December 2026

- Zoom to the source, a selection or individual samples. Each input peak opens the actual highest sample in a 64-frame view. Pan or type a starting frame without editing the recording.
- Draw gain curves on either input or both. Move a point by dragging or entering an exact frame and level. Jump to adjacent points and reset a single point to 100%. A drag is one undo action.
- Keep range silence and fades under the curve. Gain changes use the original sample positions before sample-rate conversion. Projects with points require version 4. Other projects still use version 2 or 3.
- Add a five-example Windows check. The new **Phrase balance** project exercises a single-sample repair and seven points across two channels. Reopen it and compare the float mix, stem and block to an independently calculated signal.

## 0.2.0-rc7 | Private Windows x64 candidate | 16 December 2026

- The top bar shows a light lavender bird and three staggered strokes directly against the bar. The Windows icon keeps the rounded lavender tile.
- The approved vector paths now produce a transparent coverage mask at each of the 17 display sizes. The 16-pixel version uses a tighter transparent margin to separate the three strokes.
- No change to the audio path, project format or file association. Use this candidate directly to open projects with RC6 channel edits.

## 0.2.0-rc6 | Private Windows x64 candidate | 16 December 2026

- Create displays separate left and right waveforms and individual input peaks. Change gain, mute, solo and polarity independently. Channel mix sends a percentage of each input to either output. Use Direct, Swap L/R, Crossfeed or Width as a starting point.
- Select the same range in both inputs or edit one side separately. Enter sample frames or times. Set gain, add a linear fade or silence the selection. The original recording stays intact. Note extraction follows the edited inputs before track effects and at the original speed.
- Split a stereo source into independently editable contributions, join matching parts, extract a centered mono input or create a mono downmix. Each operation adds reusable blocks. The original placements remain where they were.
- **Channel repair.nest** is a generated stereo exercise with an editable correction from one to two seconds and a later tempo change. The independent comparison covers a 44.1 kHz source and the actual 48 kHz master, direct stem and block files.
- Saved channel edits require `TRACKN03`. Unedited version 2 projects retain their layout. A single media payload can back many independent edits. Version 3 opening, old-file backups, cancellation, stale saves, autosave, source hashing, navigation and undo are regression-tested. Joining unrelated sources, restoration and physical device testing remain open.

## 0.2.0-rc5 | Private Windows x64 candidate | 16 December 2026

- Tracknest now uses the approved Takeoff C bird, lavender tile and staggered strokes in the toolbar, window icon and Windows executable. The Windows package also contains Tracknest.ico.
- The header selects from a 17-size embedded icon as display scale changes. Verification compares every embedded frame with the artwork, checks the small and large Windows Shell file icons, and renders compact and full-size views.
- Opening this private copy leaves existing installations and file associations alone. An older installation may still show its original icon when a project opens there. Audio and project data are unchanged in this build.

## 0.2.0-rc4 | Private Windows x64 candidate | 16 December 2026

### Record and keep a performance

- The recording view shows the dry take, current level, elapsed time and highest recorded sample. Input overload and invalid samples remain visible. The four-beat count-in stays out of the take. Live input monitoring stays off.
- Stop + keep, Space and Escape retain the partial performance. Closing the window stops capture before asking about unsaved work. Discard takes two separate actions. A project at capacity refuses to arm.
- If a take cannot enter the project, save the original mono recording to a new 32-bit float WAV at its input rate. The file worker compares the staged audio with the held take before clearing memory. Cancellation and conflicts leave the take available.
- Enter trim boundaries in seconds or minutes and seconds. Switch on Frames for exact sample numbers. The waveform worker now includes single-sample peaks.

### Save and import

- Save first continues New, Open or Close only after a verified save. Escape keeps editing. A manual save requested during autosave waits and writes the latest edits.
- Windows filename suggestions preserve version numbers, punctuation supported by Windows and Unicode. Existing files at a name inferred by adding an extension are protected.
- Simultaneous new sessions receive separate IDs even in the same Windows clock tick. IDs already in saved projects stay intact.
- WAV imports use a private, paged PCM cache like the other supported audio formats. Standard WAV files can now extend beyond the old 57.6 million-frame threshold, subject to the two-hour import limit and the container's size limits.

### Evidence

The device-free verifier now follows a 6.75-second partial, synthesized performance from a blank timeline through the input meter, stop, 11-note transcription, two track placements, undo, redo and reopening. It checks that the original samples survive unchanged. Recording through actual Windows hardware and listening still require a separate hands-on pass.

## 0.2.0-rc3 | Private Windows x64 candidate | 16 December 2026

### Make and rehearse a section

- Import MIDI as blocks by dropping a file or using File. Add parts to an existing vocal and keep the song's tempo. Open MIDI as session remains available for a complete arrangement.
- Play group rehearses the open occurrence through its own channels and the master. Loop now repeats inside the running audio worker, carries the delay across the boundary and retains timing at 44.1 and 48 kHz.
- Use the clickable song and parent names, Back or Alt+Left to navigate nested timelines. Group previews show child notes and waves. Fit uses the timeline width even with a long group name.
- Open the original Lantern Steps example to explore an eight-note guide, three contrasting sections and a separately editable ending.

### Check and export a master

- Check master measures the whole mix with the selected release. Review integrated loudness, sample peak and true peak. Click the waveform, Go to peak or First clip to return to the song. Playback and fader positions remain under your control.
- Export a lossless 24-bit FLAC in addition to WAV. Both integer formats use the same dither. The file worker decodes and verifies the staged FLAC before publishing it to the chosen local path. No external encoder is needed.

### Corrected since RC2

- When clips are grouped again inside a shared section after a tempo change, preserve every occurrence's original dry audio frame.
- Undo back to a saved project clears the unsaved indicator. Save after undo keeps Redo. A command revision still advances on every history operation.
- Project shortcuts work after focusing a button. Text fields keep their own undo. Seeking cannot move the cursor while a take is running.

### Review still required

This candidate has a separate directory and no automatic installation step. The Windows association may still open a previous installed copy. Use the executable beside this file during review. Native chooser interaction, real audio timing, listening and the owner's private style exercises with a real vocal remain open. See Validation.md before using a valuable session.

## 0.2.0-rc2 | Private Windows x64 candidate | 16 December 2026

The package contains Tracknest.exe. Build.json identifies the exact local source commit and executable SHA-256. RC1 remains unsuitable for valuable projects.

### Fixed after RC1 review

- Refuse stale saves and autosaves, including after a move, a competing claim on a new name or a protected recovery. Ordinary saves preserve the previous verified project. Indexed audio stays readable during atomic replacement and rejects in-place mutation on Windows.
- Bring retained unplaced Bass and Chords hums and unused chops across from legacy projects. Keep the original files unchanged.
- Keep exact vocal samples when copying a group or a nested child in place. Use the selected occurrence for split, bounce and arrangement length. Extend parent arrangements when children grow. Count song occurrences through repeated groups.
- Pan each source independently. Mixed mono and stereo placements keep stable levels. Child strip meters combine linked occurrences by track ID.
- Keep dropdown clicks out of the piano roll, require a drag before snapping a note edge, reserve consistent inspector space and reveal new tracks. Keep the scrollbar below the empty arrangement.

### New in this candidate

- Record a line, Draw a pattern and Import audio on the blank canvas. Tab prioritises these actions. Go to start returns the playhead to the beginning. The window and compact header show the active project and unsaved state. The note duration menu shows musical values and custom precision.
- Direct audio import for MP3, FLAC, AIFF, Ogg Vorbis and standard unprotected M4A alongside WAV. Decoding and source hashing run off the interface thread. Batch import commits as one undoable edit. Version 2 export manifests distinguish source-native frame boundaries from placement trim.
- Silent input diagnostics and keyboard-focus screenshots from the executable. See Validation.md for exactly what each check covers.

### Open acceptance items

- Review the visible Windows dialogs, shell launch, keyboard navigation, scaling and actual default selection. A hidden graphics preflight alone cannot verify a user's desktop.
- Check a live take with explicit permission, wired loopback timing, simultaneous playback and input, audible transitions and export listening on a second player. Automated runs use generated material with audio endpoints off.
- Edit a real vocal and reconstruct contrasting sections from blank by hand. Use original or authorized material for listening tests. A decoder or waveform check alone does not pass these tasks.
- Automatic latency compensation, tempo ramps, drawn automation, independent bus routing, third-party insert hosting, an external MCP transport and compressed master delivery are outside this candidate. Loop restarts can have a short gap. The native meter shows sample peaks. QA measures true peak externally.


## 0.2.0 · Windows review candidate · 16 December 2026

- Replaced the fixed-bar startup view with a native empty multitrack arrangement. Added Create, Mixer and Export workspaces, keyboard shortcuts, a block bin, waveform previews and tempo points.
- Preserved the original voice-to-note analysis. Added dry takes, adjustable source regions, note editing, instrument audition, explicit harmony choices and the original 28-preset bank.
- Added nested group editing, Linked Copy, recursive Deep Copy, independent replacement, separate bounce, one-step gesture undo and stable object identities.
- Added stereo rendering, bounded playback queues, smoothed faders, meters, pan, solo, mute, three-band EQ, compression and a fully wet shared delay.
- Introduced portable `.nest` files with deduplicated media, checksums, verified replacement, backups, autosave and recovery. Kept `.looproom` and interim `.tracknest` import-only. Added a reversible Windows handler registration script.
- Added stereo WAV masters, aligned direct and return stems, group or exploded block bundles, placement manifests and metrical MIDI interchange.
- Added a versioned in-process request layer and reproducible Windows checks. Corrected cross-clip double-clicks, overlapping mixer controls, multi-step fader undo and an early-stop recording crash caught by these tests.

### Known limits

This is a candidate for private evaluation. Native windows, file dialogs, hardware capture and real-time listening require interactive review. Automatic hardware latency compensation is absent. Loop restarts may leave a short gap. This historical entry covers the first candidate. Its audio input was WAV or explicitly recorded PCM.

## 0.1

Preserved the original Windows prototype and its legacy project reader as the compatibility baseline.
