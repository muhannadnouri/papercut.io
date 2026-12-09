//! Keeps a Cast session alive on Android with the screen off: a `mediaPlayback`
//! foreground service holding a partial wake lock and a Wi-Fi lock, shown as a
//! "Casting to <TV>" notification with a Stop action. Other platforms get an
//! empty plugin; desktop processes are not suspended, iOS casting is deferred.
//!
//! See "Stage 7" in `docs/chromecast-casting.md`.
use tauri::{
    plugin::{Builder, TauriPlugin},
    AppHandle, Runtime,
};

/// What the notification says, in the app's language (the frontend translates).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Notice {
    /// Notification title, e.g. "Casting to Living Room TV".
    pub title: String,
    /// Label of the Stop action, e.g. "Stop casting".
    pub stop: String,
    /// Notification channel name shown in Android settings, e.g. "Casting".
    pub channel: String,
}

/// Registers the plugin. `on_stop` runs when the user taps Stop in the
/// notification; it should end the Cast session (the service is already going).
///
/// Example: `.plugin(tauri_plugin_cast::init(|app| app.state::<CastState>().end()))`.
pub fn init<R: Runtime>(on_stop: impl Fn(&AppHandle<R>) + Send + Sync + 'static) -> TauriPlugin<R> {
    #[cfg(not(target_os = "android"))]
    {
        let _ = on_stop;
        Builder::new("cast").build()
    }
    #[cfg(target_os = "android")]
    {
        use tauri::{ipc::Channel, Manager};
        let on_stop = std::sync::Arc::new(on_stop);
        Builder::new("cast")
            .setup(move |app, api| {
                let handle = api.register_android_plugin("io.papercut.cast", "CastPlugin")?;
                let app = app.clone();
                let stopped: Channel<serde_json::Value> = Channel::new(move |_| {
                    on_stop(&app);
                    Ok(())
                });
                api.app().manage(Service { handle, stopped });
                Ok(())
            })
            .build()
    }
}

#[cfg(target_os = "android")]
struct Service<R: Runtime> {
    handle: tauri::plugin::PluginHandle<R>,
    stopped: tauri::ipc::Channel<serde_json::Value>,
}

#[cfg(target_os = "android")]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct StartArgs<'a> {
    #[serde(flatten)]
    notice: &'a Notice,
    on_stop: &'a tauri::ipc::Channel<serde_json::Value>,
}

/// Starts (or updates) the foreground service. Blocks on the Android main thread,
/// so call it from a worker thread, never from a synchronous command.
#[cfg(target_os = "android")]
pub fn start<R: Runtime>(app: &AppHandle<R>, notice: &Notice) -> Result<(), String> {
    use tauri::Manager;
    let service = app.state::<Service<R>>();
    let args = StartArgs {
        notice,
        on_stop: &service.stopped,
    };
    service
        .handle
        .run_mobile_plugin::<serde_json::Value>("start", args)
        .map(drop)
        .map_err(|err| err.to_string())
}

/// Stops the foreground service and releases its locks. Same threading rule as `start`.
#[cfg(target_os = "android")]
pub fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    use tauri::Manager;
    app.state::<Service<R>>()
        .handle
        .run_mobile_plugin::<serde_json::Value>("stop", ())
        .map(drop)
        .map_err(|err| err.to_string())
}
