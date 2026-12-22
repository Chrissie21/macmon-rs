use libc::{c_char, c_int, c_long, c_uint, c_ulong, c_void, int32_t, int64_t, size_t};

pub type CFIndex = c_long;
pub type CFTypeID = c_ulong;
pub type CFStringEncoding = c_uint;
pub type CFAllocatorRef = *const c_void;
pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFNumberRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFArrayRef = *const c_void;
pub type CFBooleanRef = *const c_void;
pub type CFDataRef = *const c_void;

pub const kCFAllocatorDefault: CFAllocatorRef = std::ptr::null();
pub const kCFStringEncodingUTF8: CFStringEncoding = 0x08000100;

pub const kCFNumberSInt8Type: c_int = 1;
pub const kCFNumberSInt16Type: c_int = 2;
pub const kCFNumberSInt32Type: c_int = 3;
pub const kCFNumberSInt64Type: c_int = 4;
pub const kCFNumberFloat32Type: c_int = 5;
pub const kCFNumberFloat64Type: c_int = 6;
pub const kCFNumberCharType: c_int = 7;
pub const kCFNumberShortType: c_int = 8;
pub const kCFNumberIntType: c_int = 9;
pub const kCFNumberLongType: c_int = 10;
pub const kCFNumberLongLongType: c_int = 11;
pub const kCFNumberFloatType: c_int = 12;
pub const kCFNumberDoubleType: c_int = 13;
pub const kCFNumberCFIndexType: c_int = 14;
pub const kCFNumberNSIntegerType: c_int = 15;
pub const kCFNumberCGFloatType: c_int = 16;
pub const kCFNumberMaxType: c_int = 17;

pub const kCFBooleanTrue: CFBooleanRef = 1 as *const c_void;
pub const kCFBooleanFalse: CFBooleanRef = 0 as *const c_void;

extern "C" {
    pub static kCFPreferencesAnyApplication: CFStringRef;
    pub static kCFPreferencesCurrentUser: CFStringRef;
    pub static kCFPreferencesAnyHost: CFStringRef;
    pub fn CFPreferencesCopyValue(
        key: CFStringRef,
        application_id: CFStringRef,
        user_name: CFStringRef,
        host_name: CFStringRef,
    ) -> CFTypeRef;
    pub fn CFEqual(first: CFTypeRef, second: CFTypeRef) -> bool;
    pub fn CFArrayGetTypeID() -> CFTypeID;
    pub fn CFDataCreate(allocator: CFAllocatorRef, bytes: *const u8, length: CFIndex) -> CFDataRef;
    pub fn CFPropertyListCreateWithData(
        allocator: CFAllocatorRef,
        data: CFDataRef,
        options: c_ulong,
        format: *mut c_long,
        error: *mut CFTypeRef,
    ) -> CFTypeRef;
    pub fn CFDataGetTypeID() -> CFTypeID;
    pub fn CFDictionaryGetTypeID() -> CFTypeID;
    pub fn CFNumberGetTypeID() -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFStringCreateWithCString(
        alloc: CFAllocatorRef,
        cStr: *const c_char,
        encoding: CFStringEncoding,
    ) -> CFStringRef;
    pub fn CFStringGetCString(
        theString: CFStringRef,
        buffer: *mut c_char,
        bufferSize: CFIndex,
        encoding: CFStringEncoding,
    ) -> bool;
    pub fn CFStringGetLength(theString: CFStringRef) -> CFIndex;
    pub fn CFStringGetMaximumSizeForEncoding(
        length: CFIndex,
        encoding: CFStringEncoding,
    ) -> CFIndex;
    pub fn CFNumberGetValue(number: CFNumberRef, theType: c_int, valuePtr: *mut c_void) -> bool;
    pub fn CFNumberGetType(number: CFNumberRef) -> c_int;
    pub fn CFDictionaryGetValue(theDict: CFDictionaryRef, key: *const c_void) -> *const c_void;
    pub fn CFDictionaryGetCount(theDict: CFDictionaryRef) -> CFIndex;
    pub fn CFDictionaryGetKeysAndValues(
        theDict: CFDictionaryRef,
        keys: *mut *const c_void,
        values: *mut *const c_void,
    );
    pub fn CFArrayGetCount(theArray: CFArrayRef) -> CFIndex;
    pub fn CFArrayGetValueAtIndex(theArray: CFArrayRef, idx: CFIndex) -> *const c_void;
    pub fn CFDataGetBytePtr(theData: CFDataRef) -> *const u8;
    pub fn CFDataGetLength(theData: CFDataRef) -> CFIndex;
    pub fn CFBooleanGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetValue(boolean: CFBooleanRef) -> bool;
    pub fn CFGetRetainCount(cf: CFTypeRef) -> CFIndex;
}
