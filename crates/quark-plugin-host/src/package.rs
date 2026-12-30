use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use quark_plugin_api::{PluginManifest, is_safe_relative_path};
use sha2::{Digest, Sha256};
use zip::ZipArchive;

use crate::PluginHostError;

pub const MANIFEST_FILE: &str = "manifest.toml";

/// Metadata for a verified and unpacked `.qkcode` package on disk.
#[derive(Debug, Clone)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub root_dir: PathBuf,
    pub wasm_path: PathBuf,
    pub sha256_hex: String,
}

/// Computes lowercase hex SHA-256 digest of raw archive bytes.
pub fn compute_sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Verifies (optionally by SHA-256), validates `manifest.toml`, and unpacks a `.qkcode` ZIP
/// archive into `<plugins_dir>/<id>/<version>/` with strict zip-slip protection.
pub fn install_qkcode(
    archive_path: &Path,
    plugins_dir: &Path,
    expected_sha256: Option<&str>,
) -> Result<InstalledPlugin, PluginHostError> {
    let bytes = std::fs::read(archive_path).map_err(|source| PluginHostError::Io {
        path: archive_path.to_path_buf(),
        source,
    })?;
    install_qkcode_bytes(&bytes, plugins_dir, expected_sha256)
}

pub fn install_qkcode_bytes(
    archive_bytes: &[u8],
    plugins_dir: &Path,
    expected_sha256: Option<&str>,
) -> Result<InstalledPlugin, PluginHostError> {
    let actual_sha256 = compute_sha256(archive_bytes);
    if let Some(expected) = expected_sha256 {
        let expected_norm = expected.trim().to_ascii_lowercase();
        if actual_sha256 != expected_norm {
            return Err(PluginHostError::ChecksumMismatch {
                expected: expected_norm,
                actual: actual_sha256,
            });
        }
    }

    let mut archive = ZipArchive::new(Cursor::new(archive_bytes))?;

    // Validate all archive entry paths before touching the filesystem.
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let raw_name = entry.name().to_string();
        if !is_safe_relative_path(&raw_name) {
            return Err(PluginHostError::UnsafePath(raw_name));
        }
    }

    // Read and validate manifest.toml first.
    let manifest_src = {
        let mut entry = archive
            .by_name(MANIFEST_FILE)
            .map_err(|_| PluginHostError::MissingEntry(MANIFEST_FILE.to_string()))?;
        let mut s = String::new();
        entry.read_to_string(&mut s).map_err(|source| PluginHostError::Io {
            path: PathBuf::from(MANIFEST_FILE),
            source,
        })?;
        s
    };
    let manifest = PluginManifest::parse_toml(&manifest_src)?;

    // Unpack into `<plugins_dir>/<id>/<version>/`.
    let install_dir = plugins_dir.join(&manifest.id).join(&manifest.version);
    if install_dir.exists() {
        std::fs::remove_dir_all(&install_dir).map_err(|source| PluginHostError::Io {
            path: install_dir.clone(),
            source,
        })?;
    }
    std::fs::create_dir_all(&install_dir).map_err(|source| PluginHostError::Io {
        path: install_dir.clone(),
        source,
    })?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let rel = entry.name().replace('\\', "/");
        if !is_safe_relative_path(&rel) {
            return Err(PluginHostError::UnsafePath(rel));
        }
        let target = install_dir.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|source| PluginHostError::Io {
                path: target,
                source,
            })?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|source| PluginHostError::Io {
                    path: parent.to_path_buf(),
                    source,
                })?;
            }
            let mut out = std::fs::File::create(&target).map_err(|source| PluginHostError::Io {
                path: target.clone(),
                source,
            })?;
            std::io::copy(&mut entry, &mut out).map_err(|source| PluginHostError::Io {
                path: target,
                source,
            })?;
        }
    }

    let wasm_path = install_dir.join(&manifest.entry);
    if !wasm_path.is_file() {
        return Err(PluginHostError::MissingEntry(manifest.entry));
    }

    Ok(InstalledPlugin {
        manifest,
        root_dir: install_dir,
        wasm_path,
        sha256_hex: actual_sha256,
    })
}

/// Returns the platform-standard cache directory for unpacked `.qkcode` plugins.
/// On Windows this resolves to `%LOCALAPPDATA%\QuarkCode\plugins`.
pub fn default_plugins_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("QuarkCode").join("plugins"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn build_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in files {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf.into_inner()
    }

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quarkcode_{label}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn installs_valid_qkcode_with_sha256() {
        let manifest = r#"
id = "org.quarkcode.demo"
name = "Demo Plugin"
version = "0.1.0"
[permissions]
ui_status_bar = true
"#;
        let fake_wasm = b"\0asm\x01\x00\x00\x00";
        let archive = build_zip(&[("manifest.toml", manifest.as_bytes()), ("plugin.wasm", fake_wasm)]);
        let sha = compute_sha256(&archive);

        let dir = temp_dir("install_ok");
        let installed = install_qkcode_bytes(&archive, &dir, Some(&sha)).unwrap();
        assert_eq!(installed.manifest.id, "org.quarkcode.demo");
        assert_eq!(installed.sha256_hex, sha);
        assert!(installed.wasm_path.is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_checksum_mismatch() {
        let archive = build_zip(&[("manifest.toml", b"id='a'\nname='a'\nversion='1'"), ("plugin.wasm", b"x")]);
        let dir = temp_dir("bad_sha");
        let err = install_qkcode_bytes(&archive, &dir, Some("0000")).unwrap_err();
        assert!(matches!(err, PluginHostError::ChecksumMismatch { .. }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocks_zip_slip_attack() {
        let archive = build_zip(&[
            ("manifest.toml", b"id='a'\nname='a'\nversion='1'"),
            ("plugin.wasm", b"x"),
            ("../evil.txt", b"pwn"),
        ]);
        let dir = temp_dir("zip_slip");
        let err = install_qkcode_bytes(&archive, &dir, None).unwrap_err();
        assert!(matches!(err, PluginHostError::UnsafePath(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_missing_wasm_entry() {
        let archive = build_zip(&[("manifest.toml", b"id='a'\nname='a'\nversion='1'")]);
        let dir = temp_dir("missing_wasm");
        let err = install_qkcode_bytes(&archive, &dir, None).unwrap_err();
        assert!(matches!(err, PluginHostError::MissingEntry(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
