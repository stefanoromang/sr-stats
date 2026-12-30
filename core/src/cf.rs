//! Shared raw CoreFoundation and IOKit bindings. Do not edit from a reader module:
//! declare any extra symbol in that module's own extern block.
#![allow(non_upper_case_globals, non_camel_case_types, dead_code)]
use std::ffi::{CString, c_char, c_void};

pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFMutableDictionaryRef = *mut c_void;
pub type CFArrayRef = *const c_void;
pub type CFAllocatorRef = *const c_void;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type mach_port_t = u32;
pub type io_object_t = mach_port_t;
pub type io_iterator_t = io_object_t;
pub type io_connect_t = io_object_t;
pub type kern_return_t = i32;

pub const kCFStringEncodingUTF8: u32 = 0x0800_0100;
pub const kCFNumberSInt64Type: CFIndex = 4;
pub const kCFNumberDoubleType: CFIndex = 13;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub static kCFAllocatorDefault: CFAllocatorRef;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFNumberGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetTypeID() -> CFTypeID;
    pub fn CFDictionaryGetTypeID() -> CFTypeID;
    pub fn CFArrayGetTypeID() -> CFTypeID;
    pub fn CFStringCreateWithCString(a: CFAllocatorRef, s: *const c_char, enc: u32) -> CFStringRef;
    pub fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: CFIndex, enc: u32) -> u8;
    pub fn CFDictionaryGetValue(d: CFDictionaryRef, key: *const c_void) -> *const c_void;
    pub fn CFNumberGetValue(n: CFTypeRef, ty: CFIndex, out: *mut c_void) -> u8;
    pub fn CFBooleanGetValue(b: CFTypeRef) -> u8;
    pub fn CFArrayGetCount(a: CFArrayRef) -> CFIndex;
    pub fn CFArrayGetValueAtIndex(a: CFArrayRef, i: CFIndex) -> *const c_void;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    pub static kIOMainPortDefault: mach_port_t;
    pub fn IOServiceMatching(name: *const c_char) -> CFMutableDictionaryRef;
    pub fn IOServiceGetMatchingServices(main: mach_port_t, m: CFDictionaryRef, it: *mut io_iterator_t) -> kern_return_t;
    pub fn IOServiceGetMatchingService(main: mach_port_t, m: CFDictionaryRef) -> io_object_t;
    pub fn IOIteratorNext(it: io_iterator_t) -> io_object_t;
    pub fn IOObjectRelease(o: io_object_t) -> kern_return_t;
    pub fn IORegistryEntryCreateCFProperties(e: io_object_t, out: *mut CFMutableDictionaryRef, a: CFAllocatorRef, opts: u32) -> kern_return_t;
    pub fn IORegistryEntryCreateCFProperty(e: io_object_t, key: CFStringRef, a: CFAllocatorRef, opts: u32) -> CFTypeRef;
}

/// Owned CF object, released on drop.
pub struct Cf(pub CFTypeRef);
impl Drop for Cf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) }
        }
    }
}

pub fn cfstr(s: &str) -> Cf {
    let c = CString::new(s).unwrap_or_default();
    Cf(unsafe { CFStringCreateWithCString(kCFAllocatorDefault, c.as_ptr(), kCFStringEncodingUTF8) })
}

/// Borrowed value for `key`, or null. `d` must be a valid CFDictionary.
pub unsafe fn dict_get(d: CFDictionaryRef, key: &str) -> CFTypeRef {
    if d.is_null() {
        return std::ptr::null();
    }
    let k = cfstr(key);
    unsafe { CFDictionaryGetValue(d, k.0) }
}

pub unsafe fn to_i64(v: CFTypeRef) -> Option<i64> {
    if v.is_null() || unsafe { CFGetTypeID(v) != CFNumberGetTypeID() } {
        return None;
    }
    let mut n = 0i64;
    (unsafe { CFNumberGetValue(v, kCFNumberSInt64Type, &mut n as *mut i64 as *mut c_void) } != 0).then_some(n)
}

pub unsafe fn to_f64(v: CFTypeRef) -> Option<f64> {
    if v.is_null() || unsafe { CFGetTypeID(v) != CFNumberGetTypeID() } {
        return None;
    }
    let mut n = 0f64;
    (unsafe { CFNumberGetValue(v, kCFNumberDoubleType, &mut n as *mut f64 as *mut c_void) } != 0).then_some(n)
}

pub unsafe fn to_bool(v: CFTypeRef) -> Option<bool> {
    if v.is_null() || unsafe { CFGetTypeID(v) != CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(v) } != 0)
}

/// First byte of a CFData value (device-tree strings such as cluster-type are stored as data).
pub unsafe fn first_byte(v: CFTypeRef) -> Option<u8> {
    unsafe extern "C" {
        fn CFDataGetTypeID() -> CFTypeID;
        fn CFDataGetLength(d: CFTypeRef) -> CFIndex;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
    }
    if v.is_null() || unsafe { CFGetTypeID(v) != CFDataGetTypeID() } || unsafe { CFDataGetLength(v) } < 1 {
        return None;
    }
    Some(unsafe { *CFDataGetBytePtr(v) })
}

pub unsafe fn to_string(v: CFTypeRef) -> Option<String> {
    if v.is_null() || unsafe { CFGetTypeID(v) != CFStringGetTypeID() } {
        return None;
    }
    let mut buf = [0 as c_char; 256];
    if unsafe { CFStringGetCString(v, buf.as_mut_ptr(), buf.len() as CFIndex, kCFStringEncodingUTF8) } == 0 {
        return None;
    }
    Some(unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned())
}
