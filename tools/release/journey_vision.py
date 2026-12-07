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
    row = cv2.cvtColor(scene[y:y+height, x:x+width], cv2.COLOR_RGB2GRAY)
    def score(template):
        gray = cv2.cvtColor(np.asarray(template), cv2.COLOR_RGB2GRAY)
        if gray.shape[0] > height or gray.shape[1] > width or gray.std() < .5:
            raise JourneyFailure(2, 'RIG_INVALID_TEMPLATE')
        return float(cv2.minMaxLoc(cv2.matchTemplate(row, gray, cv2.TM_CCOEFF_NORMED))[1])
    expected_score = score(expected)
    rival_score = max((score(rival) for rival in rivals), default=0.)
    margin = expected_score - rival_score
    return {'passed': expected_score >= MATCH_THRESHOLD and margin >= MARGIN_THRESHOLD,
            'score': expected_score, 'rival_score': rival_score, 'margin': margin}

def load_templates(directory):
    directory = Path(directory)
    try:
        manifest = json.loads((directory / 'manifest.json').read_bytes().decode('utf-8'))
        required = {'tray-vi-telex.png', 'tray-en.png', 'tray-mixed.png'}
        if set(manifest['templates']) != required or manifest.get('geometry') != [1280, 800, 96]:
            raise ValueError('incomplete templates or unsupported geometry')
        if not manifest.get('source_version') or len(manifest.get('source_exe_sha256', '')) != 64:
            raise ValueError('missing reference build provenance')
        templates = {}
        for name, entry in manifest['templates'].items():
            if not entry.get('roi') or not entry.get('rivals') or not set(entry['rivals']).issubset(required - {name}):
                raise ValueError('missing row ROI or invalid rivals: ' + name)
            path = directory / name
            if hashlib.sha256(path.read_bytes()).hexdigest() != entry['sha256']:
                raise ValueError('template hash mismatch: ' + name)
            templates[name] = np.array(Image.open(path).convert('RGB'))
        return manifest, templates
    except (OSError, ValueError, KeyError) as exc:
        raise JourneyFailure(2, 'RIG_MISSING_TEMPLATE', details={'error': str(exc)}) from exc
