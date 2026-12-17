use crate::ffi::guards::IOObjectGuard;
use crate::ffi::{iokit, kIOMainPortDefault, mach};
use std::mem::{offset_of, size_of};

const READ_KEY: u8 = 5;
const READ_KEY_INFO: u8 = 9;
const HANDLE_SMC_REQUEST: u32 = 2;

#[repr(C)]
#[derive(Default)]
struct Packet {
    key: u32,
    reserved: [u8; 24],
    size: u32,
    data_type: u32,
    attributes: u8,
    metadata_padding: [u8; 3],
    result: u8,
    status: u8,
    command: u8,
    command_padding: u8,
    index: u32,
    bytes: [u8; 32],
}

const _: () = assert!(size_of::<Packet>() == 80);
const _: () = assert!(offset_of!(Packet, size) == 28);
const _: () = assert!(offset_of!(Packet, command) == 42);
const _: () = assert!(offset_of!(Packet, bytes) == 48);

pub struct Smc(iokit::io_connect_t);

#[derive(Clone, Copy)]
pub struct SensorKey {
    code: u32,
    size: u32,
    data_type: [u8; 4],
}

impl Smc {
    pub fn open() -> Option<Self> {
        let matching = unsafe { iokit::IOServiceMatching(c"AppleSMC".as_ptr()) };
        if matching.is_null() {
            return None;
        }
        let service = IOObjectGuard::new(unsafe {
            iokit::IOServiceGetMatchingService(kIOMainPortDefault, matching)
        });
        if service.is_null() {
            return None;
        }
        let mut connection = 0;
        let status =
            unsafe { iokit::IOServiceOpen(*service, mach::mach_task_self(), 0, &mut connection) };
        (status == iokit::kIOReturnSuccess && connection != 0).then_some(Self(connection))
    }

    pub fn key(&self, name: [u8; 4]) -> Option<SensorKey> {
        let code = u32::from_be_bytes(name);
        let reply = self.exchange(&Packet {
            key: code,
            command: READ_KEY_INFO,
            ..Packet::default()
        })?;
        let data_type = reply.data_type.to_be_bytes();
        match (&data_type, reply.size) {
            (b"sp78" | b"fpe2", 2) | (b"ui8 ", 1) | (b"flt ", 4) => Some(SensorKey {
                code,
                size: reply.size,
                data_type,
            }),
            _ => None,
        }
    }

    pub fn read(&self, key: SensorKey) -> Option<f64> {
        let reply = self.exchange(&Packet {
            key: key.code,
            size: key.size,
            command: READ_KEY,
            ..Packet::default()
        })?;
        let bytes = reply.bytes;
        let value = match &key.data_type {
            b"sp78" => f64::from(i16::from_be_bytes([bytes[0], bytes[1]])) / 256.0,
            b"fpe2" => f64::from(u16::from_be_bytes([bytes[0], bytes[1]])) / 4.0,
            b"ui8 " => f64::from(bytes[0]),
            b"flt " => f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
            _ => return None,
        };
        value.is_finite().then_some(value)
    }

    fn exchange(&self, request: &Packet) -> Option<Packet> {
        let mut reply = Packet::default();
        let mut size = size_of::<Packet>();
        let status = unsafe {
            iokit::IOConnectCallStructMethod(
                self.0,
                HANDLE_SMC_REQUEST,
                (request as *const Packet).cast(),
                size_of::<Packet>(),
                (&mut reply as *mut Packet).cast(),
                &mut size,
            )
        };
        (status == iokit::kIOReturnSuccess && size == size_of::<Packet>() && reply.result == 0)
            .then_some(reply)
    }
}

impl Drop for Smc {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { iokit::IOServiceClose(self.0) };
        }
    }
}
