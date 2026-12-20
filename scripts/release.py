#!/usr/bin/env python3
"""用已校验的插件包生成 GitHub Release 下载表和 CPR 识别的摘要文件。"""

import argparse
import hashlib
from pathlib import Path
import re

from package import ROOT, TARGETS, archive_name, load_manifest, require


def prepare(directory, repository, tag):
    manifest = load_manifest()
    require(re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag), "正式版标签应为 vX.Y.Z")
    require(tag == "v" + manifest["version"], "标签与 plugin.json 版本不一致")
    archives = [directory / archive_name(manifest, target) for target in TARGETS]
    require(set(directory.glob("*.tar.gz")) == set(archives), "发布包缺失或混入其他版本")
    checksums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in archives)
    require(checksums == (directory / "SHA256SUMS").read_text(), "摘要清单与安装包不一致")
    (directory / "checksums.txt").write_text(checksums)

    base = f"https://github.com/{repository}/releases/download/{tag}"
    systems = {"linux": "Linux（glibc）", "macos": "macOS", "windows": "Windows"}
    cpus = {"x86_64": "x86_64 / AMD64", "aarch64": "ARM64 / AArch64"}
    lines = [
        f"适用范围为 codex-proxy-rs `{manifest['engines']['codex-proxy-rs']}`。按 **CPR 服务端或容器** 的平台选包。",
        "",
        f"- **GitHub** 填写 `{repository}`，标签填 `{tag}`，或留空查询最新稳定版。查询后选择对应的包。",
        "- **URL** 复制下表中的安装包链接，粘贴到「下载 URL」，选择「无需认证」。",
        "- **上传包** 点击下表链接下载，直接上传 `.tar.gz`，无需解压。请勿选择 Source code 源码包。",
        "",
        "| 系统 | 架构 | 安装包 |",
        "| --- | --- | --- |",
    ]
    notes = ROOT / "docs" / "releases" / f"{tag}.md"
    if notes.is_file():
        lines[:0] = [notes.read_text().strip(), "", "## 下载与安装", ""]
    for target, (system, arch) in TARGETS.items():
        name = archive_name(manifest, target)
        lines.append(f"| {systems[system]} | {cpus[arch]} | [{name}]({base}/{name}) |")
    lines.extend([
        "",
        f"[SHA-256 校验文件]({base}/checksums.txt) 中每行开头的 64 位摘要可填入「校验摘要」。"
        "插件以宿主身份运行，仅在信任来源并核对版本和摘要后确认安装。",
    ])
    (directory / "release.md").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repository")
    parser.add_argument("tag")
    parser.add_argument("--directory", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    prepare(args.directory, args.repository, args.tag)
