# Windows installer workflow

`release.yml.example` builds the NSIS installer on a Windows runner and attaches it to the GitHub release when a `v*` tag is pushed (or when run by hand with a tag).

It lives here because the token used to push this branch cannot create files under `.github/workflows/`. To turn it on, move it to `.github/workflows/release.yml` (GitHub web editor: open the file, rename the path, commit).
