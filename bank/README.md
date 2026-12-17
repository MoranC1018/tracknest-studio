# Tracknest Studio instrument bank

The 35 original synthesizer presets have stable string IDs. Use `PRESETS` for the picker, `preset(id)` for lookup and `audition(family)` for a short original audition phrase. The program builds a voice at each note onset on the rendering worker. Velocity sets the attack level. Seven of the instruments also vary harmonic energy with velocity and use independently decaying modes with repeatable, seeded attacks. All models are synthesized without audio assets. Call `release` at note-off and discard finished voices.

Run `cargo test --locked --offline` in this directory. `cargo run --release --locked --offline --example auditions -- auditions` renders the audition set in a fresh output folder. See the third-party disclosure for provenance.
