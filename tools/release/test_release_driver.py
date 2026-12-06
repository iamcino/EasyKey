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


class TestReverify(unittest.TestCase):
    def setUp(self):
        self.driver = SimpleNamespace(version='1.2.6', pat='fixture', state={"steps": [
            {"name": "dispatch-github", "data": {"github_run_id": 42}},
            {"name": "approve-environment", "data": {"approved": True}},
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


def find_status(state, name):
    for s in state.get("steps", []):
        if s.get("name") == name:
            return s.get("status")
    return None


if __name__ == "__main__":
    unittest.main()
