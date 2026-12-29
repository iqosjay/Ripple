//! Only the question crosses stdin. Neither credentials nor other service settings enter argv.
use std::{
    env,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Provider {
    python: PathBuf,
    script: PathBuf,
    key_file: PathBuf,
}

pub(super) enum Failure {
    Busy,
    Timeout,
    Other,
}

impl From<std::io::Error> for Failure {
    fn from(_: std::io::Error) -> Self {
        Self::Other
    }
}

impl Provider {
    pub(super) fn load() -> Option<Self> {
        let path = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_file())
        };
        Some(Self {
            python: path("RIPPLE_SES_PYTHON")?,
            script: path("RIPPLE_AI_SCRIPT")?,
            key_file: path("RIPPLE_AI_KEY_FILE")?,
        })
    }

    pub(super) fn ask(&self, prompt: &str) -> Result<String, Failure> {
        let mut command = Command::new(&self.python);
        command
            .args(["-I", "-B"])
            .arg(&self.script)
            .env_clear()
            .env("RIPPLE_AI_KEY_FILE", &self.key_file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        if let Some(root) = env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        let mut child = command.spawn()?;
        let result = (|| {
            let deadline = Instant::now() + Duration::from_secs(24);
            child
                .stdin
                .take()
                .ok_or(Failure::Other)?
                .write_all(prompt.as_bytes())?;
            let mut output = child.stdout.take().ok_or(Failure::Other)?.take(4097);
            let reader = thread::Builder::new().spawn(move || {
                let mut bytes = Vec::new();
                output.read_to_end(&mut bytes).map(|_| bytes)
            })?;
            loop {
                if let Some(status) = child.try_wait()? {
                    let bytes = reader.join().map_err(|_| Failure::Other)??;
                    return match status.code() {
                        Some(0) if bytes.len() <= 4096 => {
                            String::from_utf8(bytes).map_err(|_| Failure::Other)
                        }
                        Some(2) => Err(Failure::Busy),
                        Some(3) => Err(Failure::Timeout),
                        _ => Err(Failure::Other),
                    };
                }
                if Instant::now() >= deadline {
                    return Err(Failure::Timeout);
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
