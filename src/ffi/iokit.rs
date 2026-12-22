use libc::{c_char, c_int, c_void, kern_return_t, mach_port_t, size_t, uint32_t};

pub type io_object_t = mach_port_t;
pub type io_service_t = io_object_t;
pub type io_iterator_t = io_object_t;
pub type io_registry_entry_t = io_object_t;
pub type io_connect_t = mach_port_t;
pub type IOOptionBits = uint32_t;

pub const kIOReturnSuccess: kern_return_t = 0;
pub const kIOReturnError: kern_return_t = -1;
pub const kIOReturnBadArgument: kern_return_t = -2;
pub const kIOReturnNoMemory: kern_return_t = -3;
pub const kIOReturnNoResources: kern_return_t = -4;
pub const kIOReturnNotFound: kern_return_t = -5;

extern "C" {
    pub fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    pub fn IOServiceGetMatchingServices(
        masterPort: mach_port_t,
        matching: *mut c_void,
        existing: *mut io_iterator_t,
    ) -> kern_return_t;
    pub fn IOIteratorNext(iterator: io_iterator_t) -> io_object_t;
    pub fn IOObjectRelease(object: io_object_t) -> kern_return_t;
    pub fn IOServiceOpen(
        service: io_service_t,
        owning_task: mach_port_t,
        kind: u32,
        connection: *mut io_connect_t,
    ) -> kern_return_t;
    pub fn IOServiceClose(connection: io_connect_t) -> kern_return_t;
    pub fn IOConnectCallStructMethod(
        connection: io_connect_t,
        selector: u32,
        input: *const c_void,
        input_size: size_t,
        output: *mut c_void,
        output_size: *mut size_t,
    ) -> kern_return_t;
    pub fn IOObjectRetain(object: io_object_t) -> kern_return_t;
    pub fn IORegistryEntryCreateCFProperty(
        entry: io_registry_entry_t,
        key: *const c_void,
        allocator: *const c_void,
        options: IOOptionBits,
    ) -> *const c_void;
    pub fn IORegistryEntryCreateCFProperties(
        entry: io_registry_entry_t,
        properties: *mut *mut c_void,
        allocator: *const c_void,
        options: IOOptionBits,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetParentEntry(
        entry: io_registry_entry_t,
        plane: *const c_char,
        parent: *mut io_registry_entry_t,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetName(entry: io_registry_entry_t, name: *mut c_char) -> kern_return_t;
    pub fn IORegistryEntryGetNameInPlane(
        entry: io_registry_entry_t,
        plane: *const c_char,
        name: *mut c_char,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetProperty(
        entry: io_registry_entry_t,
        propertyName: *const c_char,
        buffer: *mut c_void,
        size: *mut size_t,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetChildIterator(
        entry: io_registry_entry_t,
        plane: *const c_char,
        iterator: *mut io_iterator_t,
    ) -> kern_return_t;
    pub fn IORegistryEntryGetPath(
        entry: io_registry_entry_t,
        plane: *const c_char,
        path: *mut c_char,
    ) -> kern_return_t;
    pub fn IOServiceGetMatchingService(
        masterPort: mach_port_t,
        matching: *mut c_void,
    ) -> io_service_t;
    pub fn IOServiceAddMatchingNotification(
        notifyPort: mach_port_t,
        notificationType: *const c_char,
        matching: *mut c_void,
        existing: *mut io_iterator_t,
    ) -> kern_return_t;
    pub fn IOPMCopyCPUPowerStatus(
        cpu_power_status: *mut crate::ffi::core_foundation::CFDictionaryRef,
    ) -> kern_return_t;
}

pub const kIOServicePlane: *const c_char = b"IOService\0".as_ptr() as *const c_char;
pub const kIOPowerPlane: *const c_char = b"IOPower\0".as_ptr() as *const c_char;
pub const kIODeviceTreePlane: *const c_char = b"IODeviceTree\0".as_ptr() as *const c_char;

pub const kIOClassKey: *const c_char = b"IOClass\0".as_ptr() as *const c_char;
pub const kIONameKey: *const c_char = b"IOName\0".as_ptr() as *const c_char;
pub const kIOProviderClassKey: *const c_char = b"IOProviderClass\0".as_ptr() as *const c_char;
pub const kIOParentEntryKey: *const c_char = b"IOParentEntry\0".as_ptr() as *const c_char;
pub const kIOChildIndexKey: *const c_char = b"IOChildIndex\0".as_ptr() as *const c_char;
pub const kIORegistryEntryNameKey: *const c_char =
    b"IORegistryEntryName\0".as_ptr() as *const c_char;
