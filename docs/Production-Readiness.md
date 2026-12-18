# Tracknest Studio production readiness

**Present** means there is an implementation and a way to exercise it. **Incomplete** means a known gap remains. **Missing** means the workflow is unavailable. **Verified** means the specific linked check ran on the candidate and its result was reviewed. An automated check covers only its stated inputs. Use [the Windows validation guide](Validation.md) for the separate hands-on decision.

| Area | Status | Evidence to review and remaining check |
| --- | --- | --- |
| Blank song, takes, patterns, groups and timing | Present | [Arrangement](../app/tests/arrange.rs), [group identity and recovery](../app/tests/storage.rs), [musical edits](../app/src/edge_gate.rs). Repeat a verse, deep-copy a fill, change the tempo and reopen. Check the dry voice stays on the same sample. |
| Recording, extraction and performance | Incomplete | [Take timing](../app/tests/take_timing.rs), [punch and loop recording](../app/src/punch_gate.rs) and [comping](../app/src/comp_gate.rs) use test inputs. Check a real input, consent, latency and monitoring with a performer. |
| Natural keys, plucked or strummed strings, bass, percussion and pads | Incomplete | [Preset tests](../bank/tests/bank.rs), [dynamic response](../bank/tests/expression.rs) and [portable instruments](../app/src/instrument_tests.rs) cover synthetic inputs. Compare dynamics, attack, decay, repeated notes, chord movement and stereo depth by ear. Review licences before adding any recorded material. |
| Expression and rhythm | Incomplete | [Beat grid](../app/src/beat_gate.rs) and [note timing](../app/src/edge_gate.rs). Check note length, velocity, groove and articulations in the editor and in the render. |
| Non-destructive waveform work | Present | [Channel routing](../app/src/stereo_gate.rs), [repair](../app/src/repair_gate.rs), [clip fades and gain](../app/tests/edges.rs) and [time and pitch](../app/src/elastic_gate.rs). Compare saved output with the original PCM hash. |
| Strips, buses and automation | Present | [Mixer](../mixer/src/lib.rs), [bus routing](../app/src/bus_gate.rs) and [mix automation](../app/src/motion_gate.rs). Verify faders, pan, mute, solo, EQ, compression, meters and output headroom. |
| Reverb, echo and routing | Present | [Room and echo](../mixer/src/space.rs), [render and stem checks](../app/tests/space.rs), [mixer interactions](../app/src/bus_control_tests.rs). Tempo crossings, bypass, order, independent sends, tails and a single wet return have synthetic tests. Listen to the decay, transients and live parameter changes. |
| Menus, commands and in-app help | Incomplete | [Command search](../app/src/find_gate.rs), [menu and keyboard walkthroughs](../app/src/menu_tests.rs). Repeat the no-search walkthrough in the native build with a first-time user. |
| Shared editor and keyboard focus | Verified | At `dcffdf7`, [menu tests](../app/src/menu_tests.rs) and the [reopened Side Street test](../app/src/panel_tests.rs) passed. Escape kept the lane open, Delete protected the clip and undo in Mixer restored the selected pan curve. These are offscreen editor checks. |
| Native close and reopen | Verified | At `d042d2f`, [Windows panel lifetime](Validation.md#windows-panel-lifetime) covered restoring a four-window layout, exiting cleanly, cancelling an unsaved close, saving on exit, comparing the backup and reopening the mute change. Monitor was muted. |
| Display changes | Incomplete | [Layout recovery](../app/src/workspace.rs) checks saved rectangles against available displays. Test unplugging a physical display, mixed scaling, drag and focus across three physical monitors on the proposed build. |
| Earlier examples | Verified | At `dcffdf7`, the [archive comparison](Validation.md#opening-earlier-files) matched current playback and export after moving and reopening format 15 copies of synthetic examples from formats 2 through 13. Input bytes stayed intact. |
| Version and recovery safety | Incomplete | [Storage](../app/tests/storage.rs), [format migration](../app/tests/compatibility.rs) and [Cancel](../app/src/compatibility_tests.rs). Repeat the file picker and refusal check in Windows. |
| Delivery | Present | [Masters, stems and separate blocks](../app/tests/production.rs), [time selections](../app/src/excerpt_gate.rs). Inspect WAV and FLAC samples, aligned stems, tails, cancellation and clipping. |
| Feature wiki and help | Present | [Feature index](Features.md), [Guide](Guide.md), [workflows](Workflows.md), [links](../packaging/check_help.py), [command coverage](../app/src/find.rs) and [offline reader](../app/src/menu_tests.rs). Test the labels, guidance and real user tasks in the same change. |
| Development reviews | Incomplete | [Windows workflow](../.github/workflows/checkpoint.yml), [gate regressions](../packaging/test_checkpoint.py) and [packaging](../packaging/bundle.py). Record separate exact-head push and pull request results for every proposed revision. |
| First-use and listening | Incomplete | Use [the hands-on procedure](Validation.md). Build an editable vocal-led arrangement and a contrasting beat-led song. Compare equal-loudness backing and full mix, document remaining audible differences and get listener review. Keep private music and results outside this repository. |

## Next acceptance work

1. Establish the Windows workspace. Check the menus, docking, shared transport, undo and safe layout recovery. Repeat the file-version, portable instrument and effects checks on the same candidate.
2. Revisit a short private verse and chorus in a new editable project. Concentrate on a few well-played instruments and the room around them. Compare the backing first, then the mix with the separate vocal. Keep the previous project and exports. Compare with constant gain, document the remaining differences and extend the test beyond the excerpt. A listener decides how close it sounds.
3. Test a singer starting from a raw idea independently of the reference arrangement. Run the synthetic pitch and timing case alongside the sound work. Include a participant for capture and monitoring. Avoid new requirements for source recordings. Complete the beat-led contrast in [Workflows](Workflows.md#release-exercises).
4. Check each proposed revision on development push and pull request, including packaging. Keep the manual listening and hardware decisions separate. Defer specialist tuning, broad plug-in hosting and large library expansion.

### Singer from a blank project

Try the visible actions first, without Find or instructions, then repeat with shortcuts. Record the first unclear choice or external tool needed. Check that the microphone stays closed at launch, headphones start at a safe level, source and destination are obvious and deeper controls stay optional.

| Stage | State | Evidence and next check |
| --- | --- | --- |
| Sketch, tempo and sections | Present | [Ranges](../app/src/range_gate.rs), [timing](../app/tests/arrange.rs). Hum a line or draw a pulse. Name two sections and change the second tempo. |
| Capture and monitor | Incomplete | [Input routing](../app/tests/routed_capture.rs), [monitor mix](../app/src/monitor_gate.rs), [latency](../app/src/timing_gate.rs). With permission, select the port, check the meter, record a dry voice and unplug safely. Check cue balance and drift. Headphone playback alone does not establish live input monitoring. |
| Choose and shape a take | Present | [Comp](../app/tests/comp_editor.rs), [take choices](../app/src/draft_gate.rs), [edges](../app/tests/edges.rs), [level](../app/tests/volume_editor.rs). Compare two passes, crossfade the chosen line, trim and lower a breath. Undo without losing either take. |
| Synthetic note and phrase correction | Verified | At `5323ca3`, the [native save, restart and export check](Validation.md#correcting-recorded-audio) preserved the adjoining notes, source bytes and exact movement of the late phrase. Monitor was muted. |
| Correct one recorded note and a late or early phrase | Present | [Correction engine, copy identity, exports and portable save](../app/tests/local_correction.rs) and [Audio menu, selection, keyboard, comparison and reset](../app/src/correction_controls.rs). Check seams and vowel quality with a singer. Editing a transcription remains a separate instrument operation. |
| Align doubles and harmonies | Incomplete | [Take alignment](../app/src/take_gate.rs) and [transcription workflow](../app/tests/workflow.rs). Compare a second performance by ear. Try a harmony explicitly, record or edit the chosen part, and retain the lead and unselected takes. Check both attacks after the tempo change. |
| Produce, recover and deliver | Present | [Automation](../app/tests/motion_mix.rs), [sends](../app/tests/space.rs), [recovery](../app/tests/storage.rs), [output](../app/tests/production.rs). Ride the vocal, listen across a pause, save a separate version, reopen and compare the master with the aligned dry paths and wet return counted once. |

#### Local correction acceptance

Use an original synthetic or private line containing three neighbouring notes, a slow entry slide, vibrato and a separate early or late syllable. Select only the middle note. Preview a small offset in cents against dry at the same cursor, without snapping away the slide or vibrato. Move the second phrase by a known number of frames within its surrounding gap. Compare attacks, pitch contour, endpoints, silence and seams by ear and measurement. The first and last notes and all unselected audio must remain in time. Check an unselected channel, overlapping edits, a boundary too short for a clean transition and a cancelled edit. Reset or undo back to the exact dry samples. Redo, save, move, reopen and compare the master and aligned isolated vocal with the preview. Verify unchanged source hashes and separate linked and independent placements.

### Instrument priorities

- **Incomplete** — A few convincing instruments take priority. Compare acoustic and electric strings, bass, natural keys, percussion and pads using genuine differences in attack and decay. For guitar evaluate per-string tuning and voicing, direction, timing between strings, cadence and damping. For drums check each piece's pitch, decay, accent and groove. For keys compare touch and sustain. Existing [strum and sample tests](../app/src/instrument_tests.rs) cover only part of that work.
- **Missing** — A right-click performance override should name its scope. Indicate changed values on the affected clip or event, show inherited settings in the tooltip and provide reset. A placement override follows a copy as a distinct value. Editing an event in shared content should identify the linked instances it will change. A deep copy must isolate nested content too. Test inheritance, reset, undo, reopen and the resulting sound at each level.
- **Incomplete** — Keep quick audition and a family browser. Allow explicit pins that never displace a user's choices. Do not add favourites silently. Test selection, preview, removal and a missing source.
- **Missing** — Longer-term coverage includes the standard orchestral strings, woodwinds, brass, percussion, harp and keyboard families and traditional Irish instruments such as bodhrán. Require instrument-specific sources, performance examples and documented recording and redistribution rights before inclusion. Do not infer authenticity from a transposed patch.

## Candidate record

Record the source revision, executable hash, native and automated checks, observed failures and tests still needing a participant. Mark only a tested row Verified and state its limits. Run the [source checkpoint](Development.md) before sharing code. Release approval is separate.
