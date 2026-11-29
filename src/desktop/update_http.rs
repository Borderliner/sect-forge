use std::{
    ffi::c_void,
    io::{self, Read, Write},
    mem::size_of_val,
    ptr::{NonNull, null, null_mut},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::w;

pub(super) const USER_AGENT: &str = concat!("SectForge/", env!("CARGO_PKG_VERSION"));

struct Handle(NonNull<c_void>);

impl Handle {
    fn new(ptr: *mut c_void) -> Result<Self> {
        NonNull::new(ptr).map(Self).ok_or_else(network_error)
    }

    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // Every handle is closed once, in reverse creation order.
        unsafe { WinHttpCloseHandle(self.raw()) };
    }
}

fn network_error() -> anyhow::Error {
    let code = io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or_default() as u32;
    match code {
        ERROR_WINHTTP_TIMEOUT => anyhow::anyhow!("GitHub request timed out."),
        ERROR_WINHTTP_NAME_NOT_RESOLVED | ERROR_WINHTTP_CANNOT_CONNECT => {
            anyhow::anyhow!("Couldn’t connect to GitHub (Windows error {code}).")
        }
        ERROR_WINHTTP_SECURE_FAILURE | ERROR_WINHTTP_SECURE_FAILURE_PROXY => {
            anyhow::anyhow!(
                "GitHub’s HTTPS connection couldn’t be verified (Windows error {code})."
            )
        }
        _ => anyhow::anyhow!("GitHub request failed (Windows network error {code})."),
    }
}

pub(super) fn check_status(status: u32) -> Result<()> {
    match status {
        200 => Ok(()),
        407 => anyhow::bail!("The proxy requires authentication (HTTP 407)."),
        429 => anyhow::bail!("GitHub is rate limiting requests (HTTP 429). Try again later."),
        other => anyhow::bail!("GitHub returned HTTP {other}."),
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub(super) fn get(url: &str, max_bytes: u64, timeout: u64, mut output: impl Write) -> Result<()> {
    // The updater supplies fixed HTTPS hosts and canonical versioned paths.
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|url| url.split_once('/'))
        .context("Invalid GitHub update URL.")?;
    let host = wide(host);
    let path = wide(&format!("/{path}"));
    let agent = wide(USER_AGENT);
    let start = Instant::now();
    // WinHTTP runs synchronously on the updater's background worker. Strings and buffers
    // are valid for each call, and the session and connection outlive the request.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        if WinHttpSetTimeouts(session.raw(), 8000, 8000, 8000, 8000) == 0 {
            return Err(network_error());
        }
        let connection = Handle::new(WinHttpConnect(session.raw(), host.as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.raw(),
            w!("GET"),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        for (option, value) in [
            (
                WINHTTP_OPTION_REDIRECT_POLICY,
                WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
            ),
            (WINHTTP_OPTION_MAX_HTTP_AUTOMATIC_REDIRECTS, 5),
            (WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES),
        ] {
            if WinHttpSetOption(
                request.raw(),
                option,
                (&raw const value).cast(),
                size_of_val(&value) as u32,
            ) == 0
            {
                return Err(network_error());
            }
        }
        if WinHttpSendRequest(request.raw(), null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(request.raw(), null_mut()) == 0
        {
            return Err(network_error());
        }
        let mut status = 0u32;
        let mut size = size_of_val(&status) as u32;
        if WinHttpQueryHeaders(
            request.raw(),
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return Err(network_error());
        }
        check_status(status)?;
        let mut body = Response {
            request,
            deadline: start + Duration::from_secs(timeout),
        };
        copy_limited(&mut body, &mut output, max_bytes)
    }
}

struct Response {
    request: Handle,
    deadline: Instant,
}

impl Read for Response {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if Instant::now() >= self.deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "GitHub download timed out.",
            ));
        }
        let mut read = 0;
        // WinHttpReadData writes at most the supplied buffer length.
        if unsafe {
            WinHttpReadData(
                self.request.raw(),
                buffer.as_mut_ptr().cast(),
                buffer.len().min(u32::MAX as usize) as u32,
                &mut read,
            )
        } == 0
        {
            return Err(io::Error::other(network_error()));
        }
        Ok(read as usize)
    }
}

pub(super) fn copy_limited(
    mut input: impl Read,
    mut output: impl Write,
    max_bytes: u64,
) -> Result<()> {
    io::copy(&mut input.by_ref().take(max_bytes), &mut output).context("Read GitHub response")?;
    ensure!(
        input.read(&mut [0])? == 0,
        "GitHub response exceeds the update size limit."
    );
    Ok(())
}
