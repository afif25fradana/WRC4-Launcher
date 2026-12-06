use std::fmt::Write as _;
use std::io::Read;
use std::path::{Component, Path};
use std::time::Duration;

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use tar::{Archive, EntryType};
use ureq::Agent;
use ureq::config::Config;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::error::{ErrorCode, LauncherError};

pub const MAX_DXVK_DOWNLOAD_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedDll {
    pub bytes: Vec<u8>,
    pub sha256: String,
}

pub fn build_agent_config() -> Config {
    Config::builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_global(Some(Duration::from_secs(120)))
        .timeout_per_call(Some(Duration::from_secs(30)))
        .https_only(true)
        .max_redirects(5)
        .http_status_as_error(true)
        .build()
}

pub fn download_bytes(url: &str) -> Result<Vec<u8>, LauncherError> {
    let agent = Agent::new_with_config(build_agent_config());
    download_bytes_with_agent(&agent, url)
}

pub fn download_bytes_with_agent(agent: &Agent, url: &str) -> Result<Vec<u8>, LauncherError> {
    let response = agent.get(url).call().map_err(|err| {
        LauncherError::new(
            ErrorCode::NetworkFailed,
            "Failed to download DXVK release archive",
        )
        .with_detail(err.to_string())
    })?;

    if response.status() != ureq::http::StatusCode::OK {
        return Err(LauncherError::new(
            ErrorCode::NetworkFailed,
            format!("Unexpected HTTP status: {}", response.status()),
        ));
    }

    let mut reader = response
        .into_body()
        .into_with_config()
        .limit(MAX_DXVK_DOWNLOAD_BYTES)
        .reader();
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).map_err(|err| {
        LauncherError::new(
            ErrorCode::NetworkFailed,
            "Failed to read DXVK archive response body",
        )
        .with_detail(err.to_string())
    })?;

    Ok(bytes)
}

pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn verify_sha256_hex(bytes: &[u8], expected_sha256: &str) -> Result<(), LauncherError> {
    let actual = compute_sha256_hex(bytes);
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(LauncherError::new(
            ErrorCode::HashMismatch,
            "Downloaded archive SHA-256 mismatch",
        )
        .with_detail(format!("expected {expected_sha256}, got {actual}")));
    }
    Ok(())
}

pub fn validate_archive_entry_path(path: &Path) -> Result<(), LauncherError> {
    let raw = path.to_string_lossy();
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Archive entry path must be relative",
        )
        .with_detail(raw.into_owned()));
    }

    let mut has_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => has_normal = true,
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(LauncherError::new(
                    ErrorCode::ArchiveInvalid,
                    "Archive entry contains disallowed path component",
                )
                .with_detail(path.display().to_string()));
            }
        }
    }

    if !has_normal {
        return Err(LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Archive entry path is empty",
        ));
    }

    Ok(())
}

pub fn extract_dxvk_d3d9_from_tar_gz(
    tarball_bytes: &[u8],
    expected_tarball_sha256: &str,
    expected_entry: &str,
) -> Result<ExtractedDll, LauncherError> {
    verify_sha256_hex(tarball_bytes, expected_tarball_sha256)?;

    let gz = GzDecoder::new(tarball_bytes);
    let mut archive = Archive::new(gz);
    let entries = archive.entries().map_err(|err| {
        LauncherError::new(
            ErrorCode::ArchiveInvalid,
            "Failed to read DXVK tar.gz archive",
        )
        .with_detail(err.to_string())
    })?;

    for entry_res in entries {
        let mut entry = entry_res.map_err(|err| {
            LauncherError::new(
                ErrorCode::ArchiveInvalid,
                "Corrupt entry in DXVK tar.gz archive",
            )
            .with_detail(err.to_string())
        })?;

        let entry_type = entry.header().entry_type();
        if matches!(entry_type, EntryType::Symlink | EntryType::Link) {
            return Err(LauncherError::new(
                ErrorCode::ArchiveInvalid,
                "Archive contains disallowed symlink or hardlink entry",
            ));
        }

        let path = entry.path().map_err(|err| {
            LauncherError::new(
                ErrorCode::ArchiveInvalid,
                "Invalid path in DXVK tar.gz archive",
            )
            .with_detail(err.to_string())
        })?;
        validate_archive_entry_path(&path)?;

        let normalized = path.to_string_lossy().replace('\\', "/");
        if normalized == expected_entry {
            if !entry_type.is_file() {
                return Err(LauncherError::new(
                    ErrorCode::ArchiveInvalid,
                    "Target d3d9.dll entry is not a regular file",
                ));
            }
            let size = entry.header().size().map_err(|err| {
                LauncherError::new(ErrorCode::ArchiveInvalid, "Invalid tar entry size")
                    .with_detail(err.to_string())
            })?;
            if size > MAX_DXVK_DOWNLOAD_BYTES {
                return Err(LauncherError::new(
                    ErrorCode::ArchiveInvalid,
                    "Extracted d3d9.dll exceeds size limit",
                ));
            }

            let mut dll_bytes = Vec::new();
            entry
                .by_ref()
                .take(MAX_DXVK_DOWNLOAD_BYTES + 1)
                .read_to_end(&mut dll_bytes)
                .map_err(|err| {
                    LauncherError::new(
                        ErrorCode::ArchiveInvalid,
                        "Failed to extract d3d9.dll from archive",
                    )
                    .with_detail(err.to_string())
                })?;
            if (dll_bytes.len() as u64) > MAX_DXVK_DOWNLOAD_BYTES {
                return Err(LauncherError::new(
                    ErrorCode::ArchiveInvalid,
                    "Extracted d3d9.dll exceeds size limit",
                ));
            }

            let sha256 = compute_sha256_hex(&dll_bytes);
            return Ok(ExtractedDll {
                bytes: dll_bytes,
                sha256,
            });
        }
    }

    Err(LauncherError::new(
        ErrorCode::ArchiveInvalid,
        format!("Expected entry `{expected_entry}` not found in DXVK archive"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::collections::VecDeque;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::sync::{Arc, Mutex};
    use tar::{Builder, EntryType, Header};
    use ureq::Error as UreqError;
    use ureq::http::Uri;
    use ureq::unversioned::resolver::{ArrayVec, ResolvedSocketAddrs, Resolver};
    use ureq::unversioned::transport::{
        Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
    };

    #[derive(Debug)]
    struct MockResolver;

    impl Resolver for MockResolver {
        fn resolve(
            &self,
            _uri: &Uri,
            _config: &Config,
            _timeout: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, UreqError> {
            let mut addrs =
                ArrayVec::from_fn(|_| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0));
            let _ = addrs.try_push(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 443));
            Ok(addrs)
        }
    }

    #[derive(Debug)]
    struct MockTransport {
        buffers: LazyBuffers,
        response: Vec<u8>,
        cursor: usize,
    }

    impl MockTransport {
        fn new(response: Vec<u8>) -> Self {
            Self {
                buffers: LazyBuffers::new(16 * 1024, 16 * 1024),
                response,
                cursor: 0,
            }
        }
    }

    impl Transport for MockTransport {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }

        fn transmit_output(
            &mut self,
            amount: usize,
            _timeout: NextTimeout,
        ) -> Result<(), UreqError> {
            let _ = amount;
            Ok(())
        }

        fn await_input(&mut self, _timeout: NextTimeout) -> Result<bool, UreqError> {
            if self.cursor >= self.response.len() {
                return Ok(false);
            }
            let dst = self.buffers.input_append_buf();
            let n = dst.len().min(self.response.len() - self.cursor);
            dst[..n].copy_from_slice(&self.response[self.cursor..self.cursor + n]);
            self.cursor += n;
            self.buffers.input_appended(n);
            Ok(n > 0)
        }

        fn is_open(&mut self) -> bool {
            self.cursor < self.response.len()
        }

        fn is_tls(&self) -> bool {
            true
        }
    }

    #[derive(Debug)]
    struct MockConnector {
        responses: Arc<Mutex<VecDeque<Vec<u8>>>>,
    }

    impl MockConnector {
        fn with_responses(responses: Vec<Vec<u8>>) -> Self {
            Self {
                responses: Arc::new(Mutex::new(VecDeque::from(responses))),
            }
        }
    }

    impl Connector<()> for MockConnector {
        type Out = Box<dyn Transport>;

        fn connect(
            &self,
            _details: &ConnectionDetails,
            _chained: Option<()>,
        ) -> Result<Option<Self::Out>, UreqError> {
            let next = self
                .responses
                .lock()
                .expect("lock mock responses")
                .pop_front()
                .unwrap_or_default();
            Ok(Some(Box::new(MockTransport::new(next))))
        }
    }

    fn http_response(status_line: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
        let mut raw = format!(
            "HTTP/1.1 {status_line}\r\nContent-Length: {}\r\n",
            body.len()
        );
        for (k, v) in headers {
            raw.push_str(&format!("{k}: {v}\r\n"));
        }
        raw.push_str("Connection: close\r\n\r\n");
        let mut bytes = raw.into_bytes();
        bytes.extend_from_slice(body);
        bytes
    }

    fn build_tar_gz(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        {
            let mut builder = Builder::new(&mut encoder);
            for (path, kind, data) in entries {
                let mut header = Header::new_gnu();
                header.set_entry_type(*kind);
                header.set_size(data.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                if matches!(kind, EntryType::Symlink | EntryType::Link) {
                    builder
                        .append_link(&mut header, path, "dxvk-3.2/x32/d3d9.dll")
                        .expect("append link");
                } else {
                    builder
                        .append_data(&mut header, path, *data)
                        .expect("append tar entry");
                }
            }
            builder.finish().expect("finish tar");
        }
        encoder.finish().expect("finish gzip")
    }

    #[test]
    fn rejects_plain_http_and_https_to_http_downgrade_redirect() {
        let connector = MockConnector::with_responses(vec![http_response(
            "302 Found",
            &[("Location", "http://example.com/dxvk.tar.gz")],
            b"",
        )]);
        let agent = Agent::with_parts(build_agent_config(), connector, MockResolver);

        let err_http =
            download_bytes_with_agent(&agent, "http://example.com/dxvk.tar.gz").expect_err("http");
        assert_eq!(err_http.code, ErrorCode::NetworkFailed);

        let err_downgrade = download_bytes_with_agent(&agent, "https://example.com/dxvk.tar.gz")
            .expect_err("downgrade redirect");
        assert_eq!(err_downgrade.code, ErrorCode::NetworkFailed);
    }

    #[test]
    fn rejects_non_200_statuses_and_accepts_200_ok() {
        let connector = MockConnector::with_responses(vec![
            http_response("404 Not Found", &[], b"missing"),
            http_response("204 No Content", &[], b""),
            http_response("200 OK", &[], b"valid-tarball"),
        ]);
        let agent = Agent::with_parts(build_agent_config(), connector, MockResolver);

        assert_eq!(
            download_bytes_with_agent(&agent, "https://example.com/404")
                .expect_err("404")
                .code,
            ErrorCode::NetworkFailed
        );
        assert_eq!(
            download_bytes_with_agent(&agent, "https://example.com/204")
                .expect_err("204")
                .code,
            ErrorCode::NetworkFailed
        );
        let ok = download_bytes_with_agent(&agent, "https://example.com/ok").expect("200 OK");
        assert_eq!(ok, b"valid-tarball");
    }

    #[test]
    fn rejects_response_exceeding_50_mib_limit() {
        let oversized = vec![b'A'; (MAX_DXVK_DOWNLOAD_BYTES as usize) + 1];
        let connector =
            MockConnector::with_responses(vec![http_response("200 OK", &[], &oversized)]);
        let agent = Agent::with_parts(build_agent_config(), connector, MockResolver);

        let err = download_bytes_with_agent(&agent, "https://example.com/huge")
            .expect_err("oversized response");
        assert_eq!(err.code, ErrorCode::NetworkFailed);
    }

    #[test]
    fn aborts_before_extraction_on_sha256_mismatch() {
        let invalid_gzip = b"not-a-valid-gzip-archive";
        let wrong_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        let err = extract_dxvk_d3d9_from_tar_gz(invalid_gzip, wrong_hash, "dxvk-3.2/x32/d3d9.dll")
            .expect_err("hash mismatch");
        assert_eq!(err.code, ErrorCode::HashMismatch);
    }

    #[test]
    fn rejects_tar_path_traversal_rooted_paths_and_symlinks() {
        assert_eq!(
            validate_archive_entry_path(Path::new("../d3d9.dll"))
                .expect_err("parent dir")
                .code,
            ErrorCode::ArchiveInvalid
        );
        assert_eq!(
            validate_archive_entry_path(Path::new("/dxvk-3.2/x32/d3d9.dll"))
                .expect_err("rooted")
                .code,
            ErrorCode::ArchiveInvalid
        );

        let symlink_tar = build_tar_gz(&[("dxvk-3.2/x32/d3d9.dll", EntryType::Symlink, &[])]);
        let hash = compute_sha256_hex(&symlink_tar);
        let err = extract_dxvk_d3d9_from_tar_gz(&symlink_tar, &hash, "dxvk-3.2/x32/d3d9.dll")
            .expect_err("symlink entry");
        assert_eq!(err.code, ErrorCode::ArchiveInvalid);
    }

    #[test]
    fn extracts_only_expected_x32_d3d9_dll_and_computes_sha256() {
        let dll_bytes = b"MZ-fake-dxvk-d3d9";
        let tar_gz = build_tar_gz(&[
            ("dxvk-3.2/x64/d3d9.dll", EntryType::Regular, b"wrong-arch"),
            ("dxvk-3.2/x32/dxgi.dll", EntryType::Regular, b"ignored-dxgi"),
            ("dxvk-3.2/x32/d3d9.dll", EntryType::Regular, dll_bytes),
        ]);
        let tar_hash = compute_sha256_hex(&tar_gz);

        let extracted = extract_dxvk_d3d9_from_tar_gz(&tar_gz, &tar_hash, "dxvk-3.2/x32/d3d9.dll")
            .expect("extract d3d9.dll");
        assert_eq!(extracted.bytes, dll_bytes);
        assert_eq!(extracted.sha256, compute_sha256_hex(dll_bytes));
    }

    #[test]
    fn validate_archive_entry_path_rejects_disallowed_forms() {
        for bad in [
            "",
            ".",
            "./d3d9.dll",
            "dxvk\\..\\d3d9.dll",
            "C:\\d3d9.dll",
            "\\d3d9.dll",
        ] {
            let err = validate_archive_entry_path(Path::new(bad))
                .expect_err(&format!("must reject `{bad}`"));
            assert_eq!(err.code, ErrorCode::ArchiveInvalid);
        }
    }

    #[test]
    fn extract_dxvk_rejects_hardlink_directory_missing_corrupt_and_oversized_entry() {
        // Hardlink
        let hardlink_tar = build_tar_gz(&[("dxvk-3.2/x32/d3d9.dll", EntryType::Link, &[])]);
        let hash = compute_sha256_hex(&hardlink_tar);
        assert_eq!(
            extract_dxvk_d3d9_from_tar_gz(&hardlink_tar, &hash, "dxvk-3.2/x32/d3d9.dll")
                .expect_err("hardlink")
                .code,
            ErrorCode::ArchiveInvalid
        );

        // Directory matching expected_entry
        let dir_tar = build_tar_gz(&[("dxvk-3.2/x32/d3d9.dll", EntryType::Directory, &[])]);
        let dir_hash = compute_sha256_hex(&dir_tar);
        assert_eq!(
            extract_dxvk_d3d9_from_tar_gz(&dir_tar, &dir_hash, "dxvk-3.2/x32/d3d9.dll")
                .expect_err("directory entry")
                .code,
            ErrorCode::ArchiveInvalid
        );

        // Missing expected_entry
        let missing_tar = build_tar_gz(&[("dxvk-3.2/x64/d3d9.dll", EntryType::Regular, b"x64")]);
        let missing_hash = compute_sha256_hex(&missing_tar);
        assert_eq!(
            extract_dxvk_d3d9_from_tar_gz(&missing_tar, &missing_hash, "dxvk-3.2/x32/d3d9.dll")
                .expect_err("missing entry")
                .code,
            ErrorCode::ArchiveInvalid
        );

        // Corrupt gzip/tar with valid SHA-256
        let corrupt = b"not-valid-gzip";
        let corrupt_hash = compute_sha256_hex(corrupt);
        assert_eq!(
            extract_dxvk_d3d9_from_tar_gz(corrupt, &corrupt_hash, "dxvk-3.2/x32/d3d9.dll")
                .expect_err("corrupt gzip")
                .code,
            ErrorCode::ArchiveInvalid
        );

        // Entry header size > MAX_DXVK_DOWNLOAD_BYTES
        let mut raw_tar = Vec::new();
        let mut header = Header::new_gnu();
        header.set_path("dxvk-3.2/x32/d3d9.dll").expect("path");
        header.set_entry_type(EntryType::Regular);
        header.set_size(MAX_DXVK_DOWNLOAD_BYTES + 1);
        header.set_mode(0o644);
        header.set_cksum();
        raw_tar.extend_from_slice(header.as_bytes());
        raw_tar.extend_from_slice(&[0u8; 1024]);
        let mut gz_enc = GzEncoder::new(Vec::new(), Compression::default());
        std::io::Write::write_all(&mut gz_enc, &raw_tar).expect("write raw tar");
        let oversized_gz = gz_enc.finish().expect("finish gz");
        let oversized_hash = compute_sha256_hex(&oversized_gz);
        assert_eq!(
            extract_dxvk_d3d9_from_tar_gz(&oversized_gz, &oversized_hash, "dxvk-3.2/x32/d3d9.dll")
                .expect_err("oversized entry")
                .code,
            ErrorCode::ArchiveInvalid
        );
    }

    #[test]
    fn verify_sha256_hex_accepts_uppercase_hex() {
        let data = b"dxvk-sha-check";
        let upper = compute_sha256_hex(data).to_ascii_uppercase();
        assert!(verify_sha256_hex(data, &upper).is_ok());
    }

    #[test]
    fn rejects_more_than_five_redirects() {
        let responses = (0..7)
            .map(|i| {
                http_response(
                    "302 Found",
                    &[("Location", &format!("https://example.com/hop/{i}"))],
                    b"",
                )
            })
            .collect();
        let connector = MockConnector::with_responses(responses);
        let agent = Agent::with_parts(build_agent_config(), connector, MockResolver);

        let err = download_bytes_with_agent(&agent, "https://example.com/start")
            .expect_err("too many redirects");
        assert_eq!(err.code, ErrorCode::NetworkFailed);
    }
}
