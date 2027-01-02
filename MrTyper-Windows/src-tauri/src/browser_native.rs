//! The parts of the browser target that depend on the operating system:
//! finding and starting the browser, and keeping the computer awake.
//!
//! Only Windows is supported so far. Elsewhere `SUPPORTED` is false, the UI
//! hides the option, and the functions are never reached.

pub use platform::*;

#[cfg(target_os = "windows")]
mod platform {
    use std::fs::File;
    use std::mem::{size_of, size_of_val, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::{
        CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
    };
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
        UpdateProcThreadAttribute, EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST,
        PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTUPINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, HWND_MESSAGE};

    pub const SUPPORTED: bool = true;

    pub fn find_browser() -> Option<PathBuf> {
        ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|base| {
                PathBuf::from(base).join(r"BraveSoftware\Brave-Browser\Application\brave.exe")
            })
            .find(|path| path.is_file())
    }

    /// Whether a browser already has this profile open. Chromium keeps a
    /// hidden window named after the profile folder for exactly this check.
    pub fn profile_in_use(profile: &Path) -> bool {
        let class = wide("Chrome_MessageWindow");
        let title: Vec<u16> = profile.as_os_str().encode_wide().chain([0]).collect();
        let window =
            unsafe { FindWindowExW(HWND_MESSAGE, null_mut(), class.as_ptr(), title.as_ptr()) };
        !window.is_null()
    }

    /// Start the browser with a private debugging pipe and return the pipe's
    /// ends (to read from, to write to). Unlike a debugging port, no other
    /// program can connect to it.
    pub fn launch(program: &Path, arguments: &[String]) -> Result<(File, File), String> {
        let (their_input, our_output) = pipe()?;
        let (our_input, their_output) = pipe()?;
        // Only the browser's two ends may be inherited.
        for ours in [&our_output, &our_input] {
            unsafe { SetHandleInformation(ours.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) };
        }

        let mut command = quoted(&program.to_string_lossy());
        for argument in arguments {
            command.push(' ');
            command.push_str(&quoted(argument));
        }
        command.push_str(&format!(
            " --remote-debugging-pipe --remote-debugging-io-pipes={},{}",
            their_input.as_raw_handle() as usize,
            their_output.as_raw_handle() as usize,
        ));
        let mut command = wide(&command);

        let handles: [HANDLE; 2] = [their_input.as_raw_handle(), their_output.as_raw_handle()];
        unsafe {
            let mut size = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
            // usize elements keep the opaque list aligned.
            let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = storage.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
            if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
                return Err(last_error());
            }
            let mut startup: STARTUPINFOEXW = zeroed();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            startup.lpAttributeList = list;
            let mut process: PROCESS_INFORMATION = zeroed();
            let started = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_ptr().cast(),
                size_of_val(&handles),
                null_mut(),
                null(),
            ) != 0
                && CreateProcessW(
                    null(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    EXTENDED_STARTUPINFO_PRESENT,
                    null(),
                    null(),
                    &startup.StartupInfo,
                    &mut process,
                ) != 0;
            let error = last_error();
            DeleteProcThreadAttributeList(list);
            if !started {
                return Err(error);
            }
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
        Ok((File::from(our_input), File::from(our_output)))
    }

    fn pipe() -> Result<(OwnedHandle, OwnedHandle), String> {
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 1,
        };
        let (mut read, mut write) = (null_mut(), null_mut());
        unsafe {
            if CreatePipe(&mut read, &mut write, &attributes, 0) == 0 {
                return Err(last_error());
            }
            Ok((OwnedHandle::from_raw_handle(read), OwnedHandle::from_raw_handle(write)))
        }
    }

    fn last_error() -> String {
        std::io::Error::last_os_error().to_string()
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn quoted(argument: &str) -> String {
        format!("\"{argument}\"")
    }

    /// Keeps the computer from sleeping until dropped. The screen may still
    /// turn off. Belongs to the thread that creates it.
    pub struct KeepAwake(());

    impl KeepAwake {
        pub fn new() -> Self {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            Self(())
        }
    }

    impl Drop for KeepAwake {
        fn drop(&mut self) {
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Windows returns the thread's previous request on every call.
        #[test]
        fn keep_awake_is_set_and_released() {
            let request = || unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            let awake = KeepAwake::new();
            assert_eq!(request() & ES_SYSTEM_REQUIRED, ES_SYSTEM_REQUIRED);
            drop(awake);

            drop(KeepAwake::new());
            assert_eq!(request() & ES_SYSTEM_REQUIRED, 0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use std::fs::File;
    use std::path::{Path, PathBuf};

    pub const SUPPORTED: bool = false;

    pub fn find_browser() -> Option<PathBuf> {
        None
    }

    pub fn profile_in_use(_profile: &Path) -> bool {
        false
    }

    pub fn launch(_program: &Path, _arguments: &[String]) -> Result<(File, File), String> {
        Err("Typing into a browser window isn't available on this platform yet.".into())
    }

    pub struct KeepAwake(());

    impl KeepAwake {
        pub fn new() -> Self {
            Self(())
        }
    }
}
