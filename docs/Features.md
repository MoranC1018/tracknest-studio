# Tracknest Studio feature wiki

Start with [a first line](Guide.md#get-your-first-line-into-the-song), [a vocal melody](Guide.md#turn-a-melody-into-notes) or [a beat](Guide.md#draw-a-beat-and-vary-the-ending). This index uses the labels in the current development build. Choose a control below for steps, limitations and examples in the [Guide](Guide.md). See [Workflows](Workflows.md) for gaps and hands-on exercises.

Use **Help > Feature guide** or **F1** for this index offline. Press **F10** to reach the menus. Use Left and Right, Enter to open, Tab to a command and Enter to choose it. Escape closes a menu and keeps the selected clip or automation lane. Delete leaves the song alone while a menu is open. A dash means there is no dedicated shortcut. Panel and editor controls follow the menu sections.

[File](#file) · [Edit](#edit) · [Create](#create) · [Arrange](#arrange) · [Audio](#audio) · [Mixer](#mixer) · [Export](#export) · [Window](#window) · [Help](#help) · [Recording and takes](#recording-and-takes) · [Instruments and rhythm](#instruments-and-rhythm) · [Waveform and channels](#waveform-and-channels) · [Arrangement and performance](#arrangement-and-performance) · [Mix and delivery](#mix-and-delivery)

## File

| Control | Shortcut | Try this |
| --- | --- | --- |
| [New session](Guide.md#get-your-first-line-into-the-song) | `Ctrl+N` | Begin an empty arrangement for a new song. |
| [Open project or recovery…](Guide.md#backups-and-recovery) | `Ctrl+O` | Reopen a saved song or inspect its .nest.autosave before saving a copy. |
| [Open MIDI as session…](Guide.md#import-a-recording) | — | Start from a MIDI score and use its tempo changes. |
| [Import audio…](Guide.md#import-a-recording) | `Ctrl+I` | Bring in a dry WAV and place it beside a beat. |
| [Import MIDI as blocks…](Guide.md#import-a-recording) | — | Add an external bass pattern without replacing the current tempo. |
| [Restore source…](Guide.md#backups-and-recovery) | — | Match the original recording when a source is offline. |
| [Save](Guide.md#save-recover-and-open-by-double-click) | `Ctrl+S` | Save the current edits and every retained take, including unused audio. |
| [Save project as…](Guide.md#opening-earlier-and-newer-projects) | `Ctrl+Shift+S` | Keep a second version before changing a verse. |
| [Newer project format](Guide.md#opening-earlier-and-newer-projects) | — | Compare the two version numbers and cancel. Use a compatible build or backup. |
| [Save first / Keep editing](Guide.md#backups-and-recovery) | — | Keep a take before leaving the song, or return to it without saving. |

## Edit

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Undo](Guide.md#shortcuts) | `Ctrl+Z` | Undo one fader drag, keeping the previous take. |
| [Redo](Guide.md#shortcuts) | `Ctrl+Y` | Restore the last edit after comparing it. |
| [Select all clips](Guide.md#arrange-and-reuse) | `Ctrl+A` | Select the whole open arrangement before making a group. |
| [Delete placements](Guide.md#arrange-and-reuse) | `Delete` | Remove a repeat while keeping its block in the library. |
| [Find a command](Guide.md#find-a-command) | `Ctrl+K` | Type a task such as “remove room noise” to go to its control. |
| [Linked Copy](Guide.md#arrange-and-reuse) | `Ctrl+D` | Repeat a verse and update its kick in both places. |
| [Deep Copy](Guide.md#arrange-and-reuse) | `Ctrl+Shift+D` | Make a separate fill on a new track. Hold Shift to replace the selected use. |
| [Group placements](Guide.md#arrange-and-reuse) | `Ctrl+G` | Combine a vocal and its response into one editable section. |
| [Split at playhead](Guide.md#trim-or-fade-a-single-clip) | — | Cut a clip at the cursor to change one word separately. |
| [Trim start to playhead](Guide.md#trim-or-fade-a-single-clip) | `[` | Exclude a long lead-in from this occurrence. |
| [Trim end to playhead](Guide.md#trim-or-fade-a-single-clip) | `]` | Stop one use of a loop just before the pickup. |
| [Fade in to playhead](Guide.md#trim-or-fade-a-single-clip) | `Shift+[` | Bring in a pad gradually up to the playhead. |
| [Fade out from playhead](Guide.md#trim-or-fade-a-single-clip) | `Shift+]` | Fade a tail from the playhead to the clip edge. |
| [Bounce to audio](Guide.md#arrange-and-reuse) | — | Render an editable group to a new waveform and keep its original blocks. |

## Create

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Prepare a recording](Guide.md#record-a-dry-vocal) | — | Check the input and count-in for a new vocal. Recording starts only on request. |
| [Draw a pattern](Guide.md#draw-or-correct-a-pattern) | — | Paint a two-note answer in the piano roll. |
| [Key / Start / Length / Velocity](Guide.md#draw-or-correct-a-pattern) | Enter to confirm | Set the strength of the last note you drew or type its exact timing. |
| [Draw a beat](Guide.md#draw-a-beat-and-vary-the-ending) | — | Draw a kick and a snare on different rows. |
| [Check wired timing](Guide.md#measure-delay-through-a-cable) | — | Measure an optional cable return only after checking safe routing. |
| [Punch or repeat recording](Guide.md#sing-a-line-again-or-loop-a-passage) | — | Repeat the end of a phrase over the same backing. |
| [Edit a block or group](Guide.md#arrange-and-reuse) | `Enter` | Double-click a pattern for its notes or a group for its nested tracks. |
| [Hum to notes](Guide.md#turn-a-melody-into-notes) | — | Keep a hum and turn its pitches into editable instrument notes. |
| [Comp takes](Guide.md#keep-the-best-parts-of-different-takes) | — | Take a first syllable from one performance and the ending from another. |
| [Comp drafts](Guide.md#keep-vocal-choices-for-another-day) | — | Resume an earlier choice of vocal phrases before committing the comp. |
| [Load instrument…](Guide.md#play-single-note-recordings-as-an-instrument) | — | Load separate, authorized WAV notes named by key, such as Piano 60.wav. |

## Arrange

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Show timeline](Guide.md#arrange-and-reuse) | — | Return to the timeline to move a placement. |
| [Add a track](Guide.md#arrange-and-reuse) | — | Give an answer vocal a lane of its own. |
| [Place](Guide.md#arrange-and-reuse) | — | Put the selected sound from Blocks on the current track at the playhead. Drag to choose a different position. |
| [Place at cursor](Guide.md#arrange-and-reuse) | — | In Create, put the block you are editing on the current track at the playhead. |
| [Set song tempo](Guide.md#arrange-and-reuse) | — | Set a faster tempo at the start of the chorus. |
| [Add opening bars…](Guide.md#make-room-for-an-intro) | — | Put four empty bars before an existing song and keep the tracks together. |
| [Go to start](Guide.md#rehearse-and-reuse) | `Home` | Return to the start of the open song or group. |
| [Play or stop](Guide.md#rehearse-and-reuse) | `Space` | Start at the cursor. Stop to hold your position, or play to the end to return to the cue. |
| [Loop playback](Guide.md#rehearse-and-reuse) | `L` | Repeat the marked range while checking an edit. |
| [Loop range](Guide.md#rehearse-and-reuse) | — | Mark two bars on the ruler for rehearsal. |
| [Loop selected clips](Guide.md#rehearse-and-reuse) | `Ctrl+L` | Repeat the combined span of the selected placements. |
| [Back to parent](Guide.md#arrange-and-reuse) | `Alt+Left` | Return from a verse definition to its parent arrangement. |
| [Volume automation](Guide.md#make-room-for-the-lead) | `A` | Draw a small dip under a lead vocal. |
| [Pan automation](Guide.md#make-room-for-the-lead) | — | Move an answering part between the speakers. |
| [Delay send automation](Guide.md#put-a-delay-on-one-word) | — | Send the final word into the echo and leave the rest dry. |

## Audio

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Choose audio devices](Guide.md#choose-a-microphone-and-headphones) | — | Choose the intended interface and channels before recording. |
| [Monitor output](Guide.md#set-the-headphone-level) | — | Check a mix in mono or lower the listening level independently. |
| [Trim a recording](Guide.md#fix-one-part-of-a-recording) | — | Set the reusable source region without cutting the original media. |
| [Time and pitch](Guide.md#change-pitch-or-fit-a-phrase-to-the-beat) | — | Fit a phrase to four beats, then adjust pitch separately. |
| [Correct pitch and timing](Guide.md#correct-one-recorded-note-or-move-a-phrase) | — | Adjust one recorded note by 20 cents and preview it against dry. |
| [Edit a waveform range](Guide.md#fix-one-part-of-a-recording) | — | Select the noisy side of a stereo passage in source frames. |
| [Repair a recording](Guide.md#take-a-click-out-of-a-recording) | — | Audition a detected click before healing it. |
| [Reduce room noise](Guide.md#reduce-steady-room-noise) | — | Use a quiet part of the take as a noise sample and audition the difference. |
| [Edit the gain curve](Guide.md#shape-a-phrase) | — | Draw a short gain dip over a breath. |
| [Mix stereo channels](Guide.md#route-left-and-right) | — | Correct reversed left and right inputs before mixing. |

## Mixer

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Show mixer levels](Guide.md#mix-and-export) | — | Balance the backing against the lead and check the peak displays. |
| [Bus routing](Guide.md#mix-voices-with-one-fader) | — | Check which channels feed a bus before moving an input. |
| [Add a bus](Guide.md#mix-voices-with-one-fader) | — | Put two backing vocals under one fader. |
| [Delay and reverb](Guide.md#add-space-without-doubling-the-dry-sound) | — | Set a short room and tempo-synced echo, then raise their channel sends. |
| [Stereo chorus](Guide.md#give-one-channel-a-moving-double) | — | Open Chorus on a channel. Adjust Rate, Depth and Mix or bypass the double. |
| [EQ and compression](Guide.md#mix-and-export) | — | Try compressing the vocal before the channel EQ. |

## Export

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Show export options](Guide.md#choose-an-output) | — | Choose a file format, the song or a range and whether to keep decay. |
| [Export a WAV master](Guide.md#choose-an-output) | — | Make a dithered 24-bit stereo WAV after checking headroom. |
| [Export a FLAC master](Guide.md#choose-an-output) | — | Make a losslessly compressed copy of the 24-bit master. |
| [Export a float master](Guide.md#choose-an-output) | — | Keep floating-point samples for later mastering. |
| [Export aligned stems](Guide.md#choose-an-output) | — | Print the final mixer inputs with a single shared wet return. |
| [Export tracks before buses](Guide.md#choose-an-output) | — | Export individual tracks before bus processing for a remix. |
| [Export blocks and groups](Guide.md#send-one-take-or-a-group) | — | Keep a verse group together as one reusable audio file. |
| [Export constituent blocks](Guide.md#send-one-take-or-a-group) | — | Render the separate placements inside a group with timing metadata. |
| [Export MIDI notes](Guide.md#choose-an-output) | — | Keep editable note timing and tempo for another instrument. |

## Window

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Arrange panel](Guide.md#use-the-menu-bar-and-panels) | — | Open the song timeline with its current selection. |
| [Create panel](Guide.md#use-the-menu-bar-and-panels) | — | Reopen the active pattern or waveform editor. |
| [Mixer panel](Guide.md#use-the-menu-bar-and-panels) | — | Reopen the current fader or routing view. |
| [Export panel](Guide.md#use-the-menu-bar-and-panels) | — | Return to the current delivery settings. |
| [Open as Panel](Guide.md#use-the-menu-bar-and-panels) | — | Choose this in the relevant tool menu to open its panel in the workspace. |

| [Float active panel](Guide.md#use-the-menu-bar-and-panels) | — | Move the current panel into its own window. Use the project tab to bring it back to the front. |
| [Save layout…](Guide.md#use-the-menu-bar-and-panels) | — | Save your panel positions as a .tnlayout file, independently of the song. |
| [Open layout…](Guide.md#use-the-menu-bar-and-panels) | — | Restore the mixer and editor. A panel with no matching display returns to the tabs. |
| [Reset layout](Guide.md#use-the-menu-bar-and-panels) | — | Bring all tools back to the main window and show Arrange. |
| [Dock panel](Guide.md#use-the-menu-bar-and-panels) | — | Drag the header back to the tabs or choose Dock panel. |
| [Move to display](Guide.md#use-the-menu-bar-and-panels) | — | Right-click a tab and choose a display from left to right. |

## Help

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Feature guide](Guide.md#use-the-menu-bar-and-panels) | `F1` | Read these tasks offline. Select a feature to open the matching guide topic. |
| [Keyboard shortcuts](Guide.md#shortcuts) | — | Look up shortcuts while the audio device stays idle. |

## Recording and takes

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Record a line / Record](Guide.md#record-a-dry-vocal) | — | Prepare the first vocal from a blank arrangement. |
| [Check devices / Refresh / Use devices](Guide.md#choose-a-microphone-and-headphones) | — | Confirm inputs and outputs after reconnecting an interface. |
| [Mono mix / One input / Stereo pair](Guide.md#choose-a-microphone-and-headphones) | — | Select one port for a microphone or a pair for two independent sources. |
| [Start recording / Stop + keep](Guide.md#record-a-dry-vocal) | — | Keep a dry performance for tuning, arranging or later extraction. |
| [Discard take / Save take as WAV](Guide.md#record-a-dry-vocal) | — | Decide explicitly whether to discard or rescue a take that cannot enter the song. |
| [Check timing / Start timing test](Guide.md#measure-delay-through-a-cable) | — | Review expected devices before using a physical loopback cable. |
| [Input delay / Use measured / Reset delay](Guide.md#put-a-take-back-on-time) | — | Preview measured timing and keep or remove the correction. |
| [Place take / Start frame](Guide.md#put-a-take-back-on-time) | — | Restore a recorded cue and adjust it by one project frame. |
| [Punch in / Use Arrange range / Four clicks](Guide.md#sing-a-line-again-or-loop-a-passage) | — | Record the selected line with a counted lead-in. |
| [+ Add take / Use range / Hear comp](Guide.md#keep-the-best-parts-of-different-takes) | — | Compare the same phrase across two passes. |
| [Hard cut / Create track](Guide.md#keep-the-best-parts-of-different-takes) | — | Keep a sharp consonant when making the comp track. |
| [Keep draft / Resume / Update draft / Keep both](Guide.md#keep-vocal-choices-for-another-day) | — | Try two alternate choices and keep both for later. |

## Instruments and rhythm

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Picked Bass](Guide.md#shape-an-instrumental-part) | Try melody | Join two different pitches for a short slide. |
| [Bright Upright](Guide.md#shape-an-instrumental-part) | Try melody | Compare a light chord with a hard strike. |
| [Performance > String contact](Guide.md#edit-a-performance) | Right-click a Picked Bass clip or note | Soften a fret change and hear the windings under the finger. |
| [Performance > Drum body](Guide.md#edit-a-performance) | Right-click a supported drum name, hit or clip | Give one backbeat a deeper shell sound. |
| [Performance > Octave ring](Guide.md#edit-a-performance) | Right-click a Bright Upright clip or note | Let the last chord ring a little longer. |
| [Brass Saw](Guide.md#shape-an-instrumental-part) | Create > Lead | Hold a low note, then play it softly for a darker attack. |
| [Drift Lead](Guide.md#shape-an-instrumental-part) | Create > Lead | Touch two solo notes and raise the velocity of the second. |
| [Air Lead](Guide.md#shape-an-instrumental-part) | Try melody | Touch two solo notes to hear a glide. |
| [Unison Saw](Guide.md#shape-an-instrumental-part) | Try melody | Hold a low note and vary its brightness with velocity. |
| [Air Clap](Guide.md#shape-an-instrumental-part) | Try melody | Add a soft stereo tail to a hit. |
| [Paired Strings](Guide.md#shape-an-instrumental-part) | — | Try two strings under one pick, then add a slow chorus on that channel. |
| [Hear demo / Try melody / Apply sound](Guide.md#shape-an-instrumental-part) | — | Compare a plucked part with Hammer Piano before applying it. |
| [Extract notes / Restore sung timing](Guide.md#turn-a-melody-into-notes) | — | Try correction on a hum, then compare its original timing. |
| [Try harmony](Guide.md#turn-a-melody-into-notes) | — | Choose an interval and audition a response before keeping it. |
| [Length / Velocity / Snap](Guide.md#draw-or-correct-a-pattern) | — | Put a longer, quieter note just behind the beat. |
| [Strum](Guide.md#play-single-note-recordings-as-an-instrument) | — | Play a chord from high to low with a negative millisecond value. |
| [Performance / Note touch](Guide.md#edit-a-performance) | Right-click a clip or note | Soften one linked clip or change a note in every repeat. |
| [Drum / Hit](Guide.md#edit-a-performance) | Right-click a drum name or hit | Tune the whole kick row, then accent the last hit. |
| [Tuning / Tone / Attack / Damping](Guide.md#edit-a-performance) | — | Darken a strum and shorten its ring. |
| [Set here / Inherit / Reset all](Guide.md#edit-a-performance) | — | Hold one value at zero and let the other fields follow the pattern. |
| [Hear original / Hear changes / Apply / Cancel](Guide.md#edit-a-performance) | `Esc` cancels | Compare a change before you keep it. |
| [New hits / Late / Apply to beat](Guide.md#draw-a-beat-and-vary-the-ending) | — | Give the hats a slight delay without moving the kick. |
| [+ Bar / Repeat bar / Trim last](Guide.md#draw-a-beat-and-vary-the-ending) | — | Make a final variation of a repeated drum pattern. |
| [Drum sounds / Use Punch Kick / Use Wire Snare / Use Air Clap / Use Pedal Hat](Guide.md#change-the-sound-of-a-drum) | Ctrl+Z to undo | Replace a drum without redrawing its hits. |
| [Use Stage Kick / Use Live Snare](Guide.md#change-the-sound-of-a-drum) | Ctrl+Z to undo | Give a beat a deeper kick and a ringing snare. |
| [Use Loose Hat / Use Rim Click](Guide.md#change-the-sound-of-a-drum) | Ctrl+Z to undo | Open a hat with velocity, then play a short wooden response. |
| [Beat grid / Back to tracks](Guide.md#draw-a-beat-and-vary-the-ending) | — | Switch from steps to the individual drum placements. |

## Waveform and channels

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Samples / To range / To trim](Guide.md#inspect-a-sample) | — | Inspect the exact source frame at a suspect edit. |
| [Remove DC offset / Reverse / Normalize](Guide.md#fix-one-part-of-a-recording) | — | Center a recording and compare a normalized copy. |
| [Use as noise sample / Reduced / Removed](Guide.md#reduce-steady-room-noise) | — | Listen for musical content accidentally removed with steady noise. |
| [Find click / Next click / Hear repair](Guide.md#take-a-click-out-of-a-recording) | — | Listen to a potential correction without applying it. |
| [Heal left / Heal right / Heal stereo](Guide.md#take-a-click-out-of-a-recording) | — | Repair only the damaged input or both together. |
| [Gain curve / Previous point / Next point](Guide.md#shape-a-phrase) | — | Change the level of a short phrase and review the surrounding points. |
| [Edit range / Silence / Set gain / Clear gain](Guide.md#silence-a-noise-on-one-side) | — | Remove a noise on one side without touching the other input. |
| [Fade in / Fade out](Guide.md#silence-a-noise-on-one-side) | — | Ease a correction into the surrounding waveform. |
| [Channel mix / Direct / Crossfeed / Width](Guide.md#route-left-and-right) | — | Blend some left input into the right output and check mono compatibility. |
| [Swap L/R / Split L/R / Join stereo](Guide.md#route-left-and-right) | — | Separate two microphones and recombine a compatible stereo pair. |
| [Extract L / Extract R / Make mono](Guide.md#route-left-and-right) | — | Keep a single input or explicitly downmix the pair. |
| [Correct a note / Pitch / Move / Earlier / Later](Guide.md#correct-one-recorded-note-or-move-a-phrase) | — | Drag over a late phrase including quiet edges and move it earlier by 20 ms. |
| [Hear dry / Hear change / Apply / Next edit / Reset range](Guide.md#correct-one-recorded-note-or-move-a-phrase) | — | Compare a correction before applying it, then recall or remove just that edit. |
| [Time & pitch / Fit to beats / Hear change](Guide.md#change-pitch-or-fit-a-phrase-to-the-beat) | — | Compare the original and stretched versions of a four-beat phrase. |

## Arrangement and performance

| Control | Shortcut | Try this |
| --- | --- | --- |
| [Blocks / Place / Group / Song](Guide.md#arrange-and-reuse) | — | Open a reusable group and return to the song using the breadcrumb. |
| [Replace with selected block / Remove](Guide.md#arrange-and-reuse) | — | Replace one placement or remove it without deleting the underlying take. |
| [Clear tempo](Guide.md#arrange-and-reuse) | — | Remove an extra tempo point at the cursor. |
| [Ranges / Save range / Recall / Update](Guide.md#rehearse-and-reuse) | — | Name the chorus rehearsal section and recall it after reopening. |
| [Automation / Automate / + Point / Bypass](Guide.md#make-room-for-the-lead) | — | Add a level point and compare the part with its automation bypassed. |
| [Pan / Delay send curve](Guide.md#put-a-delay-on-one-word) | — | Open the existing automation lane from the channel strip. |

## Mix and delivery

| Control | Shortcut | Try this |
| --- | --- | --- |
| [M / S / Ø](Guide.md#mix-and-export) | — | Mute, solo or invert the polarity of one channel. |
| [Details / Bypass EQ / Compress first](Guide.md#mix-and-export) | — | Compare the level and tone before and after channel processing. |
| [Routing / + Bus / Move here / To master](Guide.md#mix-voices-with-one-fader) | — | Move a voice into a bus or send it directly to the master. |
| [Effects / Delay send / Reverb send / Return](Guide.md#add-space-without-doubling-the-dry-sound) | — | Balance individual sends and the combined wet return. |
| [Free time / Dotted 1/8 / Feedback / Delay wet](Guide.md#add-space-without-doubling-the-dry-sound) | — | Set an echo in milliseconds or make it follow tempo changes. |
| [Pre-delay / Decay / Damping / Reverb wet](Guide.md#add-space-without-doubling-the-dry-sound) | — | Keep attacks clear and darken the reflections. |
| [Parallel / Delay into reverb / Reverb into delay](Guide.md#add-space-without-doubling-the-dry-sound) | — | Compare independent effects with an ordered chain. |
| [Check output / Mute / Mono / Reset level](Guide.md#set-the-headphone-level) | — | Check what you hear without changing exported audio. |
| [Selected clips / Use selected bounds / Hear clip](Guide.md#send-one-take-or-a-group) | — | Check just the chosen material before exporting reusable parts. |
| [Time range / Whole song / Include note and effect tails](Guide.md#send-a-section-of-the-mix) | — | Compare a hard ending with a longer fade or echo. |
| [Check master / Go to peak / First clip](Guide.md#check-the-master) | — | Inspect loudness and true peak and locate the loudest sample. |
| [Drum sounds on MIDI channel 10](Guide.md#choose-an-output) | — | Export percussion on kit keys for another sequencer. |
| [Choose destination / Choose parent folder](Guide.md#choose-an-output) | — | Write one master file or a new folder of separate exports. |
