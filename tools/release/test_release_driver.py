import os
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

try:
    from tools.release import release
except Exception:
    import release

StepFailure = release.StepFailure


class TestParsing(unittest.TestCase):
    def test_pending_deployments_list(self):
        payload = [{"id": 1}, {"id": 2}]
        out, err = release.parse_pending_deployments(payload)
        self.assertEqual(err, None)
        self.assertEqual(len(out), 2)

    def test_pending_deployments_dict(self):
        payload = {"pending_deployments": [{"id": 3}]}
        out, err = release.parse_pending_deployments(payload)
        self.assertEqual(err, None)
        self.assertEqual(out[0]["id"], 3)

    def test_pending_deployments_dict_unexpected(self):
        out, err = release.parse_pending_deployments({"foo": "bar"})
        self.assertEqual(out, [])
        self.assertIsNotNone(err)

    def test_pending_deployments_none(self):
        out, err = release.parse_pending_deployments(None)
        self.assertEqual(out, [])
        self.assertIsNotNone(err)

    def test_runs_list(self):
        payload = [{"databaseId": 10}]
        self.assertEqual(release.parse_runs(payload), payload)

    def test_runs_dict(self):
        payload = {"workflow_runs": [{"databaseId": 11}]}
        out = release.parse_runs(payload)
        self.assertEqual(out[0]["databaseId"], 11)

    def test_runs_missing(self):
        self.assertEqual(release.parse_runs({"foo": "bar"}), [])

    def test_jobs_missing_fields(self):
        payload = {"jobs": [{"name": "build"}]}
        out = release.parse_jobs(payload)
        self.assertEqual(release.g(out[0], "conclusion"), None)

    def test_pipeline_list(self):
        payload = [{"id": 5, "status": "success"}]
        self.assertEqual(release.parse_pipeline_list(payload), payload)


class TestStateMachine(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.orig_state_file = release.STATE_FILE
        release.STATE_FILE = Path(self.tmpdir.name) / ".release-state.json"

    def tearDown(self):
        release.STATE_FILE = self.orig_state_file
        self.tmpdir.cleanup()

    def test_first_non_done(self):
        state = {"steps": [{"name": "preflight", "status": "done"},
                           {"name": "dispatch-github", "status": "pending"}]}
        self.assertEqual(release.first_non_done(state), "dispatch-github")

    def test_first_non_done_all_done(self):
        state = {"steps": [{"name": "preflight", "status": "done"}]}
        self.assertIsNone(release.first_non_done(state))

    def test_failed_blocks_later_steps(self):
        calls = []

        def make_fail(name):
            def f(d):
                calls.append(name)
                if name == "preflight":
                    raise StepFailure(name, "boom")
                return {}
            return f

        release.STEP_FUNCS = {n: make_fail(n) for n in release.STEP_NAMES}
        release.REVERIFY = {n: (lambda d: False) for n in release.STEP_NAMES}
        driver = release.Driver("1.2.6")
        with self.assertRaises(StepFailure):
            driver.run()
        self.assertEqual(calls, ["preflight"])

    def test_resume_picks_first_non_done(self):
        # preflight done, dispatch fails
        release.STATE_FILE.write_text(
            __import__("json").dumps({"version": "1.2.6", "steps": [
                {"name": "preflight", "status": "done", "started_at": None, "finished_at": None, "data": {}, "error": None},
                {"name": "dispatch-github", "status": "pending", "started_at": None, "finished_at": None, "data": {}, "error": None},
            ] + [{"name": n, "status": "pending", "started_at": None, "finished_at": None, "data": {}, "error": None}
                 for n in release.STEP_NAMES if n not in ("preflight", "dispatch-github")]})
        )
        calls = []

        def ok_preflight(d):
            calls.append("preflight")
            return {}

        def fail_dispatch(d):
            calls.append("dispatch-github")
            raise StepFailure("dispatch-github", "nope")

        funcs = dict(release.STEP_FUNCS)
        funcs["preflight"] = ok_preflight
        funcs["dispatch-github"] = fail_dispatch
        release.STEP_FUNCS = funcs
        # reverify preflight True so it skips
        rv = dict(release.REVERIFY)
        rv["preflight"] = lambda d: True
        release.REVERIFY = rv
        driver = release.Driver("1.2.6")
        with self.assertRaises(StepFailure):
            driver.run()
        self.assertNotIn("preflight", calls)

    def test_skip_only_after_reverify(self):
        release.STATE_FILE.write_text(
            __import__("json").dumps({"version": "1.2.6", "steps": [
                {"name": "preflight", "status": "done", "started_at": None, "finished_at": None, "data": {}, "error": None},
            ] + [{"name": n, "status": "pending", "started_at": None, "finished_at": None, "data": {}, "error": None}
                 for n in release.STEP_NAMES if n != "preflight"]})
        )
        calls = []

        def should_not_run(d):
            calls.append("preflight")
            return {}

        funcs = dict(release.STEP_FUNCS)
        funcs["preflight"] = should_not_run
        release.STEP_FUNCS = funcs

        # reverify returns False -> rerun
        rv = dict(release.REVERIFY)
        rv["preflight"] = lambda d: False
        release.REVERIFY = rv
        # make preflight succeed and rest succeed
        for n in release.STEP_NAMES:
            if n != "preflight":
                funcs[n] = lambda d: {}
        release.STEP_FUNCS = funcs
        driver = release.Driver("1.2.6")
        driver.run()
        self.assertIn("preflight", calls)


class TestDryRun(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.orig_state_file = release.STATE_FILE
        release.STATE_FILE = Path(self.tmpdir.name) / ".release-state.json"

    def tearDown(self):
        release.STATE_FILE = self.orig_state_file
        self.tmpdir.cleanup()

    def test_dry_run_table(self):
        # monkeypatch preflight to succeed without network
        release.STEP_FUNCS = dict(release.STEP_FUNCS)
        release.STEP_FUNCS["preflight"] = lambda d: {"master_sha": "abc", "timestamp_urls": []}
        release.REVERIFY = {n: (lambda d: False) for n in release.STEP_NAMES}
        driver = release.Driver("1.2.6", dry_run=True)
        driver.run()
        st = release.load_state()
        self.assertEqual(find_status(st, "preflight"), "done")


class TestMirrorOrderAndHashVerify(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.orig_state_file = release.STATE_FILE
        self.orig_gl_api = release.gl_api
        self.orig_run_subprocess = release.run_subprocess
        self.orig_urlopen = release.urllib.request.urlopen
        self.orig_root = release.ROOT
        self.orig_release_dir = release.RELEASE_DIR
        release.STATE_FILE = Path(self.tmpdir.name) / ".release-state.json"

    def tearDown(self):
        release.STATE_FILE = self.orig_state_file
        release.gl_api = self.orig_gl_api
        release.run_subprocess = self.orig_run_subprocess
        release.urllib.request.urlopen = self.orig_urlopen
        release.ROOT = self.orig_root
        release.RELEASE_DIR = self.orig_release_dir
        self.tmpdir.cleanup()

    def test_step_order_github_before_gitlab_before_verify(self):
        idx_wait_gh = release.STEP_NAMES.index("wait-github")
        idx_play_gl = release.STEP_NAMES.index("play-gitlab")
        idx_wait_gl = release.STEP_NAMES.index("wait-gitlab")
        idx_verify = release.STEP_NAMES.index("verify")
        self.assertLess(idx_wait_gh, idx_play_gl)
        self.assertLess(idx_play_gl, idx_wait_gl)
        self.assertLess(idx_wait_gl, idx_verify)

    def test_play_gitlab_mirror_requires_completed_github_release(self):
        driver = release.Driver("1.2.6")
        driver.pat = "fake-pat"
        release.mark_step(driver.state, "preflight", "done", data={"master_sha": "deadbeef"})
        # wait-github is still pending
        with self.assertRaises(StepFailure) as ctx:
            release.step_play_gitlab(driver)
        self.assertEqual(ctx.exception.step, "play-gitlab")

    def test_play_gitlab_selects_mirror_or_fallback_job(self):
        ci_dir = Path(self.tmpdir.name) / "repo"
        ci_dir.mkdir()
        (ci_dir / ".gitlab-ci.yml").write_text(
            "release:\n  stage: release\nrelease-fallback:\n  stage: release\n",
            encoding="utf-8",
        )
        release.ROOT = ci_dir
        played = []

        def fake_gl_api(path, token, method="GET", body=None, timeout=30):
            if "/pipelines?" in path:
                return [{"id": 101}], None
            if path.endswith("/pipelines/101/jobs"):
                return [
                    {"id": 201, "name": "release", "status": "manual"},
                    {"id": 202, "name": "release-fallback", "status": "manual"},
                ], None
            if path.endswith("/play") and method == "POST":
                played.append(path)
                return {"status": "pending"}, None
            return None, f"unexpected {path}"

        release.gl_api = fake_gl_api

        d_mirror = release.Driver("1.2.6")
        d_mirror.pat = "fake-pat"
        release.mark_step(d_mirror.state, "preflight", "done", data={"master_sha": "deadbeef"})
        release.mark_step(d_mirror.state, "wait-github", "done", data={"github_exe_sha256": "a" * 64})
        res_mirror = release.step_play_gitlab(d_mirror)
        self.assertEqual(res_mirror["gitlab_release_job_id"], 201)
        self.assertEqual(played, ["/projects/88681702/jobs/201/play"])

        played.clear()
        release.STATE_FILE.unlink()
        d_fallback = release.Driver("1.2.6", gitlab_fallback=True)
        d_fallback.pat = "fake-pat"
        release.mark_step(d_fallback.state, "preflight", "done", data={"master_sha": "deadbeef"})
        res_fallback = release.step_play_gitlab(d_fallback)
        self.assertEqual(res_fallback["gitlab_release_job_id"], 202)
        self.assertEqual(played, ["/projects/88681702/jobs/202/play"])

    def _setup_verify_fixtures(self, gh_sha, gl_sha, fallback=False):
        rel_dir = Path(self.tmpdir.name) / "rel"
        rel_dir.mkdir(exist_ok=True)
        release.RELEASE_DIR = rel_dir

        class FakeResp:
            def __init__(self, payload):
                self._payload = payload
            def read(self):
                return self._payload
            def __enter__(self):
                return self
            def __exit__(self, *args):
                return False

        vjson = b'{"latestWinVersion": {"versionName": "1.2.6"}}'
        release.urllib.request.urlopen = lambda req, timeout=60: FakeResp(vjson)

        def fake_subproc(args, timeout=120, cwd=None):
            if args[:2] == ["gh", "api"]:
                return 0, __import__("json").dumps({
                    "body": "notes",
                    "assets": [{"name": "version.json", "browser_download_url": "https://example.invalid/version.json"}],
                }), ""
            if "verify_notes.py" in str(args[1]):
                return 0, "notes OK", ""
            return 1, "", "unexpected cmd"

        def fake_gl_api(path, token, method="GET", body=None, timeout=30):
            if path.endswith("/releases/1.2.6"):
                return {
                    "description": "notes",
                    "assets": {"links": [{"name": "version.json", "url": "https://example.invalid/gl-version.json"}]},
                }, None
            return None, f"unexpected {path}"

        release.run_subprocess = fake_subproc
        release.gl_api = fake_gl_api

        driver = release.Driver("1.2.6", gitlab_fallback=fallback)
        driver.pat = "fake-pat"
        if gh_sha is not None:
            release.mark_step(driver.state, "wait-github", "done", data={"github_exe_sha256": gh_sha})
        if gl_sha is not None:
            release.mark_step(driver.state, "wait-gitlab", "done", data={"gitlab_exe_sha256": gl_sha})
        return driver

    def test_verify_mirror_identical_exe_sha256_passes(self):
        sha = "0123456789abcdef" * 4
        driver = self._setup_verify_fixtures(sha, sha, fallback=False)
        res = release.step_verify(driver)
        self.assertTrue(res["exe_sha256_match"])
        self.assertEqual(res["github_exe_sha256"], sha)
        self.assertEqual(res["gitlab_exe_sha256"], sha)

    def test_verify_mirror_mismatched_exe_sha256_fails(self):
        driver = self._setup_verify_fixtures("a" * 64, "b" * 64, fallback=False)
        with self.assertRaises(StepFailure) as ctx:
            release.step_verify(driver)
        self.assertEqual(ctx.exception.step, "verify")
        self.assertIn("mismatch", ctx.exception.message.lower())

    def test_verify_mirror_missing_exe_sha256_fails(self):
        driver = self._setup_verify_fixtures("a" * 64, None, fallback=False)
        with self.assertRaises(StepFailure) as ctx:
            release.step_verify(driver)
        self.assertEqual(ctx.exception.step, "verify")

    def test_verify_fallback_allows_different_exe_sha256(self):
        driver = self._setup_verify_fixtures("a" * 64, "b" * 64, fallback=True)
        res = release.step_verify(driver)
        self.assertFalse(res["exe_sha256_match"])


def find_status(state, name):
    for s in state.get("steps", []):
        if s.get("name") == name:
            return s.get("status")
    return None


if __name__ == "__main__":
    unittest.main()
