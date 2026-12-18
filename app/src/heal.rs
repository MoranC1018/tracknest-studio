//! A selected, very short dropout is estimated from the material on
//! either side. No sample in the damaged selection is used for the fit.
use super::*;

pub fn limit(rate: u32) -> u64 {
    u64::from(rate) * 3 / 1000
}
pub(super) fn check(a: &Asset, r: &Range<u64>) -> Result<()> {
    if r.end - r.start > limit(a.rate) {
        return Err(format!("For one click, select at most {} frames (3 ms). Zoom in to choose just the damaged samples.",limit(a.rate)));
    }
    let flank = u64::from(a.rate) / 1000;
    if r.start < flank || a.frames - r.end < flank {
        return Err("Leave at least 1 ms of recording on each side of the click.".into());
    }
    Ok(())
}

/// Least-squares prediction in both directions. G contains inner products
/// between time-shifted windows. Moving one place along a diagonal drops
/// one pair of samples and adds another, independent of the window length.
fn coefficients(a: &[f64], b: &[f64], rate: u32, cancel: &AtomicBool) -> Result<Vec<f64>> {
    let order = (rate as usize / 650)
        .clamp(16, 192)
        .min(a.len() / 3)
        .min(b.len() / 3);
    let n = order + 1;
    let mut g = vec![0f64; n * n];
    for flank in [a, b] {
        let size = flank.len() - order;
        for lag in 0..=order {
            let mut product = flank[..size]
                .iter()
                .zip(&flank[lag..])
                .map(|(x, y)| x * y)
                .sum::<f64>();
            for i in 0..=order - lag {
                let j = i + lag;
                // Each flank contributes forward and reversed examples.
                g[i * n + j] += product;
                g[(order - j) * n + order - i] += product;
                if j != order {
                    product += flank[size + i] * flank[size + j] - flank[i] * flank[j];
                }
            }
        }
    }
    // A small energy-relative ridge also makes constant or near-silent
    // contexts well defined. Factor the leading square as L times L^T.
    let eps = (g[0] * 1e-11).max(1e-24);
    let mut w = vec![0f64; order];
    for i in 0..order {
        if i % 16 == 0 {
            check_cancel(cancel)?;
        }
        for j in 0..=i {
            let mut value = g[j * n + i];
            for k in 0..j {
                value -= g[i * n + k] * g[j * n + k];
            }
            g[i * n + j] = if i == j {
                (value + eps).max(eps * 0.1).sqrt()
            } else {
                value / g[j * n + j]
            };
        }
        let t = (0..i).map(|k| w[k] * g[i * n + k]).sum::<f64>();
        w[i] = (g[i * n + order] - t) / g[i * n + i];
    }
    for i in (0..order).rev() {
        let t = (i + 1..order).map(|k| w[k] * g[k * n + i]).sum::<f64>();
        w[i] = (w[i] - t) / g[i * n + i];
    }
    Ok(w)
}

fn estimate(
    left: &[f64],
    right: &[f64],
    n: usize,
    rate: u32,
    cancel: &AtomicBool,
) -> Result<Vec<f32>> {
    let max = left.iter().chain(right).map(|v| v.abs()).fold(0., f64::max);
    if max == 0. {
        return Ok(vec![0.; n]);
    }
    let weights = coefficients(left, right, rate, cancel)?;
    let m = weights.len();
    let extend = |mut v: Vec<f64>| -> Result<Vec<f64>> {
        for i in 0..n {
            let x = v[i..].iter().zip(&weights).map(|(a, b)| a * b).sum::<f64>();
            if !x.is_finite() || x.abs() > 2. * max {
                return Err(
                    "The samples around this click are too different. Try a shorter selection."
                        .into(),
                );
            }
            v.push(x);
        }
        Ok(v)
    };
    let f = extend(left[left.len() - m..].to_vec())?;
    let b = extend(right[..m].iter().copied().rev().collect())?;
    let bound = (max * 1.2).min(max.max(1.));
    Ok((0..n)
        .map(|i| {
            let t = (i + 1) as f64 / (n + 1) as f64;
            let weight = t * t * (3. - 2. * t);
            ((1. - weight) * f[m + i] + weight * b[m + n - 1 - i]).clamp(-bound, bound) as f32
        })
        .collect())
}

impl Map {
    /// Use native one-sample biases so earlier reversals keep their source
    /// permutation and later gain, DC or reverse edits compose normally.
    fn correct(&self, region: &Range<u64>, total: u64, dirty: &[f64], new: &[f32]) -> Result<Self> {
        let mut next = self.pieces(0..region.start);
        for ((index, &old), &value) in region.clone().zip(dirty).zip(new) {
            let mut p = self.piece(index).section(index, index + 1);
            p.bias = (f64::from(p.bias) + f64::from(value) - old) as f32;
            next.push(p);
        }
        next.extend(self.pieces(region.end..total));
        Self::compact(next)
    }
}

pub(super) fn bridge(
    a: &Asset,
    route: &mut Route,
    r: &Range<u64>,
    lanes: [bool; 2],
    cancel: &AtomicBool,
) -> Result<()> {
    let context = u64::from(a.rate) * 12 / 1000;
    let start = r.start.saturating_sub(context);
    let stop = (r.end + context).min(a.frames);
    let mut reader = a.reader()?;
    let mut input = [vec![], vec![]];
    for i in start..stop {
        let frame = route.repaired_sample(&mut reader, i)?;
        if !frame.iter().all(|x| x.is_finite()) {
            return Err("The samples around this click are unavailable.".into());
        }
        for j in 0..2 {
            if lanes[j] {
                input[j].push(f64::from(frame[j]));
            }
        }
    }
    let n = (r.end - r.start) as usize;
    for j in 0..2 {
        if !lanes[j] {
            continue;
        }
        check_cancel(cancel)?;
        let (left, rest) = input[j].split_at((r.start - start) as usize);
        let (damaged, right) = rest.split_at(n);
        let corrected = estimate(left, right, n, a.rate, cancel)?;
        let map = &mut route.inputs[j].repairs;
        *map = map.correct(r, a.frames, damaged, &corrected)?;
    }
    Ok(())
}
