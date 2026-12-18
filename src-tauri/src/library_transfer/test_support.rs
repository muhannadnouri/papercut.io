//! Library fixtures using the same package codec and document restore path as desktop.
use super::*;
use crate::document_uploads::DocumentUploadState;
use std::io::Cursor;

/// Separate app-data roots ensure the recipient cannot resolve content from the sender's files.
pub(super) fn library(root: &Path) -> tauri::App<tauri::test::MockRuntime> {
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context.config_mut().identifier = root.to_str().unwrap().to_owned();
    tauri::test::mock_builder()
        .manage(DocumentUploadState::default())
        .plugin(tauri_plugin_fs::init())
        .build(context)
        .unwrap()
}

/// Exercise the shared package encoder and recipient's merge path with independent app data.
pub(crate) fn transfer_documents<R: Runtime>(
    sender: &tauri::AppHandle<R>,
    recipient: &tauri::AppHandle<R>,
    ids: &[&str],
) {
    let (mut archive, manifest) = selected_package(sender, ids);
    let existing = list_uploads(recipient)
        .unwrap()
        .into_iter()
        .map(|upload| upload.id)
        .collect();
    for document in manifest.documents {
        assert!(restore_document(recipient, &mut archive, &document, &existing).unwrap());
    }
}

fn selected_package<R: Runtime>(
    sender: &tauri::AppHandle<R>,
    ids: &[&str],
) -> (ZipArchive<Cursor<Vec<u8>>>, TransferManifest) {
    let mut zip = encoded_package(sender, ids);
    zip.rewind().unwrap();
    let mut archive = open_archive(zip).unwrap();
    let manifest = read_manifest(&mut archive).unwrap();
    (archive, manifest)
}

/// Export a synthetic fixture with the real archive encoder for packaged desktop smoke.
pub(crate) fn encoded_package<R: Runtime>(
    sender: &tauri::AppHandle<R>,
    ids: &[&str],
) -> Cursor<Vec<u8>> {
    let mut payloads = HashMap::new();
    let uploads = list_uploads(sender).unwrap();
    let selected = ids.iter().map(|id| (*id).to_owned()).collect();
    let documents =
        prepare_documents(sender, &uploads, &selected, &mut payloads, &|| Ok(())).unwrap();
    assert_eq!(documents.len(), ids.len());
    let manifest = TransferManifest {
        kind: PACKAGE_KIND.into(),
        schema_version: export_version(&documents, true),
        created_at_ms: 1,
        documents,
        organization: TransferOrganization::default(),
        audiobooks: vec![],
    };
    let mut zip = Cursor::new(Vec::new());
    write_package(&mut zip, &manifest, &|| Ok(()), |path| {
        Ok(Box::new(File::open(&payloads[path]).unwrap()))
    })
    .unwrap();
    zip
}

/// A replacement published after capture must not supply the bytes for the
/// previous generation's manifest, even if its source happens to be the same size.
pub(crate) fn verify_draft_export_snapshot<R: Runtime>(app: &tauri::AppHandle<R>, id: &str) {
    let db = open_document_uploads_db(app).unwrap();
    let initial = ready_draft(&db, id).unwrap().unwrap();
    let (document, draft, captured) =
        capture_transfer_document(app, &db, id, Some(&initial), false).unwrap();

    let expected = fs::read(&captured.path).unwrap();
    let original_path = captured.path.clone();
    let replacement = original_path.with_extension("new");
    fs::write(&replacement, vec![b'x'; expected.len()]).unwrap();
    crate::document_uploads::with_document_reference_lock(|| {
        // Mirror draft publication's two renames. Windows may reject replacing
        // an open destination even when it allows renaming the open file away.
        fs::rename(&original_path, original_path.with_extension("previous"))
            .and_then(|()| fs::rename(&replacement, &original_path))
            .map_err(|e| e.to_string())
    })
    .unwrap();

    let mut payloads = HashMap::new();
    let transfer =
        prepare_document(&document, &mut payloads, draft, false, captured, &|| Ok(())).unwrap();
    assert_eq!(
        transfer.source_sha256,
        sha256_reader(&mut expected.as_slice(), &|| Ok(()))
            .unwrap()
            .0
    );
    let manifest = TransferManifest {
        kind: PACKAGE_KIND.into(),
        schema_version: package::DRAFT_PACKAGE_VERSION,
        created_at_ms: 1,
        documents: vec![transfer],
        organization: TransferOrganization::default(),
        audiobooks: vec![],
    };
    let error = write_package(Cursor::new(Vec::new()), &manifest, &|| Ok(()), |path| {
        Ok(Box::new(File::open(&payloads[path]).unwrap()))
    })
    .unwrap_err();
    assert_eq!(
        error,
        format!(
            "Payload changed while exporting: {}",
            manifest.documents[0].source_path
        )
    );
}

/// Exercise a reader-only v5 import, a subsequent image conflict and its v6 repair.
pub(crate) fn verify_draft_conflicts<R: Runtime>(
    sender: &tauri::AppHandle<R>,
    recipient: &tauri::AppHandle<R>,
    draft_id: &str,
) {
    let (mut archive, manifest) = selected_package(sender, &[draft_id]);
    let mut draft = manifest.documents.into_iter().next().unwrap();
    let alias_root = tempfile::tempdir().unwrap();
    let alias = library(alias_root.path());
    let uppercase = draft_id.to_ascii_uppercase();
    assert_ne!(uppercase, draft_id);
    let provenance = draft.translation.take();
    let assets = std::mem::take(&mut draft.assets);
    let empty = HashSet::new();
    assert!(restore_document(recipient, &mut archive, &draft, &empty).unwrap());
    draft.id = uppercase.clone();
    assert!(restore_document(alias.handle(), &mut archive, &draft, &empty).unwrap());
    draft.id = draft_id.to_string();
    draft.assets = assets;
    draft.translation = provenance;
    let unowned_root = tempfile::tempdir().unwrap();
    let unowned = library(unowned_root.path());
    let unowned_dir = upload_dir(unowned.handle(), draft_id).unwrap();
    fs::create_dir_all(&unowned_dir).unwrap();
    let sentinel = unowned_dir.join("local-file.txt");
    fs::write(&sentinel, b"local file").unwrap();
    assert!(
        restore_document(unowned.handle(), &mut archive, &draft, &empty)
            .unwrap_err()
            .contains("unowned")
    );
    assert_eq!(fs::read(&sentinel).unwrap(), b"local file");
    let alias_reader = upload_dir(alias.handle(), &uppercase)
        .unwrap()
        .join("source.html");
    let before_alias = fs::read(&alias_reader).unwrap();
    assert!(
        restore_document(alias.handle(), &mut archive, &draft, &empty)
            .unwrap_err()
            .contains("case")
    );
    assert_eq!(fs::read(alias_reader).unwrap(), before_alias);
    assert_eq!(list_uploads(alias.handle()).unwrap().len(), 1);
    let dir = upload_dir(recipient, draft_id).unwrap();
    let asset_dir = dir.join("assets");
    fs::create_dir_all(&asset_dir).unwrap();
    let conflict = asset_dir.join(&draft.assets.last().unwrap().file_name);
    fs::write(&conflict, b"local image").unwrap();
    let existing = HashSet::from([draft_id.to_owned()]);
    let count = || {
        crate::translation::library_transfer::selected_drafts(recipient, &existing)
            .unwrap()
            .len()
    };
    // Even a stale empty snapshot must preserve conflicting existing files.
    assert!(!restore_document(recipient, &mut archive, &draft, &empty).unwrap());
    assert_eq!(fs::read(&conflict).unwrap(), b"local image");
    assert_eq!(fs::read_dir(&asset_dir).unwrap().count(), 1);
    assert_eq!(count(), 0);
    fs::remove_file(conflict).unwrap();

    let reader_path = dir.join("source.html");
    let original_reader = fs::read(&reader_path).unwrap();
    fs::write(&reader_path, "<p>Locally edited reader.</p>").unwrap();
    assert!(!restore_document(recipient, &mut archive, &draft, &empty).unwrap());
    assert_eq!(
        fs::read_to_string(&reader_path).unwrap(),
        "<p>Locally edited reader.</p>"
    );
    assert_eq!(count(), 0);
    fs::write(&reader_path, &original_reader).unwrap();
    let protected = dir.join(crate::document_uploads::original::FILE);
    fs::write(&protected, b"local original").unwrap();
    assert!(!restore_document(recipient, &mut archive, &draft, &empty).unwrap());
    assert_eq!(fs::read(&protected).unwrap(), b"local original");
    assert_eq!(count(), 0);
    fs::remove_file(protected).unwrap();

    let db = crate::document_uploads::open_document_uploads_db(recipient).unwrap();
    let retained = &draft.assets[0];
    let asset_path = asset_dir.join(&retained.file_name);
    fs::write(
        &asset_path,
        read_document_asset(&mut archive, retained).unwrap(),
    )
    .unwrap();
    File::open(&asset_path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    let modified = fs::metadata(&asset_path).unwrap().modified().unwrap();
    db.execute(
        "UPDATE uploaded_documents SET title='My local title' WHERE id=?1",
        [draft_id],
    )
    .unwrap();
    db.execute_batch(
        "CREATE TRIGGER reject_repair BEFORE INSERT ON translated_documents
        BEGIN SELECT RAISE(ABORT,'injected repair failure'); END;",
    )
    .unwrap();
    assert!(restore_document(recipient, &mut archive, &draft, &existing)
        .unwrap_err()
        .contains("injected repair failure"));
    assert_eq!(fs::read_dir(&asset_dir).unwrap().count(), 1);
    db.execute_batch("DROP TRIGGER reject_repair").unwrap();
    assert!(!restore_document(recipient, &mut archive, &draft, &existing).unwrap());
    assert_eq!(count(), 1);
    assert_eq!(
        fs::read_dir(&asset_dir).unwrap().count(),
        draft.assets.len()
    );
    assert_eq!(fs::read(&reader_path).unwrap(), original_reader);
    assert_eq!(
        fs::metadata(&asset_path).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(list_uploads(recipient).unwrap()[0].title, "My local title");
    fs::write(&reader_path, "<p>Newer translated draft.</p>").unwrap();
    assert!(!restore_document(recipient, &mut archive, &draft, &empty).unwrap());
    assert_eq!(
        fs::read_to_string(reader_path).unwrap(),
        "<p>Newer translated draft.</p>"
    );
}
