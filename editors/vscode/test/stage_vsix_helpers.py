"""Stage the native helpers from a FerroUI VSIX for an editor-only replay."""

import argparse
import shutil
import xml.etree.ElementTree as ET
from pathlib import Path
from zipfile import BadZipFile, ZipFile


def stage_helpers(vsix: Path, directory: Path, target: str) -> None:
    suffix = ".exe" if target.startswith("win32-") else ""
    names = [name + suffix for name in ("ferroui-xaml-lsp", "ferroui-designer-preview")]
    with ZipFile(vsix) as archive:
        manifest = ET.fromstring(archive.read("extension.vsixmanifest"))
        identity = manifest.find("./{*}Metadata/{*}Identity")
        if identity is None or identity.get("Id") != "ferroui" or identity.get("Publisher") != "FerroUI":
            raise ValueError("The retained archive is not a FerroUI VSIX.")
        if identity.get("TargetPlatform") != target:
            raise ValueError(f"Expected a VSIX for {target}, found {identity.get('TargetPlatform')}.")

        helpers = []
        for name in names:
            matches = [info for info in archive.infolist() if info.filename == f"extension/bin/{name}"]
            if len(matches) != 1 or not matches[0].file_size:
                raise ValueError(f"Expected exactly one nonempty native helper named {name}.")
            helpers.append((name, matches[0]))

        directory.mkdir()
        for name, info in helpers:
            with archive.open(info) as source, (directory / name).open("xb") as output:
                shutil.copyfileobj(source, output)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("vsix", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument("target")
    args = parser.parse_args()
    try:
        stage_helpers(args.vsix, args.directory, args.target)
    except (BadZipFile, ET.ParseError, KeyError, OSError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
