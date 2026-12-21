//! Keep only one rendered page in the WebView and IPC at a time. The main
//! reader owns one preparation slot. Taking it transfers cleanup to the ZIP writer.
use super::*;
use std::sync::Mutex;

#[derive(Default)]
pub(crate) struct ImageStage(Mutex<Option<StagedImages>>);

pub(super) struct StagedImages {
    id: String,
    dir: tempfile::TempDir,
    pages: HashSet<usize>,
    bytes: usize,
}

impl StagedImages {
    pub(super) fn new(dir: tempfile::TempDir) -> Self {
        Self {
            id: dir
                .path()
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            dir,
            pages: HashSet::new(),
            bytes: 0,
        }
    }

    pub(super) fn add(&mut self, page: usize, jpeg: &str) -> Result<(), String> {
        let bytes = self.bytes.saturating_add(jpeg.len());
        if !(1..=2000).contains(&page) || self.pages.contains(&page) || bytes > 64 * 1024 * 1024 {
            return Err("Invalid page or PDF page images exceed the export limit.".into());
        }
        let data = STANDARD.decode(jpeg).map_err(save_error)?;
        let (width, height) =
            image::ImageReader::with_format(std::io::Cursor::new(&data), image::ImageFormat::Jpeg)
                .into_dimensions()
                .map_err(save_error)?;
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || u64::from(width) * u64::from(height) > 9_000_000
        {
            return Err("Invalid PDF page image dimensions.".into());
        }
        std::fs::write(self.dir.path().join(page.to_string()), data).map_err(save_error)?;
        self.pages.insert(page);
        self.bytes = bytes;
        Ok(())
    }

    pub(super) fn matches(&self, included: &[bool]) -> bool {
        self.pages.len() == included.iter().filter(|&&keep| !keep).count()
            && self
                .pages
                .iter()
                .all(|page| included.get(page - 1) == Some(&false))
    }

    pub(super) fn read(&self, page: usize) -> std::io::Result<String> {
        std::fs::read(self.dir.path().join(page.to_string())).map(|bytes| STANDARD.encode(bytes))
    }
}

impl ImageStage {
    pub(super) fn take(&self, id: &str) -> Result<Option<StagedImages>, String> {
        let mut slot = self.0.lock().map_err(save_error)?;
        Ok(slot.take_if(|images| images.id == id))
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut slot) = self.0.lock() {
            slot.take();
        }
    }
}

#[tauri::command]
pub(crate) async fn stage_pdf_page_image<R: Runtime>(
    app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
    stage: Option<String>,
    page: usize,
    jpeg: String,
) -> Result<String, String> {
    use tauri::Manager;
    if window.label() != "main" {
        return Err("Export requires the main reader window.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ImageStage>();
        let mut slot = state.0.lock().map_err(save_error)?;
        if let Some(id) = stage {
            let images = slot
                .as_mut()
                .filter(|images| images.id == id)
                .ok_or("PDF image export expired.")?;
            images.add(page, &jpeg)?;
            Ok(id)
        } else {
            let mut images = StagedImages::new(
                tempfile::tempdir_in(super::super::export_cache(&app)?).map_err(save_error)?,
            );
            images.add(page, &jpeg)?;
            let id = images.id.clone();
            *slot = Some(images);
            Ok(id)
        }
    })
    .await
    .map_err(save_error)?
}

#[tauri::command]
pub(crate) fn discard_pdf_page_images<R: Runtime>(
    window: tauri::WebviewWindow<R>,
    state: tauri::State<ImageStage>,
    stage: String,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Export requires the main reader window.".into());
    }
    state.take(&stage)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_only_releases_the_matching_stage() {
        let images = StagedImages::new(tempfile::tempdir().unwrap());
        let id = images.id.clone();
        let path = images.dir.path().to_owned();
        let stage = ImageStage(Mutex::new(Some(images)));
        assert!(stage.take("earlier export").unwrap().is_none());
        let owned = stage.take(&id).unwrap().unwrap();
        stage.clear();
        assert!(path.is_dir());
        drop(owned);
        assert!(!path.exists());
    }
}
