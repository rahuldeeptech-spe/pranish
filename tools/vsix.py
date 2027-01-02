import json
import sys
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

root = Path(__file__).resolve().parent.parent / "editors" / "vscode"
package = json.loads((root / "package.json").read_text())
name, version = package["name"], package["version"]
target = Path(sys.argv[1]) if len(sys.argv) > 1 else root / f"{name}-{version}.vsix"

manifest = f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="{name}" Version="{version}" Publisher="{package["publisher"]}"/>
    <DisplayName>{escape(package["displayName"])}</DisplayName>
    <Description>{escape(package["description"])}</Description>
    <Categories>Programming Languages</Categories>
    <Properties><Property Id="Microsoft.VisualStudio.Code.Engine" Value="{package["engines"]["vscode"]}"/></Properties>
  </Metadata>
  <Installation><InstallationTarget Id="Microsoft.VisualStudio.Code"/></Installation>
  <Dependencies/>
  <Assets><Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/></Assets>
</PackageManifest>
"""

types = """<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".js" ContentType="application/javascript"/>
  <Default Extension=".md" ContentType="text/markdown"/>
  <Default Extension=".py" ContentType="text/x-python"/>
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
</Types>
"""

with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as out:
    out.writestr("extension.vsixmanifest", manifest)
    out.writestr("[Content_Types].xml", types)
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root)
        if path.is_file() and path.suffix != ".vsix" and path.name not in ("test.js", "debug_session.js") and not path.name.startswith(("._", ".DS_Store")):
            out.write(path, f"extension/{relative.as_posix()}")
print(f"wrote {target}")
