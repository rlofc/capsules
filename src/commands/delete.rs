use anyhow::{Context, Result};

use crate::{
    capsules::Capsules,
    tools::{CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn delete_capsule(&mut self, container_id: &str) -> Result<()> {
        if !self.capsule_exists(container_id)? {
            anyhow::bail!("Capsule '{}' does not exist", container_id);
        }

        let output = self
            .podman_cmd
            .reset()
            .args(&["rm", "-f", &format!("capsule-{}", container_id)])
            .output()
            .context("Failed to delete container")?
            .ensure_success(&format!("Failed to delete capsule '{container_id}'"))?;
        println!("Container deleted: {}", output.stdout);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{capsules::Capsules, tools::tests::CommandWrapperMock, utils::Config};

    #[test]
    fn test_delete_capsule_issues_correct_podman_command() {
        let mut caps = Capsules::new(Config::new(None, None))
            .with_podman(CommandWrapperMock::new("podman").with_containers(&["capsule-bar"]));

        let result = caps.delete_capsule("bar");
        assert!(result.is_ok());

        assert_eq!(
            caps.podman_cmd_ref().command_line(),
            "podman rm -f capsule-bar"
        );
    }

    #[test]
    fn test_delete_capsule_fails_if_not_exists() {
        let mut caps =
            Capsules::new(Config::new(None, None)).with_podman(CommandWrapperMock::new("podman"));

        let error = caps.delete_capsule("bar").unwrap_err();

        assert!(error.to_string().contains("does not exist"), "{error}");
    }
}
