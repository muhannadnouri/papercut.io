//! Chromecast casting: discovery, the Cast v2 client and the LAN media server.
//! Everything casting owns lives under this folder; see `docs/chromecast-casting.md`
//! ("Code Layout And Removal") for the few seams outside it.
// shortcut: allow until Stage 3 wires these into Tauri commands; remove then.
#![allow(dead_code)]

pub mod media_server;
