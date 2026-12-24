use crate::error::err_str;
use block2::RcBlock;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSModalResponseCancel, NSModalResponseOK, NSOpenPanel, NSWindow};
use std::{cell::RefCell, time::Duration};
use tauri::Webview;
use tokio::sync::oneshot;

type Selection = Result<Option<String>, String>;

thread_local! {
    static OPEN_PANEL: RefCell<Option<(u32, Retained<NSOpenPanel>)>> = const { RefCell::new(None) };
}

fn take_panel(id: u32) -> Option<Retained<NSOpenPanel>> {
    OPEN_PANEL.with_borrow_mut(|active| {
        active
            .take_if(|(open_id, _)| *open_id == id)
            .map(|(_, panel)| panel)
    })
}

fn show_panel(webview: &Webview, id: u32, completion: oneshot::Sender<Selection>) {
    if completion.is_closed() {
        return;
    }
    let Some(main_thread) = MainThreadMarker::new() else {
        let _ = completion.send(Err("Could not open the folder picker.".into()));
        return;
    };
    let window = webview.window();
    let native_window = match window.ns_window() {
        Ok(window) if !window.is_null() => window,
        _ => {
            let _ = completion.send(Err("Could not find the project window.".into()));
            return;
        }
    };
    // Tauri provides its live NSWindow. Borrow it on the main thread while the
    // window handle is alive and AppKit attaches the sheet.
    let parent = unsafe { &*native_window.cast::<NSWindow>() };
    let panel = NSOpenPanel::openPanel(main_thread);
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    OPEN_PANEL.with_borrow_mut(|active| *active = Some((id, panel.clone())));

    let completion = RefCell::new(Some(completion));
    let handler = RcBlock::new(move |response| {
        let Some(panel) = take_panel(id) else { return };
        panel.orderOut(None);
        let result = if response == NSModalResponseOK {
            panel
                .URL()
                .and_then(|url| url.path())
                .map(|path| Some(path.to_string()))
                .ok_or_else(|| "Could not read the selected folder path.".into())
        } else if response == NSModalResponseCancel {
            Ok(None)
        } else {
            Err("Could not open the folder picker. Enter the path directly or try again.".into())
        };
        if let Some(completion) = completion.borrow_mut().take() {
            let _ = completion.send(result);
        }
    });
    parent.makeKeyAndOrderFront(None);
    panel.beginSheetModalForWindow_completionHandler(parent, &handler);
}

pub(super) async fn pick_folder(
    webview: Webview,
    id: u32,
    cancelled: &mut oneshot::Receiver<()>,
    timeout: Duration,
) -> Selection {
    let (completion, mut finished) = oneshot::channel();
    let owner = webview.clone();
    webview
        .run_on_main_thread(move || show_panel(&owner, id, completion))
        .map_err(err_str)?;

    let cancelled_or_timed_out = tokio::select! {
        biased;
        _ = cancelled => Ok(None),
        result = &mut finished => return result.map_err(err_str)?,
        _ = tokio::time::sleep(timeout) => Err("The folder picker timed out. Enter the path directly or try again.".into()),
    };

    // If the main-thread open callback is still queued, closing the receiver
    // lets it skip presenting the sheet.
    finished.close();
    let (dismissed, dismissal) = oneshot::channel();
    webview
        .run_on_main_thread(move || {
            if let Some(panel) = take_panel(id) {
                // AppKit accepts an absent sender for programmatic cancellation.
                unsafe { panel.cancel(None) };
                panel.orderOut(None);
            }
            let _ = dismissed.send(());
        })
        .map_err(err_str)?;
    dismissal.await.map_err(err_str)?;
    cancelled_or_timed_out
}
