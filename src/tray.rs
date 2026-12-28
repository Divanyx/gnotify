//! Spotify links to three tray libraries for a single icon that GNOME does not
//! show. Where they are not installed, this answers for them with an empty
//! object, which saves loading them.

use std::ffi::{c_char, c_int, c_void};

#[link(name = "gobject-2.0")]
unsafe extern "C" {
    fn g_object_new(kind: usize, first: *const c_char, ...) -> *mut c_void;
}

const G_TYPE_OBJECT: usize = 20 << 2;

#[unsafe(no_mangle)]
pub extern "C" fn app_indicator_new_with_path(_: *const c_char, _: *const c_char, _: c_int, _: *const c_char) -> *mut c_void {
    unsafe { g_object_new(G_TYPE_OBJECT, std::ptr::null()) }
}

#[unsafe(no_mangle)]
pub extern "C" fn app_indicator_set_menu(_: *mut c_void, _: *mut c_void) {}

#[unsafe(no_mangle)]
pub extern "C" fn app_indicator_set_status(_: *mut c_void, _: c_int) {}
