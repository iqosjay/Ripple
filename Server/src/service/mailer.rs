//! Invoke the isolated Tencent SES helper with a private pipe. No recipient or code in argv.
use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub(super) struct Mailer {
    python: PathBuf,
    script: PathBuf,
    config: PathBuf,
}

fn path(name: &str) -> io::Result<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|value| value.is_absolute() && value.is_file())
        .ok_or_else(|| io::Error::other(format!("Missing or invalid {name}")))
}

impl Mailer {
    pub(super) fn load() -> io::Result<Self> {
        let sender = Self {
            python: path("RIPPLE_SES_PYTHON")?,
            script: path("RIPPLE_SES_SCRIPT")?,
            config: path("RIPPLE_SES_CONFIG")?,
        };
        sender.invoke(None)?;
        Ok(sender)
    }

    pub(super) fn send(&self, email: &str, code: &str, reset: bool) -> io::Result<()> {
        self.invoke(Some((email, code, reset)))
    }

    fn invoke(&self, data: Option<(&str, &str, bool)>) -> io::Result<()> {
        let mut command = Command::new(&self.python);
        command
            .args(["-I", "-B"])
            .arg(&self.script)
            .env_clear()
            .env("RIPPLE_SES_CONFIG", &self.config)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        if let Some(root) = env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        if data.is_none() {
            command.arg("--check");
        } else if matches!(data, Some((_, _, true))) {
            command.arg("--reset");
        }
        let mut child = command.spawn()?;
        let result = (|| {
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("Missing mail pipe"))?;
            if let Some((email, code, _)) = data {
                writeln!(stdin, "{email}\n{code}")?;
            }
            drop(stdin);
            let deadline = Instant::now() + Duration::from_secs(9);
            loop {
                if let Some(status) = child.try_wait()? {
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(io::Error::other("SES helper failed"))
                    };
                }
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                thread::sleep(Duration::from_millis(20));
            }
        })();
        if result.is_err() {
            let _ = child.kill();
            let _ = child.wait();
        }
        result
    }
}
