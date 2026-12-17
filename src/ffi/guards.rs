use std::ops::{Deref, DerefMut};
use crate::ffi::{core_foundation, iokit, mach};

pub struct CFGuard(pub *const std::ffi::c_void);

impl CFGuard {
    pub fn new(ptr: *const std::ffi::c_void) -> Self {
        Self(ptr)
    }

    pub fn null() -> Self {
        Self(std::ptr::null())
    }

    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    pub fn as_ptr(&self) -> *const std::ffi::c_void {
        self.0
    }

    pub fn as_mut_ptr(&mut self) -> *mut std::ffi::c_void {
        self.0 as *mut std::ffi::c_void
    }
}

impl Drop for CFGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { core_foundation::CFRelease(self.0) };
        }
    }
}

impl Deref for CFGuard {
    type Target = *const std::ffi::c_void;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for CFGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

pub struct IOObjectGuard(pub iokit::io_object_t);

impl IOObjectGuard {
    pub fn new(obj: iokit::io_object_t) -> Self {
        Self(obj)
    }

    pub fn null() -> Self {
        Self(0)
    }

    pub fn is_null(&self) -> bool {
        self.0 == 0
    }

    pub fn as_raw(&self) -> iokit::io_object_t {
        self.0
    }
}

impl Drop for IOObjectGuard {
    fn drop(&mut self) {
        if !self.is_null() {
            unsafe { iokit::IOObjectRelease(self.0) };
        }
    }
}

impl Deref for IOObjectGuard {
    type Target = iokit::io_object_t;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for IOObjectGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

pub struct MachVMGuard {
    pub address: libc::vm_address_t,
    pub size: libc::vm_size_t,
}

impl MachVMGuard {
    pub fn new(address: libc::vm_address_t, size: libc::vm_size_t) -> Self {
        Self { address, size }
    }

    pub fn null() -> Self {
        Self { address: 0, size: 0 }
    }

    pub fn is_null(&self) -> bool {
        self.address == 0
    }
}

impl Drop for MachVMGuard {
    fn drop(&mut self) {
        if !self.is_null() {
            unsafe { mach::vm_deallocate(mach::mach_task_self(), self.address, self.size) };
        }
    }
}

pub struct CFDictionaryGuard(pub *const std::ffi::c_void);

impl CFDictionaryGuard {
    pub fn new(ptr: *const std::ffi::c_void) -> Self {
        Self(ptr)
    }

    pub fn null() -> Self {
        Self(std::ptr::null())
    }
}

impl Drop for CFDictionaryGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { core_foundation::CFRelease(self.0) };
        }
    }
}

impl Deref for CFDictionaryGuard {
    type Target = *const std::ffi::c_void;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}