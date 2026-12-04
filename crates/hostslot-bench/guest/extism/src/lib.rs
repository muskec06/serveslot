//! Extism guest: input bytes in, filtered bytes out (the usual Extism call).

use extism_pdk::*;

#[path = "../../../src/filter_fn.rs"]
#[allow(dead_code)]
mod filter_fn;

#[plugin_fn]
pub fn filter(input: Vec<u8>) -> FnResult<Vec<u8>> {
    let mut out = vec![0u8; input.len()];
    filter_fn::filter(&input, &mut out);
    Ok(out)
}
