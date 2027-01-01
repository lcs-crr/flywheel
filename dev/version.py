#!/usr/bin/env python3
# Bumps and checks Flywheel's version in every place that carries it: the workspace version in Cargo.toml, the entries of the workspace members in Cargo.lock, and the release in the metainfo file.
# It edits those files as text, replacing the value on the exact line, instead of parsing them and writing them back, because a re-serialised TOML or XML file reorders keys, drops comments and changes quoting, which would hide the one changed line in the diff.
# Every new text is computed before anything is written, so a validation error leaves all the files as they were.

import argparse
import datetime
import glob
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STRICT_VERSION = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
RELEASE_TAG = re.compile(r"<release\b[^>]*>")


class VersionError(Exception):
    pass


class Parser(argparse.ArgumentParser):
    def error(self, message):
        sys.stderr.write("error: %s\n" % message)
        sys.exit(1)


def read(path):
    with open(path, encoding="utf-8", newline="") as handle:
        return handle.read()


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="") as handle:
        handle.write(text)


def apply_edits(text, edits):
    for start, end, value in sorted(edits, reverse=True):
        text = text[:start] + value + text[end:]
    return text


def table_body(text, header):
    # The body of a TOML table runs from the line after its header to the next line that starts with a bracket.
    head = re.search(r"^\[" + re.escape(header) + r"\][ \t]*(?:#[^\r\n]*)?\r?$", text, re.M)
    if head is None:
        raise VersionError("Cargo.toml has no [%s] table" % header)
    following = re.compile(r"^\[", re.M).search(text, head.end())
    return head.end(), following.start() if following else len(text)


def single_value(text, span, pattern, what):
    # Return the absolute offsets and text of the first group of the only match of pattern inside span.
    start, end = span
    found = list(re.finditer(pattern, text[start:end], re.M))
    if len(found) != 1:
        raise VersionError("%s: expected one match, found %d" % (what, len(found)))
    return start + found[0].start(1), start + found[0].end(1), found[0].group(1)


def workspace_version(cargo):
    return single_value(cargo, table_body(cargo, "workspace.package"), r'^version[ \t]*=[ \t]*"([^"\r\n]*)"', "[workspace.package] version")


def workspace_members(cargo):
    start, end = table_body(cargo, "workspace")
    found = re.search(r"^members[ \t]*=[ \t]*\[(.*?)\]", cargo[start:end], re.M | re.S)
    if found is None:
        raise VersionError("[workspace] has no members list")
    return re.findall(r"[\"']([^\"']+)[\"']", found.group(1))


def package_name(root, member):
    path = os.path.join(root, member, "Cargo.toml")
    manifest = read(path)
    return single_value(manifest, table_body(manifest, "package"), r'^name[ \t]*=[ \t]*"([^"\r\n]*)"', path)[2]


def lock_matches(lock, name):
    # A workspace member's entry has no source line; a registry crate with the same name does, so it is skipped.
    pattern = r'^name = "' + re.escape(name) + r'"\r?\nversion = "([^"\r\n]*)"(?!\r?\nsource = )'
    return list(re.finditer(pattern, lock, re.M))


def lock_entry(lock, name):
    found = lock_matches(lock, name)
    if len(found) != 1:
        raise VersionError("Cargo.lock has %d entries for %s, expected one" % (len(found), name))
    return found[0].start(1), found[0].end(1), found[0].group(1)


def metainfo_path(root):
    found = sorted(glob.glob(os.path.join(glob.escape(root), "data", "*.metainfo.xml")))
    if len(found) != 1:
        raise VersionError("expected one *.metainfo.xml file in data/, found %d" % len(found))
    return found[0]


def release_tag(text):
    tags = list(RELEASE_TAG.finditer(text))
    if len(tags) != 1:
        raise VersionError("metainfo must have exactly one <release> element, found %d" % len(tags))
    return tags[0]


def release_attribute(tag, name):
    found = re.search(r'\s' + name + r'[ \t\r\n]*=[ \t\r\n]*"([^"]*)"', tag.group(0))
    if found is None:
        raise VersionError("<release> has no %s attribute" % name)
    return tag.start() + found.start(1), tag.start() + found.end(1), found.group(1)


def parse_version(text, what):
    # Digits only, no leading zeros, exactly three parts. [0-9] rather than \d, which also matches other scripts' digits.
    if not re.fullmatch(STRICT_VERSION, text):
        raise VersionError("%s %r is not X.Y.Z" % (what, text))
    return tuple(int(part) for part in text.split("."))


def next_version(current, target):
    major, minor, patch = parse_version(current, "workspace version")
    if target == "patch":
        return "%d.%d.%d" % (major, minor, patch + 1)
    if target == "minor":
        return "%d.%d.0" % (major, minor + 1)
    if re.fullmatch(STRICT_VERSION, target):
        return target
    raise VersionError("expected patch, minor or an exact X.Y.Z version, got %r" % target)


def checked_date(date):
    if not re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", date):
        raise VersionError("date %r is not YYYY-MM-DD" % date)
    try:
        datetime.date(*(int(part) for part in date.split("-")))
    except ValueError:
        raise VersionError("date %r is not a real calendar date" % date)
    return date


def bump(root, target, date):
    cargo_path = os.path.join(root, "Cargo.toml")
    cargo = read(cargo_path)
    v_start, v_end, current = workspace_version(cargo)
    new = next_version(current, target)

    lock_path = os.path.join(root, "Cargo.lock")
    lock = read(lock_path)
    lock_edits = []
    for member in workspace_members(cargo):
        start, end, _ = lock_entry(lock, package_name(root, member))
        lock_edits.append((start, end, new))

    meta_path = metainfo_path(root)
    meta = read(meta_path)
    tag = release_tag(meta)
    date = checked_date(date) if date is not None else datetime.date.today().isoformat()
    rel_start, rel_end, _ = release_attribute(tag, "version")
    date_start, date_end, _ = release_attribute(tag, "date")
    meta_edits = [(rel_start, rel_end, new), (date_start, date_end, date)]

    new_cargo = apply_edits(cargo, [(v_start, v_end, new)])
    new_lock = apply_edits(lock, lock_edits)
    new_meta = apply_edits(meta, meta_edits)
    new_meta = new_meta.replace("/releases/tag/v" + current + "</url>", "/releases/tag/v" + new + "</url>")
    write(cargo_path, new_cargo)
    write(lock_path, new_lock)
    write(meta_path, new_meta)
    return "%s -> %s" % (current, new)


def base_cargo(root, base):
    try:
        found = subprocess.run(
            ["git", "-C", root, "show", base + ":Cargo.toml"],
            capture_output=True,
            text=True,
            check=True,
        )
    except subprocess.CalledProcessError as error:
        raise VersionError("cannot read Cargo.toml at %s: %s" % (base, " ".join(error.stderr.split())))
    return found.stdout


def check(root, base=None):
    cargo = read(os.path.join(root, "Cargo.toml"))
    reference = workspace_version(cargo)[2]
    lock = read(os.path.join(root, "Cargo.lock"))
    problems = []
    for member in workspace_members(cargo):
        name = package_name(root, member)
        found = lock_matches(lock, name)
        if len(found) != 1:
            problems.append("Cargo.lock has %d entries for %s, expected one" % (len(found), name))
        elif found[0].group(1) != reference:
            problems.append("Cargo.lock entry %s is %s, but Cargo.toml says %s" % (name, found[0].group(1), reference))
    release = release_attribute(release_tag(read(metainfo_path(root))), "version")[2]
    if release != reference:
        problems.append("metainfo release is %s, but Cargo.toml says %s" % (release, reference))
    summary = "version %s is consistent" % reference
    if base is not None:
        previous = workspace_version(base_cargo(root, base))[2]
        if parse_version(reference, "workspace version") <= parse_version(previous, "base workspace version"):
            problems.append("version %s is not higher than the base version %s" % (reference, previous))
        summary += " and higher than the base version %s" % previous
    return problems, summary


def parse_arguments(argv):
    parser = Parser(description="Bump or check the Flywheel version in Cargo.toml, Cargo.lock and the metainfo file.")
    commands = parser.add_subparsers(dest="command")
    commands.required = True
    bump_parser = commands.add_parser("bump", help="raise the version in every place")
    bump_parser.add_argument("target", help="patch, minor, or an exact X.Y.Z version")
    bump_parser.add_argument("--date", help="release date as YYYY-MM-DD (default: today)")
    bump_parser.add_argument("--root", default=ROOT, help="repository root (default: the parent of dev/)")
    check_parser = commands.add_parser("check", help="fail unless the places agree")
    check_parser.add_argument("--base", help="fail unless the version is higher than the one in this git revision's Cargo.toml")
    check_parser.add_argument("--root", default=ROOT, help="repository root (default: the parent of dev/)")
    return parser.parse_args(argv)


def main(argv=None):
    args = parse_arguments(argv)
    try:
        if args.command == "bump":
            print(bump(os.path.abspath(args.root), args.target, args.date))
            return 0
        problems, summary = check(os.path.abspath(args.root), args.base)
        for problem in problems:
            sys.stderr.write("error: %s\n" % problem)
        if problems:
            return 1
        print(summary)
        return 0
    except (VersionError, OSError, UnicodeDecodeError) as error:
        sys.stderr.write("error: %s\n" % error)
        return 1


if __name__ == "__main__":
    sys.exit(main())
