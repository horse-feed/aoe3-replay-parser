//! The parser as WebAssembly, for web pages and any language with a WebAssembly runtime. It imports nothing.
//!
//! `alloc(n)` reserves n bytes for the caller to copy the file into. `parse(ptr, n)`
//! takes that buffer over and returns 1, or 0 with an error message as the result.
//! `summary()` and `full()` then pick what `result_ptr()` and `result_len()` point
//! at: UTF-8 JSON. One replay is kept at a time.

use aoe3_parser::types::ReplayData;
use std::cell::RefCell;

#[derive(Default)]
struct State {
    replay: Option<ReplayData>,
    result: Vec<u8>,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` must come from `alloc(len)` and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn parse(ptr: *mut u8, len: usize) -> u32 {
    let file = Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len));
    STATE.with_borrow_mut(|s| match aoe3_parser::parse_bytes(&file) {
        Ok(replay) => {
            s.replay = Some(replay);
            1
        }
        Err(e) => {
            *s = State { replay: None, result: e.to_string().into_bytes() };
            0
        }
    })
}

/// The replay in short, the same as `aoe3_parser --summary`.
#[no_mangle]
pub extern "C" fn summary() {
    STATE.with_borrow_mut(|s| {
        let Some(r) = &s.replay else { return };
        s.result = aoe3_parser::summary::summary(r).to_string().into_bytes();
    })
}

/// The whole parse, the same as `aoe3_parser --json`.
#[no_mangle]
pub extern "C" fn full() {
    STATE.with_borrow_mut(|s| {
        if let Some(r) = &s.replay {
            s.result = serde_json::to_vec(r).unwrap_or_default();
        }
    })
}

#[no_mangle]
pub extern "C" fn result_ptr() -> *const u8 {
    STATE.with_borrow(|s| s.result.as_ptr())
}

#[no_mangle]
pub extern "C" fn result_len() -> usize {
    STATE.with_borrow(|s| s.result.len())
}
