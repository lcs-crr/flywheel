// Cargo runs this binary through dev/test-run.sh, which points the XDG folders and the session bus into a temporary folder. These tests fail if a test binary runs in the developer's own environment.

use std::env;
use std::path::Path;

fn variable(name: &str) -> String {
    env::var(name).unwrap_or_else(|_| {
        panic!(
            "{name} is not set: run the tests with `cargo test`, which goes through dev/test-run.sh"
        )
    })
}

#[test]
fn test_binaries_use_temporary_xdg_folders() {
    let temp = env::temp_dir();
    for name in ["XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME"] {
        let folder = variable(name);
        assert!(
            Path::new(&folder).starts_with(&temp),
            "{name} is {folder}, which is not under the temporary folder {}",
            temp.display()
        );
    }
}

#[test]
fn test_binaries_point_the_session_bus_at_no_socket() {
    let address = variable("DBUS_SESSION_BUS_ADDRESS");
    let socket = address
        .strip_prefix("unix:path=")
        .unwrap_or_else(|| panic!("DBUS_SESSION_BUS_ADDRESS is {address}, not a unix socket path"));
    assert!(
        Path::new(socket).starts_with(env::temp_dir()),
        "the session bus socket {socket} is outside the temporary folder"
    );
    assert!(
        !Path::new(socket).exists(),
        "the session bus socket {socket} exists"
    );
}
