import hashlib
import json
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET

from PIL import Image

root = Path(__file__).resolve().parent.parent.parent / "evidence" / "w2"
results = {}
for candidate in ("tauri", "egui"):
    try:
        svg = root / f"{candidate}_sweep.svg"
        png = root / f"{candidate}_sweep.png"
        text = svg.read_text(encoding="utf-8")
        parsed = ET.fromstring(text)
        tags = [node.tag.split("}")[-1] for node in parsed.iter()]
        visible = " ".join(parsed.itertext())
        paths = [n.attrib.get("d","") for n in parsed.iter() if n.tag.split("}")[-1]=="path"]
        assert all(label in visible for label in ("SAMPLE","T (K)","X_OH (-)","Point")), visible
        assert "path" in tags and "text" in tags
        assert not {"image","foreignObject"}.intersection(tags) and not re.search("data:image",text,re.I)
        # A long path with three move commands is the OH curve split by two invalid ranges.
        gaps = [len(re.findall(r"[Mm]", p))-1 for p in paths if len(p)>1000]
        assert 2 in gaps, gaps
        with Image.open(png) as raster:
            size = raster.size
            assert raster.format=="PNG" and size[0]>=2400 and size[1]>=1600
            raster.load()
            assert len(raster.getcolors(128))>8 if raster.getcolors(128) else True
        results[candidate] = {"status":"PASS", "png_size":size, "paths":tags.count("path"),
            "texts":tags.count("text"),"image_elements":tags.count("image"),"long_path_discontinuities":gaps,
            "artifacts":{p.name:{"bytes":p.stat().st_size, "sha256":hashlib.sha256(p.read_bytes()).hexdigest()} for p in (svg,png)}}
    except (OSError,ValueError,AssertionError,ET.ParseError) as error:
        results[candidate] = {"status":"FAIL","error":str(error)}
print(json.dumps(results,indent=2))
(root/"export_validation.json").write_text(json.dumps(results,indent=2),encoding="utf-8")
sys.exit(any(row["status"]!="PASS" for row in results.values()))
