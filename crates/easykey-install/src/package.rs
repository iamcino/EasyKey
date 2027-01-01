//! Getting a package and deciding whether it is genuine (R-UPD-3).

use crate::manifest::{
    package_file, package_urls, Manifest, ManifestError, MANIFEST_URLS, MAX_MANIFEST_BYTES,
};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub trait Net {
    /// Writes the body of an HTTPS GET to `out`, failing past `limit` bytes.
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()>;
}

pub trait SignerCheck {
    /// SHA-256 thumbprint of the certificate that signed `path`. An error
    /// when the file is unsigned or changed after signing.
    fn signer(&self, path: &Path) -> io::Result<String>;
    /// The version from the setup program's signed resources.
    fn package_version(&self, path: &Path) -> io::Result<String>;
}

#[derive(Debug)]
pub enum CheckError {
    Network(io::Error),
    Manifest(ManifestError),
    Signature,
}

/// Why there is no package, the least telling first: of two hosts the more
/// telling reason is reported.
#[derive(Debug)]
pub enum PackageError {
    /// No host has the file, or not yet.
    Missing,
    Network(io::Error),
    /// Wrong hash, signer or package version.
    NotGenuine,
    /// The download was complete, and then the file was gone or locked:
    /// security software does that.
    Blocked(io::Error),
    /// The file could not be written.
    Disk(io::Error),
}

impl PackageError {
    fn weight(&self) -> u8 {
        match self {
            Self::Missing => 0,
            Self::Network(_) => 1,
            Self::NotGenuine => 2,
            Self::Blocked(_) => 3,
            Self::Disk(_) => 4,
        }
    }
}

#[cfg(windows)]
use crate::win::signature::manifest_signer;

#[cfg(not(windows))]
fn manifest_signer(_: &[u8], _: &[u8]) -> io::Result<String> {
    Err(io::ErrorKind::Unsupported.into())
}

const MAX_SIGNATURE_BYTES: u64 = 64 * 1024;

fn signed_manifest(net: &dyn Net, url: &str, pins: &[String]) -> Result<Manifest, CheckError> {
    let mut body = Vec::new();
    let mut signature = Vec::new();
    net.get(url, MAX_MANIFEST_BYTES, &mut body)
        .map_err(CheckError::Network)?;
    net.get(&format!("{url}.sig"), MAX_SIGNATURE_BYTES, &mut signature)
        .map_err(CheckError::Network)?;
    if !manifest_signer(&body, &signature).is_ok_and(|hash| pins.contains(&hash)) {
        return Err(CheckError::Signature);
    }
    Manifest::parse(&body, pins).map_err(CheckError::Manifest)
}

/// Asks every host and takes the newest answer: a host can be behind.
pub fn latest(net: &dyn Net, pins: &[String]) -> Result<Manifest, CheckError> {
    let mut newest: Option<Manifest> = None;
    let mut first_error = None;
    for url in MANIFEST_URLS {
        // Publishing between the two GETs can give us different releases.
        // Fetch the pair once more before reporting a signature failure.
        let result = match signed_manifest(net, url, pins) {
            Err(CheckError::Signature) => signed_manifest(net, url, pins),
            result => result,
        };
        match result {
            Ok(manifest) => {
                if newest.as_ref().is_none_or(|n| manifest.version > n.version) {
                    newest = Some(manifest);
                }
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    newest.ok_or_else(|| first_error.expect("there is at least one manifest URL"))
}

#[derive(Debug)]
pub struct Check {
    /// The running version is on the bad list. Known even when no newer
    /// package could be fetched.
    pub running_is_bad: bool,
    pub update: Update,
}

#[derive(Debug)]
pub enum Update {
    None,
    Ready(Manifest, PathBuf),
    Failed(Manifest, PackageError),
}

/// One check: manifest, then the package if it is newer. The package is
/// verified here so the notice can say so, and again before it runs.
pub fn check(
    net: &dyn Net,
    signers: &dyn SignerCheck,
    pins: &[String],
    running: &Version,
    dir: &Path,
) -> Result<Check, CheckError> {
    let manifest = latest(net, pins)?;
    let running_is_bad = manifest.marks_bad(running);
    let update = if manifest.is_newer_than(running) {
        match download(net, signers, &manifest, dir) {
            Ok(path) => Update::Ready(manifest, path),
            Err(error) => Update::Failed(manifest, error),
        }
    } else {
        // Left from the update that brought this version.
        let _ = std::fs::remove_dir_all(dir);
        Update::None
    };
    Ok(Check {
        running_is_bad,
        update,
    })
}

/// Rounds over all hosts, and the pause before the next one. Only a lost
/// connection is worth another round.
const ROUNDS: u32 = 3;
const PAUSE: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 3 });

/// Downloads into `dir` and returns the path of a verified package. Nothing
/// is left in `dir` on failure.
pub fn download(
    net: &dyn Net,
    signers: &dyn SignerCheck,
    manifest: &Manifest,
    dir: &Path,
) -> Result<PathBuf, PackageError> {
    std::fs::create_dir_all(dir).map_err(PackageError::Disk)?;
    let path = dir.join(package_file(&manifest.version));
    if path.exists() {
        if is_genuine(signers, manifest, &path) {
            return Ok(path);
        }
        std::fs::remove_file(&path).map_err(PackageError::Disk)?;
    }
    let mut urls = vec![manifest.url.clone()];
    urls.extend(package_urls(&manifest.version));
    urls.dedup();
    let mut round = 1;
    loop {
        let mut worst = PackageError::Missing;
        for url in &urls {
            // A changed file is deleted and never installed, and the next
            // host may well have the right one.
            let error = match fetch(net, signers, manifest, url, &path) {
                Ok(()) => return Ok(path),
                Err(error) => error,
            };
            if error.weight() >= worst.weight() {
                worst = error;
            }
        }
        if round == ROUNDS || !matches!(worst, PackageError::Network(_)) {
            return Err(worst);
        }
        std::thread::sleep(PAUSE * round);
        round += 1;
    }
}

/// One file from one host.
fn fetch(
    net: &dyn Net,
    signers: &dyn SignerCheck,
    manifest: &Manifest,
    url: &str,
    path: &Path,
) -> Result<(), PackageError> {
    // Authenticode needs an executable. Only a verified download gets
    // the final name, even if the process stops halfway through a write.
    let part = path.with_extension(format!("{}.part.exe", std::process::id()));
    let file = File::create_new(&part).map_err(PackageError::Disk)?;
    let result = write_download(net, manifest, url, file)
        .and_then(|()| verify(signers, manifest, &part))
        .and_then(|()| std::fs::rename(&part, path).map_err(PackageError::Disk));
    if result.is_err() {
        let _ = std::fs::remove_file(part);
    }
    result
}

fn write_download(
    net: &dyn Net,
    manifest: &Manifest,
    url: &str,
    file: File,
) -> Result<(), PackageError> {
    let mut disk = Disk { file, error: None };
    let fetched = net.get(url, manifest.size, &mut disk);
    if let Some(error) = disk.error {
        return Err(PackageError::Disk(error));
    }
    fetched.map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => PackageError::Missing,
        // Longer than the manifest says.
        io::ErrorKind::FileTooLarge => PackageError::NotGenuine,
        _ => PackageError::Network(error),
    })?;
    disk.file.sync_all().map_err(PackageError::Disk)
}

/// Tells a full disk from a lost connection.
struct Disk {
    file: File,
    error: Option<io::Error>,
}

impl Write for Disk {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.file.write(data).map_err(|error| {
            let kind = error.kind();
            if kind != io::ErrorKind::Interrupted {
                self.error = Some(error);
            }
            kind.into()
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

/// Hash against the manifest, then signer against the manifest, which
/// already matched the pinned list when it was parsed.
pub fn verify(
    signers: &dyn SignerCheck,
    manifest: &Manifest,
    path: &Path,
) -> Result<(), PackageError> {
    if file_sha256(path).map_err(PackageError::Blocked)? != manifest.sha256 {
        return Err(PackageError::NotGenuine);
    }
    if signers
        .signer(path)
        .is_ok_and(|signer| signer.eq_ignore_ascii_case(&manifest.signer_thumbprint))
        && signers
            .package_version(path)
            .is_ok_and(|version| version == manifest.version.to_string())
    {
        Ok(())
    } else {
        Err(PackageError::NotGenuine)
    }
}

pub fn is_genuine(signers: &dyn SignerCheck, manifest: &Manifest, path: &Path) -> bool {
    verify(signers, manifest, path).is_ok()
}

pub fn file_sha256(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&buffer[..n]),
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::tests::{sample, PIN};
    use std::cell::RefCell;
    use std::collections::HashMap;

    struct FakeNet {
        pages: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
        /// For every other page.
        failure: io::ErrorKind,
    }

    impl Default for FakeNet {
        fn default() -> Self {
            Self {
                pages: HashMap::new(),
                asked: RefCell::default(),
                failure: io::ErrorKind::ConnectionReset,
            }
        }
    }

    impl Net for FakeNet {
        fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()> {
            self.asked.borrow_mut().push(url.to_string());
            let body = self.pages.get(url).ok_or(self.failure)?;
            if body.len() as u64 > limit {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            out.write_all(body)
        }
    }

    struct Signed(&'static str);

    impl SignerCheck for Signed {
        fn signer(&self, _: &Path) -> io::Result<String> {
            Ok(self.0.to_string())
        }

        fn package_version(&self, _: &Path) -> io::Result<String> {
            Ok("2.0.1".into())
        }
    }

    const PACKAGE: &[u8] = b"installer";

    fn manifest() -> Manifest {
        let hash = hex(&Sha256::digest(PACKAGE));
        Manifest::parse(
            &sample(|m| m["sha256"] = hash.clone().into()),
            &[PIN.to_string()],
        )
        .unwrap()
    }

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ek-package-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn files_in(dir: &Path) -> usize {
        std::fs::read_dir(dir).unwrap().count()
    }

    // Generated by tools/package.py sign_manifest with a discarded RSA key.
    #[cfg(windows)]
    const HOUSE: &str = "e9ab23a393a1327b82ae24ebbda638e7a2f4d2815864e7dc17df7395237c49d8";

    #[cfg(windows)]
    fn publish(net: &mut FakeNet, host: usize, newer: bool) {
        let url = MANIFEST_URLS[host];
        let (body, signature): (&[u8], &[u8]) = if newer {
            (
                include_bytes!("win/fixtures/2.0.2.json"),
                include_bytes!("win/fixtures/2.0.2.json.sig"),
            )
        } else {
            (
                include_bytes!("win/fixtures/2.0.1.json"),
                include_bytes!("win/fixtures/2.0.1.json.sig"),
            )
        };
        net.pages.insert(url.into(), body.to_vec());
        net.pages.insert(format!("{url}.sig"), signature.to_vec());
    }

    #[cfg(windows)]
    #[test]
    fn only_a_complete_signed_pair_counts() {
        let pins = [HOUSE.to_string()];
        let mut net = FakeNet::default();
        let url = MANIFEST_URLS[0];
        let sig = format!("{url}.sig");
        publish(&mut net, 0, false);
        assert!(latest(&net, &pins).is_ok());
        assert!(matches!(
            latest(&net, &[PIN.into()]),
            Err(CheckError::Signature)
        ));
        let signature = net.pages.remove(&sig).unwrap();
        assert!(matches!(latest(&net, &pins), Err(CheckError::Network(_))));
        net.pages
            .insert(sig.clone(), vec![0; MAX_SIGNATURE_BYTES as usize + 1]);
        assert!(
            matches!(latest(&net, &pins), Err(CheckError::Network(e)) if e.kind() == io::ErrorKind::FileTooLarge)
        );
        net.pages.insert(
            sig.clone(),
            include_bytes!("win/fixtures/foreign.sig").to_vec(),
        );
        assert!(matches!(latest(&net, &pins), Err(CheckError::Signature)));
        net.pages.insert(sig.clone(), signature.clone());
        net.pages.get_mut(&sig).unwrap().push(0);
        assert!(matches!(latest(&net, &pins), Err(CheckError::Signature)));
        net.pages.insert(sig.clone(), signature.clone());
        net.pages.get_mut(url).unwrap()[0] ^= 1;
        assert!(matches!(latest(&net, &pins), Err(CheckError::Signature)));
        // A release changed between requests. The other host still works.
        publish(&mut net, 0, true);
        net.pages.insert(sig, signature);
        publish(&mut net, 1, false);
        assert_eq!(latest(&net, &pins).unwrap().version, Version::new(2, 0, 1));
    }

    #[cfg(windows)]
    #[test]
    fn a_host_that_is_behind_does_not_hide_a_newer_version() {
        let mut net = FakeNet::default();
        for newer in [false, true] {
            publish(&mut net, 0, newer);
            publish(&mut net, 1, !newer);
            assert_eq!(
                latest(&net, &[HOUSE.into()]).unwrap().version,
                Version::new(2, 0, 2)
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_check_reports_a_bad_version_even_without_a_package() {
        let pins = [HOUSE.to_string()];
        let dir = dir("check");
        let mut net = FakeNet::default();
        publish(&mut net, 0, false);
        let run = |net: &FakeNet, running: &str| {
            let running = Version::parse(running).unwrap();
            check(net, &Signed(PIN), &pins, &running, &dir).unwrap()
        };
        let bad = run(&net, "2.0.0");
        assert!(bad.running_is_bad);
        assert!(matches!(
            bad.update,
            Update::Failed(_, PackageError::Network(_))
        ));
        let current = run(&net, "2.0.1");
        assert!(!current.running_is_bad);
        assert!(matches!(current.update, Update::None));
        assert!(!dir.exists(), "old packages are cleared once up to date");
    }

    #[test]
    fn a_genuine_package_is_kept_and_not_fetched_twice() {
        let manifest = manifest();
        let dir = dir("good");
        let mut net = FakeNet::default();
        net.pages.insert(manifest.url.clone(), PACKAGE.to_vec());
        let path = download(&net, &Signed(PIN), &manifest, &dir).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), PACKAGE);
        download(&net, &Signed(PIN), &manifest, &dir).unwrap();
        assert_eq!(net.asked.borrow().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_changed_package_is_deleted() {
        let manifest = manifest();
        let dir = dir("changed");
        let mut net = FakeNet::default();
        net.pages
            .insert(manifest.url.clone(), b"instaIler".to_vec());
        let error = download(&net, &Signed(PIN), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::NotGenuine));
        assert_eq!(files_in(&dir), 0);
        // The other host has the right one.
        let [_, second] = package_urls(&manifest.version);
        net.pages.insert(second, PACKAGE.to_vec());
        let path = download(&net, &Signed(PIN), &manifest, &dir).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), PACKAGE);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_right_bytes_from_the_wrong_signer_are_deleted() {
        let manifest = manifest();
        let dir = dir("signer");
        let mut net = FakeNet::default();
        net.pages.insert(manifest.url.clone(), PACKAGE.to_vec());
        let error = download(&net, &Signed("someone else"), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::NotGenuine));
        assert_eq!(files_in(&dir), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_final_name_is_absent_during_verification() {
        struct Checking(PathBuf);

        impl SignerCheck for Checking {
            fn signer(&self, path: &Path) -> io::Result<String> {
                assert!(!self.0.exists());
                assert_eq!(std::fs::read(path)?, PACKAGE);
                Ok(PIN.into())
            }

            fn package_version(&self, _: &Path) -> io::Result<String> {
                assert!(!self.0.exists());
                Ok("2.0.1".into())
            }
        }

        let manifest = manifest();
        let dir = dir("staging");
        let final_path = dir.join(package_file(&manifest.version));
        let mut net = FakeNet::default();
        net.pages.insert(manifest.url.clone(), PACKAGE.to_vec());
        let path = download(&net, &Checking(final_path.clone()), &manifest, &dir).unwrap();
        assert_eq!(path, final_path);
        assert_eq!(files_in(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_genuine_old_installer_cannot_pass_as_a_newer_one() {
        let mut manifest = manifest();
        manifest.version = "2.0.2".parse().unwrap();
        manifest.url = package_urls(&manifest.version)[0].clone();
        let dir = dir("old");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(package_file(&manifest.version)), PACKAGE).unwrap();
        let mut net = FakeNet::default();
        net.pages.insert(manifest.url.clone(), PACKAGE.to_vec());
        let error = download(&net, &Signed(PIN), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::NotGenuine));
        assert_eq!(files_in(&dir), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lost_connection_tries_the_other_host_and_leaves_nothing() {
        let manifest = manifest();
        let dir = dir("lost");
        let mut net = FakeNet::default();
        let error = download(&net, &Signed(PIN), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::Network(_)));
        assert_eq!(files_in(&dir), 0);
        assert_eq!(net.asked.borrow().len(), 2 * ROUNDS as usize);
        let [_, second] = package_urls(&manifest.version);
        net.pages.insert(second, PACKAGE.to_vec());
        assert!(download(&net, &Signed(PIN), &manifest, &dir).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_version_without_a_file_is_not_a_lost_connection() {
        let manifest = manifest();
        let dir = dir("missing");
        let net = FakeNet {
            failure: io::ErrorKind::NotFound,
            ..Default::default()
        };
        let error = download(&net, &Signed(PIN), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::Missing));
        assert_eq!(net.asked.borrow().len(), 2, "asking again does not help");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_named() {
        let dir = dir("disk");
        std::fs::write(&dir, "a file is in the way").unwrap();
        let error = download(&FakeNet::default(), &Signed(PIN), &manifest(), &dir).unwrap_err();
        assert!(matches!(error, PackageError::Disk(_)));
        std::fs::remove_file(dir).unwrap();
    }

    #[test]
    fn a_file_taken_away_after_the_download_is_blocked() {
        let gone = dir("gone").join("setup.exe");
        let error = verify(&Signed(PIN), &manifest(), &gone).unwrap_err();
        assert!(matches!(error, PackageError::Blocked(_)));
    }
}
