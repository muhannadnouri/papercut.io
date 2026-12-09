fn main() {
    tauri_plugin::Builder::new(&["start", "stop"])
        .android_path("android")
        .build();
}
