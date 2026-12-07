import datetime
import json
from unittest.mock import patch
from types import SimpleNamespace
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
        self.orig_step_funcs = dict(release.STEP_FUNCS)
        self.orig_reverify = dict(release.REVERIFY)
        release.STATE_FILE = Path(self.tmpdir.name) / ".release-state.json"

    def tearDown(self):
        release.STATE_FILE = self.orig_state_file
        release.STEP_FUNCS = self.orig_step_funcs
        release.REVERIFY = self.orig_reverify
        self.tmpdir.cleanup()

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
        self.orig_step_funcs = dict(release.STEP_FUNCS)
        self.orig_reverify = dict(release.REVERIFY)
        release.STATE_FILE = Path(self.tmpdir.name) / ".release-state.json"

    def tearDown(self):
        release.STATE_FILE = self.orig_state_file
        release.STEP_FUNCS = self.orig_step_funcs
        release.REVERIFY = self.orig_reverify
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

class TestDrillFreshness(unittest.TestCase):
    def test_fresh_success(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        pipeline = {"id": 1, "status": "success", "finished_at": "2026-12-05T00:00:00Z"}
        ok, msg = release.check_drill_freshness(pipelines=[pipeline], now=now)
        self.assertTrue(ok)
        self.assertIn("fresh", msg)

    def test_stale(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        pipeline = {"id": 1, "status": "success", "finished_at": "2026-11-01T00:00:00Z"}
        ok, msg = release.check_drill_freshness(pipelines=[pipeline], now=now)
        self.assertFalse(ok)
        self.assertIn("stale", msg)

    def test_failed(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        pipeline = {"id": 1, "status": "failed", "finished_at": "2026-12-05T00:00:00Z"}
        ok, msg = release.check_drill_freshness(pipelines=[pipeline], now=now)
        self.assertFalse(ok)
        self.assertIn("failed", msg)

    def test_missing(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        ok, msg = release.check_drill_freshness(pipelines=[], now=now)
        self.assertFalse(ok)
        self.assertIn("missing", msg)

    def test_latest_selected(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        pipelines = [
            {"id": 1, "status": "success", "finished_at": "2026-12-05T00:00:00Z"},
            {"id": 2, "status": "failed", "finished_at": "2026-12-06T00:00:00Z"},
        ]
        ok, msg = release.check_drill_freshness(pipelines=pipelines, now=now)
        self.assertFalse(ok)
        self.assertIn("failed", msg)


class TestDrillApi(unittest.TestCase):
    def test_live_detail_and_dedicated_job_required(self):
        now = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)
        detail = {"id": 4, "status": "success", "finished_at": "2026-12-05T00:00:00Z"}
        for job, expected in [
            ({"name": "release-drill", "status": "success", "runner": {"id": 60856918}}, True),
            ({"name": "unrelated", "status": "success"}, False),
            ({"name": "release-drill", "status": "failed", "runner": {"id": 60856918}}, False),
            ({"name": "release-drill", "status": "success", "runner": {"id": 1}}, False),
        ]:
            with self.subTest(job=job), patch.object(release, 'gl_api', side_effect=[
                ([{"id": 4, "status": "success"}], None), (detail, None), ([job], None)
            ]) as api:
                self.assertEqual(release.check_drill_freshness('fixture', now=now)[0], expected)
                self.assertIn('source=schedule&ref=master', api.call_args_list[0].args[0])
                self.assertTrue(api.call_args_list[1].args[0].endswith('/pipelines/4'))

    def test_api_error_blocks(self):
        with patch.object(release, 'gl_api', return_value=(None, 'offline')):
            self.assertFalse(release.check_drill_freshness('fixture')[0])


    def test_stale_preflight_blocks_before_other_work(self):
        driver = SimpleNamespace(pat='fixture', allow_stale_drill=False)
        with patch.object(release, 'check_drill_freshness', return_value=(False, 'stale')), \
             patch.object(release, 'run_subprocess') as run:
            with self.assertRaisesRegex(StepFailure, 'drill freshness: stale'):
                release.step_preflight(driver)
            run.assert_not_called()

    def test_override_proceeds_to_normal_preflight(self):
        driver = SimpleNamespace(pat='fixture', allow_stale_drill=True)
        with patch.object(release, 'check_drill_freshness', return_value=(False, 'stale')), \
             patch.object(release, 'run_subprocess', return_value=(1, '', 'fixture stop')) as run:
            with self.assertRaisesRegex(StepFailure, 'version consistency failed'):
                release.step_preflight(driver)
            run.assert_called_once()




class TestDrillJobSignal(unittest.TestCase):
    """Freshness is decided by the release-drill JOB, not pipeline status:
    a schedule pipeline stays 'manual' while it carries an unplayed
    manual job, however healthy the drill was (drill gate fix)."""

    NOW = datetime.datetime(2026, 12, 6, tzinfo=datetime.timezone.utc)

    def _check(self, detail, jobs):
        with patch.object(release, 'gl_api', side_effect=[
            ([{"id": detail["id"], "status": detail["status"]}], None),
            (detail, None), (jobs, None)
        ]):
            return release.check_drill_freshness('fixture', now=self.NOW)

    def _drill(self, **kw):
        job = {"name": "release-drill", "status": "success",
               "runner": {"id": 60856918}, "finished_at": "2026-12-05T00:00:00Z"}
        job.update(kw)
        return job

    def test_manual_pipeline_drill_success_fresh_passes(self):
        # No finished_at on the pipeline detail: the drill job's
        # finished_at is the freshness timestamp.
        detail = {"id": 4, "status": "manual"}
        ok, msg = self._check(detail, [self._drill()])
        self.assertTrue(ok)
        self.assertIn("fresh", msg)

    def test_manual_pipeline_drill_failed_fails(self):
        detail = {"id": 4, "status": "manual"}
        ok, msg = self._check(detail, [self._drill(status="failed")])
        self.assertFalse(ok)
        self.assertIn("release-drill job not successful", msg)

    def test_manual_pipeline_drill_missing_fails(self):
        detail = {"id": 4, "status": "manual"}
        ok, msg = self._check(detail, [{"name": "unrelated", "status": "success"}])
        self.assertFalse(ok)
        self.assertIn("missing release-drill job", msg)

    def test_failed_or_canceled_pipeline_fails(self):
        for status in ("failed", "canceled"):
            with self.subTest(status=status):
                detail = {"id": 4, "status": status,
                          "finished_at": "2026-12-05T00:00:00Z"}
                ok, msg = self._check(detail, [self._drill()])
                self.assertFalse(ok)
                self.assertIn(f"status={status}", msg)

    def test_drill_success_stale_fails(self):
        detail = {"id": 4, "status": "manual"}
        ok, msg = self._check(detail, [self._drill(finished_at="2026-11-01T00:00:00Z")])
        self.assertFalse(ok)
        self.assertIn("stale", msg)

    def test_drill_success_wrong_runner_fails(self):
        detail = {"id": 4, "status": "manual"}
        ok, msg = self._check(detail, [self._drill(runner={"id": 1})])
        self.assertFalse(ok)
        self.assertIn("60856918", msg)


class TestReverify(unittest.TestCase):
    def setUp(self):
        self.driver = SimpleNamespace(version='1.2.6', pat='fixture', gitlab_fallback=False, state={"steps": [
            {"name": "dispatch-github", "data": {"github_run_id": 42}},
            {"name": "approve-environment", "data": {"approved": True}},
            {"name": "wait-github", "data": {"github_exe_sha256": "a" * 64}},
            {"name": "wait-gitlab", "data": {"gitlab_exe_sha256": "a" * 64}},
            {"name": "verify", "data": {"verify_version_json_github": "1.2.6",
                                          "verify_version_json_gitlab": "1.2.6"}},
        ]})

    def test_approve_requires_live_review(self):
        for reviews, expected in [([], False),
            ([{"state": "rejected", "environments": [{"id": release.ENV_ID}]}], False),
            ([{"state": "approved", "environments": [{"id": 1}]}], False),
            ([{"state": "approved", "environments": [{"id": release.ENV_ID}]}], True)]:
            with self.subTest(reviews=reviews), patch.object(release, 'gh_api', side_effect=[
                ([], None), (reviews, None)
            ]) as api:
                self.assertEqual(release.reverify_approve(self.driver), expected)
                self.assertTrue(api.call_args_list[1].args[0].endswith('/runs/42/approvals'))

    def test_approve_pending_or_unavailable_is_not_verified(self):
        for pending, err in [([{"environment": {"id": release.ENV_ID}}], None),
                             (None, 'HTTP 503'), ({}, None)]:
            with self.subTest(pending=pending), patch.object(release, 'gh_api', return_value=(pending, err)):
                self.assertFalse(release.reverify_approve(self.driver))

    def test_verify_replays_live_versions_and_notes(self):
        gh_rel = {"body": "GH notes", "assets": [{"name": "version.json", "browser_download_url": "https://fixture/gh"}]}
        gl_rel = {"description": "GL notes", "assets": {"links": [{"name": "version.json", "url": "https://fixture/gl"}]}}
        import io
        for gh_ver, gl_ver, notes_rc, expected in [
            ('1.2.6', '1.2.6', 0, True), ('0.0.0', '1.2.6', 0, False),
            ('1.2.6', '0.0.0', 0, False), ('1.2.6', '1.2.6', 1, False)]:
            def download(req, timeout):
                version = gh_ver if req.full_url.endswith('/gh') else gl_ver
                return io.BytesIO(json.dumps({"latestWinVersion": {"versionName": version}}).encode('utf-8'))
            with self.subTest(gh=gh_ver, gl=gl_ver, notes=notes_rc), \
                 tempfile.TemporaryDirectory() as td, \
                 patch.object(release, 'RELEASE_DIR', Path(td)), \
                 patch.object(release, 'run_subprocess', side_effect=[(0, json.dumps(gh_rel), ''),
                     (notes_rc, 'notes fixture', ''), (notes_rc, 'notes fixture', '')]), \
                 patch.object(release, 'gl_api', return_value=(gl_rel, None)), \
                 patch.object(release.urllib.request, 'urlopen', side_effect=download):
                self.assertEqual(release.reverify_verify(self.driver), expected)

    def test_verify_api_failure(self):
        with patch.object(release, 'run_subprocess', return_value=(1, '', 'offline')):
            self.assertFalse(release.reverify_verify(self.driver))

    def test_wait_github_null_asset_name(self):
        run = {"status": "completed", "conclusion": "success", "jobs": []}
        rel = {"assets": [{"name": None}, {"name": "EasyKey.exe", "browser_download_url": "https://fixture/exe"}]}
        with patch.object(release, 'run_subprocess', side_effect=[(0, json.dumps(run), ''), (0, json.dumps(rel), '')]), \
             patch.object(release, 'download_hash', return_value=('abc', 42)):
            result = release.step_wait_github(self.driver)
            self.assertEqual(result['github_exe_sha256'], 'abc')


class TestApproveEnvironmentCmd(unittest.TestCase):
    def test_environment_ids_uses_typed_flag(self):
        argv = release.approve_environment_cmd(47859698471)
        target = f"environment_ids[]={release.ENV_ID}"
        self.assertIn(target, argv)
        idx = argv.index(target)
        self.assertGreater(idx, 0)
        self.assertEqual(argv[idx - 1], "-F")

    def test_no_string_flag_for_environment_ids(self):
        argv = release.approve_environment_cmd(47859698471)
        for i, arg in enumerate(argv[:-1]):
            if arg == "-f":
                self.assertFalse(argv[i + 1].startswith("environment_ids"))

    def test_env_id_is_int_and_endpoint_contains_run_id(self):
        self.assertIsInstance(release.ENV_ID, int)
        run_id = 47859698471
        argv = release.approve_environment_cmd(run_id)
        self.assertTrue(
            any(f"/actions/runs/{run_id}/pending_deployments" in a for a in argv)
        )


class TestDispatchRunUsable(unittest.TestCase):
    MASTER = "a" * 40
    STALE = "b" * 40

    def test_cancelled_matching_master_not_usable(self):
        info = {"status": "completed", "conclusion": "cancelled", "headSha": self.MASTER}
        self.assertFalse(release.dispatch_run_usable(info, self.MASTER))

    def test_failure_and_other_terminal_conclusions_not_usable(self):
        for conclusion in ("failure", "timed_out", "action_required", "startup_failure"):
            with self.subTest(conclusion=conclusion):
                info = {"status": "completed", "conclusion": conclusion, "headSha": self.MASTER}
                self.assertFalse(release.dispatch_run_usable(info, self.MASTER))

    def test_head_sha_mismatch_not_usable(self):
        info = {"status": "completed", "conclusion": "success", "headSha": self.STALE}
        self.assertFalse(release.dispatch_run_usable(info, self.MASTER))

    def test_running_empty_conclusion_matching_master_usable(self):
        for conclusion in ("", None):
            with self.subTest(conclusion=conclusion):
                info = {"status": "in_progress", "conclusion": conclusion, "headSha": self.MASTER}
                self.assertTrue(release.dispatch_run_usable(info, self.MASTER))

    def test_completed_success_matching_master_usable(self):
        info = {"status": "completed", "conclusion": "success", "headSha": self.MASTER}
        self.assertTrue(release.dispatch_run_usable(info, self.MASTER))

    def test_reverify_dispatch_uses_preflight_sha_and_rejects_cancelled(self):
        driver = SimpleNamespace(state={"steps": [
            {"name": "preflight", "data": {"master_sha": self.MASTER}},
            {"name": "dispatch-github", "data": {"github_run_id": 47859698471}},
        ]})
        cancelled = json.dumps({"status": "completed", "conclusion": "cancelled", "headSha": self.MASTER})
        with patch.object(release, "run_subprocess", return_value=(0, cancelled, "")) as mock_run:
            self.assertFalse(release.reverify_dispatch(driver))
            argv = mock_run.call_args.args[0]
            self.assertIn("status,conclusion,headSha", argv)

    def test_reverify_dispatch_resolves_live_master_when_preflight_absent(self):
        driver = SimpleNamespace(state={"steps": [
            {"name": "dispatch-github", "data": {"github_run_id": 99999}},
        ]})
        running = json.dumps({"status": "in_progress", "conclusion": "", "headSha": self.MASTER})
        with patch.object(release, "run_subprocess", side_effect=[
            (0, self.MASTER + "\n", ""),
            (0, running, ""),
        ]) as mock_run:
            self.assertTrue(release.reverify_dispatch(driver))
            self.assertEqual(mock_run.call_args_list[0].args[0], ["git", "rev-parse", "master"])


class TestApproveEnvironmentCompleted(unittest.TestCase):
    def _driver(self, run_id=47859698471):
        return SimpleNamespace(state={"steps": [
            {"name": "dispatch-github", "data": {"github_run_id": run_id}},
        ]})

    def test_completed_success_is_approved(self):
        info = {"status": "completed", "conclusion": "success"}
        self.assertTrue(release.check_completed_run_approval(info))
        with patch.object(release, "run_subprocess", side_effect=[
            (0, "[]", ""),
            (0, json.dumps(info), ""),
        ]):
            res = release.step_approve_environment(self._driver())
            self.assertEqual(res, {"environment_id": release.ENV_ID, "approved": True})

    def test_completed_cancelled_raises_step_failure(self):
        info = {"status": "completed", "conclusion": "cancelled"}
        with self.assertRaises(release.StepFailure) as ctx:
            release.check_completed_run_approval(info)
        self.assertIn("cancelled", str(ctx.exception))
        with patch.object(release, "run_subprocess", side_effect=[
            (0, "[]", ""),
            (0, json.dumps(info), ""),
        ]):
            with self.assertRaises(release.StepFailure) as step_ctx:
                release.step_approve_environment(self._driver())
            self.assertIn("cancelled", str(step_ctx.exception))

    def test_completed_failure_and_timed_out_raise_step_failure(self):
        for conclusion in ("failure", "timed_out"):
            with self.subTest(conclusion=conclusion):
                info = {"status": "completed", "conclusion": conclusion}
                with patch.object(release, "run_subprocess", side_effect=[
                    (0, "[]", ""),
                    (0, json.dumps(info), ""),
                ]):
                    with self.assertRaises(release.StepFailure) as ctx:
                        release.step_approve_environment(self._driver())
                    self.assertIn(conclusion, str(ctx.exception))


class TestResumeAfterMasterMove(unittest.TestCase):
    OLD_MASTER = "e4d8466b43f12ed52916233305f3777b387f5d25"
    NEW_MASTER = "6712e41b5a6ce94670fd34fb84813e7d33daddfc"
    EXE_SHA = "5ac88602" + "0" * 56

    def _driver(self, version="1.2.7", exe_sha=EXE_SHA):
        steps = [
            {"name": "preflight", "data": {"master_sha": self.NEW_MASTER}},
            {"name": "dispatch-github", "data": {"github_run_id": 47878241521}},
        ]
        if exe_sha is not None:
            steps.append({"name": "wait-github", "data": {"github_exe_sha256": exe_sha}})
        return SimpleNamespace(version=version, state={"steps": steps})

    def test_published_run_accepted_despite_master_move(self):
        run_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {
            "tag_name": "1.2.7",
            "assets": [{"name": "EasyKey.exe", "browser_download_url": "https://fixture/EasyKey.exe"}],
        }
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(run_info), ""),
            (0, json.dumps(rel_info), ""),
        ]), patch.object(release, "download_hash", return_value=(self.EXE_SHA, 12345)):
            self.assertTrue(release.reverify_dispatch(self._driver()))

    def test_cancelled_run_rejected(self):
        run_info = {"status": "completed", "conclusion": "cancelled", "headSha": self.OLD_MASTER}
        with patch.object(release, "run_subprocess", return_value=(0, json.dumps(run_info), "")) as mock_run:
            self.assertFalse(release.reverify_dispatch(self._driver()))
            self.assertEqual(mock_run.call_count, 1)

    def test_wrong_version_release_rejected(self):
        run_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {
            "tag_name": "1.2.6",
            "assets": [{"name": "EasyKey.exe", "browser_download_url": "https://fixture/EasyKey.exe"}],
        }
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(run_info), ""),
            (0, json.dumps(rel_info), ""),
        ]):
            self.assertFalse(release.reverify_dispatch(self._driver()))

    def test_hash_mismatch_rejected(self):
        run_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {
            "tag_name": "1.2.7",
            "assets": [{"name": "EasyKey.exe", "browser_download_url": "https://fixture/EasyKey.exe"}],
        }
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(run_info), ""),
            (0, json.dumps(rel_info), ""),
        ]), patch.object(release, "download_hash", return_value=("f" * 64, 12345)):
            self.assertFalse(release.reverify_dispatch(self._driver()))

    def test_approve_skip_on_completed_run(self):
        run_info = {"status": "completed", "conclusion": "success"}
        with patch.object(release, "gh_api", side_effect=[([], None), ([], None)]), \
             patch.object(release, "run_subprocess", return_value=(0, json.dumps(run_info), "")):
            self.assertTrue(release.reverify_approve(self._driver()))

    def test_published_run_accepted_without_saved_exe_sha(self):
        run_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {"tag_name": "1.2.7", "assets": []}
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(run_info), ""),
            (0, json.dumps(rel_info), ""),
        ]):
            self.assertTrue(release.reverify_dispatch(self._driver(exe_sha=None)))

    def test_step_approve_environment_skips_completed_run_on_pending_error(self):
        run_info = {"status": "completed", "conclusion": "success"}
        with patch.object(release, "run_subprocess", side_effect=[
            (1, "", "HTTP 500"),
            (0, json.dumps(run_info), ""),
        ]):
            res = release.step_approve_environment(self._driver())
            self.assertEqual(res, {"environment_id": release.ENV_ID, "approved": True})

    def _driver_with_candidate(self, dispatch_run_id=47900026983, wait_run_id=47878241521):
        wait_data = {"github_exe_sha256": self.EXE_SHA}
        if wait_run_id is not None:
            wait_data["github_run_id"] = wait_run_id
        return SimpleNamespace(
            version="1.2.7",
            state={"steps": [
                {"name": "preflight", "data": {"master_sha": self.NEW_MASTER}},
                {"name": "dispatch-github", "data": {"github_run_id": dispatch_run_id}},
                {"name": "wait-github", "data": wait_data},
            ]},
        )

    def test_reverify_dispatch_fallback_rewrites_state_on_published_candidate(self):
        driver = self._driver_with_candidate()
        dead_info = {"status": "completed", "conclusion": "cancelled", "headSha": self.OLD_MASTER}
        cand_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {
            "tag_name": "1.2.7",
            "assets": [{"name": "EasyKey.exe", "browser_download_url": "https://fixture/EasyKey.exe"}],
        }
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(dead_info), ""),
            (0, json.dumps(cand_info), ""),
            (0, json.dumps(rel_info), ""),
        ]), patch.object(release, "download_hash", return_value=(self.EXE_SHA, 730968)), \
             patch.object(release, "save_state") as mock_save:
            self.assertTrue(release.reverify_dispatch(driver))
        self.assertEqual(
            release.find_step(driver.state, "dispatch-github")["data"]["github_run_id"],
            47878241521,
        )
        mock_save.assert_called_once_with(driver.state)

    def test_reverify_dispatch_fallback_rejects_exe_sha_mismatch_without_rewrite(self):
        driver = self._driver_with_candidate()
        queued_info = {"status": "queued", "conclusion": None, "headSha": self.OLD_MASTER}
        cand_info = {"status": "completed", "conclusion": "success", "headSha": self.OLD_MASTER}
        rel_info = {
            "tag_name": "1.2.7",
            "assets": [{"name": "EasyKey.exe", "browser_download_url": "https://fixture/EasyKey.exe"}],
        }
        with patch.object(release, "run_subprocess", side_effect=[
            (0, json.dumps(queued_info), ""),
            (0, json.dumps(cand_info), ""),
            (0, json.dumps(rel_info), ""),
        ]), patch.object(release, "download_hash", return_value=("f" * 64, 730968)), \
             patch.object(release, "save_state") as mock_save:
            self.assertFalse(release.reverify_dispatch(driver))
        self.assertEqual(
            release.find_step(driver.state, "dispatch-github")["data"]["github_run_id"],
            47900026983,
        )
        mock_save.assert_not_called()

    def test_reverify_dispatch_rejects_failed_run_with_no_candidate(self):
        driver = self._driver_with_candidate(wait_run_id=None)
        failed_info = {"status": "completed", "conclusion": "failure", "headSha": self.OLD_MASTER}
        with patch.object(release, "run_subprocess", return_value=(0, json.dumps(failed_info), "")), \
             patch.object(release, "save_state") as mock_save:
            self.assertFalse(release.reverify_dispatch(driver))
        self.assertEqual(
            release.find_step(driver.state, "dispatch-github")["data"]["github_run_id"],
            47900026983,
        )
        mock_save.assert_not_called()

    def test_reverify_dispatch_accepts_usable_recorded_run_without_rewrite(self):
        driver = self._driver_with_candidate()
        usable_info = {"status": "in_progress", "conclusion": None, "headSha": self.NEW_MASTER}
        with patch.object(release, "run_subprocess", return_value=(0, json.dumps(usable_info), "")) as mock_run, \
             patch.object(release, "save_state") as mock_save:
            self.assertTrue(release.reverify_dispatch(driver))
        self.assertEqual(mock_run.call_count, 1)
        self.assertEqual(
            release.find_step(driver.state, "dispatch-github")["data"]["github_run_id"],
            47900026983,
        )
        mock_save.assert_not_called()


class TestWaitGitlab(unittest.TestCase):
    def _driver(self, version="1.2.7"):
        return SimpleNamespace(
            state={"steps": [
                {"name": "play-gitlab", "data": {"gitlab_pipeline_id": 3165472295, "gitlab_release_job_id": 18727228441}},
            ]},
            pat="test-pat",
            version=version,
        )

    def _release_payload(self, vt_asset=False):
        links = [{"name": "EasyKey.exe", "url": "https://gitlab.com/api/v4/projects/1/releases/1.2.7/downloads/EasyKey.exe"}]
        if vt_asset:
            links.append({"name": "virustotal-1.2.7.json", "url": "https://gitlab.com/api/v4/projects/1/releases/1.2.7/downloads/virustotal-1.2.7.json"})
        return {"assets": {"links": links}}

    def test_wait_gitlab_proceeds_on_release_success_and_pipeline_close_success(self):
        responses = [
            ({"status": "running"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "success"}], None),
            ({"status": "success"}, None),
            ({"status": "success"}, None),
            (self._release_payload(vt_asset=True), None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release, "download_hash", return_value=("a" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_exe_sha256"], "a" * 64)
        self.assertEqual(res["gitlab_vt_scan_outcome"], "success")
        self.assertEqual(res["gitlab_pipeline_status"], "success")

    def test_wait_gitlab_fails_on_pipeline_canceled(self):
        non_fallback_jobs = [
            {"id": 1, "name": "build", "status": "canceled"},
            {"id": 18727228441, "name": "release", "status": "success"},
            {"id": 9001, "name": "virustotal", "status": "skipped"},
        ]
        with self.subTest(phase="during_release_wait"):
            responses = [
                ({"status": "canceled"}, None),
                ({"status": "success"}, None),
                (non_fallback_jobs, None),
            ]
            with patch.object(release, "gl_api", side_effect=responses), \
                 patch.object(release.time, "sleep"):
                with self.assertRaises(release.StepFailure) as ctx:
                    release.step_wait_gitlab(self._driver())
                self.assertIn("canceled", str(ctx.exception))

        with self.subTest(phase="at_pipeline_close"):
            responses = [
                ({"status": "running"}, None),
                ({"status": "success"}, None),
                ([{"id": 9001, "name": "virustotal", "status": "skipped"}], None),
                ({"status": "skipped"}, None),
                ({"status": "canceled"}, None),
                (non_fallback_jobs, None),
            ]
            with patch.object(release, "gl_api", side_effect=responses), \
                 patch.object(release.time, "sleep"):
                with self.assertRaises(release.StepFailure) as ctx:
                    release.step_wait_gitlab(self._driver())
                self.assertIn("canceled", str(ctx.exception))

    def test_wait_gitlab_accepts_release_fallback_only_canceled_pipeline_shape(self):
        jobs_3165472295 = [
            {"id": 18727618304, "name": "build", "status": "success"},
            {"id": 18727228439, "name": "engine-tests", "status": "success"},
            {"id": 18727228441, "name": "release", "status": "success"},
            {"id": 18727228442, "name": "release-fallback", "status": "canceled"},
            {"id": 18727228443, "name": "virustotal", "status": "skipped"},
        ]
        responses = [
            ({"status": "canceled"}, None),
            ({"status": "success"}, None),
            (jobs_3165472295, None),
            (jobs_3165472295, None),
            ({"status": "skipped"}, None),
            ({"status": "canceled"}, None),
            (jobs_3165472295, None),
            (self._release_payload(vt_asset=True), None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release, "download_hash", return_value=("5" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_exe_sha256"], "5" * 64)
        self.assertEqual(res["gitlab_pipeline_status"], "canceled")
        self.assertEqual(res["gitlab_vt_scan_outcome"], "skipped; asset present")

    def test_wait_gitlab_rejects_canceled_pipeline_with_failed_build_job(self):
        jobs_failed_build = [
            {"id": 18727618304, "name": "build", "status": "failed"},
            {"id": 18727228441, "name": "release", "status": "success"},
            {"id": 18727228442, "name": "release-fallback", "status": "canceled"},
        ]
        responses = [
            ({"status": "canceled"}, None),
            ({"status": "success"}, None),
            (jobs_failed_build, None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release.time, "sleep"):
            with self.assertRaises(release.StepFailure):
                release.step_wait_gitlab(self._driver())

    def test_wait_gitlab_rejects_canceled_pipeline_with_canceled_release_job(self):
        responses = [
            ({"status": "canceled"}, None),
            ({"status": "canceled"}, None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release.time, "sleep"):
            with self.assertRaises(release.StepFailure) as ctx:
                release.step_wait_gitlab(self._driver())
            self.assertIn("release job canceled", str(ctx.exception))

    def test_wait_gitlab_fails_on_pipeline_close_manual(self):
        responses = [
            ({"status": "running"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "success"}], None),
            ({"status": "success"}, None),
            ({"status": "manual"}, None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release.time, "sleep"):
            with self.assertRaises(release.StepFailure) as ctx:
                release.step_wait_gitlab(self._driver())
            self.assertIn("manual", str(ctx.exception))

    def test_wait_gitlab_accepts_pipeline_close_skipped_and_polls_running(self):
        responses = [
            ({"status": "running"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "skipped"}], None),
            ({"status": "skipped"}, None),
            ({"status": "running"}, None),
            ({"status": "skipped"}, None),
            (self._release_payload(vt_asset=False), None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release, "download_hash", return_value=("b" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_pipeline_status"], "skipped")
        self.assertEqual(res["gitlab_vt_scan_outcome"], "skipped; asset missing")

    def test_wait_gitlab_fails_when_release_job_or_pipeline_failed(self):
        with self.subTest(case="release_job_failed"):
            responses = [
                ({"status": "failed"}, None),
                ({"status": "failed"}, None),
            ]
            with patch.object(release, "gl_api", side_effect=responses), \
                 patch.object(release.time, "sleep"):
                with self.assertRaises(release.StepFailure):
                    release.step_wait_gitlab(self._driver())

        with self.subTest(case="pipeline_failed_without_release_success"):
            responses = [
                ({"status": "failed"}, None),
                ({"status": "running"}, None),
            ]
            with patch.object(release, "gl_api", side_effect=responses), \
                 patch.object(release.time, "sleep"):
                with self.assertRaises(release.StepFailure):
                    release.step_wait_gitlab(self._driver())

    def test_wait_gitlab_virustotal_records_status_and_asset_presence(self):
        responses = [
            ({"status": "running"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "skipped"}], None),
            ({"status": "skipped"}, None),
            ({"status": "success"}, None),
            (self._release_payload(vt_asset=True), None),
        ]
        with patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release, "download_hash", return_value=("c" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_vt_scan_outcome"], "skipped; asset present")

    def test_wait_gitlab_virustotal_manual_plays_once_and_waits(self):
        calls = []
        responses = [
            ({"status": "manual"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "manual"}], None),
            ({"status": "manual"}, None),
            ({"status": "manual"}, None),
            ({"status": "success"}, None),
            ({"status": "success"}, None),
            (self._release_payload(vt_asset=True), None),
        ]
        def fake_gl_api(path, token, method="GET", body=None, timeout=30):
            calls.append((path, method))
            return responses.pop(0)
        with patch.object(release, "gl_api", side_effect=fake_gl_api), \
             patch.object(release, "download_hash", return_value=("d" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_vt_scan_outcome"], "success")
        play_calls = [c for c in calls if c[0].endswith("/jobs/9001/play") and c[1] == "POST"]
        self.assertEqual(len(play_calls), 1)

    def test_wait_gitlab_virustotal_created_waits_bounded_and_checks_asset(self):
        responses = [
            ({"status": "running"}, None),
            ({"status": "success"}, None),
            ([{"id": 9001, "name": "virustotal", "status": "created"}], None),
            ({"status": "created"}, None),
            ({"status": "success"}, None),
            (self._release_payload(vt_asset=False), None),
        ]
        with patch.object(release, "VT_CREATED_TIMEOUT_S", 0), \
             patch.object(release, "gl_api", side_effect=responses), \
             patch.object(release, "download_hash", return_value=("e" * 64, 730968)), \
             patch.object(release.time, "sleep"):
            res = release.step_wait_gitlab(self._driver())
        self.assertEqual(res["gitlab_vt_scan_outcome"], "created; asset missing")

    def test_play_gitlab_fallback_triggers_pipeline_when_fallback_job_omitted(self):
        driver = SimpleNamespace(
            state={"steps": [{"name": "preflight", "data": {"master_sha": "deadbeef"}}]},
            pat="test-pat",
            gitlab_fallback=True,
        )
        calls = []

        def fake_gl_api(path, token, method="GET", body=None, timeout=30):
            calls.append((path, method, body))
            if "/pipelines?" in path:
                return [{"id": 101}], None
            if path.endswith("/pipelines/101/jobs"):
                return [{"id": 201, "name": "release", "status": "manual"}], None
            if path.endswith("/pipeline") and method == "POST":
                return {"id": 102, "sha": "deadbeef"}, None
            if path.endswith("/pipelines/102/jobs"):
                return [{"id": 302, "name": "release-fallback", "status": "created"}], None
            return None, f"unexpected {path}"

        with patch.object(release, "gl_api", side_effect=fake_gl_api), \
             patch.object(release.time, "sleep"):
            res = release.step_play_gitlab(driver)
        self.assertEqual(res["gitlab_pipeline_id"], 102)
        self.assertEqual(res["gitlab_release_job_id"], 302)
        self.assertEqual(res["gitlab_release_job_name"], "release-fallback")
        trig_calls = [c for c in calls if c[0].endswith("/pipeline") and c[1] == "POST"]
        self.assertEqual(len(trig_calls), 1)
        self.assertEqual(
            trig_calls[0][2],
            {"ref": "master", "variables": [{"key": "EASYKEY_RELEASE_FALLBACK", "value": "1"}]},
        )

    def test_gitlab_ci_release_fallback_gated_and_vt_optional_needs(self):
        ci_text = (Path(__file__).resolve().parents[2] / ".gitlab-ci.yml").read_text(encoding="utf-8")
        self.assertIn('$EASYKEY_RELEASE_FALLBACK == "1"', ci_text)
        self.assertIn("job: release\n      optional: true", ci_text)
        self.assertIn("job: release-fallback\n      optional: true", ci_text)


class TestReverifyPreflight(unittest.TestCase):
    def test_reverify_preflight_refreshes_master_sha(self):
        driver = SimpleNamespace(state={"steps": [
            {"name": "preflight", "status": "done", "data": {"master_sha": "stale_sha_000"}},
        ]})
        with patch.object(release, "step_preflight", return_value={"master_sha": "fresh_sha_111", "timestamp_urls": []}), \
             patch.object(release, "save_state") as mock_save:
            ok = release.reverify_preflight(driver)
        self.assertTrue(ok)
        self.assertEqual(release.find_step(driver.state, "preflight")["data"]["master_sha"], "fresh_sha_111")
        mock_save.assert_called_once_with(driver.state)


def find_status(state, name):
    for s in state.get("steps", []):
        if s.get("name") == name:
            return s.get("status")
    return None


if __name__ == "__main__":
    unittest.main()
