# Tracknest Studio mixer DSP

The mixer operates on stereo frames. Each strip applies polarity, three-band EQ, linked compression, smoothed level and pan or balance. The wet-only processors include a variable stereo echo and an eight-line diffuse room with independent pre-delay, decay and high-frequency absorption. The host supplies the echo tap in sample frames, so it can follow the song tempo map. Combine direct channels and the return exactly once, then apply master trim.

The host owns device streams, commands and routing. Channel meters provide sample peak, interval RMS and a clipping indicator. The master uses the same kernel offline and for monitoring. Run `cargo test --locked --offline` here for the DSP checks.
