//! Downloads over HTTPS and SHA-256, both done by Windows. Its libraries are loaded on first use,
//! so they cost nothing at launch.
use std::{
    ffi::{OsStr, c_void},
    os::windows::ffi::OsStrExt,
    ptr,
};

type Handle = *mut c_void;

const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
/// Windows finds out whether a proxy is needed.
const AUTOMATIC_PROXY: u32 = 4;
const HTTPS_PORT: u16 = 443;
const FLAG_SECURE: u32 = 0x0080_0000;
const OPTION_DISABLE_FEATURE: u32 = 63;
const DISABLE_REDIRECTS: u32 = 0x2;
const QUERY_CONTENT_LENGTH: u32 = 5;
const QUERY_STATUS_CODE: u32 = 19;
const QUERY_LOCATION: u32 = 33;
const QUERY_NUMBER: u32 = 0x2000_0000;
const TIMEOUT_MILLISECONDS: i32 = 15_000;
/// A handle Windows 10 provides without opening the algorithm.
const SHA256_ALGORITHM: Handle = 0x41 as Handle;

type Open = unsafe extern "system" fn(*const u16, u32, *const u16, *const u16, u32) -> Handle;
type SetTimeouts = unsafe extern "system" fn(Handle, i32, i32, i32, i32) -> i32;
type Connect = unsafe extern "system" fn(Handle, *const u16, u16, u32) -> Handle;
type OpenRequest = unsafe extern "system" fn(
    Handle,
    *const u16,
    *const u16,
    *const u16,
    *const u16,
    *const *const u16,
    u32,
) -> Handle;
type SetOption = unsafe extern "system" fn(Handle, u32, *const c_void, u32) -> i32;
type SendRequest =
    unsafe extern "system" fn(Handle, *const u16, u32, *const c_void, u32, u32, usize) -> i32;
type ReceiveResponse = unsafe extern "system" fn(Handle, *mut c_void) -> i32;
type QueryHeaders =
    unsafe extern "system" fn(Handle, u32, *const u16, *mut c_void, *mut u32, *mut u32) -> i32;
type ReadData = unsafe extern "system" fn(Handle, *mut c_void, u32, *mut u32) -> i32;
type CloseHandle = unsafe extern "system" fn(Handle) -> i32;
type Hash = unsafe extern "system" fn(Handle, *const u8, u32, *const u8, u32, *mut u8, u32) -> i32;

struct Library(libloading::os::windows::Library);

impl Library {
    /// Only the copy that belongs to Windows is used.
    fn load(name: &str) -> Result<Self, String> {
        use libloading::os::windows::Library;
        // SAFETY: these system libraries run no code that depends on this process.
        unsafe { Library::load_with_flags(name, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map(Self)
            .map_err(|error| error.to_string())
    }

    /// `F` must be the type of the function with this name.
    unsafe fn get<F: Copy>(&self, name: &[u8]) -> Result<F, String> {
        // SAFETY: the caller names the right type.
        unsafe { self.0.get::<F>(name) }
            .map(|function| *function)
            .map_err(|error| error.to_string())
    }
}

struct WinHttp {
    open: Open,
    set_timeouts: SetTimeouts,
    connect: Connect,
    open_request: OpenRequest,
    set_option: SetOption,
    send_request: SendRequest,
    receive_response: ReceiveResponse,
    query_headers: QueryHeaders,
    read_data: ReadData,
    close_handle: CloseHandle,
    // Dropped last, after every function taken from it.
    _library: Library,
}

struct Owned<'a>(Handle, &'a WinHttp);

impl Drop for Owned<'_> {
    fn drop(&mut self) {
        // SAFETY: the handle is open and closed only here.
        unsafe { (self.1.close_handle)(self.0) };
    }
}

fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text).encode_wide().chain([0]).collect()
}

fn system_error() -> String {
    // WinHTTP has no texts in the system's message table, so the number is what helps.
    let code = std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or_default();
    crate::say!("錯誤碼 {code}", "Error code {code}")
}

impl WinHttp {
    fn load() -> Result<Self, String> {
        let library = Library::load("winhttp.dll")?;
        // SAFETY: each type is the declaration of that function.
        unsafe {
            Ok(Self {
                open: library.get(b"WinHttpOpen\0")?,
                set_timeouts: library.get(b"WinHttpSetTimeouts\0")?,
                connect: library.get(b"WinHttpConnect\0")?,
                open_request: library.get(b"WinHttpOpenRequest\0")?,
                set_option: library.get(b"WinHttpSetOption\0")?,
                send_request: library.get(b"WinHttpSendRequest\0")?,
                receive_response: library.get(b"WinHttpReceiveResponse\0")?,
                query_headers: library.get(b"WinHttpQueryHeaders\0")?,
                read_data: library.get(b"WinHttpReadData\0")?,
                close_handle: library.get(b"WinHttpCloseHandle\0")?,
                _library: library,
            })
        }
    }

    fn own(&self, handle: Handle) -> Result<Owned<'_>, String> {
        if handle.is_null() {
            return Err(system_error());
        }
        Ok(Owned(handle, self))
    }

    fn number(&self, request: &Owned, header: u32) -> Option<u32> {
        let mut number = 0_u32;
        let mut length = size_of::<u32>() as u32;
        // SAFETY: the number and its length outlive the call.
        let found = unsafe {
            (self.query_headers)(
                request.0,
                header | QUERY_NUMBER,
                ptr::null(),
                (&raw mut number).cast(),
                &mut length,
                ptr::null_mut(),
            )
        };
        (found != 0).then_some(number)
    }

    fn location(&self, request: &Owned) -> Option<String> {
        let mut text = [0_u16; 1024];
        let mut length = size_of_val(&text) as u32;
        // SAFETY: `length` is the size of `text` in bytes.
        let found = unsafe {
            (self.query_headers)(
                request.0,
                QUERY_LOCATION,
                ptr::null(),
                text.as_mut_ptr().cast(),
                &mut length,
                ptr::null_mut(),
            )
        };
        (found != 0).then(|| String::from_utf16_lossy(&text[..length as usize / 2]))
    }
}

/// Sends the request and hands the answer to `read`. Certificates are checked by Windows, and it
/// follows a redirect only to another HTTPS address.
fn request<T>(
    host: &str,
    path: &str,
    follow: bool,
    read: impl FnOnce(&WinHttp, &Owned) -> Result<T, String>,
) -> Result<T, String> {
    let http = WinHttp::load()?;
    let (agent, host, path) = (wide("Glint"), wide(host), wide(path));
    // SAFETY: every text is null terminated and outlives the handles, which close in reverse order.
    unsafe {
        let session = http.own((http.open)(
            agent.as_ptr(),
            AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        ))?;
        let time = TIMEOUT_MILLISECONDS;
        (http.set_timeouts)(session.0, time, time, time, time);
        let connection = http.own((http.connect)(session.0, host.as_ptr(), HTTPS_PORT, 0))?;
        let request = http.own((http.open_request)(
            connection.0,
            wide("GET").as_ptr(),
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            FLAG_SECURE,
        ))?;
        if !follow {
            let feature = DISABLE_REDIRECTS;
            let option = (&raw const feature).cast();
            let size = size_of::<u32>() as u32;
            if (http.set_option)(request.0, OPTION_DISABLE_FEATURE, option, size) == 0 {
                return Err(system_error());
            }
        }
        if (http.send_request)(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0
            || (http.receive_response)(request.0, ptr::null_mut()) == 0
        {
            return Err(system_error());
        }
        read(&http, &request)
    }
}

/// Where an address leads, without going there, or nothing if the answer was another one.
pub(crate) fn redirect(host: &str, path: &str) -> Result<Option<String>, String> {
    request(
        host,
        path,
        false,
        |http, request| Ok(http.location(request)),
    )
}

/// Reads a whole file of at most `limit` bytes. `progress` gets the share read so far and says
/// whether to go on.
pub(crate) fn download(
    host: &str,
    path: &str,
    limit: usize,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<Vec<u8>, String> {
    request(host, path, true, |http, request| {
        let status = http.number(request, QUERY_STATUS_CODE).unwrap_or_default();
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }
        let expected = http.number(request, QUERY_CONTENT_LENGTH);
        let expected = expected.map(|length| length as usize);
        if expected.is_some_and(|length| length > limit) {
            return Err("too large".into());
        }
        let mut bytes = Vec::with_capacity(expected.unwrap_or_default());
        let mut chunk = vec![0_u8; 64 * 1024];
        loop {
            let mut read = 0_u32;
            // SAFETY: `chunk` holds as many bytes as are asked for.
            let done = unsafe {
                (http.read_data)(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                )
            };
            if done == 0 {
                return Err(system_error());
            }
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&chunk[..read as usize]);
            if bytes.len() > limit {
                return Err("too large".into());
            }
            let share = expected.map_or(0., |length| bytes.len() as f32 / length.max(1) as f32);
            if !progress(share.min(1.)) {
                return Err("cancelled".into());
            }
        }
        if expected.is_some_and(|length| length != bytes.len()) {
            return Err("incomplete".into());
        }
        Ok(bytes)
    })
}

/// The SHA-256 of `bytes` in lowercase hexadecimal.
pub(crate) fn sha256(bytes: &[u8]) -> Result<String, String> {
    let library = Library::load("bcrypt.dll")?;
    let length = u32::try_from(bytes.len()).map_err(|error| error.to_string())?;
    let mut hash = [0_u8; 32];
    // SAFETY: the type is the declaration of BCryptHash, and both lengths match their buffers.
    let status = unsafe {
        let hash_bytes: Hash = library.get(b"BCryptHash\0")?;
        hash_bytes(
            SHA256_ALGORITHM,
            ptr::null(),
            0,
            bytes.as_ptr(),
            length,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    if status != 0 {
        return Err(format!("{status:#x}"));
    }
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_the_published_examples() {
        assert_eq!(
            sha256(b"abc").unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256(b"").unwrap(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
