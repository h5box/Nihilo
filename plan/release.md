# How a version goes out

The coordinator does this, and only after the owner of the project has said yes to this very version.

1. `main` holds a commit whose whole CI and whose Platforms run are green, `compare` too: the same commit.
2. `.github/release.md` is read again sentence by sentence: what the version can do, what nobody has tried, and the table of the systems. What
   has changed since the last version stands there, and how one moves on where docs/PROMISES.md promises a way.
3. The readmes: in "Quick start" and "Installation" the installers stand first, below:

       curl -fsSL https://raw.githubusercontent.com/h5box/nihilo/main/install.sh | sh
       irm https://raw.githubusercontent.com/h5box/nihilo/main/install.ps1 | iex

   They fetch from the releases, so these lines go into `main` after step 5 and not before.
4. `version` in `Cargo.toml` is the one that goes out. The tag `vX.Y.Z` on that commit starts `release.yml`: it builds and tries all four once more and
   makes a draft that only those see who may write here.
5. From the draft: the archives are four, `SHA256SUMS` names them, one is unpacked and tried. Then the draft is published.
6. Both installers once more, now from the real address, on all four systems: `gh api -X POST .../actions/workflows/installed.yml/dispatches`.
7. What people see first: the pictures and links of the readme, the page of the release, its text about what is not known.

If 6 fails, the release is made a draft again before anything else is done.
