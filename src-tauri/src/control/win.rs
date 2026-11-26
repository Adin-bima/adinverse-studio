//! Windows: the current user's SID names the pipe, restricts its DACL and identifies peers.

use interprocess::os::windows::security_descriptor::SecurityDescriptor;
use std::ffi::c_void;
use std::io;
use std::ptr;
use widestring::U16CString;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned open by the OS and is closed exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

/// String SID (`S-1-5-21-...`) of the user owning `process`'s token.
fn token_user_sid(process: HANDLE) -> Option<String> {
    // SAFETY: every out-pointer is valid for the call; buffers are sized from the OS answer
    // and the SID string is freed with LocalFree as ConvertSidToStringSidW requires.
    unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let token = OwnedHandle(token);
        let mut len = 0u32;
        GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut len);
        if len == 0 {
            return None;
        }
        // u64 storage keeps TOKEN_USER suitably aligned.
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast::<c_void>(), len, &mut len) == 0 {
            return None;
        }
        let user = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut wide: *mut u16 = ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut wide) == 0 || wide.is_null() {
            return None;
        }
        let mut n = 0;
        while *wide.add(n) != 0 {
            n += 1;
        }
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(wide, n));
        LocalFree(wide.cast::<c_void>());
        Some(sid)
    }
}

pub fn current_sid() -> Option<String> {
    // SAFETY: GetCurrentProcess returns a pseudo-handle that must not be closed.
    token_user_sid(unsafe { GetCurrentProcess() })
}

pub fn process_sid(pid: u32) -> Option<String> {
    // SAFETY: a null return is checked; a valid handle is closed by OwnedHandle.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let h = OwnedHandle(h);
    token_user_sid(h.0)
}

/// Protected DACL: full access for `sid` and SYSTEM only.
pub fn owner_only_descriptor(sid: &str) -> io::Result<SecurityDescriptor> {
    let sddl = U16CString::from_str(format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
    SecurityDescriptor::deserialize(&sddl)
}
