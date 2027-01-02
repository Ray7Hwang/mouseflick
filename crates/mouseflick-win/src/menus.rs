//! Keeping Explorer's right-click menu quick.
//!
//! Apps from the Store, and others packaged like them, add their entries to
//! the menu from a process of their own, a `dllhost.exe` each. Windows starts
//! it when a menu is about to open and ends it half a minute after that.
//! Each start takes some 50 ms, and the menu does not show before all of
//! them are done. A process stays for as long as somebody holds an object it
//! made, so one of each is held here.
//!
//! It has to be the process Explorer will use. Asked for with administrator
//! rights, as we have them, Windows would start another one or know of none
//! at all; so they are asked for in Explorer's name ([`AsExplorer`]).

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{AcqRel, Acquire};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows::Win32::Security::{ImpersonateLoggedOnUser, RevertToSelf, TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::Storage::Packaging::Appx::GetPackagePathByFullName;
use windows::Win32::System::Com::{
    CLSCTX_ENABLE_CLOAKING, CLSCTX_LOCAL_SERVER, CLSIDFromString, COINIT_MULTITHREADED, CoCreateInstance,
    CoInitializeEx,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_ANY, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;
use windows::core::{GUID, HSTRING, IUnknown, Owned, PWSTR};

use crate::desktop;
use crate::signal::Signal;

static ON: AtomicBool = AtomicBool::new(false);
static WAKE: LazyLock<Signal> = LazyLock::new(|| Signal::new().expect("Windows is out of handles"));

/// After being woken, wait until what woke us is over: a menu that opens, or
/// Explorer that starts.
const CALM: Duration = Duration::from_secs(2);
/// How long what is held is taken to be still there. An app may have been
/// updated, installed or removed since.
const GOOD_FOR: Duration = Duration::from_secs(300);

/// Turn it on or off.
pub fn keep_ready(on: bool) {
    if ON.swap(on, AcqRel) != on {
        WAKE.raise();
    }
}

/// Explorer started again: hold what it will use now.
pub fn refresh() {
    if ON.load(Acquire) {
        WAKE.raise();
    }
}

/// A menu may be about to open: afterwards, see that everything is still
/// held, if the last time was a while ago. This takes the place of a timer.
pub fn menu_expected() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.is_none_or(|at| at.elapsed() >= GOOD_FOR) {
        *last = Some(Instant::now());
        refresh();
    }
}

/// Hold them, for good.
pub fn run() {
    // SAFETY: COM stays ready on this thread for as long as it lives, and so
    // longer than what is held.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut held = Vec::new();
    loop {
        WAKE.wait(None);
        std::thread::sleep(CALM);
        // The new ones first, so that no process ends in between.
        let fresh = if ON.load(Acquire) { hold_all() } else { Vec::new() };
        drop(std::mem::replace(&mut held, fresh));
    }
}

fn hold_all() -> Vec<IUnknown> {
    let classes = extensions();
    let Some(_as_explorer) = AsExplorer::begin() else { return Vec::new() };
    let hold = |class: &GUID| {
        // SAFETY: a plain request; COM is ready on this thread. The flag has
        // it made in the name this thread goes by, not the process.
        unsafe { CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER | CLSCTX_ENABLE_CLOAKING) }.ok()
    };
    classes.iter().filter_map(hold).collect()
}

/// While it lives, this thread has the rights Explorer has.
struct AsExplorer;

impl AsExplorer {
    /// `None` while Explorer is not running.
    fn begin() -> Option<AsExplorer> {
        // SAFETY: plain queries; the handles are ours to close.
        unsafe {
            let pid = desktop::process_of(GetShellWindow().0 as isize);
            let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
            let mut token = HANDLE::default();
            OpenProcessToken(*process, TOKEN_DUPLICATE | TOKEN_QUERY, &mut token).ok()?;
            let token = Owned::new(token);
            ImpersonateLoggedOnUser(*token).ok()?;
        }
        Some(AsExplorer)
    }
}

impl Drop for AsExplorer {
    fn drop(&mut self) {
        // SAFETY: no preconditions. Should it fail, this thread is left with
        // fewer rights than the others, which it does not miss.
        let _ = unsafe { RevertToSelf() };
    }
}

// ---------------------------------------------------------------------------
// Which ones there are
// ---------------------------------------------------------------------------

const PACKAGES: &str = r"PackagedCom\Package";
const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";

/// One class for every process that adds entries to the menu. Those the user
/// has blocked are left out, as Explorer does not start them either.
fn extensions() -> Vec<GUID> {
    let mut found: Vec<(String, GUID)> = Vec::new();
    for package in subkeys(HKEY_CLASSES_ROOT, PACKAGES) {
        let key = format!(r"{PACKAGES}\{package}");
        // Those in a DLL, by the process the DLL is loaded in.
        let hosted = |class: &String| {
            let server = number(HKEY_CLASSES_ROOT, &format!(r"{key}\Class\{class}"), "ServerId")?;
            string(HKEY_CLASSES_ROOT, &format!(r"{key}\Server\{server}"), "SurrogateAppId")
        };
        let classes = subkeys(HKEY_CLASSES_ROOT, &format!(r"{key}\Class"));
        let mut classes: Vec<_> = classes.into_iter().filter_map(|c| Some((hosted(&c)?, c))).collect();
        if classes.is_empty() {
            continue;
        }
        let in_menu = manifest(&package).map(|text| menu_classes(&text)).unwrap_or_default();
        classes.retain(|(_, class)| in_menu.contains(&plain(class)) && !is_blocked(class));
        for (host, class) in classes {
            // SAFETY: a plain conversion of a string that ends in a zero.
            let id = unsafe { CLSIDFromString(&HSTRING::from(class)) };
            if let Ok(id) = id
                && !found.iter().any(|(known, _)| *known == host)
            {
                found.push((host, id));
            }
        }
    }
    found.into_iter().map(|(_, id)| id).collect()
}

/// A class id in the one way it is compared here.
fn plain(class: &str) -> String {
    class.trim_matches(['{', '}']).to_ascii_uppercase()
}

/// The classes behind the menu entries that a package's manifest declares,
/// as in `<desktop5:Verb Id="Edit" Clsid="…" />`.
fn menu_classes(manifest: &str) -> Vec<String> {
    let class = |tag: &str| {
        let (name, attributes) = tag.split_once(char::is_whitespace)?;
        let class = attributes.split_once("Clsid=\"")?.1.split_once('"')?.0;
        (name.rsplit(':').next() == Some("Verb")).then(|| plain(class))
    };
    manifest.split('<').filter_map(class).collect()
}

fn manifest(package: &str) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: writes at most `len` units.
    let got = unsafe {
        GetPackagePathByFullName(&HSTRING::from(package), &mut len, Some(PWSTR(path.as_mut_ptr())))
    };
    if got != ERROR_SUCCESS {
        return None;
    }
    let folder = String::from_utf16_lossy(path.split(|&unit| unit == 0).next()?);
    std::fs::read_to_string(std::path::Path::new(&folder).join("AppxManifest.xml")).ok()
}

fn is_blocked(class: &str) -> bool {
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|&root| {
        let (path, name) = (HSTRING::from(BLOCKED), HSTRING::from(class));
        // SAFETY: only asks whether the value is there.
        unsafe { RegGetValueW(root, &path, &name, RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
    })
}

/// A number, if there is one of this name.
fn number(root: HKEY, path: &str, name: &str) -> Option<u32> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    // SAFETY: writes one u32, whose size `size` gives.
    let got = unsafe {
        let into = Some((&raw mut value).cast());
        RegGetValueW(root, &path, &name, RRF_RT_REG_DWORD, None, into, Some(&mut size))
    };
    (got == ERROR_SUCCESS).then_some(value)
}

/// A text, if there is one of this name.
fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let mut text = [0u16; 256];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: writes at most `size` bytes.
    let got = unsafe {
        let into = Some(text.as_mut_ptr().cast());
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, into, Some(&mut size))
    };
    (got == ERROR_SUCCESS).then(|| text.split(|&unit| unit == 0).next().map(String::from_utf16_lossy))?
}

fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    // SAFETY: opens a key that is ours to close.
    let opened = unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) };
    if opened != ERROR_SUCCESS {
        return Vec::new();
    }
    // SAFETY: opened just above, and closed nowhere else.
    let key = unsafe { Owned::new(key) };
    let name = |index| {
        // As long as the name of a key can be.
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: writes at most `len` units, and then how many they were.
        let got = unsafe {
            RegEnumKeyExW(*key, index, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None)
        };
        (got == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&name[..len as usize]))
    };
    (0..).map_while(name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_entries_in_a_manifest() {
        let text = r#"<Package><uap3:Verb Id="open">Open</uap3:Verb>
            <com:Class Id="11111111-0000-0000-0000-000000000000" Path="a.dll" />
            <desktop4:ItemType Type="*">
              <desktop4:Verb Id="A" Clsid="2430f218-B743-4FD6-97BF-5C76541B4AE9" />
              <desktop5:Verb Clsid="{BFE0E2A4-C70C-4AD7-AC3D-10D1ECEBB5B4}" Id="B"/>
            </desktop4:ItemType></Package>"#;
        assert_eq!(
            menu_classes(text),
            ["2430F218-B743-4FD6-97BF-5C76541B4AE9", "BFE0E2A4-C70C-4AD7-AC3D-10D1ECEBB5B4"]
        );
        assert!(menu_classes("").is_empty() && menu_classes("<Verb").is_empty());
    }

    #[test]
    fn the_registry_is_read() {
        let keys = subkeys(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT");
        assert!(keys.iter().any(|k| k == "CurrentVersion"), "{keys:?}");
        let version = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert_eq!(string(HKEY_LOCAL_MACHINE, version, "CurrentVersion").as_deref(), Some("6.3"));
        assert_eq!(number(HKEY_LOCAL_MACHINE, version, "CurrentMajorVersionNumber"), Some(10));
        // Each only as what it is.
        assert_eq!(number(HKEY_LOCAL_MACHINE, version, "CurrentVersion"), None);
        assert!(subkeys(HKEY_LOCAL_MACHINE, r"SOFTWARE\No such key").is_empty());
    }
}
