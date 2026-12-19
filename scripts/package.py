#!/usr/bin/env python3
"""用官方 cpr-plugin 按目标平台打包，再独立核对架构、清单与每一项摘要。"""

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import tarfile
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "x86_64-unknown-linux-gnu": ("linux", "x86_64"),
    "aarch64-unknown-linux-gnu": ("linux", "aarch64"),
    "x86_64-apple-darwin": ("macos", "x86_64"),
    "aarch64-apple-darwin": ("macos", "aarch64"),
    "x86_64-pc-windows-msvc": ("windows", "x86_64"),
    "aarch64-pc-windows-msvc": ("windows", "aarch64"),
}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check_binary(data, system, arch):
    arm = arch == "aarch64"
    if system == "windows":
        require(data[:2] == b"MZ", "缺少 DOS 头")
        offset = struct.unpack_from("<I", data, 60)[0]
        require(data[offset:offset+4] == b"PE\0\0", "缺少 PE 文件头")
        cpu = struct.unpack_from("<H", data, offset + 4)[0]
        require(cpu == (0xAA64 if arm else 0x8664), "Windows CPU 架构与包不符")
        require(struct.unpack_from("<H", data, offset + 24)[0] == 0x20B, "不是 PE32+")
    elif system == "linux":
        require(data[:6] == b"\x7fELF\x02\x01", "不是小端 ELF64")
        require(struct.unpack_from("<H", data, 18)[0] == (183 if arm else 62), "ELF CPU 架构与包不符")
    else:
        require(data[:4] == b"\xcf\xfa\xed\xfe", "不是 64 位 Mach-O")
        require(struct.unpack_from("<I", data, 4)[0] == (0x0100000C if arm else 0x01000007), "Mach-O CPU 架构与包不符")


def load_manifest():
    manifest = json.loads((ROOT / "plugin.json").read_text())
    version = manifest["version"]
    backend = tomllib.loads((ROOT / "backend/Cargo.toml").read_text())
    require(backend["package"]["version"] == version, "后端版本与 plugin.json 不一致")
    for path in ("frontend/package.json", "tests/package.json"):
        require(json.loads((ROOT / path).read_text())["version"] == version, f"{path} 版本与 plugin.json 不一致")
    return manifest


def archive_name(manifest, target):
    return f"{manifest['publisher']}.{manifest['name']}-{manifest['version']}-{target}.tar.gz"


def verify(archive, target, author):
    system, arch = TARGETS[target]
    require(archive.stat().st_size <= 32 * 1024 * 1024, "归档超过宿主容量")
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    line = checksum + "  " + archive.name
    require(Path(str(archive) + ".sha256").read_text().strip() == line, "包摘要校验失败")
    with tarfile.open(archive, mode="r:gz") as tar:
        entries = tar.getmembers()
        require(all(f.isfile() for f in entries), "仅允许普通文件")
        require(sum(f.size for f in entries) <= 128 * 1024 * 1024, "归档展开尺寸过大")
        require(len(set(f.name for f in entries)) == len(entries), "存在重复条目")
        files = {f.name: tar.extractfile(f).read() for f in entries}
        manifest = json.loads(files.pop("plugin.json"))
        for field in ("publisher", "name", "version", "engines", "manifestVersion", "runtime"):
            require(manifest[field] == author[field], f"包内 {field} 与 plugin.json 不一致")
        package = manifest["package"]
        require(package["target"] == {"os": system, "architecture": arch}, "平台映射错误")
        require(package["protocolVersion"] == 7, "不匹配的插件协议")
        main = manifest["main"]
        require(main == "bin/cpr-codex-iq" + (".exe" if system == "windows" else ""), "入口路径错误")
        require(tar.getmember(main).mode & 0o111, "缺少执行权限")
        require(set(files) == set(manifest["resources"]) | {main}, "制品中的资源不完整")
        require({p: hashlib.sha256(data).hexdigest() for p, data in files.items()} == package["files"], "条目校验失败")
        for path in manifest["resources"]:
            require(len(files[path]) <= 1024 * 1024, f"{path} 超出页面资源上限")
        html = files["web/index.html"].decode()
        require("app.js" in html and "app.css" in html and 'type="module"' not in html, "必须生成宿主支持的经典脚本入口")
        check_binary(files[main], system, arch)
    return line


def package_one(cli, downloads, output, target, author):
    manifest = author.copy()
    if TARGETS[target][0] == "windows":
        manifest["main"] += ".exe"
    binary = downloads / ("bin-" + target) / Path(manifest["main"]).name
    with tempfile.TemporaryDirectory() as temporary:
        staging = Path(temporary)
        for path in manifest["resources"]:
            dest = staging / path
            dest.parent.mkdir(exist_ok=True, parents=True)
            src = downloads / "page" / dest.name if path.startswith("web/") else ROOT / path
            shutil.copyfile(src, dest)
        source = staging / "plugin.json"
        source.write_text(json.dumps(manifest, ensure_ascii=False))
        subprocess.run([str(cli), "package", "--manifest", str(source), "--binary", str(binary),
                        "--target", target, "--output-dir", str(output)], check=True)
    return verify(output / archive_name(manifest, target), target, author)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--artifacts", required=True, type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    manifest = load_manifest()
    sums = [package_one(args.cli.resolve(), args.artifacts.resolve(), output, target, manifest) for target in TARGETS]
    (output / "SHA256SUMS").write_text("\n".join(sums) + "\n")


if __name__ == "__main__":
    main()
