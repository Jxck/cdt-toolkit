use std::io;
use std::marker::PhantomData;
use std::ptr::{self, NonNull};

use brotlic_sys::{
    BROTLI_TRUE, BrotliEncoderAttachPreparedDictionary, BrotliEncoderCompressStream,
    BrotliEncoderCreateInstance, BrotliEncoderDestroyInstance,
    BrotliEncoderDestroyPreparedDictionary, BrotliEncoderIsFinished,
    BrotliEncoderOperation_BROTLI_OPERATION_FINISH,
    BrotliEncoderOperation_BROTLI_OPERATION_PROCESS, BrotliEncoderParameter_BROTLI_PARAM_LGWIN,
    BrotliEncoderParameter_BROTLI_PARAM_QUALITY, BrotliEncoderPrepareDictionary,
    BrotliEncoderPreparedDictionary, BrotliEncoderSetParameter, BrotliEncoderState,
    BrotliSharedDictionaryType_BROTLI_SHARED_DICTIONARY_RAW,
};

// Owns an encoder instance so it is destroyed on every exit path.
struct Encoder(NonNull<BrotliEncoderState>);

impl Encoder {
    fn new() -> io::Result<Self> {
        // SAFETY: null allocator callbacks select brotli's default allocator.
        let state = unsafe { BrotliEncoderCreateInstance(None, None, ptr::null_mut()) };
        NonNull::new(state)
            .map(Self)
            .ok_or_else(|| io::Error::other("failed to allocate brotli encoder"))
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: the pointer came from BrotliEncoderCreateInstance and is destroyed only here.
        unsafe { BrotliEncoderDestroyInstance(self.0.as_ptr()) }
    }
}

// Owns a prepared dictionary, which keeps referring to the raw dictionary bytes.
struct PreparedDictionary<'a> {
    prepared: NonNull<BrotliEncoderPreparedDictionary>,
    _dictionary: PhantomData<&'a [u8]>,
}

impl<'a> PreparedDictionary<'a> {
    fn new(dictionary: &'a [u8], quality: u32) -> io::Result<Self> {
        // SAFETY: the pointer and length describe a slice that 'a keeps alive for this value.
        let prepared = unsafe {
            BrotliEncoderPrepareDictionary(
                BrotliSharedDictionaryType_BROTLI_SHARED_DICTIONARY_RAW,
                dictionary.len(),
                dictionary.as_ptr(),
                quality as i32,
                None,
                None,
                ptr::null_mut(),
            )
        };
        NonNull::new(prepared)
            .map(|prepared| Self {
                prepared,
                _dictionary: PhantomData,
            })
            .ok_or_else(|| io::Error::other("failed to prepare brotli dictionary"))
    }
}

impl Drop for PreparedDictionary<'_> {
    fn drop(&mut self) {
        // SAFETY: the pointer came from BrotliEncoderPrepareDictionary and is destroyed only here.
        unsafe { BrotliEncoderDestroyPreparedDictionary(self.prepared.as_ptr()) }
    }
}

// Compress a payload with a raw Brotli shared dictionary through the C encoder API.
pub fn compress_with_dictionary(
    input: &[u8],
    dictionary: &[u8],
    quality: u32,
    window: u32,
) -> io::Result<Vec<u8>> {
    // The encoder refers to the dictionary, so it is declared last and dropped first.
    let dictionary = PreparedDictionary::new(dictionary, quality)?;
    let encoder = Encoder::new()?;
    let state = encoder.0.as_ptr();

    // SAFETY: both pointers are live, and the dictionary outlives the encoder.
    let configured = unsafe {
        BrotliEncoderSetParameter(state, BrotliEncoderParameter_BROTLI_PARAM_QUALITY, quality)
            == BROTLI_TRUE
            && BrotliEncoderSetParameter(state, BrotliEncoderParameter_BROTLI_PARAM_LGWIN, window)
                == BROTLI_TRUE
            && BrotliEncoderAttachPreparedDictionary(state, dictionary.prepared.as_ptr())
                == BROTLI_TRUE
    };
    if !configured {
        return Err(io::Error::other("failed to configure brotli encoder"));
    }

    let mut output = Vec::new();
    let mut available_in = input.len();
    let mut next_in = input.as_ptr();
    let mut scratch = vec![0u8; 64 * 1024];
    loop {
        // Brotli streams into a caller-owned buffer, so keep draining until FINISH completes.
        let mut available_out = scratch.len();
        let mut next_out = scratch.as_mut_ptr();
        let op = if available_in == 0 {
            BrotliEncoderOperation_BROTLI_OPERATION_FINISH
        } else {
            BrotliEncoderOperation_BROTLI_OPERATION_PROCESS
        };
        // SAFETY: next_in/available_in stay within input, next_out/available_out within scratch.
        let ok = unsafe {
            BrotliEncoderCompressStream(
                state,
                op,
                &mut available_in,
                &mut next_in,
                &mut available_out,
                &mut next_out,
                ptr::null_mut(),
            )
        };
        if ok != BROTLI_TRUE {
            return Err(io::Error::other("brotli compression failed"));
        }
        output.extend_from_slice(&scratch[..scratch.len() - available_out]);

        // SAFETY: the encoder is live.
        if unsafe { BrotliEncoderIsFinished(state) } == BROTLI_TRUE {
            return Ok(output);
        }
    }
}
