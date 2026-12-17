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
| Dockable Windows workspaces | Missing | [Native entry point](../app/src/main.rs). Check independent Arrange, Create and Mixer windows, shared song and transport, focus, undo, closing, persistence and reset. Test monitor removal. Test three real displays separately. |
| Version and recovery safety | Incomplete | [Storage](../app/tests/storage.rs), [format migration](../app/tests/compatibility.rs) and [Cancel](../app/src/compatibility_tests.rs). Verify historical examples against saved copies. Repeat the file picker and refusal check in Windows. |
| Delivery | Present | [Masters, stems and separate blocks](../app/tests/production.rs), [time selections](../app/src/excerpt_gate.rs). Inspect WAV and FLAC samples, aligned stems, tails, cancellation and clipping. |
| Feature wiki and help | Present | [Feature index](Features.md), [Guide](Guide.md), [workflows](Workflows.md), [links](../packaging/check_help.py), [command coverage](../app/src/find.rs) and [offline reader](../app/src/menu_tests.rs). Test the labels, guidance and real user tasks in the same change. |
| Development reviews | Incomplete | [Windows workflow](../.github/workflows/checkpoint.yml), [gate regressions](../packaging/test_checkpoint.py) and [packaging](../packaging/bundle.py). Record separate exact-head push and pull request results for every proposed revision. |
| First-use and listening | Incomplete | Use [the hands-on procedure](Validation.md). Build an editable vocal-led arrangement and a contrasting beat-led song. Compare equal-loudness backing and full mix, document remaining audible differences and get listener review. Keep private music and results outside this repository. |

## Candidate record

Record the source revision, executable hash, native and automated checks, observed failures and tests still needing a participant. Mark only a tested row Verified and state its limits. Run the [source checkpoint](Development.md) before sharing code. Release approval is separate.
