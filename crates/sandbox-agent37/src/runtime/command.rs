//! Shell-safe trusted Python entry points with no caller arguments in shell syntax.

use base64::{Engine, engine::general_purpose::STANDARD};

const INTERPRETER: &str = "/usr/bin/python3 -I -S -c";

pub(super) fn python(source: &str, args: &[&str], read_exec_environment: bool) -> String {
    let prefix = if read_exec_environment {
        ""
    } else {
        "/usr/bin/env -i "
    };
    let mut command = format!(
        "{prefix}{INTERPRETER} 'import base64;exec(base64.b64decode(\"{}\"))'",
        STANDARD.encode(source)
    );
    for argument in args {
        command.push_str(" '");
        command.push_str(&argument.replace('\'', "'\\''"));
        command.push('\'');
    }
    command
}
