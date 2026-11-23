//! The UI test harness. A test builds the real relm4 components under a Broadway display, on a private session bus and in temporary folders, and drives them through their widgets. [`run`] runs a test on the one GTK thread of the test binary, and [`Ui::wait_until`] pumps GLib's main loop until what the rider should see is there.
//!
//! GTK belongs to the thread that starts it, and libtest runs each test on a thread of its own. So the first test of a binary starts one GTK thread, and every test sends its work to that thread and waits for the answer. A watchdog shell starts the private bus and the Broadway display, and stops them when this process exits, which closes the pipe to its stdin.

use std::env;
use std::fs::{self, DirBuilder};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixStream;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gio, glib};
use relm4::Component;
use relm4::component::Connector;

/// The Broadway display, which only this test binary's daemon serves.
const DISPLAY: &str = ":0";

/// The ID of the application that the tests register. It is not the app's own ID, so a running Flywheel never meets it.
const TEST_APP_ID: &str = "io.github.lcs_crr.Flywheel.Tests";

/// How long a test waits for the GTK thread to answer, counted from the moment the thread starts the test. A test that takes longer is stuck inside GTK, so it fails here rather than hanging the run.
const JOB_DEADLINE: Duration = Duration::from_secs(60);

/// How long a test waits in the queue for the GTK thread to start it. Tests share the one thread, so the wait grows with the number of tests, and it is not a sign of a stuck test.
const QUEUE_DEADLINE: Duration = Duration::from_secs(600);

/// How long the bus and the display may take to start accepting connections.
const START_DEADLINE: Duration = Duration::from_secs(10);

/// The private session bus. It has no service directories, so nothing can be activated on it.
const BUS_CONFIG: &str = r#"<busconfig>
  <type>session</type>
  <listen>unix:path=@SOCKET@</listen>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#;

/// Runs the private bus and the display until the watchdog's stdin closes, which is when this process exits. Then it stops both and removes their folder. The daemons' stdin is /dev/null, so only the watchdog reads the pipe.
const WATCHDOG_SCRIPT: &str = r#"
dbus-daemon --config-file="$CONFIG" --nofork --nopidfile </dev/null >/dev/null &
bus=$!
gtk4-broadwayd -p "$PORT" -a 127.0.0.1 "$DISPLAY_NAME" </dev/null >/dev/null &
display=$!
read -r _
kill "$bus" "$display"
wait
rm -rf "$RUNTIME"
"#;

/// Work for the GTK thread, which sends the outcome back itself.
type Job = Box<dyn FnOnce() + Send>;

/// The queue of the GTK thread, started by the first test of the binary.
static GTK: OnceLock<Sender<Job>> = OnceLock::new();

/// The watchdog shell. Dropping its child would close its stdin and stop the daemons early, so it lives as long as the process.
static WATCHDOG: OnceLock<Mutex<Child>> = OnceLock::new();

/// What a test has with the harness: building components and waiting for them to show the rider what they should.
pub struct Ui;

/// Runs `test` on the GTK thread, with a harness for it, and returns what it returns. A panic in `test` fails the calling test.
pub fn run<T: Send + 'static>(test: impl FnOnce(&Ui) -> T + Send + 'static) -> T {
    let (started_tx, started) = mpsc::channel();
    let (answer, outcome) = mpsc::channel();
    let job: Job = Box::new(move || {
        let _ = started_tx.send(());
        let result = panic::catch_unwind(AssertUnwindSafe(|| test(&Ui)));
        close_windows();
        let _ = answer.send(result);
    });
    GTK.get_or_init(spawn_gtk_thread)
        .send(job)
        .expect("the GTK thread is running");
    match started.recv_timeout(QUEUE_DEADLINE) {
        Ok(()) => {}
        Err(RecvTimeoutError::Timeout) => {
            panic!("the GTK thread did not start the test within {QUEUE_DEADLINE:?}")
        }
        Err(RecvTimeoutError::Disconnected) => panic!("the GTK thread stopped before it started"),
    }
    let result = match outcome.recv_timeout(JOB_DEADLINE) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => {
            panic!("the GTK thread did not finish the test within {JOB_DEADLINE:?}: GTK is stuck")
        }
        Err(RecvTimeoutError::Disconnected) => panic!("the GTK thread stopped before it answered"),
    };
    match result {
        Ok(value) => value,
        Err(panic) => panic::resume_unwind(panic),
    }
}

/// Starts the GTK thread, which starts the harness and then runs the jobs it is sent, one at a time.
fn spawn_gtk_thread() -> Sender<Job> {
    let (jobs, queue) = mpsc::channel::<Job>();
    thread::Builder::new()
        .name("gtk".to_owned())
        .spawn(move || {
            start();
            for job in queue {
                job();
            }
        })
        .expect("the GTK thread starts");
    jobs
}

impl Ui {
    /// Builds the component `C` from `init` and starts it. The caller keeps the connector: dropping it stops the component.
    pub fn launch<C: Component>(&self, init: C::Init) -> Connector<C> {
        C::builder().launch(init)
    }

    /// Pumps GLib's main loop until `done` returns true or until `deadline` has passed, and returns whether `done` came true in time.
    pub fn wait_until(&self, deadline: Duration, mut done: impl FnMut() -> bool) -> bool {
        let context = glib::MainContext::default();
        let _owner = context
            .acquire()
            .expect("the GTK thread owns the main context");
        let started = Instant::now();
        loop {
            for _ in 0..100 {
                if !context.iteration(false) {
                    break;
                }
            }
            if done() {
                return true;
            }
            if started.elapsed() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Pumps GLib's main loop for `duration`, so that whatever is due in it happens.
    pub fn pump_for(&self, duration: Duration) {
        self.wait_until(duration, || false);
    }
}

/// Starts the private bus and the Broadway display, points this process at them, and opens GTK on the display.
fn start() {
    for tool in ["dbus-daemon", "gtk4-broadwayd"] {
        assert!(
            on_path(tool),
            "{tool} is not on PATH, which the UI tests need: install dbus-daemon and gtk4"
        );
    }

    // One folder for everything this process writes. Its name has the process ID, so test binaries that run at the same time do not share it.
    let runtime = env::temp_dir().join(format!("flywheel-ui-{}", std::process::id()));
    let _ = fs::remove_dir_all(&runtime);
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&runtime)
        .expect("the UI test folder");
    let socket = runtime.join("bus");
    let config = runtime.join("bus.conf");
    fs::write(
        &config,
        BUS_CONFIG.replace("@SOCKET@", &socket.to_string_lossy()),
    )
    .expect("the private bus's config");
    let bus = format!("unix:path={}", socket.display());

    // GLib reads these folders once, on first use, so they are set before anything asks GLib for one. The memory settings backend keeps GSettings away from dconf.
    // SAFETY: this runs once, on the GTK thread, before it runs any test. The test threads only send their work to the GTK thread, so none of them reads or writes the environment meanwhile.
    unsafe {
        env::set_var("XDG_CACHE_HOME", runtime.join("cache"));
        env::set_var("XDG_CONFIG_HOME", runtime.join("config"));
        env::set_var("XDG_DATA_HOME", runtime.join("data"));
        env::set_var("XDG_RUNTIME_DIR", &runtime);
        env::set_var("GSETTINGS_BACKEND", "memory");
    }
    assert!(
        glib::user_cache_dir().starts_with(&runtime)
            && glib::user_config_dir().starts_with(&runtime)
            && glib::user_data_dir().starts_with(&runtime)
            && glib::user_runtime_dir().starts_with(&runtime),
        "GLib's folders are not the UI test's folder {}",
        runtime.display()
    );

    // The daemons get a cleared environment, so the developer's session sockets and displays are out of their reach.
    let port = free_port();
    let watchdog = Command::new("sh")
        .arg("-c")
        .arg(WATCHDOG_SCRIPT)
        .env_clear()
        .env("PATH", env::var_os("PATH").unwrap_or_default())
        .env("CONFIG", &config)
        .env("PORT", port.to_string())
        .env("DISPLAY_NAME", DISPLAY)
        .env("RUNTIME", &runtime)
        .env("XDG_RUNTIME_DIR", &runtime)
        // The Cairo renderer keeps gtk4-broadwayd from dropping the client mid-test, which the default renderer does on some hosts.
        .env("GSK_RENDERER", "cairo")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("sh starts the watchdog");
    let _ = WATCHDOG.set(Mutex::new(watchdog));

    let started = Instant::now();
    while !listening(&runtime, port) {
        assert!(
            started.elapsed() < START_DEADLINE,
            "the private bus and the Broadway display did not start in {}",
            runtime.display()
        );
        thread::sleep(Duration::from_millis(10));
    }

    // SAFETY: as above, this runs once on the GTK thread before any test runs.
    unsafe {
        env::set_var("DBUS_SESSION_BUS_ADDRESS", &bus);
        env::set_var("GDK_BACKEND", "broadway");
        env::set_var("GSK_RENDERER", "cairo");
        env::set_var("BROADWAY_DISPLAY", DISPLAY);
        env::remove_var("DISPLAY");
        env::remove_var("WAYLAND_DISPLAY");
    }
    gtk::init().expect("GTK opens the Broadway display");
    adw::init().expect("libadwaita starts");

    let app = adw::Application::new(Some(TEST_APP_ID), gio::ApplicationFlags::NON_UNIQUE);
    app.register(gio::Cancellable::NONE)
        .expect("the test application registers");
    // relm4 takes the application it builds components for from here, as the app's own startup does.
    let _ = relm4::RelmApp::<()>::from_app(app);
}

/// Whether the bus accepts a connection in `runtime` and the display answers a page request on `port`. The display is probed with a whole request, because a connection that closes at once makes the daemon print a complaint.
fn listening(runtime: &Path, port: u16) -> bool {
    UnixStream::connect(runtime.join("bus")).is_ok() && display_answers(port)
}

fn display_answers(port: u16) -> bool {
    let Ok(mut page) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = page.set_read_timeout(Some(Duration::from_secs(1)));
    if page.write_all(b"GET / HTTP/1.0\r\n\r\n").is_err() {
        return false;
    }
    let mut status = [0; 5];
    page.read_exact(&mut status).is_ok() && &status == b"HTTP/"
}

/// A TCP port that is free on the loopback address now. `gtk4-broadwayd` serves its page on 8080 by default, which another test process may hold, so each process asks for a port of its own.
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("a free loopback port")
        .port()
}

fn on_path(tool: &str) -> bool {
    env::var_os("PATH")
        .is_some_and(|path| env::split_paths(&path).any(|dir| dir.join(tool).is_file()))
}

/// Destroys every window that a test left open, so that the next test does not find them.
fn close_windows() {
    let toplevels = gtk::Window::toplevels();
    let windows: Vec<gtk::Window> = (0..toplevels.n_items())
        .filter_map(|index| toplevels.item(index))
        .filter_map(|object| object.downcast::<gtk::Window>().ok())
        .collect();
    for window in windows {
        window.destroy();
    }
}
