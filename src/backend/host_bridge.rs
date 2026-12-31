use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

pub struct HostBridge;

impl HostBridge {
    /// Returns true if running within a Flatpak sandbox container.
    pub fn is_flatpak() -> bool {
        Path::new("/.flatpak-info").exists()
    }

    /// Wraps a command so it executes on the host OS if running inside Flatpak.
    pub fn wrap_command(cmd: &str, args: &[&str]) -> Command {
        if Self::is_flatpak() {
            let mut c = Command::new("flatpak-spawn");
            c.arg("--host");
            c.arg(cmd);
            c.args(args);
            c
        } else {
            let mut c = Command::new(cmd);
            c.args(args);
            c
        }
    }

    /// Resolves the absolute path of a binary on the host system.
    pub fn which(binary: &str) -> Option<String> {
        if binary.is_empty() || binary.contains('\0') {
            return None;
        }

        if Self::is_flatpak() {
            let output = Command::new("flatpak-spawn")
                .args(["--host", "sh", "-c", "command -v -- \"$1\"", "_", binary])
                .output()
                .ok()?;
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
            return None;
        }

        if binary.contains('/') {
            let p = std::path::Path::new(binary);
            if let Ok(meta) = std::fs::metadata(p) {
                if meta.is_file() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if meta.permissions().mode() & 0o111 != 0 {
                            return Some(binary.to_string());
                        }
                    }
                    #[cfg(not(unix))]
                    return Some(binary.to_string());
                }
            }
            return None;
        }

        let path_var = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(binary);
            if let Ok(meta) = std::fs::metadata(&candidate) {
                if meta.is_file() {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if meta.permissions().mode() & 0o111 == 0 {
                            continue;
                        }
                    }
                    return Some(candidate.to_string_lossy().into_owned());
                }
            }
        }
        None
    }

    /// Executes a command on the host with a default 30-second timeout.
    pub fn run_command(cmd: &str, args: &[&str]) -> Result<(i32, String, String), String> {
        Self::run_command_timeout(cmd, args, std::time::Duration::from_secs(30))
    }

    /// Executes a command on the host with an explicit timeout and returns
    /// `(exit_code, stdout, stderr)`.
    pub fn run_command_timeout(
        cmd: &str,
        args: &[&str],
        timeout: std::time::Duration,
    ) -> Result<(i32, String, String), String> {
        let mut command = Self::wrap_command(cmd, args);
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to execute '{}': {}", cmd, e))?;

        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();

        let out_thread = std::thread::spawn(move || -> Vec<u8> {
            use std::io::Read;
            let mut buf = Vec::new();
            if let Some(mut s) = stdout_pipe {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        });

        let err_thread = std::thread::spawn(move || -> Vec<u8> {
            use std::io::Read;
            let mut buf = Vec::new();
            if let Some(mut s) = stderr_pipe {
                let _ = s.read_to_end(&mut buf);
            }
            buf
        });

        let start = std::time::Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break st,
                Ok(None) => {
                    if start.elapsed() >= timeout {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = out_thread.join();
                        let _ = err_thread.join();
                        return Err(format!(
                            "Command '{}' timed out after {}s",
                            cmd,
                            timeout.as_secs()
                        ));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => {
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(format!("Failed waiting for '{}': {}", cmd, e));
                }
            }
        };

        let stdout_bytes = out_thread.join().unwrap_or_default();
        let stderr_bytes = err_thread.join().unwrap_or_default();
        let code = status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
        let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();

        Ok((code, stdout, stderr))
    }

    /// Translates a possibly Flatpak-prefixed `/run/host/...` path into a host OS path.
    pub fn host_path(path: &Path) -> String {
        let s = path.to_string_lossy();
        if let Some(stripped) = s.strip_prefix("/run/host") {
            if stripped.is_empty() {
                "/".to_string()
            } else {
                stripped.to_string()
            }
        } else {
            s.to_string()
        }
    }

    /// Executes a command via Polkit pkexec for privilege elevation.
    pub fn run_privileged(args: &[&str]) -> Result<(i32, String, String), String> {
        Self::run_command("pkexec", args)
    }

    /// Executes a command via Polkit pkexec while piping `stdin_data` to its standard input.
    pub fn run_privileged_with_stdin(
        args: &[&str],
        stdin_data: &str,
    ) -> Result<(i32, String, String), String> {
        let mut command = Self::wrap_command("pkexec", args);
        command.stdin(Stdio::piped());
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to spawn privileged command: {}", e))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(stdin_data.as_bytes())
                .map_err(|e| format!("Failed to write stdin to privileged command: {}", e))?;
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for privileged command: {}", e))?;

        let code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        Ok((code, stdout, stderr))
    }

    /// Spawns a process and streams merged stdout and stderr line-by-line into a callback.
    pub fn spawn_streaming<F>(
        cmd: &str,
        args: &[&str],
        privileged: bool,
        mut on_line: F,
    ) -> Result<i32, String>
    where
        F: FnMut(String),
    {
        let mut command = if privileged {
            let mut full_args = vec![cmd];
            full_args.extend_from_slice(args);
            Self::wrap_command("pkexec", &full_args)
        } else {
            Self::wrap_command(cmd, args)
        };

        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());

        let mut child = command
            .spawn()
            .map_err(|e| format!("Failed to spawn process '{}': {}", cmd, e))?;

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let (tx, rx) = std::sync::mpsc::channel();
        let tx_err = tx.clone();

        let handle_out = std::thread::spawn(move || {
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx.send(line);
                }
            }
        });

        let handle_err = std::thread::spawn(move || {
            if let Some(err) = stderr {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    if !line.is_empty() {
                        let _ = tx_err.send(line);
                    }
                }
            }
        });

        // Consume merged lines in real-time as either pipe produces output
        for line in rx {
            on_line(line);
        }

        let _ = handle_out.join();
        let _ = handle_err.join();

        let status = child
            .wait()
            .map_err(|e| format!("Failed waiting for child process: {}", e))?;

        Ok(status.code().unwrap_or(-1))
    }
}
