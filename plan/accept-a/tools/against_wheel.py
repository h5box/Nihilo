"""Compares the installed files with the published wheel: byte by byte, both ways."""
import hashlib, pathlib, sys, zipfile
site, wheels = pathlib.Path(sys.argv[1]), sys.argv[2:]
bad = 0
for w in wheels:
    z = zipfile.ZipFile(w); same = diff = miss = 0; names = set()
    for i in z.infolist():
        if i.is_dir(): continue
        names.add(i.filename)
        f = site / i.filename
        if not f.exists(): miss += 1; print("not installed", i.filename); continue
        if f.read_bytes() == z.read(i): same += 1
        elif i.filename.endswith("RECORD"):
            a = set(z.read(i).decode().splitlines()); b = set(f.read_text().splitlines())
            print("RECORD: lines only in the wheel", sorted(a-b)[:4], "| only installed", len(b-a), sorted(b-a)[:3])
        else: diff += 1; print("DIFFERS", i.filename)
    tops = {n.split("/")[0] for n in names}
    extra = [str(f.relative_to(site)) for t in tops for f in (site/t).rglob("*") if f.is_file() and str(f.relative_to(site)) not in names and f.suffix != ".pyc"]
    print(pathlib.Path(w).name, hashlib.sha256(open(w,"rb").read()).hexdigest(), f": {same} same, {diff} differ, {miss} not installed, extra {extra}")
    bad += diff + miss
sys.exit(bool(bad))
