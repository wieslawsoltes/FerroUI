//! The brotli decoder of browser sites packaged with brotli (#1550).
//!
//! GitHub Pages and other static hosts compress a `.wasm` file with gzip only. A site built with
//! `scripts/build-browser.sh --brotli` carries `<module>.wasm.br` instead, and the loader of the page
//! (`ferroui-loader.js`) decodes it while it downloads and hands the decoded bytes to
//! `WebAssembly.instantiateStreaming`. Where the browser has a native brotli `DecompressionStream`
//! the loader uses that; this crate is the decoder for the other browsers: built for
//! `wasm32-unknown-unknown` (`scripts/browser/brotli-decoder.mjs`) into a module of its own with
//! no imports, which `ferroui-brotli.js` (next to this file) wraps.
//!
//! The decoding is `brotli-decompressor` (BSD-3-Clause or MIT; its notice ships with a site as
//! `ferroui-brotli.LICENSE.txt`). The interface is a stream: chunks of compressed bytes in, chunks of
//! decoded bytes out, with the result codes of the decoder:
//!
//! - [`NEEDS_MORE_INPUT`]: the chunk was read to its end; give the next one;
//! - [`NEEDS_MORE_OUTPUT`]: the output buffer is full; call again with the rest of the chunk;
//! - [`RESULT_SUCCESS`]: the stream is complete;
//! - [`RESULT_FAILURE`]: the stream is not valid brotli, or bytes follow its end.
//!
//! The script side writes a chunk into the input buffer of a stream (`ferroui_brotli_input`),
//! decodes (`ferroui_brotli_decode`), and copies the bytes written to the output buffer
//! (`ferroui_brotli_output`, `ferroui_brotli_output_len`). Each stream of the page is decoded by an
//! instance of its own, so that the memory it grew to is released with the instance.

use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState, StandardAlloc};

/// The stream is not valid brotli, or bytes follow its end.
pub const RESULT_FAILURE: u32 = 0;
/// The stream is complete: every byte of it was read and every decoded byte written.
pub const RESULT_SUCCESS: u32 = 1;
/// The input was read to its end and the stream is not complete.
pub const NEEDS_MORE_INPUT: u32 = 2;
/// The output buffer is full; the rest of the input is still to be decoded.
pub const NEEDS_MORE_OUTPUT: u32 = 3;

/// The state of one brotli stream.
pub struct Decoder {
    state: BrotliState<StandardAlloc, StandardAlloc, StandardAlloc>,
    total_out: usize,
    done: bool,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self {
            state: BrotliState::new(StandardAlloc::default(), StandardAlloc::default(), StandardAlloc::default()),
            total_out: 0,
            done: false,
        }
    }

    /// Decodes as much of `input` as `output` has room for. Returns the result code, the bytes of
    /// `input` read and the bytes of `output` written. After [`RESULT_SUCCESS`] any further input is
    /// a failure: a `.wasm.br` file with bytes after its end is not the file that was packaged.
    pub fn decode(&mut self, input: &[u8], output: &mut [u8]) -> (u32, usize, usize) {
        if self.done {
            return (if input.is_empty() { RESULT_SUCCESS } else { RESULT_FAILURE }, 0, 0);
        }
        let mut available_in = input.len();
        let mut input_offset = 0;
        let mut available_out = output.len();
        let mut output_offset = 0;
        let result = BrotliDecompressStream(
            &mut available_in,
            &mut input_offset,
            input,
            &mut available_out,
            &mut output_offset,
            output,
            &mut self.total_out,
            &mut self.state,
        );
        let code = match result {
            BrotliResult::ResultSuccess => {
                self.done = true;
                if input_offset < input.len() { RESULT_FAILURE } else { RESULT_SUCCESS }
            }
            BrotliResult::NeedsMoreInput => NEEDS_MORE_INPUT,
            BrotliResult::NeedsMoreOutput => NEEDS_MORE_OUTPUT,
            BrotliResult::ResultFailure => RESULT_FAILURE,
        };
        (code, input_offset, output_offset)
    }

    /// The bytes decoded so far.
    pub fn total_out(&self) -> usize {
        self.total_out
    }
}

/// A stream with the two buffers the script side reads and writes.
pub struct DecoderBuffers {
    decoder: Decoder,
    input: Vec<u8>,
    input_pos: usize,
    input_len: usize,
    output: Vec<u8>,
    input_used: usize,
    output_len: usize,
}

/// A new stream; free it with [`ferroui_brotli_free`].
#[no_mangle]
pub extern "C" fn ferroui_brotli_new() -> *mut DecoderBuffers {
    Box::into_raw(Box::new(DecoderBuffers {
        decoder: Decoder::new(),
        input: Vec::new(),
        input_pos: 0,
        input_len: 0,
        output: Vec::new(),
        input_used: 0,
        output_len: 0,
    }))
}

/// Frees a stream.
///
/// # Safety
///
/// `stream` is null or a stream of [`ferroui_brotli_new`] that was not freed.
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_free(stream: *mut DecoderBuffers) {
    if !stream.is_null() {
        drop(Box::from_raw(stream));
    }
}

/// The input buffer of the stream, made at least `len` bytes long: the script side writes the next
/// chunk there. The address is valid until the next call into the module.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_input(stream: *mut DecoderBuffers, len: usize) -> *mut u8 {
    let stream = &mut *stream;
    if stream.input.len() < len {
        stream.input.resize(len, 0);
    }
    stream.input_pos = 0;
    stream.input_len = len;
    stream.input.as_mut_ptr()
}

/// Decodes the first `input_len` bytes of the input buffer into the output buffer, which is made at
/// least `output_capacity` bytes long. Returns the result code; [`ferroui_brotli_input_used`] and
/// [`ferroui_brotli_output_len`] give what was read and written.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_decode(stream: *mut DecoderBuffers, input_len: usize, output_capacity: usize) -> u32 {
    let stream = &mut *stream;
    stream.input_pos = 0;
    stream.input_len = input_len.min(stream.input.len());
    ferroui_brotli_decode_next(stream, output_capacity)
}

/// Continues decoding the unread tail of the input buffer loaded by [`ferroui_brotli_input`]
/// without re-copying the input across the JS/WASM boundary on `NeedsMoreOutput`.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_decode_next(stream: *mut DecoderBuffers, output_capacity: usize) -> u32 {
    let stream = &mut *stream;
    let capacity = output_capacity.max(1);
    if stream.output.len() < capacity {
        stream.output.resize(capacity, 0);
    }
    let start = stream.input_pos.min(stream.input_len);
    let (code, used, written) = stream.decoder.decode(&stream.input[start..stream.input_len], &mut stream.output[..capacity]);
    stream.input_pos = start + used;
    stream.input_used = used;
    stream.output_len = written;
    code
}

/// The output buffer: the bytes the last decode wrote start here. Valid until the next call into the
/// module.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_output(stream: *const DecoderBuffers) -> *const u8 {
    (*stream).output.as_ptr()
}

/// The bytes the last decode wrote to the output buffer.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_output_len(stream: *const DecoderBuffers) -> usize {
    (*stream).output_len
}

/// The bytes of the input buffer the last decode read.
///
/// # Safety
///
/// `stream` is a live stream of [`ferroui_brotli_new`].
#[no_mangle]
pub unsafe extern "C" fn ferroui_brotli_input_used(stream: *const DecoderBuffers) -> usize {
    (*stream).input_used
}

#[cfg(test)]
mod tests {
    use super::*;

    // "FerroUI brotli decoder test. " 40 times and "0123456789abcdef", compressed by Node.js
    // (zlib.brotliCompressSync, quality 11): 1176 bytes in 59.
    const COMPRESSED: &str = "1b9704e88d94ee8a13ad324a32e752d90855c656a2f8912b141e02f994421e06cb9500aa32d356b1ef11e30843c9f09b23fa10532eb5f5b1f6615c";

    fn compressed() -> Vec<u8> {
        (0..COMPRESSED.len()).step_by(2).map(|i| u8::from_str_radix(&COMPRESSED[i..i + 2], 16).unwrap()).collect()
    }

    fn expected() -> Vec<u8> {
        let mut text = "FerroUI brotli decoder test. ".repeat(40);
        text.push_str("0123456789abcdef");
        text.into_bytes()
    }

    /// Decodes `input` in chunks of `chunk` bytes into buffers of `out` bytes, as the page does.
    fn decode_in_chunks(input: &[u8], chunk: usize, out: usize) -> (u32, Vec<u8>) {
        let mut decoder = Decoder::new();
        let mut buffer = vec![0; out];
        let mut decoded = Vec::new();
        let mut code = NEEDS_MORE_INPUT;
        for piece in input.chunks(chunk) {
            let mut offset = 0;
            loop {
                let (result, used, written) = decoder.decode(&piece[offset..], &mut buffer);
                offset += used;
                decoded.extend_from_slice(&buffer[..written]);
                code = result;
                if code != NEEDS_MORE_OUTPUT {
                    break;
                }
            }
            if code != NEEDS_MORE_INPUT {
                break;
            }
        }
        (code, decoded)
    }

    #[test]
    fn decodes_whole_and_in_any_chunks() {
        let input = compressed();
        for (chunk, out) in [(input.len(), 1 << 16), (1, 1), (3, 7), (16, 64), (input.len(), 100)] {
            let (code, decoded) = decode_in_chunks(&input, chunk, out);
            assert_eq!(code, RESULT_SUCCESS, "chunks of {chunk}, output of {out}");
            assert_eq!(decoded, expected(), "chunks of {chunk}, output of {out}");
        }
    }

    #[test]
    fn a_truncated_stream_needs_more_input() {
        let input = compressed();
        let (code, decoded) = decode_in_chunks(&input[..input.len() - 5], 8, 256);
        assert_eq!(code, NEEDS_MORE_INPUT);
        assert!(decoded.len() < expected().len());
    }

    #[test]
    fn bytes_after_the_end_fail() {
        let mut input = compressed();
        input.extend_from_slice(b"tail");
        let (code, _) = decode_in_chunks(&input, input.len(), 1 << 16);
        assert_eq!(code, RESULT_FAILURE);
    }

    #[test]
    fn garbage_fails() {
        let (code, _) = decode_in_chunks(b"\xff\xff\xff\xff not brotli at all", 64, 64);
        assert_eq!(code, RESULT_FAILURE);
    }

    #[test]
    fn the_buffer_interface_decodes() {
        let input = compressed();
        unsafe {
            let stream = ferroui_brotli_new();
            let mut decoded = Vec::new();
            let mut offset = 0;
            let code = loop {
                let rest = &input[offset..];
                let at = ferroui_brotli_input(stream, rest.len());
                std::ptr::copy_nonoverlapping(rest.as_ptr(), at, rest.len());
                let code = ferroui_brotli_decode(stream, rest.len(), 100);
                offset += ferroui_brotli_input_used(stream);
                decoded.extend_from_slice(std::slice::from_raw_parts(ferroui_brotli_output(stream), ferroui_brotli_output_len(stream)));
                if code != NEEDS_MORE_OUTPUT {
                    break code;
                }
            };
            ferroui_brotli_free(stream);
            assert_eq!(code, RESULT_SUCCESS);
            assert_eq!(decoded, expected());
        }
    }
}
