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


def find_status(state, name):
    for s in state.get("steps", []):
        if s.get("name") == name:
            return s.get("status")
    return None


if __name__ == "__main__":
    unittest.main()
