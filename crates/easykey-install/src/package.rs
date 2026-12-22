//! Getting a package and deciding whether it is genuine (R-UPD-3).

use crate::manifest::{
    package_file, package_urls, Manifest, ManifestError, MANIFEST_URLS, MAX_MANIFEST_BYTES,
};
use semver::Version;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub trait Net {
    /// Writes the body of an HTTPS GET to `out`, failing past `limit` bytes.
    fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()>;
}

pub trait SignerCheck {
    /// SHA-256 thumbprint of the certificate that signed `path`. An error
    /// when the file is unsigned or changed after signing.
    fn signer(&self, path: &Path) -> io::Result<String>;
}

#[derive(Debug)]
pub enum CheckError {
    Network(io::Error),
    Manifest(ManifestError),
}

#[derive(Debug)]
pub enum PackageError {
    Network(io::Error),
    /// Wrong hash or signer. The file has been deleted.
    NotGenuine,
}

pub fn latest(net: &dyn Net, pins: &[String]) -> Result<Manifest, CheckError> {
    let mut first_error = None;
    for url in MANIFEST_URLS {
        let mut body = Vec::new();
        let result = net
            .get(url, MAX_MANIFEST_BYTES, &mut body)
            .map_err(CheckError::Network)
            .and_then(|()| Manifest::parse(&body, pins).map_err(CheckError::Manifest));
        match result {
            Ok(manifest) => return Ok(manifest),
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    Err(first_error.expect("there is at least one manifest URL"))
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

/// Downloads into `dir` and returns the path of a verified package. Nothing
/// is left in `dir` on failure.
pub fn download(
    net: &dyn Net,
    signers: &dyn SignerCheck,
    manifest: &Manifest,
    dir: &Path,
) -> Result<PathBuf, PackageError> {
    std::fs::create_dir_all(dir).map_err(PackageError::Network)?;
    let path = dir.join(package_file(&manifest.version));
    if path.exists() && is_genuine(signers, manifest, &path) {
        return Ok(path);
    }
    let mut urls = vec![manifest.url.clone()];
    urls.extend(package_urls(&manifest.version));
    urls.dedup();
    let mut last = PackageError::NotGenuine;
    for url in urls {
        let fetched = File::create(&path)
            .and_then(|mut file| net.get(&url, manifest.size, &mut file).and(file.sync_all()));
        last = match fetched {
            Ok(()) if is_genuine(signers, manifest, &path) => return Ok(path),
            Ok(()) => PackageError::NotGenuine,
            Err(error) => PackageError::Network(error),
        };
        let _ = std::fs::remove_file(&path);
        // A host that serves a changed file ends the attempt: the person
        // should hear about it, not have it papered over by the other host.
        if matches!(last, PackageError::NotGenuine) {
            break;
        }
    }
    Err(last)
}

/// Hash against the manifest, then signer against the manifest, which
/// already matched the pinned list when it was parsed.
pub fn is_genuine(signers: &dyn SignerCheck, manifest: &Manifest, path: &Path) -> bool {
    file_sha256(path).is_ok_and(|hash| hash == manifest.sha256)
        && signers
            .signer(path)
            .is_ok_and(|signer| signer.eq_ignore_ascii_case(&manifest.signer_thumbprint))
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

    #[derive(Default)]
    struct FakeNet {
        pages: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Net for FakeNet {
        fn get(&self, url: &str, limit: u64, out: &mut dyn Write) -> io::Result<()> {
            self.asked.borrow_mut().push(url.to_string());
            let body = self.pages.get(url).ok_or(io::ErrorKind::NotFound)?;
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

    #[test]
    fn the_second_host_answers_when_the_first_cannot() {
        let pins = [PIN.to_string()];
        let mut net = FakeNet::default();
        assert!(matches!(latest(&net, &pins), Err(CheckError::Network(_))));
        net.pages.insert(MANIFEST_URLS[1].into(), sample(|_| {}));
        assert!(latest(&net, &pins).is_ok());
        net.pages
            .insert(MANIFEST_URLS[0].into(), b"<html>".to_vec());
        assert!(latest(&net, &pins).is_ok());
    }

    #[test]
    fn a_check_reports_a_bad_version_even_without_a_package() {
        let pins = [PIN.to_string()];
        let dir = dir("check");
        let mut net = FakeNet::default();
        net.pages.insert(MANIFEST_URLS[0].into(), sample(|_| {}));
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
    fn a_lost_connection_tries_the_other_host_and_leaves_nothing() {
        let manifest = manifest();
        let dir = dir("lost");
        let mut net = FakeNet::default();
        let error = download(&net, &Signed(PIN), &manifest, &dir).unwrap_err();
        assert!(matches!(error, PackageError::Network(_)));
        assert_eq!(files_in(&dir), 0);
        let [_, second] = package_urls(&manifest.version);
        net.pages.insert(second, PACKAGE.to_vec());
        assert!(download(&net, &Signed(PIN), &manifest, &dir).is_ok());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
