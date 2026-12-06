#![cfg_attr(windows, allow(dead_code))]
// The compute work of the WASM comparison (faz-0/03b), shared verbatim by the
// native benchmark and both WASM guests: brightness gain 1.5x, saturating.

/// `out[i] = min(255, in[i] * 3 / 2)`.
pub fn filter(input: &[u8], out: &mut [u8]) {
    for (o, &i) in out.iter_mut().zip(input) {
        *o = (u16::from(i) * 3 / 2).min(255) as u8;
    }
}

/// Same work in place.
pub fn filter_in_place(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = (u16::from(*b) * 3 / 2).min(255) as u8;
    }
}
