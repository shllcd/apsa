#![cfg(unix)]

use std::error::Error;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHILD_ENV: &str = "APSA_SIGNAL_CHILD";
const READY: &str = "apsa-signal-ready";

#[test]
fn sigterm_triggers_shutdown() -> Result<(), Box<dyn Error>> {
    if std::env::var_os(CHILD_ENV).is_some() {
        let shutdown = apsa_core::Shutdown::on_signal()?;
        eprintln!("{READY}");
        futures_lite::future::block_on(shutdown.wait());
        assert!(shutdown.is_triggered());
        return Ok(());
    }

    let exe = std::env::current_exe()?;
    let mut child = Command::new(exe)
        .args(["--exact", "sigterm_triggers_shutdown", "--nocapture"])
        .env(CHILD_ENV, "1")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;

    let stderr = child.stderr.take().ok_or("child stderr is not captured")?;
    let mut lines = BufReader::new(stderr).lines();
    let ready = lines.next().transpose()?.is_some_and(|line| line.contains(READY));
    assert!(ready, "child did not report readiness");

    let status = Command::new("kill").args(["-TERM", &child.id().to_string()]).status()?;
    assert!(status.success(), "failed to signal the child");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait()? {
            assert!(status.success(), "child exited with {status}");
            return Ok(());
        }
        if Instant::now() > deadline {
            child.kill().ok();
            return Err("child did not exit after SIGTERM".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
