"""Writes the file installed copies look at for updates. Usage: latest.py <folder with .sig files> <owner/repository> <tag>"""
import datetime, json, pathlib, sys, urllib.parse

folder, repo, tag = sys.argv[1:4]
KINDS = {"-setup.exe": "windows-x86_64", ".app.tar.gz": "darwin-aarch64", ".AppImage": "linux-x86_64", ".apk": "android-aarch64"}
platforms = {}
for sig in sorted(pathlib.Path(folder).glob("*.sig")):
    name = sig.name[:-4]
    for end, platform in KINDS.items():
        if name.endswith(end):
            platforms[platform] = {"signature": sig.read_text().strip(), "url": f"https://github.com/{repo}/releases/download/{tag}/{urllib.parse.quote(name)}"}
if not platforms:
    sys.exit("no signatures found")
now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
json.dump({"version": tag.removeprefix("v"), "notes": "", "pub_date": now, "platforms": platforms}, sys.stdout, indent=2)
