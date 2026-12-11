"""Compare compiled RoomDef/BuildingDef queries with independent rectangle geometry."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import sys

TOOLS_ROOT = Path(__file__).resolve().parents[1]
if str(TOOLS_ROOT) not in sys.path:
    sys.path.insert(0, str(TOOLS_ROOT))
from common.proc_guard import run_bounded


def fixture():
    # Synthetic tile coordinates. No installed rooms, records or maps are inputs.
    shapes = [
        ("ward", 0, False, [(-9,-7,6,3),(-5,-7,5,3),(-5,-7,5,3)]),
        ("exam", 0, False, [(3,-7,5,3)]),
        ("hall", 0, False, [(-9,-4,2,6),(-7,0,15,2),(6,-4,2,5)]),
        ("central", 1, False, [(-6,-4,3,6),(-3,-1,7,3)]),
        ("upper", 2, False, [(-9,-7,6,3),(3,-7,5,3)]),
        ("basement", -1, False, [(-9,-7,2,2)]),
        ("emptyoutside", 0, True, [(0,-4,5,4),(8,-1,4,2)]),
    ]
    rooms = [dict(name=name,level=level,outside=outside,rectangles=[
        dict(x=x,y=y,width=w,height=h) for x,y,w,h in rects]) for name,level,outside,rects in shapes]
    queries = []
    def ask(op, room, *args):
        key = "building" if room is None else rooms[room]["name"]
        label = ".".join(map(str,(key,op,*args)))
        queries.append(dict(id=label,op=op,room=room,args=args))
    points = [(-10,-7),(-9,-7),(-6,-6),(-5,-6),(-3,-7),(0,-7),(3,-5),(7,-4),(8,-3),
              (-9,-4),(-7,-4),(0,-2),(1,-1),(2,-4),(7,1),(8,2),(10,0),(-4,1)]
    clips = [(-9,-7,1,1),(-9,-7,17,9),(-5,-6,2,2),(0,-7,3,3),(0,-4,3,3),(0,-4,1,1),
             (8,-4,2,2),(-7,-4,1,1),(3,-7,1,3),(6,1,3,3),(-10,-8,1,1),(8,2,1,1)]
    floors = [-2,-1,0,1,2,3,99]
    for i in [None,*range(len(rooms))]:
        ask("bounds",i)
        ask("listed_area",i)
        if i is None:
            for z in floors: ask("union",i,z)
        else:
            ask("union",i,rooms[i]["level"])
        for x,y in points:
            if i is not None: ask("contains",i,x,y)
            for z in floors:
                ask("inside",i,x,y,z)
                if i is not None: ask("rect_index",i,x,y,z)
        for clip in clips:
            if i is None:
                for z in floors: ask("intersects",i,*clip,z)
            else:
                for op in ("adjacent","intersects","overlap_bits"): ask(op,i,*clip)
    return {"rooms":rooms, "queries":queries}


def observations(output):
    rows = {}
    for line in output.splitlines():
        if line.startswith("OBS "):
            _, key, value = line.split()
            if key in rows: raise ValueError(f"duplicate observation {key}")
            rows[key] = value
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    installation = args.installation.resolve()
    jar = installation/"projectzomboid.jar"
    java = installation/"jre64/bin"/("java.exe" if os.name=="nt" else "java")
    dest = args.output.resolve()
    classes = dest/"classes"
    classes.mkdir(parents=True,exist_ok=True)
    source = root/"tools/reference_harness/CampusGeometryProbe.java"
    run_bounded(["javac","-encoding","UTF-8","-d",str(classes),str(source)],timeout_s=120,cwd=dest,check=True)
    f = fixture()
    (dest/"synthetic.json").write_text(json.dumps(f,indent=2)+"\n")
    commands = []
    for room in f["rooms"]:
        values = [v for r in room["rectangles"] for v in (r["x"],r["y"],r["width"],r["height"])]
        commands.append(" ".join(map(str,("ROOM",room["name"],room["level"],"outside" if room["outside"] else "inside",*values))))
    commands.append("BUILD")
    for q in f["queries"]:
        commands.append(" ".join(map(str,("Q",q["id"],q["op"],q["room"] if q["room"] is not None else -1,*q["args"]))))
    reference=run_bounded([str(java),"--enable-native-access=ALL-UNNAMED","-cp",os.pathsep.join(map(str,(classes,jar))),"CampusGeometryProbe"],
        timeout_s=120,cwd=dest,input="\n".join(commands)+"\n",text=True,capture_output=True,check=True)
    rust=run_bounded(["cargo","run","--quiet","--locked","--release","-p","pz_formats","--example","campus_geometry"],
        timeout_s=240,cwd=root,input=json.dumps(f),text=True,capture_output=True,check=True)
    actual,expected=observations(reference.stdout),observations(rust.stdout)
    (dest/"java-observations.txt").write_text(reference.stdout)
    (dest/"rust-observations.txt").write_text(rust.stdout)
    ids={q["id"] for q in f["queries"]}
    mismatches={k:{"java":actual.get(k),"rust":expected.get(k)} for k in sorted(ids|actual.keys()|expected.keys())
        if k not in ids or k not in actual or k not in expected or actual[k]!=expected[k]}
    with jar.open("rb") as data: jar_hash=hashlib.file_digest(data,"sha256").hexdigest()
    summary={"jarSha256":jar_hash, "syntheticRooms":len(f["rooms"]), "uniqueQueries":len(ids),
        "javaObservations":len(actual), "rustObservations":len(expected), "matched":len(ids)-len(mismatches),
        "methodCounts":dict(Counter(q["op"] for q in f["queries"])), "mismatchCount":len(mismatches),
        "mismatches":mismatches}
    (dest/"summary.json").write_text(json.dumps(summary,indent=2)+"\n")
    print(json.dumps({k:v for k,v in summary.items() if k!="mismatches"},indent=2))
    if mismatches: raise SystemExit(f"see {dest/'summary.json'}")


if __name__=="__main__":
    main()

