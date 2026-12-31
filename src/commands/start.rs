use anyhow::{Context, Result};

use crate::{
    capsules::Capsules,
    tools::{CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn start_capsule(&mut self, container_id: &str) -> Result<()> {
        let output = self
            .podman_cmd
            .reset()
            .args(&["start", &format!("capsule-{}", container_id)])
            .output()
            .context("Failed to start container")?
            .ensure_success(&format!("Failed to start capsule '{container_id}'"))?;
        println!("Container started: {}", output.stdout);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{capsules::Capsules, tools::tests::CommandWrapperMock, utils::Config};

    #[test]
    fn test_start_capsule_issues_correct_podman_command() {
        let mut caps =
            Capsules::new(Config::new(None, None)).with_podman(CommandWrapperMock::new("podman"));

        let result = caps.start_capsule("bar");
        assert!(result.is_ok());

        assert_eq!(
            caps.podman_cmd_ref().command_line(),
            "podman start capsule-bar"
        );
    }

    #[test]
    fn test_start_capsule_reports_podman_failure() {
        let mut caps = Capsules::new(Config::new(None, None))
            .with_podman(CommandWrapperMock::new("podman").with_failure("start", 125));

        let error = caps.start_capsule("bar").unwrap_err();

        assert!(error.to_string().contains("mock start failure"), "{error}");
    }
}
