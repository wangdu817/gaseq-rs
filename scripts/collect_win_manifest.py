"""Bind the isolated Conda environment, archives and optional source fallback."""
import argparse
import hashlib
import json
from pathlib import Path

LOCK = {
    "libcantera": ("h0728cb6_0", "0cfe977dafd292b0ebce93e9263449564de8d70b3d579da1af20991d4e0da85a"),
    "libcantera-devel": ("h088445d_0", "ee1c7f401ecf09f10ebc977e23b194b6efe8d47e3a48006df2942fee0713f30b"),
}
FILES = {
    "Library/bin/cantera_shared.dll": "libcantera",
    "Library/lib/cantera_shared.lib": "libcantera-devel",
    "Library/include/cantera/base/config.h": "libcantera-devel",
}
SOURCE_SHA = "f01e25e33f9d5e37db7ababe5af36b60caabff52dba04bb221d53e44735f60ec"
TAG_COMMIT = "4a8358eb80cfeb50474386b5f9ec0b3a83519889"


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            sha.update(block)
    return sha.hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def check(condition, message):
    if not condition:
        raise ValueError(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("prefix", type=Path)
    parser.add_argument("cache", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--source", type=Path)
    args = parser.parse_args()
    packages = []
    records = {}
    for meta in sorted((args.prefix / "conda-meta").glob("*.json")):
        data = load(meta)
        name = data["name"]
        archive = args.cache / data["fn"]
        actual = digest(archive)
        check(actual == data["sha256"], f"archive hash differs from conda-meta: {archive}")
        check(data["url"] == f"https://conda.anaconda.org/conda-forge/{data['subdir']}/{data['fn']}",
              f"unexpected channel for {name}")
        if name in LOCK:
            build, expected = LOCK[name]
            check((data["subdir"], data["version"], data["build"], actual)
                  == ("win-64", "3.2.0", build, expected), f"locked package mismatch: {name}")
        records[name] = data
        packages.append({
            **{key: data.get(key) for key in (
                "name", "version", "build", "build_number", "subdir", "fn", "url",
                "sha256", "md5", "depends", "constrains", "license", "license_family",
            )},
            "conda_meta": meta.name, "conda_meta_sha256": digest(meta),
            "archive": str(archive), "archive_sha256": actual,
        })
    check(LOCK.keys() <= records.keys(), "missing pinned Cantera packages")
    files = []
    for relative, owner in FILES.items():
        actual = digest(args.prefix / relative)
        entry, = (item for item in records[owner]["paths_data"]["paths"] if item["_path"] == relative)
        expected = entry.get("sha256_in_prefix") or entry["sha256"]
        check(actual == expected, f"installed hash mismatch: {relative}")
        files.append({"path": relative, "owner": owner, "sha256": actual, "conda_meta_entry": entry})

    result = {"prefix": str(args.prefix), "packages": packages, "sdk_files": files}
    if args.source:
        source_actual = digest(args.source)
        recipe = args.cache / "libcantera-3.2.0-h0728cb6_0/info/recipe/meta.yaml"
        text = recipe.read_text(encoding="utf-8")
        check(f"sha256: {SOURCE_SHA}" in text and "Cantera/cantera/archive/v3.2.0.tar.gz" in text,
              "pinned runtime archive recipe does not identify the source")
        check(source_actual == SOURCE_SHA, "Cantera v3.2.0 source archive hash mismatch")
        result["cantera_source_fallback"] = {
            "source_url": "https://codeload.github.com/Cantera/cantera/tar.gz/refs/tags/v3.2.0",
            "archive": str(args.source), "archive_sha256": source_actual,
            "upstream_release_commit": TAG_COMMIT,
            "conda_runtime_archive_sha256": LOCK["libcantera"][1],
            "embedded_build_recipe": str(recipe), "build_recipe_sha256": digest(recipe),
        }
    args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
