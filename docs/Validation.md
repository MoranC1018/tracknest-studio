# Tracknest Studio validation

This Windows x64 development build needs hands-on review. **Build.json** records the exact source revision, executable SHA-256 and synthetic report for the packaged application. **SHA256SUMS.txt** beside the ZIPs identifies the archives.

## Drag and undo

1. In Arrange at 1/16 snap, use a saved song with a pattern four bars long and a second track. Drag the pattern from Blocks to bar three on that track. Count one extra linked use. Move the middle back a bar, then drag the left trim grip one beat to the right. Expect tick 4,800, offset 960 and length 14,400.
2. Press Ctrl+Z three times. Check that each step reverses one edit, the use count returns to its original value, the title loses its asterisk and the status bar no longer reports a trim. Redo once, then undo again. An active warning should remain visible.
3. Try a quick release followed by a move away. Check the release position wins. Cancel a drag with Esc. Save the restored song as a separate file and compare placement IDs, shared blocks, mix, timing and sources with the first file. The next available ID can advance to avoid reusing one handed out during the test.

## Windows panel lifetime

Check the taskbar with two current portable builds launched from different folders. Use separate synthetic projects. With Windows grouping enabled, expect a single Tracknest group with both project titles. Keep the system preference unchanged. Float Mixer and Create, minimise a panel, then select it in **Window**. Check that the panel returns and no extra taskbar button appears. Close one project and check the other remains editable. Record a visible taskbar result separately from the Windows process identity and child viewport tests. Older builds without the shared identity may still have separate buttons.

1. Launch the tested executable with a disposable copy of **Side Street**. Right-click **Mixer** to list the attached displays. Dismiss the menu, close the clean main window and check that the process exits. A black window or an exit callback alone fails this test.
2. Repeat with a floating **Mixer**, then with **Arrange**, **Create** and **Mixer** on separate displays when available. Drag a tab away to float it and drag the header onto the tabs to dock it. Verify the headphone status matches across windows. Edit **Answer** in **Create**, undo from **Mixer**, then check the main title and the note count. Run transport with Monitor muted.
3. Close a child, then reopen it from **Window**. Save a layout, reset it, restore it and check focus and position. Remove a display and reopen the layout. Each panel needs a reachable title bar or a docked tab. Record simulated and real display changes separately.
4. Close the main window with an unsaved mute change. Cancel once and verify the edit survives. Repeat with **Save first**, verify termination and reload the edited copy. Compare the untouched example hash.

For a repeatable offscreen check, load the build environment and set `TRACKNEST_PANEL_VIEWS` to a new empty directory outside tracked source. Run the test below. Remove the environment variable afterwards. The test makes Side Street in the editor, reopens it, detaches Mixer, opens Pan on the Guide track, dismisses Window with Escape, bypasses the curve and undoes from Mixer. Four PNGs show the actual editor and child viewport. The Windows checks above still require native windows.

```powershell
cargo test --manifest-path app/Cargo.toml --offline --locked --lib automation_runs_from_the_first_kick
```

## Opening earlier files

The [compatibility suite](../app/tests/compatibility.rs) has an independent synthetic format 2 writer. The [desktop test](../app/src/compatibility_tests.rs) covers the launch handler, Cancel and Escape with an edited session still open. For the optional historical check, put copies of original generated examples from formats 2 through 13 in a separate directory. Set `TRACKNEST_OLD_EXAMPLES` to that directory for this process and run the following after loading the build environment.

```powershell
cargo test --manifest-path app/Cargo.toml --locked --offline --release --test compatibility -- --include-ignored --nocapture
```

For each archive, change an inaudible room parameter, save a new format 15 file, move it, reopen it and check all metadata and every floating-point stereo sample against the pre-edit render. Verify that the input bytes stay unchanged. This comparison uses the current renderer on both versions. A comparison against a recording from an earlier renderer is a separate listening test.

In the real app, open an earlier example, add a reverb send and press **Ctrl+S**. Cancel the new name once and check the title and old file. Repeat with a new name. Reopen it and compare the mix. Open an unknown future format and confirm the two version numbers and the intact previous session.

## Starting in the middle of a song

1. Use a multitrack session with sustained notes, a tempo change and audible effects sends. In **Arrange**, choose **Fit** and mute playback in **Monitor**. Pick a cue midway through the song, let the cursor rest and press **Play**. Read the startup padding and queue report. Play through the full tail. Verify that the clips stay visible and the cursor returns to the starting position.
2. Use **Go to start**, click the same cue and immediately press **Play**. Record both results. Repeat after a mix edit, Undo and reopening. Listen separately at a safe level. The [cue tests](../app/src/cue_tests.rs) check matching samples and cancellation. The [timeline tests](../app/src/cycle_controls.rs) check the last page and return position.

At `bee41d2`, a 12-track Windows session at 48 kHz started from 28.663 s with 1,056 frames of startup padding after resting and 69,696 on the immediate jump. Both 27.98 s runs reported zero queue gaps. Arrange paged into empty space for the tail. At `77ba2b8`, the parked run reported 1,056 frames again, with 2,799 buffers and no gaps. The fitted clips stayed visible and the cue returned to bar 13. These are single-run queue observations with Monitor muted. Measure hardware latency and check audible transitions separately.

## Correcting recorded audio

Open an original or synthetic three-note line in a blank project. Use **Audio → Correct pitch and timing**. Compare the middle note at +35 cents against dry. Check that the other notes stay fixed and the slide and vibrato remain audible. Apply to one input, reset and try both. Include quiet space around a later phrase and move it earlier by 20 ms. At 48 kHz its onset and end should move by exactly 960 frames. Compare at the same playback position. Test a gap too small, a partial overlap, cancellation and keyboard undo. Keep the old project when asked to Save As. Reopen the copy, select the mint mark and listen to the master and isolated stem.

At `5323ca3`, a Windows walkthrough started with a blank session and imported five seconds of original synthetic voice-like sound. Both preview controls left the document clean with Monitor muted. Reset cleared only one edit and Undo restored it. Reopening a format 2 project and using Ctrl+S for these edits prompted for format 16. The earlier file kept its SHA-256. Launching the copy reopened both edits. The float exports measured a median change of +35.47 cents for +35 requested and an exact 1,920-frame advance for a 40 ms correction. All 120,960 frames outside the selections were identical to the dry export. Recombining the 240,000-frame direct stem and silent return with the master gain matched within 0.000000017. A fresh visit initially showed an overlap warning for a valid take. At `bee41d2`, **Correct a note** opened the saved +35-cent range from 1.100 s to 2.180 s directly. The second mint mark recalled the 40 ms advance. A real singer, microphone and audible monitor remain separate checks.

The [engine tests](../app/tests/local_correction.rs) check source hashes, channel isolation, stereo phase, stored maps, copy identity and actual samples. The [editor tests](../app/src/correction_controls.rs) use simulated sound. Review audible quality separately.

## Add a late intro

From the first song bar, sketch a pattern and a recorded part, then add two more sections. Put a tempo change and a volume ramp in the first section. Save a named range on the ruler. Choose **Arrange > Add opening bars…**, check the length and cancel. Repeat with four bars. Confirm that the old first beat starts on bar five, the voice moves by the opening duration, the automation and tempo move together and the named range still selects the passage. Check linked repeats and a saved take edit. Undo, redo, reopen and compare exports. [Timing tests](../app/src/opening_tests.rs) also check a start between ticks, rehearsed cues, an implicit level ramp and capacity failure. [Menu checks](../app/src/menu_tests.rs) cover the compact window and keyboard cancellation.

## Change a drum sound

1. From **Draw a beat**, play a kick on beats one and three and a snare on two and four. Nudge one hit, tune the row and make two linked placements and a separate Deep Copy. Save.
2. In **Drum sounds**, choose **Use Wire Snare**. Check the level, pitch, notes and the late hit. Undo and redo. Try the kick and hi-hat pairs too. Leave the independent copy unchanged. Compare the [editor](../app/src/beat_controls.rs), [linked and independent edits](../app/tests/beats.rs) and [MIDI kit mapping](../app/src/midi_tests.rs).
3. Save a new format 18 copy, reopen it and listen to the mix and separate drum blocks. Check [older files and unused patterns](../app/tests/playing.rs), [resonance and tuning](../bank/tests/tuning.rs) and [dynamics](../bank/tests/expression.rs). Verify the original bytes. Test the refusal in an older app on a separate disposable session.

4. From that saved example choose **Use Stage Kick**, **Use Live Snare**, **Use Loose Hat** and **Use Rim Click**. Listen to soft and hard hits, undo, redo and check timing. Make a new **Picked Bass** pattern. Touch two different notes, repeat a pitch, then leave a gap. Compare the slide with a fresh attack. Save under a new name, reopen the format 22 copy, export and check [playback against the WAV](../app/tests/colour.rs). Confirm the format 18 file is unchanged.

## Compare two mono leads

1. In **Create**, draw one low note lasting four beats, then two touching notes with a jump in pitch. Save the initial pattern with **Air Lead** in a disposable project.
2. Compare **Brass Saw** and **Drift Lead** with **Try melody**. Lower **Velocity** on the first note. Check the changing brightness, release and continuous pitch on the connected Drift Lead pair. Listen again with a gap. Make sure the [picker](../app/src/playing_controls.rs) leaves the linked copies alone until **Apply sound**, and undo restores both.
3. Keep both sounds in the bin. Use **File > Save project as** with a fresh name, reopen and seek into the glide. Compare the exact [float WAV and playback samples](../app/tests/colour.rs). Check the older project still sounds the same and retains its original bytes. Test the format 26 warning on a separate older build.

## Shape a bass slide

1. Draw two different low notes in one Picked Bass pattern. Let them touch. Place it twice with **Linked Copy**, then save. Try **Performance > String contact** at 90% on one clip, compare the two attacks, undo and redo. Check the [preview and reset](../app/src/playing_controls.rs) at both window sizes.
2. Leave a short gap before the second note. Compare the distinct pick attack with [the connected slide](../bank/tests/contact.rs). Listen to the whole pattern in each case. Restore the slide. Confirm that changing the sound leaves the control inactive and **Inherit** removes the stored value.
3. Raise **Attack** and **Tone** on the arriving note, then add **Damping** to the first note. Check that the slide still has a continuous onset. Seek into the first few milliseconds and verify the [note touch transition](../app/tests/playing.rs).
4. Save a new format 25 copy with contact applied, reopen and compare playback, a seek into the transition and float WAV samples. Confirm the [original file, linked placements and deep copies](../app/tests/playing.rs) retain the expected settings.

## Compare a drum row with one accented hit

1. Choose **Draw a beat** and put two hits on the second kick row. Choose **Drum sounds** and **Use Stage Kick**. Save the untouched session. Right-click the row, compare **Drum body** at 0% and 85%, then apply. Right-click one hit and enter 0%. Check the other hit keeps the changed sound. Use **Inherit** and compare again. Check [the controls and preview](../app/src/playing_controls.rs) at compact and normal sizes.
2. Try a quiet and a loud **Rim Click**. Listen for the change from the stick edge to a rebound. Compare the snare sustain, the two cymbals and the clap tail with the setting off and on. Check the [instrument tests](../bank/tests/drum_body.rs).
3. Change to a sound without this control. Check that the setting is inactive. Undo, save a new format 24 copy, reopen and compare playback and a float WAV. Verify the earlier file is unchanged and [nested copies and pinned zeros survive](../app/tests/playing.rs).

## Check the upright after a sound change

1. Save a short Bright Upright pattern without overrides. Make a Linked Copy. Choose **Performance > Octave ring** on the shared pattern and compare 0%, 50% and 100% at the same velocity. Check the [hammer and release](../bank/tests/colour.rs). Apply 80%. Use **Note touch** to set one note to 0%, then pin 50% on one clip. Compare the two placements.
2. Change to another instrument. Check that the saved setting shows **Inactive**. Use **Inherit**, apply, undo and return to Bright Upright. Check [the preview and reset controls](../app/src/playing_controls.rs) at compact and full width.
3. Save a new format 23 copy. Reopen it and compare the two placements with a float WAV including tails. Confirm the [earlier file and explicit zero](../app/tests/playing.rs) survive. Compare the result in mono and stereo.

## Compare an instrument and its chorus

1. Draw a short pattern with alternating soft and strong notes. Place it twice using **Linked Copy**. In **Create**, choose **Paired Strings** and press **Try melody**. Check that the original plays on the timeline until you choose **Apply sound**. Check both placements and Undo. Compare [the preview test](../app/src/playing_controls.rs) and [pick and release tests](../bank/tests/courses.rs).
2. In **Mixer**, open **Chorus** on this track. Adjust **Rate**, **Depth** and **Mix**. Toggle **Chorus** off and on. Confirm that the values persist and that the buttons stay in place as the peak changes. Repeat on a bus. Compare the direct sound, stereo and mono playback, and an [aligned stem export](../app/tests/chorus.rs).
3. Try each edit on a separate older project. Check that custom chorus settings require format 19, even on bypass, and that Paired Strings requires format 20. Save each upgrade under a new name, reopen it, check the linked placements and verify the original file hashes.

## Performance overrides

1. Make a short pattern in Create. Place it twice using Linked Copy. Deep Copy the second clip and check that the copy has a new track. Start with Monitor muted for interaction checks.
2. Open the first pattern. Set **Performance** to −7 cents. Right-click one note and set **Attack** to +5 dB. Compare **Hear original** with **Hear changes**. Check the linked count, then Tab to **Apply** and press Enter. Confirm both shared uses changed and the independent copy stayed dry.
3. Right-click just the second clip. Set **Tone** to +6 dB, **Attack** to −3 dB and **Damping** to 14 dB/s. Cancel and verify no revision change. Apply, hover over the mark and release only the attack setting. Check that the shared note accent returns. Test Undo, Redo, **Reset all** and an explicit zero.
4. Repeat in a detached Create panel with a drum row and one hit. Try tuning a kick down 120 cents, damping its tail and accenting just the last hit. A single right-click keeps the hit. A right-drag erases the stroke in one transaction. Closing a draft leaves the old values.
5. In the nested tracks, set the kick clip to +100 cents. In **Beat grid**, set a hit to −140 cents and listen to both previews. The kick should still be +100 cents. Set **Attack** to +6 dB on the hit and hear it change. Apply, then release the clip's tuning with **Inherit**. Check that only the edited hit now plays at −140 cents.
6. Start from an earlier format, save a new format 17 copy, relaunch and compare the float master and stems to the same performance before saving. Verify the original hash and that an older build refuses the new file. Listen separately at matched loudness. Note any artifacts, headroom loss or differences between isolated and mixed playback.

## Editing an extracted instrument note

Start at 96 BPM. Import the original synthetic **Verification/Sections/Dry guide.wav**, choose **Reed Organ** and leave **Snap** off. Extract eight notes and place the melody and dry take on separate tracks at bar one. Save a copy. In the melody, drag the third note from F4 straight up to F♯4. Its start must remain 1932 ticks and its length 891 ticks. Check Undo, Redo, save and reopen. A deliberate move one sixteenth to the right should snap to tick 2160. The dry take should still start at frame zero and last 240,000 frames.

## Changes to check in 0.2.0-rc27

1. Start with a blank window. In **Create** open **Choose devices**, compare a numbered row with **Windows default**, change a tentative choice and press Escape. Check that nothing started, the song stayed clean and the previous choice remains. Repeat with **Ctrl+K** and the arrow keys. At compact width, check that Tab can reach **Use devices**.
2. With a listener present, check physical volume first. Select a specific output. Verify the song, a take and an instrument all reach that output. In **Monitor** change only the output. Check that the input stayed closed and the next recording requires a fresh device check. Confirm that a second window keeps its own choices. Reopen the song and compare exports with and without a monitoring change.
3. Only with an informed performer, choose an input and check the channel order before starting. Test a permission refusal and disconnect during a disposable take. Inspect retained audio, undo and redo. Confirm that a replacement with the same name or a newly changed Windows default cannot begin capture without confirmation. Repeat a wired timing check only on a safe line-level return with the listener disconnected.
4. **Verification/Recording** uses generated equipment and a silent 44.1 kHz take on channels 2 and 1. Check the two portable examples, left-only repair, 360-frame correction, exact output and stem sums. Confirm that the listening-only choice leaves the mix unchanged. The screenshots show simulated devices.
5. Compare the first late callback, run count, longest run, worst delay and missing frames in a paced software check. Record Windows hardware timing separately. Repeat the native dialogs and participant checks before release.

## Changes to check in 0.2.0-rc26

1. In **Two performances.nest**, select both takes and open **Comp takes**. Drag a short phrase. Use **Keep draft** at compact and wide sizes. Type a name and press Enter. Confirm that no clip moved or changed mute. Save under a new name with the native picker. Reopen with this candidate.
2. Use **Ctrl+K** to find **Comp drafts**. Resume, adjust a boundary, cancel and discard the change. The saved boundary must return. Keep a second version, update it, then undo and redo. Remove one draft, undo, save and reopen. Check the independent names and choices.
3. Move a take one frame. Confirm that the draft remains listed as unavailable and cannot substitute another take. Undo the move, resume and create a track. Try a missing source, a shortened file and a recovery snapshot. Work on disposable files. Earlier versions must decline version 13 without changing it.
4. Compare **Morning Signal drafts.nest** with **Morning Signal.nest**. Check the same five finished clips, including blends on either side of the tempo change. The silent exercise starts from blank, supplies two generated recordings, keeps a version set to Linked Copy and revises a second version set to Deep Copy. The package check compares two complete sources, both sets of choices, the WAV and FLAC master, six stems including the return, and nine files in the block export. Check the joins by ear with a participant.
5. Repeat the device, file-picker, performance and first-use checks below. This build still needs a real vocal-led production and a contrasting beat-led production.

## Changes to check in 0.2.0-rc25

1. From a blank project use **Ctrl+K** and find **latency**. Check the input is off and no song changes. With no device selected, pressing Enter must leave the input off. Escape returns to recording setup. Try both compact and wide windows. Keep the separate blank-to-export Windows picker and listening checks below.
2. Only with an informed participant and a compatible interface, follow the wiring instructions in **Guide.md**. Check mute and route changes before starting. Observe ten explicitly started wired runs and independently record the offset, variation, polarity, rate and buffer size. Compare the first and last markers against an independent clock. Check cancellation and disconnection. No temporary audio should appear in Blocks, recovery or the project. Disconnect the cable before a person records. Separately test microphone permission denial, visible recording, early stop and take rescue.
3. **Verification/Timing** starts blank, cancels a partial synthetic run and checks ten generated returns from 48 kHz to 44.1 kHz. The median is 1,440 project frames. A late guide starts at 120,000 frames. Preview the shift, place it at 118,560, undo and redo, change tempo twice, save and reopen. In **Examples/Between Lines.nest**, check that the dry take spans the change and retains both cues.
4. Compare both channels at frames 124,800 and 220,800. **Master.json** checks all 344,000 aligned frames, all 144,000 frames of the reusable vocal, the source hash, the stem sum and the decoded 24-bit WAV and FLAC samples. These are synthetic measurements. They do not establish the physical interface delay.

## Changes to check in 0.2.0-rc24

1. Start blank, open Monitor and set a low level with Mute on. Confirm all four starting actions remain available at compact width. Use the native Windows picker to save a disposable beat. Reopen and export it in the same window. Check Ctrl+K, type headphones and use the arrow keys. Confirm another window starts with its own controls.
2. With a listener at the controls, check the output device and physical volume. Use **Examples/Side Street.nest** and compare stereo with Mono, then listen through the tempo change. Check the song, preview, loop and count-in. Inspect the first gap and longest interruption after stopping. Compare headphone level against the unchanged mixer meters. Test recording only with a participant who explicitly chooses the input and starts the take.
3. The device-free check opens the generated Side Street session while muted, transfers all 432,000 frames in 211-frame buffers and compares a separate mono pass at -18 dB with the original float mix. The package check independently reads the two transfer captures in **Verification/Monitor**, checks exact silence and the stereo average, and compares every byte of the stereo export made with Mono and Mute on. This check uses no physical device.

## Changes to check in 0.2.0-rc23

1. Start blank. On a controlled listening path, mark part of a held note across a tempo change. Compare a ruler drag, a precise Shift drag and Ctrl+L on selected clips. Test both ends, then turn repeat off during a pass and listen through the ending. Repeat in a nested group. Back should restore the song mark. Try a short loop at several buffer sizes.
2. Open **Examples/Window Seat rehearsal.nest**. Under **Ranges** recall **Verse into the beat**. Compare it with **Close on the line**. Change the second bar from 120 to 96 BPM and check which Out moves. Rename, save a second copy, remove, undo and reopen. With headphones and an informed participant, rehearse the same entry and record two passes. Verify timing against the guide. Print master and aligned stems separately. Confirm that drawing another range never redirects a pending export.
3. **Verification/Ranges** starts empty and rebuilds the synthetic Window Seat arrangement. The silent test checks three repeats from frame 60,075 up to frame 267,884, two generated new takes and their undo. It checks the original clock at 48 kHz and interpolation at 44.1 and 96 kHz. The independent package check compares every float sample of the marked mix and four aligned files with the same section of a separate full performance. A one-frame shift of either the master or dry voice must fail. The 24-bit WAV and FLAC must decode identically. Physical listening, the native Windows chooser and interface timing require separate evidence.

## Changes to check in 0.2.0-rc22

1. Start with a voice idea and make a Linked Copy. Drag a white edge on the first placement and fade its end. Compare the start and end of the second placement. Try a pattern, a group fade and an audio clip inside a repeated group. Use Undo and Redo, save, close and reopen. Keep a Deep Copy independent.
2. In **Examples/Window Seat.nest** zoom in on the first clip. Check the shading, Shift for free timing and Esc before release. Move the playhead inside the clip and use Find or the bracket shortcuts. Listen for clicks at both ends and for the drum fade as the tempo changes. Test at compact width as well.
3. **Verification/Edges** uses a synthetic 44.1 kHz dry line, eight extracted notes and a beat drawn on the grid. The silent check uses the real placement, editing and export controls. After reopen it compares 432,000 monitored frames with the float master, six grouped files, twelve parts and four aligned files including the return. An independent reader reconstructs both vocal clips from the embedded samples and the drums from their parts. It compares the resulting stems and master with decoded files, and checks agreement between 24-bit WAV and FLAC. This leaves hardware, listening and the native chooser for manual review.

## Changes to check in 0.2.0-rc21

1. Draw a beat from blank. Paint and erase across a row in both directions. Undo and redo a stroke. Try the keyboard, accents, wheel, typed strength and timing, swing, repeat, append and trim. In a quiet monitoring setup, compare the sound of individual drums and the full beat. Check timing at two playback rates.
2. Drag a bar into Arrange and make two linked repeats. Change the third to a Deep Copy in place. Double-click the second and choose **Beat grid**. Edit a kick and confirm it changes in both linked placements. Add a tom to the third and confirm only the fill changes. Save, close, reopen and listen across the tempo boundary.
3. In **Examples/Switchback.nest**, compare the aligned stems to the three grouped exports with tails. Try tight cuts and listen for the difference. Check the kick and snare as separate parts. Test a second MIDI device or editor with channel 10 mapping on and off.
4. In **Verification/Drums** the silent rehearsal uses the actual grid, placements, copy controls and output choices with test destinations. It checks two linked bars, a separate fill, the switch from 96 to 120 BPM at frame 240,000 and 336,000 frames after reopen. A separate reader checks 87 note pairs in each MIDI, the accents, swing, tempi and channels. Decoded parts rebuild the groups, groups with releases rebuild the aligned stems, and stems reconstruct the master. A substituted snare should fail the kick check. WAV and FLAC should agree at 24 bits. No input device, loudspeaker, native chooser or external MIDI device is exercised here.

## Changes to check in 0.2.0-rc20

1. Draw beats from blank. Drag a pattern into Arrange and add a bass part and a dry vocal. Make four linked uses of the beat. Add a tempo change in the middle and a melodic answer in the second half. Check by ear and on the meter that the first beat after the change stays aligned.
2. Try **Side Street.nest**. Test the guide pan at 980 × 640 and at full width. Drag the first and last points, type a level, move by a tenth and bypass. The edited control should hold its end values while the fader stays available. Check each echo, the last tail and a repeated shaker pan. Deep Copy one beat and change just its shaker. Undo, redo, use Save As and reopen.
3. Change the volume of **Groove** over time, then compare **Aligned stems** and **Tracks before buses**. Export each beat as a group and as three parts. Test cancellation and selection of a different track or bus. Try Ctrl+K while editing a nested track.
4. In **Verification/Motion** a four-bar rehearsal draws the first kick pattern, adds backing through edit commands and records a generated guide. It checks the automatic stop, tempo change at frame 240,000, 432,000-frame playback, aligned and separate files, undo and reopening. Independent decoding rebuilds the mix from dry clips using the intended points and verifies 24-bit WAV and FLAC agreement. Hardware timing, audible quality and first-use success still need hands-on review.

## Changes to check in 0.2.0-rc19

1. Start blank. Open **Find** with Ctrl+K, with the top bar and through File. Search for `record a vocal`. The preparation view must keep the microphone off. Try `piano roll`, then Undo. Repeat at 980 × 640 with a keyboard, including Tab, Shift+Tab and Esc.
2. Type in a block search field. Its text and undo must stay local. Open Find outside the field. Select an unavailable command and read its prerequisite. Try an empty result, scrolling and clicking the backdrop. Holding Enter to choose a result must not trigger a second action in the editor. A recording, rescue or save prompt takes priority.
3. In **Opening phrase.nest** compare the first two linked sections and independent ending. Select one placement. Search for `copy` and check both choices. Tap Shift+Enter on Deep Copy and release both keys quickly. Confirm the selected placement is replaced, with only one voice at that position. Undo, then use plain Enter. Check the original and the independent copy both remain. Repeat with a group, try Ctrl+Z and Ctrl+Y, then save to a new location. Make another edit, tap Ctrl+S quickly and confirm the title loses its unsaved mark. Reopen to check that edit. Check that a tempo edit is unavailable inside a group. In the song, type a BPM at a new position, cancel, then apply it and test one-step undo.
4. The silent rehearsal starts with a synthesized four-note input, extracts a melody, drags the two blocks onto tracks and enters the slower tempo through Find. It compares the reopened eight-second master to the playback producer. The external decoder checks two identical linked recordings, the 6 dB quieter independent ending, the 120,000-frame recording against the 144,000-frame final pattern, three groups, six parts and five aligned files including one return. Human review is still required for sound, focus, accessibility and native dialogs.

## Changes to check in 0.2.0-rc18

1. Open **Ribbon Choir.nest**. Use **Mixer → Routing** to trace **Lead** and **Harmony** through **Voices** and **Ensemble**. Solo the harmony, solo both voices, mute their parent and check that the drum remains. Listen for a natural decay on any delay already ringing. Try Details on the Voices bus.
2. Start blank. Use Tab and Enter to create a bus with two inputs. Name it, add a second bus, route the first into it, undo and redo. Try a loop. Check that a busy bus cannot be removed and a disconnected bus can. Search by part of a long track name and reopen the project in another directory.
3. Turn off the export tail on **Ribbon Choir**. Sum the three **Aligned stems** and apply the −6 dB master. Compare this against the float master. **Tracks before buses** should give four individual tracks plus a separate wet reference. Confirm both sets use the same delay file. Try a range crossing the 96 to 120 BPM boundary and cancel an export to a fresh folder.
4. The device-free rehearsal begins with two generated takes at 48 kHz and 44.1 kHz. It checks the reopened 384,000-frame master, both stem sets, the three mix formats and each track tap. The opt-in workload adds five processed buses to the automated 512-clip project. Real playback and hardware latency require separate assessment.

## Changes to check in 0.2.0-rc17

1. From a blank arrangement import a stereo take with a short quiet lead. Or open **Room Light.nest → Untouched room take**. In **Noise**, select the first 0.300 seconds on **R**. Choose **Use as noise sample**, change the listening range and check **Show sample**. All three previews must leave the session clean.
2. Try a gentle setting, then compare **Removed** at 15 dB. Listen for lost consonants, thin notes and flutter on held notes. Use both a real authorized voice and a beat. Retry a silent sample, a range shorter than 100 ms and a cancelled change. No recording should start.
3. Apply and check both linked placements, a deep copy, repair on the other side, undo, redo and reset. Save As in a different folder and reopen. Keep the dry take. On a test copy with damaged processed media, verify that **Rebuild from original** only accepts the saved hash and opens a safe path to a new save.
4. The generated stereo test measures a 220 Hz tone and a separate room-only interval in the exported blocks. Require a drop of at least 7 dB in background, less than 0.5 dB change in tone and a single changed frame on the separately repaired left side. Compare both direct stems plus one wet return, the monitor and 24-bit WAV and FLAC samples. Audibility and device timing need separate checks.

## Changes to check in 0.2.0-rc16

1. Start at a low listening level. Open **Quiet Interval.nest** and double-click **Original with clicks** in Blocks. In **Repair**, choose **Both → Find click**. Check that only the right sample at frame 16384 is highlighted and the project is still clean.
2. Try each preview and listen to the surrounding phrase. Use Tab and Enter on **Heal right**, undo and redo. Choose **Next click** for the four left frames starting at 66041. Try **Back to range** and a manual selection. Leave a real drum hit alone.
3. Reopen a new save in another folder. Check that the other two linked placements and original PCM stayed intact. Apply a pitch change and an input gain adjustment, then undo both. Try an edge with too little context, a long selection, cancellation and an intentionally noisy take.
4. The automated version begins with an empty arrangement and generated stereo input. Compare the monitor, 24-bit WAV, FLAC, two direct stems, one shared return and three independent files. Exactly five samples should differ in the repaired block. Review the actual audio separately, especially the edges of a natural voice or pluck.

## Changes to check in 0.2.0-rc15

1. Open **Answering Lines.nest**. Double-click the first **Held answer**. In **Time & pitch** confirm a two-second source, +3 semitones, 106.25% and 102,000 target frames. Confirm that two placements follow edits. Use the original and changed previews. Check Reset, Ctrl+Z and Ctrl+Y, then reopen. The shorter independent answer should still play at its original pitch.
2. From a fresh song, record or import a phrase, fit it across a tempo step, compare the clip and cursor references, change the tempo again and verify that audio keeps its start and fitted duration. Test an impossible fit, an interrupted analysis, custom frame entry, a trimmed linked clip and both sides of a stereo pair. Verify typing and Tab at the smallest window.
3. Compare the first and last consonants of a sung line, breath noise, sustained bass and sharp attacks at small shifts and at the range extremes. Listen for roughness, doubling and tonal changes. Confirm the same result from the hardware output and a reimported master. Keep this listening check separate from the generated input check.
4. In **Verification/Time pitch**, check all three selected files, four direct stems, one wet return and both 24-bit deliveries. The linked notes should be near 261.63 Hz and the independent note near 220 Hz. The master lasts 318,000 frames. Verify a version 8 project in the new executable and rejection without file changes in an older build.

## Changes to check in 0.2.0-rc14

1. Open **Morning Signal punch.nest**, fit the song and select the muted **Pass 02** on its own track. In **Export → Blocks and groups → Selected clips**, check the silence warning. Enable **Unmute for these files only**, turn off the tail, then **Hear clip** and export. Expect one 150,013-frame stereo file starting at song frame 90,017. Recheck that the take stays muted in Arrange. Change selection and confirm the override clears.
2. Choose **FLAC** and **Time range**. Enter frames **110003** to **214015**. Tab to **Check master**, press Enter and use **Go to peak**. Return to Export and compare the passage with the song across its tempo change. Check both a hard ending and the two-second decay. Listen for a later syllable leaking into the tail.
3. With decay off, export 24-bit WAV, FLAC, float WAV and **Aligned stems**. Expect 104,012 frames per file and the same samples as the corresponding full-song cuts. Sum seven direct stems plus one wet return, then apply the master trim. Inspect placement, tempo and range metadata. Try Out before In, a cancelled destination and an existing folder. Keep previous files intact.
4. Open a linked group from the timeline, select a child and export just that occurrence. Repeat on the other linked use. Compare stable filenames, offsets and audible content. Confirm the results for an intact muted parent and for separate children. Test the native destination dialog and listen on headphones before accepting the build.

## Changes to check in 0.2.0-rc13

1. Open **Morning Signal passes.nest**. Select **Take 01** and **Punch in**. Drag backwards across the first tempo change. Set In to **90017** and Out to **240030** with Frames enabled. Choose **Backing** and three passes. Use **Hear guide** on headphones. Verify a single lead-in, the selected voice dropping out, the remaining music and the hard repeat. The mic must stay off.
2. Return to Arrange. Select Take 01 and Shift-click the three passes. Open **Comp takes**. Check four separate waveform rows and matching names after adding and removing an unused alternative. Choose frames **110003** to **214015** of **Pass 02** and a **5 ms** blend. Check undo, redo, save, reopen and the three slices against **Morning Signal punch.nest**. The partial Pass 03 has 49801 stereo frames at 44100 Hz.
3. With consent, try **Record → Punch / repeat** from blank using headphones. Check Start, both meter lanes, the first and last transient of each pass, stop mid-pass and a second run that completes automatically. Compare a click lead to a backing lead. Verify that each source is separate and unaltered, the first pass plays, the rest start muted and one undo removes the stack. Repeat over an existing recording. Only the chosen placement should drop out in the guide, and its original mute state should survive the recording.
4. Repeat with different input and output clocks and an independent wired timing reference. Log real offsets, drift, overflows, underruns and subjective transition quality. Try a device disconnect with a disposable project and verify retention or rescue of the partial audio. These require physical testing.
5. The silent rehearsal checks all 325450 retained stereo frames at 44100 Hz, the reopened comp stem, three independent clip files, seven aligned tracks plus one wet return, and decoded 24-bit WAV and FLAC. It uses generated signals. It cannot establish acoustic quality or physical device timing.

## Changes to check in 0.2.0-rc12

1. Open **Two performances.nest**. Select **Take 01** first, Shift-click **Take 02** and choose **Comp takes**. Repeat via **+ Add take**. Check the undo scope and cancel confirmation. At compact width, use Tab and Enter to select a lane, switch to **Frames**, type a boundary and try creating a track before applying the edit.
2. Choose Take 02 from one to three seconds and five to seven seconds. Compare **Hear main** and **Hear comp**, with and without the backing. Inspect **To phrase** and **Fit**. Test a hard cut, then 5 ms blends. Check a new deep copy and a linked result separately, including whether edits follow the intended block.
3. In **Morning Signal.nest** the two original placements are muted. The five new clips use two independent block definitions and share the original two audio sources. The first replacement starts at frame 47880 because its fade straddles frame 48000. Change tempo, save elsewhere and verify that the take starts stay put. Check the level of the keyboard backing separately.
4. The automated rehearsal uses synthesized input at 48 kHz and 44.1 kHz, the second take 24 project frames later. Verify 384000 frames in WAV and FLAC. Independently compare both channels of the comp stem and all five isolated clips, including fade weights, source offsets and placement metadata. Sum all five direct tracks with the single wet return and apply master gain.
5. With an informed singer, repeat by ear. Listen for doubled originals, clicks, phase cancellation, gaps and level jumps on breaths. Check the room tone on either side. Listen again after moving the group. Generated fixtures cannot establish musical quality.

## Changes to check in 0.2.0-rc11

1. With no device access, open **Two inputs.nest**. Verify one backing track and one unused stereo take. Double-click **Take 01** before making a selection. The block should open without playing or placing it. Check at 980 × 640 and at a larger size.
2. Choose **Edit range** and **L**. Silence one to two seconds, leaving the right side intact. Enter 7.5 ms in **Input delay** and choose **Place take**. Check frame 119640, then move one frame, undo, undo placement and redo. Save separately and compare with **Placed pair.nest**.
3. The offline check selects channels 2 and 1 from four simulated inputs, stops four seconds into an 8.5 second target and keeps 176400 frames at 44100 Hz. Check version 7 before placement and version 3 after the left-only edit and placement. Compare the dry source hash and both output channels across 192000 frames in a block and a 336000-frame aligned stem. Sum the stems with the single return. Decode WAV and FLAC to identical 24-bit PCM. Check the earlier reader refuses the version 7 copy unchanged.
4. With an informed performer, verify single-port, reversed stereo and mono mix on real hardware. Recheck after changing a default endpoint. Confirm no count-in input, safe stop, correct channel labelling and rescue WAV. Measure a wired early and late loopback before and after applying a known offset. Record residual drift separately. A typed correction cannot prove physical timing.

## Changes to check in 0.2.0-rc10

1. Open **Tidal Lines.nest** with the new executable. From **Mixer**, choose **Automate** on **Backing**, then **Volume**. Check the selected track, join at bar three and fade to silence. Find the same lane in Arrange with A. Try a smaller window, a long name and the keyboard. Compare playback with and without **Bypass**. Move the fader while playing. Point edits stop playback.
2. Add a point, drag across a beat, undo once, redo and type a precise position. Delete a point with a clip selected. The clip must remain. Compare a linked group, its independent copy and an isolated bounce after reopening. Keep the earlier file when testing an older reader. Version 6 must be rejected intact.
3. In **Verification/Automation**, the blank-session rehearsal retains 430,800 dry mono samples, extracts 16 notes and adds two editable groups. Eight points shape the backing through a 96 to 120 BPM step at frame 240,000. Check all 528,000 frames including two seconds of release. The three direct stems and one shared return reconstruct the master. The portable backing omits the outer −3 dB fader, volume lane and send. WAV and FLAC should decode to identical 24-bit samples.
4. **Verification/report.json** records the independent level and delayed-signal comparison under `automation`. **Master.json** records the decoded PCM hash when packaged with full test evidence. The guide uses generated samples injected into the capture path. The rehearsal uses actual editor input events and direct edit commands. Use a real singer and the device checks below to judge timing and the musical result.

## Changes to check in 0.2.0-rc9

1. In **Create → Repair**, highlight one input on a stereo file. Reverse a region, remove DC offset, compare before and after and follow the indicated peak. Check one linked occurrence and an independent copy. Undo and redo each step. Test reset across several disjoint ranges. Verify fades and gain points remain in time.
2. Select **Both** and normalize. Check the stereo balance. Try silence, a single frame, mono and a cancelled long scan. Validate that an out-of-date result cannot attach to another project. Save, reopen, check backup and recovery. A session with source repairs uses `TRACKN05`. A reader through RC8 must reject it without changing it. A legacy v2 project must still open for import.
3. **Restored phrase.nest** uses a synthetic 44.1 kHz source. The rehearsal reverses frames 44100 through 132299 on the left and removes that input's offset, then sets a shared −1 dBFS peak across frames 22050 through 154349. It changes the tempo from 96 to 120 BPM, reopens the project and compares all 192000 stereo frames at 48 kHz in the bounce, float mix, direct stem and reusable block with an independent array calculation. Check both 24-bit masters against one another.
4. Compare the compact and wide repair views. Use the physical app to check keyboard focus, sound at edit edges, large-file progress and cancellation. For a separate timing run use `cargo test --release --manifest-path app/Cargo.toml --locked --offline --test workload -- --ignored --nocapture`. It generates a ten-minute source and nested groups. Report the hardware and workload alongside the times. Use a physical device to measure sustained playback and recording.

## Changes to check in 0.2.0-rc8

1. Start blank and drop a stereo recording. Click each source peak and verify which input is selected. Pan, inspect a single sample and return to **Fit**. These actions must not mark a saved project as edited.
2. Silence one selected frame. In **Gain curve**, choose **L** and add points. Drag one toward a neighbour. Undo the whole drag once. Reset the left curve and verify the silent frame remains. Check the **R** input and a mono block independently.
3. Repeat on two linked placements and an independent deep copy. Check exact numeric edits, switching **Both** to one side, reopening, backup and recovery. Files with points must use version 4. An earlier reader should refuse them without changing the bytes.
4. Inspect **Phrase balance.nest** and compare the two rendered views in **Screenshots**. The synthetic check edits a 44.1 kHz peak, adds four left and three right points, places the result across a tempo change, saves and reopens it. Every 48 kHz float mix, direct stem and individual block sample must match an independent source calculation to within 0.000002. Check **sample_edits** in the verification report.
5. Use a long original recording to check dragging and repeated zoom changes. Assess keyboard focus, sample visibility and sound in a supervised device session. Keep actual hardware results separate from the synthetic outputs.

## Changes to check in 0.2.0-rc7

Open the compact blank arrangement, then the populated example at full width. In both, check that the top-left bird and all three strokes appear in lavender directly on the dark bar. The launcher, window, taskbar and project file icons should retain the lavender tile. Check actual screen scaling and focus after the header. The automated gate checks the generated masks at 16, 24, 32 and 14 other sizes and a compact egui frame.

## Changes to check in 0.2.0-rc6

1. From blank drop a stereo WAV. Confirm the two waveforms show distinct peaks. Switch **Edit range** to L, drag, silence and undo. Check the untouched input and repeat in a linked copy and then a Deep Copy. Try both keyboard entry and pointer editing.
2. Feed isolated left and right clicks into the matrix. Test swap, solo, mute, polarity, 15 percent crossfeed, negative coefficients and opposite-phase mono cancellation. Split and rejoin. Ensure the separate parts remain editable. Trim just one and verify that an incompatible rejoin is refused.
3. Use **Channel repair.nest** for a generated 44.1 kHz input, a sample-accurate range and a 96 to 120 BPM transition. In **Verification/Stereo**, compare **Print.wav**, the direct stem and the individual block to an independent interpolation of the source and matrix. Confirm 192,000 output frames, no time stretch and an unchanged source. Check the 24-bit WAV and FLAC decode to identical samples.
4. Check an existing version 2 file, a first version 3 channel edit, backup, autosave, cancellation and a conflicting second save. A pre-RC6 application must refuse the new header. The round trip must keep a single embedded source and four definitions in the generated example.
5. Check a stereo guide with opposite-polarity inputs. One soloed input should produce a monophonic transcription. This test does not establish performance with a singer or input hardware.

## Artwork checks introduced in 0.2.0-rc5

Compare the launcher icon, window and taskbar with the tiled Takeoff C artwork. Starting with RC7 only the in-app header omits the tile. The middle stroke extends farther than the upper and lower strokes. On the compact screen, the name, Save and the three ways to start should still fit. Check 100, 125, 150 and 200 percent scaling on suitable displays. Use the candidate executable directly while an earlier installation remains the active project opener.

**Verification/Icon.json** records the exact master SVG and ICO digests, the PE icon group and the small and large icon results from the Windows Shell. These results do not establish that a particular folder or taskbar has refreshed cached icons. The pictures in **Screenshots** show offscreen renders of the actual app controls.

## Recording and file checks introduced in 0.2.0-rc4

- Open a blank session and choose **Record a line**. The preparation screen must leave the microphone closed. With an informed operator, check the device names before pressing **Start recording**. The input display should respond during the count-in. The take waveform and held peak should start at the downbeat. Check a quiet take and a normal take. Use generated audio for overload checks.
- Stop a take with Space and then try Escape on a second take, including after giving keyboard focus to a button. Try **Discard take** once and return to recording. Closing the window should stop the input and preserve a partial take before offering a save. The original voice should remain dry.
- In **Create**, type 0:00.250 for the start of a 48 kHz file. Switch to **Frames** and check for 12,000. Undo the trim and inspect the source. The original sample peak must include isolated transients.
- Edit a saved song, request a new session and choose **Save first**. Confirm that the next session starts only after a successful save. Try the same flow with Open, Close, a cancelled chooser, an autosave running and a stale project in another window. Verify the actual Windows dialogs separately.
- Review **Verification/report.json** in the evidence archive. Its partial_take entry records the source hash, two placements, exact pitches and variation in velocity. **Input meter.png**, **Kept take.png**, **Save first.png** and **Partial take.nest** show the same synthetic line. The scripted run uses the desktop controls with a generated input stream and the native storage and launch paths. No physical device, native chooser click or listening judgment is implied.
- To check longer WAV import, synthesize a 1,201-second mono 48 kHz PCM file with FFmpeg. Run the packaged executable's --verify-import command on that WAV, writing a fresh report. Expect 57,648,000 source and arrangement frames, paged storage and no opened device. Confirm that the input hash is unchanged. A memory reading from a single run is a measurement for that PC.

## Existing controls introduced in 0.2.0-rc3

- Start from blank. Drop a WAV, extract its line and place the resulting pattern. Put the original take on another track. Import MIDI containing a different tempo as blocks and verify the existing tempo map and placements survive. Undo, redo, save and reopen. Then compare with **File > Open MIDI as session** on a separate copy.
- Open **Lantern Steps.nest**, double-click **Wide return** and then **Lift**. The parent and **Song** links should navigate different distances. **Back** and Alt+Left move up one level. **Fit** should use the timeline width. Check the linked motif against the independent high ending.
- Enable **Loop** and rehearse one group. Return to the song and check its full arrangement. The silent worker tests compare four repeats at 44.1 and 48 kHz, including a held note and a nonzero offset. Physical output behavior requires listening.
- On **Export**, select **FLAC**, clear the release checkbox and choose **Check master**. In Ode to Joy the readings should be close to −21.7 LUFS, −9.1 dBFS sample peak and −8.8 dBTP. The peak marker should land near 10.514 seconds. Changing a fader or the tail option should hide the old reading. Check a silent mix and a deliberately overloaded copy separately.
- **Verification/Master.json** in the validation archive reports an independent FFmpeg decode and meter check. Compare every signed 24-bit stereo sample in FLAC with WAV. The loudness and true peak tolerances are 0.2 LU and 0.3 dB. The packaging check uses FFmpeg and FFprobe locally. The application itself has no such runtime requirement.

## Existing regression checks

The desktop starts with a blank timeline. At 980 by 640, Tab should reach **Draw a pattern** in at most three presses. Enter should create exactly one unplaced, empty pattern without starting an audio stream. The keyboard-focus PNG is drawn from the app's own egui output. Inspect the active window title, dirty marker, focus ring, lower-row double-click, musical duration menu and playback controls.

On Windows with the optional FFmpeg command-line tools, run `packaging\check-audio.ps1` after configuring the local build. It generates original one-second stereo tones, imports WAV, MP3, FLAC, Ogg Vorbis, AIFF and AAC in M4A and reopens a project for each. Both channels must retain their distinct pitches and levels. Each must contain exactly 44,100 frames at 44.1 kHz. The main application has no FFmpeg runtime dependency.

The independent transient test creates a ten-second original WAV and a gapless-tagged variable-bitrate MP3 from it. It places both at bar two, beat three at 96 BPM, changes the tempo at bar two to 120 BPM, then saves, reopens and exports separate stems. Compare short waveform windows at both clicks. The original RC2 measurement gave zero frames of offset at each cue and zero drift. Positive controls delayed the early and late windows by 37 and 48 frames. A separate test moves a musical note from frame 180,000 to 168,000 while the one-second absolute line plays from frame 180,000 to 228,000. This checks file placement only. It cannot establish input hardware latency.

For a supplied recording, `Tracknest.exe --verify-import "source.mp3" "fresh report.json"` runs the file worker, checks a new unplaced block, activates Place at cursor and checks undo and redo. The numeric report includes source and arrangement lengths plus the sample peak of up to twelve seconds of silent rendering. It contains no source names or audio. The command refuses to replace an existing report.

For a sustained software check, run `Tracknest.exe --verify-playback "source.wav" "new timing.json"`. Allow the length of the recording plus decoding and a second render. The command imports and places the file, undoes and redoes placement and consumes the real producer queue at 480 frames per 10 ms, including one second of ending audio. It compares both output channels with a separate 48 kHz offline render. It writes only anonymous measurements to a fresh JSON file. A stream comparison failure returns a nonzero exit even when a diagnostic report is available.

**late_callbacks** counts wakeups at least one buffer late. **clock_restarts** counts pauses of one second or longer, after which the test restarts its deadline. Review both even when the audio matches. **missing_frames** records queue starvation. A run that lost frames or paused cannot establish sustained delivery. This check never opens a microphone or speaker and provides no hardware timing or listening verdict.

### Save and edit regression cases

1. In a new test location, open the same project in two windows, edit in both and save the first. The stale second window must offer a different name and leave the first save and its backup intact. Repeat with an autosave, an exclusively locked file and a moved source. Verify that an unreviewed recovery stays protected even after a later manual save.
2. Import a legacy session containing two retained hums on cleared lines and an unused chop. After Save As and reopen, audition each source from Blocks. None should play in the song without explicit placement.
3. Place a dry line at the second bar at 96 BPM. Group it zero, one or two levels deep, change the first tempo to 120 BPM, and fork it in place. Frame 120,000 must remain the first sample through undo, redo and reopen. A deliberate move to bar three should start at frame 192,000.
4. Split a held recording at beat two of a 120 BPM occurrence. The offset is 24,000 project frames. Both linked occurrences must stay continuous. A one-bar pattern with two beats at each of 96 and 120 BPM should bounce to 108,000 frames, with tails disabled.
5. Place a second clip on a centred mono track, change only its pan, and mute it. The first clip's sample level must remain constant. Check active nested meters and make sure the placement manifest's source region and trim use their documented units.

## Automated checks

The Windows test suites cover the transcription core, 35-preset bank, mixer, graph, storage, time anchors, command grants, native interaction tree, recording state and exports. Clippy treats warnings as errors. Test media is synthesized locally.

For a device-free repetition, use a fresh destination beside a known copy of the executable.

```powershell
Start-Process -FilePath .\Tracknest.exe -ArgumentList '--verify', 'Check01' -Wait -PassThru
Get-Content .\Check01\report.json
Start-Process -FilePath .\Tracknest.exe -ArgumentList '"Check01\Ode to Joy.nest"', '--verify-open' -Wait -PassThru
```

Both processes should exit with code zero. The second command exercises the normal path argument, Windows graphics startup and desktop loader, ending before the first native window presentation. The PNGs render the actual egui draw commands offscreen. They cannot attest to the visible Windows compositor, physical mouse, keyboard, file dialogs or audio devices. The verification command creates only a fresh output folder and never starts an audio stream.

- The eight-bar melody uses a simulated performance through the preallocated input path. The lead-in is excluded. Thirty notes are expected, at 96 BPM before bar five and 120 BPM afterwards. Bar five begins at frame 480,000. The 48 kHz stereo master lasts 864,000 frames without tails. A dry passage and transition cross the marker.
- The verification compares the silent playback samples to offline rendering, reopens embedded media and checks MIDI notes and tempo. Five direct tracks and a single delay return should reconstruct the master within 0.000002 per sample after master gain. Ten placed blocks are exported separately.
- A separate two-verse exercise links a group, edits its kick, forks one occurrence and edits it again. The two groups should retain three and four hits respectively after reopening. Bounce should produce 108,000 frames and leave both arrangements editable. The aligned export should last 228,000 frames. Group and exploded exports should contain two and four files.
- **Lantern Steps** starts with a synthetic dry WAV dropped into blank Arrange. The editor detects eight pitches and places a pattern. A separate lane keeps the guide. The test combines native UI input and the same commands used by the editor. The motif plays through three linked uses plus an independent return. A swapped section order moves the dry take from frame zero to 240,000. Undo restores the take. Reopen must preserve the immutable source and both editable definitions. Three tempo regions use 96, 120 and 100 BPM.
- The three-section master contains 892,800 frames before tails. The version with release matches the cut through the final common sample and contains 96,000 additional frames. Three direct files plus one wet return must reconstruct the mix within 0.000002. Three grouped files or 16 individual clips should be available as separate exports.
- Additional Windows tests cover 44.1 kHz playback adaptation, interrupted takes, one-step fader undo, moving a saved project, corrupt headers or media, cancellation, legacy import, unrelated `.nest` files and click handling on adjacent placements.

## Hands-on release gate

1. **Desktop and files.** Open the extracted executable normally. Expect blank Arrange with no device activity. Try all pages at minimum size and at Windows display scaling. Open a sample from a path containing spaces. Save As in a test folder, edit, save again and recover both backup and autosave. Reopen by double-click after choosing the Windows default. Check a foreign file with the same extension for a helpful refusal.
2. **Creation.** Draw, move, resize, erase and change velocity. Drag a take and a pattern onto separate lanes. Compare the original singing with multiple instruments and audition at least two possible harmonies. Confirm that only explicit placement adds a harmony part.
3. **Editing.** Repeat a nested verse. Verify shared edits, Shift-click Deep Copy, independent edits, undo, redo, deletion, replacement, bounce and reopen. Verify that a song tempo change does not stretch vocals. Check navigation, keyboard shortcuts and selection when changing workspaces.
4. **Monitoring.** With the listener aware and headphones connected, start playback explicitly at a safe listening level. Test mute, solo, pan, polarity, faders, meter resets, EQ, compression, reverb and tempo-synced delay. Bypass each effect and listen to the shared return. Check audible tails and loop restarts, especially close to tempo changes. Avoid changes to system volume.
5. **Recording.** The operator must choose the session, check devices and press Start recording. Use a deliberate wired loopback with live input monitoring off. Record repeated transients, compare their captured sample positions to the intended beat, and record median offset, spread, input rate, output rate and callback underruns across ten takes. Repeat after a device change. Check early stopping and a disconnected input. No latency compensation is claimed before this test.
6. **Delivery.** Listen to the final master and individual files in a second application. Confirm the manifests, source privacy, actual loudness, true peak, gain structure, export cancellation and stem reconstruction. Keep a copy of the original project throughout.

A failed usability, privacy, save-integrity or audible check blocks a release decision. The candidate has no online publication action.
