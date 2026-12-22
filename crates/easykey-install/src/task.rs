/// The scheduled task behind "Run as administrator": `shell` with the
/// highest rights `user` has, when asked and for as long as it likes.
pub fn task_xml(user: &str, shell: &str) -> String {
    let escaped = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>Cino</Author></RegistrationInfo>
  <Principals><Principal id="Author">
    <UserId>{user}</UserId>
    <LogonType>InteractiveToken</LogonType>
    <RunLevel>HighestAvailable</RunLevel>
  </Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec>
    <Command>{shell}</Command>
    <Arguments>{by_task} $(Arg0)</Arguments>
  </Exec></Actions>
</Task>"#,
        user = escaped(user),
        shell = escaped(shell),
        by_task = crate::names::SHELL_BY_TASK_ARG,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_cannot_add_to_the_task() {
        let xml = super::task_xml("S-1-5-21-1", r"C:\R&D <x>\easykey2.exe");
        assert!(xml.contains(r"<Command>C:\R&amp;D &lt;x&gt;\easykey2.exe</Command>"));
        assert!(xml.contains("<Arguments>--by-task $(Arg0)</Arguments>"));
    }
}
