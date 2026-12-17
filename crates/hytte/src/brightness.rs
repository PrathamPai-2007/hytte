//! Per-display brightness. Monitor I/O runs on a lazy worker.

use crossbeam_channel::{bounded, Sender};
use std::sync::{Arc, Mutex};
use windows::core::{w, BSTR, PCWSTR};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitor, GetMonitorBrightness, GetMonitorCapabilities,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness,
    MC_CAPS_BRIGHTNESS, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, GetMonitorInfoW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ACTIVE, HMONITOR,
    MONITORINFOEXW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_CONNECT_USE_MAX_WAIT,
    WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
};
use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;

#[derive(Debug, Clone)]
pub struct Reading {
    pub level: u8,
    pub device: Device,
}

#[derive(Debug, Clone)]
pub struct Device {
    interface: String,
    backend: Backend,
}

#[derive(Debug, Clone, Copy)]
enum Backend {
    Ddc,
    Wmi,
}

pub struct Request {
    pub seq: u64,
    pub monitor: isize,
    pub name: String,
    pub set: Option<(Device, u8)>,
}

pub struct Worker {
    pending: Arc<Mutex<Option<Request>>>,
    wake: Sender<()>,
}

impl Worker {
    pub fn start(reply: impl Fn(u64, Option<Reading>) + Send + 'static) -> Self {
        let (wake, rx) = bounded(1);
        let pending = Arc::new(Mutex::<Option<Request>>::new(None));
        let commands = pending.clone();
        std::thread::spawn(move || {
            crate::proc::eco_thread();
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).is_ok() };
            let mut wmi = None;
            while rx.recv().is_ok() {
                let request = commands.lock().unwrap().take();
                if let Some(request) = request {
                    let reading = execute(&request, com, &mut wmi);
                    reply(request.seq, reading);
                }
            }
            drop(wmi);
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self { pending, wake }
    }

    pub fn request(&self, request: Request) {
        *self.pending.lock().unwrap() = Some(request);
        let _ = self.wake.try_send(());
    }

    pub fn cancel_pending(&self) {
        self.pending.lock().unwrap().take();
    }
}

fn execute(request: &Request, com: bool, wmi: &mut Option<IWbemServices>) -> Option<Reading> {
    let monitor = HMONITOR(request.monitor as _);
    let interface = display_interface(monitor, &request.name)?;
    if let Some((device, level)) = &request.set {
        if interface != device.interface {
            return None;
        }
        let level = match device.backend {
            Backend::Ddc => ddc(monitor, Some(*level)),
            Backend::Wmi => wmi_level(wmi.as_ref()?, &interface, Some(*level)),
        }?;
        return Some(Reading {
            level,
            device: device.clone(),
        });
    }
    // Laptop panels normally use WMI. External displays can expose DDC/CI instead.
    if com && wmi.is_none() {
        *wmi = connect_wmi();
    }
    if let Some(level) = wmi
        .as_ref()
        .and_then(|svc| wmi_level(svc, &interface, None))
    {
        return Some(Reading {
            level,
            device: Device {
                interface,
                backend: Backend::Wmi,
            },
        });
    }
    let level = ddc(monitor, None)?;
    Some(Reading {
        level,
        device: Device {
            interface,
            backend: Backend::Ddc,
        },
    })
}

fn wide_name(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())])
}

fn display_interface(monitor: HMONITOR, name: &str) -> Option<String> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    // Revalidate the HMONITOR before any I/O, including queued writes after a display move.
    if !unsafe { GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()) }.as_bool()
        || wide_name(&info.szDevice) != name
    {
        return None;
    }
    let mut interface = None;
    for index in 0.. {
        let mut display = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        if !unsafe {
            EnumDisplayDevicesW(
                PCWSTR(info.szDevice.as_ptr()),
                index,
                &mut display,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        }
        .as_bool()
        {
            break;
        }
        if display.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
            let id = wide_name(&display.DeviceID);
            if id.is_empty() || interface.is_some() {
                // A cloned desktop can correspond to more than one physical screen.
                return None;
            }
            interface = Some(id);
        }
    }
    interface
}

struct PhysicalMonitor(HANDLE);

impl Drop for PhysicalMonitor {
    fn drop(&mut self) {
        let _ = unsafe { DestroyPhysicalMonitor(self.0) };
    }
}

fn ddc(monitor: HMONITOR, level: Option<u8>) -> Option<u8> {
    let mut count = 0;
    unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) }.ok()?;
    if count != 1 {
        return None;
    }
    let mut physical = [PHYSICAL_MONITOR::default()];
    unsafe { GetPhysicalMonitorsFromHMONITOR(monitor, &mut physical) }.ok()?;
    let handle = PhysicalMonitor(physical[0].hPhysicalMonitor);
    let (mut capabilities, mut temperatures) = (0, 0);
    if unsafe { GetMonitorCapabilities(handle.0, &mut capabilities, &mut temperatures) } == 0
        || capabilities & MC_CAPS_BRIGHTNESS == 0
    {
        return None;
    }
    let (mut min, mut current, mut max) = (0, 0, 0);
    if unsafe { GetMonitorBrightness(handle.0, &mut min, &mut current, &mut max) } == 0
        || max <= min
    {
        return None;
    }
    let span = u64::from(max - min);
    if let Some(level) = level {
        let wanted = min + ((span * u64::from(level) + 50) / 100) as u32;
        if wanted != current && unsafe { SetMonitorBrightness(handle.0, wanted) } != 0 {
            current = wanted;
        }
    }
    Some(((u64::from(current.clamp(min, max) - min) * 100 + span / 2) / span) as u8)
}

fn connect_wmi() -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let empty = BSTR::new();
        let service = locator
            .ConnectServer(
                &BSTR::from("ROOT\\WMI"),
                &empty,
                &empty,
                &empty,
                WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
                &empty,
                None,
            )
            .ok()?;
        CoSetProxyBlanket(
            &service,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )
        .ok()?;
        Some(service)
    }
}

fn same_wmi_monitor(interface: &str, instance: &str) -> bool {
    let Some(path) = interface.strip_prefix(r"\\?\") else {
        return false;
    };
    let Some((device, _)) = path.rsplit_once('#') else {
        return false;
    };
    let key = device.replace('#', "\\");
    if instance.eq_ignore_ascii_case(&key) {
        return true;
    }
    let Some((parent, ordinal)) = instance.rsplit_once('_') else {
        return false;
    };
    parent.eq_ignore_ascii_case(&key)
        && !ordinal.is_empty()
        && ordinal.bytes().all(|c| c.is_ascii_digit())
}

fn property(object: &IWbemClassObject, key: PCWSTR) -> Option<VARIANT> {
    let mut value = VARIANT::default();
    unsafe { object.Get(key, 0, &mut value, None, None) }.ok()?;
    Some(value)
}

fn wmi_object(svc: &IWbemServices, class: &str, interface: &str) -> Option<IWbemClassObject> {
    let results = unsafe {
        svc.ExecQuery(
            &BSTR::from("WQL"),
            &BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE")),
            WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0),
            None,
        )
    }
    .ok()?;
    let mut found = None;
    loop {
        let mut row = [None];
        let mut count = 0;
        let status = unsafe { results.Next(1000, &mut row, &mut count) };
        status.ok().ok()?;
        if count == 0 {
            // WBEM_S_FALSE marks the end. A timeout doesn't establish uniqueness.
            return if status.0 == 1 { found } else { None };
        }
        let object = row[0].take()?;
        let name = BSTR::try_from(&property(&object, w!("InstanceName"))?).ok()?;
        if same_wmi_monitor(interface, &name.to_string()) {
            if found.is_some() {
                return None;
            }
            found = Some(object);
        }
    }
}

fn wmi_level(svc: &IWbemServices, interface: &str, level: Option<u8>) -> Option<u8> {
    if let Some(level) = level {
        let object = wmi_object(svc, "WmiMonitorBrightnessMethods", interface)?;
        let path = BSTR::try_from(&property(&object, w!("__PATH"))?).ok()?;
        let (mut class, mut input, mut signature) = (None, None, None);
        unsafe {
            svc.GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut class),
                None,
            )
            .ok()?;
            class?
                .GetMethod(w!("WmiSetBrightness"), 0, &mut input, &mut signature)
                .ok()?;
            let params = input?.SpawnInstance(0).ok()?;
            params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
            params
                .Put(w!("Brightness"), 0, &VARIANT::from(level), 0)
                .ok()?;
            svc.ExecMethod(
                &path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &params,
                None,
                None,
            )
            .ok()?;
        }
    }
    let brightness = wmi_object(svc, "WmiMonitorBrightness", interface)?;
    let result = u32::try_from(&property(&brightness, w!("CurrentBrightness"))?).ok()?;
    (result <= 100).then_some(result as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};

    #[test]
    fn wmi_matching_requires_the_same_monitor_instance() {
        let interface = r"\\?\DISPLAY#PANEL#5&371&0&UID20#{guid}";
        assert!(same_wmi_monitor(
            interface,
            r"display\panel\5&371&0&UID20_0"
        ));
        assert!(!same_wmi_monitor(
            interface,
            r"DISPLAY\PANEL\5&371&0&UID21_0"
        ));
        assert!(!same_wmi_monitor(
            interface,
            r"DISPLAY\PANEL\5&371&0&UID200_0"
        ));
    }

    #[test]
    #[ignore = "reads the primary physical display without changing it"]
    fn probe_display_brightness() {
        let monitor = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        assert!(
            unsafe { GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()) }
                .as_bool()
        );
        let (tx, rx) = bounded(1);
        let worker = Worker::start(move |_, reading| {
            let _ = tx.send(reading);
        });
        worker.request(Request {
            seq: 1,
            monitor: monitor.0 as isize,
            name: wide_name(&info.szDevice),
            set: None,
        });
        match rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() {
            Some(reading) => println!(
                "Display brightness: {}% via {:?}",
                reading.level, reading.device.backend
            ),
            None => {
                println!("Display does not expose a supported brightness control in this session")
            }
        }
    }
}
