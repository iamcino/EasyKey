//! Why an update did not happen, in the words of the person, and when EasyKey
//! tries again by itself.

use easykey_install::package::{CheckError, PackageError};
use std::time::Duration;

/// After a failure, and then the usual rhythm. The network is often not there
/// yet in the first minute after sign-in.
const AGAIN: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];

pub fn again_after(failures: usize) -> Option<Duration> {
    AGAIN.get(failures.checked_sub(1)?).copied()
}

fn pick((vi, en): (&'static str, &'static str), english: bool) -> &'static str {
    if english {
        en
    } else {
        vi
    }
}

const OFFLINE: (&str, &str) = (
    "Không kết nối được tới GitHub và GitLab.",
    "GitHub and GitLab could not be reached.",
);
const NOT_THERE: (&str, &str) = (
    "GitHub và GitLab chưa có file của bản này.",
    "GitHub and GitLab do not have the file yet.",
);

pub fn of_check(error: &CheckError, english: bool) -> &'static str {
    let words = match error {
        CheckError::Network(error) if error.kind() == std::io::ErrorKind::NotFound => NOT_THERE,
        CheckError::Network(_) => OFFLINE,
        CheckError::Signature => (
            "Không xác minh được chữ ký của thông tin bản mới.",
            "The signature on the update information could not be verified.",
        ),
        CheckError::Manifest(_) => (
            "Thông tin bản mới không đọc được.",
            "The information about the new version could not be read.",
        ),
    };
    pick(words, english)
}

pub fn of_package(error: &PackageError, english: bool) -> &'static str {
    let words = match error {
        PackageError::Missing => NOT_THERE,
        PackageError::Network(_) => OFFLINE,
        PackageError::NotGenuine => (
            "File tải về không khớp chữ ký nên EasyKey đã xoá. Chưa có gì bị thay đổi.",
            "The signature of the file did not match, so EasyKey deleted it. Nothing was changed.",
        ),
        PackageError::Blocked(_) => (
            "File vừa tải bị khoá hoặc bị xoá, có thể do phần mềm diệt virus.",
            "The downloaded file was locked or removed, perhaps by antivirus software.",
        ),
        PackageError::Disk(_) => (
            "Không ghi được file. Hãy kiểm tra dung lượng ổ đĩa.",
            "The file could not be written. Check the disk space.",
        ),
    };
    pick(words, english)
}

/// A lost connection comes back by itself: the status line is enough. The rest
/// is told where the new version would be.
pub fn needs_the_person(error: &PackageError) -> bool {
    !matches!(error, PackageError::Missing | PackageError::Network(_))
}

/// The installer without a window ended with `code`.
pub fn of_installer(code: Option<i32>, english: bool) -> &'static str {
    let words = match code {
        Some(4) => (
            "Windows không nhận bộ gõ mới.",
            "Windows did not accept the new keyboard.",
        ),
        Some(8 | 9) => (
            "Bản mới đã cài. Hãy khởi động lại máy để dùng.",
            "The new version is installed. Restart the PC to use it.",
        ),
        Some(11) => ("File cài bị hỏng.", "The installer was damaged."),
        Some(10) => ("Không tải được bản mới.", "It could not be downloaded."),
        _ => (
            "Không ghi được file của EasyKey.",
            "The files of EasyKey could not be written.",
        ),
    };
    pick(words, english)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn it_tries_again_soon_and_then_as_usual() {
        let minutes = |failures| again_after(failures).map(|wait| wait.as_secs() / 60);
        assert_eq!(
            [0, 1, 2, 3, 4].map(minutes),
            [None, Some(1), Some(5), Some(30), None]
        );
    }

    #[test]
    fn every_failure_has_a_reason_of_its_own() {
        let io = || Error::from(ErrorKind::PermissionDenied);
        let all = [
            PackageError::Missing,
            PackageError::Network(io()),
            PackageError::NotGenuine,
            PackageError::Blocked(io()),
            PackageError::Disk(io()),
        ];
        for english in [false, true] {
            let mut words: Vec<_> = all.iter().map(|e| of_package(e, english)).collect();
            words.sort();
            words.dedup();
            assert_eq!(words.len(), all.len());
        }
        assert_eq!(all.iter().filter(|e| needs_the_person(e)).count(), 3);
    }
}
