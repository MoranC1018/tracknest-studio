# Tracknest Studio

Tracknest is a native Windows music editor. Start with a blank arrangement. Sing one line at a time, keep the recorded vocal, or turn the line into editable notes and choose its sound. Combine the parts on a timeline and export locally. No sign-in is required.

**Windows x64 development source · 0.2.0-rc27**

This branch contains source code for testing. Build locally using the [instructions below](#rebuild-from-source). Back up important work. Microphone timing, audible playback and interactive Windows behavior still require hands-on checks. Open **Help > Feature guide** (F1) in the app or browse the [feature wiki](docs/Features.md) by control name. See the [guide](docs/Guide.md), [workflow coverage](docs/Workflows.md), [validation checklist](docs/Validation.md), [development notes](docs/Development.md) and [third-party notices](docs/Third-party.md).

[Build a searchable preview](site/README.md) from the same Markdown used by the app. The [public website](https://moranc1018.github.io/tracknest-studio/) identifies its own source revision.

## Start a song

1. Start the locally built **Tracknest.exe**.
2. Choose **Record a line**, **Draw a pattern**, **Draw a beat** or **Import audio** on the blank timeline. Recording begins only with **Start recording**. Put headphones on first. Use **Check devices** for the Windows defaults or **Choose devices** to select a specific microphone and output.
3. Choose **Arrange**. Drag a block onto a lane. Double-click it to edit its content. Use **File** to name the session and **Save** to create a portable `.nest` project.
4. Balance channels in **Mixer**. In **Export**, use **Check master** to review loudness and peaks. Choose a stereo master, aligned stems, reusable blocks or a MIDI file.

When you build a Windows package locally, it includes **Features.md**, **Guide.md**, **Workflows.md**, **Validation.md**, **Build.json**, **Third-party.md** and the full dependency notices in **Licenses.txt**. Open **Examples/Ode to Joy.nest** explicitly for a short synthetic rehearsal. **Examples/Two verses.nest** demonstrates separate editable arrangements. **Examples/Lantern Steps.nest** takes one original line through three contrasting sections. Double-click **Wide return**, then **Lift** to see the nested parts. Use Save As on a copy when experimenting.

To repair a stereo loop, open **Examples/Channel repair.nest** or drop a stereo WAV in **Create**. Use **Edit range** to affect one input or both, then **Channel mix** for the two output rows. **Split L/R**, **Extract L**, **Extract R** and **Make mono** each keep the original. Try **Examples/Phrase balance.nest** for sample inspection and independent left and right gain curves. Click a peak in **Create** to zoom to a single source sample. Use **Gain curve** to shape the phrase. Projects with gain points require a version 4 reader or newer.

Open **Examples/Restored phrase.nest** for a stereo take with a reversed left passage, a DC correction and shared peak normalization. In **Create → Repair**, compare **Hear before** and **Hear after**. These repairs require version 5, first supported in RC9. Run this executable directly if an earlier installation owns the .nest extension.

To lower a backing part between vocal lines, select a track in **Arrange** and press **A**. Try **Examples/Tidal Lines.nest**. Use **Bypass** to compare the level change as the rhythm enters. Track volume lanes require version 6, first supported in RC10.

To keep two signals separate, confirm the devices and choose **Stereo pair**, then choose different inputs for left and right. Try **Examples/Two inputs.nest** without a microphone. Double-click **Take 01**, type **7.5** in **Input delay** and choose **Place take**. Check **Start frame** in Arrange. The expected value is **119640**. **Examples/Placed pair.nest** adds a left-only repair. Saving a recorded start before placement requires version 7, introduced in RC11.

To combine two performances, open **Examples/Two performances.nest**. Select the first audio clip, Shift-click the second, then choose **Comp takes**. Drag across the second lane where you prefer that take. Compare **Hear main** and **Hear comp**, choose a fade and select **Create track**. **Examples/Morning Signal.nest** shows the editable result.

Before committing, **Keep draft** lets you name your choices. Save the song. When you reopen it, choose **Comp drafts** in **Arrange**. Try **Examples/Morning Signal drafts.nest** to compare one hard cut with two blended phrases. A retained draft needs project version 13 and RC26 or newer. Use **Save As** to keep a copy for an earlier build.

To sing another version of a line, select a vocal in **Arrange** and choose **Punch in**. Drag across the waveform and choose the number of passes. **Hear guide** previews the backing with the microphone off. New passes start muted and selected alongside the original. Open **Examples/Morning Signal passes.nest** to try choosing an alternative without recording. **Examples/Morning Signal punch.nest** uses the middle of Pass 02.

To send a take, select it in **Arrange**, then choose **Export → Blocks and groups → Selected clips**. A muted take stays silent unless you choose **Unmute for these files only**. To send a section of the mix, choose a stereo master or aligned stems and select **Time range**. Use the selected clips as boundaries or type exact times.

To change the key or fit a recorded phrase to the tempo, double-click the clip and choose **Time & pitch**. Compare the original and changed sound before applying. **Examples/Answering Lines.nest** has two linked phrases and a shorter independent harmony.

Try **Examples/Quiet Interval.nest** to fix a click. Open **Original with clicks** from Blocks and choose **Repair → Find click**. Compare **Hear current** with **Hear repair** before you choose **Heal right**. **Next click** continues the search on both inputs. The muted original is independent of the two repaired phrases.

To reduce steady hiss or hum, open **Examples/Room Light.nest** and double-click **Untouched room take**. In **Noise**, sample the first 0.300 seconds on the right input. Select a longer phrase and compare **Original**, **Reduced** and **Removed**. If you hear the melody in **Removed**, lower **Depth** before applying.

Try **Examples/Ribbon Choir.nest** in **Mixer → Routing**. The two recorded parts share **Voices**. That bus joins the piano in **Ensemble**. Move one fader to balance them against the drums. For a new song, choose **+ Bus** and add the channels you want to control together. **Aligned stems** includes the combined sound. **Tracks before buses** keeps each track separate for remixing.

Press **Ctrl+K** or choose **Find**. Try `record a vocal`, `fix clicks`, `tempo` or `export stems`. Use Up and Down to choose a result and Enter to open it. Try **Examples/Opening phrase.nest** to compare two linked repeats with an independent ending.

In **Examples/Side Street.nest**, select **Guide** and choose **Automation → Pan**. Switch to **Delay send** to see how three short phrases feed the echo. In **Mixer**, choose **Automate** on **Groove** to see the bass and drums rise together at bar three. These edits require RC20 or later.

Choose **Draw a beat** to put kicks, snares and other drums on a sixteen-step grid. Drag the beat onto a track. For an example, open **Examples/Switchback.nest**, double-click either **Pocket** bar and choose **Beat grid**. Edit a kick. Both bars should change and **Fill** should stay independent.

Try **Examples/Window Seat.nest**. The same recording plays twice. Select the first line. Drag its white ends to bring back a breath, or drag a gold triangle to fade it. The second line keeps its own timing. Press **Esc** during a drag to cancel or **Ctrl+Z** after release to undo.

To repeat a transition, drag across the **Arrange** ruler. Press Space to play it. Choose **Ranges** to name the passage, follow tempo changes in beats or keep a vocal fixed in time. **Use Arrange range** copies those exact positions into a punch or an export. Try **Examples/Window Seat rehearsal.nest**, then choose **Ranges** and **Recall**.

For an optional wired timing check, read **Guide.md** first. A compatible line input and output are required. You can skip the test and still record. **Examples/Between Lines.nest** shows the result of placing a generated phrase 30 ms earlier. The two markers stay in time as the song changes from 96 to 120 to 90 BPM.

Before you play, open **Monitor** at the bottom right. Start muted and turn the listening level down. **Mono** lets you check what survives when the two channels are combined. These controls belong to the current window. They do not change your dry take, master or exports.

## Audio and project formats

Import WAV, MP3, FLAC, AIFF, Ogg Vorbis or supported M4A directly. Import MIDI as blocks or open it as a complete session. Render the stereo master to 24-bit FLAC, 24-bit WAV or float WAV. Stems, blocks and MIDI are separate options. The guide lists limits and explains what each format preserves.

New projects use `.nest`. Tracknest verifies the contents because other applications also use this extension. Open older `.looproom` files and interim `.tracknest` files through **File → Open project or recovery**. Save the imported session under a new name. Registration for the current Windows user is optional. See the guide for the reversible procedure.

## Rebuild from source

Use 64-bit Windows, Rust stable with the MSVC target, Visual Studio C++ x64 tools and the Windows SDK including `rc.exe`. This build was checked with Rust 1.100.1. Start Developer PowerShell in the source root. The app, analysis core, synthesizer and mixer are independent Cargo packages with committed lockfiles. Run each command below from the root. The first dependency fetch requires network access if the cache is empty.

```powershell
cargo fetch --manifest-path app/Cargo.toml --locked --target x86_64-pc-windows-msvc
cargo test --manifest-path core/Cargo.toml --offline --locked
cargo test --manifest-path bank/Cargo.toml --offline --locked
cargo test --manifest-path mixer/Cargo.toml --offline --locked
cargo test --manifest-path app/Cargo.toml --offline --locked
cargo build --manifest-path app/Cargo.toml --release --offline --locked
```

With normal Cargo defaults the executable is `app\target\release\Tracknest.exe`. The optional `dev.ps1` helper sets project-local paths for a provisioned toolchain. It uses `.build\target` for output. It makes no persistent system settings changes.

For verification use a fresh directory in the project, for example `Tracknest.exe --verify Check01`. The verification command synthesizes its own input and opens no audio device. Use the included validation guide for the native open check and device-dependent tests.

The source tree includes `docs/Architecture.md`, the task and gap matrix in `docs/Workflows.md`, and packaging scripts. In a provisioned checkout, use PowerShell 7 from the root to run `./packaging/verify-windows.ps1` for both test profiles, lint, generated audio and the release build. Add `-Package` to assemble a new version, and `-Screenshots` for a front-end change. Each run records separate logs under `.build/proof`. Existing version folders are protected. The package generator requires a clean Git checkout, project-local paths, the tested build outputs and Python 3.11 or later. The full evidence gate also requires FFmpeg and FFprobe. No command here publishes a release or connects the app to a service.

The approved Tracknest Takeoff C master and the multi-resolution ICO live in `app/assets`. The normal build embeds the checked-in ICO for Windows. The header uses a separate coverage mask generated from the same SVG paths without the tile. To verify the conversion independently, use `python -B packaging/artwork.py` with Pillow 10.4.0 and fontTools 4.52.1. Use `--write-header` to regenerate only the header mask or `--write` to regenerate the Windows ICO. The Windows verification package includes **Icon.json** for the embedded resources and actual Windows Shell file icon bitmaps.

## Project stewardship

Tracknest Studio was conceived by Conor Power-Moran, who directs the product and maintains the project. Coding agents have written much of the implementation under his direction. Conor sets the workflow, decides what belongs in the app, and sets the standard a build has to meet before release.
