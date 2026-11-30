"""Tests for dev/release_plan.py, driven through its command line only."""

import os
import subprocess
import sys
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "release_plan.py")
TAG = "v0.1.2"
COMMIT = "a" * 40
OTHER_COMMIT = "b" * 40


def run_plan(commit, tag_commit=None, exempt=None):
    command = [sys.executable, SCRIPT, "--tag", TAG, "--commit", commit]
    if tag_commit is not None:
        command += ["--tag-commit", tag_commit]
    if exempt is not None:
        command += ["--exempt", exempt]
    return subprocess.run(command, capture_output=True, text=True)


class ReleasePlanTest(unittest.TestCase):
    def test_creates_the_tag_when_no_tag_commit_is_given(self):
        result = run_plan(COMMIT)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "create\n")

    def test_creates_the_tag_when_the_tag_commit_is_empty(self):
        result = run_plan(COMMIT, tag_commit="")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "create\n")

    def test_skips_when_the_tag_already_points_at_this_commit(self):
        result = run_plan(COMMIT, tag_commit=COMMIT)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "skip\n")

    def test_skips_when_the_same_commit_differs_only_in_case_and_whitespace(self):
        result = run_plan(COMMIT, tag_commit=COMMIT.upper() + " \n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "skip\n")

    def test_fails_naming_the_tag_and_both_commits_when_the_tag_points_elsewhere(self):
        result = run_plan(OTHER_COMMIT, tag_commit=COMMIT)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout, "")
        self.assertIn(TAG, result.stderr)
        self.assertIn(COMMIT, result.stderr)
        self.assertIn(OTHER_COMMIT, result.stderr)

    def test_skips_a_tag_on_another_commit_when_the_push_is_exempt(self):
        result = run_plan(OTHER_COMMIT, tag_commit=COMMIT, exempt="true")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "skip\n")
        self.assertIn(TAG, result.stderr)

    def test_still_fails_a_tag_on_another_commit_when_exempt_is_false(self):
        result = run_plan(OTHER_COMMIT, tag_commit=COMMIT, exempt="false")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout, "")

    def test_exempt_does_not_stop_a_new_version_from_being_released(self):
        result = run_plan(COMMIT, exempt="true")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "create\n")

    def test_rejects_an_exempt_value_that_is_not_true_or_false(self):
        result = run_plan(OTHER_COMMIT, tag_commit=COMMIT, exempt="yes")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(result.stdout, "")
