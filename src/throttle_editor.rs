use std::ffi::{CStr, CString, c_char};

unsafe extern "C" {
    fn data_usage_throttle_editor(
        initial: *const c_char,
        apply: unsafe extern "C" fn(*const c_char, *mut c_char, usize) -> bool,
    );
}

pub fn open() -> Result<(), String> {
    std::fs::create_dir_all(crate::store::data_dir()).map_err(|e| e.to_string())?;
    let _lock = crate::lock::acquire_named("throttle-editor.lock")
        .ok_or("The throttle editor is already open, or its lock could not be acquired.")?;
    let shape = crate::throttle::editor_initial();
    let initial = CString::new(crate::throttle::editor_values(shape)).unwrap();
    // Called from the CLI main thread. Native UI keeps all pointers within this call.
    unsafe { data_usage_throttle_editor(initial.as_ptr(), apply) };
    Ok(())
}

unsafe extern "C" fn apply(input: *const c_char, error: *mut c_char, capacity: usize) -> bool {
    let input = unsafe { CStr::from_ptr(input) }.to_string_lossy();
    match crate::throttle::apply_editor_values(&input) {
        Ok(()) => true,
        Err(message) => {
            if capacity > 0 {
                // Do not cut through a UTF-8 character at the FFI buffer boundary.
                let mut end = message.len().min(capacity - 1);
                while !message.is_char_boundary(end) {
                    end -= 1;
                }
                unsafe {
                    std::ptr::copy_nonoverlapping(message.as_ptr(), error.cast(), end);
                    *error.add(end) = 0;
                }
            }
            false
        }
    }
}
