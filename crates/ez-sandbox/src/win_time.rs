//! Local time zone offset on Windows.

use std::mem::MaybeUninit;

const TIME_ZONE_ID_DAYLIGHT: u32 = 2;
const TIME_ZONE_ID_INVALID: u32 = u32::MAX;

#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
struct TimeZoneInformation {
    bias: i32,
    standard_name: [u16; 32],
    standard_date: SystemTime,
    standard_bias: i32,
    daylight_name: [u16; 32],
    daylight_date: SystemTime,
    daylight_bias: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetTimeZoneInformation(info: *mut TimeZoneInformation) -> u32;
}

/// Seconds the local time is ahead of UTC.
pub fn utc_offset_seconds() -> i64 {
    let mut raw = MaybeUninit::<TimeZoneInformation>::zeroed();
    // SAFETY: raw is valid writable memory for one TIME_ZONE_INFORMATION.
    let state = unsafe { GetTimeZoneInformation(raw.as_mut_ptr()) };
    if state == TIME_ZONE_ID_INVALID {
        return 0;
    }
    // SAFETY: a successful call initializes the whole structure.
    let info = unsafe { raw.assume_init() };
    let bias = if state == TIME_ZONE_ID_DAYLIGHT {
        info.bias + info.daylight_bias
    } else {
        info.bias + info.standard_bias
    };
    -i64::from(bias) * 60
}
