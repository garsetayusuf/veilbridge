//! `veilbridge update`: replace this program with a published release, after checking its
//! checksum.
//!
//! The release layout is the installer's: `veilbridge-<target>.tar.gz` and `SHASUMS256.txt`
//! under `/releases/latest/download` (or `/releases/download/<tag>`). The archive is
//! verified against the checksum list before anything is written, and the new binary
//! replaces the old one with an atomic rename.

use std::io::Read as _;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

const REPO: &str = "garsetayusuf/veilbridge";
const DEFAULT_BASE: &str = "https://github.com/garsetayusuf/veilbridge/releases";

pub struct UpdateOptions {
    /// Report the release version and change nothing.
    pub check: bool,
    /// A release tag to install; `latest` (the default) skips pre-releases.
    pub version: Option<String>,
    /// The releases URL, for mirrors and tests.
    pub base_url: Option<String>,
    /// Install here instead of replacing this binary.
    pub dest: Option<PathBuf>,
    /// Restart the installed daemon service after updating.
    pub restart: bool,
}

/// The Rust target triple for this machine.
fn target() -> Result<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-gnu"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        (os, arch) => bail!("no published binary for {os} {arch} (the releases are Linux and macOS, x86_64 and aarch64); see https://github.com/{REPO}"),
    }
}

/// The readable asset name, as install.sh names it; releases before 0.8.8 used the triple.
fn asset_names() -> Result<(&'static str, String)> {
    let target = target()?;
    let friendly = match target {
        "x86_64-unknown-linux-gnu" => "veilbridge-linux-x86_64.tar.gz",
        "aarch64-unknown-linux-gnu" => "veilbridge-linux-aarch64.tar.gz",
        "x86_64-apple-darwin" => "veilbridge-macos-x86_64.tar.gz",
        "aarch64-apple-darwin" => "veilbridge-macos-aarch64.tar.gz",
        _ => unreachable!("target lists every supported pair"),
    };
    Ok((friendly, format!("veilbridge-{target}.tar.gz")))
}

/// Where the release and its checksum list live for a version.
fn release_root(version: &str, base: &str) -> String {
    if version == "latest" { format!("{base}/latest/download") } else { format!("{base}/download/{version}") }
}

/// The checksum a `SHASUMS256.txt` line gives for `asset`, if any.
fn expected_checksum(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let sum = fields.next()?;
        let name = fields.next()?.trim_start_matches('*');
        (name == asset).then(|| sum.to_ascii_lowercase())
    })
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// The `veilbridge` member of a `.tar.gz` release archive.
fn extract_binary(archive: &[u8]) -> Result<Vec<u8>> {
    let mut tar = Vec::new();
    flate2::read::GzDecoder::new(archive).read_to_end(&mut tar).context("the archive is not gzip")?;
    let mut at = 0;
    while at + 512 <= tar.len() {
        let header = &tar[at..at + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = header[..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&header[..name_end]);
        let size_field = std::str::from_utf8(&header[124..136]).unwrap_or("").trim_matches('\0').trim();
        let size = usize::from_str_radix(size_field, 8).unwrap_or(0);
        let data = tar.get(at + 512..at + 512 + size).unwrap_or(&[]);
        if name.trim_end_matches('/') == "veilbridge" || name.ends_with("/veilbridge") {
            return Ok(data.to_vec());
        }
        at += 512 + size.div_ceil(512) * 512;
    }
    bail!("the archive does not contain a veilbridge binary")
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let reply = client.get(url).send().await.with_context(|| format!("no release at {url} - that version does not exist, or no release has been published yet. GitHub's 'latest' skips pre-releases; pin one with --version <tag> (see https://github.com/{REPO}/releases)"))?;
    let reply = reply.error_for_status().with_context(|| format!("downloading {url} failed"))?;
    Ok(reply.bytes().await.with_context(|| format!("reading {url} failed"))?.to_vec())
}

/// The version a binary at `path` reports, from its `--version` line.
fn binary_version(path: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new(path).arg("--version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.split_whitespace().find(|w| w.chars().next().is_some_and(|c| c.is_ascii_digit())).map(str::to_string)
}

pub fn update(opts: UpdateOptions) -> Result<i32> {
    let version = opts
        .version
        .or_else(|| std::env::var("VEILBRIDGE_VERSION").ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| "latest".into());
    let base = opts
        .base_url
        .or_else(|| std::env::var("VEILBRIDGE_BASE_URL").ok().filter(|v| !v.is_empty()))
        .unwrap_or_else(|| DEFAULT_BASE.into());
    let root = release_root(&version, &base);
    let (friendly, legacy) = asset_names()?;
    let sums_url = format!("{root}/SHASUMS256.txt");
    let current = env!("CARGO_PKG_VERSION").to_string();
    let dest = match opts.dest {
        Some(path) => path,
        None => std::env::current_exe().context("cannot find this program's own path")?,
    };
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async move {
        let client = reqwest::Client::builder()
            .user_agent(concat!("veilbridge/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(300))
            .build()
            .context("building the HTTP client")?;
        let sums = fetch(&client, &sums_url).await?;
        let sums = String::from_utf8_lossy(&sums);
        // The checksum list says which name this release uses (readable, or the old triple).
        let asset = [friendly, legacy.as_str()].into_iter().find(|a| expected_checksum(&sums, a).is_some()).with_context(|| format!("the checksum list does not name {friendly}"))?;
        let expected = expected_checksum(&sums, asset).expect("checked above");
        let archive = fetch(&client, &format!("{root}/{asset}")).await?;
        let actual = sha256_hex(&archive);
        if actual != expected {
            bail!("checksum mismatch: refusing to install (expected {expected}, got {actual})");
        }
        let binary = extract_binary(&archive)?;

        // Put the new binary beside the destination, read its version, then rename it into
        // place: a reader never sees a half-written file, and a failed check leaves the old
        // one untouched.
        // --check writes nothing near the destination (which may be read-only), only
        // runs the new binary from a temp file to report its version.
        let dir = if opts.check { std::env::temp_dir() } else { dest.parent().context("the destination has no folder")?.to_path_buf() };
        let tmp = dir.join(format!(".veilbridge-update-{}", std::process::id()));
        std::fs::write(&tmp, &binary).with_context(|| format!("cannot write {} (run with sudo, or install with install.sh)", tmp.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Keep the installed mode, but the result must be executable even if the
            // destination was not (an update always installs a program).
            let mode = if opts.check { 0o755 } else { std::fs::metadata(&dest).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o755) };
            let mode = if mode & 0o111 == 0 { 0o755 } else { mode };
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).ok();
        }
        let found = binary_version(&tmp);
        // The version to compare against is the destination's own (it may be another
        // installation, with --dest), not this process's.
        let installed = if dest.is_file() { binary_version(&dest) } else { None };
        let reference = installed.clone().unwrap_or_else(|| current.clone());
        if opts.check {
            let _ = std::fs::remove_file(&tmp);
            match &found {
                Some(v) if *v == reference => println!("veilbridge {reference} is up to date"),
                Some(v) => println!("veilbridge {v} is available (you have {reference}); run `veilbridge update` to install it"),
                None => println!("a release is available for {asset}, but its version cannot be read; you have {reference}"),
            }
            return Ok(0);
        }
        if found.as_deref() == Some(reference.as_str()) {
            let _ = std::fs::remove_file(&tmp);
            println!("veilbridge {reference} is already up to date");
            return Ok(0);
        }
        // Keep the old binary until the new one is proven to run in place, so a bad
        // release is rolled back instead of leaving a broken install.
        let backup = dir.join(format!(".veilbridge-previous-{}", std::process::id()));
        if dest.is_file() {
            std::fs::copy(&dest, &backup).with_context(|| format!("cannot back up {} before replacing it", dest.display()))?;
        }
        std::fs::rename(&tmp, &dest).with_context(|| format!("cannot replace {} (run with sudo, or install with install.sh)", dest.display()))?;
        if binary_version(&dest).is_none() {
            if backup.exists() {
                let _ = std::fs::rename(&backup, &dest);
                bail!("the new binary did not run, so the previous one was restored at {}", dest.display());
            }
            bail!("the new binary did not run");
        }
        let _ = std::fs::remove_file(&backup);
        match (found, installed) {
            (Some(v), Some(old)) => println!("updated {} to veilbridge {v} (was {old})", dest.display()),
            (Some(v), None) => println!("installed veilbridge {v} at {}", dest.display()),
            (None, _) => println!("updated {} (was {reference})", dest.display()),
        }
        if opts.restart {
            match crate::service::restart(None)? {
                Some(line) => println!("{line}"),
                None => println!("no boot service is installed, so there was nothing to restart"),
            }
        } else {
            println!("a running daemon or dashboard keeps the old version until it is restarted");
        }
        Ok(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asset_names_are_readable_and_keep_the_old_triple() {
        let root = release_root("latest", "https://example.test/releases");
        assert_eq!(root, "https://example.test/releases/latest/download");
        assert_eq!(release_root("v9.9.9", "https://example.test/releases"), "https://example.test/releases/download/v9.9.9");
        match asset_names() {
            Ok((friendly, legacy)) => {
                let target = target().unwrap();
                assert!(friendly.starts_with("veilbridge-") && friendly.ends_with(".tar.gz"), "{friendly}");
                assert!(!friendly.contains("unknown"), "the readable name has no vendor field: {friendly}");
                assert_eq!(legacy, format!("veilbridge-{target}.tar.gz"));
                // A release from before 0.8.8 is still found by its old name.
                let sums = format!("aaa  {legacy}\n");
                let picked = [friendly, legacy.as_str()].into_iter().find(|a| expected_checksum(&sums, a).is_some());
                assert_eq!(picked, Some(legacy.as_str()));
            }
            Err(e) => assert!(e.to_string().contains("no published binary"), "{e}"),
        }
    }

    #[test]
    fn the_checksum_list_is_matched_by_asset_name() {
        let sums = "aaa  veilbridge-x86_64-unknown-linux-gnu.tar.gz\nBBB *veilbridge-aarch64-unknown-linux-gnu.tar.gz\n";
        assert_eq!(expected_checksum(sums, "veilbridge-x86_64-unknown-linux-gnu.tar.gz").as_deref(), Some("aaa"));
        assert_eq!(expected_checksum(sums, "veilbridge-aarch64-unknown-linux-gnu.tar.gz").as_deref(), Some("bbb"));
        assert_eq!(expected_checksum(sums, "veilbridge-other.tar.gz"), None);
    }

    #[test]
    fn the_binary_is_read_from_a_tar_gz() {
        let payload = b"#!/bin/sh\necho veilbridge 9.9.9\n";
        let mut tar = Vec::new();
        let mut header = [0u8; 512];
        header[..10].copy_from_slice(b"veilbridge");
        let size = format!("{:o}", payload.len());
        let size = format!("{size:0>11}");
        header[124..135].copy_from_slice(size.as_bytes());
        header[156] = b'0';
        tar.extend_from_slice(&header);
        tar.extend_from_slice(payload);
        tar.resize(512 + 512, 0);
        let mut gz = Vec::new();
        {
            use std::io::Write as _;
            let mut enc = flate2::write::GzEncoder::new(&mut gz, flate2::Compression::fast());
            enc.write_all(&tar).unwrap();
            enc.finish().unwrap();
        }
        assert_eq!(extract_binary(&gz).unwrap(), payload);
        assert!(extract_binary(&gz[..gz.len() / 2]).is_err() || extract_binary(&[0u8; 8]).is_err());
    }
}
