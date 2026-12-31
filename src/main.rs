//        ░░░░░░░░░░░░░░░░░
//    ░░░░░░░░░░░░░░░░░░░░░░░░░
//   ░░░░░░░░░▒▒░░░░░░░░░░░░░░░░
//   ░░░░░░░░░▒▒░░░░░░░░░░░░░░░░
//   ░░░░░░░░░▒▒▓░░░░░░░░░░░░░░░
//   ░░░░░░░░░▒▒▒░░░░░░░░░░░░░░░
//   ░░░░░░░░░░▒▓▒░░░░░░░░░░░░░░
//   ░░░░░░░░░░▒▒▒▒▒░░░░░░░░░░░░
//   ░░░░░░░░░░░░▒▒░░░▒░░░░░░░░░
//   ░░░░░░░░░░░░░▒▒░░░░░░░░░░░░
//   ░░░░░░░░░░░░░░▒▒░░▒░░░░░░░░
//   ░░░░░░░░░░░░░░░▒▒░░░░░░░░░░
//   ░░░░░░░░░░░░░░░▒▒░░░▒▒░▒░░░
//   ░░░░░░░░░░░░░░░▒▒▒░░░░░░░░░
//   ░░░░░░░░░░░░░░░▒▒▒░░░░░░░░░
//   ░░░░░░░░░░░░░░▒▒▒▒░▒▒▒░▒▒░░
//   ░░░░░░░░░░░░▒▒▒▒▒░░▒▒░░░░░░
//   ░░░░░░░░░▒▒▒▒▒▒░░░░░░░░░░░░
//   ░░░░░░░▒▒▒▒▒▒░░░▒▒▒░░░▒░░░░
//   ░░░░░▒▒▒▒▒▒▒▒░░▒▒▒░░░▒▒░░░░
//   ░░░░▒▒▒▒▒▒▒▓▓░░░░░░░░░░░░░░
//   ░░░░▒▒▒▒▒▒▒▒▒░░░▒▒▒░░░░░░░░
//   ░░░░▒▒▒▒▒▒▒▓▒░░░▒░░░░░░░░░░
//  ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒
// ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒
//  ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒
//    ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒
//            CAPSULES

mod capsules;
mod commands;
mod tools;
mod utils;
use crate::capsules::*;
use crate::utils::Config;
use anyhow::Result;

fn cli() -> clap::Command {
    clap::Command::new("Capsules")
        .about("Isolated workspace containers for operating-system hygiene")
        .version(clap::crate_version!())
        .author("Ithai Levi")
        .arg_required_else_help(true)
        .subcommand(
            clap::Command::new("init")
                .about("Builds a blueprint and sets up the current directory for it")
                .arg(clap::Arg::new("blueprint").required(true)),
        )
        .subcommand(
            clap::Command::new("rebuild")
                .about("Builds a changed blueprint again and refreshes .capsules")
                .arg(clap::Arg::new("blueprint").required(true)),
        )
        .subcommand(
            clap::Command::new("create")
                .about("Spins up a new container")
                .arg(clap::Arg::new("container_id").required(true))
                .arg(
                    clap::Arg::new("volume")
                        .long("volume")
                        .short('v')
                        .num_args(1..)
                        .action(clap::ArgAction::Append)
                        .value_name("host_path:container_path")
                        .help("Bind mount a volume (can be used multiple times)"),
                )
                .arg(
                    clap::Arg::new("no-init")
                        .short('f')
                        .long("no-init")
                        .help("Skip the blueprint's init.sh")
                        .required(false)
                        .action(clap::ArgAction::SetFalse),
                )
                .arg(
                    clap::Arg::new("no-gpu")
                        .long("no-gpu")
                        .help("Don't pass the host's GPUs to the capsule")
                        .required(false)
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    clap::Arg::new("no-pulse")
                        .long("no-pulse")
                        .help("Don't give the capsule access to the host's audio")
                        .required(false)
                        .action(clap::ArgAction::SetTrue),
                ),
        )
        .subcommand(
            clap::Command::new("recreate")
                .about("Recreates a container from a commit of its current state, using a new set of run args")
                .arg(clap::Arg::new("container_id").required(true))
                .arg(
                    clap::Arg::new("volume")
                        .long("volume")
                        .short('v')
                        .num_args(1..)
                        .action(clap::ArgAction::Append)
                        .value_name("host_path:container_path")
                        .help("Bind mount a volume (can be used multiple times)"),
                )
                .arg(
                    clap::Arg::new("no-gpu")
                        .long("no-gpu")
                        .help("Don't pass the host's GPUs to the capsule")
                        .required(false)
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    clap::Arg::new("no-pulse")
                        .long("no-pulse")
                        .help("Don't give the capsule access to the host's audio")
                        .required(false)
                        .action(clap::ArgAction::SetTrue),
                )
                .arg(
                    clap::Arg::new("with-volumes")
                        .long("with-volumes")
                        .required(false)
                        .action(clap::ArgAction::SetTrue)
                        .help("Carry over extra bind mounts the existing container already had"),
                )
                .arg(
                    clap::Arg::new("debug")
                        .long("debug")
                        .required(false)
                        .action(clap::ArgAction::SetTrue)
                        .help("Print the podman run command and confirm before running it"),
                ),
        )
        .subcommand(
            clap::Command::new("run")
                .about("Executes a command in a running capsule")
                .arg(clap::Arg::new("container_id").required(true))
                .arg(
                    clap::Arg::new("command")
                        .help("Command to run, with its arguments [default: the blueprint's command, or bash]")
                        .required(false)
                        .num_args(1..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true),
                ),
        )
        .subcommand(clap::Command::new("list").about("List all capsules"))
        .subcommand(
            clap::Command::new("console")
                .about("Start a console root session")
                .arg(clap::Arg::new("container_id").required(true))
                .arg(clap::Arg::new("command").required(false)),
        )
        .subcommand(
            clap::Command::new("start")
                .about("Starts a container")
                .arg(clap::Arg::new("container_id").required(true)),
        )
        .subcommand(
            clap::Command::new("stop")
                .about("Stops a container")
                .arg(clap::Arg::new("container_id").required(true)),
        )
        .subcommand(
            clap::Command::new("delete")
                .about("Deletes a container")
                .arg(clap::Arg::new("container_id").required(true)),
        )
}

fn command_and_args(run_matches: &clap::ArgMatches) -> (Option<String>, Vec<String>) {
    let mut words = run_matches
        .get_many::<String>("command")
        .unwrap_or_default()
        .cloned();
    let command = words.next();
    let mut args: Vec<String> = words.collect();
    // Accept `run foo ls -- -la` as well as `run foo ls -la`.
    if args.first().is_some_and(|arg| arg == "--") {
        args.remove(0);
    }
    (command, args)
}

fn main() -> Result<()> {
    let cfg = Config::load();
    let matches = cli().get_matches();

    if let Some(_) = matches.subcommand_matches("list") {
        Capsules::new(cfg.clone()).list_capsules()?;
    }

    if let Some(matches) = matches.subcommand_matches("console") {
        let container_id = matches.get_one::<String>("container_id").unwrap();
        let exit_code = Capsules::new(cfg.clone())
            .capsule_console_as_root(container_id, matches.get_one::<String>("command").cloned())?;
        std::process::exit(exit_code);
    }

    if let Some(matches) = matches.subcommand_matches("run") {
        let container_id = matches.get_one::<String>("container_id").unwrap();
        let (command, args) = command_and_args(matches);
        let exit_code = Capsules::new(cfg.clone()).execute_in_capsule(
            container_id,
            command.as_deref(),
            args,
        )?;
        std::process::exit(exit_code);
    }

    if let Some(matches) = matches.subcommand_matches("init") {
        let blueprint = matches.get_one::<String>("blueprint").unwrap();
        Capsules::new(cfg.clone()).init_container_volume(blueprint)?;
    }

    if let Some(matches) = matches.subcommand_matches("rebuild") {
        let blueprint = matches.get_one::<String>("blueprint").unwrap();
        Capsules::new(cfg.clone()).rebuild_container_volume(blueprint)?;
    }

    if let Some(matches) = matches.subcommand_matches("create") {
        let init = matches.get_flag("no-init");
        let options = CapsuleOptions {
            no_gpu: matches.get_flag("no-gpu"),
            no_pulse: matches.get_flag("no-pulse"),
            ..Default::default()
        };
        let container_id = matches.get_one::<String>("container_id").unwrap();
        let volumes = match matches.get_many::<String>("volume") {
            Some(volumes) => volumes.map(|v| v.to_owned()).collect(),
            None => Vec::new(),
        };
        Capsules::new(cfg.clone()).create_a_new_capsule(container_id, volumes, init, &options)?;
    }

    if let Some(matches) = matches.subcommand_matches("recreate") {
        let options = CapsuleOptions {
            no_gpu: matches.get_flag("no-gpu"),
            no_pulse: matches.get_flag("no-pulse"),
            ..Default::default()
        };
        let container_id = matches.get_one::<String>("container_id").unwrap();
        let volumes = match matches.get_many::<String>("volume") {
            Some(volumes) => volumes.map(|v| v.to_owned()).collect(),
            None => Vec::new(),
        };
        let with_volumes = matches.get_flag("with-volumes");
        let debug = matches.get_flag("debug");
        Capsules::new(cfg.clone()).recreate_capsule(
            container_id,
            volumes,
            with_volumes,
            debug,
            &options,
        )?;
    }

    if let Some(matches) = matches.subcommand_matches("delete") {
        let container_id = matches.get_one::<String>("container_id").unwrap();
        Capsules::new(cfg.clone()).delete_capsule(container_id)?;
    }

    if let Some(matches) = matches.subcommand_matches("stop") {
        let container_id = matches.get_one::<String>("container_id").unwrap();
        Capsules::new(cfg.clone()).stop_capsule(container_id)?;
    }

    if let Some(matches) = matches.subcommand_matches("start") {
        let container_id = matches.get_one::<String>("container_id").unwrap();
        Capsules::new(cfg.clone()).start_capsule(container_id)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{cli, command_and_args};

    fn assert_run(command_line: &str, command: Option<&str>, args: &[&str]) {
        let words = format!("capsules run foo {command_line}");
        let matches = cli()
            .try_get_matches_from(words.split_whitespace())
            .unwrap_or_else(|error| panic!("{words}: {error}"));

        let parsed = command_and_args(matches.subcommand_matches("run").unwrap());

        assert_eq!(parsed.0.as_deref(), command, "{words}");
        assert_eq!(parsed.1, args, "{words}");
    }

    #[test]
    fn test_run_passes_flags_to_the_command() {
        assert_run("ls -la", Some("ls"), &["-la"]);
        assert_run("ls --help x", Some("ls"), &["--help", "x"]);
        assert_run("ls -- -la", Some("ls"), &["-la"]);
        assert_run("-- ls -la", Some("ls"), &["-la"]);
        assert_run(
            "cargo run -- --flag",
            Some("cargo"),
            &["run", "--", "--flag"],
        );
    }

    #[test]
    fn test_run_command_is_optional() {
        assert_run("", None, &[]);
    }

    #[test]
    fn test_volume_can_be_repeated() {
        for subcommand in ["create", "recreate"] {
            let matches = cli()
                .try_get_matches_from([
                    "capsules", subcommand, "foo", "--volume", "/a:/a", "--volume", "/b:/b",
                ])
                .unwrap();
            let volumes: Vec<_> = matches
                .subcommand_matches(subcommand)
                .unwrap()
                .get_many::<String>("volume")
                .unwrap()
                .collect();
            assert_eq!(volumes, ["/a:/a", "/b:/b"]);
        }
    }
}
