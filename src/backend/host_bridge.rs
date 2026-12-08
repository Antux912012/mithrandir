use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static SECRET_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Ephemeral 0600 file in `$XDG_RUNTIME_DIR` (or `temp_dir`) unlinked automatically on drop.
pub struct TempSecretFile {
    path: PathBuf,
}

impl TempSecretFile {
    pub fn create(prefix: &str, contents: &str) -> Result<Self, String> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let seq = SECRET_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!("{}-{}-{}.sec", prefix, std::process::id(), seq));
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&path)
                .map_err(|e| format!("Failed to create secret temp file: {}", e))?;
            if let Err(e) = f.write_all(contents.as_bytes()) {
                let _ = std::fs::remove_file(&path);
                return Err(format!("Failed to write secret temp file: {}", e));
            }
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&path, contents.as_bytes())
                .map_err(|e| format!("Failed to write secret temp file: {}", e))?;
        }
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSecretFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

pub struct HostBridge;

impl HostBridge {
    /// Returns true if running within a Flatpak sandbox container.
    pub fn is_flatpak() -> bool {
        Path::new("/.flatpak-info").exists()
    }

    /// Returns true if running within a Snap sandbox container.
    pub fn is_snap() -> bool {
        std::env::var_os("SNAP").is_some()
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
        let mut cmd = if Self::is_flatpak() {
            let mut c = Command::new("flatpak-spawn");
            c.args(["--host", "which", binary]);
            c
        } else {
            let mut c = Command::new("which");
            c.arg(binary);
            c
        };

        if let Ok(output) = cmd.output() {
            if output.status.success() {
                let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !path.is_empty() {
                    return Some(path);
                }
            }
        }
        None
    }

    /// Executes a command on the host and returns (exit_code, stdout, stderr).
    pub fn run_command(cmd: &str, args: &[&str]) -> Result<(i32, String, String), String> {
        let mut command = Self::wrap_command(cmd, args);
        let output = command
            .output()
            .map_err(|e| format!("Failed to execute '{}': {}", cmd, e))?;

        let code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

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

    /// Executes `cmd` with environment variables passed via `execve` `envp` (never on CLI cmdline).
    pub fn run_command_with_env(
        cmd: &str,
        args: &[&str],
        envs: &[(&str, &str)],
    ) -> Result<(i32, String, String), String> {
        let mut command = Self::wrap_command(cmd, args);
        for &(k, v) in envs {
            command.env(k, v);
        }
        let output = command
            .output()
            .map_err(|e| format!("Failed to execute '{}': {}", cmd, e))?;
        Ok((
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).to_string(),
            String::from_utf8_lossy(&output.stderr).to_string(),
        ))
    }

    /// Pipes stdout of `pkexec left_args...` directly into stdin of `pkexec right_args...` without `sh -c`.
    pub fn run_privileged_pipeline(left_args: &[&str], right_args: &[&str]) -> Result<(), String> {
        let mut left_cmd = Self::wrap_command("pkexec", left_args);
        left_cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut left = left_cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn left pipeline stage: {}", e))?;

        let Some(left_out) = left.stdout.take() else {
            let _ = left.wait();
            return Err("Failed to capture left pipeline stdout".to_string());
        };

        let mut right_cmd = Self::wrap_command("pkexec", right_args);
        right_cmd
            .stdin(Stdio::from(left_out))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let right = match right_cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = left.wait();
                return Err(format!("Failed to spawn right pipeline stage: {}", e));
            }
        };

        let right_out = right
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for right pipeline stage: {}", e));
        let left_out_res = left
            .wait_with_output()
            .map_err(|e| format!("Failed waiting for left pipeline stage: {}", e));

        let ro = right_out?;
        let lo = left_out_res?;

        if !lo.status.success() {
            return Err(format!(
                "Pipeline source failed ({}): {}",
                lo.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&lo.stderr).trim()
            ));
        }
        if !ro.status.success() {
            return Err(format!(
                "Pipeline destination failed ({}): {}",
                ro.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&ro.stderr).trim()
            ));
        }
        Ok(())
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
