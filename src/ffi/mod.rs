pub mod core_foundation;
pub mod guards;
pub mod io_report;
pub mod iokit;
pub mod mach;
pub mod smc;

use libc::c_char;
use std::ffi::{CStr, CString};

pub use crate::ffi::core_foundation::*;

pub unsafe fn cf_string_to_string(cf_str: *const std::ffi::c_void) -> Option<String> {
    if cf_str.is_null()
        || core_foundation::CFGetTypeID(cf_str) != core_foundation::CFStringGetTypeID()
    {
        return None;
    }
    let len = core_foundation::CFStringGetLength(cf_str as *const std::ffi::c_void);
    if len == 0 {
        return Some(String::new());
    }
    let max_size = core_foundation::CFStringGetMaximumSizeForEncoding(
        len,
        core_foundation::kCFStringEncodingUTF8,
    );
    let mut buffer = vec![0u8; max_size as usize + 1];
    let success = core_foundation::CFStringGetCString(
        cf_str as *const std::ffi::c_void,
        buffer.as_mut_ptr() as *mut c_char,
        buffer.len() as core_foundation::CFIndex,
        core_foundation::kCFStringEncodingUTF8,
    );
    if !success {
        return None;
    }
    CStr::from_ptr(buffer.as_ptr() as *const c_char)
        .to_str()
        .ok()
        .map(|s| s.to_string())
}

pub unsafe fn cf_number_to_u64(cf_num: *const std::ffi::c_void) -> Option<u64> {
    if cf_num.is_null()
        || core_foundation::CFGetTypeID(cf_num) != core_foundation::CFNumberGetTypeID()
    {
        return None;
    }
    let mut value: u64 = 0;
    let success = core_foundation::CFNumberGetValue(
        cf_num as *const std::ffi::c_void,
        core_foundation::kCFNumberSInt64Type,
        &mut value as *mut u64 as *mut std::ffi::c_void,
    );
    if !success {
        let mut value64: i64 = 0;
        let success = core_foundation::CFNumberGetValue(
            cf_num as *const std::ffi::c_void,
            core_foundation::kCFNumberSInt64Type,
            &mut value64 as *mut i64 as *mut std::ffi::c_void,
        );
        if success {
            return Some(value64 as u64);
        }
        let mut value32: u32 = 0;
        let success = core_foundation::CFNumberGetValue(
            cf_num as *const std::ffi::c_void,
            core_foundation::kCFNumberSInt32Type,
            &mut value32 as *mut u32 as *mut std::ffi::c_void,
        );
        if success {
            return Some(value32 as u64);
        }
        return None;
    }
    Some(value)
}

pub unsafe fn cf_number_to_f64(cf_num: *const std::ffi::c_void) -> Option<f64> {
    if cf_num.is_null()
        || core_foundation::CFGetTypeID(cf_num) != core_foundation::CFNumberGetTypeID()
    {
        return None;
    }
    let mut value: f64 = 0.0;
    let success = core_foundation::CFNumberGetValue(
        cf_num as *const std::ffi::c_void,
        core_foundation::kCFNumberFloat64Type,
        &mut value as *mut f64 as *mut std::ffi::c_void,
    );
    if !success {
        let mut value32: f32 = 0.0;
        let success = core_foundation::CFNumberGetValue(
            cf_num as *const std::ffi::c_void,
            core_foundation::kCFNumberFloat32Type,
            &mut value32 as *mut f32 as *mut std::ffi::c_void,
        );
        if success {
            return Some(value32 as f64);
        }
        return None;
    }
    Some(value)
}

pub unsafe fn cf_number_to_bool(cf_num: *const std::ffi::c_void) -> Option<bool> {
    if cf_num.is_null() {
        return None;
    }
    if core_foundation::CFGetTypeID(cf_num) == core_foundation::CFBooleanGetTypeID() {
        return Some(core_foundation::CFBooleanGetValue(cf_num));
    }
    if core_foundation::CFGetTypeID(cf_num) != core_foundation::CFNumberGetTypeID() {
        return None;
    }
    let mut value: i32 = 0;
    let success = core_foundation::CFNumberGetValue(
        cf_num as *const std::ffi::c_void,
        core_foundation::kCFNumberSInt32Type,
        &mut value as *mut i32 as *mut std::ffi::c_void,
    );
    if !success {
        return None;
    }
    Some(value != 0)
}

pub unsafe fn cf_dict_get_value(
    dict: *const std::ffi::c_void,
    key: &str,
) -> Option<*const std::ffi::c_void> {
    if dict.is_null()
        || core_foundation::CFGetTypeID(dict) != core_foundation::CFDictionaryGetTypeID()
    {
        return None;
    }
    let key_c = CString::new(key).ok()?;
    let key_cf = core_foundation::CFStringCreateWithCString(
        core_foundation::kCFAllocatorDefault,
        key_c.as_ptr(),
        core_foundation::kCFStringEncodingUTF8,
    );
    if key_cf.is_null() {
        return None;
    }
    let value = core_foundation::CFDictionaryGetValue(dict as *const std::ffi::c_void, key_cf);
    core_foundation::CFRelease(key_cf);
    if value.is_null() {
        None
    } else {
        Some(value)
    }
}

pub unsafe fn cf_dict_get_string(dict: *const std::ffi::c_void, key: &str) -> Option<String> {
    cf_dict_get_value(dict, key).and_then(|v| cf_string_to_string(v))
}

pub unsafe fn cf_dict_get_u64(dict: *const std::ffi::c_void, key: &str) -> Option<u64> {
    cf_dict_get_value(dict, key).and_then(|v| cf_number_to_u64(v))
}

pub unsafe fn cf_dict_get_f64(dict: *const std::ffi::c_void, key: &str) -> Option<f64> {
    cf_dict_get_value(dict, key).and_then(|v| cf_number_to_f64(v))
}

pub unsafe fn cf_dict_get_bool(dict: *const std::ffi::c_void, key: &str) -> Option<bool> {
    cf_dict_get_value(dict, key).and_then(|v| cf_number_to_bool(v))
}

pub(crate) fn parse_property_list(bytes: &[u8]) -> Option<guards::CFGuard> {
    let data = guards::CFGuard::new(unsafe {
        CFDataCreate(kCFAllocatorDefault, bytes.as_ptr(), bytes.len() as CFIndex)
    });
    if data.is_null() {
        return None;
    }
    let plist = guards::CFGuard::new(unsafe {
        CFPropertyListCreateWithData(
            kCFAllocatorDefault,
            *data,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    });
    (!plist.is_null()).then_some(plist)
}

pub const kIOMainPortDefault: libc::mach_port_t = 0;
