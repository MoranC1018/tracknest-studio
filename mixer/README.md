# Tracknest Studio mixer DSP

The mixer operates on stereo frames. Each strip applies polarity, three-band EQ, linked compression, smoothed level and pan or balance. Post-fader sends feed a single wet-only delay return. Combine direct channels and the return exactly once, then apply master trim.

The host owns device streams, commands and routing. Channel meters provide sample peak, interval RMS and a clipping indicator. The master uses the same kernel offline and for monitoring. Run `cargo test --locked --offline` here for the DSP checks.
