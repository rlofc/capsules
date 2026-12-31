use anyhow::{Context, Result};

use crate::{
    capsules::Capsules,
    commands::create::DEFAULT_COMMAND_LABEL,
    tools::{ChildProcess, CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn execute_in_capsule(
        &mut self,
        container_id: &str,
        command: Option<&str>,
        args: Vec<String>,
    ) -> Result<i32> {
        self.podman_cmd
            .reset()
            .args(&["start", &format!("capsule-{}", container_id)])
            .output()
            .context("Failed to start container")?
            .ensure_success(&format!("Failed to start capsule '{container_id}'"))?;

        let command_line = match command {
            Some(command) => [vec![command.to_string()], args].concat(),
            None => self.default_command_line(container_id)?,
        };

        let username_str = self.fs.env_var("USER")?;

        self.podman_cmd
            .reset()
            .args(&["exec", "-it", "--user", username_str.trim()])
            .args(&[&format!("capsule-{}", container_id)]);

        for arg in &command_line {
            self.podman_cmd.args(&[arg.as_str()]);
        }

        self.podman_cmd
            .spawn()
            .context("Failed to execute command")?
            .wait_for_exit_code()
            .context("Failed to wait on command")
    }

    fn default_command_line(&mut self, container_id: &str) -> Result<Vec<String>> {
        let output = self
            .podman_cmd
            .reset()
            .args(&[
                "container",
                "inspect",
                "--format",
                &format!("{{{{index .Config.Labels \"{DEFAULT_COMMAND_LABEL}\"}}}}"),
                &format!("capsule-{container_id}"),
            ])
            .output()
            .context("Failed to look up the default command")?
            .ensure_success(&format!(
                "Failed to look up the default command of capsule '{container_id}'"
            ))?;

        Ok(match output.stdout.trim() {
            "" => vec!["bash".into()],
            command => vec!["sh".into(), "-c".into(), command.into()],
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        capsules::Capsules,
        tools::tests::{CommandWrapperMock, FileSystemMock},
        utils::Config,
    };

    #[test]
    fn test_execute_in_capsule_issues_correct_commands() {
        let fs_mock = FileSystemMock::new("os2");
        let podman_mock = CommandWrapperMock::new("podman");
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let result = caps.execute_in_capsule("foo", Some("ls"), vec!["-la".to_string()]);
        assert!(result.is_ok());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], "podman start capsule-foo");
        assert_eq!(log[1], "podman exec -it --user testuser capsule-foo ls -la");
    }

    #[test]
    fn test_execute_in_capsule_returns_the_exit_code_of_the_command() {
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("os2"))
            .with_podman(CommandWrapperMock::new("podman").with_failure("exec", 3));

        let exit_code = caps
            .execute_in_capsule("foo", Some("false"), vec![])
            .unwrap();

        assert_eq!(exit_code, 3);
    }

    #[test]
    fn test_execute_in_capsule_reports_a_failed_start() {
        let podman_mock = CommandWrapperMock::new("podman").with_failure("start", 125);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("os2"))
            .with_podman(podman_mock);

        let error = caps
            .execute_in_capsule("foo", Some("ls"), vec![])
            .unwrap_err();

        assert!(error.to_string().contains("mock start failure"), "{error}");
        assert_eq!(podman_log.borrow().len(), 1);
    }

    fn command_run_by_default(label: &str) -> String {
        let podman_mock = CommandWrapperMock::new("podman").with_inspect_output(label);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("os2"))
            .with_podman(podman_mock);

        caps.execute_in_capsule("foo", None, vec![]).unwrap();

        let log = podman_log.borrow();
        assert_eq!(
            log[1],
            "podman container inspect --format {{index .Config.Labels \"capsules.command\"}} capsule-foo"
        );
        log[2].clone()
    }

    #[test]
    fn test_execute_in_capsule_without_a_command_runs_the_blueprint_one() {
        assert_eq!(
            command_run_by_default("spotify-capsule --quiet\n"),
            "podman exec -it --user testuser capsule-foo sh -c spotify-capsule --quiet"
        );
    }

    #[test]
    fn test_execute_in_capsule_without_a_command_falls_back_to_bash() {
        assert_eq!(
            command_run_by_default("\n"),
            "podman exec -it --user testuser capsule-foo bash"
        );
    }
}
