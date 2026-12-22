//! Who signed a file, for a house certificate Windows does not trust.

use super::Wide;
use crate::package::{hex, SignerCheck};
use std::io;
use std::mem::size_of;
use std::path::Path;
use windows::Win32::Foundation::{CERT_E_UNTRUSTEDROOT, HWND};
use windows::Win32::Security::Cryptography::{
    CertGetCertificateContextProperty, CERT_SHA256_HASH_PROP_ID,
};
use windows::Win32::Security::WinTrust::{
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData,
    WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
    WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
    WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};

pub struct Authenticode;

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

    /// `EASYKEY_TEST_SIGNED` is a file signed by the certificate whose
    /// SHA-256 is `EASYKEY_TEST_SIGNER`.
    #[test]
    #[ignore = "needs a signed file; run by the windows workflow"]
    fn live_signer_is_read_and_a_changed_file_is_refused() {
        let signed = std::env::var_os("EASYKEY_TEST_SIGNED").unwrap();
        let signer = std::env::var("EASYKEY_TEST_SIGNER").unwrap();
        assert_eq!(Authenticode.signer(Path::new(&signed)).unwrap(), signer);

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
