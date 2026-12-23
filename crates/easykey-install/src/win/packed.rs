//! Files inside the installer, compressed with what Windows has built in, so
//! that no decompressor has to be shipped or trusted. The signature of the
//! installer covers them.

use std::ffi::c_void;
use std::io;
use windows::Win32::Storage::Compression::{
    CloseCompressor, CloseDecompressor, Compress, CreateCompressor, CreateDecompressor, Decompress,
    SetCompressorInformation, COMPRESSOR_HANDLE, COMPRESS_ALGORITHM_LZMS,
    COMPRESS_INFORMATION_CLASS_BLOCK_SIZE, DECOMPRESSOR_HANDLE,
};

#[derive(Clone, Copy)]
pub struct Packed<'a> {
    pub bytes: &'a [u8],
    /// Before it was compressed.
    pub size: usize,
}

impl Packed<'_> {
    pub fn unpack(&self) -> io::Result<Vec<u8>> {
        let mut file = vec![0u8; self.size];
        let mut written = 0;
        let mut handle = DECOMPRESSOR_HANDLE::default();
        // SAFETY: Windows gets the true length of both buffers, and the
        // handle is closed once.
        unsafe {
            CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle)?;
            let done = Decompress(
                handle,
                Some(self.bytes.as_ptr() as *const c_void),
                self.bytes.len(),
                Some(file.as_mut_ptr() as *mut c_void),
                file.len(),
                Some(&mut written),
            );
            let _ = CloseDecompressor(handle);
            done?;
        }
        if written != self.size {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }
}

/// Used when the installer is built.
pub fn pack(file: &[u8]) -> io::Result<Vec<u8>> {
    // Room for a file that does not get smaller.
    let mut bytes = vec![0u8; file.len() + 64 * 1024];
    let mut written = 0;
    // One block, so that all of it is searched for repeats.
    let block = u32::try_from(file.len().clamp(1 << 20, 64 << 20)).unwrap_or(64 << 20);
    let mut handle = COMPRESSOR_HANDLE::default();
    // SAFETY: as in `unpack`.
    unsafe {
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut handle)?;
        let done = SetCompressorInformation(
            handle,
            COMPRESS_INFORMATION_CLASS_BLOCK_SIZE,
            &block as *const u32 as *const c_void,
            size_of::<u32>(),
        )
        .and_then(|()| {
            Compress(
                handle,
                Some(file.as_ptr() as *const c_void),
                file.len(),
                Some(bytes.as_mut_ptr() as *mut c_void),
                bytes.len(),
                &mut written,
            )
        });
        let _ = CloseCompressor(handle);
        done?;
    }
    bytes.truncate(written);
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_comes_back_as_it_was() {
        let file = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let bytes = pack(&file).unwrap();
        assert!(bytes.len() < file.len() / 2, "{} bytes", bytes.len());
        let size = file.len();
        let packed = Packed {
            bytes: &bytes,
            size,
        };
        assert!(packed.unpack().unwrap() == file);

        let cut = Packed {
            bytes: &bytes[..bytes.len() / 2],
            size,
        };
        assert!(cut.unpack().is_err());
    }
}
