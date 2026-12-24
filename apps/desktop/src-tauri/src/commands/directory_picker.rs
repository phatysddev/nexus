use super::*;
#[cfg(any(target_os = "linux", target_os = "windows", all(test, unix)))]
use std::process::{Output, Stdio};
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering},
};
use std::time::Duration;
use tauri::{Webview, ipc::JavaScriptChannelId};
use tokio::sync::oneshot;
#[cfg(any(target_os = "linux", target_os = "windows", all(test, unix)))]
use tokio::{io::AsyncReadExt, process::Command};

#[cfg(target_os = "macos")]
#[path = "macos_directory_picker.rs"]
mod macos;

const PICKER_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct DirectoryPicker {
    next_id: AtomicU32,
    active: Mutex<Option<PickerRequest>>,
}

struct PickerRequest {
    id: u32,
    cancel: Option<oneshot::Sender<()>>,
}

#[tauri::command]
pub async fn pick_directory(
    picker: State<'_, DirectoryPicker>,
    webview: Webview,
    on_started: Option<JavaScriptChannelId>,
) -> Result<Option<String>, String> {
    let id = picker.next_id.fetch_add(1, Ordering::Relaxed);
    let (cancel, mut cancelled) = oneshot::channel();
    {
        let mut active = picker.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.is_some() {
            return Err("A folder picker is already open. You can enter the path directly.".into());
        }
        *active = Some(PickerRequest {
            id,
            cancel: Some(cancel),
        });
    }

    let notify = on_started.map_or(Ok(()), |channel| {
        channel.channel_on(webview.clone()).send(id)
    });
    let result = match notify {
        Ok(()) => {
            #[cfg(target_os = "macos")]
            {
                macos::pick_folder(webview, id, &mut cancelled, PICKER_TIMEOUT).await
            }
            #[cfg(not(target_os = "macos"))]
            {
                pick_folder(&mut cancelled).await
            }
        }
        Err(error) => Err(err_str(error)),
    };
    let mut active = picker.active.lock().unwrap_or_else(|e| e.into_inner());
    *active = None;
    result
}

#[tauri::command]
pub fn cancel_directory_picker(picker: State<'_, DirectoryPicker>, id: u32) {
    let mut active = picker.active.lock().unwrap_or_else(|e| e.into_inner());
    // Keep the picker registered until its process has been reaped.
    if let Some(request) = active.as_mut().filter(|request| request.id == id)
        && let Some(cancel) = request.cancel.take()
    {
        let _ = cancel.send(());
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", all(test, unix)))]
async fn run_picker(
    command: &mut Command,
    cancelled: &mut oneshot::Receiver<()>,
    timeout: Duration,
) -> std::io::Result<Option<Output>> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let pipe_error = || std::io::Error::other("Could not read folder picker output.");
    let mut stdout = child.stdout.take().ok_or_else(pipe_error)?;
    let mut stderr = child.stderr.take().ok_or_else(pipe_error)?;

    let read_output = async {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let (status, _, _) = tokio::try_join!(
            child.wait(),
            stdout.read_to_end(&mut out),
            stderr.read_to_end(&mut err),
        )?;
        Ok(Output {
            status,
            stdout: out,
            stderr: err,
        })
    };

    let result = tokio::select! {
        biased;
        _ = cancelled => Ok(None),
        result = tokio::time::timeout(timeout, read_output) => match result {
            Ok(output) => output.map(Some),
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "The folder picker timed out. Enter the path directly or try again.",
            )),
        },
    };
    if !matches!(result, Ok(Some(_))) {
        child.kill().await?;
    }
    result
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn selected_path(output: &Output) -> Option<String> {
    let path = String::from_utf8_lossy(&output.stdout);
    let path = path.trim_end_matches(['\r', '\n']);
    (!path.is_empty()).then(|| path.to_owned())
}

#[cfg(not(target_os = "macos"))]
async fn pick_folder(cancelled: &mut oneshot::Receiver<()>) -> Result<Option<String>, String> {
    #[cfg(target_os = "linux")]
    {
        for (program, args) in [
            (
                "zenity",
                &[
                    "--file-selection",
                    "--directory",
                    "--title=Select project workspace directory",
                ][..],
            ),
            ("kdialog", &["--getexistingdirectory", "."][..]),
        ] {
            let result =
                run_picker(Command::new(program).args(args), cancelled, PICKER_TIMEOUT).await;
            match result {
                Ok(None) => return Ok(None),
                Ok(Some(output)) if output.status.success() => return Ok(selected_path(&output)),
                Ok(Some(output)) if output.status.code() == Some(1) => return Ok(None),
                Ok(Some(_)) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(err_str(error)),
            }
        }
        Err("Could not open a directory picker. Enter the path directly.".into())
    }

    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; \
            $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
            if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
        let Some(output) = run_picker(&mut command, cancelled, PICKER_TIMEOUT)
            .await
            .map_err(err_str)?
        else {
            return Ok(None);
        };
        if output.status.success() {
            return Ok(selected_path(&output));
        }
        Err("Could not open the folder picker. Enter the path directly or try again.".into())
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = cancelled;
        Err("Directory picker is not supported on this platform".into())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn picker_returns_none_when_cancelled() {
        let (cancel, mut cancelled) = oneshot::channel();
        cancel.send(()).unwrap();
        let output = run_picker(
            Command::new("sleep").arg("30"),
            &mut cancelled,
            PICKER_TIMEOUT,
        )
        .await
        .unwrap();
        assert!(output.is_none());
    }

    #[tokio::test]
    async fn picker_times_out_instead_of_waiting_for_the_process() {
        let (_cancel, mut cancelled) = oneshot::channel();
        let error = run_picker(
            Command::new("sleep").arg("30"),
            &mut cancelled,
            Duration::from_millis(20),
        )
        .await
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }
}
