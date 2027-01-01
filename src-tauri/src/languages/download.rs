//! One download: fetch to a temporary file in the user's models folder, check
//! it, unpack it, check and load the result, then give it its name. Until that
//! last step there is nothing that could be selected.
//!
//! Nothing here puts a URL or a network library's message in an error or the
//! log: the proxy address may hold a password.

use super::{downloaded, marker_path, CataloguePack, Marker, Options};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;
use url::Url;

const MAX_REDIRECTS: usize = 10;
const NOT_HTTPS: &str = "refused an address without HTTPS";
const TOO_MUCH: &str = "The server sent more data than expected";
const TOO_LITTLE: &str = "The download is incomplete";
const WRONG_HASH: &str = "The download is damaged: its checksum does not match";

#[derive(Debug)]
pub(super) enum Stop {
    Cancelled,
    Failed(String),
}

fn failed(message: impl Into<String>) -> Stop {
    Stop::Failed(message.into())
}

fn disk(e: io::Error) -> Stop {
    failed(format!("Could not write to the models folder: {e}"))
}

#[derive(Debug, Default)]
pub(super) struct Cancel {
    requested: AtomicBool,
    wake: Notify,
}

impl Cancel {
    pub(super) fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
        // Kept until the transfer asks, if it is not waiting yet.
        self.wake.notify_one();
    }

    pub(super) fn requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<(), Stop> {
        if self.requested() {
            Err(Stop::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// What the download tells the panel.
pub(super) trait Progress {
    /// A stage is starting.
    fn stage(&self, stage: &'static str);
    fn received(&self, bytes: u64);
    /// Runs `install` unless the download was cancelled; a cancel after this
    /// is too late.
    fn commit(&self, install: &mut dyn FnMut() -> Result<(), Stop>) -> Result<(), Stop>;
}

/// Removed when dropped, so that no way out leaves it behind.
struct Temporary(PathBuf);

impl Temporary {
    /// The names `remove_leftovers` looks for.
    fn new(dir: &Path, name: &str) -> Self {
        Self(dir.join(format!(".download-{name}.part")))
    }

    fn create(&self, options: &Options) -> Result<File, Stop> {
        let _ = fs::remove_file(&self.0);
        match &options.create {
            Some(create) => create(&self.0),
            None => File::options().write(true).create_new(true).open(&self.0),
        }
        .map_err(disk)
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Temporary files and markers of packs that a crash left behind.
pub(super) fn remove_leftovers(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let temporary = name.starts_with(".download-") && name.ends_with(".part");
        let orphan = name
            .strip_suffix(".downloaded.json")
            .is_some_and(|pack| pack.ends_with(".tzf") && !dir.join(pack).exists());
        if temporary || orphan {
            if let Err(e) = fs::remove_file(entry.path()) {
                log::warn!("Could not remove a leftover download: {e}");
            }
        }
    }
}

/// Whether the file at `path` may be replaced: there is none, or it is one
/// this app downloaded and nobody changed.
pub(super) fn check_destination(path: &Path) -> Result<(), String> {
    if fs::symlink_metadata(path).is_err() || downloaded(path).is_some() {
        return Ok(());
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    Err(format!(
        "{name} in the models folder was not downloaded by GhostWriter; rename or remove it first"
    ))
}

pub(super) struct Job<'a> {
    pub options: &'a Options,
    pub pack: &'a CataloguePack,
    /// The user's models folder.
    pub dir: &'a Path,
    /// Every models folder, for the other files that loading needs.
    pub model_dirs: &'a [PathBuf],
    pub proxy: Option<&'a str>,
    pub cancel: &'a Cancel,
}

impl Job<'_> {
    pub(super) fn run(&self, progress: &dyn Progress) -> Result<(), Stop> {
        let destination = self.dir.join(format!("{}.tzf", self.pack.name));
        check_destination(&destination).map_err(Stop::Failed)?;
        fs::create_dir_all(self.dir).map_err(disk)?;
        let compressed = Temporary::new(self.dir, &format!("{}.gz", self.pack.name));
        let unpacked = Temporary::new(self.dir, &self.pack.name);

        progress.stage("downloading");
        self.cancel.check()?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| failed("Could not start the download"))?;
        runtime.block_on(async {
            tokio::select! {
                biased;
                () = self.cancel.wake.notified() => Err(Stop::Cancelled),
                result = self.fetch(&compressed, progress) => result,
            }
        })?;

        progress.stage("unpacking");
        let hash = self.unpack(&compressed, &unpacked)?;

        progress.stage("checking");
        self.cancel.check()?;
        if hash != self.pack.sha256 {
            return Err(failed(WRONG_HASH));
        }
        let languages = (self.options.probe)(&unpacked.0, self.model_dirs)
            .map_err(|e| failed(format!("The downloaded pack does not load: {e}")))?;
        if !self
            .pack
            .languages
            .iter()
            .all(|code| super::has(&languages, code))
        {
            return Err(failed("The downloaded pack lacks its languages"));
        }

        progress.stage("installing");
        progress.commit(&mut || self.install(&unpacked.0, &destination, &languages))
    }

    fn allowed(insecure: Option<&str>, url: &Url) -> bool {
        url.scheme() == "https" || insecure == Some(url.origin().ascii_serialization().as_str())
    }

    fn client(&self) -> Result<reqwest::Client, Stop> {
        let insecure = self.options.insecure_origin.clone();
        let redirects = reqwest::redirect::Policy::custom(move |attempt| {
            if !Self::allowed(insecure.as_deref(), attempt.url()) {
                attempt.error(NOT_HTTPS)
            } else if attempt.previous().len() >= MAX_REDIRECTS {
                attempt.error("too many redirects")
            } else {
                attempt.follow()
            }
        });
        let mut builder = reqwest::Client::builder()
            .redirect(redirects)
            .referer(false)
            .connect_timeout(self.options.stall);
        builder = match self.proxy {
            // A proxy that cannot be used must not mean a direct connection.
            Some(proxy) => builder.proxy(
                Some(proxy)
                    .filter(|p| {
                        Url::parse(p)
                            .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "socks5"))
                    })
                    .and_then(|p| reqwest::Proxy::all(p).ok())
                    .ok_or_else(|| failed("The proxy setting is not valid"))?,
            ),
            None if !self.options.system_proxy => builder.no_proxy(),
            None => builder,
        };
        builder
            .build()
            .map_err(|_| failed("Could not start the download"))
    }

    fn network(&self, e: &reqwest::Error) -> Stop {
        failed(if e.is_redirect() {
            "The download was redirected to an address without HTTPS, or too often"
        } else if self.proxy.is_some() {
            "Network error: the download failed; check the connection and the proxy setting"
        } else {
            "Network error: the download failed; check the connection"
        })
    }

    async fn fetch(&self, to: &Temporary, progress: &dyn Progress) -> Result<(), Stop> {
        let url = Url::parse(&self.pack.url)
            .ok()
            .filter(|url| Self::allowed(self.options.insecure_origin.as_deref(), url))
            .ok_or_else(|| failed("Packs are only downloaded over HTTPS"))?;
        let stalled = |_| failed("The server stopped sending data");
        let mut response = tokio::time::timeout(self.options.stall, self.client()?.get(url).send())
            .await
            .map_err(stalled)?
            .map_err(|e| self.network(&e))?;
        let status = response.status();
        if status != reqwest::StatusCode::OK {
            return Err(failed(format!(
                "The server answered with error {}",
                status.as_u16()
            )));
        }
        let expected = self.pack.gz_size;
        if response.content_length().is_some_and(|n| n > expected) {
            return Err(failed(TOO_MUCH));
        }
        let mut file = to.create(self.options)?;
        let mut hash = Sha256::new();
        let mut received = 0;
        while let Some(chunk) = tokio::time::timeout(self.options.stall, response.chunk())
            .await
            .map_err(stalled)?
            .map_err(|e| self.network(&e))?
        {
            self.cancel.check()?;
            received += chunk.len() as u64;
            if received > expected {
                return Err(failed(TOO_MUCH));
            }
            file.write_all(&chunk).map_err(disk)?;
            hash.update(&chunk);
            progress.received(received);
        }
        if received < expected {
            return Err(failed(TOO_LITTLE));
        }
        if hex(hash) != self.pack.gz_sha256 {
            return Err(failed(WRONG_HASH));
        }
        Ok(())
    }

    /// Returns the sha256 of what was unpacked.
    fn unpack(&self, from: &Temporary, to: &Temporary) -> Result<String, Stop> {
        let mut input = flate2::read::GzDecoder::new(File::open(&from.0).map_err(disk)?);
        let mut file = to.create(self.options)?;
        let mut hash = Sha256::new();
        let mut written = 0;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            self.cancel.check()?;
            let n = input
                .read(&mut buffer)
                .map_err(|_| failed("The download is damaged and cannot be unpacked"))?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > self.pack.size {
                return Err(failed(TOO_MUCH));
            }
            file.write_all(&buffer[..n]).map_err(disk)?;
            hash.update(&buffer[..n]);
        }
        if written < self.pack.size {
            return Err(failed(TOO_LITTLE));
        }
        file.sync_all().map_err(disk)?;
        Ok(hex(hash))
    }

    fn install(&self, from: &Path, to: &Path, languages: &[String]) -> Result<(), Stop> {
        check_destination(to).map_err(Stop::Failed)?;
        // Renaming keeps the size and time, which say the file is still ours.
        let meta = fs::metadata(from).map_err(disk)?;
        let marker = Marker {
            size: meta.len(),
            modified: meta.modified().map_err(disk)?,
            languages: languages.to_vec(),
        };
        let marker_file = marker_path(to);
        let replacing = fs::symlink_metadata(to).is_ok();
        let json = serde_json::to_vec(&marker).map_err(|e| failed(e.to_string()))?;
        // `write_atomic` follows links, and this name must not lead elsewhere.
        if fs::symlink_metadata(&marker_file).is_ok_and(|m| m.is_symlink()) {
            fs::remove_file(&marker_file).map_err(disk)?;
        }
        crate::config::write_atomic(&marker_file, &json).map_err(disk)?;
        // A link fails if a file has appeared meanwhile; renaming would not.
        let placed = match (!replacing).then(|| fs::hard_link(from, to)) {
            Some(Ok(())) => Ok(()),
            Some(Err(e)) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
            // Not every file system has links.
            _ => fs::rename(from, to),
        };
        placed.map_err(|e| {
            let _ = fs::remove_file(&marker_file);
            disk(e)
        })
    }
}

fn hex(hash: Sha256) -> String {
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
