"""archive.py <file.zip> <directory>: the names in an archive whose contents are the same
as the files of the directory."""
import json
import pathlib
import sys
import zipfile

with zipfile.ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    names = z.namelist()
    assert len(names) == len(set(names))
    # The oldest date there is: the archive must not depend on the day.
    assert all(i.date_time == (1980, 1, 1, 0, 0, 0) for i in z.infolist())
    for name in names:
        assert z.read(name) == (pathlib.Path(sys.argv[2]) / name).read_bytes(), name
print(json.dumps(sorted(names)))
