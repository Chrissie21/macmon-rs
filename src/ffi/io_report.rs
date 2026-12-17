use libc::{c_void, c_int, c_char, uint32_t, uint64_t, size_t, kern_return_t};

pub type IOReportChannelRef = *const c_void;
pub type IOReportGroupRef = *const c_void;
pub type IOReportSubscriptionRef = *const c_void;
pub type IOReportSamplesRef = *const c_void;

pub const kIOReportChannelTypeInteger: uint32_t = 0;
pub const kIOReportChannelTypeFloat: uint32_t = 1;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct IOReportChannelInfo {
    pub channelID: uint32_t,
    pub channelType: uint32_t,
    pub channelUnit: *const c_char,
    pub channelName: *const c_char,
    pub channelGroup: *const c_char,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct IOReportGroupInfo {
    pub groupID: uint32_t,
    pub groupName: *const c_char,
    pub groupDescription: *const c_char,
}

extern "C" {
    pub fn IOReportCopyChannelsInGroup(
        group: *const c_char,
        channels: *mut *mut IOReportChannelRef,
        channelCount: *mut uint32_t,
    ) -> kern_return_t;
    pub fn IOReportCreateSubscription(
        channels: *const IOReportChannelRef,
        channelCount: uint32_t,
        subscription: *mut IOReportSubscriptionRef,
    ) -> kern_return_t;
    pub fn IOReportCreateSamples(
        subscription: IOReportSubscriptionRef,
        samples: *mut IOReportSamplesRef,
    ) -> kern_return_t;
    pub fn IOReportCreateSamplesDelta(
        subscription: IOReportSubscriptionRef,
        previousSamples: IOReportSamplesRef,
        currentSamples: IOReportSamplesRef,
        deltaSamples: *mut IOReportSamplesRef,
    ) -> kern_return_t;
    pub fn IOReportSimpleGetIntegerValue(
        samples: IOReportSamplesRef,
        channelID: uint32_t,
        value: *mut uint64_t,
    ) -> kern_return_t;
    pub fn IOReportSimpleGetFloatValue(
        samples: IOReportSamplesRef,
        channelID: uint32_t,
        value: *mut f64,
    ) -> kern_return_t;
    pub fn IOReportRelease(object: *const c_void) -> kern_return_t;
}

pub struct IOReporter {
    handle: *mut c_void,
}

unsafe impl Send for IOReporter {}
unsafe impl Sync for IOReporter {}

impl IOReporter {
    pub fn new() -> Option<Self> {
        unsafe {
            let handle = libc::dlopen(
                b"/usr/lib/libIOReport.dylib\0".as_ptr() as *const c_char,
                libc::RTLD_LAZY | libc::RTLD_LOCAL,
            );
            if handle.is_null() {
                return None;
            }
            Some(Self { handle })
        }
    }

    pub fn copy_channels_in_group(
        &self,
        group: &str,
    ) -> Result<(Vec<IOReportChannelRef>, u32), kern_return_t> {
        let group_c = std::ffi::CString::new(group).unwrap();
        let mut channels: *mut IOReportChannelRef = std::ptr::null_mut();
        let mut count: uint32_t = 0;
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(*const c_char, *mut *mut IOReportChannelRef, *mut uint32_t) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportCopyChannelsInGroup\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(group_c.as_ptr(), &mut channels, &mut count),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        let vec = unsafe { std::slice::from_raw_parts(channels, count as usize).to_vec() };
        Ok((vec, count))
    }

    pub fn create_subscription(
        &self,
        channels: &[IOReportChannelRef],
    ) -> Result<IOReportSubscriptionRef, kern_return_t> {
        let mut sub: IOReportSubscriptionRef = std::ptr::null_mut();
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(*const IOReportChannelRef, uint32_t, *mut IOReportSubscriptionRef) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportCreateSubscription\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(channels.as_ptr(), channels.len() as u32, &mut sub),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        Ok(sub)
    }

    pub fn create_samples(
        &self,
        subscription: IOReportSubscriptionRef,
    ) -> Result<IOReportSamplesRef, kern_return_t> {
        let mut samples: IOReportSamplesRef = std::ptr::null_mut();
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(IOReportSubscriptionRef, *mut IOReportSamplesRef) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportCreateSamples\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(subscription, &mut samples),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        Ok(samples)
    }

    pub fn create_samples_delta(
        &self,
        subscription: IOReportSubscriptionRef,
        prev: IOReportSamplesRef,
        curr: IOReportSamplesRef,
    ) -> Result<IOReportSamplesRef, kern_return_t> {
        let mut delta: IOReportSamplesRef = std::ptr::null_mut();
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(IOReportSubscriptionRef, IOReportSamplesRef, IOReportSamplesRef, *mut IOReportSamplesRef) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportCreateSamplesDelta\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(subscription, prev, curr, &mut delta),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        Ok(delta)
    }

    pub fn get_integer_value(
        &self,
        samples: IOReportSamplesRef,
        channel_id: u32,
    ) -> Result<u64, kern_return_t> {
        let mut value: u64 = 0;
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(IOReportSamplesRef, uint32_t, *mut uint64_t) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportSimpleGetIntegerValue\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(samples, channel_id, &mut value),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        Ok(value)
    }

    pub fn get_float_value(
        &self,
        samples: IOReportSamplesRef,
        channel_id: u32,
    ) -> Result<f64, kern_return_t> {
        let mut value: f64 = 0.0;
        let kr = unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(IOReportSamplesRef, uint32_t, *mut f64) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportSimpleGetFloatValue\0".as_ptr() as *const c_char));
            match fn_ptr {
                Some(f) => f(samples, channel_id, &mut value),
                None => -1,
            }
        };
        if kr != 0 {
            return Err(kr);
        }
        Ok(value)
    }

    pub fn release(&self, object: *const c_void) {
        unsafe {
            let fn_ptr: Option<unsafe extern "C" fn(*const c_void) -> kern_return_t> =
                std::mem::transmute(libc::dlsym(self.handle, b"IOReportRelease\0".as_ptr() as *const c_char));
            if let Some(f) = fn_ptr {
                f(object);
            }
        }
    }
}

impl Drop for IOReporter {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { libc::dlclose(self.handle) };
        }
    }
}