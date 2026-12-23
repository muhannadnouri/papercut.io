use super::{
    layout, models,
    page::{PageReader, TextVisibility},
    MAX_DETECTOR_PIXELS,
};
use crate::document_uploads::pdf::page_text::{
    validate, PageOcr, PageTextBlock, PageTextLayer, ReadingBlock,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, GenericImageView, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::{
    io::Cursor,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
};
use tauri::{ipc::Channel, AppHandle, Manager, Runtime, WebviewWindow};

#[derive(Default)]
pub(crate) struct MynaState {
    active: Mutex<Option<Arc<Job>>>,
    work: Mutex<()>,
    installing: Mutex<()>,
    download: Mutex<Option<(u32, Arc<AtomicBool>)>>,
}

impl MynaState {
    pub(crate) fn page_reloading(&self) {
        if let Ok(mut active) = self.active.lock() {
            if let Some(job) = active.take() {
                job.cancelled.store(true, Ordering::Relaxed);
            }
        }
        if let Ok(Some((_, cancelled))) = self.download.lock().as_deref() {
            cancelled.store(true, Ordering::Relaxed);
        }
    }
}

struct Job {
    key: String,
    cancelled: AtomicBool,
    reader: Mutex<Option<PageReader>>,
}

impl Job {
    fn check(&self) -> Result<(), String> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err("Myna job is closed.".into());
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelStatus {
    installed: bool,
    has_files: bool,
    download_bytes: u64,
    download_pending: bool,
}

// A newer layout version invalidates reusable OCR when the user runs Myna again.
// Version 16 rebuilds staged pages with grouped headers and native rotation.
// Committed layouts stay readable until replaced.
pub(super) const LAYOUT_VERSION: u8 = 20;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RecognitionVersion {
    model_revision: &'static str,
    layout_version: u8,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModelProgress {
    status: &'static str,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: u64,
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
pub(crate) async fn myna_ocr_status<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
) -> Result<ModelStatus, String> {
    main_window(&window)?;
    background(move || {
        let dir = root(&app)?;
        Ok(ModelStatus {
            installed: models::verify(&dir, || Ok(())).is_ok(),
            has_files: dir.exists() || dir.with_extension("installing").exists(),
            download_bytes: models::download_bytes(),
            download_pending: dir.with_extension("installing").exists(),
        })
    })
    .await
}

#[tauri::command]
pub(crate) async fn myna_ocr_install<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    progress: Channel<ModelProgress>,
) -> Result<(), String> {
    main_window(&window)?;
    let cancelled = Arc::new(AtomicBool::new(false));
    let state = app.state::<MynaState>();
    {
        let mut download = lock(&state.download)?;
        if download.is_some() {
            return Err("Myna is already downloading.".into());
        }
        *download = Some((progress.id(), cancelled.clone()));
    }
    let total = models::download_bytes();
    let _ = progress.send(ModelProgress {
        status: "downloading",
        downloaded_bytes: 0,
        total_bytes: total,
        percent: 0,
    });
    let worker = app.clone();
    let result = background(move || {
        let app = worker;
        let state = app.state::<MynaState>();
        let _installing = lock(&state.installing)?;
        let _work = lock(&state.work)?;
        if lock(&state.active)?.is_some() {
            return Err("Wait for text recognition to finish before installing Myna.".into());
        }
        let mut last_percent = Some(0);
        models::install(&root(&app)?, &cancelled, |bytes, verifying| {
            let percent = bytes * 100 / total;
            if last_percent != Some(percent) || verifying {
                let _ = progress.send(ModelProgress {
                    status: if verifying {
                        "verifying"
                    } else {
                        "downloading"
                    },
                    downloaded_bytes: bytes,
                    total_bytes: total,
                    percent,
                });
                last_percent = Some(percent);
            }
        })
    })
    .await;
    *lock(&state.download)? = None;
    result
}

#[tauri::command]
pub(crate) fn myna_ocr_cancel_install<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    channel_id: u32,
) -> Result<(), String> {
    main_window(&window)?;
    if let Some((id, cancelled)) = &*lock(&app.state::<MynaState>().download)? {
        if *id == channel_id {
            cancelled.store(true, Ordering::Relaxed);
        }
    }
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
        let _work = lock(&state.work)?;
        if lock(&state.active)?.is_some() {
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
) -> Result<RecognitionVersion, String> {
    main_window(&window)?;
    if job.is_empty() || job.len() > 100 {
        return Err("Invalid Myna job.".into());
    }
    let state = app.state::<MynaState>();
    let job = Arc::new(Job {
        key: job,
        cancelled: AtomicBool::new(false),
        reader: Mutex::new(None),
    });
    if let Some(previous) = lock(&state.active)?.replace(Arc::clone(&job)) {
        previous.cancelled.store(true, Ordering::Relaxed);
    }
    background(move || {
        let state = app.state::<MynaState>();
        let result = (|| {
            let _installing = state
                .installing
                .try_lock()
                .map_err(|_| "Wait for the Myna download to finish.")?;
            let _work = lock(&state.work)?;
            job.check()?;
            let reader = models::load(&root(&app)?, || job.check())?;
            job.check()?;
            *lock(&job.reader)? = Some(reader);
            Ok(RecognitionVersion {
                model_revision: models::REVISION,
                layout_version: LAYOUT_VERSION,
            })
        })();
        if result.is_err() {
            close_job(&state, &job.key)?;
        }
        result
    })
    .await
}

fn close_job(state: &MynaState, key: &str) -> Result<(), String> {
    let mut active = lock(&state.active)?;
    if active.as_ref().is_some_and(|job| job.key == key) {
        if let Some(job) = active.take() {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn myna_ocr_close<R: Runtime>(
    window: WebviewWindow<R>,
    app: AppHandle<R>,
    job: String,
) -> Result<(), String> {
    main_window(&window)?;
    close_job(&app.state::<MynaState>(), &job)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RasterPage {
    native: PageTextLayer,
    png: String,
    visibility: TextVisibility,
    #[serde(default)]
    has_native_images: bool,
    #[serde(default)]
    image_regions: Vec<[f32; 4]>,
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
        let active = lock(&state.active)?
            .as_ref()
            .filter(|active| active.key == job)
            .cloned()
            .ok_or("Myna job is closed.")?;
        let _work = lock(&state.work)?;
        active.check()?;
        let mut handle = lock(&active.reader)?;
        let reader = handle.as_mut().ok_or("Myna job is not ready.")?;
        validate(&page.native)?;
        if page.native.ocr.is_some()
            || page.native.page_index >= super::super::index::MAX_PDF_PAGES
            || page.image_regions.len() > 16
        {
            return Err("Invalid source text for Myna OCR.".into());
        }
        let raster = decode_png(&page.png, &page.native)?;
        recognize_layer_checked(
            reader,
            &raster,
            &page.native,
            page.visibility,
            page.has_native_images,
            &page.image_regions,
            || active.check(),
        )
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
    let exceeds_budget = u64::from(width) * u64::from(height) > MAX_DETECTOR_PIXELS as u64
        || width > 4096
        || height > 4096;
    // Allow rounding when PDF points are mapped to integer pixel dimensions.
    let raster_aspect = f64::from(width) / f64::from(height);
    let page_aspect = f64::from(layer.width) / f64::from(layer.height);
    let distorted = (raster_aspect / page_aspect - 1.0).abs() > 0.02;
    if exceeds_budget || distorted {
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

/// Search needs ordered text even where the reading copy needs a scan.
/// Decide preview coverage after layout has accounted for tables and figures,
/// while the original raster is still available to catch omitted artwork.
fn recognize_layer_checked(
    reader: &mut PageReader,
    raster: &DynamicImage,
    native: &PageTextLayer,
    visibility: TextVisibility,
    has_native_images: bool,
    image_regions: &[[f32; 4]],
    check: impl Fn() -> Result<(), String>,
) -> Result<Option<PageTextLayer>, String> {
    let blank_page = native.blocks.is_empty()
        && raster
            .pixels()
            .all(|(_, _, pixel)| pixel.0[..3].iter().all(|&channel| channel >= 254));
    let (lines, rotation, deskewed, mut needs_review) = if blank_page {
        (Vec::new(), 0, false, false)
    } else {
        reader
            .recognize(&raster.to_luma8(), native, visibility, &check)
            .map_err(|error| error.to_string())?
    };
    let (ordered, mut reading_layout, mut covered) = layout::analyze(
        &lines,
        deskewed,
        (rotation == 0).then_some((raster, native.width, native.height)),
    );
    needs_review |= reading_layout.iter().any(|block| {
        matches!(block, ReadingBlock::Contents(entries)
            if entries.iter().any(|(_, destination)| matches!(destination, crate::document_uploads::pdf::ContentsPage::Uncertain(_))))
    });
    check()?;
    let all_images_covered = !ordered.is_empty()
        && layout::insert_native_images(
            &mut reading_layout,
            &lines,
            raster,
            native.width,
            native.height,
            image_regions,
            &mut covered,
        );
    super::super::visuals::remove_crop_noise(&mut reading_layout, None);
    let visual = !blank_page
        && !ordered.is_empty()
        && layout::has_unrepresented_art(raster, &lines, native.width, native.height, &covered);
    let missing_images = has_native_images && !all_images_covered;
    // Thin connectors survive poorly at thumbnail scale. Keep their original
    // orientation even when OCR rotated the labels to recover reading order.
    let diagram = !blank_page && !ordered.is_empty() && super::super::visuals::diagram(raster);
    // A border around prose or a ruled table shouldn't hide the reading text.
    let diagram_first = diagram
        && covered.is_empty()
        && lines
            .iter()
            .filter(|line| line.text.split_whitespace().count() <= 5)
            .count()
            * 2
            >= lines.len()
        && !reading_layout
            .iter()
            .any(|b| matches!(b, ReadingBlock::Table { .. }));
    let uncovered = visual || missing_images || diagram;
    let sparse_review =
        needs_review && covered.is_empty() && !ReadingBlock::has_body_text(&reading_layout);
    let needs_preview = !blank_page && (uncovered || sparse_review);
    if !blank_page && ordered.is_empty() {
        // A failed recognition can look like an illustration. Preserve the
        // full source page and keep it in the review list.
        let jpeg = layout::full_page_jpeg(raster)
            .ok_or("Could not preserve the unrecognized PDF page.")?;
        reading_layout = vec![ReadingBlock::PagePreview {
            jpeg,
            art: true,
            uncovered: true,
        }];
        needs_review = true;
    } else if needs_preview {
        let preview = if diagram {
            layout::full_page_jpeg(raster)
        } else {
            layout::preview_jpeg(raster)
        };
        if let Some(jpeg) = preview {
            reading_layout.insert(
                0,
                ReadingBlock::PagePreview {
                    jpeg,
                    art: diagram_first || (visual && native.blocks.is_empty()),
                    uncovered,
                },
            );
        }
    }
    let mut layer = native.clone();
    layer.ocr = Some(PageOcr::Myna {
        model_revision: models::REVISION.into(),
        text_rotation: rotation,
        block_rotations: Vec::new(),
        layout_version: LAYOUT_VERSION,
        needs_review: needs_review || visual,
        blank_page,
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
                styles: line.styles.clone(),
            }
        })
        .collect();
    super::super::table_headers::recover(&mut layer);
    super::super::visuals::prefer_grid_preview(&mut layer, || layout::full_page_jpeg(raster));
    validate(&layer)?;
    Ok(Some(layer))
}
