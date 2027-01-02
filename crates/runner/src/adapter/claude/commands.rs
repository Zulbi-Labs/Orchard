//! Claude Code 2.1.354 runs its embedded apply-seccomp inside bubblewrap. It needs to deny
//! setgroups in another user namespace before it can run even one command. Retire this probe
//! when the supported versions no longer need that step or have their own offline check.
//! https://github.com/anthropics/sandbox-runtime/issues/429

use std::{env, ffi::OsStr, time::Duration};

use rustix::fs::{Access, access};

use crate::adapter::{CommandCheck, probe};

pub(super) fn check() -> CommandCheck {
    check_on(&env::var_os("PATH").unwrap_or_default())
}

fn check_on(path: &OsStr) -> CommandCheck {
    for name in ["bwrap", "socat"] {
        let mut places = env::split_paths(path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(name));
        if !places.any(|p| p.is_file() && access(&p, Access::EXEC_OK).is_ok()) {
            return CommandCheck::Missing(name);
        }
    }
    let unshare = "/usr/bin/unshare";
    // Use only system programs. A different path can have a different AppArmor profile,
    // so a refusal is a warning the owner can try once with the real tool.
    let mut command = crate::guard::own::command("/usr/bin/bwrap");
    command
        .env_clear()
        .current_dir("/")
        .stdin(std::process::Stdio::null())
        .args([
            "--unshare-user",
            "--unshare-net",
            "--unshare-pid",
            "--die-with-parent",
            "--ro-bind",
            "/",
            "/",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--",
            unshare,
            "--user",
            "--setgroups=deny",
            "/usr/bin/true",
        ]);
    classify(probe::answer(command, Duration::from_secs(3)))
}

fn classify(answer: Option<probe::Answer>) -> CommandCheck {
    match answer {
        Some(answer) if answer.success => CommandCheck::Ready,
        Some(answer)
            if answer.code.is_some()
                && answer.err.contains("/proc/self/setgroups")
                && (answer.err.contains("Permission denied")
                    || answer.err.contains("Operation not permitted")) =>
        {
            CommandCheck::Refused
        }
        _ => CommandCheck::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_program_is_not_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().as_os_str();
        assert_eq!(check_on(path), CommandCheck::Missing("bwrap"));
        std::os::unix::fs::symlink("/usr/bin/true", dir.path().join("bwrap")).unwrap();
        std::fs::write(dir.path().join("socat"), "").unwrap();
        assert_eq!(check_on(path), CommandCheck::Missing("socat"));
    }

    #[test]
    fn only_a_refusal_of_setgroups_says_commands_are_blocked() {
        let answer = |success, code, why: &str| {
            Some(probe::Answer {
                success,
                code,
                out: String::new(),
                err: why.into(),
            })
        };
        assert_eq!(classify(None), CommandCheck::Unknown);
        assert_eq!(
            classify(answer(false, None, "/proc/self/setgroups")),
            CommandCheck::Unknown
        );
        assert_eq!(
            classify(answer(false, Some(1), "other error")),
            CommandCheck::Unknown
        );
        assert_eq!(
            classify(answer(
                false,
                Some(1),
                "unshare: cannot open /proc/self/setgroups: Permission denied"
            )),
            CommandCheck::Refused
        );
        assert_eq!(classify(answer(true, Some(0), "")), CommandCheck::Ready);
    }
}
