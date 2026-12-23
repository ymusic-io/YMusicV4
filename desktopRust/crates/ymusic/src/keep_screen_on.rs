//! The JVM `KeepScreenOn`: holds the display awake (no idle dim, screen saver or lock) while enabled. No-op on Linux.

use ym_common::log::Logger;

pub struct KeepScreenOn {
    enabled: bool,
    hold: Option<platform::Hold>,
    log: Logger,
}

impl KeepScreenOn {
    pub fn new(log: Logger) -> Self {
        Self { enabled: false, hold: None, log }
    }

    /// Asks the OS only when `enabled` changes, so a refusal is logged once.
    pub fn set(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        let asked = match self.hold.take() {
            Some(hold) => platform::release(hold),
            None if enabled => platform::acquire().map(|hold| self.hold = Some(hold)),
            None => Ok(()),
        };
        if let Err(error) = asked {
            self.log.warn(&format!("keep screen on ({enabled}): {error}"), None);
        }
    }
}

impl Drop for KeepScreenOn {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2_core_foundation::CFString;

    const LEVEL_ON: u32 = 255;

    pub type Hold = u32;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(kind: &CFString, level: u32, name: &CFString, assertion: *mut u32) -> i32;
        fn IOPMAssertionRelease(assertion: u32) -> i32;
    }

    pub fn acquire() -> Result<Hold, String> {
        let kind = CFString::from_static_str("PreventUserIdleDisplaySleep");
        let name = CFString::from_static_str("YMusic: a video is playing");
        let mut assertion = 0;
        // SAFETY: IOPMLib's signature, with strings that outlive the call and a local out-parameter.
        let code = unsafe { IOPMAssertionCreateWithName(&kind, LEVEL_ON, &name, &mut assertion) };
        if code == 0 { Ok(assertion) } else { Err(format!("IOPMAssertionCreateWithName: {code:#x}")) }
    }

    pub fn release(hold: Hold) -> Result<(), String> {
        // SAFETY: an assertion `acquire` created, released once.
        let code = unsafe { IOPMAssertionRelease(hold) };
        if code == 0 { Ok(()) } else { Err(format!("IOPMAssertionRelease: {code:#x}")) }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::marker::PhantomData;

    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, EXECUTION_STATE, SetThreadExecutionState};

    /// The state belongs to the thread that set it, so a hold stays on that thread.
    pub struct Hold(PhantomData<*const ()>);

    pub fn acquire() -> Result<Hold, String> {
        set_state(ES_CONTINUOUS | ES_DISPLAY_REQUIRED).map(|()| Hold(PhantomData))
    }

    pub fn release(_: Hold) -> Result<(), String> {
        set_state(ES_CONTINUOUS)
    }

    fn set_state(state: EXECUTION_STATE) -> Result<(), String> {
        // SAFETY: a plain call with documented flags.
        let previous = unsafe { SetThreadExecutionState(state) };
        if previous.0 == 0 { Err(format!("SetThreadExecutionState({:#x}) failed", state.0)) } else { Ok(()) }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    pub struct Hold;

    pub fn acquire() -> Result<Hold, String> {
        Ok(Hold)
    }

    pub fn release(_: Hold) -> Result<(), String> {
        Ok(())
    }
}
