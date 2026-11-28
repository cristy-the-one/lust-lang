//! Host C compiler for runtime/codegen unit tests (GNU-style flags).
pub fn cc(test: &str) -> Option<std::process::Command> {
    for (program, args) in [("cc", &[][..]), ("clang", &[][..]), ("gcc", &[][..]), ("zig", &["cc"][..])] {
        if std::process::Command::new(program).args(args).arg("--version").output().is_ok_and(|o| o.status.success()) {
            let mut cmd = std::process::Command::new(program);
            cmd.args(args);
            return Some(cmd);
        }
    }
    eprintln!("SKIP {test}: requires a host C compiler (cc, clang, gcc, or zig cc)");
    None
}
