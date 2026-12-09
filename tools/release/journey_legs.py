#!/usr/bin/env python3
"""Diff-scope classifier for release journey legs.

Cino's patch journey law (2026-12-09 21:28 +07): a patch release runs
ONLY the core upgrade journey - the real upgrade (restart, new pid, exe
matches the shipped build) plus the legs proving the exact defects the
patch fixes. Legs outside the defect scope are dropped.

This module is the mechanism: the release driver diffs the previous
release against the new one and classifies the scope.

- FULL: the diff touches an installer / uninstaller / updater surface
  (pattern list below). Every journey step runs.
- CORE: anything else. Every step runs except 'uninstall-check', which
  is reported as skipped with a named reason, in the journey events and
  in the release report's legs table.
- Any scope error (missing refs, git failure, empty diff) fails closed
  to FULL: an unreadable scope never shrinks the journey.
"""
import re
import subprocess

ALL_STEPS = ('rig-preflight', 'pre-state-capture', 'upgrade-trigger',
             'restart-detection', 'tray-label-checks', 'typing-check',
             'uninstall-check')

CORE_SKIP_REASON = ('core-scope: diff touches no installer/uninstaller/'
                    'updater surface')

# (name, regex) - matched against repo-relative paths with forward
# slashes. ANY hit on ANY path in the release diff selects FULL.
FULL_PATTERNS = (
    # Updater surface and its tests: Updater.*, UpdateCleanup.*,
    # UpdateSignature.*, UpdateNoticePolicy.h, Update*Tests.cpp.
    ('updater-surface', re.compile(r'^Sources/.*[Uu]pdat')),
    # Installer / uninstaller / setup surface anywhere in the tree,
    # including packaging scripts (.nsi, .iss) if they appear.
    ('installer-surface', re.compile(r'(?i)(install|uninstall|setup)')),
    # The journey and driver mechanics themselves.
    ('journey-mechanics', re.compile(r'^tools/release/(journey|release)')),
    # Pipeline mechanics that build the installer / updater payloads.
    ('pipeline-mechanics', re.compile(r'^(\.github/workflows/|\.gitlab-ci\.yml$)')),
)


def classify_paths(paths):
    """Classify an explicit list of changed paths.

    Returns a dict: scope ('FULL'|'CORE'), hits (list of
    {'path', 'pattern'}), reason. An empty path list is a scope error
    and fails closed to FULL.
    """
    paths = [str(p).replace('\\', '/') for p in paths]
    if not paths:
        return {'scope': 'FULL', 'hits': [],
                'reason': 'scope-error: empty diff - failing closed to FULL'}
    hits = []
    for path in paths:
        for name, pattern in FULL_PATTERNS:
            if pattern.search(path):
                hits.append({'path': path, 'pattern': name})
                break
    if hits:
        return {'scope': 'FULL', 'hits': hits,
                'reason': 'diff touches installer/uninstaller/updater surface'}
    return {'scope': 'CORE', 'hits': [],
            'reason': 'diff touches no installer/uninstaller/updater surface'}


def classify_refs(from_ref, to_ref, *, cwd=None, runner=None):
    """Classify the git diff between two refs, fail-closed to FULL.

    Any git failure (missing ref, not a repo, nonzero exit) is a scope
    error and returns FULL with the error in the reason.
    """
    run = runner or subprocess.run
    try:
        proc = run(['git', 'diff', '--name-only', from_ref, to_ref],
                   capture_output=True, text=True, cwd=cwd, timeout=120)
    except (OSError, subprocess.SubprocessError) as exc:
        return {'scope': 'FULL', 'hits': [],
                'reason': f'scope-error: git diff failed to run ({exc}) - '
                          'failing closed to FULL',
                'from_ref': from_ref, 'to_ref': to_ref}
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or '').strip().splitlines()
        return {'scope': 'FULL', 'hits': [],
                'reason': 'scope-error: git diff exited '
                          f'{proc.returncode} ({detail[0] if detail else "no output"}) - '
                          'failing closed to FULL',
                'from_ref': from_ref, 'to_ref': to_ref}
    result = classify_paths(proc.stdout.splitlines())
    result.update({'from_ref': from_ref, 'to_ref': to_ref,
                   'paths': [line for line in proc.stdout.splitlines() if line]})
    return result


def legs_for(scope):
    """Journey legs for a classified scope.

    FULL runs every step. CORE runs every step except
    'uninstall-check', which is carried as a skipped leg with the
    named core-scope reason.
    """
    if scope == 'CORE':
        return {'steps': [s for s in ALL_STEPS if s != 'uninstall-check'],
                'skipped': [{'step': 'uninstall-check',
                             'reason': CORE_SKIP_REASON}]}
    return {'steps': list(ALL_STEPS), 'skipped': []}


def legs_table_lines(classification, legs):
    """Markdown legs table for the release report."""
    lines = []
    lines.append(f"- Scope: {classification.get('scope')}")
    lines.append(f"- From: {classification.get('from_ref')}")
    lines.append(f"- To: {classification.get('to_ref')}")
    lines.append(f"- Reason: {classification.get('reason')}")
    for hit in classification.get('hits', []):
        lines.append(f"- FULL hit: {hit['path']} ({hit['pattern']})")
    lines.append('')
    lines.append('| leg | disposition |')
    lines.append('|------|-------------|')
    for step in legs.get('steps', []):
        lines.append(f'| {step} | run |')
    for skipped in legs.get('skipped', []):
        lines.append(f"| {skipped['step']} | skipped: {skipped['reason']} |")
    return lines
