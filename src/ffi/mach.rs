use libc::{c_int, c_uint, mach_port_t, vm_address_t, vm_size_t, kern_return_t, natural_t};

pub type mach_natural_t = natural_t;
pub type mach_integer_t = c_int;
pub type mach_msg_type_number_t = c_uint;

pub const KERN_SUCCESS: kern_return_t = 0;
pub const MACH_PORT_NULL: mach_port_t = 0;

pub const PROCESSOR_CPU_LOAD_INFO: c_int = 2;
pub const HOST_VM_INFO64: c_int = 4;
pub const HOST_CPU_LOAD_INFO: c_int = 3;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct processor_cpu_load_info {
    pub cpu_ticks: [mach_natural_t; 4],
}

impl processor_cpu_load_info {
    pub const CPU_STATE_USER: usize = 0;
    pub const CPU_STATE_SYSTEM: usize = 1;
    pub const CPU_STATE_IDLE: usize = 2;
    pub const CPU_STATE_NICE: usize = 3;
}

#[repr(C, align(8))]
#[derive(Debug, Clone, Copy, Default)]
pub struct vm_statistics64 {
    pub free_count: mach_natural_t,
    pub active_count: mach_natural_t,
    pub inactive_count: mach_natural_t,
    pub wire_count: mach_natural_t,
    pub zero_fill_count: u64,
    pub reactivations: u64,
    pub pageins: u64,
    pub pageouts: u64,
    pub faults: u64,
    pub cow_faults: u64,
    pub lookups: u64,
    pub hits: u64,
    pub purges: u64,
    pub purgeable_count: mach_natural_t,
    pub speculative_count: mach_natural_t,
    pub decompressions: u64,
    pub compressions: u64,
    pub swapins: u64,
    pub swapouts: u64,
    pub compressor_page_count: mach_natural_t,
    pub throttled_count: mach_natural_t,
    pub external_page_count: mach_natural_t,
    pub internal_page_count: mach_natural_t,
    pub total_uncompressed_pages_in_compressor: u64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct host_cpu_load_info {
    pub cpu_ticks: [mach_natural_t; 4],
}

extern "C" {
    pub fn mach_host_self() -> mach_port_t;
    pub fn mach_task_self() -> mach_port_t;
    pub fn mach_port_deallocate(task: mach_port_t, name: mach_port_t) -> kern_return_t;
    pub fn vm_deallocate(target_task: mach_port_t, address: vm_address_t, size: vm_size_t) -> kern_return_t;
    pub fn host_page_size(host: mach_port_t, page_size: *mut vm_size_t) -> kern_return_t;
    pub fn host_processor_info(
        host: mach_port_t,
        flavor: c_int,
        out_processor_count: *mut mach_natural_t,
        out_processor_info: *mut *mut mach_natural_t,
        out_processor_infoCnt: *mut mach_msg_type_number_t,
    ) -> kern_return_t;
    pub fn host_statistics64(
        host: mach_port_t,
        flavor: c_int,
        host_info: *mut mach_natural_t,
        host_infoCnt: *mut mach_msg_type_number_t,
    ) -> kern_return_t;
}

#[inline]
pub unsafe fn mach_port_deallocate_safe(task: mach_port_t, name: mach_port_t) {
    if name != MACH_PORT_NULL {
        mach_port_deallocate(task, name);
    }
}