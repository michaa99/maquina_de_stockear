#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const SW_RESTORE: i32 = 9;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(
            lp_mutex_attributes: *mut c_void,
            b_initial_owner: i32,
            lp_name: *const u16,
        ) -> isize;
        fn GetLastError() -> u32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> *mut c_void;
        fn ShowWindow(h_wnd: *mut c_void, n_cmd_show: i32) -> i32;
        fn SetForegroundWindow(h_wnd: *mut c_void) -> i32;
    }

    pub struct SingleInstanceGuard(isize);

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    pub fn try_acquire(mutex_name: &str) -> Option<SingleInstanceGuard> {
        let wide: Vec<u16> = mutex_name.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let handle = CreateMutexW(null_mut(), 0, wide.as_ptr());
            if handle == 0 {
                // Fail-open so OS quirks never prevent launching the app.
                return Some(SingleInstanceGuard(0));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                let _ = CloseHandle(handle);
                return None;
            }
            Some(SingleInstanceGuard(handle))
        }
    }

    pub fn focus_existing_window(window_title: &str) {
        let wide: Vec<u16> = window_title
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let hwnd = FindWindowW(null(), wide.as_ptr());
            if !hwnd.is_null() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub struct SingleInstanceGuard;

    pub fn try_acquire(_mutex_name: &str) -> Option<SingleInstanceGuard> {
        Some(SingleInstanceGuard)
    }

    pub fn focus_existing_window(_window_title: &str) {}
}

pub use platform::{focus_existing_window, try_acquire, SingleInstanceGuard};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_blocks_second_acquire_and_releases_on_drop() {
        let name = format!("Local\\maquina_stockear_test_{}", crate::db::new_id());
        let first = try_acquire(&name);
        assert!(first.is_some(), "first acquire must succeed");

        #[cfg(windows)]
        {
            let second = try_acquire(&name);
            assert!(second.is_none(), "second acquire while held must fail");
        }

        drop(first);

        let third = try_acquire(&name);
        assert!(third.is_some(), "acquire after drop must succeed");
    }
}
