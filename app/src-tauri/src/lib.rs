//! The window. It shows what the core found and passes on what the user chose.
//! The page never sends paths, only numbers of items from the last scan.

mod icons;
mod session;
mod trash;

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use freespace_scan::Space;
use session::{Choice, CleanEvent, Failure, ScanEvent, ScanResult, Session, Summary};
use tauri::{AppHandle, Manager, RunEvent, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;

/// How long quitting waits for the item being removed.
const LAST_ITEM: Duration = Duration::from_secs(30);

type Shared<'a> = State<'a, Arc<Session>>;

#[tauri::command]
fn disk(session: Shared<'_>) -> Result<Space, Failure> {
    session.disk()
}

#[tauri::command]
async fn scan(session: Shared<'_>, events: Channel<ScanEvent>) -> Result<ScanResult, Failure> {
    let session = Arc::clone(&session);
    // A closed window cannot receive events. The scan is read-only and simply ends.
    in_background(move || session.scan(&|e| drop(events.send(e)))).await
}

#[tauri::command]
async fn clean(
    session: Shared<'_>,
    choice: Choice,
    events: Channel<CleanEvent>,
) -> Result<Summary, Failure> {
    let session = Arc::clone(&session);
    // A closed window cannot receive events. `run` lets the item in progress finish.
    in_background(move || session.clean(&choice, &|e| drop(events.send(e)))).await
}

/// Deletes volumes and images of Docker that the user decided on. There is no way back.
#[tauri::command]
async fn erase(
    session: Shared<'_>,
    choice: Choice,
    events: Channel<CleanEvent>,
) -> Result<Summary, Failure> {
    let session = Arc::clone(&session);
    in_background(move || session.erase(&choice, &|e| drop(events.send(e)))).await
}

/// Moves items the user decided on to the Trash of the system.
#[tauri::command]
async fn discard(
    session: Shared<'_>,
    choice: Choice,
    events: Channel<CleanEvent>,
) -> Result<Summary, Failure> {
    let session = Arc::clone(&session);
    in_background(move || session.trash(&choice, &mut trash::put, &|e| drop(events.send(e)))).await
}

#[tauri::command]
fn open_trash(app: AppHandle) -> Result<(), Failure> {
    let place = if cfg!(windows) {
        "shell:RecycleBinFolder".into()
    } else if cfg!(target_os = "linux") {
        "trash:///".into()
    } else {
        let home = app.path().home_dir().map_err(Failure::other)?;
        home.join(".Trash").to_string_lossy().into_owned()
    };
    app.opener()
        .open_path(place, None::<&str>)
        .map_err(Failure::other)
}

/// Item id to a picture of the program behind it.
#[tauri::command]
async fn icons(session: Shared<'_>, choice: Choice) -> Result<HashMap<usize, String>, Failure> {
    let session = Arc::clone(&session);
    in_background(move || {
        let apps = session.apps_of(&choice)?;
        Ok(apps
            .into_iter()
            .filter_map(|(id, app)| Some((id, icons::of(&app)?)))
            .collect())
    })
    .await
}

/// Finishes the item in progress and leaves the rest alone.
#[tauri::command]
fn stop(session: Shared<'_>) {
    session.stop();
}

#[tauri::command]
fn reveal(app: AppHandle, session: Shared<'_>, scan: u32, id: usize) -> Result<(), Failure> {
    show(&app, session.path_of(scan, id)?)
}

#[tauri::command]
fn reveal_kept(app: AppHandle, session: Shared<'_>) -> Result<(), Failure> {
    show(&app, session.kept_dir())
}

/// Full Disk Access can only be given by hand, in System Settings.
#[tauri::command]
fn open_access(app: AppHandle) -> Result<(), Failure> {
    app.opener()
        .open_url(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
            None::<&str>,
        )
        .map_err(Failure::other)
}

fn show(app: &AppHandle, path: PathBuf) -> Result<(), Failure> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(Failure::other)
}

async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(Failure::other)?
}

/// Opens the window and returns when the user quits.
///
/// # Errors
/// Fails when the window cannot be created.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let home = app.path().home_dir()?;
            app.manage(Arc::new(Session::new(home)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            disk,
            scan,
            clean,
            discard,
            erase,
            open_trash,
            stop,
            reveal,
            reveal_kept,
            open_access,
            icons
        ])
        .build(tauri::generate_context!())?
        .run(|app, event| {
            // The only event that comes both after closing the window and after Cmd+Q.
            if let RunEvent::Exit = event {
                // Whatever is still unfinished is settled by the next start.
                app.state::<Arc<Session>>().wind_down(LAST_ITEM);
            }
        });
    Ok(())
}
