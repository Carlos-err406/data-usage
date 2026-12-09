//! Native template-image title; no separate icon slot or width change.
use std::ffi::{CStr, CString, c_char};

unsafe extern "C" {
    fn data_usage_title_image(text: *const c_char, throttled: bool) -> *mut c_char;
}

pub fn render(text: &str, throttled: bool) -> Option<String> {
    let text = CString::new(text).ok()?;
    // The native function owns its autorelease pool and returns a malloc buffer.
    unsafe {
        let encoded = data_usage_title_image(text.as_ptr(), throttled);
        if encoded.is_null() {
            return None;
        }
        let result = CStr::from_ptr(encoded).to_string_lossy().into_owned();
        libc::free(encoded.cast());
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_changes_pixels_without_changing_canvas() {
        // PNG signature + IHDR length/type + 160 x 44 pixel dimensions.
        const HEADER: &str = "iVBORw0KGgoAAAANSUhEUgAAAKAAAAAs";
        for text in ["↓101K ↑ 13K", "↓   0 ↑   0", "↓999T ↑1.2M", "↓   – ↑   –"]
        {
            let off = render(text, false).expect("render unthrottled title");
            let on = render(text, true).expect("render throttled title");
            assert!(off.starts_with(HEADER));
            assert!(on.starts_with(HEADER));
            assert_ne!(off, on, "badge must be visible for {text}");
        }
    }
}
