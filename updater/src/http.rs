//! Downloads with WinHTTP, which is part of Windows and uses its proxy settings and certificates.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Handle, String> {
        if h.is_null() { Err(last("could not connect")) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last(what: &str) -> String {
    format!("{what} ({})", std::io::Error::last_os_error().raw_os_error().unwrap_or(0))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Gets a file of at most `most` bytes. `step` is told how many bytes have come in and may stop it.
pub fn get(url: &str, most: usize, mut step: impl FnMut(usize) -> bool) -> Result<Vec<u8>, String> {
    let (safe, rest) = match url.split_once("://") {
        Some(("https", r)) => (true, r),
        // Only for tests on this computer.
        Some(("http", r)) if r.starts_with("127.0.0.1:") => (false, r),
        _ => return Err("not a safe address".into()),
    };
    let (host, path) = rest.split_once('/').ok_or("not a complete address")?;
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "not a port")?),
        None => (host, if safe { 443u16 } else { 80 }),
    };
    let (agent, host, path, verb) = (wide("Domino-Modaros"), wide(host), wide(&format!("/{path}")), wide("GET"));
    unsafe {
        let session = Handle::new(WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 20_000, 20_000);
        let connection = Handle::new(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connection.0, verb.as_ptr(), path.as_ptr(), null(), null(), null(), if safe { WINHTTP_FLAG_SECURE } else { 0 }))?;
        if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, null_mut()) == 0 {
            return Err(last("no answer"));
        }
        let (mut status, mut size) = (0u32, 4u32);
        let ok = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut());
        if ok == 0 || status != 200 {
            return Err(format!("the server answered {status}"));
        }
        let mut out = Vec::new();
        let mut part = vec![0u8; 64 << 10];
        loop {
            let mut n = 0u32;
            if WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut n) == 0 {
                return Err(last("the download broke off"));
            }
            if n == 0 {
                return Ok(out);
            }
            out.extend(&part[..n as usize]);
            if out.len() > most {
                return Err("the file is larger than expected".into());
            }
            if !step(out.len()) {
                return Err("stopped".into());
            }
        }
    }
}
