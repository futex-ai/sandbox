//! Interpret the trusted helper commands over the real HTTPS wire shape.

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    API_KEY, runtime_files, runtime_frames, runtime_image,
    runtime_state::{Fault, Process, RuntimeState},
    terminal_routes::{self, TerminalAction},
    wire::{CapturedRequest, Reply},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Controller,
    Bootstrap,
    /// Checks ownership of a requested ingress port.
    PortGuard,
    Upload,
    Launch,
    Poll,
    Release,
    Ack,
    Terminate,
    Abandon,
    Terminal(TerminalAction),
    FileUpload,
    Download,
    Read,
    Assemble,
    Write,
    Reconcile,
    Clean,
    ImageScrub,
    ImageQuiesce,
    ImageStaging,
    ImageMeasure,
}

pub(super) fn handle(
    state: &mut RuntimeState,
    instance: &str,
    row: &mut Value,
    request: &CapturedRequest,
) -> Reply {
    let command = request.body["command"].as_str().unwrap();
    let (action, args) = parse(command);
    state.calls.push(action);
    if action == Action::PortGuard {
        state.port_guard_arguments.push(args.clone());
    }
    assert_eq!(request.headers["x-agent37-key"], API_KEY);
    assert_eq!(request.headers.get("authorization"), None);
    assert!(command.len() <= 96 * 1024);
    assert!(request.raw_body.len() <= 1_000_000);
    let user = request.body.get("user").and_then(Value::as_str);
    match action {
        Action::Controller
        | Action::Upload
        | Action::FileUpload
        | Action::Terminal(TerminalAction::InputKey | TerminalAction::StageInput) => {
            assert_eq!(user, None);
        }
        _ => assert_eq!(user, Some("root")),
    }
    assert_eq!(
        request.body.get("background").and_then(Value::as_bool),
        matches!(
            action,
            Action::Launch | Action::Terminal(TerminalAction::Supervise)
        )
        .then_some(true)
    );
    let name = request.body["name"].as_str().unwrap();
    assert!((1..=128).contains(&name.len()));
    let key = (instance.to_owned(), name.to_owned());
    if let Some((body, reply)) = state.named.get(&key) {
        assert_eq!(&request.raw_body, body);
        return reply.clone();
    }
    let fault = state
        .faults
        .iter()
        .position(|(step, _)| *step == action)
        .and_then(|index| state.faults.remove(index).map(|(_, fault)| fault));
    match fault {
        Some(Fault::Reply(reply)) => return reply,
        Some(Fault::FileCode(code)) => return runtime_files::receipt(&args[4], &args[6], code, ""),
        Some(Fault::FileWrongAction) => return runtime_files::receipt(&args[4], "assemble", 0, ""),
        Some(Fault::FileArray) => return runtime_files::positional(state, instance, &args),
        Some(Fault::Waking) => {
            row["status"] = json!("waking");
            state.waking.insert(instance.to_owned());
            return flat(400, "invalid_request");
        }
        Some(Fault::Repeat(reply)) => {
            let next = Fault::Repeat(reply.clone());
            state.faults.push_front((action, next));
            return reply;
        }
        _ => {}
    }
    if row["status"] == "sleeping" {
        row["status"] = json!("running");
    }
    let reply = apply(state, instance, action, &args);
    let reply = match &fault {
        Some(Fault::DispatchedReply(reply)) => reply.clone(),
        _ => reply,
    };
    state
        .named
        .insert(key, (request.raw_body.clone(), reply.clone()));
    match fault {
        Some(Fault::LostResult) => Reply::close(),
        Some(Fault::GatewayTimeout) => flat(504, "try_again"),
        Some(Fault::After(response)) => response,
        _ => reply,
    }
}

fn apply(state: &mut RuntimeState, instance: &str, action: Action, args: &[String]) -> Reply {
    state.actions.push(action);
    match action {
        Action::Controller if args.get(2).is_some_and(|arg| arg == "sample-clock") => finished(
            0,
            r#"{"home":"/home/node","resize_clock":{"boot_id":"c0ae97b1-2368-4221-acc8-829be57e4a42","boot_nanoseconds":1000000}}"#,
        ),
        Action::Controller => finished(0, r#"{"home":"/home/node"}"#),
        Action::Bootstrap | Action::PortGuard => finished(0, ""),
        Action::Upload => {
            let attempt = args[0].rsplit('/').next().unwrap();
            let staged = state.attempts.entry(attempt.to_owned()).or_default();
            let offset = args[1].parse::<usize>().unwrap();
            let total = args[2].parse::<usize>().unwrap();
            assert_eq!(offset, staged.bytes.len());
            staged.bytes.extend(STANDARD.decode(&args[4]).unwrap());
            assert!(staged.bytes.len() <= total);
            if staged.bytes.len() == total {
                let digest = digest(&staged.bytes);
                assert_eq!(digest, args[3]);
                let bundle: Value = serde_json::from_slice(&staged.bytes).unwrap();
                assert_eq!(bundle["attempt"], attempt);
                state.manifests.push(bundle["manifest"].clone());
                staged.manifest = Some(bundle["manifest"].clone());
                staged.digest = Some(digest);
            }
            finished(0, "")
        }
        Action::Launch => {
            let staged = state.attempts.get_mut(&args[1]).unwrap();
            let (step, loader) = parse(&args[4]);
            assert_eq!(step, Action::Launch);
            assert_eq!(loader[3], args[1]);
            assert_eq!(staged.digest.as_deref(), Some(loader[4].as_str()));
            assert!(staged.process.is_none(), "duplicate execution");
            let manifest = staged.manifest.as_ref().unwrap();
            let polls = state
                .polls
                .clone()
                .or_else(|| runtime_image::phase_polls(&state.files, instance, manifest))
                .unwrap_or_else(|| {
                    runtime_frames::default_polls(manifest, state.capability_polls.as_deref())
                });
            staged.process = Some(Process {
                polls: polls.into(),
                ..Process::default()
            });
            Reply::json(200, json!({"pid":42}))
        }
        Action::Poll => {
            let attempt = &args[1];
            let process = state
                .attempts
                .get_mut(attempt)
                .unwrap()
                .process
                .as_mut()
                .unwrap();
            runtime_frames::poll(process, attempt, args[2].parse().unwrap())
        }
        Action::Release | Action::Ack | Action::Terminate => {
            let staged = state.attempts.get_mut(&args[3]).unwrap();
            assert_eq!(staged.digest.as_deref(), Some(args[4].as_str()));
            let process = staged.process.as_mut().unwrap();
            if action == Action::Release {
                assert!(process.hello);
                process.released = true;
            }
            if action == Action::Ack {
                process.acked = true;
            }
            finished(0, "")
        }
        Action::Abandon => {
            state.attempts.remove(&args[2]);
            finished(0, "")
        }
        Action::Terminal(action) => terminal_routes::apply(state, instance, action, args),
        Action::ImageScrub | Action::ImageQuiesce | Action::ImageStaging | Action::ImageMeasure => {
            finished(0, runtime_image::acknowledgment(action))
        }
        _ => runtime_files::apply(state, instance, action, args, false),
    }
}

pub(super) fn flat(status: u16, code: &str) -> Reply {
    Reply::json(status, json!({"error": code, "message": API_KEY}))
}

pub(super) fn finished(exit_code: i32, stdout: &str) -> Reply {
    Reply::json(
        200,
        json!({"exit_code": exit_code, "stdout": stdout, "stderr":"", "truncated":false}),
    )
}

pub(super) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn parse(command: &str) -> (Action, Vec<String>) {
    let (_, body) = command
        .split_once("'import base64;exec(base64.b64decode(\"")
        .unwrap();
    let (source, suffix) = body.split_once("\"))'").unwrap();
    let source = String::from_utf8(STANDARD.decode(source).unwrap()).unwrap();
    let args = shell_arguments(suffix);
    if let Some((action, inner)) = terminal_routes::wrapped_action(&source, &args) {
        return (Action::Terminal(action), inner);
    }
    if let Some(action) = runtime_image::action(&source, &args) {
        return (action, args);
    }
    if source.contains("def file_action(") {
        let action = match args[6].as_str() {
            "read" => Action::Read,
            "assemble" => Action::Assemble,
            "write" => Action::Write,
            "reconcile" => Action::Reconcile,
            "clean" => Action::Clean,
            _ => panic!("unknown file action"),
        };
        return (action, args);
    }
    let action = [
        ("def controller_identity(", Action::Controller),
        ("def preflight(", Action::Bootstrap),
        ("def port_guard(", Action::PortGuard),
        ("def upload(", Action::Upload),
        ("def launch(", Action::Launch),
        ("def poll(", Action::Poll),
        ("def abandon(", Action::Abandon),
    ]
    .into_iter()
    .find_map(|(marker, action)| source.contains(marker).then_some(action))
    .or_else(|| terminal_routes::parse(&source, &args).map(Action::Terminal))
    .unwrap_or_else(|| match args.last().unwrap().as_str() {
        "supervise" => Action::Launch,
        "release" => Action::Release,
        "ack" => Action::Ack,
        "terminate" => Action::Terminate,
        _ => panic!("unknown helper action"),
    });
    let action = match (action, args[0].as_str(), args.len()) {
        (Action::Poll, "file", _) => Action::Download,
        (Action::Upload, _, 6) => Action::FileUpload,
        _ => action,
    };
    (action, args)
}

pub(super) fn shell_arguments(suffix: &str) -> Vec<String> {
    let mut input = suffix.trim_start();
    let mut args = Vec::new();
    while !input.is_empty() && !input.starts_with("&&") {
        let mut argument = String::new();
        while !input.is_empty() && !input.starts_with(' ') {
            if let Some(quoted) = input.strip_prefix('\'') {
                let (piece, remainder) = quoted.split_once('\'').unwrap();
                argument.push_str(piece);
                input = remainder;
            } else if let Some(remainder) = input.strip_prefix("\\'") {
                argument.push('\'');
                input = remainder;
            } else {
                let end = input.find(' ').unwrap_or(input.len());
                argument.push_str(&input[..end]);
                input = &input[end..];
            }
        }
        args.push(argument);
        input = input.trim_start();
    }
    args
}
