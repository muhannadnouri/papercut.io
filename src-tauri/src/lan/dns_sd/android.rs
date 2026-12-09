//! Android DNS-SD through the library-transfer plugin's Kotlin `NsdManager` bridge.
//!
//! One bridge serves every service type it allows (`SERVICES` in
//! `TransferDiscovery.kt`): library transfer browses and advertises
//! `_papercut-xfer._tcp`, casting browses `_googlecast._tcp`. The plugin keeps
//! one slot per service type, so the two never cut each other off.
use super::{Adapter, Event, Service, Status};
use serde::Deserialize;

pub struct Nsd<R: tauri::Runtime> {
    app: tauri::AppHandle<R>,
    /// `discoveryStart` arguments, `service` and `id` included.
    args: serde_json::Value,
    started: bool,
}
#[derive(Deserialize)]
struct Response {
    events: Vec<Event>,
}
#[derive(Deserialize)]
struct StartResponse {
    state: Status,
}
impl<R: tauri::Runtime> Nsd<R> {
    /// `args` must carry the plugin's `DiscoveryArgs` fields (`id`, `interfaceName`,
    /// `interfaceIndex`, `addresses`, and for advertising `name`, `port`, `mode`);
    /// `service` is set here.
    ///
    /// Example: `Nsd::new(&app, Service(c"_googlecast._tcp"), json!({"id": 3, …}))`.
    pub fn new(
        app: &tauri::AppHandle<R>,
        service: Service,
        mut args: serde_json::Value,
    ) -> Result<Self, Status> {
        args["service"] = service.0.to_str().map_err(|_| Status::Unavailable)?.into();
        Ok(Self {
            app: app.clone(),
            args,
            started: false,
        })
    }
    /// The `{id, service}` pair that names this request to `discoveryPoll`/`discoveryStop`.
    fn target(&self) -> serde_json::Value {
        serde_json::json!({"id": self.args["id"], "service": self.args["service"]})
    }
    fn start(&mut self, browse: bool) -> Result<(), Status> {
        let mut args = self.args.clone();
        args["browse"] = browse.into();
        let response: StartResponse =
            tauri_plugin_library_transfer::discovery_call(&self.app, "discoveryStart", args)
                .map_err(|_| Status::Unavailable)?;
        if response.state != Status::Starting {
            return Err(response.state);
        }
        self.started = true;
        Ok(())
    }
    fn stop(&mut self) -> Result<(), Status> {
        if self.started {
            let result: Result<(), _> = tauri_plugin_library_transfer::discovery_call(
                &self.app,
                "discoveryStop",
                self.target(),
            );
            self.started = false;
            result.map_err(|_| Status::Unavailable)?;
        }
        Ok(())
    }
}
impl<R: tauri::Runtime> Adapter for Nsd<R> {
    fn browse(&mut self) -> Result<(), Status> {
        self.start(true)
    }
    fn publish(&mut self, enabled: bool) -> Result<(), Status> {
        if enabled {
            self.start(false)
        } else {
            self.stop()
        }
    }
    fn poll(&mut self) -> Result<Vec<Event>, Status> {
        if !self.started {
            return Ok(vec![]);
        }
        let response: Response = tauri_plugin_library_transfer::discovery_call(
            &self.app,
            "discoveryPoll",
            self.target(),
        )
        .map_err(|_| Status::Unavailable)?;
        Ok(response.events)
    }
}
impl<R: tauri::Runtime> Drop for Nsd<R> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
