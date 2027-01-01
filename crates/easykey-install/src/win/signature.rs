//! Who signed a file, for a house certificate Windows does not trust.

use super::Wide;
use crate::manifest::Manifest;
use crate::package::{hex, verify, PackageError, SignerCheck};
use std::fs::File;
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, CERT_E_UNTRUSTEDROOT, HWND};
use windows::Win32::Security::Cryptography::{
    CertGetCertificateContextProperty, CERT_SHA256_HASH_PROP_ID,
};
use windows::Win32::Security::WinTrust::{
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
    WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
    WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};
use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows::Win32::System::LibraryLoader::{
    FindResourceW, LoadLibraryExW, LoadResource, LockResource, SizeofResource,
    LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE,
};

pub struct Authenticode;

pub(super) fn lock(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(path)
}

/// Both the shell and the task keep this handle until the installer exits.
pub fn verified_package(path: &Path, manifest: &Manifest) -> Result<File, PackageError> {
    let file = lock(path).map_err(PackageError::Blocked)?;
    verify(&Authenticode, manifest, path)?;
    Ok(file)
}

impl SignerCheck for Authenticode {
    fn signer(&self, path: &Path) -> io::Result<String> {
        let path = Wide::new(path);
        let mut file = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: path.ptr(),
            ..Default::default()
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..Default::default()
        };
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        unsafe {
            let status = WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
            // The house certificate has no trusted root, so this is the
            // answer for a good file. A changed file gives a digest error.
            let intact = status == 0 || status == CERT_E_UNTRUSTEDROOT.0;
            let signer = if intact {
                thumbprint(&data)
            } else {
                Err(io::Error::from_raw_os_error(status))
            };
            data.dwStateAction = WTD_STATEACTION_CLOSE;
            WinVerifyTrust(HWND::default(), &mut action, (&raw mut data).cast());
            signer
        }
    }

    fn package_version(&self, path: &Path) -> io::Result<String> {
        const RT_RCDATA: PCWSTR = PCWSTR(10u16 as _);
        // Read only data, never execute code. The resource is written from
        // the same value as PACKAGE, including for relabelled test builds.
        let path = Wide::new(path);
        unsafe {
            let module = LoadLibraryExW(path.ptr(), None, LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE)?;
            let resource = FindResourceW(Some(module), w!("EASYKEY_PACKAGE_VERSION"), RT_RCDATA);
            let version = (|| {
                if resource.is_invalid() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                let size = SizeofResource(Some(module), resource);
                let bytes = LockResource(LoadResource(Some(module), resource)?);
                if size == 0 || bytes.is_null() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                // The bytes belong to the module until FreeLibrary below.
                let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), size as usize);
                String::from_utf8(bytes.to_vec()).map_err(|_| io::ErrorKind::InvalidData.into())
            })();
            let _ = FreeLibrary(module);
            version
        }
    }
}

unsafe fn thumbprint(data: &WINTRUST_DATA) -> io::Result<String> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
    if provider.is_null() {
        return Err(missing());
    }
    let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
    if signer.is_null() {
        return Err(missing());
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0);
    if cert.is_null() {
        return Err(missing());
    }
    let mut hash = [0u8; 32];
    let mut size = hash.len() as u32;
    CertGetCertificateContextProperty(
        (*cert).pCert,
        CERT_SHA256_HASH_PROP_ID,
        Some(hash.as_mut_ptr().cast()),
        &mut size,
    )?;
    Ok(hex(&hash))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_package_can_only_be_read() {
        let path = std::env::temp_dir().join(format!("ek-lock-{}.tmp", std::process::id()));
        std::fs::write(&path, b"package").unwrap();
        let guard = lock(&path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"package");
        assert!(std::fs::write(&path, b"new").is_err());
        assert!(std::fs::remove_file(&path).is_err());
        drop(guard);
        std::fs::remove_file(&path).unwrap();
    }

    /// `EASYKEY_TEST_SIGNED` is a file signed by the certificate whose
    /// SHA-256 is `EASYKEY_TEST_SIGNER`.
    #[test]
    #[ignore = "needs a signed file; run by the windows workflow"]
    fn live_signer_is_read_and_a_changed_file_is_refused() {
        let signed = std::env::var_os("EASYKEY_TEST_SIGNED").unwrap();
        let signer = std::env::var("EASYKEY_TEST_SIGNER").unwrap();
        assert_eq!(Authenticode.signer(Path::new(&signed)).unwrap(), signer);
        let version = Authenticode.package_version(Path::new(&signed)).unwrap();
        assert!(Path::new(&signed)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains(&version));

        let mut bytes = std::fs::read(&signed).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        let changed = std::env::temp_dir().join(format!("ek-changed-{}.exe", std::process::id()));
        std::fs::write(&changed, &bytes).unwrap();
        let refused = Authenticode.signer(&changed);
        std::fs::remove_file(&changed).unwrap();
        assert!(refused.is_err(), "{refused:?}");

        let unsigned = std::env::current_exe().unwrap();
        assert!(Authenticode.signer(&unsigned).is_err());
    }
}
