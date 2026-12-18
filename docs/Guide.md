# Tracknest Studio guide

## Get your first line into the song

Tracknest opens on **Arrange**. The blank canvas offers **Record a line**, **Draw a pattern**, **Draw a beat** and **Import audio**. Tab through these buttons and press Enter to activate one. Recording opens a preparation screen with the microphone off. The timeline also accepts drag-and-drop from **Blocks**.

### Use the menu bar and panels

The menu bar stays above the workspace. **File** handles songs and media. **Edit** includes Undo, copies and clip edges. **Create** opens input, patterns and takes. **Arrange** handles tracks, timing and automation. **Audio** contains waveform tools and device choices. **Mixer** has channel controls, routing and effects. **Export** chooses the files to make. Point at an unavailable action to see what it needs.

Choose **Create > Open as Panel** or **Window > Create panel** to see the current editor. Arrange, Mixer and Export have the same choice. The tab below the menu stays available when the menu closes. Changing panels keeps your project and undo history. For a first beat, choose **Create > Draw a beat**, add a few hits, choose **Arrange > Place at cursor**, then open **Mixer > Delay and reverb**.

Drag a tab away from the row to give that panel its own Windows window, or choose **Window > Float active panel**. The main window keeps at least one panel. On Windows, look for the project on the taskbar. Floating panels stay accessible from the project tabs and **Window** menu. Separate projects remain independent. Windows decides whether to group their buttons, and older builds can appear separately. Purple tab text means the tool is already open in a separate window. Select its tab or choose it in **Window** to bring it forward. Use the title bar for Windows Snap. To change displays directly, right-click a tab and choose **Move to display**. The numbers run from left to right, then top to bottom for stacked displays.

For example, keep Arrange in front of you, move Mixer to the left display and Create to the right. Draw a pattern in Create and undo it from Mixer. All panels share the song, playback and undo history. Look in the main window for confirmations and the recording screen. To dock a window, drag its **Drag to move or dock** header onto the main tabs, or choose **Dock panel**. Closing a floating window returns its tool to the tab row. Reopen it from **Window**.

Use **Window > Save layout…** to keep the selected tab and floating panel positions and sizes in a separate .tnlayout file. Choose **Open layout…** to use it in another session. Tracknest returns unreachable panels to the tabs if a saved display is missing. Choose **Reset layout** to bring everything back and select Arrange. The layout file contains no audio, device settings or song edits.

Press **F10** to focus File, then use Left or Right, Enter to open the menu, Tab to reach an action and Enter to choose it. Escape closes a menu and keeps the selected clip or automation lane. Delete leaves the song alone while a menu is open. **Help > Feature guide** or **F1** opens the offline feature index. Select a control name for its instructions or type a label, such as **Strum**, in the filter. Select **Feature index** to return to the list. **Help > Keyboard shortcuts** jumps to the key list. These actions stay unavailable while a recording or a safety prompt needs your attention.

### Shape an instrumental part

Choose **Hammer Piano**, **Finger Bass**, **Steel Strings**, **Palm Mute** or **Drift Ensemble** in the Create instrument list. Use the demo button, then try your own melody before applying it. Try the same chord at two different velocities. Stronger notes excite brighter resonances. Use **Palm Mute** for short damped strokes and **Steel Strings** for longer ringing chords. These sounds are synthesized. For a specific acoustic instrument use recordings of its individual notes.

In **Draw a beat**, put **Frame Drum** on the downbeat and **Brush Snare** on the backbeat. Adjust the hit velocity, timing or swing. Both sounds have their own editable row. The seven new sounds require project format 14.

For a bright repeated line, open an instrument pattern in **Create**, choose **Paired Strings** under **Pluck** and select **Try melody**. Two strings ring at slightly different pitches. Alternate light and firm notes to change the pick attack. Choose **Apply sound** to keep it. For width, try **Chorus** on that track in **Mixer**. This instrument requires format 20 even in an unplaced pattern. Choose a new name when saving an upgrade.

In **Create**, use **Try melody** to compare these sounds on your own notes. **Apply sound** updates every linked placement. Press **Ctrl+Z** to undo.

- **Keys > Bright Upright** gives short chords a crisp hammer attack and two slightly detuned steel strings. Try a quiet chord followed by a harder one.
- **Lead > Air Lead** slides between different pitches in one pattern when the first note ends exactly where the next begins. Draw two touching notes, then shorten the first for a new breath. Increase velocity to bring out the octave. Repeated notes, chords and separate clips keep their own attacks.
- **Lead > Unison Saw** gives a sustained part a moving stereo sound. Try a single low note under a melody. Use a softer touch to darken it.
- **Drums > Air Clap** swells into a wide, soft tail. Leave a little room after the hit to hear it.

These four sounds need at least .nest format 21, even in the bin. Save the upgrade under a new name. MIDI keeps the notes and velocities. Export audio to keep the glide, stereo colour and tails.

For a short brass accent, choose **Lead > Brass Saw** in **Create**. Draw a low note and hold it for two seconds. Listen for the bright opening and softer tail. Try a lower **Velocity** to start with less buzz. Leave a gap for the tail or shorten the note for a stab.

For a lead that moves between pitches, choose **Lead > Drift Lead**. Draw a quiet note and a louder one an octave higher. Touch the two ends to glide and hear the second note brighten. A gap, chord or repeated pitch gives each note a fresh attack. Compare with **Try melody**, then choose **Apply sound**. Both leads start in mono. Use the clip's **Pan** to place them. These sounds need format 26 even in the bin. Choose **File > Save project as** and give an older project a new name.

For a moving bass line, choose **Bass > Picked Bass** in **Create**. Draw two low notes of different pitches with no gap in one pattern. Use **Try melody** to hear the short slide, then shorten the first note to hear two separate plucks. Chords and repeated pitches keep separate attacks. Increase **Velocity** on a low string for more bottom end. **Apply sound** changes linked copies together. Even an unused Picked Bass pattern requires format 22.

### Edit a performance

Want one gentler repeat of a guitar part? Right-click its clip in **Arrange**, or select it and choose **Performance**. Set **Attack** to −4 dB, **Tone** to −2 dB and **Damping** to 8 dB/s. Compare **Hear original** and **Hear changes**. They play the instrument alone, before the track mix. Choose **Apply** for one undoable edit, or **Cancel** or Escape to leave the song alone.

- For a whole pattern, open it in **Create** and choose **Performance**. For one note, right-click it or select it and choose **Note touch**. These edits follow the shared pattern. Check the linked count before applying.
- In the beat grid, add a hit, then right-click the drum name to tune its row. Right-click a hit for a local accent. You can also Alt-click a hit and choose **Drum** or **Hit**. Drag with the right button to erase. If **Clip takes priority** appears, the preview includes that inner clip's settings. To hear a change to a pinned field, choose **Back to tracks**, right-click the drum clip and choose **Inherit** for that field.
- **Tuning** adjusts pitch by up to six semitones. There are 100 cents in one semitone. On unpitched noise it changes colour. **Tone** changes brightness, **Attack** changes the initial strike and **Damping** controls how quickly the sound dies away. Drag a value or click to type. Check output peaks after increasing the level.
- On **Picked Bass**, try **String contact** at 85%. In **Create**, draw two different notes that meet in one pattern. Choose **Performance**, then compare **Hear original** with **Hear changes**. Listen for the brief dip and scrape as the finger crosses a fret. Leave a small gap to pluck the second note instead. Set contact on the arriving note to shape one slide. Tone, attack and damping blend briefly at a connected note boundary on Picked Bass and Air Lead. Listen to the whole pattern because **Note touch** previews that note alone. Right-click a clip to change only that repeat. At 0% you hear the original Picked Bass sound. **Inherit** clears your override.
- On **Bright Upright**, try **Octave ring** at 65% on one short chord. Listen as the upper strings come through after the hammer strike and linger when the notes end. This keeps the written pitches. Compare **Hear original** and **Hear changes**. For one note, use **Note touch**. For one repeat, right-click its clip in **Arrange**. Switch instruments and the setting stays **Inactive** until you return to Bright Upright. Choose **Inherit** and **Apply** to remove it at that level.
- Try **Drum body** on **Stage Kick**, **Live Snare**, **Rim Click**, **Loose Hat** or **Air Clap**. In the beat grid, right-click a drum name and compare 0% with 80% using **Hear changes**. Listen for the pedal strike and low head, the snare shell, the stick rebound, the cymbal wash or the cupped hand and room. On Rim Click, play softly for a higher tap or firmly to bring in the drumhead. Right-click one strong hit and set 0% to keep its original attack. Choose **Inherit** to follow the row again. Switching to an unsupported instrument keeps a saved value **Inactive**.
- Each field follows the instrument, then the pattern, then the note. A clip value takes priority over all three. **By note** means that the notes differ. **Set here** holds a value, including zero. **Inherit** releases one override. **Reset all** releases every override at this level. Choose **Apply** to keep the reset.
- A purple button or dot marks an override. Hover over a clip or note for values. Both copy modes carry the placement settings. Changing one placement leaves its siblings alone. Inside a linked group, all instances share the inner placement. Use **Deep Copy** on the group first to change just one repeat.

Punch Kick, Wire Snare and Pedal Hat need .nest format 18, including when a pattern is still in the bin. Performance overrides need at least .nest format 17. Saving **Octave ring** needs format 23. Saving **Drum body** needs format 24. Saving **String contact** needs format 25. This includes an explicit 0% or an inactive setting. Leave these settings inherited everywhere to keep the earlier format. Use a new name when upgrading. Audio renders include these edits. MIDI export keeps the written keys, timing and velocities and omits this instrument processing.

### Play single-note recordings as an instrument

In **Create**, choose **Load instrument** beside the instrument picker. Select one or more WAV files together. Use the same instrument name followed by a space and the MIDI key in each filename, for example `Strings 48.wav`, `Strings 60.wav` and `Strings 64.wav`. Middle C is 60. Use unique keys from 0 to 127 and either all mono or all stereo. Each note can be up to 30 seconds, with up to 128 MiB of decoded audio for the set.

Choose **Hear demo** or **Try melody** first. **Apply sound** updates the selected pattern and linked copies. Loading and applying are separate undo steps. Tracknest embeds the selected recordings in the project and pitches the nearest key for other notes. Closely spaced recordings usually sound more natural. Choose only recordings you can use. The project contains every note you load, even if you have not placed a pattern yet.

Set **Strum** to spread simultaneous notes from low to high over the displayed milliseconds. Negative values play the highest note first. Zero plays the chord together. Short notes keep at least half their played length. This setting affects how Tracknest plays the pattern and leaves the MIDI start ticks unchanged.

### Find a command

Choose **Find** on the top bar, use **File → Find a command** or press Ctrl+K outside a text field. Type a task or shortcut. Up and Down move through results. Tab moves forward and Shift+Tab moves back. Click a result or press Enter. Esc closes Find. Gold text explains what to select first.

| Try typing | What happens |
| --- | --- |
| `record a vocal` | Opens input setup with the mic off. Choose the source and start the take yourself |
| `comp drafts` | Resume a version saved with Keep draft |
| `latency` or `input delay` | Opens wired timing setup. Input stays off |
| `headphones` | Opens Monitor. Set a listening level or hear the mix in mono |
| `drum grid` | Starts an empty beat. Choose the hits and place the beat yourself |
| `hum to notes` | Turns the selected recording into an editable melody. The dry recording stays in Blocks |
| `fix clicks` or `room noise` | Opens Repair or Noise without applying an edit |
| `swap left and right` | Opens Channel mix for a stereo recording. Choose Swap L/R to apply it |
| `tempo` | Stops playback and selects the song BPM at the playhead. Type a value and press Enter to apply. Esc cancels. Return from a group first |
| `copy` | With one placement selected, choose Linked Copy or Deep Copy. Shift+Enter on Deep Copy replaces the selected placement with the independent one on a new track |
| `bus`, `pan automation` or `delay send automation` | Opens mixer routing or the named curve on the current track or bus |
| `stems` or `export MIDI` | Opens the corresponding export settings. Review them before choosing a destination |

Try **Examples/Opening phrase.nest**. The first two sections share the same recorded line and four-note pattern. The ending has independent edits and changes to 80 BPM. Its pattern plays for three seconds while the recording still takes two and a half. The source is a generated guide to the opening of Beethoven’s *Ode to Joy*.

### Import a recording

Use **Import audio**, Ctrl+I or a file drop. Imported sounds appear in **Blocks**. Select a sound, trim the region in **Create** and choose **Place at cursor** or drag it to a track. If a file in a batch fails, the song keeps its previous state. A successful batch is one undo step.

| File | What to expect |
| --- | --- |
| WAV | Integer PCM or 32-bit float. Mono or stereo is best. Three to eight channels fold to mono. Use standard RIFF WAV within the container size limit |
| FLAC and AIFF | Mono or stereo music or takes. Keep the original for future interchange |
| MP3 and Ogg Vorbis | Mono or stereo. Source compression is already present. Saving to a project does not re-encode to a lossy format |
| M4A | Standard unprotected audio with a single playback region. For complex edit lists, use a consolidated WAV |
| MIDI | Drop a `.mid` or `.midi` file or use **File > Import MIDI as blocks** to add editable patterns. **File > Open MIDI as session** loads its arrangement and tempo map in a separate session |

To add accompaniment to a recorded vocal, import MIDI as blocks. Tracknest keeps your current tempo and the placement of the vocal. Drag each part onto its own track, then choose an instrument in **Create**. Undo removes the whole imported batch. Undoing back to the last save clears the unsaved marker.

Audio must be 8 to 192 kHz. Imports have a two-hour limit and use temporary local storage for decoded audio. A one-hour 48 kHz stereo file needs about 1.38 GB for that cache. Leave room for your project and its backup too. A project embeds the decoded samples of all retained blocks. Keep private listening references separate from projects you plan to share.

### Choose a microphone and headphones

1. Stop playback. In **Create**, open **Record**. Use **Check devices** to check the current choices. A new window starts with the Windows defaults.
2. To pick different equipment, choose **Choose devices**, or press **Ctrl+K** and find **Choose audio devices**. Compare the names, sample rates and channel counts. A numbered row keeps that device selected even if the Windows default changes. The same device may appear twice, once as the default and once with a number.
3. Click one row in each list, or move between lists with Left and Right and between devices with Up and Down. Choose **Use devices** to confirm, or press Escape to leave the current choices alone. These steps play no sound and leave the microphone closed.
4. If a device is missing, reconnect it and choose **Refresh**. Verify the intended device before confirming, especially when two have the same name. Numbers refer to this list and may change. If the checked default changes, select the new default explicitly.

Your choices last in this window, including when you open another song. Recheck before recording in a new song. To change playback alone, open **Monitor** and choose **Choose output**. A change to either device clears the previous timing check. Exports and the song file stay the same.

### Record a dry vocal

- Put on headphones. Open **Record**, confirm your devices and check the channel assignments. If recording is interrupted, check **Blocks** for any sound already captured and check your devices again.
- **Mono mix** averages the input channels. Choose **One input** to sing through a microphone on just one port. For two microphones or a stereo instrument, choose **Stereo pair** and pick different ports for **L** and **R**. **Swap L/R** reverses the assignments. After a device change, check the names and routing again.
- Choose one to 32 bars, within the two-minute limit, and check the playhead. Choose **Start recording** to open the input for a performance. Four beats count you in. The existing arrangement plays during the take. Dry input monitoring is off.
- Watch the meters during the count-in. The waveforms and held peaks start on the downbeat. A stereo pair has its own left and right meters. If a channel reaches full scale, lower its input gain and check the take for distortion. If one side is silent, check the port number.
- Choose **Stop + keep**, Space or Escape for a partial take. If you stop during the count-in there is no performance to keep. A finished take goes to **Blocks**. To abandon the recording, choose **Discard take**, then **Discard permanently**. Closing the window stops the microphone and asks about unsaved edits.
- If Tracknest cannot add a take to the project, keep the window open and choose **Save take as WAV**. Choose a new filename. Tracknest checks every sample before releasing the in-memory copy. The WAV keeps the selected mono channel or stereo pair in 32-bit float at the input rate. Cancelling or choosing an occupied path retains the take in memory. An unsaved in-memory take cannot survive a process or power failure.
- Click a block and choose **Hear** to audition it. Auditions and playback use the same listening output. Tracknest leaves Windows volume alone.

### Measure delay through a cable

Use this optional check when a recorded part consistently arrives late or early. It measures the round trip through the current output and input. You can still record without it.

1. Only use compatible line-level connections. Turn speakers, direct monitoring and phantom power off. Start at low level. Connect a line output to a line input on the interface. Never connect a powered speaker output or use a microphone input. If unsure, skip the cable check.
2. Choose **Record** and **Check devices**. Confirm both names, sample rates and channels. On a multi-input interface choose **One input** and select the connected port. Choose **Check timing**, or press **Ctrl+K** and find **input delay**. Setup leaves both streams closed.
3. Read the connection reminder. Confirm the wiring and choose **Start timing test**. Tracknest opens the checked route and sends five short pulses over six seconds. It never plays the input back through the output. **Stop test**, Space or Esc cancels. The temporary audio is discarded after each check.
4. Repeat on the same route to compare up to ten runs. **Median** is the middle delay across runs. **Spread** beside it is the difference between the smallest and largest results. **Drift** compares the first and last pulse of the latest run. A weak, clipped, ambiguous or unstable return prevents a suggestion. Check the connections and level before repeating.
5. Disconnect the return. Restore your normal low listening level and use headphones before recording. Choose **Back to recording**. For a new single take on the same route, **Use measured** previews the delay and **Reset delay** removes it. Review any trim before zero. **Place take** confirms the position on a new track. Undo keeps the dry source.

Measure again after changing hardware, channel selection, driver buffers or clock settings. Two devices can report the same name. Results are local to the current session window and disappear on reopen. The saved placement persists. This check cannot decide where you meant to sing, and does not shift old performances, punch passes, groups or imported files.

### Put a take back on time

1. Double-click the new block. For a take recorded in the song, **Take start** shows where its first retained sample belongs, even after saving and reopening. Trimming the left edge moves this cue with the retained audio. Set speed to 1× to use the cue. Recording inside a group leaves a block for manual placement.
2. Leave **Input delay** at zero unless you know the offset. For a recording that arrived 7.5 ms late, type **7.5** and press Enter. Positive values place the clip earlier. Negative values place it later. Drag by one project frame, or type milliseconds from −1000 to 1000. You can also preview a result from **Check timing** for a take on the measured route. This adjustment is a draft until you place the clip.
3. Choose **Place take** to add a separate track. If the correction would put sound before the start, review the trim checkbox. It shortens only this placement. Tracknest blocks a trim that would hide the entire take. The source stays intact.
4. In **Arrange**, select a song-level audio clip. Type a **Start frame** at 48,000 frames per second, or use **−** and **+** to move one frame. Hold Shift for 1 ms. The clip stays locked to this time across tempo changes. Inside a group, edit its relative musical position instead.
5. You can also drag the block onto a track or use **Place at cursor**. These use the chosen position. The first placement replaces the pending cue. Undo restores it. Save a separate copy first if you want to keep the unplaced cue.

### Sing a line again or loop a passage

1. To keep a good vocal and try a different phrase, click its audio clip in the song and choose **Punch in**. For a new part, set the playhead and choose **Record → Punch / repeat**. Change the bar count to set a new window from the playhead. **Single take** returns to ordinary recording into Blocks.
2. Choose **Use Arrange range** to copy your marked passage once. When punching over a vocal the entire passage must fit inside that take. You can also drag on the recording ruler in either direction. **Snap to beats** follows the song tempo. Type **In** and **Out** as times or turn on **Frames** for exact song positions. Out is the first frame outside the passage. Allow some room for breaths and fades. Choose one to eight passes, up to two minutes of recorded audio in total.
3. Put on headphones. **Four clicks** counts you in once. **Backing** plays up to one preceding bar once, including the selected voice if audible. At In the guide omits that placement. Other clips and effect tails can still sound. **Hear guide** rehearses all passes without opening the microphone. Check the entry and the hard loop back to In.
4. Use **Check devices** and select the input channels. **Start recording** opens the input. It stays open through the lead-in and passes. The project retains only the dry audio between the chosen boundaries. No microphone sound goes to the speakers. Use **Stop + keep**, Space or Escape to keep a partial last pass. **Discard all passes** requires confirmation.
5. Tracknest puts each pass on a separate track at In. When punching over a clip, the original stays as it was and new placements start muted. With a new part, only the first pass starts unmuted. Choose **Comp takes** while the clips are selected. After reopening, click the main take and Shift-click the alternatives. One song undo removes the entire recording operation. If insertion fails, **Save take as WAV** keeps all passes in order in one continuous file.

The punch range and number of passes belong to the current setup. The recorded tracks persist. The clocks use the device rates. Physical I/O delay and drift can affect alignment. Check **Start frame** on each pass before comping. A time shift cannot recover sound outside the recorded window. In groups use an ordinary single take or return to the song to punch.

### Keep the best parts of different takes

1. Place the takes where they belong in the song. They must overlap. Select the main audio clip in **Arrange**, then choose **Comp takes**. Add another recording with **+ Add take**, or Shift-click alternatives before opening the editor. The first selection sets the result's length, track mix and volume automation.
2. Drag across an alternate lane, in either direction. The coloured strip shows which take supplies each phrase. Drag on **Main** to restore part of the original. Replacing a range keeps the parts outside it. Use **Undo** and **Redo** to compare choices.
3. For precise edits, click the phrase in the top strip. Change **From** and **To**, then choose **Use range** or **Reset range**. **Frames** uses the song's 48 kHz clock. The end frame lies outside the selection. You can also Tab to a take name and press Enter to start a range. **To phrase** zooms in. **Fit** returns to the full main take.
4. Compare **Hear main** with **Hear comp**. The selected phrase includes up to half a second on each side. **Whole take** previews the full performance. **With backing** includes the rest of the song. The comparison excludes the other selected takes. If you hear nothing with the backing, check track mute and solo.
5. Try the default **5 ms** crossfade, a longer transition or **Hard cut**. Crossfades use real overlapping audio. A join can move to one side of the cut to stay within a recording. If there is too little room, shorten the fade or move the boundary.
6. **Deep Copy** makes new blocks. Edits to an original will leave those blocks alone. Repeated slices from the same block still share one definition inside the new performance. **Linked Copy** keeps using the original blocks. By default the selected original clips will be muted. Clear the mute checkbox if you want layers. Listen for doubling.
7. Choose **Create track** when you want the result in Arrange. To work on the choices later, use **Keep draft** first. The new track keeps each clip's gain, pan and source edits. It uses the main clip's outside fades and the chosen transitions for the internal joins. The original recordings and other clips stay intact. One song undo removes the new track and restores the previous mute settings.

### Keep vocal choices for another day

1. In **Comp takes**, choose at least one phrase from another take. A drag sets a phrase when you release the mouse. After typing a boundary, choose **Use range** or **Reset range** before continuing.
2. Choose **Keep draft**. Type a short name over the suggestion and press Enter, or choose **Keep draft** again. You return to Arrange. The tracks still sound the same. **Save** the song with Ctrl+S to write your choices to disk. If you need an older copy, choose **Save As** and use a different name.
3. Open **Comp drafts** under the Blocks controls in the main arrangement. You can also press **Ctrl+K** and type **comp drafts**. Choose **Resume**. The lane order, phrase boundaries, fade, mute setting and copy mode return. Choose **Hear comp** to check the current sound of the takes.
4. To revise the version, choose **Keep draft** then **Update draft**. To keep an alternative too, type a new name and choose **Keep both**. Pressing Enter in this name field leaves the stored version unchanged. **Cancel** and **Discard changes** leave your earlier choices intact.
5. **Create track** makes editable clips from the current choices. It leaves any stored version alone. If you want both the revised choices and the resulting track, update the draft first, resume it and create the track. Mute an earlier result if you only want to hear the new one.

**Remove** in the version list asks for confirmation. Removing a draft leaves takes and finished tracks in the song. Undo restores the draft. You can keep up to 64 versions in a song. Saving choices reuses the original media.

If a version says **Unavailable**, check that the original clips still belong to the same tracks with the same timing and trims. Undo a move, replacement or grouping change to restore them. For an offline take, open an intact copy of the project. Tracknest keeps the choices even if it cannot resume them. It never picks a replacement by name. Changes to gain, tone and the mix are audible when you resume.

Try **Examples/Morning Signal drafts.nest**. **First answer** takes one phrase from the second performance with hard cuts. **Two answers** uses two phrases and a 5 ms crossfade. Both share the original takes. The finished track uses independent editable blocks.

### Turn a melody into notes

1. Sing or import one clearly pitched part. Leave a short separation between repeated notes. The pitch detector is monophonic.
2. Open the take in **Create**. Drag a waveform edge or type a time into **In** or **Out**, such as 0:06.750 or 6.75. Choose **Frames** for exact sample numbers. The source peak covers the full recording. Changing speed also changes pitch. The original bytes remain intact. For a long recording, trim to an analysis region of at most 57.6 million frames, about 20 minutes at 48 kHz.
3. Choose an instrument. **Hear demo** plays a short original phrase. **Extract notes** uses the selected source region at its original speed. Leave **Snap** off to keep the performance timing. Place the cursor at the intended song position before extraction so tempo changes line up.
4. Choose a sound and use **Try melody** before **Apply sound**. **Hear block** plays the saved choice. The original take and melody are separate blocks. The same source audio is stored once.
5. **Try harmony** lets you select a key and major or minor scale. Audition any of seven diatonic triads against the melody. **Place** explicitly adds the chosen chord on a new harmony track. The application does not infer an entire chord progression from singing.

### Draw or correct a pattern

Choose **Draw a pattern** or **+ Pattern**. Set **Length** to the next note value, or open its menu for an exact custom duration. Click a cell or drag to paint. Drag a note straight up or down to change pitch and keep its timing. Drag sideways to move it on the grid. Pull either edge to resize. Right-click a note to edit its performance. Right-drag to erase. Turn the wheel over a note to change its length. Turn it over an empty cell to set the next note's length. Use **Lower** and **Higher** to move by octaves.

The last note you draw stays selected. Click another note to switch. Use **Key** for the MIDI pitch, **Start** and **Length** for exact ticks and **Velocity** for strength from 0 to 1. Click a value, type and press Enter. For a softer pickup, draw one note before the beat and set **Velocity** to 0.55. Hold a note or its edge still to select it without changing the timing.

A quarter note has 960 ticks and a bar has 3,840 ticks. Quantize moves starts toward the selected grid by the chosen strength. **Restore sung timing** restores detected note start and end times where performance information is available. Ctrl+Z undoes a gesture.

### Draw a beat and vary the ending

1. Choose **Draw a beat** on the blank timeline, **+ Beat** in Blocks or search for `drum grid`. Each column is one sixteenth note. Try **Tight Kick** on 1 and 3 and **Room Snare** on 2 and 4. Click a sound name to hear it. **Hear beat** previews the pattern before you place it.
2. Drag across **Metal Hat** to draw a row in one gesture. Start on a hit to erase or drag with the right button. Right-click one hit to adjust its performance. Ctrl+Z undoes the stroke. Shift paints an accent. Turn the wheel on a hit to change its strength. Hold Shift for finer steps. Alt-click selects a hit without toggling it. With the grid focused, use the arrow keys, Enter or Space to toggle, and Delete to erase.
3. Set **New hits** for the next stroke. Adjust **Velocity** for the selected hit or **Late** to delay it within its step. **60%** swing delays every second sixteenth by 48 ticks. Choose **Apply to beat** to move the existing offbeats in all bars. **Straight** and **Apply to beat** reset those delays.
4. **+ Bar** adds a blank bar. **Repeat bar** appends editable notes from the current bar. **Trim last** removes an empty last bar. The grid supports one to eight bars of 4/4. To repeat an entire beat while keeping its edits linked, use **Linked Copy** on the timeline.
5. Choose **Arrange** and drag the beat onto a track, or use **Place at cursor** in the editor. Double-click a placement to see the individual tracks. Use **Beat grid** there to change the shared rhythm. **Back to tracks** returns to the nested arrangement. If a part contains overlapping hits on one step, shifted placements or a different instrument, use the nested tracks and piano roll to keep the details.
6. For a separate fill, select the last repeat and Shift-click **Deep Copy**. It moves to a new track at the same time with independent notes and mixer rows. Add a tom or a clap. Save and reopen. **Examples/Switchback.nest** has two linked bars and a separate fill at a faster tempo.

To send just the kick and snare, export **Constituent blocks**. Use **Blocks and groups** for a complete beat or **Aligned stems** for the two song tracks and one shared return. Allow tails to let the last hits ring into the following bar. Turn them off for tightly trimmed loops.

### Change the sound of a drum

In **Create → Beat grid**, open **Drum sounds** above the steps. Try **Use Wire Snare** in place of Room Snare. Click its name on the left to hear a single strike, or **Hear beat** to hear the groove. Compare with **Ctrl+Z** and **Ctrl+Y**. Choose **Use Air Clap** for a wider tail in place of **Hand Clap**. Switch back in the same menu.

- On the **Deep Kick** row choose between **Punch Kick** and **Stage Kick**. The Stage Kick pitch falls more gradually after the beater hits.
- On the **Room Snare** row try **Use Live Snare** for a resonant head and a stereo tail. Keep Wire Snare for a shorter sound.
- On **Metal Hat** choose **Use Pedal Hat** for a short tick or **Use Loose Hat** for a longer wash. Compare velocities 72 and 120 on Loose Hat. The harder hit opens up.
- On **Brush Snare** choose **Use Rim Click** for a short stick sound in between the full snare hits. This shares MIDI key 40 with Brush Snare. The other alternates also keep their row keys. Export WAV or FLAC to retain the sounds.

The change applies to the whole row, including linked repeats. It keeps your timing, tuning, accents and mix. A sound chosen before the first hit adds an empty row. To change just one repeat, make a **Deep Copy** first. Choose a new filename when upgrading. Punch Kick, Wire Snare and Pedal Hat require format 18. Air Clap requires format 21. Stage Kick, Live Snare, Loose Hat and Rim Click require format 22.

## Correct one recorded note or move a phrase

1. Double-click a recorded clip and choose **Correct a note**, or use **Audio → Correct pitch and timing**. A linked block shares these changes. To edit one occurrence independently, Shift-click **Deep Copy** in Arrange first.
2. Drag over the note. Choose **Both** to keep a stereo performance together, or **L** or **R** for one input. Try **Pitch** at +20 cents for a slightly flat note. A semitone is 100 cents. A constant adjustment keeps the shape of the performance, including slides and vibrato.
3. To move a late phrase, include quiet space on both sides and press **Earlier** twice for 20 ms. **Later** moves the other way. Alternatively, type a signed value in **Move**. Turn on **Frames** for exact source positions and one-frame steps. At 48 kHz, −960 frames means 20 ms earlier.
4. Compare **Hear dry** and **Hear change**. Both replay the selection with up to 250 ms on either side. Dry bypasses this correction only. Both keep channel settings, other edits and the same listening level. **Apply** changes the block. **Ctrl+Z** undoes it and **Ctrl+Y** redoes it.
5. A mint line marks each corrected range. When you first open this tool with the whole trim selected, it selects the first correction inside the trim. Click a mark or choose **Next edit**. Change the settings and apply again or choose **Reset range** to remove that correction. Other ranges stay in place. If left and right differ, select one input first.

Select at least 60 ms plus the amount of movement. The limits are 200 cents and 250 ms in either direction. Only the quiet edges change length during a move. If a word would touch either edge, include more of the gap or reduce the amount. Corrections on one input cannot overlap each other or reversed audio. Listen for changes in vowel tone. Tracknest leaves the original samples intact and saves the edit with the block in .nest format 16. For a whole take or a length change use **Time & pitch**.

## Change pitch or fit a phrase to the beat

1. Double-click the audio clip in **Arrange**, then choose **Time & pitch**. Check the linked clip count. If you want to change only this occurrence, return to Arrange and Shift-click **Deep Copy** first.
2. Try **Pitch** at **+3.00 semitones**. The length stays the same. A hundredth of a semitone is one cent. Use **Length** to stretch or shorten the phrase without retuning it. You can type a duration such as 0:02.125 or switch on **Frames** and type 102000. The target uses the 48 kHz song clock. Source trim uses the recording’s own sample rate.
3. For a beat fit, choose a beat count. Click **From clip** to switch to the song cursor, or switch back to the selected clip. Check the bar and beat, then press **Fit to beats**. The calculation uses the current tempo changes once. It leaves the clip’s start and any existing placement trims alone. Refit explicitly if you change tempo later.
4. Compare **Hear original** and **Hear change**. Both keep the source trim, speed and channel edits. **Apply** updates the full audio block and every linked use. **Reset** removes this tool’s settings from that block. Undo either command with Ctrl+Z. The two controls in **Trim** for start and end still refer to the original recording.

Try **Answering Lines.nest**. At beat four of bar one, one beat at 96 BPM and three at 120 BPM last 2.125 seconds. The first two phrases share the three-semitone lift and that exact duration. The separate part underneath the repeat still lasts two seconds and plays at its recorded pitch.

The tool covers half to double the duration and one octave up or down. It applies a constant change to the whole trimmed recording. For one recorded note or a timing nudge use **Correct a note**. If a placed slice would run past the new end, shorten that slice first. The waveform shows the original source after repairs. **Extract notes** follows that performance at the original rate. The **Speed** control couples duration and pitch and still works alongside these settings.

Listen for changes in vowel tone, low notes and drum attacks, especially with large shifts or a complete mix. This version has no formant control or automatic tuning. Long recordings are analysed in full on a cancellable worker. Use **Save As** before making a version for an older reader.

## Repair an input or build a stereo pair

Open an audio block in **Create**. The upper waveform is the left input and the lower waveform is the right input. Read their individual peaks before changing gain. The waveform includes source repairs. The trim, range and gain edits appear on top. The peak readings reflect the full source after repairs and before level changes. It does not include downstream track effects.

### Fix one part of a recording

1. Double-click the clip. To change one occurrence, use **Deep Copy** first. **Repair** changes every placement that shares the block. The original recording stays in the project.
2. In **Repair**, choose **L**, **R** or **Both**. Mono recordings have one input. Drag a range on the waveform, type its **From** and **To** positions or use **Select trim**. With **Frames** on, the ending number is the first frame outside the range.
3. Use **Remove DC offset** if a waveform sits above or below the centre line. It subtracts the average separately on each input. This can increase the peak. Use **Reverse** to play the region backwards. Both operations need two or more frames.
4. To set a sample peak, enter a **Peak** from −60 to 0 dBFS and click **Normalize**. The default is −1 dBFS. **Both** applies a common gain so the left and right stay in balance. Silent ranges cannot be normalized. Fades, gain points and mix controls still apply afterwards. Check the master before delivery.
5. **Hear before** bypasses all repairs for the range. **Hear after** includes them. Both use the same gain and routing. Listen across the boundaries too. A sharp change can click. Select a quieter boundary or add a short fade in **Edit range**.
6. **Undo** removes one change. **Reset all left repairs** clears repairs on the entire left input, including outside the highlight. The equivalent buttons cover the right, stereo pair or mono source. Reset keeps the trim, silence, fades and gain points. You can undo a reset.

Try **Examples/Restored phrase.nest**. The left input runs backwards from 1 to 3 seconds and has its offset removed. Both inputs share a peak adjustment between 0.5 and 3.5 seconds. The right rhythm should remain in time.

### Reduce steady room noise

1. Double-click the audio block. In **Create → Noise**, choose **L**, **R** or **Both** for stereo. The waveform here shows the original recording. Find 0.1 to 10 seconds of the same room sound without any voice or music. Drag across that interval or type its boundaries and choose **Use as noise sample**. This leaves the audio unchanged.
2. Select a passage with both wanted sound and background. Compare **Original**, **Reduced** and **Removed** at a low listening level. These previews play up to ten seconds of the selected inputs before other edits. **Show sample** returns to the original interval. If you hear words or notes in **Removed**, lower **Depth** or sample a quieter passage. Depth limits the reduction in each frequency band. It does not guarantee a particular drop in level.
3. **Apply** processes the entire chosen input, including outside the trim. All linked uses update. For a single independent version, choose **Deep Copy** first. Each change starts from the dry source. To use a different sound on the other side, select that input and repeat. **Reset** removes its noise reduction while retaining the other edits. Undo and redo each change separately.
4. Choose **Hear block** to listen with the other edits. Check earlier repairs after changing noise settings because they run next. Save under a new name. The file embeds the original and the processed signal and may grow by roughly the size of the recording for each distinct result.

Try **Examples/Room Light.nest**. Open **Untouched room take**, choose **R**, sample 0 to 0.300 seconds, set **Depth** to 15 dB and compare a longer passage. **Night duet** contains two linked uses with a repaired click on the left and less room sound on the right.

If Tracknest reports the processed sound missing and the original is intact, open **Noise → Rebuild from original**. The replacement must match the saved hash. Use **Save As** to keep the recovered file. If verification fails, keep the damaged copy and open a backup. Steady hiss or hum is a better match for this tool than changing street noise, clipping or overlapping voices.

### Take a click out of a recording

1. Double-click a block, choose **Repair** and select the area to search. **Both** checks both inputs, **L** or **R** checks just that input. **Find click** highlights a possible short spike on one side. It makes no edit. An intentional attack, consonant or drum hit can also look like a click.
2. To locate a pop yourself, choose **Frames**, zoom to **Samples**, and drag or type the smallest useful range. **From** is included and **To** is excluded. Keep the selection within 3 ms and leave at least 1 ms of source on each side. For example, a single sample at 48 kHz might run from 16384 to 16385.
3. For a short range **Hear original** skips earlier source repairs, **Hear current** keeps them and **Hear repair** adds the proposed correction just for this comparison. The previews include up to a quarter second on either side. Input gain, routing, time and pitch still apply. Start with a low listening level.
4. Choose **Heal right**, **Heal left**, **Heal mono** or **Heal stereo** to replace only the selected samples. Tracknest estimates them from both sides. Check the result with **Hear current**. **Undo** reverses one edit. The original recording stays embedded. Linked copies share the change. Choose **Deep Copy** first to work independently.
5. **Next click** continues through the initial search range, including the other input at the same frame. Skip anything you want to keep. **Back to range** restores the original zoom and selection. It keeps the repairs you made.

In **Examples/Quiet Interval.nest**, open **Original with clicks** from Blocks. Try the right spike at frame 16384, then the four left samples from 66041 to 66045. The original track starts muted. The two audible placements share the repaired block. A longer crackle, a clipped word or constant noise may need another take or a different treatment.

### Inspect a sample

1. Click the peak reading on the left or right input. The highlighted cell is that input's loudest sample after repairs. The reading above both waveforms chooses the louder input. Tracknest opens **Edit range** with exactly one source frame selected.
2. Use **−** and **+** to zoom. **Fit** shows the full source. **To range** or **To trim** centres the selected region. **Samples** shows up to 64 frames around the selection or the chosen curve point. Use the arrows to pan by half a view or type **First frame** for a precise location.
3. Hover over a sample at high zoom for the signed value and time. Frame numbers start at zero and use the source sample rate. Navigation leaves the session unchanged. Click a sample in **Edit range** to replace the selection before you apply a repair.

### Shape a phrase

1. Try **Examples/Phrase balance.nest**. Double-click the placement in Arrange. In **Gain curve**, pick **L**, **R** or **Both**. A change to a linked block will affect every use. Deep Copy the placement first for an independent edit.
2. Click to add a point. Drag it up or down for gain, or sideways for time. Use **Frame** and the percentage field for precision. **100%** restores the original level at that point. Zero silences that sample and 400% multiplies it by four. Watch the master peak when boosting.
3. **Previous point** and **Next point** find adjacent handles even at sample scale. A point stops before its neighbour. In **Both**, changing a point also places it on the other input. Selecting one leaves both curves alone.
4. **Remove point** affects that position on the selected inputs. **Reset curve** clears only their points. Range gain, fades, silence and trim stay in place. **Undo** reverses a whole drag in one step.

The centre line means 100%. The original first and last samples stay at 100% unless you put a point on them. In between, amplitude changes linearly. These points multiply the range edits. A boost cannot bring back a silenced range. Use **Clear gain** in **Edit range** to undo that silence. Use **Hear block** to check the result.

### Silence a noise on one side

1. Choose **Edit range**, then **L** or **R**. Drag over the noise. **Both** uses the same range on both channels. Move between L and R to retain separate selections. Selecting alone leaves the project unchanged.
2. Type **From** and **To** as times or switch to **Frames**. The first frame is included and the last is excluded. **Hear range** previews the chosen input through its routing. **Select trim** selects the entire trimmed region.
3. Choose **Silence**, **Fade in**, **Fade out** or enter a value and choose **Set gain**. A fade is linear in amplitude. Each operation replaces the gain shape in the selected range. **Clear gain** restores unity there. **Undo** restores the previous edit. A hard cut through a loud sample may click. Use a short fade near the boundary.
4. Choose **Trim** to change the common in and out points. Use **Hear block** to check the complete edited block. Linked copies share these edits. Deep Copy a placement first if only one occurrence should change.

### Route left and right

- The dB field, **M**, **S** and **Ø** on each input control gain, mute, solo and polarity. Mute takes precedence. Solo changes what reaches playback, note extraction and export. Turn it off after isolating a part.
- **Channel mix** shows the two output rows. Each row combines percentages from L and R after range gain and input controls. Direct sends 100% to the matching output and 0% to the other one. **Swap L/R** exchanges the rows. **Crossfeed** sends 85% straight and 15% across. Enter negative values to subtract a signal. Use **Check master** if signals add together.
- **Width** sets a symmetric matrix. At 0% each side receives the average. At 100% each keeps its source. Values above 100% increase differences and may overload. **Direct** resets the matrix. **Reset inputs** leaves range edits and the matrix in place.
- **Split L/R** creates two editable blocks in **Blocks**. These retain each input's routing to the outputs. Place both at the same start on equivalent tracks to reconstruct the pair. The original block is still there. Avoid playing the original and the pair together unless layering is intentional.
- **Join stereo** creates another editable block from matching opposite parts. Their source, trim, speed, time and pitch must match. When more than one partner matches, choose one by name and ID. Both original parts stay available.
- **Extract L** and **Extract R** create independent mono blocks using the chosen input before the matrix. **Make mono** creates a mono block from the average of the two routed outputs. Opposite polarities can cancel. The track's equal-power pan then applies to mono blocks. Stereo parts use balance. The master output remains stereo.

Open **Examples/Channel repair.nest** to try a four-second example. The left input has interference from one to two seconds. Its level is set to silence there. The right rhythm continues. Inspect the 85/15 routing, isolated L and R contributions and rejoined block. Only the rejoined block is placed on the timeline.

**Compatibility.** Local corrections need .nest version 16. Custom delay or reverb settings, a reverb send, EQ bypass and compressor order require .nest version 15. Sample instruments, the seven new resonant sounds and strummed chords need version 14. Kept vocal drafts require .nest version 13 and RC26 or newer. Creating the result track alone keeps the previous requirements. Named song ranges require .nest version 12 and RC23 or newer. You can use a temporary range in an older project and keep its format. Pan and delay points on tracks and any automation on buses require .nest version 11 and RC20 or newer, even when bypassed. Mixer buses without these points require .nest version 10 and RC18 or newer. Noise reduction requires .nest version 9 and RC17 or newer. An applied time or pitch change requires .nest version 8 and RC15 or newer. Unplaced takes with a recorded start require .nest version 7 and RC11 or newer. After placement, Tracknest uses the earliest version that can represent all edits. Track volume lanes, including bypassed curves, require .nest version 6 and RC10 or newer. Source repairs require .nest version 5 and RC9 or newer. Gain points require at least version 4 and RC8. Other channel edits use version 3 and RC6 or newer. Sessions without these changes keep the version 2 layout. Readers that predate these edits reject newer files. Use **Save As** before making changes to preserve an older copy. The source audio is embedded once even when several blocks use it.

## Arrange and reuse

Drag a sound from **Blocks** to an existing track or the empty row below the tracks. To use the playhead instead, select the track and choose **Place** in **Blocks** or **Place at cursor** in **Create**. Drag the middle of a clip to move it. Press Esc before releasing to cancel a drag. Overlaps layer. Select a clip for gain, pan, mute, fade and trim controls. Pattern trim uses ticks. Audio trim uses 48 kHz timeline frames. Click the ruler inside a clip, then **Split** to create two independently trimmed placements of the same source.

### Make room for an intro

1. Return to the song in **Arrange** with at least one placed clip. Choose **Arrange > Add opening bars…**.
2. Set **Empty bars**. For a four-bar intro, the old first bar becomes bar five. Check the time shown, then choose **Insert bars**. Escape or **Cancel** leaves the song alone.
3. Choose **Fit** to check the result. **Ctrl+Z** undoes the insertion as one edit. Once the gap looks right, add a new part there.

The opening starts at the current first tempo. A point at the old first beat keeps its original tempo if you later change the intro. Musical placements, song automation and named beat ranges move by whole bars. Time-locked audio, pending take positions, saved vocal choices and named time ranges all move by the same number of project frames. Group contents, links and source audio stay intact. Check the temporary loop, punch and export selections again after inserting. These reset. Inserting bars uses the existing project format.

### Trim or fade a single clip

1. Select one clip in **Arrange**. Close **Automation**. If the clip looks too small for handles, zoom in or use the fields below the timeline.
2. Drag the white handle on the left or right. The opposite end stays put. The shaded part will be hidden. Drag back to restore material from the same block. Snap follows the grid. Hold Shift to trim more precisely. To change which part plays while keeping the start in place, use **Offset** instead.
3. Drag a gold triangle to soften the start or end. The line shows a linear change in volume. The two fades can overlap. Each can last up to 30 seconds. The **In** and **Out** fields show milliseconds.
4. Release to commit. Press Esc during the drag to cancel. Ctrl+Z undoes a complete drag. Move the clip from its centre.
5. For a keyboard edit, put the playhead inside the clip. Press `[` to trim the start or `]` to trim the end. Shift with the same key fades in to the playhead or out from it. In **Find**, search for **trim start**, **trim end**, **fade in** or **fade out**.

In **Window Seat**, the two voice clips share a recording. The first keeps six beats, the second uses all eight. Both have independent fades. A group can fade as a whole. To trim a part inside it, double-click the group. Editing a shared group changes all its repeats. To change only one repeat, Shift-click **Deep Copy** before opening it.

### Rehearse and reuse

Click the ruler where you want to start. Press **Play** or Space. **Stop** leaves the cursor where you stopped. When the song ends by itself, the cursor returns to your starting point. **Fit** keeps the last clips in view while the effects ring out.

If you jump a long way into a song, Tracknest needs to prepare earlier echoes, notes and reverb. It starts doing this while the cursor rests. An immediate jump can take longer. Open **Monitor** to check the playback queue.

1. Drag across the ruler in **Arrange** to mark the passage in blue. Drag either end to resize it. Work in either direction. Hold Shift for exact time between grid lines. To repeat one or more clips, select them and press Ctrl+L. The range includes the gaps and you hear the whole mix. Use Solo to hear a single track.
2. Press Space to hear it. **L** turns repeat off or on. Turn it off during playback to continue past Out and hear the rest of the song. Effects can ring across the repeat. Allow for audio already queued at the output. Clicking the ruler seeks. **Go to start** stops and rewinds. With no mark, Loop repeats from the starting playhead to the end.
3. In **Ranges**, choose **One bar** for a bar from the playhead or **Use clips** for the selection. **Beats** follows tempo changes. Click In or Out to type bar.beat.tick, starting at 1.1.0 with 960 ticks per beat. **Time** keeps both ends fixed. Use **Frames** for exact positions at 48 kHz. Out is the first frame left out. Switching to Beats rounds to ticks.
4. Type a name and choose **Save range**, then save the project. Use **Recall** to load a range without playing it. You can rename it or adjust both ends. Choose **Update** to change the saved passage or **Save new** to keep both. Use **Remove** to delete only the saved entry. Undo and Redo work on saved changes. Adjust an old range that now ends past the song before playing or exporting it.
5. **Close** hides the panel and keeps the mark. **Clear** turns off repeat and clears the mark. Saved names stay available in **Recall**. Opening a project leaves all ranges idle. A nested group keeps a separate temporary mark until you leave that group. Return to the song to save a name or use the range for delivery.

In a nested arrangement, **Play group** monitors the open group by itself, with its inner mixer, effect return and master. Its song occurrence supplies the tempo and timing of each take. The parent strip is bypassed while you work inside. The **Back** button stops group playback and returns to the previous level. Recording in a group uses the same isolated backing and keeps the new dry take in Blocks.

Change the BPM field to insert or update a tempo point. Use **Clear tempo** to remove a selected point other than the starting tempo. Notes follow beats across changes. Audio stays at its captured absolute time. Moving the placement explicitly sets a new time anchor. The current meter is 4/4. Use **Fit**, zoom controls and the lower timeline slider to navigate.

- **Linked Copy** adds a new placement sharing the same editable definition. Its position is independent. Editing the content changes all linked instances.
- **Deep Copy** puts independent, editable content on a new track. Inside groups, child tracks, placements, notes and definitions get fresh identities. Repeated links inside the copy stay linked to one another. Only immutable source recordings remain shared. Shift-click **Deep Copy** to replace the selected placement in one undo step.
- **Bounce** creates a new stereo waveform block. The editable original remains. The release-tail setting in Export also governs the bounce.

Ctrl-click or Shift-click clips across tracks, then use **Group**. Double-click the group to enter its nested timeline. Click **Back** or press Alt+Left to return to the previous selection. Click the parent name to move up one level, or **Song** to jump to the top. A group placed once can still contain linked parts. Look for **linked** on a shared clip. The song tempo stays global. Group edits propagate to all uses of that definition. To change only one verse, Shift-click **Deep Copy** first. To replace a placement, select it, click a different source in Blocks, then choose **Replace with selected block**. Remove deletes the placement while preserving source blocks.

## Make room for the lead

1. Open **Examples/Tidal Lines.nest**. Select **Backing** and press **A** or choose **Automation**, then select **Volume**. In **Mixer**, choose **Automate** on the same channel. The backing dips beneath the guide and rises as **Rhythm** enters at bar three.
2. Click the graph to add a point. Drag it to change the beat and level. Hold Shift to ignore the grid. **+ Point** or Enter places a point on the existing curve at the playhead. **Prev** and **Next** find points even outside the view. Use **Fit** to include them all.
3. Click the position or level to type. Enter `2.3.012` for bar two, beat three, tick twelve. Left and Right move a selected point by the grid. Up and Down change it by 1 dB. Hold Shift for a single tick or 0.1 dB. The bottom setting of −90 dB silences the track.
4. **Bypass** preserves the curve while you compare. **Remove** or Delete removes only the selected point. **Clear** removes only the current curve. Undo restores it. Choose **Done** or press **A** to return to the clip controls.

The curve follows beats as the tempo changes. It starts at the fader level unless you set a point at the start. The level moves smoothly in linear amplitude between points and holds after the last point. A 0 dB point keeps the fader level. You can still adjust the fader during playback. Editing points stops playback. Fader moves do not record points.

Each track and each bus has its own lanes. Moving a clip leaves the lane in place. To repeat a fade with a phrase, edit the lane inside a group. Linked uses share the shape. A Deep Copy lets you change one version. A lane on a parent track affects the combined sound and that track’s delay send. A send directly from a child has its own level. The master and stems include the automation. A reusable block or bounce skips the surrounding mixer and keeps the tracks inside the group.

## Put a delay on one word

1. Open **Examples/Side Street.nest**. In **Mixer**, choose **Delay send curve** on **Guide**. The three peaks send three phrases to the same echo. Use **Bypass** to compare with the fixed send, then switch it back on.
2. To make a new echo, put a point at **0%** just before the word. Raise the send over the word and bring it back to **0%** just after. Echoes already in the delay fade away. Leave room for them at the end or include the export tail.
3. Switch to **Pan**. Drag up for right and down for left. Click the value to type `L 40`, `Center` or `R 25`. A mono part moves between the speakers. A stereo part changes balance. With a point selected, Up and Down change either pan or send by one percentage point. Hold Shift for a tenth.
4. Both curves hold their first value before the first point and the last value afterwards. Add a starting point when you want to begin in the center or with no echo. The fixed mixer setting returns when you bypass or clear that curve. Your other curves stay in place.
5. In **Mixer**, choose **Automate** on **Groove**, then **Volume**. The beat and bass rise together at bar three as the tempo changes. Double-click **Street beat** in Arrange, select **Shaker** and open **Automation → Pan**. This shorter curve starts again in each copy. Press Alt+Left to return.

## Set the headphone level

1. Choose **Monitor** at the bottom right, or press **Ctrl+K**, type **headphones** and press **Enter**. When stopped, **Check output** reads the current playback name and format. Use **Choose output** and **Use output** to change it. It sends no sound and leaves the microphone off. Check again after changing the output device.
2. Choose **Mute**, lower **Level** and check the physical volume on your headphones. Use the arrow keys on the slider for 1 dB steps. Start a short passage, then release Mute at a low level. Playback and recording keep moving while muted. Windows may already have a short buffer of sound.
3. Choose **Mono** to hear the average of left and right in both ears. If the vocal gets very quiet, inspect the source channels and polarity before changing the mix. **Reset level** returns to 0 dB while keeping Mute and Mono as set. The footer shows the current listening mode when the panel is closed.
4. Use **Esc** to close the panel. During recording, **Space** or **Esc** stops and keeps the take. The panel can also be opened from the take editor. A new window starts in stereo at 0 dB. Opening another song in this window keeps your listening controls.

If the footer shows **Gap**, check **Monitor** for the first missed audio measured from playback start and the longest interruption. Check a take against the backing near that moment. Silence while the queue fills or after the ending appears as padding. **Over** means the mix exceeded full scale before the listening level. Lower the contributing tracks or master. **Fault** means invalid samples were silenced. Check the source before exporting. The report covers delivery to the output buffer. It cannot confirm what played through the hardware.

The level, Mute and Mono apply to song playback, previews and count-in. They leave your dry recording, master meters, exported files and Windows volume alone. This panel does not feed the microphone back into your headphones.

## Mix and export

Use **Mixer** for level, pan, mute, solo and polarity. Peak readings are sample peaks. Reset a channel's peak by clicking it. The master starts at −6 dB. **Details** reveals three-band EQ, compression and additional channel settings. Use **Bypass EQ** to hear the original tone and **Compress first** to control peaks before EQ. The compressor has a fixed 3:1 ratio, 10 ms attack and 140 ms release. Adjust its threshold with **At**. If the master clips, lower the master or the contributing channels before 24-bit export.

### Give one channel a moving double

1. Open **Mixer**. On a keys track, click **Chorus** beside its peak reading. You can also use **Mixer > Stereo chorus** for a selected track or bus. Check the name at the top before you edit.
2. Tick **Chorus**. Try **Rate** 0.050 Hz for one slow sweep every 20 seconds, **Depth** 2.00 ms for a small movement around a 10 ms delay and **Mix** 0.25 for a little shimmer. Drag a value or click it, type a number and press **Enter**. A mix of 0 is dry and 1 plays the double alone.
3. Untick **Chorus** to compare. Your settings stay in place. Check the sound in mono as well. If it loses body, lower the mix. **Close** hides the controls. **Reset** switches this chorus off and restores its defaults. Use **Ctrl+Z** to undo.

Chorus follows EQ and compression and feeds the channel fader and both sends. It stays with that channel in the export. A bus processes its combined inputs. Linked group copies share the chorus settings inside them. A changed setting needs .nest format 19 even while bypassed. Save the upgrade to a new file.

### Add space without doubling the dry sound

1. Open **Mixer** and raise **Reverb send** on a voice or bus to 0.20. Open **Effects**. Start with 20 ms **Pre-delay** to keep consonants clear and 1.2 s **Decay**. Raise **Damping** for a darker room. Change **Reverb wet** for the whole song or adjust one send.
2. On the last phrase, draw a **Delay send** curve or set the fixed send. In **Effects**, choose **Free time** in milliseconds or a note such as **Dotted 1/8** to follow tempo changes. Raise **Feedback** for more repeats. **Delay wet** changes their level.
3. Start with **Parallel**. Try **Delay into reverb** to put repeats in the room, or **Reverb into delay** to repeat the room sound. The first processor also feeds the second. Turn either processor off to bypass it and clear its tail. **Reset effects** keeps the channel sends and return fader.
4. **Return** controls the combined wet signal. Sends follow the faders, including the fader on a bus. The dry mix goes to the master once. Leave a send at zero when you want a dry track. **Ctrl+Z** undoes a change. After extending the tail during playback, restart playback to hear the new ending.

### Mix voices with one fader

1. In the song **Mixer**, choose **+ Bus**. Name the bus **Voices**. A bus collects several channels so they share processing and one fader. All tracks start at **Master**. The **Routing** page shows each current output. Changing the routing stops playback.
2. Choose **Add** beside the lead and harmony. To change an existing assignment, choose **Move here**. Each channel has a single destination. **To master** returns it to the main mix. Use **Find a channel** for longer sessions.
3. Choose **Show faders** and adjust **Voices**. Solo that bus to hear the combination, or solo a single voice to hear it through its buses. Muting a bus stops new sends from that branch. An existing delay can still decay. Open **Details** to apply EQ or compression to the summed voices. The volume lanes on the original tracks remain independent.
4. To balance those voices together with the piano, create another bus named **Ensemble**. Add **Keys** and **Voices** to it. To change a bus destination, select the bus and use **Output**. Tracknest marks assignments that would feed a bus back into itself. Removing a bus requires moving all its inputs elsewhere. You can undo these changes.
5. In an arrangement group, mix its internal channels as usual. Assign the song track carrying that group to a bus. A deep copy starts at the same output and can be rerouted independently. Clips on different outputs need a common destination before grouping.

Try **Examples/Ribbon Choir.nest**. **Lead** and **Harmony** share a compressor in **Voices**. That bus and **Keys** feed **Ensemble**. **Pulse** goes straight to the master. The recording sources are generated. To recreate the mix externally, add the Pulse, Ensemble and delay files once, then apply the master gain. For an independent remix choose **Tracks before buses**. Bus compression changes with the combined signal, so these separate tracks can sound different together.

### Choose an output

| Output | Contents |
| --- | --- |
| Master WAV | Stereo, 48 kHz, 24-bit PCM with dither, or 32-bit float for further processing |
| Master FLAC | The same 24-bit samples as the 24-bit WAV. Compressed without loss. Tracknest verifies the full stream before saving |
| Aligned stems | One 32-bit float WAV per track or bus feeding the master directly, plus one wet return. Add these once and apply the master trim. Earlier session saturation is excluded |
| Tracks before buses | In songs with buses, one aligned file per track after track effects and automation. Bus effects and bus mutes are skipped. The wet file is for reference. The manifest records the routing |
| Blocks and groups | One trimmed file per placement, including each group as a single local mix |
| Constituent blocks | One file per group child placement, excluding parent processing |
| MIDI | Instrument note starts, ends, velocities and the tempo map. Audio, effects and sound design stay in the project |

**Drum sounds on MIDI channel 10** maps the nine drum rows to standard kit keys. Alternate voices use the same keys as the original row. MIDI import selects the original sound. Turn it off for the pitches you wrote on normal instrument channels. When you open or import MIDI, supported channel 10 keys become tracks in a drum group. Other pitches on that channel appear in **Other keys**. MIDI preserves notes and tempo. Use a .nest project to retain group links, exact sounds, audio and mixing.

### Send one take or a group

1. Select a clip in **Arrange**. Shift-click to add more. To choose a specific child, double-click the group on the song timeline and select the child there.
2. Choose **Export → Blocks and groups → Selected clips**. A group produces one file. **Constituent blocks** produces the individual files instead. A clip keeps its own trim, gain, pan and fades. The surrounding track mixer is bypassed.
3. A muted placement prints as silence. To send a muted alternate, enable **Unmute for these files only**. For a single file, use **Hear clip** to check it. The override leaves the project untouched. The mix inside an intact group still applies.
4. Turn off **Include note and effect tails** to keep the exact clip length. Give the folder a new name and choose its parent.

### Send a section of the mix

Select a stereo master, **Aligned stems** or **Tracks before buses**. Choose **Use Arrange range** to copy the current song mark once with no added tail. Moving the mark later keeps this export selection intact. For a different passage, choose **Time range**. If clips are selected, their earliest start and latest end give the initial boundaries. Choose **Use selected bounds** to refresh them. All audible parts of the song inside this interval contribute to the mix. To export just the individual clips, use **Selected clips** instead.

Drag **In** and **Out** or click to type minutes and seconds. **Frames** switches to exact 48 kHz song positions. The first frame is included and Out is the first frame left out. **Hear range** previews the cut. A late start can take time while earlier notes and effects are processed. For a natural ending, choose **Include note and effect tails** and check the duration shown. This stops recordings at Out and releases sustained instruments without starting the next phrase. Choose **Whole song** to restore a complete mix. MIDI always exports the song.

### Check the master

Choose **Export** and select a stereo master. **Check master** measures the chosen song or time range before dither with the selected tail, without opening a device or changing levels. The readings show integrated loudness in LUFS, the highest recorded sample in dBFS and an estimate of the reconstructed waveform peak in dBTP. A dash indicates silence or insufficient audio for an integrated reading. If the true peak reaches 0 dBTP, lower the master fader for headroom. Make an edit or change the tail and check again.

The waveform shows the stereo mix before dither. Click it to seek in **Arrange**. **Go to peak** locates the largest individual sample. **First clip** locates the first sample at or above 0 dBFS. The cursor uses the nearest song tick. Markers use absolute song time. A marker beyond the song takes you to its end. Returning to the song from a group exits the group view.

Use **Choose destination** to write the file. Both 24-bit options stop at a sample peak of 0 dBFS or higher. Lower the master fader to leave headroom. The float WAV preserves overs for further work. MP3, M4A and Ogg are import formats.

Choose a new folder name for stems or blocks. The manifest records IDs, start times and tempo context. Basic whole-song folders use version 2. Selection and range details require at least version 3, bus routing version 4 and pan or delay curves version 5. The manifest lists the placement paths and mute choices or the exact interval and total frames including the tail. An audio source region uses native sample frames, an exclusive end frame and speed. A changed block includes its duration ratio and pitch in cents. Placement trim uses 48 kHz project frames for audio or ticks for patterns. Each block entry includes its two fade lengths in 48 kHz project frames. A tail adds at least two seconds. Longer settings extend it up to one minute. Check the end of long echoes by ear. With custom effects, manifest version 6 includes the fixed sends, processors and return gain. **Aligned stems** contains one wet file named `return-effects.wav` or, with the original settings, `return-delay.wav`. Empty tracks produce silent aligned files. Legacy saturation and fades are outside the linear stem sum.

## Save, recover and open by double-click

Choose **File > Save** or press **Ctrl+S**. Pick a name and folder for a new .nest file. Use **Save project as…** for a separate version. Reopen your work using **File > Open project or recovery…**. On Windows, double-clicking opens it in whichever app you have chosen for .nest.

### Opening earlier and newer projects

This build reads .nest formats 2 through 22. Open an earlier file with **File → Open project or recovery** or **Ctrl+O**. For example, open a format 11 session, add reverb and press **Ctrl+S**. Tracknest asks for a new name because that mix needs format 15. The older project stays unchanged. If you keep the same format, **Save** works as usual. Choose **File > Save project as…** before editing whenever you want to keep the earlier version. Use that menu if another Windows program takes the **Ctrl+Shift+S** shortcut.

**Newer project format** shows the version declared by the file and the highest version this build understands. Choose **Cancel**, Escape or Enter. Your current project stays open. An unknown schema could discard media or edits. Use a newer Tracknest build or open a compatible backup. Renaming the file cannot change its format.

### Backups and recovery

Save the first version early on an NTFS volume. An asterisk marks unsaved edits in the project title and Windows title bar. A `.nest` file includes **all retained audio**, even unused takes. Before sharing a project, consider whether to share only the rendered master or stems. For a normal save Tracknest stages a sibling file, verifies it, backs up the previous valid version as `.nest.bak`, and replaces the destination. Keep independent copies of valuable work.

When leaving a song, choose **Save first** to continue after the write is verified. **Keep editing** or Escape stays in the current project. A cancelled or conflicting save leaves your edits open. If a background recovery write is running, a requested manual save follows it.

After the first save, edited sessions can autosave beside the project as `.nest.autosave` once per minute while the program is idle. Choose **File → Open project or recovery** and select the backup or autosave, then use **Save As**. A corrupt manifest cannot open. Missing or damaged embedded audio appears offline. Select the original audio in **File → Restore source** to match its decoded samples exactly or open a backup. Recovery and legacy files require Save As.

If a project has moved or another window saved it, choose **Save As** with an unused name for your working version. Open the other file separately to compare. Tracknest also protects an unreviewed recovery file. Use **File > Open project or recovery** to inspect it. Save that version separately or choose **Save As** for the current project to resume automatic recovery. Older sessions can contain recordings left on cleared lanes. Look in **Blocks** for the original hums and unused chops.

For optional Windows integration, keep the unzipped folder in a permanent location. In PowerShell in that folder run `.\Tracknest-Association.ps1 -Register`. Choose **Settings → Apps → Default apps**, search for `.nest` and select **Tracknest**. You can also use **Open with** on a known Tracknest project. To remove the registration, run `.\Tracknest-Association.ps1 -Unregister` in the same folder before moving it. The script offers Tracknest as a handler for the current account. Windows controls the default. No other extension is registered.

## Shortcuts

F10 focuses the menu bar. F1 opens the guide. Ctrl+K opens Find. Space plays or stops. Esc cancels an edit or stops playback. Ctrl+N creates a blank session. Ctrl+O opens a project. Ctrl+I imports audio. Ctrl+S saves and Ctrl+Shift+S uses Save As. Ctrl+Z undoes and Ctrl+Y redoes. In Arrange, A toggles automation. Choose Volume, Pan or Delay send. Delete edits points while the lane is open. With the lane closed, Ctrl+D makes a Linked Copy, Ctrl+Shift+D makes a Deep Copy, Ctrl+G groups and Delete removes selected placements. Alt+Left leaves a nested arrangement. Home and End jump through the timeline. L toggles repeat. Ctrl+L loops the selected clips. Use `[` and `]` for trim or add Shift for fades. Shortcuts yield to text fields.
