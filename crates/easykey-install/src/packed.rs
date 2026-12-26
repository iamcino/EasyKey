//! Files inside the installer, compressed with LZMA2. The decompressor comes
//! along, as the one in Windows is missing where only part of Windows is
//! there, and it made the installer larger. The signature of the installer
//! covers the files.

use crate::package::hex;
use lzma_rust2::filter::bcj::BcjReader;
use lzma_rust2::Lzma2Reader;
use sha2::{Digest, Sha256};
use std::io::{self, Read};

/// The programs of an installer are smaller, so repeats are found anywhere.
const DICTIONARY: u32 = 64 << 20;

/// Jumps in a program compress better as addresses. They look different on
/// each kind of processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    X86,
    Arm64,
}

#[derive(Clone, Copy)]
pub struct Packed<'a> {
    pub bytes: &'a [u8],
    /// Before it was compressed.
    pub size: usize,
    pub sha256: &'a str,
    pub code: Code,
}

impl Packed<'_> {
    pub fn unpack(&self) -> io::Result<Vec<u8>> {
        let mut file = Vec::with_capacity(self.size);
        // A dictionary beyond the file is only memory.
        let window = u32::try_from(self.size).map_or(DICTIONARY, |size| size.min(DICTIONARY));
        let packed = Lzma2Reader::new(self.bytes, window, None);
        let mut plain = match self.code {
            Code::X86 => BcjReader::new_x86(packed, 0),
            Code::Arm64 => BcjReader::new_arm64(packed, 0),
        }
        .take(self.size as u64 + 1);
        plain.read_to_end(&mut file)?;
        if file.len() != self.size || hex(&Sha256::digest(&file)) != self.sha256 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(file)
    }
}

/// Used when the installer is built. `file` is a Windows program.
#[cfg(any(test, feature = "pack"))]
pub fn pack(file: &[u8]) -> io::Result<(Vec<u8>, Code)> {
    use lzma_rust2::filter::bcj::BcjWriter;
    use lzma_rust2::{Lzma2Options, Lzma2Writer};
    use std::io::Write;
    let mut options = Lzma2Options::with_preset(9);
    options.lzma_options.dict_size = DICTIONARY.min(file.len().max(4096) as u32);
    options.lzma_options.nice_len = 273;
    options.lzma_options.depth_limit = 512;
    options.lzma_options.lc = 4;
    let code = code_of(file);
    let packed = Lzma2Writer::new(Vec::new(), options);
    let mut plain = match code {
        Code::X86 => BcjWriter::new_x86(packed, 0),
        Code::Arm64 => BcjWriter::new_arm64(packed, 0),
    };
    plain.write_all(file)?;
    Ok((plain.finish()?.finish()?, code))
}

/// The processor that the header of a program names.
#[cfg(any(test, feature = "pack"))]
fn code_of(file: &[u8]) -> Code {
    let machine = || {
        let header = u32::from_le_bytes(file.get(0x3C..0x40)?.try_into().ok()?) as usize;
        let machine = file.get(header.checked_add(4)?..header.checked_add(6)?)?;
        Some(u16::from_le_bytes(machine.try_into().ok()?))
    };
    match machine() {
        Some(0xAA64) => Code::Arm64,
        _ => Code::X86,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like a program: a header, and much that repeats.
    fn program(machine: u16) -> Vec<u8> {
        let mut file = vec![0u8; 0x40];
        file[0x3C] = 0x40;
        file.extend(b"PE\0\0");
        file.extend(machine.to_le_bytes());
        for at in 0u32..60_000 {
            file.extend([0xE8, 0x94]);
            file.extend((at * 7 % 4096).to_le_bytes());
        }
        file
    }

    #[test]
    fn a_file_comes_back_as_it_was() {
        for (machine, expected) in [
            (0x8664, Code::X86),
            (0x014C, Code::X86),
            (0xAA64, Code::Arm64),
        ] {
            let file = program(machine);
            let (bytes, code) = pack(&file).unwrap();
            assert_eq!(code, expected);
            assert!(bytes.len() < file.len() / 2, "{} bytes", bytes.len());
            let sha256 = hex(&Sha256::digest(&file));
            let packed = Packed {
                bytes: &bytes,
                size: file.len(),
                sha256: &sha256,
                code,
            };
            assert!(packed.unpack().unwrap() == file);

            let half = &bytes[..bytes.len() / 2];
            assert!(Packed {
                bytes: half,
                ..packed
            }
            .unpack()
            .is_err());
            let mut changed = bytes.clone();
            changed[bytes.len() / 2] ^= 1;
            let changed = Packed {
                bytes: &changed,
                ..packed
            };
            assert!(changed.unpack().is_err());
            for size in [file.len() - 1, file.len() + 1] {
                assert!(Packed { size, ..packed }.unpack().is_err());
            }
        }
    }

    #[test]
    fn what_is_no_program_is_packed_all_the_same() {
        for file in [&b""[..], b"x", &[0xFF; 0x40]] {
            let (bytes, code) = pack(file).unwrap();
            let sha256 = hex(&Sha256::digest(file));
            let packed = Packed {
                bytes: &bytes,
                size: file.len(),
                sha256: &sha256,
                code,
            };
            assert_eq!(packed.unpack().unwrap(), file);
        }
    }
}
