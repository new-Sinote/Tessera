//! Kill-on-close job object (S3).
//!
//! The browser process places *itself* in a job configured with
//! `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: when the last handle to
//! that job closes (on any termination of the browser, including a
//! force-kill), the kernel terminates every process in the job —
//! CEF's renderer/GPU/network helpers included. Without this, a
//! hard kill of the browser orphans helpers.
//!
//! Chromium-interaction notes (S3 "check against Chromium's own
//! jobs first"):
//! * CEF/Chromium helpers are children of this process, so they
//!   inherit job membership unless they explicitly break away
//!   (`JOB_OBJECT_LIMIT_BREAKAWAY_OK` + `CREATE_BREAKAWAY_FROM_JOB`).
//!   Chromium's sandbox deliberately uses breakaway for some
//!   utility processes; those will NOT be reaped by this job —
//!   acceptable, since they are sandboxed and self-terminating
//!   when their IPC channel closes.
//! * A process may already be in a job (e.g. launched under VS
//!   Code / a debugger / CI). `AssignProcessToJobObject` on an
//!   already-nested process fails on Windows < 8 / Server 2012
//!   rules; on Windows 10/11 nested jobs are allowed. Failure is
//!   logged and startup continues — never brick over job policy.
//! * `KILL_ON_JOB_CLOSE` only fires when the *last* handle closes,
//!   so the guard must live for the whole process lifetime
//!   (see `run_app`); the primary instance owns it, helpers exit
//!   via `preflight` before this is created.

#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

type ExtendedLimitInfo = JOBOBJECT_EXTENDED_LIMIT_INFORMATION;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// RAII owner of the job handle. Dropping closes the last handle,
/// which is exactly the S3 kill trigger — so this guard lives for
/// the process lifetime in `run_app`.
pub struct JobGuard {
    handle: HANDLE,
}

impl Drop for JobGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: handle came from CreateJobObjectW and is owned
            // solely by this guard; closed exactly once here.
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

/// Pure: extended-limit struct with KILL_ON_JOB_CLOSE set. Kept
/// separate so the limit flags are unit-testable without Win32.
pub fn kill_on_close_limit() -> ExtendedLimitInfo {
    let mut info: ExtendedLimitInfo = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    info
}

/// Create the job, set KILL_ON_JOB_CLOSE, and assign the current
/// process. Best-effort: any failure logs and returns None — the
/// browser still runs, just without the orphan-reaping guarantee.
pub fn enter_kill_on_close_job() -> Option<JobGuard> {
    // SAFETY: null name = unnamed job; null attributes = default.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        eprintln!(
            "tessera: CreateJobObjectW failed ({}); continuing without kill-on-close job",
            std::io::Error::last_os_error()
        );
        return None;
    }
    let mut info = kill_on_close_limit();
    // SAFETY: info is a live, zero-initialised extended-limit struct
    // whose LimitFlags we set; the call copies it synchronously.
    let set_ok = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &mut info as *mut _ as *const std::ffi::c_void,
            std::mem::size_of::<ExtendedLimitInfo>() as u32,
        )
    };
    if set_ok == 0 {
        eprintln!(
            "tessera: SetInformationJobObject(KILL_ON_JOB_CLOSE) failed ({}); continuing",
            std::io::Error::last_os_error()
        );
        // SAFETY: job owned by us, closed once here.
        unsafe {
            CloseHandle(job);
        }
        return None;
    }
    // SAFETY: GetCurrentProcess returns a pseudo-handle valid for
    // the call; job is our live handle.
    let assigned = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) };
    if assigned == 0 {
        eprintln!(
            "tessera: AssignProcessToJobObject failed ({}); continuing without job (already in a job?)",
            std::io::Error::last_os_error()
        );
        unsafe {
            CloseHandle(job);
        }
        return None;
    }
    Some(JobGuard { handle: job })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kill_on_close_flag_is_set_and_nothing_else() {
        // S3: exactly KILL_ON_JOB_CLOSE, no other limits that could
        // surprise CEF (no breakaway, no active-process cap, no
        // working-set enforcement).
        let info = kill_on_close_limit();
        assert_eq!(
            info.BasicLimitInformation.LimitFlags,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        );
        assert_eq!(info.BasicLimitInformation.ActiveProcessLimit, 0);
        assert_eq!(info.BasicLimitInformation.MinimumWorkingSetSize, 0);
        assert_eq!(info.BasicLimitInformation.MaximumWorkingSetSize, 0);
    }
}
