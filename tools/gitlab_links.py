#!/usr/bin/env python3
"""Give the files of a GitLab release the addresses the updater asks for.

    python3 tools/gitlab_links.py v2.1.2

A published release is copied to GitLab by another tool. EasyKey reads
/-/releases/<tag>/downloads/<file> there when GitHub does not answer, and
GitLab serves that address only if the link of the file names its path.
This waits for the copy, names the missing paths (needs GITLAB_TOKEN with
the `api` scope), then downloads every file as a person would and compares
it with SHA256SUMS.txt of the release on GitHub.
"""

import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

API = "https://gitlab.com/api/v4/projects/cino-group%2Feasykey/releases/"
PAGES = "https://gitlab.com/cino-group/easykey/-/releases/"
GITHUB = "https://github.com/iamcino/EasyKey/releases/download/"
SUMS = "SHA256SUMS.txt"
MANIFEST = "easykey-update.json"
WAIT_SECONDS = 30
WAIT_ROUNDS = 40


def request(url, token=None, form=None):
    data = urllib.parse.urlencode(form).encode() if form else None
    ask = urllib.request.Request(url, data=data, method="PUT" if form else "GET")
    if token:
        ask.add_header("PRIVATE-TOKEN", token)
    with urllib.request.urlopen(ask, timeout=120) as answer:
        return answer.read()


def fetch(url):
    """The file, or None if the host does not have it."""
    for left in (2, 1, 0):
        try:
            return request(url)
        except urllib.error.HTTPError as error:
            if error.code in (401, 403, 404):
                return None
            if not left:
                raise
        except OSError:
            if not left:
                raise
        time.sleep(5)


def released_files(sums):
    """Name and SHA-256 of what the release holds; the lines with a folder
    are the programs inside the installers."""
    lines = (line.split(None, 1) for line in sums.decode().splitlines() if line.strip())
    return {name.strip(): sha for sha, name in lines if "/" not in name}


def download_address(tag, name):
    return f"{PAGES}{tag}/downloads/{name}"


def changes(tag, links):
    """The links whose address is not the one the updater asks for."""
    return [
        # GitLab wants the name again, and forgets the type if it is left out.
        (link["id"], {
            "name": link["name"],
            "direct_asset_path": "/" + link["name"],
            "link_type": link.get("link_type", "other"),
        })
        for link in links
        if link["direct_asset_url"] != download_address(tag, link["name"])
    ]


def wait_for_links(tag, names):
    for round_ in range(WAIT_ROUNDS):
        if round_:
            time.sleep(WAIT_SECONDS)
        answer = fetch(f"{API}{tag}/assets/links?per_page=100")
        links = json.loads(answer) if answer else []
        if names <= {link["name"] for link in links}:
            return links
    sys.exit(f"GitLab does not have all files of {tag}")


def main(tag, token):
    sums = fetch(f"{GITHUB}{tag}/{SUMS}")
    if sums is None:
        sys.exit(f"GitHub has no published release {tag}")
    files = {**released_files(sums), SUMS: hashlib.sha256(sums).hexdigest()}

    for name in (MANIFEST, MANIFEST + ".sig"):
        if name not in files:
            sys.exit(f"{SUMS} does not list {name}")

    wrong = changes(tag, wait_for_links(tag, set(files)))
    if wrong and not token:
        sys.exit("GITLAB_TOKEN is not set, and these files have no address: "
                 + ", ".join(form["name"] for _, form in wrong))
    for number, form in wrong:
        try:
            request(f"{API}{tag}/assets/links/{number}", token, form)
        except urllib.error.HTTPError as error:
            sys.exit(f"GitLab refused the address of {form['name']}: {error.code}")
        print("named", form["name"])

    addresses = {download_address(tag, name): sha for name, sha in files.items()}
    for name in (MANIFEST, MANIFEST + ".sig"):
        addresses[f"{PAGES}permalink/latest/downloads/{name}"] = files[name]
    bad = 0
    for address, sha in addresses.items():
        body = fetch(address)
        right = body is not None and hashlib.sha256(body).hexdigest() == sha
        bad += not right
        print("ok   " if right else "WRONG", address)
    return 1 if bad else 0


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(main(sys.argv[1], os.environ.get("GITLAB_TOKEN", "").strip()))
