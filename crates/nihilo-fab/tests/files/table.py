"""Prints CSV files as Python reads them: for every file a list of rows."""
import csv
import json
import sys

files = []
for name in sys.argv[1:]:
    with open(name, encoding="utf-8", newline="") as f:
        files.append(list(csv.reader(f, strict=True)))
print(json.dumps(files))
