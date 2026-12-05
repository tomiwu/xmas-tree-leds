//! The time of day. SNTP sets the system clock when the station is connected.
//! The schedule logic is in `tree_core::schedule`.

use std::ffi::CString;
use std::time::{SystemTime, UNIX_EPOCH};

use esp_idf_svc::sntp::EspSntp;
use esp_idf_svc::sys::{EspError, localtime_r, setenv, time_t, tm, tzset};
use tree_core::{TIME_ZONE, WallClock, minute_of_day};

/// The system clock with the local time zone.
pub struct SystemClock;

/// Set the time zone of the C library. Call this before the other tasks start.
pub fn set_time_zone() {
    let zone = CString::new(TIME_ZONE).expect("the time zone has no zero byte");
    // SAFETY: both texts are valid C strings that end with a zero byte.
    // `setenv` copies them. `tzset` reads the new `TZ` value.
    unsafe {
        setenv(c"TZ".as_ptr(), zone.as_ptr(), 1);
        tzset();
    }
}

/// Start SNTP. The service sets the system clock. It keeps running while the handle lives.
pub fn start_sntp() -> Result<EspSntp<'static>, EspError> {
    EspSntp::new_default()
}

/// Return the local time of the system clock.
fn local_time() -> Option<tm> {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let seconds = seconds as time_t;
    let mut local = tm::default();
    // SAFETY: both pointers refer to valid values for the whole call.
    let result = unsafe { localtime_r(&seconds, &mut local) };
    (!result.is_null()).then_some(local)
}

impl WallClock for SystemClock {
    fn minute_of_day(&self) -> Option<u16> {
        let local = local_time()?;
        let hour = u8::try_from(local.tm_hour).ok()?;
        let minute = u8::try_from(local.tm_min).ok()?;
        minute_of_day(local.tm_year + 1900, hour, minute)
    }
}
