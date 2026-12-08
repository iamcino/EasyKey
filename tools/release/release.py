#!/usr/bin/env python3
"""Resumable dual-host release driver (P4)."""
import argparse
import datetime
import hashlib
import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
RELEASE_DIR = ROOT / "tools" / "release"
STATE_FILE = RELEASE_DIR / ".release-state.json"
PAT_PATH = Path(r"C:\Users\Garen\.ssh\gitlab-easykey-token.txt")
ENV_ID = 29679553574
GL_PROJECT = "88681702"
GL_BASE = "https://gitlab.com/api/v4"
STEP_NAMES = [
    "preflight",
    "dispatch-github",
    "approve-environment",
    "wait-github",
    "play-gitlab",
    "wait-gitlab",
    "verify",
    "journey",
    "report",
]

VK_MAP = {'down', 'up', 'left', 'right', 'enter', 'return', 'escape', 'esc', 'tab', 'space'}


class StepFailure(Exception):
    def __init__(self, step, message):
        super().__init__(f"{step}: {message}")
        self.step = step
        self.message = message


def log(msg):
    print(msg, flush=True)


def now_iso():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def run_subprocess(args, timeout=120, cwd=None):
    if cwd is None:
        cwd = ROOT
    try:
        p = subprocess.run(args, cwd=str(cwd), capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return 124, "", f"timeout after {timeout}s"
    except Exception as exc:
        return 1, "", str(exc)
    try:
        out = p.stdout.decode("utf-8")
    except UnicodeDecodeError:
        out = p.stdout.decode("utf-8", errors="replace")
    try:
        err = p.stderr.decode("utf-8")
    except UnicodeDecodeError:
        err = p.stderr.decode("utf-8", errors="replace")
    return p.returncode, out, err


def read_text(path):
    with open(path, "rb") as f:
        data = f.read()
    return data.decode("utf-8")


def g(obj, key, default=None):
    if isinstance(obj, dict):
        return obj.get(key, default)
    return default


def load_state():
    if STATE_FILE.exists():
        try:
            with open(STATE_FILE, "rb") as f:
                data = json.loads(f.read().decode("utf-8"))
            if isinstance(data, dict):
                data.setdefault("steps", [])
                return data
        except Exception:
            pass
    return {"version": None, "started_at": None, "steps": []}


def save_state(state):
    STATE_FILE.parent.mkdir(parents=True, exist_ok=True)
    STATE_FILE.write_text(json.dumps(state, indent=2, ensure_ascii=False), encoding="utf-8")


def find_step(state, name):
    for s in state.get("steps", []):
        if s.get("name") == name:
            return s
    return None


def ensure_step(state, name):
    if find_step(state, name) is None:
        state["steps"].append(
            {"name": name, "status": "pending", "started_at": None,
             "finished_at": None, "data": {}, "error": None}
        )


def mark_step(state, name, status, data=None, error=None):
    s = find_step(state, name)
    if s is None:
        ensure_step(state, name)
        s = find_step(state, name)
    s["status"] = status
    if status == "running" and s.get("started_at") is None:
        s["started_at"] = now_iso()
    if status in ("done", "failed", "skipped", "skipped-pending"):
        s["finished_at"] = now_iso()
    if data is not None:
        s["data"] = data
    if error is not None:
        s["error"] = error


def parse_pending_deployments(payload):
    if payload is None:
        return [], "pending_deployments: empty response"
    if isinstance(payload, list):
        return payload, None
    if isinstance(payload, dict):
        for key in ("pending_deployments", "deployments", "items"):
            if key in payload and isinstance(payload[key], list):
                return payload[key], None
        return [], "pending_deployments: unexpected dict response"
    return [], "pending_deployments: unexpected type"


def parse_runs(payload):
    if isinstance(payload, list):
        return payload
    if isinstance(payload, dict):
        for key in ("workflow_runs", "runs", "items"):
            if isinstance(payload.get(key), list):
                return payload[key]
    return []


def parse_pipeline_list(payload):
    if isinstance(payload, list):
        return payload
    if isinstance(payload, dict):
        for key in ("pipelines", "items"):
            if isinstance(payload.get(key), list):
                return payload[key]
    return []


def parse_jobs(payload):
    if isinstance(payload, list):
        return payload
    if isinstance(payload, dict):
        for key in ("jobs", "items"):
            if isinstance(payload.get(key), list):
                return payload[key]
    return []


def parse_datetime(s):
    if not s:
        return None
    try:
        return datetime.datetime.fromisoformat(s.replace("Z", "+00:00"))
    except Exception:
        return None


DRILL_MAX_AGE_DAYS = 10
DRILL_RUNNER_ID = 60856918


def _drill_timestamp(pipeline):
    if not isinstance(pipeline, dict):
        return None
    for key in ("finished_at", "updated_at", "created_at"):
        dt = parse_datetime(g(pipeline, key))
        if dt is not None:
            return dt
    return None


def latest_drill_pipeline(pipelines):
    if isinstance(pipelines, dict):
        for key in ("pipelines", "items", "data"):
            if isinstance(pipelines.get(key), list):
                pipelines = pipelines[key]
                break
        else:
            if "status" in pipelines or "id" in pipelines:
                return pipelines
            return None
    if not isinstance(pipelines, list) or not pipelines:
        return None
    return max(pipelines, key=lambda p: (g(p, "id", 0) or 0))


_DRILL_JOB_UNSET = object()


def evaluate_drill_freshness(pipeline, now=None, max_age_days=DRILL_MAX_AGE_DAYS,
                             drill_job=_DRILL_JOB_UNSET):
    if not isinstance(pipeline, dict):
        return False, "missing (no scheduled drill pipeline found)"
    status = str(g(pipeline, "status", "") or "").strip().lower()
    if drill_job is _DRILL_JOB_UNSET:
        # Pipeline-only callers (offline fixtures): the pipeline status
        # is the only signal available, keep the original behaviour.
        if status != "success":
            return False, f"failed (status={status or 'unknown'})"
        ts = _drill_timestamp(pipeline)
    else:
        # The release-drill JOB is the real freshness signal: a schedule
        # pipeline stays "manual" while it carries an unplayed manual
        # job, however healthy the drill was, so pipeline status alone
        # must not decide. Only success/manual pipelines proceed to the
        # job check; any other status fails naming the status.
        if status not in ("success", "manual"):
            return False, f"failed (status={status or 'unknown'})"
        if not isinstance(drill_job, dict):
            return False, "missing release-drill job"
        job_status = str(g(drill_job, "status", "") or "").strip().lower()
        if job_status != "success":
            return False, f"release-drill job not successful (status={job_status or 'unknown'})"
        runner_id = g(g(drill_job, "runner", {}), "id")
        if runner_id != DRILL_RUNNER_ID:
            return False, f"release-drill did not use dedicated runner {DRILL_RUNNER_ID} (runner={runner_id})"
        ts = parse_datetime(g(drill_job, "finished_at")) or _drill_timestamp(pipeline)
    if ts is None:
        return False, "missing timestamp"
    if now is None:
        now = datetime.datetime.now(datetime.timezone.utc)
    if ts.tzinfo is None:
        ts = ts.replace(tzinfo=datetime.timezone.utc)
    age = now - ts
    if age < datetime.timedelta(0):
        return False, "invalid future drill timestamp"
    if age > datetime.timedelta(days=max_age_days):
        return False, f"stale ({age.days} days since last successful drill)"
    return True, f"fresh (last successful drill {age.days} days ago)"


def check_drill_freshness(token=None, pipelines=None, now=None,
                          max_age_days=DRILL_MAX_AGE_DAYS, timeout=30):
    if pipelines is not None:  # offline fixtures
        return evaluate_drill_freshness(latest_drill_pipeline(pipelines), now, max_age_days)
    if not token:
        return False, "GitLab PAT missing"
    data, err = gl_api(
        f"/projects/{GL_PROJECT}/pipelines?source=schedule&ref=master&per_page=1&order_by=id&sort=desc",
        token, timeout=timeout)
    if err:
        return False, "GitLab API error: " + str(err)
    latest = latest_drill_pipeline(parse_pipeline_list(data))
    if not latest or not g(latest, "id"):
        return False, "missing (no scheduled drill pipeline found)"
    pid = latest["id"]
    # The list endpoint omits finished_at. Inspect the pipeline and drill job,
    # so an unrelated scheduled pipeline cannot make the fallback appear healthy.
    detail, err = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}", token, timeout=timeout)
    if err:
        return False, "GitLab pipeline detail error: " + str(err)
    jobs, err = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}/jobs?per_page=100", token, timeout=timeout)
    if err:
        return False, "GitLab drill jobs error: " + str(err)
    drill = next((j for j in parse_jobs(jobs) if g(j, "name") == "release-drill"), None)
    # Freshness is decided by the drill job, not the pipeline status:
    # evaluate only once the job is in hand (see evaluate_drill_freshness).
    return evaluate_drill_freshness(detail, now, max_age_days, drill_job=drill)


def gh_api(path, method="GET", fields=None, timeout=30):
    args = ["gh", "api", path, "--method", method]
    if fields:
        for k, v in fields.items():
            args += ["-f", f"{k}={v}"]
    rc, out, err = run_subprocess(args, timeout=timeout)
    if rc != 0:
        return None, (err.strip() or out.strip() or f"gh api failed ({rc})")
    text = out.strip()
    if not text:
        return None, None
    try:
        return json.loads(text), None
    except json.JSONDecodeError:
        return None, "gh api: invalid JSON"


def gl_api(path, token, method="GET", body=None, timeout=30):
    url = GL_BASE + path
    data = None
    headers = {}
    if token:
        headers["PRIVATE-TOKEN"] = token
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json; charset=utf-8"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
    except urllib.error.HTTPError as exc:
        try:
            detail = exc.read().decode("utf-8", errors="replace")
        except Exception:
            detail = ""
        return None, f"HTTP {exc.code}: {detail.strip() or exc.reason}"
    except Exception as exc:
        return None, str(exc)
    if not raw:
        return None, None
    try:
        return json.loads(raw.decode("utf-8")), None
    except json.JSONDecodeError:
        return None, "invalid JSON"


def download_hash(url, headers=None, timeout=300):
    req = urllib.request.Request(url, headers=headers or {})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = resp.read()
    return hashlib.sha256(data).hexdigest(), len(data)


def extract_workflow_inputs(text):
    lines = text.splitlines()
    inputs = []
    i = 0
    n = len(lines)
    while i < n:
        if lines[i].strip() == "workflow_dispatch:":
            base_indent = len(lines[i]) - len(lines[i].lstrip())
            i += 1
            while i < n and (lines[i].strip() == "" or (len(lines[i]) - len(lines[i].lstrip())) > base_indent):
                if lines[i].strip().startswith("inputs:"):
                    inp_indent = len(lines[i]) - len(lines[i].lstrip())
                    i += 1
                    while i < n and (lines[i].strip() == "" or (len(lines[i]) - len(lines[i].lstrip())) > inp_indent):
                        stripped = lines[i].strip()
                        if stripped and not stripped.startswith("#") and ":" in stripped:
                            name = stripped.split(":", 1)[0].strip()
                            if name and name not in ("type", "description", "required", "default", "options"):
                                inputs.append(name)
                        i += 1
                    break
                i += 1
            break
        i += 1
    return inputs


def extract_timestamp_urls(root):
    urls = []
    try:
        msbuild_text = read_text(root / ".github" / "workflows" / "msbuild.yml")
    except Exception:
        msbuild_text = ""
    var_names = set()
    for line in msbuild_text.splitlines():
        if "TIMESTAMP_URL" in line and "${{ vars." in line:
            for m in re.finditer(r"\$\{\{\s*vars\.([A-Za-z0-9_]+)\s*\}\}", line):
                var_names.add(m.group(1))
    for name in sorted(var_names):
        rc, out, err = run_subprocess(["gh", "variable", "get", name], timeout=30)
        if rc == 0:
            val = out.strip()
            if val:
                urls.append(val)
    if not urls:
        try:
            common_text = read_text(root / "tools" / "signing" / "common.ps1")
            m = re.search(r"DefaultTimestampUrls\s*=\s*@\(([^)]*)\)", common_text, re.S)
            if m:
                for u in re.findall(r"'([^']+)'", m.group(1)):
                    urls.append(u)
        except Exception:
            pass
    seen = set()
    out_urls = []
    for u in urls:
        if u not in seen:
            seen.add(u)
            out_urls.append(u)
    if not out_urls:
        out_urls = ["http://timestamp.digicert.com", "http://timestamp.sectigo.com"]
    return out_urls


def check_url_reachable(url, timeout=10):
    try:
        req = urllib.request.Request(url, method="GET")
        urllib.request.urlopen(req, timeout=timeout)
        return True, None
    except urllib.error.HTTPError:
        return True, None
    except Exception as exc:
        return False, str(exc)


def gitlab_pat():
    if PAT_PATH.exists():
        try:
            return PAT_PATH.read_text(encoding="utf-8").strip()
        except Exception:
            return None
    return None


def gl_master_sha(token):
    data, err = gl_api("/projects/88681702/repository/branches/master", token, timeout=30)
    if err:
        return None, err
    commit = g(data, "commit", {})
    return g(commit, "id"), None


def gitlab_release_job_name(root, fallback=False):
    target = "release-fallback" if fallback else "release"
    try:
        text = read_text(root / ".gitlab-ci.yml")
    except Exception:
        return target
    for line in text.splitlines():
        if (not line.startswith(" ") and not line.startswith("\t")
                and line.strip().endswith(":")):
            name = line.strip().rstrip(":")
            if name == target:
                return target
    return target


def gh_repo():
    return "iamcino/EasyKey"


class Driver:
    def __init__(self, version, dry_run=False, gitlab_fallback=False, allow_stale_drill=False):
        self.version = version
        self.dry_run = dry_run
        self.gitlab_fallback = bool(gitlab_fallback)
        self.allow_stale_drill = allow_stale_drill
        self.state = load_state()
        self.state["version"] = version
        self.state["gitlab_fallback"] = self.gitlab_fallback
        self.state.setdefault("started_at", now_iso())
        self.state.setdefault("steps", [])
        for name in STEP_NAMES:
            ensure_step(self.state, name)
        save_state(self.state)
        self.pat = gitlab_pat()
        self.reverify = dict(REVERIFY)

    def _reclassify_journey_failure(self, journey):
        # Fail-closed reclassification of the recorded pre-fix 04:42 rig-trigger shape.
        error = journey.get("error") or ""
        # Parse the JSON verdict embedded in the error message.
        recorded = {}
        match = None
        import re as _re
        m = _re.search(r"\{.*\}\s*$", error, _re.S)
        if m:
            try:
                recorded = json.loads(m.group(0))
            except (ValueError, TypeError):
                recorded = {}
        if recorded.get("reason") != "old_pid_alive":
            return False
        if recorded.get("new_pid") is not None:
            return False
        recorded_sha = recorded.get("exe_sha256")
        if not isinstance(recorded_sha, str) or not recorded_sha:
            return False
        # FROM exe sha from journey_from_exe hash / pre-state.
        from_sha = None
        source_exe = self.state.get("journey_from_exe")
        if source_exe:
            try:
                from_sha = sha256_file(Path(source_exe)) if False else None
            except Exception:
                from_sha = None
        # Compute sha if possible.
        if from_sha is None and source_exe:
            try:
                from_sha = hashlib.sha256(Path(source_exe).read_bytes()).hexdigest()
            except (OSError, ValueError):
                from_sha = None
        # Fallback: pre-state capture event exe_sha256 in events.
        events_path = recorded.get("events_path")
        pre_state_sha = None
        events = None
        if events_path:
            try:
                events = [json.loads(line) for line in Path(events_path).read_text(encoding="utf-8").splitlines() if line.strip()]
            except (OSError, ValueError):
                events = None
        if events is not None:
            for ev in events:
                if ev.get("step") == "pre-state-capture" and ev.get("status") == "pass":
                    if isinstance(ev.get("exe_sha256"), str):
                        pre_state_sha = ev.get("exe_sha256")
                        break
        if from_sha is None:
            from_sha = pre_state_sha
        if from_sha is None or recorded_sha.lower() != from_sha.lower():
            return False
        if events is None:
            return False
        # Evidence checks.
        upgrade_trigger_present = any(ev.get("step") == "upgrade-trigger" and ev.get("status") == "pass" for ev in events)
        restart_detection_old_pid_alive = any(ev.get("step") == "restart-detection" and ev.get("status") in ("product-failure", "fail")
                                             and (ev.get("assertion", {}) or {}).get("actual") == "old_pid_alive"
                                             for ev in events)
        # Also accept assertion details reason old_pid_alive.
        if not restart_detection_old_pid_alive:
            restart_detection_old_pid_alive = any(ev.get("step") == "restart-detection"
                                                 and "old_pid_alive" in str(ev.get("assertion", {}))
                                                 for ev in events)
        old_pid = recorded.get("old_pid")
        updater_evidence = False
        for ev in events:
            if isinstance(ev.get("pid"), int) and old_pid is not None and ev.get("pid") != old_pid:
                updater_evidence = True
            assertion = ev.get("assertion") or {}
            details = assertion.get("details") if isinstance(assertion, dict) else None
            if isinstance(details, dict):
                if details.get("updater_observed") or details.get("updater_pid") or details.get("update_ui_observed"):
                    updater_evidence = True
                if details.get("new_pid") not in (None, False):
                    updater_evidence = True
            if ev.get("status") == "pass" and ("updater" in str(ev.get("step", "")).lower()
                                                or "update-ui" in str(ev.get("step", "")).lower()
                                                or "update_ui" in str(ev.get("step", "")).lower()):
                updater_evidence = True
            if isinstance(ev.get("updater_pid"), int):
                updater_evidence = True
            if ev.get("updater_observed") is True or ev.get("update_ui_observed") is True:
                updater_evidence = True
            if ev.get("new_pid") not in (None, False) and "new_pid" in ev:
                updater_evidence = True
        # menu-open verification pass recorded
        menu_verified = False
        for ev in events:
            step = str(ev.get("step", "")).lower()
            if "menu" in step and ev.get("status") == "pass":
                menu_verified = True
            assertion = ev.get("assertion") or {}
            if isinstance(assertion, dict):
                if assertion.get("menu_verified") is True or assertion.get("menu_open") is True:
                    menu_verified = True
                details = assertion.get("details") if isinstance(assertion.get("details"), dict) else None
                if isinstance(details, dict) and (details.get("menu_verified") is True or details.get("menu_open") is True):
                    menu_verified = True
            if ev.get("menu_verified") is True or ev.get("menu_open") is True:
                menu_verified = True
        if (not upgrade_trigger_present or not restart_detection_old_pid_alive
                or updater_evidence or menu_verified):
            return False
        # Clear journey to re-run.
        mark_step(self.state, "journey", "pending", data={}, error=None)
        # Preserve a reclassification marker? maybe store in data.
        j = find_step(self.state, "journey")
        if j is not None:
            j["data"] = {"reclassified": True, "reason": "old_pid_alive",
                         "events_path": events_path, "old_pid": recorded.get("old_pid"),
                         "recorded_sha": recorded_sha, "from_sha": from_sha}
        save_state(self.state)
        log(f"reclassified journey: reason=old_pid_alive old_pid={recorded.get('old_pid')} "
            f"events_path={events_path} recorded_sha={recorded_sha} from_sha={from_sha}")
        return True

    def run(self):
        journey = find_step(self.state, "journey")
        if (journey and journey.get("status") == "failed"
                and "product-failure:" in (journey.get("error") or "")):
            if self._reclassify_journey_failure(journey):
                log("reclassified recorded rig-trigger product-failure as resumable journey")
                journey = find_step(self.state, "journey")
            else:
                raise StepFailure("journey", "product-failure: saved failure is terminal; cannot resume into a pass")
        steps_to_run = ["preflight"] if self.dry_run else list(STEP_NAMES)
        for name in steps_to_run:
            st = find_step(self.state, name)
            if st and st.get("status") in ("done", "skipped-pending"):
                if st.get("status") == "skipped-pending":
                    log(f"[skip] {name} (skipped-pending)")
                    continue
                ok = False
                try:
                    ok = self.reverify.get(name, lambda d: True)(self)
                except Exception as exc:
                    log(f"[reverify] {name} failed: {exc}")
                    ok = False
                if ok:
                    log(f"[skip] {name} (re-verified)")
                    continue
                mark_step(self.state, name, "pending")
                save_state(self.state)
            mark_step(self.state, name, "running")
            save_state(self.state)
            log(f"[run] {name}")
            try:
                func = STEP_FUNCS[name]
                data = func(self)
                if isinstance(data, dict) and data.get("status") == "skipped-pending":
                    mark_step(self.state, name, "skipped-pending", data=data)
                elif name == "journey" and isinstance(data, dict) and str(data.get("journey", "")).startswith("skipped"):
                    mark_step(self.state, name, "skipped-pending", data=data)
                else:
                    mark_step(self.state, name, "done", data=data if isinstance(data, dict) else {})
                save_state(self.state)
                log(f"[done] {name}")
            except StepFailure as exc:
                mark_step(self.state, name, "failed", error=str(exc))
                save_state(self.state)
                log(f"[FAILED] {name}: {exc}")
                raise
            except Exception as exc:
                mark_step(self.state, name, "failed", error=str(exc))
                save_state(self.state)
                log(f"[FAILED] {name}: {exc}")
                raise
        if self.dry_run:
            log("")
            log("Planned step table:")
            log(f"{'step':22}{'status':16}")
            for name in STEP_NAMES:
                st = find_step(self.state, name)
                log(f"{name:22}{st.get('status', 'pending'):16}")
            log("")
            log("dry-run: preflight executed; no dispatch performed.")
            return
        bad = [s for s in self.state.get("steps", []) if s.get("status") not in ("done", "skipped-pending")]
        if bad:
            raise StepFailure("run", "not all steps done: " + ", ".join(s["name"] for s in bad))


# ---------- step implementations ----------

REQUIRED_ACTIONS = (
    "upgrade-trigger", "open-tray", "open-input-method",
    "select-vietnamese-telex", "uninstall",
)


def validate_manifest_actions(path):
    """Validate the recorded fields consumed by WindowsJourney.actions."""
    remedy = "record actions before release.py per tools/release/README.md (Recording actions before release)"
    try:
        manifest = json.loads(path.read_bytes().decode("utf-8"))
    except (OSError, ValueError) as exc:
        raise StepFailure("preflight", f"invalid actions manifest: {exc}; {remedy}") from exc
    actions = manifest.get("actions") if isinstance(manifest, dict) else None
    problems = []
    for key in REQUIRED_ACTIONS:
        steps = actions.get(key) if isinstance(actions, dict) else None
        if not isinstance(steps, list) or not steps:
            problems.append(f"{key}: required non-empty list of steps")
            continue
        for index, step in enumerate(steps):
            fields = []
            if not isinstance(step, dict):
                problems.append(f"{key}[{index}]: required step object")
                continue
            allowed_fields = {"window_class", "post_message", "wparam", "lparam",
                              "verify_menu", "menu", "tray_menu", "keys", "key",
                              "click", "button", "wait"}
            unknown = set(step) - allowed_fields
            if unknown:
                fields.append("allowed action fields only")
            meta = {"button", "wait"}
            if not any(k not in meta for k in step):
                fields.append("window_class, click, or another action field")
            if "window_class" in step and (not isinstance(step["window_class"], str)
                                            or not step["window_class"].strip()):
                fields.append("non-empty window_class")
            if "post_message" in step and (not isinstance(step["post_message"], str)
                                            or not step["post_message"].strip()):
                fields.append("non-empty post_message")
            if "click" in step:
                click = step["click"]
                if (not isinstance(click, list) or len(click) != 2
                        or any(type(value) not in (int, float) for value in click)):
                    fields.append("click [x,y]")
            if "button" in step and step["button"] not in ("left", "right"):
                fields.append("button left/right")
            if "wait" in step and (type(step["wait"]) not in (int, float)
                                    or not 0 <= step["wait"] < float("inf")):
                fields.append("non-negative finite wait")
            for field_name in ("keys", "key"):
                if field_name in step:
                    keys = step[field_name]
                    if isinstance(keys, str):
                        keys = [keys]
                    if not isinstance(keys, list) or not keys:
                        fields.append("non-empty keys list")
                    else:
                        for item in keys:
                            if isinstance(item, bool) or isinstance(item, int):
                                continue
                            if not isinstance(item, str) or not item.strip():
                                fields.append("valid key name")
                                break
                            parts = item.split()
                            if len(parts) == 2 and parts[1].isdigit():
                                base = parts[0]
                            else:
                                base = item
                            if base.lower().strip() not in VK_MAP:
                                fields.append("valid key name")
                                break
            if fields:
                problems.append(f"{key}[{index}]: required " + ", ".join(fields))
    if problems:
        raise StepFailure("preflight", "; ".join(problems) + "; " + remedy)


def step_preflight(driver):
    ok, warning = check_drill_freshness(driver.pat)
    log(f"drill freshness: {'OK' if ok else 'WARN'} - {warning}")
    if not ok and not getattr(driver, "allow_stale_drill", False):
        raise StepFailure("preflight", "drill freshness: " + warning)
    rc, out, err = run_subprocess([sys.executable, str(ROOT / "tools" / "check-version-consistency.py")], timeout=120)
    log(out.strip())
    if rc != 0:
        raise StepFailure("preflight", "version consistency failed: " + (err.strip() or out.strip()))
    rc, out, err = run_subprocess([sys.executable, str(RELEASE_DIR / "verify_notes.py"), driver.version], timeout=120)
    log(out.strip())
    if rc != 0:
        raise StepFailure("preflight", "notes gate failed: " + (err.strip() or out.strip()))
    validate_manifest_actions(RELEASE_DIR / "templates" / "light" / "manifest.json")
    run_subprocess(["git", "fetch", "origin"], timeout=120)
    run_subprocess(["git", "fetch", "gitlab"], timeout=120)
    rc, local_out, _ = run_subprocess(["git", "rev-parse", "master"], timeout=30)
    local_sha = local_out.strip() if rc == 0 else None
    rc, origin_out, _ = run_subprocess(["git", "rev-parse", "origin/master"], timeout=30)
    origin_sha = origin_out.strip() if rc == 0 else None
    if driver.pat is None:
        raise StepFailure("preflight", "GitLab PAT missing at " + str(PAT_PATH))
    gl_sha, gl_err = gl_master_sha(driver.pat)
    if gl_err:
        raise StepFailure("preflight", "GitLab master SHA fetch failed: " + gl_err)
    if not (local_sha and origin_sha and gl_sha):
        raise StepFailure("preflight", "could not resolve master SHAs")
    if not (local_sha == origin_sha == gl_sha):
        raise StepFailure("preflight", f"master SHA mismatch: local={local_sha} origin={origin_sha} gitlab={gl_sha}")
    urls = extract_timestamp_urls(ROOT)
    for url in urls:
        ok, terr = check_url_reachable(url)
        log(f"timestamp {url}: {'OK' if ok else 'FAIL'}")
        if not ok:
            raise StepFailure("preflight", f"timestamp service unreachable: {url}: {terr}")
    if not PAT_PATH.exists():
        raise StepFailure("preflight", "GitLab PAT file missing: " + str(PAT_PATH))
    rc, out, err = run_subprocess(["git", "status", "--porcelain"], timeout=30)
    dirty = []
    for line in out.splitlines():
        if not line.strip():
            continue
        if ".release-state.json" in line:
            continue
        dirty.append(line)
    if dirty:
        raise StepFailure("preflight", "working tree not clean: " + "; ".join(dirty))
    return {"master_sha": local_sha, "timestamp_urls": urls}


def step_dispatch_github(driver):
    text = read_text(ROOT / ".github" / "workflows" / "msbuild.yml")
    inputs = extract_workflow_inputs(text)
    args = ["gh", "workflow", "run", "msbuild.yml", "--ref", "master"]
    if "release" in inputs:
        args += ["-f", "release=true"]
    rc, out, err = run_subprocess(args, timeout=120)
    if rc != 0:
        raise StepFailure("dispatch-github", (err.strip() or out.strip()))
    dispatch_time = datetime.datetime.now(datetime.timezone.utc)
    run_id = None
    deadline = time.time() + 300
    while time.time() < deadline:
        rc, out, err = run_subprocess(
            ["gh", "run", "list", "--workflow", "msbuild.yml", "--branch", "master",
             "--json", "databaseId,createdAt,status", "--limit", "10"], timeout=60)
        if rc == 0:
            try:
                runs = json.loads(out)
            except json.JSONDecodeError:
                runs = []
            for r in parse_runs(runs):
                created = parse_datetime(g(r, "createdAt"))
                if created is not None and created >= dispatch_time - datetime.timedelta(seconds=10):
                    run_id = g(r, "databaseId")
                    break
            if run_id is not None:
                break
        time.sleep(5)
    if run_id is None:
        raise StepFailure("dispatch-github", "could not resolve dispatched run id")
    return {"github_run_id": run_id}


def approve_environment_cmd(run_id):
    return [
        "gh", "api", "-X", "POST",
        f"repos/{gh_repo()}/actions/runs/{run_id}/pending_deployments",
        "-F", f"environment_ids[]={ENV_ID}",
        "-f", "state=approved",
        "-f", "comment=P4 driver approval",
    ]


def check_completed_run_approval(info):
    """Return True if a gh run JSON dict is completed with conclusion 'success'.

    Returns False if the run is not yet completed. Raises StepFailure naming
    the conclusion when completed with any non-success conclusion (fail closed).
    """
    if not isinstance(info, dict) or g(info, "status") != "completed":
        return False
    conclusion = g(info, "conclusion")
    if conclusion == "success":
        return True
    label = conclusion if isinstance(conclusion, str) and conclusion else (repr(conclusion) if conclusion is not None else "none")
    raise StepFailure("approve-environment", f"GitHub run completed with conclusion {label}")


def step_approve_environment(driver):
    st = find_step(driver.state, "dispatch-github")
    run_id = g(g(st, "data", {}), "github_run_id")
    if run_id is None:
        raise StepFailure("approve-environment", "missing github_run_id")
    deadline = time.time() + 15 * 60
    approved = False
    while time.time() < deadline:
        rc, out, err = run_subprocess(
            ["gh", "api", f"repos/{gh_repo()}/actions/runs/{run_id}/pending_deployments"], timeout=30)
        payload = None
        if rc == 0:
            try:
                payload = json.loads(out)
            except json.JSONDecodeError:
                payload = None
        deploys, perr = parse_pending_deployments(payload)
        target = None
        if perr:
            log(f"approve-environment: {perr}")
        else:
            for d in deploys:
                env_obj = g(d, "environment", {})
                if g(env_obj, "id") == ENV_ID or g(d, "id") == ENV_ID:
                    target = d
                    break
        if target is not None:
            rc, out, err = run_subprocess(approve_environment_cmd(run_id), timeout=60)
            if rc != 0:
                raise StepFailure("approve-environment", (err.strip() or out.strip()))
            approved = True
            break
        rc, out, err = run_subprocess(
            ["gh", "run", "view", str(run_id), "--json", "status,conclusion"], timeout=30)
        if rc == 0:
            try:
                info = json.loads(out)
            except json.JSONDecodeError:
                info = None
            if check_completed_run_approval(info):
                approved = True
                break
        log("approve-environment: waiting for pending deployment")
        time.sleep(10)
    if not approved:
        raise StepFailure("approve-environment", "timeout waiting for/approving environment")
    return {"environment_id": ENV_ID, "approved": True}


def step_wait_github(driver):
    st = find_step(driver.state, "dispatch-github")
    run_id = g(g(st, "data", {}), "github_run_id")
    if run_id is None:
        raise StepFailure("wait-github", "missing github_run_id")
    deadline = time.time() + 60 * 60
    while time.time() < deadline:
        rc, out, err = run_subprocess(
            ["gh", "run", "view", str(run_id), "--json", "status,conclusion,jobs"], timeout=60)
        if rc != 0:
            raise StepFailure("wait-github", (err.strip() or out.strip()))
        try:
            info = json.loads(out)
        except json.JSONDecodeError:
            raise StepFailure("wait-github", "invalid gh run view JSON")
        status = g(info, "status")
        log(f"wait-github: run {run_id} status={status}")
        if status == "completed":
            conclusion = g(info, "conclusion")
            if conclusion != "success":
                failing = []
                for j in g(info, "jobs", []) or []:
                    c = g(j, "conclusion")
                    if c not in ("success", "skipped", None):
                        failing.append(g(j, "name", "unknown"))
                raise StepFailure("wait-github", "GitHub run failed: " + ", ".join(failing))
            break
        time.sleep(20)
    rc, out, err = run_subprocess(["gh", "api", f"repos/{gh_repo()}/releases/tags/{driver.version}"], timeout=60)
    if rc != 0:
        raise StepFailure("wait-github", "release not published: " + (err.strip() or out.strip()))
    try:
        rel = json.loads(out)
    except json.JSONDecodeError:
        raise StepFailure("wait-github", "invalid release JSON")
    exe_asset = None
    for a in g(rel, "assets", []) or []:
        name = str(g(a, "name", ""))
        if name.lower().endswith(".exe"):
            exe_asset = a
            break
    if exe_asset is None:
        raise StepFailure("wait-github", "exe asset not found in GitHub release")
    url = g(exe_asset, "browser_download_url")
    if not url:
        raise StepFailure("wait-github", "exe asset has no download url")
    sha, size = download_hash(url, timeout=300)
    return {"github_run_id": run_id, "github_release_published": True,
            "github_exe_sha256": sha, "github_exe_size": size}


def _find_job_in_pipeline(pat, pid, job_name):
    jdata, jerr = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}/jobs", pat, timeout=30)
    if jerr:
        return None, jerr
    for j in parse_jobs(jdata):
        if g(j, "name") == job_name:
            return j, None
    return None, None


def _trigger_fallback_pipeline(pat, sha, job_name):
    trig, terr = gl_api(
        f"/projects/{GL_PROJECT}/pipeline",
        pat,
        method="POST",
        body={"ref": "master", "variables": [{"key": "EASYKEY_RELEASE_FALLBACK", "value": "1"}]},
        timeout=60,
    )
    if terr:
        raise StepFailure("play-gitlab", "trigger fallback pipeline failed: " + terr)
    pid = g(trig, "id")
    if pid is None:
        raise StepFailure("play-gitlab", "triggered fallback pipeline missing id")
    trig_sha = g(trig, "sha")
    if trig_sha and trig_sha != sha:
        raise StepFailure("play-gitlab", f"triggered fallback pipeline sha {trig_sha} != master {sha}")
    deadline = time.time() + 60
    while time.time() < deadline:
        job, jerr = _find_job_in_pipeline(pat, pid, job_name)
        if jerr:
            raise StepFailure("play-gitlab", "jobs list failed: " + jerr)
        if job is not None:
            return pid, job
        time.sleep(5)
    raise StepFailure("play-gitlab", f"release job '{job_name}' not found in triggered pipeline {pid}")


def step_play_gitlab(driver):
    if not driver.gitlab_fallback:
        gh_st = find_step(driver.state, "wait-github")
        gh_data = g(gh_st, "data", {}) if gh_st else {}
        if not gh_st or gh_st.get("status") != "done" or not g(gh_data, "github_exe_sha256"):
            raise StepFailure("play-gitlab", "GitHub release must complete and verify before playing GitLab mirror job")
    st = find_step(driver.state, "preflight")
    sha = g(g(st, "data", {}), "master_sha")
    if not sha:
        rc, out, _ = run_subprocess(["git", "rev-parse", "master"], timeout=30)
        sha = out.strip() if rc == 0 else None
    if not sha:
        raise StepFailure("play-gitlab", "missing master sha")
    if driver.pat is None:
        raise StepFailure("play-gitlab", "GitLab PAT missing")
    data, err = gl_api(f"/projects/{GL_PROJECT}/pipelines?ref=master&sha={sha}", driver.pat, timeout=30)
    if err:
        raise StepFailure("play-gitlab", "pipeline list failed: " + err)
    pipelines = sorted(parse_pipeline_list(data), key=lambda p: g(p, "id", 0), reverse=True)
    if not pipelines:
        raise StepFailure("play-gitlab", "no master pipeline found for " + sha)
    job_name = gitlab_release_job_name(ROOT, fallback=driver.gitlab_fallback)
    pid = None
    job = None
    for p in pipelines:
        cand_pid = g(p, "id")
        if cand_pid is None:
            continue
        cand_job, jerr = _find_job_in_pipeline(driver.pat, cand_pid, job_name)
        if jerr:
            raise StepFailure("play-gitlab", "jobs list failed: " + jerr)
        if cand_job is not None:
            pid = cand_pid
            job = cand_job
            break
    if job is None and driver.gitlab_fallback:
        pid, job = _trigger_fallback_pipeline(driver.pat, sha, job_name)
    if pid is None or job is None:
        raise StepFailure("play-gitlab", f"release job '{job_name}' not found")
    jid = g(job, "id")
    jstatus = g(job, "status")
    if jstatus == "manual" or (not driver.gitlab_fallback and jstatus in ("created", "pending")):
        _, perr = gl_api(f"/projects/{GL_PROJECT}/jobs/{jid}/play", driver.pat, method="POST", timeout=60)
        if perr:
            raise StepFailure("play-gitlab", "play job failed: " + perr)
    return {"gitlab_pipeline_id": pid, "gitlab_release_job_id": jid,
            "gitlab_release_job_name": job_name, "gitlab_fallback": driver.gitlab_fallback}


VT_CREATED_TIMEOUT_S = 120
PIPELINE_CLOSE_TIMEOUT_S = 120


def _wait_gitlab_vt_job(driver, scan_job):
    if scan_job is None:
        return "not found"
    sid = g(scan_job, "id")
    vt_played = False
    created_deadline = None
    deadline2 = time.time() + 60 * 60
    scan_outcome = "not found"
    while time.time() < deadline2:
        sdata, serr = gl_api(f"/projects/{GL_PROJECT}/jobs/{sid}", driver.pat, timeout=30)
        if serr:
            break
        sstatus = g(sdata, "status")
        log(f"wait-gitlab: virustotal scan job={sstatus}")
        if sstatus in ("success", "failed", "canceled", "skipped"):
            scan_outcome = sstatus
            break
        if sstatus == "manual" and not vt_played:
            vt_played = True
            _, play_err = gl_api(f"/projects/{GL_PROJECT}/jobs/{sid}/play", driver.pat, method="POST", timeout=60)
            if play_err:
                log(f"wait-gitlab: virustotal play failed: {play_err}")
        elif sstatus == "created":
            if created_deadline is None:
                created_deadline = min(deadline2, time.time() + VT_CREATED_TIMEOUT_S)
            if time.time() >= created_deadline:
                scan_outcome = "created"
                break
        else:
            created_deadline = None
        time.sleep(20)
    if scan_outcome == "not found":
        scan_outcome = g(scan_job, "status", "unknown")
    return scan_outcome


def _gitlab_canceled_pipeline_acceptable(driver, pid):
    """Return True iff pipeline is canceled solely due to release-fallback while release succeeded."""
    jlist, jerr = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}/jobs", driver.pat, timeout=30)
    if jerr:
        return False
    jobs = parse_jobs(jlist)
    if not jobs:
        return False
    release_success = False
    saw_canceled_fallback = False
    for job in jobs:
        name = str(g(job, "name", ""))
        status = g(job, "status", "")
        if name == "release":
            if status != "success":
                return False
            release_success = True
        if status == "canceled":
            if name != "release-fallback":
                return False
            saw_canceled_fallback = True
        elif status not in ("success", "skipped"):
            return False
    return release_success and saw_canceled_fallback


def _wait_gitlab_pipeline_close(driver, pid):
    deadline = time.time() + PIPELINE_CLOSE_TIMEOUT_S
    pstatus = "unknown"
    while True:
        pdata, perr = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}", driver.pat, timeout=30)
        if perr:
            raise StepFailure("wait-gitlab", perr)
        pstatus = g(pdata, "status", "unknown")
        log(f"wait-gitlab: pipeline close-state={pstatus}")
        if pstatus in ("success", "skipped"):
            return pstatus
        if pstatus == "canceled":
            if _gitlab_canceled_pipeline_acceptable(driver, pid):
                return pstatus
            raise StepFailure("wait-gitlab", f"GitLab pipeline close-state={pstatus}; expected success/skipped")
        if pstatus not in ("created", "waiting_for_resource", "preparing", "pending", "running"):
            raise StepFailure("wait-gitlab", f"GitLab pipeline close-state={pstatus}; expected success/skipped")
        if time.time() >= deadline:
            raise StepFailure("wait-gitlab", f"GitLab pipeline close-state={pstatus} timed out; expected success/skipped")
        time.sleep(5)


def step_wait_gitlab(driver):
    pst = find_step(driver.state, "play-gitlab")
    pid = g(g(pst, "data", {}), "gitlab_pipeline_id")
    jid = g(g(pst, "data", {}), "gitlab_release_job_id")
    if pid is None or jid is None:
        raise StepFailure("wait-gitlab", "missing pipeline/job id")
    if driver.pat is None:
        raise StepFailure("wait-gitlab", "GitLab PAT missing")
    deadline = time.time() + 60 * 60
    while time.time() < deadline:
        pdata, perr = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}", driver.pat, timeout=30)
        jdata, jerr = gl_api(f"/projects/{GL_PROJECT}/jobs/{jid}", driver.pat, timeout=30)
        if perr or jerr:
            raise StepFailure("wait-gitlab", perr or jerr)
        pstatus = g(pdata, "status")
        jstatus = g(jdata, "status")
        log(f"wait-gitlab: pipeline={pstatus} release_job={jstatus}")
        if jstatus in ("failed", "canceled"):
            raise StepFailure("wait-gitlab", "GitLab release job " + jstatus)
        if pstatus == "failed":
            raise StepFailure("wait-gitlab", "GitLab pipeline " + pstatus)
        if pstatus == "canceled":
            if jstatus == "success" and _gitlab_canceled_pipeline_acceptable(driver, pid):
                break
            raise StepFailure("wait-gitlab", "GitLab pipeline " + pstatus)
        if jstatus == "success":
            break
        time.sleep(20)
    jlist, _ = gl_api(f"/projects/{GL_PROJECT}/pipelines/{pid}/jobs", driver.pat, timeout=30)
    scan_job = None
    for j in parse_jobs(jlist):
        name = str(g(j, "name", "")).lower()
        if "virustotal" in name or "virus" in name:
            scan_job = j
            break
    scan_outcome = _wait_gitlab_vt_job(driver, scan_job)
    pipeline_status = _wait_gitlab_pipeline_close(driver, pid)
    rdata, rerr = gl_api(f"/projects/{GL_PROJECT}/releases/{driver.version}", driver.pat, timeout=30)
    if rerr:
        raise StepFailure("wait-gitlab", "GitLab release fetch failed: " + rerr)
    asset_url = None
    vt_asset_present = False
    vt_asset_name = f"virustotal-{driver.version}.json".lower()
    assets = g(rdata, "assets", {})
    links = g(assets, "links", []) if isinstance(assets, dict) else []
    for link in links:
        lname = str(g(link, "name", "")).lower()
        if lname.endswith(".exe") and not asset_url:
            asset_url = g(link, "url") or g(link, "direct_asset_url")
        if lname == vt_asset_name:
            vt_asset_present = True
    if scan_outcome == "success" and vt_asset_present:
        vt_outcome = "success"
    else:
        asset_note = "asset present" if vt_asset_present else "asset missing"
        vt_outcome = f"{scan_outcome}; {asset_note}"
    if not asset_url:
        asset_url = f"https://gitlab.com/api/v4/projects/{GL_PROJECT}/releases/{driver.version}/downloads/EasyKey.exe"
    if asset_url.startswith("/"):
        asset_url = "https://gitlab.com" + asset_url
    sha, size = download_hash(asset_url, headers={"PRIVATE-TOKEN": driver.pat}, timeout=300)
    return {"gitlab_pipeline_id": pid, "gitlab_release_job_id": jid,
            "gitlab_pipeline_status": pipeline_status,
            "gitlab_exe_sha256": sha, "gitlab_exe_size": size,
            "gitlab_vt_scan_outcome": vt_outcome}


def step_verify(driver):
    rc, out, err = run_subprocess(["gh", "api", f"repos/{gh_repo()}/releases/tags/{driver.version}"], timeout=60)
    if rc != 0:
        raise StepFailure("verify", "GitHub release fetch failed: " + (err.strip() or out.strip()))
    try:
        gh_rel = json.loads(out)
    except json.JSONDecodeError:
        raise StepFailure("verify", "invalid GitHub release JSON")
    gh_notes_body = g(gh_rel, "body", "") or ""
    gh_ver = None
    gh_vjson_url = None
    for a in g(gh_rel, "assets", []) or []:
        if str(g(a, "name", "")).lower() == "version.json":
            gh_vjson_url = g(a, "browser_download_url")
            break
    if gh_vjson_url:
        try:
            req = urllib.request.Request(gh_vjson_url)
            with urllib.request.urlopen(req, timeout=60) as resp:
                vdata = json.loads(resp.read().decode("utf-8"))
            gh_ver = g(g(vdata, "latestWinVersion", {}), "versionName")
        except Exception:
            gh_ver = None
    if driver.pat is None:
        raise StepFailure("verify", "GitLab PAT missing")
    gl_rel, gl_err = gl_api(f"/projects/{GL_PROJECT}/releases/{driver.version}", driver.pat, timeout=60)
    if gl_err:
        raise StepFailure("verify", "GitLab release fetch failed: " + gl_err)
    gl_notes_body = g(gl_rel, "description", "") or ""
    gl_ver = None
    gl_vjson_url = None
    assets = g(gl_rel, "assets", {})
    links = g(assets, "links", []) if isinstance(assets, dict) else []
    for link in links:
        if str(g(link, "name", "")).lower() == "version.json":
            gl_vjson_url = g(link, "url") or g(link, "direct_asset_url")
            break
    if gl_vjson_url:
        if gl_vjson_url.startswith("/"):
            gl_vjson_url = "https://gitlab.com" + gl_vjson_url
        try:
            req = urllib.request.Request(gl_vjson_url, headers={"PRIVATE-TOKEN": driver.pat})
            with urllib.request.urlopen(req, timeout=60) as resp:
                vdata = json.loads(resp.read().decode("utf-8"))
            gl_ver = g(g(vdata, "latestWinVersion", {}), "versionName")
        except Exception:
            gl_ver = None
    if gh_ver != driver.version:
        raise StepFailure("verify", f"GitHub version.json mismatch: {gh_ver} != {driver.version}")
    if gl_ver != driver.version:
        raise StepFailure("verify", f"GitLab version.json mismatch: {gl_ver} != {driver.version}")
    gh_vt = None
    for line in gh_notes_body.splitlines():
        if "virustotal" in line.lower():
            gh_vt = line.strip()
            break
    pst = find_step(driver.state, "wait-gitlab")
    gl_vt = g(g(pst, "data", {}), "gitlab_vt_scan_outcome")
    def replay(published_text):
        tmp = RELEASE_DIR / ".tmp-published.md"
        tmp.write_bytes(published_text.encode("utf-8"))
        rc, out, err = run_subprocess(
            [sys.executable, str(RELEASE_DIR / "verify_notes.py"), driver.version, "--published", str(tmp)],
            timeout=120, cwd=ROOT)
        return rc == 0, (out.strip() or err.strip())
    gh_ok, gh_msg = replay(gh_notes_body)
    gl_ok, gl_msg = replay(gl_notes_body)
    if not gh_ok:
        raise StepFailure("verify", "GitHub notes replay failed: " + gh_msg)
    if not gl_ok:
        raise StepFailure("verify", "GitLab notes replay failed: " + gl_msg)
    gh_st = find_step(driver.state, "wait-github")
    gh_sha = g(g(gh_st, "data", {}), "github_exe_sha256")
    gl_sha = g(g(pst, "data", {}), "gitlab_exe_sha256")
    if not gh_sha or not gl_sha:
        raise StepFailure("verify", "missing exe sha256 from wait-github or wait-gitlab")
    sha_match = (gh_sha.lower() == gl_sha.lower())
    if not driver.gitlab_fallback and not sha_match:
        raise StepFailure("verify", f"exe sha256 mismatch: github={gh_sha} gitlab={gl_sha}")
    return {"verify_version_json_github": gh_ver, "verify_version_json_gitlab": gl_ver,
            "github_vt": gh_vt, "gitlab_vt": gl_vt,
            "notes_replay_github": gh_msg, "notes_replay_gitlab": gl_msg,
            "exe_sha256_match": sha_match,
            "github_exe_sha256": gh_sha, "gitlab_exe_sha256": gl_sha}


def step_journey(driver):
    journey_path = RELEASE_DIR / "journey.py"
    published = g(find_step(driver.state, "wait-github"), "data", {}) or {}
    expected = published.get("github_exe_sha256")
    if not expected:
        raise StepFailure("journey", "missing verified GitHub exe SHA-256")
    verdict_path = RELEASE_DIR / ".journey-verdict.json"
    # A failed invocation must never consume a previous successful verdict.
    if verdict_path.exists():
        verdict_path.unlink()
    source_version = driver.state.get("journey_from_version", "1.2.6")
    args = [sys.executable, str(journey_path), "--from-version", source_version,
            "--to-version", driver.version, "--expected-sha256", expected,
            "--json-out", str(verdict_path)]
    source_exe = driver.state.get("journey_from_exe")
    if source_exe:
        args += ["--from-exe", source_exe]
    rc, out, err = run_subprocess(args, timeout=600, cwd=ROOT)
    if rc == 2:
        raise StepFailure("journey", "rig-failure: fix rig and resume; " + (err.strip() or out.strip()))
    if rc != 0:
        raise StepFailure("journey", "product-failure: halt before report; " + (err.strip() or out.strip()))
    try:
        verdict = json.loads(verdict_path.read_bytes().decode("utf-8"))
    except (OSError, ValueError) as exc:
        raise StepFailure("journey", "invalid or missing journey verdict") from exc
    if (verdict.get("verdict") != "pass" or verdict.get("exit_code") != 0
            or not verdict.get("new_pid") or verdict.get("new_pid") == verdict.get("old_pid")
            or verdict.get("exe_sha256", "").lower() != expected.lower()
            or not verdict.get("events_path")):
        raise StepFailure("journey", "product-failure: invalid journey pass evidence")
    return {"status": "done", "journey": "done", **verdict}


def step_report(driver):
    lines = []
    lines.append(f"# Release report {driver.version}")
    lines.append("")
    lines.append("## Step table")
    lines.append("")
    lines.append("| step | status |")
    lines.append("|------|--------|")
    for s in driver.state.get("steps", []):
        lines.append(f"| {s['name']} | {s.get('status')} |")
    lines.append("")
    gh_run = gl_pid = gl_jid = gh_sha = gl_sha = gh_size = gl_size = None
    for s in driver.state.get("steps", []):
        d = s.get("data", {}) or {}
        if s["name"] == "dispatch-github":
            gh_run = d.get("github_run_id")
        if s["name"] == "play-gitlab":
            gl_pid = d.get("gitlab_pipeline_id")
            gl_jid = d.get("gitlab_release_job_id")
        if s["name"] == "wait-github":
            gh_sha = d.get("github_exe_sha256")
            gh_size = d.get("github_exe_size")
        if s["name"] == "wait-gitlab":
            gl_sha = d.get("gitlab_exe_sha256")
            gl_size = d.get("gitlab_exe_size")
    lines.append("## Identifiers")
    lines.append(f"- GitHub run id: {gh_run}")
    lines.append(f"- GitLab pipeline id: {gl_pid}")
    lines.append(f"- GitLab release job id: {gl_jid}")
    lines.append(f"- GitHub exe sha256: {gh_sha} ({gh_size} bytes)")
    lines.append(f"- GitLab exe sha256: {gl_sha} ({gl_size} bytes)")
    lines.append(f"- Exe sha256 match: {bool(gh_sha and gl_sha and gh_sha.lower() == gl_sha.lower())}")
    lines.append("")
    vst = find_step(driver.state, "verify")
    vd = g(vst, "data", {}) if vst else {}
    lines.append("## VirusTotal")
    lines.append(f"- GitHub: {vd.get('github_vt')}")
    lines.append(f"- GitLab scan: {vd.get('gitlab_vt')}")
    lines.append("")
    lines.append("## Notes replay")
    lines.append(f"- GitHub: {vd.get('notes_replay_github')}")
    lines.append(f"- GitLab: {vd.get('notes_replay_gitlab')}")
    lines.append("")
    content = "\n".join(lines)
    report_path = RELEASE_DIR / f".release-report-{driver.version}.md"
    report_path.write_text(content, encoding="utf-8")
    log(content)
    return {"report": str(report_path)}


STEP_FUNCS = {
    "preflight": step_preflight,
    "dispatch-github": step_dispatch_github,
    "approve-environment": step_approve_environment,
    "wait-github": step_wait_github,
    "play-gitlab": step_play_gitlab,
    "wait-gitlab": step_wait_gitlab,
    "verify": step_verify,
    "journey": step_journey,
    "report": step_report,
}


def reverify_preflight(driver):
    try:
        data = step_preflight(driver)
        mark_step(driver.state, "preflight", "done", data=data if isinstance(data, dict) else {})
        save_state(driver.state)
        return True
    except Exception:
        return False


UNUSABLE_DISPATCH_CONCLUSIONS = frozenset({
    "cancelled", "failure", "timed_out", "action_required", "startup_failure",
})


def dispatch_run_usable(info, master_sha):
    """Return True iff a fetched gh run JSON dict is usable for current master_sha."""
    if not isinstance(info, dict) or not master_sha:
        return False
    head_sha = g(info, "headSha")
    if not isinstance(head_sha, str) or head_sha != master_sha:
        return False
    conclusion = g(info, "conclusion")
    if conclusion is None:
        conclusion = ""
    if not isinstance(conclusion, str):
        return False
    if conclusion in UNUSABLE_DISPATCH_CONCLUSIONS:
        return False
    return True


def _resolve_master_sha(driver):
    pre = find_step(driver.state, "preflight")
    sha = g(g(pre, "data", {}), "master_sha")
    if sha:
        return sha
    rc, out, _ = run_subprocess(["git", "rev-parse", "master"], timeout=30)
    return out.strip() if rc == 0 and out.strip() else None


def _find_release_exe_asset(rel):
    for a in g(rel, "assets", []) or []:
        name = str(g(a, "name", ""))
        if name.lower().endswith(".exe"):
            return a
    return None


def _published_release_matches(driver):
    """Return True iff the GitHub release for driver.version exists and matches saved exe sha256 when present."""
    version = getattr(driver, "version", None)
    if not version:
        return False
    rc, out, _ = run_subprocess(
        ["gh", "api", f"repos/{gh_repo()}/releases/tags/{version}"],
        timeout=30,
    )
    if rc != 0:
        return False
    try:
        rel = json.loads(out)
    except json.JSONDecodeError:
        return False
    if not isinstance(rel, dict):
        return False
    tag_name = g(rel, "tag_name")
    if tag_name is not None and tag_name != version:
        return False
    wait_st = find_step(driver.state, "wait-github")
    expected_sha = g(g(wait_st, "data", {}), "github_exe_sha256")
    if expected_sha:
        exe_asset = _find_release_exe_asset(rel)
        if exe_asset is None:
            return False
        url = g(exe_asset, "browser_download_url")
        if not url:
            return False
        try:
            sha, _ = download_hash(url, timeout=300)
        except Exception:
            return False
        if sha != expected_sha:
            return False
    return True


def _fetch_gh_run_info(run_id):
    """Fetch status, conclusion, and headSha for a GitHub Actions run, or None on error."""
    rc, out, _ = run_subprocess(
        ["gh", "run", "view", str(run_id), "--json", "status,conclusion,headSha"],
        timeout=30,
    )
    if rc != 0:
        return None
    try:
        info = json.loads(out)
    except json.JSONDecodeError:
        return None
    return info if isinstance(info, dict) else None


def _is_completed_success(info):
    return (isinstance(info, dict)
            and g(info, "status") == "completed"
            and g(info, "conclusion") == "success")


def reverify_dispatch(driver):
    st = find_step(driver.state, "dispatch-github")
    run_id = g(g(st, "data", {}), "github_run_id")
    if run_id is None:
        return False
    master_sha = _resolve_master_sha(driver)
    if not master_sha:
        return False
    info = _fetch_gh_run_info(run_id)
    if info is not None:
        if dispatch_run_usable(info, master_sha):
            return True
        if _is_completed_success(info) and _published_release_matches(driver):
            return True
    wait_st = find_step(driver.state, "wait-github")
    candidate_id = g(g(wait_st, "data", {}), "github_run_id")
    if candidate_id is None or str(candidate_id) == str(run_id):
        return False
    cand_info = _fetch_gh_run_info(candidate_id)
    if not _is_completed_success(cand_info):
        return False
    if not _published_release_matches(driver):
        return False
    st.setdefault("data", {})["github_run_id"] = candidate_id
    log(f"dispatch-github: rewrote github_run_id {run_id} -> {candidate_id} from wait-github published run")
    save_state(driver.state)
    return True


def reverify_approve(driver):
    st = find_step(driver.state, "dispatch-github")
    run_id = g(g(st, "data", {}), "github_run_id")
    if run_id is None:
        return False
    pending, err = gh_api(f"repos/{gh_repo()}/actions/runs/{run_id}/pending_deployments")
    deployments, parse_err = parse_pending_deployments(pending)
    if err or parse_err:
        return False
    if any(g(g(d, "environment", {}), "id") == ENV_ID or g(d, "id") == ENV_ID
           for d in deployments):
        return False
    reviews, err = gh_api(f"repos/{gh_repo()}/actions/runs/{run_id}/approvals")
    if not err and isinstance(reviews, list) and any(
            g(review, "state") == "approved" and
            any(g(env, "id") == ENV_ID for env in g(review, "environments", []) or [])
            for review in reviews):
        return True
    rc, out, _ = run_subprocess(
        ["gh", "run", "view", str(run_id), "--json", "status,conclusion"],
        timeout=30,
    )
    if rc != 0:
        return False
    try:
        info = json.loads(out)
    except json.JSONDecodeError:
        return False
    return (isinstance(info, dict)
            and g(info, "status") == "completed"
            and g(info, "conclusion") == "success")


def reverify_wait_github(driver):
    st = find_step(driver.state, "wait-github")
    d = g(st, "data", {})
    if not d.get("github_exe_sha256"):
        return False
    rc, out, err = run_subprocess(["gh", "api", f"repos/{gh_repo()}/releases/tags/{driver.version}"], timeout=30)
    return rc == 0


def reverify_play_gitlab(driver):
    st = find_step(driver.state, "play-gitlab")
    d = g(st, "data", {})
    if not d.get("gitlab_pipeline_id"):
        return False
    if driver.pat is None:
        return False
    _, err = gl_api(f"/projects/{GL_PROJECT}/pipelines/{d['gitlab_pipeline_id']}", driver.pat, timeout=30)
    return err is None


def reverify_wait_gitlab(driver):
    st = find_step(driver.state, "wait-gitlab")
    d = g(st, "data", {})
    if not d.get("gitlab_exe_sha256"):
        return False
    if driver.pat is None:
        return False
    _, err = gl_api(f"/projects/{GL_PROJECT}/releases/{driver.version}", driver.pat, timeout=30)
    return err is None


def reverify_verify(driver):
    # Replay the read-only verification, including live asset version.json and
    # published notes on both hosts, rather than trusting saved success fields.
    try:
        step_verify(driver)
        return True
    except Exception:
        return False


def reverify_journey(driver):
    st = find_step(driver.state, "journey")
    return st is not None and st.get("status") in ("done", "skipped-pending")


def reverify_report(driver):
    report_path = RELEASE_DIR / f".release-report-{driver.version}.md"
    return report_path.exists()


REVERIFY = {
    "preflight": reverify_preflight,
    "dispatch-github": reverify_dispatch,
    "approve-environment": reverify_approve,
    "wait-github": reverify_wait_github,
    "play-gitlab": reverify_play_gitlab,
    "wait-gitlab": reverify_wait_gitlab,
    "verify": reverify_verify,
    "journey": reverify_journey,
    "report": reverify_report,
}


def cmd_status():
    st = load_state()
    print(json.dumps(st, indent=2, ensure_ascii=False))


def main():
    parser = argparse.ArgumentParser(prog="release.py")
    sub = parser.add_subparsers(dest="cmd", required=True)
    run_p = sub.add_parser("run")
    run_p.add_argument("version")
    run_p.add_argument("--dry-run", action="store_true")
    run_p.add_argument("--gitlab-fallback", action="store_true",
                       help="play GitLab build-from-ref fallback job instead of mirror job")
    status_p = sub.add_parser("status")
    resume_p = sub.add_parser("resume")
    resume_p.add_argument("version", nargs="?")
    resume_p.add_argument("--gitlab-fallback", action="store_true",
                          help="resume with GitLab build-from-ref fallback job")
    run_p.add_argument("--allow-stale-drill", action="store_true",
                       help="Allow run even if the scheduled GitLab drill is stale or failed.")
    resume_p.add_argument("--allow-stale-drill", action="store_true",
                          help="Override the scheduled GitLab drill freshness gate.")
    args = parser.parse_args()

    if args.cmd == "status":
        cmd_status()
        return
    if args.cmd == "run":
        driver = Driver(args.version, dry_run=args.dry_run, gitlab_fallback=args.gitlab_fallback, allow_stale_drill=args.allow_stale_drill)
        try:
            driver.run()
        except StepFailure as exc:
            print(str(exc), file=sys.stderr)
            sys.exit(1)
        except Exception as exc:
            print(str(exc), file=sys.stderr)
            sys.exit(1)
        sys.exit(0)
    if args.cmd == "resume":
        v = args.version
        if not v:
            v = load_state().get("version")
        if not v:
            print("no version in state; pass version", file=sys.stderr)
            sys.exit(2)
        fb = bool(args.gitlab_fallback or load_state().get("gitlab_fallback", False))
        driver = Driver(v, dry_run=False, gitlab_fallback=fb, allow_stale_drill=args.allow_stale_drill)
        try:
            driver.run()
        except StepFailure as exc:
            print(str(exc), file=sys.stderr)
            sys.exit(1)
        except Exception as exc:
            print(str(exc), file=sys.stderr)
            sys.exit(1)
        sys.exit(0)


if __name__ == "__main__":
    main()
