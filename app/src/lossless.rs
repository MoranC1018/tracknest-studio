//! Native 24-bit FLAC master. Only the header and one frame are retained.
//! The file worker does a full independent decode before atomic publication.
use super::*;
use flacenc::{
    bitsink::ByteSink,
    component::{BitRepr, Stream},
    config::Encoder,
    error::Verify,
    source::{Context, Fill, FrameBuf},
};
use std::io::Seek;
use symphonia::core::{
    codecs::{DecoderOptions, CODEC_TYPE_FLAC},
    errors::Error,
    io::MediaSourceStream,
    probe::Hint,
};

const BLOCK: usize = 4096;

pub(super) fn render(mut r: Renderer, file: File, cancel: &AtomicBool) -> Result<Report> {
    let mut report = Report {
        frames: r.end - r.cursor,
        files: 1,
        peak: 0.,
    };
    if report.frames == 0 || report.frames >= 1 << 36 {
        return Err("The arrangement is empty or exceeds the FLAC sample count.".into());
    }
    let mut options = Encoder::default();
    options.block_size = BLOCK;
    options.multithread = false;
    let config = options
        .into_verified()
        .map_err(|_| "Invalid FLAC encoder configuration")?;
    let mut header = Stream::new(RATE as usize, 2, 24).map_err(err)?;
    let mut input = (
        FrameBuf::with_size(2, BLOCK).map_err(err)?,
        Context::new(24, 2),
    );
    let mut bytes = ByteSink::new();
    let mut dst = BufWriter::new(file);
    let header_size = header.count_bits() / 8;
    dst.write_all(&vec![0; header_size]).map_err(err)?;
    let mut dither = Dither::at(r.cursor);
    let mut pcm = Vec::with_capacity(BLOCK * 2);
    let mut number = 0;
    while r.cursor < r.end {
        check(cancel)?;
        pcm.clear();
        for _ in 0..(r.end - r.cursor).min(BLOCK as u64) {
            let sample = r.next_frame()?;
            report.observe(sample)?;
            pcm.extend(dither.convert(sample)?);
        }
        input.fill_interleaved(&pcm).map_err(err)?;
        let frame =
            flacenc::encode_fixed_size_frame(&config, &input.0, number, header.stream_info())
                .map_err(err)?;
        header.stream_info_mut().update_frame_info(&frame);
        bytes.clear();
        frame.write(&mut bytes).map_err(err)?;
        dst.write_all(bytes.as_slice()).map_err(err)?;
        number += 1;
    }
    // RFC 9639 excludes a short final frame from fixed STREAMINFO block sizes.
    let info = header.stream_info_mut();
    info.set_block_sizes(BLOCK, BLOCK).map_err(err)?;
    info.set_md5_digest(&input.1.md5_digest());
    if info.total_samples() as u64 != report.frames {
        return Err("FLAC encoder returned an unexpected length".into());
    }
    bytes.clear();
    header.write(&mut bytes).map_err(err)?;
    if bytes.as_slice().len() != header_size {
        return Err("FLAC metadata length changed".into());
    }
    dst.rewind().map_err(err)?;
    dst.write_all(bytes.as_slice()).map_err(err)?;
    dst.flush().map_err(err)?;
    check(cancel)?;
    Ok(report)
}

pub(super) fn verify(path: &Path, frames: u64, cancel: &AtomicBool) -> Result<()> {
    check(cancel)?;
    let stream =
        MediaSourceStream::new(Box::new(File::open(path).map_err(err)?), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let mut format = symphonia::default::get_probe()
        .format(&hint, stream, &Default::default(), &Default::default())
        .map_err(err)?
        .format;
    let track = format.default_track().ok_or("Missing FLAC track")?;
    let params = &track.codec_params;
    if params.codec != CODEC_TYPE_FLAC
        || params.bits_per_sample != Some(24)
        || params.sample_rate != Some(RATE)
        || params.n_frames != Some(frames)
        || params.channels.is_none_or(|x| x.count() != 2)
    {
        return Err("FLAC header verification failed".into());
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(params, &DecoderOptions { verify: true })
        .map_err(err)?;
    let mut decoded = 0;
    loop {
        check(cancel)?;
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(err(e)),
        };
        let block = decoder.decode(&packet).map_err(err)?;
        if block.spec().rate != RATE || block.spec().channels.count() != 2 {
            return Err("FLAC stream format changed during verification".into());
        }
        decoded += block.frames() as u64;
    }
    if decoded != frames || decoder.finalize().verify_ok != Some(true) {
        return Err(
            "FLAC sample checksum or length verification failed. The destination is unchanged."
                .into(),
        );
    }
    check(cancel)
}
