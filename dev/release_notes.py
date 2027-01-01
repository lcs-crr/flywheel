"""Add the pull request title to the build copy of the AppStream release."""

import json
import os
from pathlib import Path
from urllib.request import Request, urlopen
from xml.sax.saxutils import escape

from version import ROOT, metainfo_path, release_tag


def titles():
    if os.environ["GITHUB_EVENT_NAME"] == "pull_request":
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
        return [event["pull_request"]["title"]]

    repo = os.environ["GITHUB_REPOSITORY"]
    sha = os.environ["GITHUB_SHA"]
    request = Request(
        f"https://api.github.com/repos/{repo}/commits/{sha}/pulls",
        headers={"Authorization": "Bearer " + os.environ["GH_TOKEN"]},
    )
    with urlopen(request, timeout=30) as response:
        pulls = json.load(response)
    return [pr["title"] for pr in pulls if pr["merged_at"] and pr["base"]["ref"] == "main"]


def main():
    path = Path(metainfo_path(ROOT))
    xml = path.read_text()
    notes = titles()
    if notes:
        start = release_tag(xml).end()
        paragraphs = "".join(f"\n        <p>{escape(title)}</p>" for title in notes)
        xml = xml[:start] + f"\n      <description>{paragraphs}\n      </description>" + xml[start:]
        path.write_text(xml)


if __name__ == "__main__":
    main()
