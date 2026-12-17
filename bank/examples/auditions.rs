use looproom_instruments::{audition, Voice, PRESETS};
use std::io::{BufWriter, Write};
fn main() -> std::io::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "auditions".into());
    std::fs::create_dir_all(&dir)?;
    let rate = 48000u32;
    let length = rate * 3;
    let beat = 0.5;
    for p in &PRESETS {
        let mut mix = vec![0.0f32; length as usize];
        for (i, &(start, len, note)) in audition(p.family).iter().enumerate() {
            let from = (start * beat * rate as f32).round() as usize;
            let hold = (len * beat * rate as f32).round() as usize;
            let mut voice =
                Voice::new(p, note, 0.65, rate, 2713 + i as u32 * 971).expect("fixed fixture");
            for (j, out) in mix[from..].iter_mut().enumerate() {
                if j == hold {
                    voice.release();
                }
                if voice.finished() {
                    break;
                }
                *out += voice.next_sample() * 0.46;
            }
        }
        let mut f = BufWriter::new(std::fs::File::create(dir.join(format!("{}.wav", p.id)))?);
        f.write_all(b"RIFF")?;
        f.write_all(&(36 + length * 2).to_le_bytes())?;
        f.write_all(b"WAVEfmt ")?;
        f.write_all(&[16, 0, 0, 0, 1, 0, 1, 0])?;
        f.write_all(&rate.to_le_bytes())?;
        f.write_all(&(rate * 2).to_le_bytes())?;
        f.write_all(&[2, 0, 16, 0])?;
        f.write_all(b"data")?;
        f.write_all(&(length * 2).to_le_bytes())?;
        for s in mix {
            let pcm = (s.clamp(-1., 1.) * i16::MAX as f32).round() as i16;
            f.write_all(&pcm.to_le_bytes())?;
        }
        f.flush()?;
    }
    Ok(())
}
