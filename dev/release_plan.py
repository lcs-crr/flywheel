#!/usr/bin/env python3
# Decides what a push to main means for the release of its version, so the CI release job knows whether to make a tag and a GitHub Release. It prints `create` when the tag v<version> does not exist yet, `skip` when the tag already points at this same commit (a re-run of the job, so there is nothing to do), and exits 1 with an error naming both commits when the tag points at a different commit, because then two changes landed with the same version and the later one must not go out without a release.
# `--exempt true` marks a push that came in through a pull request from Renovate or the OpenWiki update workflow, which carry no version of their own. For those a tag on a different commit is expected, so the script prints `skip` and the change ships in the next version that is raised.
# The decision only compares the arguments it is given, with no network and no git: the release job looks the tag up and passes the result in, which keeps this script testable on its own.
import argparse
import sys


def main(argv=None):
    parser = argparse.ArgumentParser(description="Decide whether a pushed commit needs a release of its version tag.")
    parser.add_argument("--tag", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--tag-commit", default=None)
    parser.add_argument("--exempt", choices=["true", "false"], default="false")
    args = parser.parse_args(argv)
    tag_commit = (args.tag_commit or "").strip().lower()
    commit = args.commit.strip().lower()
    if not tag_commit:
        print("create")
        return 0
    if tag_commit == commit:
        print(f"notice: tag {args.tag} already exists on this commit, so there is nothing to do.", file=sys.stderr)
        print("skip")
        return 0
    if args.exempt == "true":
        print(
            f"notice: tag {args.tag} is on {tag_commit}, not on this commit, but this push came in through a pull request from Renovate or the OpenWiki update workflow, which carry no version of their own. "
            "It has no release, and the next version that is raised ships it.",
            file=sys.stderr,
        )
        print("skip")
        return 0
    print(
        f"error: tag {args.tag} already exists on {tag_commit}, but this push is {commit}: "
        "two changes landed with the same version, so this one gets no release. "
        "Raise the version with dev/version.py and push again.",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
