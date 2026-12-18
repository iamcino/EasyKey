"""Fixed-scale tray assertions. Every label is matched only inside its row ROI."""
import hashlib
import json
from pathlib import Path
import cv2
import numpy as np
from PIL import Image
try:
    from .journey_types import JourneyFailure
except ImportError:
    from journey_types import JourneyFailure

MATCH_THRESHOLD = .90
MARGIN_THRESHOLD = .15
SPEC_MAPPING = {
    'tray-vi-telex': {'template': 'tray-telex.png', 'surface': 'input-method-submenu'},
    'tray-en': {'template': 'tray-vietnamese.png', 'checked': False},
    'tray-mixed': {'template': 'tray-mixed.png', 'surface': 'top-level'},
}


def expected_checkmarks(typing_mode, input_type):
    if typing_mode not in ('english', 'vietnamese', 'mixed') or input_type not in ('telex', 'vni', 'simple-telex'):
        raise JourneyFailure(2, 'RIG_INVALID_TRAY_STATE')
    return {'tray-vietnamese.png': typing_mode == 'vietnamese',
            'tray-mixed.png': typing_mode == 'mixed',
            'tray-telex.png': input_type == 'telex'}


def verify_checkmark(scene, roi, expected, dy=0):
    # Light-theme check gutter only, excluding text, borders and hover highlight.
    black, stats = check_black_frame(scene)
    if black:
        raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details=stats)
    if not isinstance(roi, (list, tuple)) or len(roi) != 4 or any(type(v) is not int for v in roi):
        raise JourneyFailure(2, 'RIG_INVALID_ROI')
    x, y, width, height = roi
    y = y + int(dy)
    if min(x, y) < 0 or min(width, height) <= 0 or x+width > scene.shape[1] or y+height > scene.shape[0]:
        raise JourneyFailure(2, 'RIG_INVALID_ROI')
    gray = cv2.cvtColor(scene[y:y+height, x:x+width], cv2.COLOR_RGB2GRAY)
    ink_fraction = float((gray < 128).mean())
    # A filled/hovered gutter is not evidence of a checkmark.
    # Glyph ink measured 4.1% of the 14x14 gutter on the reference PC rig
    # (8 dark pixels, empty gutter 0%); floor 2% keeps empty and glyph apart.
    actual = .02 <= ink_fraction <= .60
    return {'passed': ink_fraction <= .60 and actual == expected,
            'expected': expected, 'actual': actual, 'ink_fraction': ink_fraction}


def capture():
    import mss
    with mss.mss() as screen:
        frame = screen.grab(screen.monitors[1])
        return np.array(Image.frombytes('RGB', frame.size, frame.rgb))

def save_frame(frame, path):
    Image.fromarray(frame).save(path)

def check_black_frame(rgb):
    gray = cv2.cvtColor(np.asarray(rgb), cv2.COLOR_RGB2GRAY)
    stats = {'mean_luma': float(gray.mean()), 'std_luma': float(gray.std())}
    return stats['mean_luma'] < 1.0 and stats['std_luma'] < .5, stats

def verify_label(scene, expected, rivals, roi):
    black, stats = check_black_frame(scene)
    if black:
        raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details=stats)
    if roi is None:
        raise ValueError('row ROI is mandatory')
    x, y, width, height = roi
    if min(x, y) < 0 or min(width, height) <= 0 or x+width > scene.shape[1] or y+height > scene.shape[0]:
        raise JourneyFailure(2, 'RIG_INVALID_ROI')
    # Menu anchor shifts a few pixels between rigs (taskbar layout); search a
    # vertically expanded window and report the row offset so the checkmark
    # gutter can follow the matched row. Offset 0 on the reference rig.
    expand = 12
    y0 = max(0, y - expand)
    y1 = min(scene.shape[0], y + height + expand)
    row = cv2.cvtColor(scene[y0:y1, x:x+width], cv2.COLOR_RGB2GRAY)
    def score(template):
        gray = cv2.cvtColor(np.asarray(template), cv2.COLOR_RGB2GRAY)
        if gray.shape[0] > row.shape[0] or gray.shape[1] > width or gray.std() < .5:
            raise JourneyFailure(2, 'RIG_INVALID_TEMPLATE')
        _, best, _, location = cv2.minMaxLoc(cv2.matchTemplate(row, gray, cv2.TM_CCOEFF_NORMED))
        return float(best), location
    expected_score, location = score(expected)
    def rival_at_location(template):
        # Rivals are scored on the matched patch only: an expanded window
        # also contains neighbouring rows, and a rival matching its own row
        # elsewhere in the window is not evidence against this row.
        gray = cv2.cvtColor(np.asarray(template), cv2.COLOR_RGB2GRAY)
        patch = row[location[1]:location[1] + gray.shape[0], location[0]:location[0] + gray.shape[1]]
        if patch.shape != gray.shape or gray.std() < .5 or patch.std() < .5:
            return 0.
        return float(cv2.minMaxLoc(cv2.matchTemplate(patch, gray, cv2.TM_CCOEFF_NORMED))[1])
    rival_score = max((rival_at_location(rival) for rival in rivals), default=0.)
    margin = expected_score - rival_score
    template_h = np.asarray(expected).shape[0]
    dy = (y0 + location[1]) - (y + (height - template_h) // 2)
    return {'passed': expected_score >= MATCH_THRESHOLD and margin >= MARGIN_THRESHOLD,
            'score': expected_score, 'rival_score': rival_score, 'margin': margin, 'dy': int(dy)}

def find_template_center(scene, template, roi):
    # Locate a template inside a scene ROI and return (center, score).
    # Used for controls the app does not expose through UIA (the Slint
    # Settings surface exposes only window chrome).
    black, stats = check_black_frame(scene)
    if black:
        raise JourneyFailure(2, 'RIG_NO_INPUT_DESKTOP', details=stats)
    x, y, width, height = roi
    if min(x, y) < 0 or min(width, height) <= 0 or x+width > scene.shape[1] or y+height > scene.shape[0]:
        raise JourneyFailure(2, 'RIG_INVALID_ROI')
    gray_template = cv2.cvtColor(np.asarray(template), cv2.COLOR_RGB2GRAY)
    if gray_template.shape[0] > height or gray_template.shape[1] > width or gray_template.std() < .5:
        raise JourneyFailure(2, 'RIG_INVALID_TEMPLATE')
    region = cv2.cvtColor(scene[y:y+height, x:x+width], cv2.COLOR_RGB2GRAY)
    _, score, _, location = cv2.minMaxLoc(cv2.matchTemplate(region, gray_template, cv2.TM_CCOEFF_NORMED))
    center = (x + location[0] + gray_template.shape[1] // 2,
              y + location[1] + gray_template.shape[0] // 2)
    return center, float(score)


def load_templates(directory):
    directory = Path(directory)
    try:
        manifest = json.loads((directory / 'manifest.json').read_bytes().decode('utf-8'))
        required = {'tray-vietnamese.png', 'tray-mixed.png', 'tray-telex.png'}
        if manifest.get('spec_mapping') != SPEC_MAPPING:
            raise ValueError('missing or incorrect ruled spec mapping')
        if set(manifest['templates']) != required or manifest.get('geometry') != [1280, 800, 96]:
            raise ValueError('incomplete templates or unsupported geometry')
        if not manifest.get('source_version') or len(manifest.get('source_exe_sha256', '')) != 64:
            raise ValueError('missing reference build provenance')
        templates = {}
        for name, entry in manifest['templates'].items():
            if not entry.get('roi') or not entry.get('checkmark_roi') or not entry.get('rivals') or not set(entry['rivals']).issubset(required - {name}):
                raise ValueError('missing row ROI or invalid rivals: ' + name)
            path = directory / name
            if hashlib.sha256(path.read_bytes()).hexdigest() != entry['sha256']:
                raise ValueError('template hash mismatch: ' + name)
            templates[name] = np.array(Image.open(path).convert('RGB'))
        remove_button = manifest.get('remove_button')
        if remove_button is not None:
            path = directory / remove_button['file']
            if hashlib.sha256(path.read_bytes()).hexdigest() != remove_button['sha256']:
                raise ValueError('template hash mismatch: ' + remove_button['file'])
            templates[remove_button['file']] = np.array(Image.open(path).convert('RGB'))
        advanced_row = manifest.get('advanced_row')
        if advanced_row is not None:
            path = directory / advanced_row['file']
            if hashlib.sha256(path.read_bytes()).hexdigest() != advanced_row['sha256']:
                raise ValueError('template hash mismatch: ' + advanced_row['file'])
            templates[advanced_row['file']] = np.array(Image.open(path).convert('RGB'))
        return manifest, templates
    except (OSError, ValueError, KeyError) as exc:
        raise JourneyFailure(2, 'RIG_MISSING_TEMPLATE', details={'error': str(exc)}) from exc
