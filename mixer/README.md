# Tracknest Studio mixer DSP

The mixer operates on stereo frames. Each strip applies polarity, three-band EQ, linked compression, smoothed level and pan or balance. The wet-only processors include a variable stereo echo and an eight-line diffuse room with independent pre-delay, decay and high-frequency absorption. The host supplies the echo tap in sample frames, so it can follow the song tempo map. Combine direct channels and the return exactly once, then apply master trim.

Chorus is an optional stereo insert. Each side reads its own tape at 10 ms with an opposite excursion of up to 5 ms. Speed ranges from 0.01 to 2 Hz. Set the wet fraction to zero for dry or to one to hear the moving taps alone. A 25 ms ramp smooths live changes. The host can skip silent intervals with `advance_silent` and check `ringing` before suspending a strip.

The host owns device streams, commands and routing. Channel meters provide sample peak, interval RMS and a clipping indicator. The master uses the same kernel offline and for monitoring. Run `cargo test --locked --offline` here for the DSP checks.
