use anyhow::{Context, Result};
use std::path::Path;

use crate::{
    capsules::{CapsuleOptions, Capsules},
    tools::{CommandWrapper, FileSystem},
};

impl<F: FileSystem, T: CommandWrapper, P: CommandWrapper> Capsules<F, T, P> {
    pub fn recreate_capsule(
        &mut self,
        container_id: &str,
        additional_volumes: Vec<String>,
        with_volumes: bool,
        debug: bool,
        options: &CapsuleOptions,
    ) -> Result<()> {
        let set_aside_id = format!("{container_id}-replaced");
        let put_back = format!("podman rename capsule-{set_aside_id} capsule-{container_id}");
        let exists = self.capsule_exists(container_id)?;
        let has_leftover = self.capsule_exists(&set_aside_id)?;
        if !exists && has_leftover {
            anyhow::bail!(
                "Capsule '{container_id}' does not exist, but an earlier recreate \
                 left it as '{set_aside_id}'. To put it back, run `{put_back}`"
            );
        }
        if !exists {
            anyhow::bail!("Capsule '{}' does not exist", container_id);
        }
        if has_leftover {
            anyhow::bail!(
                "An earlier recreate left your old capsule as '{set_aside_id}'. \
                 If '{container_id}' has everything you need, run \
                 `capsules delete {set_aside_id}`. If not, run \
                 `capsules delete {container_id}`, then `{put_back}`"
            );
        }

        let capsule_username = self.fs.env_var("USER")?;
        let volumes_path = self.fs.current_dir()?;

        let warning = format!(
            "You are about to recreate {} using \x1b[1m{}\x1b[0m as your volume [y/N] ",
            container_id,
            volumes_path.display()
        );
        if !self.fs.confirm(&warning)? {
            println!("Aborted.");
            return Ok(());
        }

        let mut additional_volumes = additional_volumes;
        if with_volumes {
            println!("Inspecting existing container volumes...");
            for vol in self.existing_container_volumes(container_id, &volumes_path)? {
                if !additional_volumes.contains(&vol) {
                    additional_volumes.push(vol);
                }
            }
        }

        let blueprint_dir = volumes_path.join(".capsules");
        let options = if self.fs.path_exists(&blueprint_dir.join("capsule.toml")) {
            options.with_blueprint_defaults(&self.read_capsule_file(&blueprint_dir)?)
        } else {
            options.clone()
        };

        let recreated_image = format!("capsule-{}-recreated", container_id);

        let run_args = self.build_run_args(
            container_id,
            &recreated_image,
            &volumes_path,
            &capsule_username,
            &additional_volumes,
            &options,
        );

        // Confirm before the commit instead of after it. Declining then leaves
        // everything as it was.
        if debug {
            println!("About to run: podman {}", run_args.join(" "));
            if !self.fs.confirm("Proceed? [y/N] ")? {
                println!("Aborted.");
                return Ok(());
            }
        }

        println!("Committing current container state...");
        self.podman_cmd
            .reset()
            .args(&[
                "commit",
                &format!("capsule-{}", container_id),
                &recreated_image,
            ])
            .output()
            .context("Failed to commit existing container")?
            .ensure_success(&format!(
                "Failed to save capsule '{container_id}', so it was left as it is"
            ))?;

        // Set the old container aside instead of removing it first. A bad
        // volume path makes the new one fail, and the old one is then put back.
        println!("Setting the old container aside as '{set_aside_id}'...");
        self.rename_capsule(container_id, &set_aside_id)?;

        // Skip init.sh here. It already ran in the container this image comes from.
        let started = self.start_new_container(container_id, &run_args);
        if let Err(start_error) = started {
            self.rename_capsule(&set_aside_id, container_id)
                .with_context(|| {
                    format!("{start_error:#}. Your old capsule is now called '{set_aside_id}'")
                })?;
            return Err(start_error.context(format!(
                "Failed to recreate capsule '{container_id}', so the old one was put back"
            )));
        }

        println!("Removing old container...");
        self.podman_cmd
            .reset()
            .args(&["rm", "-f", &format!("capsule-{set_aside_id}")])
            .output()
            .context("Failed to remove old container")?
            .ensure_success(&format!(
                "Capsule '{container_id}' was recreated, but the old one is still there as '{set_aside_id}'"
            ))?;

        Ok(())
    }

    fn rename_capsule(&mut self, from_id: &str, to_id: &str) -> Result<()> {
        self.podman_cmd
            .reset()
            .args(&[
                "rename",
                &format!("capsule-{from_id}"),
                &format!("capsule-{to_id}"),
            ])
            .output()
            .context("Failed to rename container")?
            .ensure_success(&format!(
                "Failed to rename capsule '{from_id}' to '{to_id}'"
            ))?;
        Ok(())
    }

    fn existing_container_volumes(
        &mut self,
        container_id: &str,
        volumes_path: &Path,
    ) -> Result<Vec<String>> {
        let inspect = self
            .podman_cmd
            .reset()
            .args(&[
                "inspect",
                "--format",
                "{{range .Mounts}}{{if eq .Type \"bind\"}}{{.Source}}:{{.Destination}}:{{if .RW}}rw{{else}}ro{{end}}\n{{end}}{{end}}",
                &format!("capsule-{}", container_id),
            ])
            .output()
            .context("Failed to inspect existing container volumes")?
            .ensure_success(&format!(
                "Failed to read the volumes of capsule '{container_id}'"
            ))?;

        let defaults = self.default_run_volumes(volumes_path);

        Ok(inspect
            .stdout
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .filter(|l| !defaults.iter().any(|d| d == l))
            .map(str::to_string)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        capsules::{CapsuleOptions, Capsules},
        tools::tests::{CommandWrapperMock, FileSystemMock},
        utils::Config,
    };

    #[test]
    fn test_recreate_capsule_commits_removes_and_reruns() {
        let fs_mock = FileSystemMock::new("vaxvms").with_confirm(true);
        let podman_mock = CommandWrapperMock::new("podman").with_containers(&["capsule-foo"]);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions {
            no_gpu: true,
            no_pulse: true,
            ..Default::default()
        };

        let result = caps.recreate_capsule(
            "foo",
            vec!["/host:/container".to_string()],
            false,
            false,
            &options,
        );

        assert!(result.is_ok(), "recreate failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 6);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
        assert_eq!(log[2], "podman commit capsule-foo capsule-foo-recreated");
        assert_eq!(log[3], "podman rename capsule-foo capsule-foo-replaced");
        assert_eq!(log[5], "podman rm -f capsule-foo-replaced");
        assert!(log[4].starts_with("podman run --init -d -h foo -e DISPLAY=:99"));
        assert!(log[4].contains("--security-opt label=disable"));
        assert!(log[4].contains("-v /mock/work:/files:rw"));
        assert!(log[4].contains("-v /host:/container"));
        assert!(!log[4].contains("--gpus"));
        assert!(!log[4].contains("PULSE"));
        assert!(log[4].ends_with("capsule-foo-recreated tail -f /dev/null"));
        assert!(!log[4].contains("--label"));
    }

    #[test]
    fn test_recreate_capsule_fails_if_not_exists() {
        let podman_mock = CommandWrapperMock::new("podman");
        let mut caps = Capsules::new(Config::new(None, None)).with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.recreate_capsule("foo", vec![], false, false, &options);

        assert!(result.is_err());
    }

    #[test]
    fn test_recreate_capsule_aborts_without_confirmation() {
        let fs_mock = FileSystemMock::new("vaxvms").with_confirm(false);
        let podman_mock = CommandWrapperMock::new("podman").with_containers(&["capsule-foo"]);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.recreate_capsule("foo", vec![], false, false, &options);

        assert!(result.is_ok(), "recreate failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
    }

    #[test]
    fn test_recreate_capsule_with_volumes_adds_existing_extras_only() {
        let fs_mock = FileSystemMock::new("vaxvms").with_confirm(true);
        let inspect_output = "/dev/shm:/dev/shm:rw\n\
             /mock/work:/files:rw\n\
             /dev/snd:/dev/snd:rw\n\
             /run/user/1000/pulse:/run/user/host/pulse:rw\n\
             /home/user/extra:/extra:rw\n";
        let podman_mock = CommandWrapperMock::new("podman")
            .with_containers(&["capsule-foo"])
            .with_inspect_output(inspect_output);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions {
            no_gpu: true,
            no_pulse: true,
            ..Default::default()
        };

        let result = caps.recreate_capsule("foo", vec![], true, false, &options);

        assert!(result.is_ok(), "recreate failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 7);
        assert_eq!(
            log[2],
            "podman inspect --format {{range .Mounts}}{{if eq .Type \"bind\"}}{{.Source}}:{{.Destination}}:{{if .RW}}rw{{else}}ro{{end}}\n{{end}}{{end}} capsule-foo"
        );
        assert!(log[5].contains("-v /home/user/extra:/extra:rw"));
        const MOUNTS_WITHOUT_AUDIO: usize = 2;
        const EXTRA_MOUNTS: usize = 1;
        assert_eq!(
            log[5].matches("-v ").count(),
            MOUNTS_WITHOUT_AUDIO + EXTRA_MOUNTS
        );
    }

    #[test]
    fn test_recreate_capsule_debug_aborts_without_confirmation() {
        let fs_mock = FileSystemMock::new("vaxvms").with_confirm(false);
        let podman_mock = CommandWrapperMock::new("podman").with_containers(&["capsule-foo"]);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.recreate_capsule("foo", vec![], false, true, &options);

        assert!(result.is_ok(), "recreate failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 2);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
    }

    #[test]
    fn test_recreate_capsule_debug_proceeds_when_confirmed() {
        let fs_mock = FileSystemMock::new("vaxvms").with_confirm(true);
        let podman_mock = CommandWrapperMock::new("podman").with_containers(&["capsule-foo"]);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(fs_mock)
            .with_podman(podman_mock);

        let options = CapsuleOptions::default();

        let result = caps.recreate_capsule("foo", vec![], false, true, &options);

        assert!(result.is_ok(), "recreate failed: {:?}", result.err());

        let log = podman_log.borrow();
        assert_eq!(log.len(), 6);
        assert_eq!(log[0], "podman container list -a --format {{.Names}}");
        assert_eq!(log[2], "podman commit capsule-foo capsule-foo-recreated");
        assert_eq!(log[3], "podman rename capsule-foo capsule-foo-replaced");
        assert_eq!(log[5], "podman rm -f capsule-foo-replaced");
        assert!(log[4].starts_with("podman run --init -d -h foo -e DISPLAY=:99"));
    }

    fn recreate_with_failure(failing_args: &str) -> (String, Vec<String>) {
        let podman_mock = CommandWrapperMock::new("podman")
            .with_containers(&["capsule-foo"])
            .with_failure(failing_args, 125);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("vaxvms").with_confirm(true))
            .with_podman(podman_mock);
        let options = CapsuleOptions::default();

        let error = caps
            .recreate_capsule("foo", vec![], false, false, &options)
            .expect_err("recreate should fail");

        let log = podman_log.borrow().clone();
        (format!("{error:#}"), log)
    }

    #[test]
    fn test_recreate_capsule_keeps_the_old_one_when_commit_fails() {
        let (error, log) = recreate_with_failure("commit");

        assert!(error.contains("mock commit failure"), "{error}");
        assert_eq!(
            log.last().unwrap(),
            "podman commit capsule-foo capsule-foo-recreated"
        );
    }

    #[test]
    fn test_recreate_capsule_puts_the_old_one_back_when_the_new_one_fails() {
        let (error, log) = recreate_with_failure("run");

        assert!(error.contains("the old one was put back"), "{error}");
        assert!(error.contains("mock run failure"), "{error}");
        assert_eq!(log[6], "podman rm --ignore capsule-foo");
        assert_eq!(log[7], "podman rename capsule-foo-replaced capsule-foo");
        assert_eq!(log.len(), 8);
    }

    #[test]
    fn test_recreate_capsule_names_the_old_one_when_it_cannot_be_put_back() {
        let podman_mock = CommandWrapperMock::new("podman")
            .with_containers(&["capsule-foo"])
            .with_failure("run", 125)
            .with_failure("rename capsule-foo-replaced", 125);
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("vaxvms").with_confirm(true))
            .with_podman(podman_mock);
        let options = CapsuleOptions::default();

        let error = caps
            .recreate_capsule("foo", vec![], false, false, &options)
            .expect_err("recreate should fail");

        let error = format!("{error:#}");
        assert!(error.contains("now called 'foo-replaced'"), "{error}");
        assert!(error.contains("mock run failure"), "{error}");
        assert!(error.contains("mock rename failure"), "{error}");
    }

    #[test]
    fn test_recreate_capsule_uses_the_options_of_the_blueprint() {
        let podman_mock = CommandWrapperMock::new("podman").with_containers(&["capsule-foo"]);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(
                FileSystemMock::new("vaxvms")
                    .with_confirm(true)
                    .with_capsule_toml("blueprint = \"vaxvms\"\ncommand = \"dcl\"\ngpu = false"),
            )
            .with_podman(podman_mock);

        caps.recreate_capsule("foo", vec![], false, false, &CapsuleOptions::default())
            .unwrap();

        let log = podman_log.borrow();
        assert!(log[4].contains("--label capsules.command=dcl "));
        assert!(!log[4].contains("--gpus"));
        assert!(log[4].contains("PULSE"));
    }

    #[test]
    fn test_recreate_capsule_stops_when_it_cannot_set_the_old_one_aside() {
        let (error, log) = recreate_with_failure("rename");

        assert!(error.contains("mock rename failure"), "{error}");
        assert_eq!(
            log.last().unwrap(),
            "podman rename capsule-foo capsule-foo-replaced"
        );
    }

    #[test]
    fn test_recreate_capsule_names_an_old_one_it_cannot_remove() {
        let (error, _) = recreate_with_failure("rm -f");

        assert!(error.contains("still there as 'foo-replaced'"), "{error}");
        assert!(error.contains("mock rm failure"), "{error}");
    }

    #[test]
    fn test_recreate_capsule_stops_at_a_leftover_from_an_earlier_one() {
        let put_back = "podman rename capsule-foo-replaced capsule-foo";
        let error = recreate_with_containers(&["capsule-foo", "capsule-foo-replaced"]);
        assert!(error.contains("capsules delete foo-replaced"), "{error}");
        assert!(error.contains(put_back), "{error}");

        let error = recreate_with_containers(&["capsule-foo-replaced"]);
        assert!(error.contains("does not exist"), "{error}");
        assert!(error.contains(put_back), "{error}");
        assert!(!error.contains("capsules delete"), "{error}");
    }

    fn recreate_with_containers(names: &[&str]) -> String {
        let podman_mock = CommandWrapperMock::new("podman").with_containers(names);
        let podman_log = podman_mock.command_log();
        let mut caps = Capsules::new(Config::new(None, None))
            .with_fs(FileSystemMock::new("vaxvms").with_confirm(true))
            .with_podman(podman_mock);

        let error = caps
            .recreate_capsule("foo", vec![], false, false, &CapsuleOptions::default())
            .unwrap_err();

        assert_eq!(podman_log.borrow().len(), 2);
        error.to_string()
    }
}
