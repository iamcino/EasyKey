/// A scheduled task that runs `program` with the highest rights `user` has,
/// when asked and for as long as it likes.
pub fn task_xml(user: &str, program: &str, arguments: &str) -> String {
    let policy = if arguments == crate::names::UPDATE_BY_TASK_ARG {
        "IgnoreNew"
    } else {
        "Parallel"
    };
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
    <MultipleInstancesPolicy>{policy}</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author"><Exec>
    <Command>{program}</Command>
    <Arguments>{arguments}</Arguments>
  </Exec></Actions>
</Task>"#,
        user = escaped(user),
        program = escaped(program),
        arguments = escaped(arguments),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_update_runs_per_task() {
        let xml = super::task_xml("user", "setup.exe", crate::names::UPDATE_BY_TASK_ARG);
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
    }

    #[test]
    fn a_path_cannot_add_to_the_task() {
        let xml = super::task_xml("S-1-5-21-1", r"C:\R&D <x>\EasyKey.exe", "--by-task $(Arg0)");
        assert!(xml.contains(r"<Command>C:\R&amp;D &lt;x&gt;\EasyKey.exe</Command>"));
        assert!(xml.contains("<Arguments>--by-task $(Arg0)</Arguments>"));
        assert!(xml.contains("<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>"));
    }
}
