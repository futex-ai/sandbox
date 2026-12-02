//! Validation cases for trusted runtime paths and names.

use super::{LayoutError, LayoutParameters, MAX_SCHEMA_BYTES, RuntimeLayout};

const BOAT_LAYOUT: LayoutParameters<'static> = LayoutParameters {
    controller: "user",
    controller_home: "/home/user",
    staging_root: "/home/user/.sandbox-boat",
    state_root: "/var/lib/sandbox-boat",
    workspace: "/workspace",
    terminal_schema: "sandbox-boat-terminal-identity-v1",
    terminal_process_name: "boat-terminal",
    write_temp_prefix: ".sandbox-boat-write-",
};

#[test]
fn accepts_boat_and_data_layouts() {
    let data_layout = LayoutParameters {
        controller_home: "/data/home",
        staging_root: "/data/home/.sandbox-example",
        state_root: "/data/sandbox-example",
        terminal_process_name: "example-term-v1",
        ..BOAT_LAYOUT
    };
    for (parameters, expected_storage) in [
        (BOAT_LAYOUT, "/var/lib/sandbox-boat/terminals"),
        (data_layout, "/data/sandbox-example/terminals"),
    ] {
        let layout = RuntimeLayout::new(parameters).unwrap_or_else(|error| {
            panic!(
                "layout for {:?} failed: {error}",
                parameters.controller_home
            )
        });
        assert_eq!(layout.terminal_storage_path(), expected_storage);
    }
}

#[test]
fn rejects_malformed_absolute_paths_with_the_field_name() {
    for (case, parameters, expected_field) in [
        (
            "relative path",
            LayoutParameters {
                controller_home: "home/user",
                ..BOAT_LAYOUT
            },
            "controller home",
        ),
        (
            "empty component",
            LayoutParameters {
                workspace: "/a//b",
                ..BOAT_LAYOUT
            },
            "workspace",
        ),
        (
            "trailing slash",
            LayoutParameters {
                state_root: "/var/lib/sandbox-boat/",
                ..BOAT_LAYOUT
            },
            "root state",
        ),
        (
            "dot component",
            LayoutParameters {
                workspace: "/workspace/./tests",
                ..BOAT_LAYOUT
            },
            "workspace",
        ),
        (
            "parent component",
            LayoutParameters {
                staging_root: "/home/user/../.sandbox-boat",
                ..BOAT_LAYOUT
            },
            "staging root",
        ),
        (
            "NUL byte",
            LayoutParameters {
                workspace: "/work\0space",
                ..BOAT_LAYOUT
            },
            "workspace",
        ),
    ] {
        let result = RuntimeLayout::new(parameters);
        assert!(
            matches!(result, Err(LayoutError::InvalidPath { field }) if field == expected_field),
            "{case}: expected InvalidPath for {expected_field:?}, got {:?}",
            result.err()
        );
    }
}

#[test]
fn rejects_staging_outside_the_controller_home() {
    for staging_root in ["/home/user", "/home/user2/x"] {
        let result = RuntimeLayout::new(LayoutParameters {
            staging_root,
            ..BOAT_LAYOUT
        });
        assert!(
            matches!(result, Err(LayoutError::StagingOutsideHome)),
            "staging root {staging_root:?}: expected StagingOutsideHome, got {:?}",
            result.err()
        );
    }
}

#[test]
fn rejects_invalid_controller_accounts() {
    for controller in ["", "root", "user name", "$user"] {
        let result = RuntimeLayout::new(LayoutParameters {
            controller,
            ..BOAT_LAYOUT
        });
        assert!(
            matches!(result, Err(LayoutError::InvalidController)),
            "controller {controller:?}: expected InvalidController, got {:?}",
            result.err()
        );
    }
}

#[test]
fn rejects_invalid_terminal_schemas() {
    let too_long = "a".repeat(MAX_SCHEMA_BYTES + 1);
    for (case, terminal_schema) in [
        ("one byte above the schema limit", too_long.as_str()),
        ("slash in schema", "terminal/v1"),
    ] {
        let result = RuntimeLayout::new(LayoutParameters {
            terminal_schema,
            ..BOAT_LAYOUT
        });
        assert!(
            matches!(result, Err(LayoutError::InvalidTerminalSchema)),
            "{case}: expected InvalidTerminalSchema, got {:?}",
            result.err()
        );
    }
}

#[test]
fn rejects_invalid_terminal_process_names() {
    for terminal_process_name in ["abcdefghijklmnop", "term/name"] {
        let result = RuntimeLayout::new(LayoutParameters {
            terminal_process_name,
            ..BOAT_LAYOUT
        });
        assert!(
            matches!(result, Err(LayoutError::InvalidTerminalProcessName)),
            "process name {terminal_process_name:?}: expected InvalidTerminalProcessName, got {:?}",
            result.err()
        );
    }
}

#[test]
fn rejects_invalid_write_temporary_prefixes() {
    for write_temp_prefix in ["", ".write/"] {
        let result = RuntimeLayout::new(LayoutParameters {
            write_temp_prefix,
            ..BOAT_LAYOUT
        });
        assert!(
            matches!(result, Err(LayoutError::InvalidWriteTempPrefix)),
            "write prefix {write_temp_prefix:?}: expected InvalidWriteTempPrefix, got {:?}",
            result.err()
        );
    }
}
