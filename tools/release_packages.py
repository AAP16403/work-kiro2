"""Package and verify the pair of downloads served by the PLOUTO website."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tomllib
import zipfile


ROOT = Path(__file__).resolve().parents[1]
WINDOWS = "Plouto_for_friend.zip"
ANDROID = "app-debug.apk"


def release_info():
    cargo = (ROOT / "plouto_rs/Cargo.toml").read_text(encoding="utf-8")
    version = tomllib.loads(cargo)["package"]["version"]
    if not re.fullmatch(r"(?:0|[1-9][0-9]{0,3})\.(?:0|[1-9][0-9]{0,2})\.(?:0|[1-9][0-9]{0,2})", version):
        raise ValueError(f"Invalid PLOUTO release version: {version}")
    major, minor, patch = map(int, version.split("."))
    if major >= 2100 or major + minor + patch == 0:
        raise ValueError(f"Version is outside the Android version code range: {version}")
    source = (ROOT / "plouto_rs/src/sim/replay.rs").read_text(encoding="utf-8")
    rules = int(re.search(r"(?m)^pub const SIMULATION_RULES_VERSION: u32 = (\d+);$", source)[1])
    return version, rules, major * 1_000_000 + minor * 1000 + patch


def package_windows(executable, output):
    version, rules, _ = release_info()
    identity = subprocess.check_output([str(executable.resolve()), "--version"], text=True).strip()
    if identity != f"PLOUTO {version} (rules {rules})":
        raise ValueError(f"Unexpected Windows executable version: {identity}")
    binary = executable.read_bytes()
    manifest = {
        "releaseVersion": version,
        "simulationRulesVersion": rules,
        "sourceRevision": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "executableSha256": hashlib.sha256(binary).hexdigest(),
    }
    output.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output / WINDOWS, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=5) as archive:
        archive.writestr("Plouto.exe", binary)
        archive.writestr("MANIFEST.json", json.dumps(manifest, indent=2) + "\n")
        archive.writestr("README.txt", identity + "\n\nExtract the entire ZIP and open Plouto.exe.\n")
        for asset in sorted((ROOT / "assets").rglob("*")):
            if asset.is_file():
                archive.write(asset, asset.relative_to(ROOT).as_posix())


def verify_android(apk, aapt, apksigner, certificate):
    version, _, code = release_info()
    badging = subprocess.check_output([aapt, "dump", "badging", str(apk)], text=True, encoding="utf-8")
    package = f"package: name='com.plouto.stellarsurvival' versionCode='{code}' versionName='{version}'"
    if not badging.startswith(package + " "):
        raise ValueError(f"Unexpected APK identity: {badging.splitlines()[0]}")
    verified = subprocess.check_output([apksigner, "verify", "--print-certs", str(apk)], text=True)
    signers = re.findall(r"(?m)^Signer #\d+ certificate SHA-256 digest: ([a-f0-9]{64})$", verified)
    if signers != [certificate.lower()]:
        raise ValueError("The APK is signed with a different certificate than the public Android preview.")


def verify_pair(directory):
    version, rules, _ = release_info()
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    with zipfile.ZipFile(directory / WINDOWS) as windows, zipfile.ZipFile(directory / ANDROID) as android:
        if windows.testzip() or android.testzip():
            raise ValueError("A package contains a corrupt ZIP entry.")
        manifest = json.loads(windows.read("MANIFEST.json"))
        if (manifest["releaseVersion"], manifest["simulationRulesVersion"], manifest["sourceRevision"]) != (version, rules, revision):
            raise ValueError("The Windows package belongs to a different release or checkout.")
        if hashlib.sha256(windows.read("Plouto.exe")).hexdigest() != manifest["executableSha256"]:
            raise ValueError("The Windows executable does not match its manifest.")
        abis = {path.split("/")[1] for path in android.namelist() if path.endswith("/libplouto_rs.so")}
        if abis != {"arm64-v8a", "x86_64"}:
            raise ValueError(f"Unexpected Android ABIs: {abis}")
        windows_paths = {path for path in windows.namelist() if path.startswith("assets/") and not path.startswith("assets/audio/")}
        android_paths = {path.removeprefix("assets/plouto/") for path in android.namelist() if path.startswith("assets/plouto/assets/")}
        if not windows_paths or windows_paths != android_paths:
            raise ValueError("Windows and Android have different shared asset lists.")
        for path in sorted(windows_paths):
            if windows.read(path) != android.read(f"assets/plouto/{path}"):
                raise ValueError(f"Shared asset differs between packages: {path}")
    print(f"Verified PLOUTO {version}, rules {rules}, with {len(windows_paths)} identical shared assets.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("identify")
    windows_parser = commands.add_parser("windows")
    windows_parser.add_argument("executable", type=Path)
    windows_parser.add_argument("output", type=Path)
    android_parser = commands.add_parser("verify-android")
    android_parser.add_argument("apk", type=Path)
    android_parser.add_argument("aapt")
    android_parser.add_argument("apksigner")
    android_parser.add_argument("certificate")
    verify_parser = commands.add_parser("verify-pair")
    verify_parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    match args.command:
        case "identify":
            print(*release_info())
        case "windows":
            package_windows(args.executable, args.output)
        case "verify-android":
            verify_android(args.apk, args.aapt, args.apksigner, args.certificate)
        case "verify-pair":
            verify_pair(args.directory)
