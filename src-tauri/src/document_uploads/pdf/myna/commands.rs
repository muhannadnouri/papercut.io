use super::{
    layout, models,
    page::{PageReader, TextVisibility},
    MAX_DETECTOR_PIXELS,
};
use crate::document_uploads::pdf::page_text::{validate, PageOcr, PageTextBlock, PageTextLayer};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::{
    io::Cursor,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

#[derive(Default)]
pub(crate) struct MynaState {
    reader: Mutex<Option<(String, PageReader)>>,
    installing: Mutex<()>,
    cancel_install: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelStatus {
    installed: bool,
    has_files: bool,
    download_bytes: u64,
}

fn root<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?
        .join("models")
        .join("myna-ocr")
        .join(models::REVISION))
}

fn main_window<R: Runtime>(window: &WebviewWindow<R>) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Myna OCR is only available in the main window.".into());
    }
    Ok(())
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "Myna is unavailable. Restart Papercut and try again.".into())
}

async fn background<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) fn myna_ocr_status<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
) -> Result<ModelStatus, String> {
    main_window(&window)?;
    let dir = root(&app)?;
    Ok(ModelStatus {
        installed: models::present(&dir),
        has_files: dir.exists(),
        download_bytes: models::download_bytes(),
    })
}

#[tauri::command]
pub(crate) async fn myna_ocr_install<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
) -> Result<(), String> {
    main_window(&window)?;
    background(move || {
        let state = app.state::<MynaState>();
        let _installing = state
            .installing
            .try_lock()
            .map_err(|_| "Myna is already downloading.")?;
        state.cancel_install.store(false, Ordering::Relaxed);
        let reader = lock(&state.reader)?;
        if reader.is_some() {
            return Err("Wait for text recognition to finish before installing Myna.".into());
        }
        models::install(&root(&app)?, &state.cancel_install)
    })
    .await
}

#[tauri::command]
pub(crate) fn myna_ocr_cancel_install<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
) -> Result<(), String> {
    main_window(&window)?;
    app.state::<MynaState>()
        .cancel_install
        .store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) async fn myna_ocr_remove<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
) -> Result<(), String> {
    main_window(&window)?;
    background(move || {
        let state = app.state::<MynaState>();
        let _installing = state
            .installing
            .try_lock()
            .map_err(|_| "Wait for the Myna download to finish.")?;
        let reader = lock(&state.reader)?;
        if reader.is_some() {
            return Err("Wait for text recognition to finish before removing Myna.".into());
        }
        let dir = root(&app)?;
        models::remove(&dir.with_extension("installing"))?;
        models::remove(&dir)
    })
    .await
}

#[tauri::command]
pub(crate) async fn myna_ocr_start<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    job: String,
) -> Result<(), String> {
    main_window(&window)?;
    if job.is_empty() || job.len() > 100 {
        return Err("Invalid Myna job.".into());
    }
    background(move || {
        let state = app.state::<MynaState>();
        let _installing = state
            .installing
            .try_lock()
            .map_err(|_| "Wait for the Myna download to finish.")?;
        let mut reader = lock(&state.reader)?;
        if reader.is_some() {
            return Err("Another Myna job is in progress.".into());
        }
        *reader = Some((job, models::load(&root(&app)?, || Ok(()))?));
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn myna_ocr_close<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    job: String,
) -> Result<(), String> {
    main_window(&window)?;
    background(move || {
        let state = app.state::<MynaState>();
        let mut reader = lock(&state.reader)?;
        if reader.as_ref().is_some_and(|(key, _)| key == &job) {
            *reader = None;
        }
        Ok(())
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RasterPage {
    native: PageTextLayer,
    png: String,
    visibility: TextVisibility,
}

#[tauri::command]
pub(crate) async fn myna_ocr_recognize<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    job: String,
    page: RasterPage,
) -> Result<Option<PageTextLayer>, String> {
    main_window(&window)?;
    background(move || {
        let state = app.state::<MynaState>();
        let mut active = lock(&state.reader)?;
        let (_, reader) = active
            .as_mut()
            .filter(|(key, _)| *key == job)
            .ok_or("Myna job is closed.")?;
        validate(&page.native)?;
        if page.native.ocr.is_some() || page.native.page_index >= super::super::index::MAX_PDF_PAGES
        {
            return Err("Invalid source text for Myna OCR.".into());
        }
        let raster = decode_png(&page.png, &page.native)?;
        recognize_layer(reader, &raster, &page.native, page.visibility)
    })
    .await
}

fn decode_png(png: &str, layer: &PageTextLayer) -> Result<DynamicImage, String> {
    if png.len() > 50_000_000 {
        return Err("Myna input image exceeds the page limit.".into());
    }
    let bytes = STANDARD
        .decode(png)
        .map_err(|_| "Myna input is not a PNG page.")?;
    let reader = || ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Png);
    let (width, height) = reader()
        .into_dimensions()
        .map_err(|error| error.to_string())?;
    if u64::from(width) * u64::from(height) > MAX_DETECTOR_PIXELS as u64
        || width > 4096
        || height > 4096
        || ((f64::from(width) / f64::from(height))
            / (f64::from(layer.width) / f64::from(layer.height))
            - 1.0)
            .abs()
            > 0.02
    {
        return Err("Myna input raster does not match the source page.".into());
    }
    let mut reader = reader();
    let mut limits = Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(120 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|error| error.to_string())
}

pub(super) fn recognize_layer(
    reader: &mut PageReader,
    raster: &DynamicImage,
    native: &PageTextLayer,
    visibility: TextVisibility,
) -> Result<Option<PageTextLayer>, String> {
    let (lines, rotation, deskewed) = reader
        .recognize(&raster.to_luma8(), native, visibility)
        .map_err(|error| error.to_string())?;
    let (ordered, reading_layout) = layout::analyze(
        &lines,
        deskewed,
        (rotation == 0).then_some((raster, native.width, native.height)),
    );
    if ordered.is_empty() {
        return Ok(None);
    }
    let mut layer = native.clone();
    layer.ocr = Some(PageOcr::Myna {
        model_revision: models::REVISION.into(),
        text_rotation: rotation,
        reading_layout: Some(reading_layout),
    });
    layer.blocks = ordered
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let [x0, y0, x1, y1] = line.bounds;
            let x0 = x0.clamp(0.0, native.width);
            let y0 = y0.clamp(0.0, native.height);
            let x1 = x1.clamp(x0, native.width);
            let y1 = y1.clamp(y0, native.height);
            PageTextBlock {
                text: format!("{}\n", line.text.trim()),
                bounds: [x0, y0, x1 - x0, y1 - y0],
                order: index as u32,
                confidence: None,
            }
        })
        .collect();
    validate(&layer)?;
    Ok(Some(layer))
}
