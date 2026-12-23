//! The update manifest, `easykey-update.json` (R-UPD-6).

use semver::Version;
use serde::Deserialize;

pub const MANIFEST_FILE: &str = "easykey-update.json";
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
pub const MAX_PACKAGE_BYTES: u64 = 256 * 1024 * 1024;
pub const RELEASES_PAGE: &str = "https://github.com/iamcino/EasyKey/releases";

/// Asked in order; the second host answers when the first does not.
pub const MANIFEST_URLS: [&str; 2] = [
    "https://github.com/iamcino/EasyKey/releases/latest/download/easykey-update.json",
    "https://gitlab.com/cino-group/easykey/-/releases/permalink/latest/downloads/easykey-update.json",
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: Version,
    pub url: String,
    pub sha256: String,
    pub signer_thumbprint: String,
    #[serde(default)]
    pub bad_versions: Vec<Version>,
    /// Package size in bytes, for display and as a download limit.
    pub size: u64,
    #[serde(default)]
    pub notes: Notes,
    /// The package for ARM64; the fields above are the one for x64. After
    /// [`Manifest::parse`] they are the ones for this build.
    #[serde(default)]
    pub arm64: Option<Arm64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Arm64 {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Notes {
    #[serde(default)]
    pub vi: Vec<String>,
    #[serde(default)]
    pub en: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    /// Not JSON, or a required field is missing or malformed.
    Format(String),
    /// The package is not where this channel publishes (R-UPD-5).
    ForeignUrl,
    /// The package claims a signer this build does not trust.
    ForeignSigner,
}

pub fn package_file(version: &Version) -> String {
    let arm64 = if cfg!(target_arch = "aarch64") {
        "-arm64"
    } else {
        ""
    };
    format!("EasyKey-Setup-{version}{arm64}.exe")
}

/// The only places a package of this version can be published.
pub fn package_urls(version: &Version) -> [String; 2] {
    let file = package_file(version);
    [
        format!("https://github.com/iamcino/EasyKey/releases/download/v{version}/{file}"),
        format!("https://gitlab.com/cino-group/easykey/-/releases/v{version}/downloads/{file}"),
    ]
}

/// SHA-256 certificate thumbprints this build accepts, set when the
/// release is built. More than one lets a release accept the next
/// certificate before the current one expires. A build without any
/// refuses every package.
pub fn pinned_thumbprints() -> Vec<String> {
    parse_thumbprints(option_env!("EASYKEY_SIGNER_SHA256").unwrap_or_default())
}

fn parse_thumbprints(list: &str) -> Vec<String> {
    list.split(',')
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| is_sha256(t))
        .collect()
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Manifest {
    pub fn parse(bytes: &[u8], pins: &[String]) -> Result<Self, ManifestError> {
        let mut manifest: Manifest =
            serde_json::from_slice(bytes).map_err(|e| ManifestError::Format(e.to_string()))?;
        if cfg!(target_arch = "aarch64") {
            manifest.use_arm64()?;
        }
        manifest.sha256.make_ascii_lowercase();
        manifest.signer_thumbprint.make_ascii_lowercase();
        if !is_sha256(&manifest.sha256) {
            return Err(ManifestError::Format("sha256".into()));
        }
        if manifest.size == 0 || manifest.size > MAX_PACKAGE_BYTES {
            return Err(ManifestError::Format("size".into()));
        }
        if !package_urls(&manifest.version).contains(&manifest.url) {
            return Err(ManifestError::ForeignUrl);
        }
        if !pins.contains(&manifest.signer_thumbprint) {
            return Err(ManifestError::ForeignSigner);
        }
        Ok(manifest)
    }

    fn use_arm64(&mut self) -> Result<(), ManifestError> {
        let package = self
            .arm64
            .take()
            .ok_or_else(|| ManifestError::Format("arm64".into()))?;
        self.url = package.url;
        self.sha256 = package.sha256;
        self.size = package.size;
        Ok(())
    }

    /// There is no downgrade path (R-UPD-4).
    pub fn is_newer_than(&self, running: &Version) -> bool {
        self.version > *running
    }

    pub fn marks_bad(&self, running: &Version) -> bool {
        self.bad_versions.contains(running)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const PIN: &str = "ab00000000000000000000000000000000000000000000000000000000000000";

    pub fn sample(change: impl Fn(&mut serde_json::Value)) -> Vec<u8> {
        let mut value = serde_json::json!({
            "version": "2.0.1",
            "url": "https://github.com/iamcino/EasyKey/releases/download/v2.0.1/EasyKey-Setup-2.0.1.exe",
            "sha256": "CD".repeat(32),
            "signer_thumbprint": PIN.to_uppercase(),
            "bad_versions": ["2.0.0"],
            "size": 9,
            "notes": {"vi": ["a"], "en": ["b"]},
        });
        change(&mut value);
        serde_json::to_vec(&value).unwrap()
    }

    fn parse(change: impl Fn(&mut serde_json::Value)) -> Result<Manifest, ManifestError> {
        Manifest::parse(&sample(change), &[PIN.to_string()])
    }

    #[test]
    fn a_good_manifest_offers_only_a_newer_version() {
        let manifest = parse(|_| {}).unwrap();
        let v = |s: &str| Version::parse(s).unwrap();
        assert!(manifest.is_newer_than(&v("2.0.0")));
        assert!(manifest.is_newer_than(&v("2.0.1-beta.1")));
        assert!(!manifest.is_newer_than(&v("2.0.1")));
        assert!(!manifest.is_newer_than(&v("2.1.0")));
        assert!(manifest.marks_bad(&v("2.0.0")));
        assert!(!manifest.marks_bad(&v("2.0.1")));
    }

    #[test]
    fn a_package_from_another_channel_or_signer_is_refused() {
        for url in [
            "https://github.com/iamcino/EasyKey-Legacy/releases/download/v2.0.1/EasyKey-Setup-2.0.1.exe",
            "http://github.com/iamcino/EasyKey/releases/download/v2.0.1/EasyKey-Setup-2.0.1.exe",
            "https://github.com/iamcino/EasyKey/releases/download/v2.0.0/EasyKey-Setup-2.0.0.exe",
            "https://example.com/EasyKey-Setup-2.0.1.exe",
        ] {
            assert_eq!(parse(|m| m["url"] = url.into()), Err(ManifestError::ForeignUrl));
        }
        assert_eq!(
            parse(|m| m["signer_thumbprint"] = "00".repeat(32).into()),
            Err(ManifestError::ForeignSigner)
        );
        assert_eq!(
            Manifest::parse(&sample(|_| {}), &[]),
            Err(ManifestError::ForeignSigner),
            "a build without a pinned signer trusts nothing"
        );
    }

    #[test]
    fn malformed_fields_are_refused() {
        for (field, value) in [
            ("version", serde_json::json!("two")),
            ("sha256", serde_json::json!("abc")),
            ("size", serde_json::json!(0)),
            ("size", serde_json::json!(MAX_PACKAGE_BYTES + 1)),
            ("url", serde_json::json!(null)),
        ] {
            assert!(
                matches!(
                    parse(|m| m[field] = value.clone()),
                    Err(ManifestError::Format(_))
                ),
                "{field}"
            );
        }
        // A 1.x manifest is not ours.
        assert!(Manifest::parse(br#"{"latestWinVersion":"1.6.2"}"#, &[]).is_err());
    }

    #[test]
    fn names_never_match_what_old_clients_look_for() {
        let file = package_file(&Version::new(2, 0, 0));
        assert_ne!(file.to_lowercase(), "easykey.exe");
        assert_ne!(MANIFEST_FILE, "version.json");
        assert!(MANIFEST_URLS.iter().all(|url| url.ends_with(MANIFEST_FILE)));
    }

    #[test]
    fn an_arm64_build_takes_its_own_package() {
        let mut manifest: Manifest = serde_json::from_slice(&sample(|m| {
            m["arm64"] = serde_json::json!({"url": "arm", "sha256": "ef", "size": 7});
        }))
        .unwrap();
        manifest.use_arm64().unwrap();
        assert_eq!(
            (&*manifest.url, &*manifest.sha256, manifest.size),
            ("arm", "ef", 7)
        );
        assert!(
            manifest.use_arm64().is_err(),
            "never the package for another processor"
        );
    }

    #[test]
    fn thumbprint_list_drops_anything_that_is_not_one() {
        let two = format!("{PIN}, {},nope", "CD".repeat(32));
        assert_eq!(parse_thumbprints(&two), [PIN.to_string(), "cd".repeat(32)]);
        assert!(parse_thumbprints("").is_empty());
    }
}
