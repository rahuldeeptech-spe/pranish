import json
import pathlib
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
EXT_DIR = ROOT / "editors" / "vscode-pranish"
OUT_VSIX = EXT_DIR / "pranish-0.2.0.vsix"

CONTENT_TYPES = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".js" ContentType="application/javascript"/>
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
</Types>
"""

MANIFEST = """<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="pranish" Version="0.2.0" Publisher="pranish-lang"/>
    <DisplayName>Pranish (.pn)</DisplayName>
    <Description xml:space="preserve">Pranish programming language support (English, Hindi, Sanskrit): syntax highlighting, LSP, run/test/format/REPL.</Description>
    <Categories>Programming Languages,Linters,Formatters</Categories>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
  </Assets>
</PackageManifest>
"""


def main():
    pkg = json.loads((EXT_DIR / "package.json").read_text(encoding="utf-8"))
    if pkg.get("name") != "pranish":
        raise SystemExit("invalid extension package.json")
    with zipfile.ZipFile(OUT_VSIX, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", CONTENT_TYPES)
        zf.writestr("extension.vsixmanifest", MANIFEST)
        for rel in (
            "package.json",
            "language-configuration.json",
            "extension.js",
            "syntaxes/pranish.tmLanguage.json",
        ):
            zf.write(EXT_DIR / rel, f"extension/{rel}")
    with zipfile.ZipFile(OUT_VSIX, "r") as zf:
        names = sorted(zf.namelist())
        if "extension/package.json" not in names or "extension.vsixmanifest" not in names:
            raise SystemExit("vsix verification failed")
    print(f"VSIX built and verified: {OUT_VSIX} ({OUT_VSIX.stat().st_size} bytes, {len(names)} entries)")


if __name__ == "__main__":
    main()
