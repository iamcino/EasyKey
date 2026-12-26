//! HTTPS GET through WinHTTP: Windows' own TLS, proxy and redirect rules.
//! A redirect from HTTPS to HTTP is refused by default.

use super::Wide;
use crate::package::Net;
use std::ffi::c_void;
use std::io::{self, Write};
use windows::core::{w, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

pub struct WinHttp;

struct Internet(*mut c_void);

impl Internet {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(raw))
    }
}

impl Drop for Internet {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

impl Net for WinHttp {
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()> {
        let (host, path) = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split_once('/'))
            .ok_or(io::ErrorKind::InvalidInput)?;
        unsafe {
            // The agent string names no version: no counts in update
            // traffic (R-PRIV-1).
            let session = Internet::new(WinHttpOpen(
                w!("EasyKey"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000)?;
            let connection = Internet::new(WinHttpConnect(
                session.0,
                Wide::new(host).ptr(),
                INTERNET_DEFAULT_HTTPS_PORT,
                0,
            ))?;
            let request = Internet::new(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                Wide::new(format!("/{path}")).ptr(),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            let mut status = 0u32;
            let mut size = 4u32;
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &mut size,
                std::ptr::null_mut(),
            )?;
            if matches!(status, 404 | 410) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("HTTP {status}"),
                ));
            }
            if status != 200 {
                return Err(io::Error::other(format!("HTTP {status}")));
            }
            let mut buffer = vec![0u8; 64 * 1024];
            let mut total = 0u64;
            loop {
                let mut read = 0u32;
                WinHttpReadData(
                    request.0,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                    &mut read,
                )?;
                if read == 0 {
                    return Ok(());
                }
                total += u64::from(read);
                if total > limit {
                    return Err(io::ErrorKind::FileTooLarge.into());
                }
                out.write_all(&buffer[..read as usize])?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "uses the network; run by the windows workflow"]
    fn live_download_follows_redirects_and_keeps_the_limit() {
        // Served through a redirect, like a release asset.
        let url = "https://github.com/rust-lang/rust/raw/refs/heads/main/COPYRIGHT";
        let mut body = Vec::new();
        WinHttp.get(url, 1 << 20, &mut body).unwrap();
        assert!(body.len() > 100);
        let error = WinHttp.get(url, 10, &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        assert!(WinHttp
            .get("http://github.com/", 1 << 20, &mut Vec::new())
            .is_err());
        assert!(WinHttp
            .get(
                "https://github.com/iamcino/no-such-file.json",
                1 << 20,
                &mut Vec::new()
            )
            .is_err());
    }
}
