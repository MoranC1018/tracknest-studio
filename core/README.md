# Tracknest Studio analysis core

The safe Rust core analyzes one voiced melody at a time without external libraries. It estimates note pitch, timing and confidence, supports grid snapping and ranks diatonic chord options for explicit audition. Recordings stay separate from note estimates in the desktop app. Harmony selection belongs to the artist.

Run `cargo test --offline --locked` from this directory. The optional `measure` example reports transcription timing for its synthetic inputs.
