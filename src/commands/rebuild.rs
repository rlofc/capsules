use anyhow::Result;

use crate::{
    capsules::Capsules,
    tools::{CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn rebuild_container_volume(&mut self, blueprint: &str) -> Result<()> {
        let source_path = self.blueprint_path(blueprint)?;
        let capsule_dir = self.fs.current_dir()?.join(".capsules");

        if !self.fs.path_exists(&capsule_dir) {
            anyhow::bail!(
                "No .capsules in the current directory. Run `capsules init {blueprint}` first"
            );
        }

        let warning = format!(
            "You are about to overwrite the files in .capsules with blueprint '{blueprint}' [y/N] "
        );
        if !self.fs.confirm(&warning)? {
            println!("Aborted.");
            return Ok(());
        }

        self.build_blueprint_image(&source_path)?;
        self.fs.copy_dir(&source_path, &capsule_dir)?;
        println!(
            "Rebuilt '{blueprint}'. Existing capsules keep the old image until you \
             delete and create them again."
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::{
        capsules::Capsules,
        tools::tests::{CommandWrapperMock, FileSystemMock, FsCall},
        utils::Config,
    };

    fn rebuild(fs_mock: FileSystemMock) -> (anyhow::Result<()>, Vec<String>, Vec<FsCall>) {
        rebuild_with(fs_mock, CommandWrapperMock::new("podman"))
    }

    fn rebuild_with(
        fs_mock: FileSystemMock,
        podman_mock: CommandWrapperMock,
    ) -> (anyhow::Result<()>, Vec<String>, Vec<FsCall>) {
        let fs_log = fs_mock.log();
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_tar(CommandWrapperMock::new("tar"))
            .with_podman(podman_mock);

        let result = caps.rebuild_container_volume("os370");

        let commands = podman_log.borrow().clone();
        let fs_calls = fs_log.borrow().clone();
        (result, commands, fs_calls)
    }

    #[test]
    fn test_rebuild_builds_and_refreshes_the_capsule_files() {
        let fs_mock = FileSystemMock::new("os370")
            .with_capsule_toml("blueprint = \"os370\"")
            .with_confirm(true);

        let (result, commands, fs_calls) = rebuild(fs_mock);

        assert!(result.is_ok(), "rebuild failed: {:?}", result.err());
        assert!(commands[0].starts_with("podman build "));
        assert!(commands[0].ends_with(" -t os370 -"));
        assert_eq!(
            fs_calls.last().unwrap(),
            &FsCall::CopyDir(
                PathBuf::from("/mock/home/.config/capsules/os370"),
                PathBuf::from("/mock/work/.capsules"),
            )
        );
    }

    #[test]
    fn test_rebuild_does_nothing_without_confirmation() {
        let fs_mock = FileSystemMock::new("os370").with_capsule_toml("blueprint = \"os370\"");

        let (result, commands, _) = rebuild(fs_mock);

        assert!(result.is_ok());
        assert!(commands.is_empty());
    }

    #[test]
    fn test_rebuild_needs_an_initialized_directory() {
        let (result, commands, _) = rebuild(FileSystemMock::new("os370").with_confirm(true));

        assert!(result.unwrap_err().to_string().contains("capsules init"));
        assert!(commands.is_empty());
    }

    #[test]
    fn test_rebuild_builds_the_image_that_create_uses() {
        let fs_mock = FileSystemMock::new("os370")
            .with_capsule_toml("blueprint = \"mvs\"")
            .with_confirm(true);

        let (_, commands, _) = rebuild(fs_mock);

        assert!(commands[0].ends_with(" -t mvs -"), "{}", commands[0]);
    }

    #[test]
    fn test_rebuild_keeps_the_capsule_files_when_the_build_fails() {
        let fs_mock = FileSystemMock::new("os370")
            .with_capsule_toml("blueprint = \"os370\"")
            .with_confirm(true);

        let (result, _, fs_calls) = rebuild_with(
            fs_mock,
            CommandWrapperMock::new("podman").with_failure("build", 1),
        );

        assert!(result.is_err());
        assert!(!fs_calls.iter().any(|c| matches!(c, FsCall::CopyDir(..))));
    }
}
