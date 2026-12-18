//! Decoder priming and presentation length for common single-stream audio.
//! Parse only timing fields. All box sizes are checked against their parent.
use crate::project::{err, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

#[derive(Default)]
pub(super) struct Trim {
    pub start: u64,
    pub end: Option<u64>,
}

fn bytes<const N: usize>(file: &mut File, area: &Range<u64>, offset: u64) -> Result<[u8; N]> {
    if area.end - area.start < offset + N as u64 {
        return Err("Truncated audio timing data".into());
    }
    file.seek(SeekFrom::Start(area.start + offset))
        .map_err(err)?;
    let mut data = [0; N];
    file.read_exact(&mut data).map_err(err)?;
    Ok(data)
}
fn find(
    file: &mut File,
    mut area: Range<u64>,
    kind: &[u8; 4],
    mut index: usize,
) -> Result<Option<Range<u64>>> {
    for _ in 0..16384 {
        if area.start == area.end {
            return Ok(None);
        }
        let head = bytes::<8>(file, &area, 0)?;
        let n = u32::from_be_bytes(head[..4].try_into().unwrap());
        let (length, header) = match n {
            0 => (area.end - area.start, 8),
            1 => (u64::from_be_bytes(bytes(file, &area, 8)?), 16),
            _ => (u64::from(n), 8),
        };
        if length < header || length > area.end - area.start {
            return Err("Invalid M4A timing box length".into());
        }
        if &head[4..] == kind {
            if index == 0 {
                return Ok(Some(area.start + header..area.start + length));
            }
            index -= 1;
        }
        area.start += length;
    }
    Err("Too many M4A metadata entries".into())
}
fn clock(file: &mut File, area: &Range<u64>) -> Result<u64> {
    let offset = match bytes::<1>(file, area, 0)?[0] {
        0 => 12,
        1 => 20,
        _ => return Err("Unknown M4A clock".into()),
    };
    let n = u32::from_be_bytes(bytes(file, area, offset)?);
    if n == 0 {
        return Err("Invalid M4A timing scale".into());
    }
    Ok(n.into())
}
fn scale(value: u64, rate: u32, base: u64) -> Result<u64> {
    let scaled = (u128::from(value) * u128::from(rate) + u128::from(base / 2)) / u128::from(base);
    u64::try_from(scaled).map_err(err)
}

pub(super) fn m4a(
    file: &mut File,
    index: usize,
    rate: u32,
    sample_span: Option<u64>,
    timebase: u64,
) -> Result<Trim> {
    let size = file.metadata().map_err(err)?.len();
    let movie = find(file, 0..size, b"moov", 0)?.ok_or("Missing M4A movie header")?;
    let track = find(file, movie.clone(), b"trak", index)?.ok_or("Missing M4A audio track")?;
    let Some(duration) = sample_span.filter(|n| *n > 0 && *n < u64::MAX) else {
        return Ok(Trim::default());
    };
    if timebase == 0 {
        return Err("Empty media clock".into());
    }
    let mut trim = Trim {
        start: 0,
        end: Some(scale(duration, rate, timebase)?),
    };
    let Some(edits) = find(file, track, b"edts", 0)? else {
        return Ok(trim);
    };
    let Some(list) = find(file, edits, b"elst", 0)? else {
        return Ok(trim);
    };
    let count = u32::from_be_bytes(bytes(file, &list, 4)?);
    if count == 0 {
        return Ok(trim);
    }
    if count != 1 {
        return Err(
            "This M4A contains multiple playback edits. Consolidate it to WAV first.".into(),
        );
    }
    let (duration, media_time, rate_at) = match bytes::<1>(file, &list, 0)?[0] {
        0 => (
            u64::from(u32::from_be_bytes(bytes(file, &list, 8)?)),
            i64::from(i32::from_be_bytes(bytes(file, &list, 12)?)),
            16,
        ),
        1 => (
            u64::from_be_bytes(bytes(file, &list, 8)?),
            i64::from_be_bytes(bytes(file, &list, 16)?),
            24,
        ),
        _ => return Err("Unknown M4A edit list".into()),
    };
    if media_time < 0 || u32::from_be_bytes(bytes(file, &list, rate_at)?) != 0x0001_0000 {
        return Err("Unsupported M4A playback edit. Consolidate it to WAV first.".into());
    }
    trim.start = scale(media_time as u64, rate, timebase)?;
    let header = find(file, movie, b"mvhd", 0)?.ok_or("Missing M4A time scale")?;
    let movie_clock = clock(file, &header)?;
    let length = scale(duration, rate, movie_clock)?;
    let edit_end = trim
        .start
        .checked_add(length)
        .ok_or("Invalid M4A edit length")?;
    if trim
        .end
        .is_some_and(|end| end.saturating_sub(edit_end) > u64::from(rate).div_ceil(movie_clock))
    {
        trim.end = Some(edit_end);
    }
    Ok(trim)
}

/// A short Vorbis stream can fit its entire audio in one page. The last
/// granule then supplies a more precise endpoint than decoded packet sizes.
pub(super) fn vorbis(file: &mut File) -> Result<Trim> {
    let size = file.metadata().map_err(err)?.len();
    let n = size.min(65307);
    file.seek(SeekFrom::Start(size - n)).map_err(err)?;
    let mut tail = vec![0; n as usize];
    file.read_exact(&mut tail).map_err(err)?;
    for pos in (0..tail.len().saturating_sub(26)).rev() {
        let h = &tail[pos..];
        if &h[..5] != b"OggS\0" || h[5] & 4 == 0 {
            continue;
        }
        let table = 27 + usize::from(h[26]);
        if table > h.len()
            || table + h[27..table].iter().map(|x| usize::from(*x)).sum::<usize>() != h.len()
        {
            continue;
        }
        let end = u64::from_le_bytes(h[6..14].try_into().unwrap());
        if end == 0 || end == u64::MAX {
            break;
        }
        return Ok(Trim {
            start: 0,
            end: Some(end),
        });
    }
    Err("No complete final Ogg page was found.".into())
}
