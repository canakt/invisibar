//! Starts with Windows through the task scheduler. Run keys and startup tasks sit in a queue that Windows
//! delays, often by about a minute. A task with a sign-in trigger is not delayed and needs no admin rights.
use crate::inject::windows_folder;
use std::{env, fs, io, os::windows::process::CommandExt, path::Path, process::Command};

const TASK: &str = "Invisibar";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn set(on: bool) -> io::Result<()> {
    if on {
        install(&env::current_exe()?)
    } else if is_on() {
        schtasks(&["/Delete", "/TN", &task_name(), "/F"])
    } else {
        Ok(())
    }
}

pub fn is_on() -> bool {
    schtasks(&["/Query", "/TN", &task_name()]).is_ok()
}

/// One task per user, so that several accounts on one PC do not overwrite each other.
fn task_name() -> String {
    format!("{TASK} ({})", env::var("USERNAME").unwrap_or_default())
}

fn install(exe: &Path) -> io::Result<()> {
    let user = format!("{}\\{}", env::var("USERDOMAIN").unwrap_or_default(), env::var("USERNAME").unwrap_or_default());
    let file = env::temp_dir().join(format!("invisibar-{}.xml", std::process::id()));
    let xml = task_xml(&exe.to_string_lossy(), &user);
    let bytes: Vec<u8> = std::iter::once(0xFEFF).chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    fs::write(&file, bytes)?;
    let result = schtasks(&["/Create", "/TN", &task_name(), "/XML", &file.to_string_lossy(), "/F"]);
    let _ = fs::remove_file(&file);
    result
}

fn schtasks(arguments: &[&str]) -> io::Result<()> {
    let program = format!(r"{}\System32\schtasks.exe", windows_folder());
    let output = Command::new(program).args(arguments).creation_flags(CREATE_NO_WINDOW).output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&output.stderr).trim().to_string()))
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Priority 4 is normal. The default of 7 would slow down both the start and disk access.
fn task_xml(exe: &str, user: &str) -> String {
    let (exe, user) = (escape(exe), escape(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Makes the taskbar transparent after sign-in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--background</Arguments></Exec></Actions>
</Task>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::task_xml;

    #[test]
    fn xml_is_escaped_and_unthrottled() {
        let xml = task_xml(r"C:\A & B\invisibar.exe", r"PC\Jo<1>");
        assert!(xml.contains(r"<Command>C:\A &amp; B\invisibar.exe</Command><Arguments>--background</Arguments>"));
        assert_eq!(xml.matches(r"<UserId>PC\Jo&lt;1&gt;</UserId>").count(), 2);
        assert!(xml.contains("<Priority>4</Priority>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
    }
}
