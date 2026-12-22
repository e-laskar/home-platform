use landlock::{
    ABI, Access, AccessFs, AccessNet, CompatLevel, Compatible, NetPort, Ruleset, RulesetAttr,
    RulesetCreatedAttr, Scope, make_bitflags, path_beneath_rules,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const SYSTEM: [&str; 6] = ["/usr", "/lib", "/lib64", "/bin", "/sbin", "/etc"];
const DISCARDED: &str = "/dev/null";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confinement {
    pub program: PathBuf,
    pub data: PathBuf,
    pub read: Vec<PathBuf>,
    pub connect: Vec<u16>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Permissions {
    #[serde(default)]
    read: Vec<PathBuf>,
    #[serde(default)]
    connect: Vec<u16>,
}

pub(crate) fn confinement_of(program: &Path, data: &Path) -> Result<Confinement, String> {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let file = format!("{name}.permissions.json");
    let not_understood = |reason: String| format!("{file} is not understood: {reason}");
    let permissions = match fs::read_to_string(program.with_file_name(&file)) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|error| not_understood(error.to_string()))?
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Permissions::default(),
        Err(error) => return Err(not_understood(error.to_string())),
    };
    Ok(Confinement {
        program: program.to_path_buf(),
        data: data.to_path_buf(),
        read: permissions.read,
        connect: permissions.connect,
    })
}

pub fn confine_and_run(confinement: &Confinement) -> String {
    let required = ABI::V4;
    let system = SYSTEM.iter().map(Path::new).filter(|path| path.exists());
    let readable = system
        .chain([confinement.program.as_path()])
        .chain(confinement.read.iter().map(PathBuf::as_path));
    let confined = Ruleset::default()
        .set_compatibility(CompatLevel::HardRequirement)
        .handle_access(AccessFs::from_all(required))
        .and_then(|ruleset| ruleset.handle_access(AccessNet::from_all(required)))
        .and_then(|ruleset| {
            ruleset
                .set_compatibility(CompatLevel::BestEffort)
                .scope(Scope::from_all(ABI::V6))
        })
        .and_then(|ruleset| ruleset.create())
        .and_then(|ruleset| {
            ruleset.add_rules(path_beneath_rules(readable, AccessFs::from_read(required)))
        })
        .and_then(|ruleset| {
            ruleset.add_rules(path_beneath_rules(
                [DISCARDED],
                make_bitflags!(AccessFs::{ReadFile | WriteFile}),
            ))
        })
        .and_then(|ruleset| {
            ruleset.add_rules(path_beneath_rules(
                [&confinement.data],
                AccessFs::from_all(required),
            ))
        })
        .and_then(|ruleset| {
            ruleset.add_rules(
                confinement
                    .connect
                    .iter()
                    .map(|port| Ok(NetPort::new(*port, AccessNet::ConnectTcp))),
            )
        })
        .and_then(|ruleset| ruleset.restrict_self());
    if let Err(error) = confined {
        return format!(
            "this system cannot sandbox it ({error}): see HOME_PLATFORM_SANDBOX in the README"
        );
    }
    let error = Command::new(&confinement.program)
        .current_dir(&confinement.data)
        .exec();
    format!("it could not start: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn installed(permissions: Option<&str>) -> (TempDir, PathBuf) {
        let folder = TempDir::new().unwrap();
        let program = folder.path().join("porch");
        fs::write(&program, "").unwrap();
        if let Some(permissions) = permissions {
            fs::write(folder.path().join("porch.permissions.json"), permissions).unwrap();
        }
        (folder, program)
    }

    #[test]
    fn without_permissions_it_keeps_to_its_program_and_its_data() {
        let (_folder, program) = installed(None);

        let confinement = confinement_of(&program, Path::new("/data/porch"));

        assert_eq!(
            confinement,
            Ok(Confinement {
                program: program.clone(),
                data: PathBuf::from("/data/porch"),
                read: vec![],
                connect: vec![],
            })
        );
    }

    #[test]
    fn its_permissions_allow_ports_and_paths_to_read() {
        let (_folder, program) =
            installed(Some(r#"{"connect":[1883,8883],"read":["/dev/ttyACM0"]}"#));

        let confinement = confinement_of(&program, Path::new("/data/porch")).unwrap();

        assert_eq!(confinement.connect, vec![1883, 8883]);
        assert_eq!(confinement.read, vec![PathBuf::from("/dev/ttyACM0")]);
    }

    #[test]
    fn permissions_may_allow_only_ports_or_only_paths() {
        let (_folder, program) = installed(Some(r#"{"connect":[1883]}"#));
        let ports_only = confinement_of(&program, Path::new("/data/porch")).unwrap();
        let (_folder, program) = installed(Some(r#"{"read":["/opt/porch"]}"#));
        let paths_only = confinement_of(&program, Path::new("/data/porch")).unwrap();

        assert_eq!((ports_only.connect, ports_only.read), (vec![1883], vec![]));
        assert_eq!(
            (paths_only.connect, paths_only.read),
            (vec![], vec![PathBuf::from("/opt/porch")])
        );
    }

    #[test]
    fn permissions_that_cannot_be_read_are_told_rather_than_ignored() {
        let (folder, program) = installed(None);
        fs::create_dir(folder.path().join("porch.permissions.json")).unwrap();

        let confinement = confinement_of(&program, Path::new("/data/porch"));

        let reason = confinement.unwrap_err();
        assert!(
            reason.starts_with("porch.permissions.json is not understood: "),
            "{reason}"
        );
    }

    #[test]
    fn permissions_that_are_not_understood_are_told_rather_than_ignored() {
        for permissions in [
            r#"{"connect":["all"]}"#,
            r#"{"connect":[70000]}"#,
            r#"{"listen":[80]}"#,
            "not json",
        ] {
            let (_folder, program) = installed(Some(permissions));

            let confinement = confinement_of(&program, Path::new("/data/porch"));

            let reason = confinement.unwrap_err();
            assert!(
                reason.starts_with("porch.permissions.json is not understood: "),
                "{permissions}: {reason}"
            );
        }
    }
}
