## What changes

## Release shape (standard: combined fix+bump PR)

- Standard EasyKey release PR: fix commit(s) plus one bump commit on top produced by `python tools/bump-version.py <version> <code> <date>`, one Lux gate for the whole PR, branch protection unchanged.
- The version number is auto-derived by the numbering rules; do not choose it manually.
- Verify with `python tools/check-version-consistency.py`, `python tools/release/verify_notes.py <version>`, and `python -m unittest discover -s tools/release -p "test_release*.py" -v`.

## Checklist

- [ ] Tests added or updated, suites green (normal and ASan/UBSan)
- [ ] Behavior change: README + PRIVACY + SECURITY updated in this same PR (both languages where the file is bilingual)
- [ ] User-visible change: CHANGELOG.md and CHANGELOG.en.md updated
- [ ] Release PR: fix commits + one bump-version.py bump commit; version.json, EasyKey.rc, WHATS_NEW and DESIGN version lines agree
