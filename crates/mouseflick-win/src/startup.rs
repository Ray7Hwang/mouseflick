//! Administrator rights without a prompt, and starting with Windows.
//!
//! MouseFlick needs administrator rights: Windows shows an ordinary
//! program's hook nothing of what happens over the windows of elevated
//! programs, and drops the keys it sends them.
//!
//! To be asked only once, the first run creates a scheduled task that starts
//! the program with the highest rights: whenever the user signs in, and
//! whenever a copy without them asks for it ([`run_task`]). The task's
//! sign-in trigger is the "start with Windows" setting. The prompt
//! ([`ask_for_rights`]) is for the very first start, and for when there is no
//! task.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_FILE_NOT_FOUND};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameSamCompatible};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{
    ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE, TASK_LOGON_INTERACTIVE_TOKEN, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BSTR, HSTRING, PCWSTR, PWSTR, Result, w};

/// Tells a copy that it was started to have the rights: should it not have
/// them, it must not ask again.
pub const ELEVATED_FLAG: &str = "--elevated";

/// The signed-in user, as `COMPUTER\name`.
fn user() -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: writes at most `len` units, and leaves their number in `len`.
    let got = unsafe { GetUserNameExW(NameSamCompatible, Some(PWSTR(buf.as_mut_ptr())), &mut len) };
    (got && len > 0).then(|| String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]))
}

/// The task that is ours: its name has the user's in it, as all users of a
/// computer share one list.
struct Subject {
    user: String,
    exe: PathBuf,
    name: BSTR,
}

impl Subject {
    fn new() -> Option<Subject> {
        let (user, exe) = (user()?, std::env::current_exe().ok()?);
        let name = BSTR::from(format!("MouseFlick-{}", user.rsplit('\\').next().unwrap_or(&user)));
        Some(Subject { user, exe, name })
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The task. Unlike the defaults, it runs on battery too, is never ended for
/// running long, and starts the program at normal priority (a task's is below
/// that, and a slow mouse hook is felt). Each run starts the program, even if
/// an earlier one is still going; the program sees to it that it runs once.
fn task_xml(exe: &Path, user: &str, at_sign_in: bool) -> String {
    let (exe, user) = (escape(&exe.display().to_string()), escape(user));
    let trigger = match at_sign_in {
        true => format!("<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>"),
        false => String::new(),
    };
    format!(
        r#"<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts MouseFlick (mouse gestures) as administrator without a prompt. Managed by MouseFlick: its "start with Windows" setting adds or removes the sign-in trigger.</Description>
  </RegistrationInfo>
  <Triggers>{trigger}</Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>{ELEVATED_FLAG}</Arguments>
    </Exec>
  </Actions>
</Task>"#
    )
}

/// The program a task starts.
fn command_in(xml: &str) -> Option<String> {
    let (_, rest) = xml.split_once("<Command>")?;
    let (command, _) = rest.split_once("</Command>")?;
    Some(unescape(command.trim()).trim_matches('"').to_string())
}

/// The program a task starts, seen from this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Here,
    /// Another copy that is still there: the task is that copy's.
    Elsewhere,
    /// Nothing any more: the program was moved.
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Task {
    target: Target,
    enabled: bool,
    at_sign_in: bool,
}

impl Task {
    fn read(xml: &str, enabled: bool, exe: &Path) -> Task {
        let target = match command_in(xml) {
            Some(c) if c.eq_ignore_ascii_case(&exe.display().to_string()) => Target::Here,
            Some(c) if Path::new(&c).exists() => Target::Elsewhere,
            _ => Target::Gone,
        };
        Task { target, enabled, at_sign_in: xml.contains("<LogonTrigger") }
    }
}

/// Do something with the list of tasks.
fn with_tasks<T>(f: impl FnOnce(&ITaskFolder) -> Result<T>) -> Result<T> {
    // SAFETY: plain COM calls; every interface is released before COM is
    // left again. A thread that is in another kind of apartment stays in it.
    unsafe {
        let entered = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let result = (|| {
            let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            f(&service.GetFolder(&BSTR::from("\\"))?)
        })();
        if entered {
            CoUninitialize();
        }
        result
    }
}

fn find(tasks: &ITaskFolder, subject: &Subject) -> Result<Option<Task>> {
    // SAFETY: plain COM calls.
    unsafe {
        match tasks.GetTask(&subject.name) {
            Ok(task) => {
                Ok(Some(Task::read(&task.Xml()?.to_string(), task.Enabled()?.as_bool(), &subject.exe)))
            }
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn register(tasks: &ITaskFolder, subject: &Subject, at_sign_in: bool) -> Result<()> {
    let none = VARIANT::default();
    let xml = BSTR::from(task_xml(&subject.exe, &subject.user, at_sign_in));
    let (create, token) = (TASK_CREATE_OR_UPDATE.0, TASK_LOGON_INTERACTIVE_TOKEN);
    // SAFETY: a plain COM call; its strings outlive it.
    unsafe { tasks.RegisterTask(&subject.name, &xml, create, &none, &none, token, &none) }.map(|_| ())
}

/// How [`set_up`] left things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetUp {
    /// The task was there.
    Ready,
    /// It was created just now: the first run.
    Created,
    /// It could not be created: Windows will ask at every start.
    Failed,
}

/// See to it that the task is there. If its program is gone, this one takes
/// its place; a task of another copy that is still there is left to it, so
/// that trying out a second copy does not change which one starts.
pub fn set_up() -> SetUp {
    let Some(subject) = Subject::new() else { return SetUp::Failed };
    let done = with_tasks(|tasks| match find(tasks, &subject)? {
        None => register(tasks, &subject, true).map(|()| SetUp::Created),
        Some(Task { target: Target::Gone, at_sign_in, .. }) => {
            register(tasks, &subject, at_sign_in).map(|()| SetUp::Ready)
        }
        Some(_) => Ok(SetUp::Ready),
    });
    done.unwrap_or_else(|e| {
        crate::journal::note(&format!("could not set up the start-up task: {e}"));
        SetUp::Failed
    })
}

/// Start the program with administrator rights through the task. `false` if
/// there is none for this copy.
pub fn run_task() -> bool {
    let Some(subject) = Subject::new() else { return false };
    with_tasks(|tasks| {
        if !matches!(find(tasks, &subject)?, Some(Task { target: Target::Here, enabled: true, .. })) {
            return Ok(false);
        }
        // SAFETY: plain COM calls.
        unsafe { tasks.GetTask(&subject.name)?.Run(&VARIANT::default()) }.map(|_| true)
    })
    .unwrap_or(false)
}

/// Whether this copy starts with Windows.
pub fn is_on() -> bool {
    let found = Subject::new().map(|subject| with_tasks(|tasks| find(tasks, &subject)));
    matches!(found, Some(Ok(Some(Task { target: Target::Here, enabled: true, at_sign_in: true }))))
}

/// Start with Windows, or not. Switched on, it is this copy that starts,
/// whichever it was before; switching it off leaves another copy's task.
pub fn set_on(on: bool) -> bool {
    let Some(subject) = Subject::new() else { return false };
    with_tasks(|tasks| match find(tasks, &subject)? {
        Some(Task { target: Target::Elsewhere, .. }) if !on => Ok(()),
        _ => register(tasks, &subject, on),
    })
    .is_ok()
}

/// Why there are no administrator rights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The user said no.
    Declined,
    /// Windows could not ask, and why.
    Failed(String),
}

/// Start the program again with administrator rights, after Windows asked
/// the user.
pub fn ask_for_rights(args: &[String]) -> std::result::Result<(), Refusal> {
    let exe = std::env::current_exe().map_err(|e| Refusal::Failed(e.to_string()))?;
    let exe = HSTRING::from(exe.as_path());
    let quoted = std::iter::once(ELEVATED_FLAG.to_string()).chain(args.iter().map(|a| quote(a)));
    let parameters = HSTRING::from(quoted.collect::<Vec<_>>().join(" "));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Done before this returns: the process ends right after.
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` and its strings outlive the call.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| match e.code() == ERROR_CANCELLED.to_hresult() {
        true => Refusal::Declined,
        false => Refusal::Failed(e.message()),
    })
}

/// An argument as it has to be written on a command line to arrive whole:
/// in quotes, with quotes inside and the backslashes before them escaped.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        if c == '"' {
            out.extend(std::iter::repeat_n('\\', backslashes + 1));
        }
        backslashes = if c == '\\' { backslashes + 1 } else { 0 };
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_is_recognized() {
        let exe = std::env::current_exe().unwrap();
        let read = |xml: &str| Task::read(xml, true, &exe);
        let ours = read(&task_xml(&exe, r"PC\a&b", true));
        assert_eq!(ours, Task { target: Target::Here, enabled: true, at_sign_in: true });
        assert!(!read(&task_xml(&exe, "a", false)).at_sign_in);
        assert_eq!(
            read(&task_xml(Path::new(r"C:\Windows\explorer.exe"), "a", true)).target,
            Target::Elsewhere
        );
        assert_eq!(read(&task_xml(Path::new(r"C:\gone & lost\x.exe"), "a", true)).target, Target::Gone);
        assert_eq!(command_in(&task_xml(Path::new(r"C:\R&D\x.exe"), "a", true)).unwrap(), r"C:\R&D\x.exe");
    }

    #[test]
    fn arguments_arrive_whole() {
        assert_eq!(quote("--settings"), "--settings");
        assert_eq!(quote(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(quote(r#"say "hi""#), r#""say \"hi\"""#);
        assert_eq!(quote(""), "\"\"");
    }
}
