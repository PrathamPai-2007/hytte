//! Laptop battery + Windows power mode.
//! Percent / AC from GetSystemPowerStatus, charge rate from the battery
//! device's IOCTL_BATTERY_QUERY_STATUS, and the user-configured AC/DC power
//! mode via PowrProf, resolved at runtime.
//! The worker sleeps until Windows reports a change (`poke`): the window forwards
//! power-setting broadcasts, and the effective-power-mode callback is registered here.

use crate::ui_state::UiEvent;
use crossbeam_channel::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Battery {
    pub pct: u8,
    pub plugged: bool,
    /// Signed watts: positive charging, negative discharging; None when the driver stays silent.
    pub watts: Option<f32>,
    pub mode: Mode,
    /// Windows' estimate of the minutes left on battery (None while plugged in or unknown).
    pub mins_left: Option<u32>,
    pub mins_to_full: Option<u32>,
}

impl Battery {
    pub fn status(&self) -> String {
        format!("{}%  ·  {}", self.pct, self.flow())
    }

    /// Where the energy goes: "charging 24.5 W", "using 8.2 W", "full", ...
    pub fn flow(&self) -> String {
        match self.watts {
            Some(w) if w >= 0.5 => format!("charging {w:.1} W"),
            Some(w) if w <= -0.5 => format!("using {:.1} W", -w),
            _ if self.plugged && self.pct >= 100 => "full".into(),
            _ if self.plugged => "plugged in".into(),
            _ => "on battery".into(),
        }
    }

    /// "3 h 10 min left", when Windows has an estimate.
    pub fn left(&self) -> Option<String> {
        let m = self.mins_left?;
        Some(match (m / 60, m % 60) {
            (0, m) => format!("{m} min left"),
            (h, 0) => format!("{h} h left"),
            (h, m) => format!("{h} h {m} min left"),
        })
    }

    pub fn charge_time(&self) -> Option<String> {
        if !self.plugged || self.pct >= 100 {
            return None;
        }
        Some(match self.mins_to_full {
            Some(m) if m >= 60 => format!("~{} h {} min to full", m / 60, m % 60),
            Some(m) => format!("~{m} min to full"),
            None => "Charge estimate unavailable".into(),
        })
    }
}

#[cfg(any(windows, test))]
fn charge_minutes(capacity: u32, full: u32, rate: i32) -> Option<u32> {
    if capacity == u32::MAX || full == u32::MAX || capacity >= full || rate <= 0 {
        return None;
    }
    let minutes = (60 * u64::from(full - capacity)).div_ceil(rate as u64);
    (minutes <= 24 * 60).then(|| minutes.div_ceil(5) as u32 * 5)
}

/// Wakes the worker; set once by `spawn_watcher`.
static WAKE: std::sync::OnceLock<Sender<()>> = std::sync::OnceLock::new();

/// Tell the worker something about power changed (AC/DC, charge %, power mode, resume).
/// Cheap and safe from any thread, including a system callback.
pub fn poke() {
    if let Some(w) = WAKE.get() {
        let _ = w.try_send(());
    }
}

pub fn spawn_watcher(ui_tx: Sender<UiEvent>) {
    let (tx, rx) = crossbeam_channel::bounded::<()>(1);
    let _ = WAKE.set(tx);
    std::thread::spawn(move || {
        #[cfg(windows)]
        crate::proc::eco_thread();
        #[cfg(windows)]
        {
            imp::watch_power_mode();
            let mut last = None;
            let mut perf = crate::perf::WorkerPerf::new("battery");
            loop {
                let b = imp::read();
                if last != Some(b) {
                    last = Some(b);
                    let _ = ui_tx.send(UiEvent::Power(b));
                }
                perf.wake();
                // Only a safety net against a missed broadcast; changes arrive via `poke`.
                if let Err(crossbeam_channel::RecvTimeoutError::Disconnected) =
                    rx.recv_timeout(std::time::Duration::from_secs(300))
                {
                    return;
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (ui_tx, rx);
        }
    });
}

/// None on machines without a battery.
pub fn read() -> Option<Battery> {
    #[cfg(windows)]
    {
        imp::read()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn set_mode(m: Mode, plugged: bool) -> bool {
    #[cfg(windows)]
    {
        imp::set_mode(m, plugged)
    }
    #[cfg(not(windows))]
    {
        let _ = (m, plugged);
        false
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{s, w, GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::System::Power::*;
    use windows::Win32::System::IO::DeviceIoControl;

    const SAVER: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
    const BALANCED: GUID = GUID::zeroed();
    const PERFORMANCE: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

    type GetMode = unsafe extern "system" fn(*mut GUID) -> u32;
    type SetMode = unsafe extern "system" fn(*const GUID) -> u32;
    type GetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
    type SetOverlay = unsafe extern "system" fn(GUID) -> u32;

    /// Power mode exports, resolved once (the DLL stays loaded). The current user-configured
    /// AC/DC APIs are preferred; overlay exports remain a fallback for older Windows 11 builds.
    struct PowerApi {
        get_ac: Option<GetMode>,
        get_dc: Option<GetMode>,
        set_ac: Option<SetMode>,
        set_dc: Option<SetMode>,
        get_actual: Option<GetOverlay>,
        set_actual: Option<SetOverlay>,
    }

    fn api() -> &'static PowerApi {
        static API: std::sync::OnceLock<PowerApi> = std::sync::OnceLock::new();
        API.get_or_init(|| unsafe {
            let Ok(lib) = LoadLibraryW(w!("powrprof.dll")) else {
                return PowerApi {
                    get_ac: None,
                    get_dc: None,
                    set_ac: None,
                    set_dc: None,
                    get_actual: None,
                    set_actual: None,
                };
            };
            PowerApi {
                get_ac: GetProcAddress(lib, s!("PowerGetUserConfiguredACPowerMode"))
                    .map(|f| std::mem::transmute::<_, GetMode>(f)),
                get_dc: GetProcAddress(lib, s!("PowerGetUserConfiguredDCPowerMode"))
                    .map(|f| std::mem::transmute::<_, GetMode>(f)),
                set_ac: GetProcAddress(lib, s!("PowerSetUserConfiguredACPowerMode"))
                    .map(|f| std::mem::transmute::<_, SetMode>(f)),
                set_dc: GetProcAddress(lib, s!("PowerSetUserConfiguredDCPowerMode"))
                    .map(|f| std::mem::transmute::<_, SetMode>(f)),
                get_actual: GetProcAddress(lib, s!("PowerGetActualOverlayScheme"))
                    .map(|f| std::mem::transmute::<_, GetOverlay>(f)),
                set_actual: GetProcAddress(lib, s!("PowerSetActiveOverlayScheme"))
                    .map(|f| std::mem::transmute::<_, SetOverlay>(f)),
            }
        })
    }

    fn mode_from_guid(g: GUID) -> Mode {
        if g == SAVER {
            Mode::Saver
        } else if g == PERFORMANCE {
            Mode::Performance
        } else {
            Mode::Balanced
        }
    }

    fn mode(plugged: bool) -> Mode {
        unsafe {
            let mut g = GUID::zeroed();
            let get = if plugged { api().get_ac } else { api().get_dc };
            if get.is_some_and(|f| f(&mut g) == 0) {
                return mode_from_guid(g);
            }
            if let Some(get) = api().get_actual {
                if get(&mut g) == 0 {
                    return mode_from_guid(g);
                }
            }
            Mode::Balanced
        }
    }

    /// Ask Windows to call `poke` whenever the effective power mode changes.
    pub fn watch_power_mode() {
        unsafe extern "system" fn on_mode(
            _mode: EFFECTIVE_POWER_MODE,
            _ctx: *const core::ffi::c_void,
        ) {
            poke();
        }
        let mut handle = std::ptr::null_mut();
        // SAFETY: the callback is a plain fn that outlives the process; the handle is kept
        // registered for the whole run, so it is deliberately never unregistered.
        unsafe {
            let _ = PowerRegisterForEffectivePowerModeNotifications(
                EFFECTIVE_POWER_MODE_V2,
                Some(on_mode),
                None,
                &mut handle,
            );
        }
    }

    pub fn set_mode(m: Mode, plugged: bool) -> bool {
        unsafe {
            let guid = match m {
                Mode::Saver => SAVER,
                Mode::Balanced => BALANCED,
                Mode::Performance => PERFORMANCE,
            };
            let set = if plugged { api().set_ac } else { api().set_dc };
            if set.is_some_and(|set| set(&guid) == 0) {
                return true;
            }
            api().set_actual.is_some_and(|set| set(guid) == 0)
        }
    }

    pub fn read() -> Option<Battery> {
        let mut st = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut st).ok()? };
        // 128 = no battery, 255 = unknown.
        if st.BatteryFlag & 128 != 0 || st.BatteryFlag == 255 || st.BatteryLifePercent > 100 {
            return None;
        }
        let plugged = st.ACLineStatus == 1;
        let (rate, mins_to_full) =
            battery_rate(plugged && st.BatteryLifePercent < 100).unwrap_or_default();
        let watts = rate.map(|mw| mw as f32 / 1000.0);
        Some(Battery {
            pct: st.BatteryLifePercent,
            plugged,
            watts,
            mode: mode(plugged),
            mins_to_full,
            // Seconds, u32::MAX when unknown; rounded to 5 min so it doesn't wake the UI every tick.
            mins_left: (!plugged && st.BatteryLifeTime != u32::MAX)
                .then(|| (st.BatteryLifeTime / 60 + 2) / 5 * 5)
                .filter(|m| *m > 0),
        })
    }

    /// Device path of the first battery, found once and reused; a failed query forgets
    /// it so the next read looks the device up again (battery swapped, driver reloaded).
    static BATTERY_PATH: std::sync::Mutex<Option<Vec<u16>>> = std::sync::Mutex::new(None);

    /// Signed charge rate and optional time-to-full estimate from the first battery device.
    fn battery_rate(estimate: bool) -> Option<(Option<i32>, Option<u32>)> {
        let mut cached = BATTERY_PATH.lock().unwrap_or_else(|e| e.into_inner());
        if cached.is_none() {
            *cached = battery_path();
        }
        match query_rate(cached.as_ref()?, estimate) {
            Some(rate) => Some(rate),
            None => {
                *cached = None;
                None
            }
        }
    }

    /// NUL-terminated device interface path of the first battery.
    fn battery_path() -> Option<Vec<u16>> {
        unsafe {
            let set = SetupDiGetClassDevsW(
                Some(&GUID_DEVICE_BATTERY),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
            .ok()?;
            let r = (|| {
                let mut ifd = SP_DEVICE_INTERFACE_DATA {
                    cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };
                SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVICE_BATTERY, 0, &mut ifd).ok()?;
                let mut need = 0u32;
                let _ = SetupDiGetDeviceInterfaceDetailW(set, &ifd, None, 0, Some(&mut need), None);
                if need < 8 {
                    return None;
                }
                // u64 backing keeps the detail header aligned.
                let mut buf = vec![0u64; (need as usize).div_ceil(8)];
                let det = buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*det).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                SetupDiGetDeviceInterfaceDetailW(set, &ifd, Some(det), need, None, None).ok()?;
                let p = (&raw const (*det).DevicePath) as *const u16;
                let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                let mut path = std::slice::from_raw_parts(p, len).to_vec();
                path.push(0);
                Some(path)
            })();
            let _ = SetupDiDestroyDeviceInfoList(set);
            r
        }
    }

    /// IOCTL_BATTERY_QUERY_STATUS on an already-located battery device.
    /// Outer None means the device could not be queried.
    fn query_rate(path: &[u16], estimate: bool) -> Option<(Option<i32>, Option<u32>)> {
        unsafe {
            let h = CreateFileW(
                PCWSTR(path.as_ptr()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
            .ok()?;
            let out = (|| {
                let (mut tag, mut n) = (0u32, 0u32);
                let wait = 0u32;
                DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_TAG,
                    Some(&wait as *const _ as *const _),
                    4,
                    Some(&mut tag as *mut _ as *mut _),
                    4,
                    Some(&mut n),
                    None,
                )
                .ok()?;
                if tag == 0 {
                    return None;
                }
                let q = BATTERY_WAIT_STATUS {
                    BatteryTag: tag,
                    ..Default::default()
                };
                let mut s = BATTERY_STATUS::default();
                DeviceIoControl(
                    h,
                    IOCTL_BATTERY_QUERY_STATUS,
                    Some(&q as *const _ as *const _),
                    std::mem::size_of::<BATTERY_WAIT_STATUS>() as u32,
                    Some(&mut s as *mut _ as *mut _),
                    std::mem::size_of::<BATTERY_STATUS>() as u32,
                    Some(&mut n),
                    None,
                )
                .ok()?;
                let rate = (s.Rate as u32 != BATTERY_UNKNOWN_RATE).then_some(s.Rate);
                let mut time = None;
                if estimate && s.PowerState & BATTERY_CHARGING != 0 && rate.is_some_and(|r| r > 0) {
                    let query = BATTERY_QUERY_INFORMATION {
                        BatteryTag: tag,
                        InformationLevel: BatteryInformation,
                        AtRate: 0,
                    };
                    let mut info = BATTERY_INFORMATION::default();
                    if DeviceIoControl(
                        h,
                        IOCTL_BATTERY_QUERY_INFORMATION,
                        Some((&raw const query).cast()),
                        std::mem::size_of_val(&query) as u32,
                        Some((&raw mut info).cast()),
                        std::mem::size_of_val(&info) as u32,
                        Some(&mut n),
                        None,
                    )
                    .is_ok()
                        && n as usize >= std::mem::size_of_val(&info)
                    {
                        time = charge_minutes(s.Capacity, info.FullChargedCapacity, s.Rate);
                    }
                }
                Some((rate, time))
            })();
            let _ = CloseHandle(h);
            out
        }
    }

    #[cfg(test)]
    mod mode_tests {
        use super::*;

        #[test]
        fn windows_power_mode_guids_map_to_the_matching_controls() {
            assert_eq!(mode_from_guid(SAVER), Mode::Saver);
            assert_eq!(mode_from_guid(BALANCED), Mode::Balanced);
            assert_eq!(mode_from_guid(PERFORMANCE), Mode::Performance);
            assert_eq!(mode_from_guid(GUID::from_u128(1)), Mode::Balanced);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charging_estimate_requires_known_capacity_and_positive_rate() {
        assert_eq!(charge_minutes(30_000, 50_000, 20_000), Some(60));
        assert_eq!(charge_minutes(49_999, 50_000, 20_000), Some(5));
        assert_eq!(charge_minutes(u32::MAX, 50_000, 20_000), None);
        assert_eq!(charge_minutes(30_000, 50_000, -100), None);
        assert_eq!(charge_minutes(30_000, 50_000, 1), None);
    }

    #[test]
    fn read_is_safe_on_any_machine() {
        // Desktop: None. Laptop: a sane percentage.
        let b = read();
        println!("battery: {b:?}");
        assert!(b.is_none_or(|b| b.pct <= 100));
    }

    #[test]
    fn status_text() {
        let b = |pct, plugged, watts| Battery {
            pct,
            plugged,
            watts,
            mode: Mode::Balanced,
            mins_left: None,
            mins_to_full: None,
        };
        assert_eq!(b(78, true, Some(24.46)).status(), "78%  ·  charging 24.5 W");
        assert_eq!(b(40, false, Some(-8.2)).status(), "40%  ·  using 8.2 W");
        assert_eq!(b(100, true, Some(0.0)).status(), "100%  ·  full");
        assert_eq!(b(55, false, None).status(), "55%  ·  on battery");
        let left = |m| {
            Battery {
                mins_left: Some(m),
                ..b(55, false, None)
            }
            .left()
        };
        assert_eq!(left(190).as_deref(), Some("3 h 10 min left"));
        assert_eq!(left(120).as_deref(), Some("2 h left"));
        assert_eq!(left(25).as_deref(), Some("25 min left"));
    }
}
