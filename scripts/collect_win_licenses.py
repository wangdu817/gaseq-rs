"""Generate the initial W1 license inventory from local qualification evidence (Python 3.11+)."""
import argparse
import hashlib
import json
from pathlib import Path
import tomllib


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def code(text):
    return chr(96) + str(text).replace("|", r"\|") + chr(96)


def licenses(root):
    return sorted(path for path in root.rglob("*") if path.is_file() and (
        path.name.lower().startswith(("license", "licence", "copying", "notice", "copyright"))
        or "licenses" in path.relative_to(root).parts
    ))


def evidence_files(files, root):
    return "<br>".join(f"{code(path.relative_to(root).as_posix())} {code(digest(path))}" for path in files) or "HOLD"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo-home", type=Path, required=True)
    parser.add_argument("--conda-cache", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    evidence = root / "evidence/w1"
    receipt = read_json(evidence / "offline_smoke_receipt.json")
    manifest = read_json(evidence / "conda_ct32_win_manifest.json")
    if receipt["status"] != "PASS":
        raise ValueError("inventory requires a passing staging receipt")
    sdk = Path(manifest["prefix"])
    records = [read_json(sdk / "conda-meta" / item["conda_meta"]) for item in manifest["packages"]]

    rows = [
        "# W1-T1 初版依赖与许可清册", "",
        "**G1-license-inventory · HOLD（发布许可复核）**。清册覆盖实际 staging DLL、进程实载模块和 Cargo.lock。项目源码声明见 ../../LICENSE。",
        "", "## 实际 staging 文件", "",
        "| 文件 | 来源 / 实际包 | SHA-256 | 包声明许可 | 复核 |",
        "|---|---|---|---|---|",
    ]
    owners = {}
    for item in receipt["staged_files"]:
        source = Path(item["source"])
        if source.suffix.lower() == ".exe":
            owner, license_label, hold = "gaseq-shell / Release", "BSD-3-Clause；含 Rust 依赖", "HOLD 汇总通知"
        else:
            path = source.relative_to(sdk).as_posix()
            record, = (row for row in records if path in row["files"])
            owner = f"{record['name']} {record['version']} {record['build']}"
            license_label = record.get("license") or "HOLD 未知"
            owners[owner] = record
            hold = "HOLD 审核实际许可文本与通知"
        rows.append(f"| {code(item['name'])} | {code(source)}<br>{owner} | {code(item['sha256'])} | {license_label} | {hold} |")

    rows += ["", "## Conda 包许可文本证据", "",
             "对照 conda 包缓存中的 info/licenses 文件，记录相对路径与 SHA-256。", "",
             "| 包 | 许可文本路径与 SHA-256 |", "|---|---|"]
    for label, record in sorted(owners.items()):
        cache = args.conda_cache / record["fn"].removesuffix(".conda").removesuffix(".tar.bz2")
        files = evidence_files(licenses(cache / "info/licenses"), cache)
        rows.append(f"| {label} | {files} |")

    staged = {item["name"].lower() for item in receipt["staged_files"]}
    system = [item for item in receipt["loaded_modules"] if item["name"].lower() not in staged]
    rows += ["", "## 实载 Windows 系统模块", "",
             f"共 {len(receipt['loaded_modules'])} 个加载模块。表中其余 {len(system)} 项来自证据所列系统目录。",
             "", "| 文件 | 路径 | SHA-256 |",
             "|---|---|---|"]
    for module in sorted(system, key=lambda item: item["name"].lower()):
        rows.append(f"| {code(module['name'])} | {code(module['path'])} | {code(module['sha256'])} |")

    rows += ["", "## Cargo.lock 全量依赖", "",
             "含构建期、其他目标和仅锁定的依赖。许可表达式来自精确版本 Cargo.toml，crate 归档 SHA-256 与 Cargo.lock 核对。",
             "", "| crate | 版本 | Cargo.toml 声明 | 归档 SHA-256 |",
             "|---|---|---|---|"]
    locked = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))["package"]
    for package in locked:
        name, version = package["name"], package["version"]
        if "source" not in package:
            label, sha = "BSD-3-Clause（工作区）", "工作区源码"
        else:
            sha = package["checksum"]
            dist = f"{name}-{version}"
            archive, = (args.cargo_home / "registry/cache").glob(f"*/{dist}.crate")
            source, = (args.cargo_home / "registry/src").glob(f"*/{dist}/Cargo.toml")
            if digest(archive) != sha:
                raise ValueError(f"Cargo archive hash mismatch: {dist}")
            license_metadata = tomllib.loads(source.read_text(encoding="utf-8"))["package"]
            label = license_metadata.get("license") or license_metadata.get("license-file") or "HOLD 未知"
        label = label.replace("|", r"\|")
        rows.append(f"| {name} | {version} | {label} | {code(sha)} |")
    rows += [
        "", "## 待复核义务", "",
        "- HOLD · VC/UCRT。冒烟使用 System32 的已安装运行时。发布需复核适用 VS 授权、对应架构与 REDIST 清单，然后决定发布布局。[Microsoft Visual C++ 再分发](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170)",
        "- HOLD · dbgeng.dll。Windows 当前通过 System32 提供。需核对受支持 Windows 镜像的可用性及是否有权附带所选调试组件。",
        "- HOLD · HDF5、OpenBLAS/LAPACK、SUNDIALS、OpenSSL/ICU 等。逐包复核附带文本、版本、传递组件、版权声明与通知。包字段提供索引，发布需逐件签收。",
        "- HOLD · Rust。核对最终嵌入依赖、链接方式、可选许可选项以及第三方通知及必要的源码义务。",
    ]
    (evidence / "license_inventory.md").write_text("\n".join(rows) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
