//! The pointer speed, and which mouse is in use.
//!
//! The speed is the one in Windows' own mouse settings; changing it here or
//! there is the same thing.
//!
//! To tell mice apart takes raw input: hooks do not say which device a
//! movement came from. Raw input of every movement would cost something all
//! day, so [`Finder`] only asks for it after the devices changed, until one
//! of them has moved, and then goes back to being told of changes only.

use std::ffi::c_void;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_DevNode_PropertyW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL,
    CM_Locate_DevNodeW, CR_SUCCESS,
};
use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_InstanceId, DEVPKEY_Device_RemovalPolicy, DEVPROPTYPE,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTDEVICELIST, RAWINPUTHEADER, RID_INPUT, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDEV_REMOVE,
    RIDI_DEVICENAME, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETMOUSESPEED, SPI_SETMOUSESPEED, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use mouseflick_core::mice::{BUILT_IN, SPEEDS, Speed};

/// The pointer speed, 1 to 20.
pub fn speed() -> Speed {
    let mut speed = 10i32;
    // SAFETY: writes one i32.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETMOUSESPEED,
            0,
            Some((&raw mut speed).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    speed.clamp(1, 20) as Speed
}

/// Set the pointer speed, for good, and tell every program.
pub fn set_speed(speed: Speed) -> bool {
    let speed = speed.clamp(*SPEEDS.start(), *SPEEDS.end());
    // SAFETY: this setting is passed as a number in place of the pointer.
    unsafe {
        SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            Some(usize::from(speed) as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .is_ok()
}

/// A mouse as [`mouseflick_core::mice`] keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    /// What the device calls itself; may be empty.
    pub product: String,
}

impl Found {
    fn built_in() -> Found {
        Found { id: BUILT_IN.into(), product: String::new() }
    }
}

/// Movements without a device (a touchpad may send such) after which the
/// built-in pointer is taken to be the one in use.
const ANONYMOUS: u32 = 40;

/// Finds out which mouse is in use. Its messages go to the window `owner`,
/// on whose thread this lives: pass `WM_INPUT` to [`Finder::input`] and
/// `WM_INPUT_DEVICE_CHANGE` to [`Finder::changed`].
pub struct Finder {
    owner: HWND,
    asked: Asked,
    /// The mice there were when last looked.
    known: Vec<isize>,
    anonymous: u32,
}

/// What Windows was asked to tell a [`Finder`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Nothing,
    /// When a mouse comes or goes.
    Changes,
    /// And every movement.
    Movements,
}

impl Finder {
    pub(crate) fn new(owner: HWND) -> Finder {
        Finder { owner, asked: Asked::Nothing, known: Vec::new(), anonymous: 0 }
    }

    /// Windows says a device came or went. It also says so of every device
    /// there is each time it is asked to tell of changes, which is no news.
    pub(crate) fn changed(&mut self) -> Option<Found> {
        if self.asked == Asked::Nothing || handles(&mice()) == self.known {
            return None;
        }
        self.look()
    }

    /// Find the mouse in use. With nothing but built-in devices the answer
    /// is known; otherwise wait for one to move.
    pub(crate) fn look(&mut self) -> Option<Found> {
        self.anonymous = 0;
        let mice = mice();
        self.known = handles(&mice);
        let removable = mice.into_iter().any(|m| device_path(m).is_some_and(|path| is_removable(&path)));
        self.ask(if removable { Asked::Movements } else { Asked::Changes });
        (!removable).then(Found::built_in)
    }

    /// Stop everything.
    pub(crate) fn stop(&mut self) {
        self.ask(Asked::Nothing);
    }

    fn ask(&mut self, what: Asked) {
        if self.asked == what {
            return;
        }
        self.asked = what;
        let (flags, owner) = match what {
            // Taking back a registration wants no window.
            Asked::Nothing => (RIDEV_REMOVE, HWND::default()),
            Asked::Changes => (RIDEV_DEVNOTIFY, self.owner),
            Asked::Movements => (RIDEV_DEVNOTIFY | RIDEV_INPUTSINK, self.owner),
        };
        // Usage 1:2 is "mouse".
        let device = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: owner };
        // SAFETY: one well-formed registration and its size. Registering
        // again replaces the one before.
        let _ = unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) };
    }

    /// Raw input arrived. Returns the mouse once one has moved by hand.
    pub(crate) fn input(&mut self, lparam: LPARAM) -> Option<Found> {
        if self.asked != Asked::Movements {
            return None;
        }
        let mut input = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        // SAFETY: the handle that came with the message; writes at most
        // `size` bytes, which a mouse's input always fits.
        let got = unsafe {
            GetRawInputData(
                HRAWINPUT(lparam.0 as *mut _),
                RID_INPUT,
                Some((&raw mut input).cast()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if got == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        // SAFETY: the type says it is mouse input.
        let mouse = unsafe { input.data.mouse };
        if mouse.lLastX == 0 && mouse.lLastY == 0 {
            return None;
        }
        let found = match device_path(input.header.hDevice) {
            None => {
                self.anonymous += 1;
                (self.anonymous >= ANONYMOUS).then(Found::built_in)?
            }
            Some(path) if is_removable(&path) => Found { id: id_of(&path), product: product(&path) },
            Some(_) => Found::built_in(),
        };
        self.ask(Asked::Changes);
        Some(found)
    }
}

/// The devices that report as mice.
fn mice() -> Vec<HANDLE> {
    let item = size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0;
    // SAFETY: asks for the number of devices.
    unsafe { GetRawInputDeviceList(None, &mut count, item) };
    // Some may arrive in between.
    let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 8];
    count = list.len() as u32;
    // SAFETY: writes at most `count` items.
    let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, item) };
    if got == u32::MAX {
        return Vec::new();
    }
    list.truncate(got as usize);
    list.into_iter().filter(|d| d.dwType == RIM_TYPEMOUSE).map(|d| d.hDevice).collect()
}

/// Something to tell one set of devices from another by.
fn handles(devices: &[HANDLE]) -> Vec<isize> {
    let mut handles: Vec<isize> = devices.iter().map(|d| d.0 as isize).collect();
    handles.sort_unstable();
    handles
}

/// The path of a device, `\\?\HID#VID_046D&PID_C547&MI_00#…`; `None` for
/// input that came from no device (a program made it).
fn device_path(device: HANDLE) -> Option<String> {
    if device.is_invalid() {
        return None;
    }
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: writes at most `len` units.
    let got = unsafe {
        GetRawInputDeviceInfoW(Some(device), RIDI_DEVICENAME, Some(buf.as_mut_ptr().cast()), &mut len)
    };
    let end = buf.iter().position(|&c| c == 0)?;
    (got != u32::MAX && end > 0).then(|| String::from_utf16_lossy(&buf[..end]))
}

/// The vendor and product in a device path, as `VID_046D&PID_C547`: the same
/// for every port it is plugged into. Bluetooth writes it `VID&02046d_PID&b034`,
/// with the kind of vendor number in front. A path with neither is kept whole.
fn id_of(path: &str) -> String {
    let upper = path.to_ascii_uppercase();
    let digits_after = |key: &str| {
        let rest = &upper[upper.find(key)? + key.len()..];
        let digits: &str = &rest[..rest.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(rest.len())];
        (digits.len() >= 4).then(|| digits[digits.len() - 4..].to_string())
    };
    let either = |a: &str, b: &str| digits_after(a).or_else(|| digits_after(b));
    match (either("VID_", "VID&"), either("PID_", "PID&")) {
        (Some(vendor), Some(product)) => format!("VID_{vendor}&PID_{product}"),
        _ => upper.split('#').nth(1).unwrap_or(&upper).to_string(),
    }
}

/// Whether a device can be unplugged, as Windows sees it; a laptop's own
/// touchpad or pointer cannot. When in doubt it can.
fn is_removable(path: &str) -> bool {
    /// `CM_REMOVAL_POLICY_EXPECT_NO_REMOVAL`.
    const FIXED: u32 = 1;
    let path = HSTRING::from(path);
    let mut kind = DEVPROPTYPE::default();
    let mut instance = [0u16; 256];
    let mut size = size_of_val(&instance) as u32;
    let mut node = 0;
    // SAFETY: each call writes into locals whose sizes it is given, and the
    // instance id it leaves ends in a zero.
    unsafe {
        let got = CM_Get_Device_Interface_PropertyW(
            &path,
            &DEVPKEY_Device_InstanceId,
            &mut kind,
            Some(instance.as_mut_ptr().cast()),
            &mut size,
            0,
        );
        if got != CR_SUCCESS
            || CM_Locate_DevNodeW(&mut node, PCWSTR(instance.as_ptr()), CM_LOCATE_DEVNODE_NORMAL)
                != CR_SUCCESS
        {
            return true;
        }
        // The policy may be written on the device or on what it is part of.
        for _ in 0..4 {
            let (mut policy, mut size) = (0u32, size_of::<u32>() as u32);
            let got = CM_Get_DevNode_PropertyW(
                node,
                &DEVPKEY_Device_RemovalPolicy,
                &mut kind,
                Some((&raw mut policy).cast()),
                &mut size,
                0,
            );
            if got == CR_SUCCESS {
                return policy != FIXED;
            }
            let mut parent = 0;
            if CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS {
                break;
            }
            node = parent;
        }
    }
    true
}

/// What a device calls itself.
fn product(path: &str) -> String {
    let mut buf = [0u16; 127];
    // SAFETY: the device is opened for questions only and closed again; the
    // answer is at most as long as `buf`.
    let got = unsafe {
        let device = CreateFileW(
            &HSTRING::from(path),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        );
        let Ok(device) = device else { return String::new() };
        let got = HidD_GetProductString(device, PWSTR(buf.as_mut_ptr()).0.cast(), size_of_val(&buf) as u32);
        let _ = CloseHandle(device);
        got
    };
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if got { String::from_utf16_lossy(&buf[..end]).trim().to_string() } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_is_the_same_in_every_port() {
        let usb =
            r"\\?\HID#VID_046D&PID_C547&MI_00&Col01#7&1b2c3d4&0&0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}";
        assert_eq!(id_of(usb), "VID_046D&PID_C547");
        let bluetooth =
            r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b034_REV&0011_d1#9&a&0#{x}";
        assert_eq!(id_of(bluetooth), "VID_046D&PID_B034");
        assert_eq!(id_of(r"\\?\ACPI#ELAN0001#4&1#{x}"), "ELAN0001");
    }

    #[test]
    fn the_speed_can_be_read() {
        assert!(SPEEDS.contains(&speed()));
    }
}
