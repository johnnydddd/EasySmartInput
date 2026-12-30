"""Generate MSI directories and file components for the verified payload."""
import sys
from pathlib import Path
import xml.etree.ElementTree as ET

source, output = map(Path, sys.argv[1:])
if not (source / "dictionaries/domains.bin").is_file():
    raise SystemExit("Missing packaged dictionaries")

wix = ET.Element("Wix", xmlns="http://wixtoolset.org/schemas/v4/wxs")
fragment = ET.SubElement(wix, "Fragment")
root = ET.SubElement(fragment, "DirectoryRef", Id="VersionFolder")
components = ET.SubElement(fragment, "ComponentGroup", Id="Resources")


def add(folder, parent, identifier):
    directory = ET.SubElement(parent, "Directory", Id=identifier, Name=folder.name)
    for index, entry in enumerate(sorted(folder.iterdir())):
        child = f"{identifier}_{index}"
        if entry.is_dir():
            add(entry, directory, child)
        elif entry.is_file():
            component = ET.SubElement(directory, "Component", Id=child, Guid="*")
            ET.SubElement(component, "File", Source=str(entry.resolve()), KeyPath="yes")
            ET.SubElement(components, "ComponentRef", Id=child)


add(source.resolve(), root, "PackagedResources")
ET.ElementTree(wix).write(output, encoding="utf-8", xml_declaration=True)
