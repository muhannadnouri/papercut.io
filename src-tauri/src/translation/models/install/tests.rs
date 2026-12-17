use super::download_percent;

#[test]
fn progress_percent_clamps_and_handles_zero_total() {
    assert_eq!(download_percent(0, 0), 0);
    assert_eq!(download_percent(50, 100), 50);
    assert_eq!(download_percent(250, 100), 100);
}

#[cfg(feature = "native-translation-llama")]
#[test]
fn actual_downloader_transaction_and_leases_round_trip_without_touching_app_data() {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url =
        Box::leak(format!("http://{}/asset", listener.local_addr().unwrap()).into_boxed_str());
    // Serve only the two required pack files, through the production HTTP downloader.
    let server = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        for _ in 0..2 {
            let mut socket = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(
                    Instant::now() < deadline,
                    "installer did not request required files"
                );
                std::thread::sleep(Duration::from_millis(5));
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = [0; 2048];
            socket.read(&mut request).unwrap();
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc")
                .unwrap();
        }
    });
    let files = Box::leak(
        vec!["model.bin", "LICENSE.txt"]
            .into_iter()
            .map(|path| TranslationModelFile {
                path,
                download_url: Some(&*url),
                bytes: 3,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            })
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let manifest = TranslationModelManifest {
        model_id: "pack",
        directory_name: "pack",
        source_label: "fixture",
        source_url: "",
        revision: "fixture",
        files,
    };
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).unwrap();
    let root = std::env::temp_dir().join(format!("papercut-installer-http-{nonce:x?}"));
    fs::create_dir(&root).unwrap();
    let _cleanup = WorkDirGuard::new(root.clone());
    let paths = transaction::Paths::new(root.join("pack")).unwrap();
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let state = TranslationState::default();
    let lease = state.claim_model_install(manifest.directory_name).unwrap();
    assert!(state.claim_model_removal(manifest.directory_name).is_err());
    assert_eq!(
        transaction::install(
            &paths,
            manifest,
            |f, p, n| download_and_verify_file(app.handle(), manifest, f, p, n),
            |p, n| crate::library_transfer::ensure_available_space(p, n).map_err(|e| e.to_string()),
            |a, b| fs::rename(a, b)
        )
        .unwrap(),
        6
    );
    server.join().unwrap();
    drop(lease);
    assert!(manifest.has_required_files(&paths.final_dir));
    manifest.verify_files(&paths.final_dir).unwrap();
    let read = state.claim_model_read(manifest.directory_name).unwrap();
    assert!(state.claim_model_removal(manifest.directory_name).is_err());
    drop(read);
    let remove = state.claim_model_removal(manifest.directory_name).unwrap();
    assert_eq!(paths.remove().unwrap(), (true, 6));
    drop(remove);
    assert!(!manifest.has_required_files(&paths.final_dir));
    assert!(state.claim_model_install(manifest.directory_name).is_ok());
}

#[cfg(feature = "native-translation-llama")]
#[test]
fn actual_downloader_verifies_bytes_and_rejects_oversize_before_writing() {
    use crate::translation::models::catalog::{manifest_by_id, TranslationModelFile};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};
    for (body, declared) in [
        (b"abc".as_slice(), 3),
        (b"abd", 3),
        (b"ab", 2),
        (b"abcd", 4),
        (b"a", 3),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url: &'static str =
            Box::leak(format!("http://{}/asset", listener.local_addr().unwrap()).into_boxed_str());
        let body = body.to_vec();
        let good = body == b"abc";
        let oversize = body.len() > 3;
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut socket = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(Instant::now() < deadline, "test downloader did not connect");
                std::thread::sleep(Duration::from_millis(5));
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = [0; 2048];
            socket.read(&mut request).unwrap();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                declared
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        });
        let manifest = manifest_by_id("hy-mt3-7b-q4-k-m").unwrap();
        let pin = TranslationModelFile {
            path: "fixture.bin",
            download_url: Some(url),
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).unwrap();
        let dir = std::env::temp_dir().join(format!("papercut-download-{nonce:x?}"));
        let guard = super::WorkDirGuard::new(dir.clone());
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join(pin.path);
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let mut total = 0;
        let result =
            super::download_and_verify_file(app.handle(), manifest, &pin, &target, &mut total);
        server.join().unwrap();
        assert_eq!(result.is_ok(), good);
        if good {
            assert_eq!(std::fs::read(&target).unwrap(), b"abc");
        }
        if oversize {
            assert!(!target.exists());
            assert_eq!(total, 0);
        }
        drop(guard);
        assert!(!dir.exists());
    }
}

#[cfg(feature = "native-translation-llama")]
#[test]
fn interrupted_http_download_resumes_only_an_exact_range() {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        time::Duration,
    };
    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    for (range_reply, fallback) in [
        (
            "206 Partial Content\r\nContent-Range: bytes 1-2/3\r\nContent-Length: 2\r\n\r\nbc",
            false,
        ),
        ("200 OK\r\nContent-Length: 3\r\n\r\nabc", false),
        (
            "206 Partial Content\r\nContent-Range: bytes 0-1/3\r\nContent-Length: 2\r\n\r\nxx",
            true,
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url =
            Box::leak(format!("http://{}/asset", listener.local_addr().unwrap()).into_boxed_str());
        let server = std::thread::spawn(move || {
            let replies = [
                ("200 OK\r\nContent-Length: 3\r\n\r\na", false),
                (range_reply, true),
                ("200 OK\r\nContent-Length: 3\r\n\r\nabc", false),
            ];
            for (reply, is_resume) in replies.into_iter().take(if fallback { 3 } else { 2 }) {
                let deadline = std::time::Instant::now() + Duration::from_secs(5);
                let mut socket = loop {
                    if let Ok((socket, _)) = listener.accept() {
                        break socket;
                    }
                    assert!(std::time::Instant::now() < deadline, "missing HTTP request");
                    std::thread::sleep(Duration::from_millis(5));
                };
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut headers = String::new();
                let mut reader = BufReader::new(&socket);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line.to_ascii_lowercase());
                }
                assert_eq!(headers.contains("range: bytes=1-"), is_resume);
                write!(
                    socket,
                    "HTTP/1.1 {}",
                    reply.replace("\r\n\r\n", "\r\nConnection: close\r\n\r\n")
                )
                .unwrap();
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let pin = TranslationModelFile {
            path: "fixture.bin",
            download_url: Some(url),
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let target = dir.path().join(pin.path);
        let manifest = manifest_by_id("hy-mt3-7b-q4-k-m").unwrap();
        assert!(download_and_verify_file(app.handle(), manifest, &pin, &target, &mut 0).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"a");
        let mut total = 0;
        download_and_verify_file(app.handle(), manifest, &pin, &target, &mut total).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"abc");
        assert_eq!(total, 3);
        server.join().unwrap();
    }
}
