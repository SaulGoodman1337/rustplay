// Mirroring onto a virtual monitor from the free Virtual Display Driver (VDD, github.com/VirtualDrivers).
//
// The driver keeps its monitor available all the time; RustPlay only attaches it to the desktop for the
// duration of a mirroring session and detaches it afterwards, through the ordinary display settings API
// (no administrator rights needed). Windows then moves windows back to the real monitors by itself.
use std::time::{Duration, Instant};

use rustplay_core::media::capture::list_monitors;
use windows::Win32::Foundation::POINTL;
use windows::Win32::Graphics::Gdi::{
    CDS_NORESET, CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISPLAY_DEVICEW, DM_PELSHEIGHT, DM_PELSWIDTH, DM_POSITION,
    EnumDisplayDevicesW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_XVIRTUALSCREEN};
use windows::core::PCWSTR;

pub const DOWNLOAD_URL: &str = "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases";

// Names the driver has shipped under ("IddSampleDriver" in older releases).
const DEVICE_STRINGS: [&str; 2] = ["Virtual Display Driver", "IddSampleDriver"];
const DEVICE_IDS: [&str; 2] = ["MTTVDD", "IDDSAMPLEDRIVER"];
const APPEAR_TIMEOUT: Duration = Duration::from_secs(6);

fn wide(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

struct Device {
    name: [u16; 32],
    attached: bool,
}

impl Device {
    fn name(&self) -> String {
        wide(&self.name)
    }
}

// The GDI display device ("\\.\DISPLAYn") that belongs to the virtual display driver, if installed.
fn find() -> Option<Device> {
    let mut index = 0;
    loop {
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: plain enumeration into a correctly sized, initialised struct.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
            return None;
        }
        index += 1;
        let string = wide(&device.DeviceString);
        let id = wide(&device.DeviceID).to_ascii_uppercase();
        if DEVICE_STRINGS.iter().any(|s| string.contains(s)) || DEVICE_IDS.iter().any(|s| id.contains(s)) {
            let attached = device.StateFlags.0 & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP.0 != 0;
            return Some(Device { name: device.DeviceName, attached });
        }
    }
}

pub fn installed() -> bool {
    find().is_some()
}

// Stages a mode change for one device and applies every staged change at once.
fn set_mode(device: &Device, width: u32, height: u32, position: POINTL) -> bool {
    let mut mode = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_POSITION | DM_PELSWIDTH | DM_PELSHEIGHT,
        dmPelsWidth: width,
        dmPelsHeight: height,
        ..Default::default()
    };
    mode.Anonymous1.Anonymous2.dmPosition = position;
    // SAFETY: the device name is NUL-terminated and the DEVMODEW is fully initialised.
    let staged = unsafe {
        ChangeDisplaySettingsExW(
            PCWSTR(device.name.as_ptr()),
            Some(&mode),
            None,
            CDS_UPDATEREGISTRY | CDS_NORESET,
            None,
        )
    };
    if staged != DISP_CHANGE_SUCCESSFUL {
        tracing::warn!("Windows rechazó el modo {width}x{height} del monitor virtual: {staged:?}");
        return false;
    }
    // SAFETY: a null device and mode apply the changes staged above.
    let applied = unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
    if applied != DISP_CHANGE_SUCCESSFUL {
        tracing::warn!("no se pudo aplicar la configuración de pantallas: {applied:?}");
        return false;
    }
    true
}

// An attached virtual monitor; dropping it detaches the monitor again if RustPlay attached it.
pub struct VirtualDisplay {
    device: Device,
    detach_on_drop: bool,
    pub output: u32,
}

impl Drop for VirtualDisplay {
    fn drop(&mut self) {
        if self.detach_on_drop {
            tracing::info!("desconectando el monitor virtual {}", self.device.name());
            set_mode(&self.device, 0, 0, POINTL::default());
        }
    }
}

// Attaches the virtual monitor at `width`x`height` to the right of the desktop and waits until it can be
// captured. Returns the capture output index of the new monitor.
pub fn attach(width: u32, height: u32) -> Result<VirtualDisplay, String> {
    let device = find().ok_or_else(|| "el controlador de pantalla virtual no está instalado".to_owned())?;
    let name = device.name();
    let detach_on_drop = !device.attached;
    if device.attached {
        tracing::info!("el monitor virtual {name} ya estaba conectado; se usa tal cual");
    } else {
        // SAFETY: simple metric queries.
        let right = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        tracing::info!("conectando el monitor virtual {name} ({width}x{height}) a la derecha del escritorio");
        if !set_mode(&device, width, height, POINTL { x: right, y: 0 }) {
            // The configured resolution may be missing from the driver's mode list: take its default.
            set_mode(&device, 0, 0, POINTL { x: right, y: 0 });
        }
    }
    let deadline = Instant::now() + APPEAR_TIMEOUT;
    loop {
        if let Some(monitor) = list_monitors().ok().and_then(|list| list.into_iter().find(|m| m.name == name)) {
            tracing::info!("monitor virtual listo: salida {} ({}x{})", monitor.index, monitor.width, monitor.height);
            return Ok(VirtualDisplay { device, detach_on_drop, output: monitor.index });
        }
        if Instant::now() >= deadline {
            let display = VirtualDisplay { device, detach_on_drop, output: 0 };
            drop(display);
            return Err(format!("el monitor virtual {name} no apareció en {} s", APPEAR_TIMEOUT.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
