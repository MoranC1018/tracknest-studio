# Tracknest Studio instrument bank

The 38 original synthesizer presets have stable string IDs. Use `PRESETS` for the picker, `preset(id)` for lookup and `audition(family)` for a short original audition phrase. The program builds a voice at each note onset on the rendering worker. Velocity sets the attack level. Ten instruments also vary harmonic energy with velocity and use independently decaying modes with repeatable, seeded attacks. Punch Kick and Wire Snare model the changing tension of a struck head, while Pedal Hat uses pairs of inharmonic metal modes. Each has independently filtered contact and air noise. All models are synthesized without audio assets. Call `release` at note-off and discard finished voices.

Run `cargo test --locked --offline` in this directory. `cargo run --release --locked --offline --example auditions -- auditions` renders the audition set in a fresh output folder. See the third-party disclosure for provenance.
