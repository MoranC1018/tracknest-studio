# Tracknest Studio | Workflow coverage

The product goal is an audio workshop where a musician can finish a vocal-led song and a beat-led song in one project. Record a part, repair it, build an arrangement, automate changes, mix and deliver files. Keep Arrange, Create, Mixer and Export as the default route. Reveal detailed operations next to the selected sound, note, clip or channel. An empty session starts silent.

## What works and what still requires another tool

**Baseline** covers the private 0.2.0-rc5 build. The middle column names the work through 0.2.0-rc13 or the next priority when marked planned. The final column records open work. A check in the offline suite establishes a repeatable file or sample result. Input quality, discoverability and listening still require a person.

| Task | Available at baseline | Through RC13 and immediate priorities | Open work in likely order of use |
| --- | --- | --- | --- |
| Keep a sung performance | Explicit arm and start, dry mono take, count-in, stop and retain a partial take, rescue WAV, mono pitch extraction and harmony audition | Choose a mono port or stereo pair, monitor independent input levels, retain recording cues, adjust known delay, align by frame, punch in against a backing lead, loop a passage into separate tracks and choose phrases with crossfades, comparison playback and a separate editable result | Measure physical latency and drift, reopen the lane choices themselves, optional headphone monitoring with feedback protection |
| Repair a source | Original waveform, frame/time trim, coupled speed and pitch, non-destructive clip split, fades, gain and balance | Separate input waveforms, frame ranges, channel matrix, extraction, split, paired rejoin, editable range gain, silence, fades, sample zoom, peak navigation, independent gain points, reverse, DC removal, peak normalization and before/after audition | Preview de-click and noise reduction, restore overloaded passages and compare levels before committing |
| Match the groove | Step tempo points, musical and absolute placement, note drawing, durations, velocities, 28 instrument presets, MIDI files | Solo an input for transcription, preserving the original stereo take | Independent pitch and time, transient markers, groove templates and drum lanes, richer MIDI editing and recording, tempo ramps |
| Arrange and revise | Linked and independent blocks, editable nested arrangements, move and split, bounce to another block, undo and redo | Preserve shared and independent channel edits, draw beat-relative track volume in a song or group, nudge precise points and bypass the curve | Searchable commands with shortcuts, pan and effect automation, recording fader moves, drag-copy ranges of tempo and automation with explicit preview |
| Mix and route | Track and master levels, mute, solo, polarity, pan, EQ, compressor, shared delay, output meter, offline loudness and true peaks | Input-to-output matrix, mono check and track volume automation ahead of the meter and send | User-created buses, channel strips with ordered effects, pre/post sends, separate returns and sidechains, monitor solo, gain reduction and spectrum meters, latency compensation |
| Finish and share | 24-bit WAV and FLAC, float WAV, MIDI, time-aligned stems plus wet return once, grouped or expanded block WAVs with placement metadata | Compare channel repair, automated stems, reusable group levels and the shared wet return sample by sample | Render selection and regions, multiple sample rates and dither choices, additional interchange and delivery formats with codec tests, final limiter with bypass and level-matched comparison |
| Extend | In-process permissioned version 1 edit API, no external listener | Split, join, extraction and routing share the checked transaction and undo path | Separate opt-in MCP adapter over local standard I/O for edit automation. Evaluate audio plugin hosting separately for scanning, isolation, real-time processing, offline rendering and saved state |

### Interaction priorities

A block is reusable content. A clip is one placement. A track mixes placements. A group contains editable tracks. A source is the immutable recording. Changing content must explain which placements will follow it. A clip edit belongs to that occurrence. A destructive operation must offer a separate result or a reversible transaction.

Keep the top-level pages stable. Direct controls handle common jobs. A detailed inspector holds precision controls and routing. Search should resolve the same commands as buttons and keyboard shortcuts. Text fields own typing while focused. Escape cancels a pending operation or keeps a recording. One completed drag gives one undo step. Preserve visible keyboard focus, a path back from each nested view, a session name and an unsaved indicator at compact widths.

## Release exercises

Run from blank, once without instructions and once with the shortcuts and advanced controls. Record the first missed action, every trip to another application and the time to a verified export. A scripted fixture supplements these exercises.

1. **Vocal-led song.** With an informed singer, connect headphones and opt in to a short recording. Keep the dry vocal. Punch in three times over one phrase, stop partway into the third pass, choose part of the second pass, compare a hard cut and a crossfade, then undo and restore the result. Turn a second hummed part into notes and select the instrument. Correct a deliberately mismatched stereo backing source. Build a larger section, link its first repeat and fork a later one. Add a tempo change under the retained voice, automate one transition and mix. Reopen, compare actual timing and listen to WAV, FLAC, stems and an extracted block.
2. **Beat-led song.** Program a short rhythm from the grid and layer a bass and counterline. Import an original stereo loop. Inspect each input, swap or repair one channel and test mono compatibility. Vary a repeated phrase inside a nested group. Compare a hard cut with a ringing return, use a tempo change, automate the lift, then reopen and reconstruct the print from aligned stems. Check portable copies on a different path.
3. **Failure rehearsal.** Cancel a file chooser and a long export. Open two windows on one session and try to overwrite the first edit. Recover an autosave. Test missing media, truncation, a full output destination and device loss. Confirm that the last verified project, immutable originals and earlier exports are recoverable.

Test a vocal-led song plus a contrasting arrangement at each major checkpoint. Keep personal listening references, analysis and recordings outside the source repository.

## Performance and evidence

Log executable hash, build profile, device, sample rate, buffer and workload for each run. Compare cold and warm startup to the first interactive frame. Time project open, zoom, seeking, editing and save on a long recording and a dense nested session. Measure working set separately. Track median and 95th-percentile input-to-frame latency and the longest stall. For a sustained physical playback and recording run, count underruns, overruns and lost samples, inspect callback time against the actual device period, measure wired round-trip offset and drift at the start and end. Require an uninterrupted reference pass before release. Synthetic and physical measurements must be reported separately.

## Reference decisions

- [Audacity stereo splitting and joining](https://manual.audacityteam.org/man/splitting_and_joining_stereo_tracks.html) distinguishes retaining a side from centering a mono channel. Make the result type and level convention visible before using it.
- [Adobe Audition Channel Mixer](https://helpx.adobe.com/ph_fil/audition/desktop/effects-reference/amplitude-compression-effects.html) and [routing controls](https://helpx.adobe.com/ph_en/audition/desktop/mixing-multitrack-sessions/multitrack-routing-eq-controls.html) separate input correction, track processing and destination. Put the source matrix at the waveform.
- [Ableton Live mixing](https://www.ableton.com/en/live-manual/12/mixing/) and [mixer sections](https://www.ableton.com/en/live-manual/12/the-mixer/) distinguish stereo balance, independent channel positioning, sends and returns. Keep advanced routing optional and use a visible tap point.
- [REAPER render settings](https://www.reaper.fm/sdk/reascript/reascripthelp.html) distinguish master, tracks, selected items, a render matrix and tail policy. [Logic Pro track export](https://support.apple.com/en-ke/guide/logicpro/lgcpb27f70f9/10.7/mac/11.0) provides a second reference for separate track files. Keep the destination, shared returns and range explicit before writing.
