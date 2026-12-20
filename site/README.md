# Preview the Tracknest Studio wiki

The development site reads [Features](../docs/Features.md), the [Guide](../docs/Guide.md) and [Workflows](../docs/Workflows.md) from this checkout. Edit those files to change the website and offline help together. The app manifest supplies the version. The reader in `app/src/storage.rs` supplies the supported .nest range.

## Run locally

From the repository root with Python 3.12 on Windows, run the following commands.

```powershell
python -m venv .venv
.venv/Scripts/python.exe -m pip install -r site/requirements.txt
.venv/Scripts/python.exe -B site/test_build.py
.venv/Scripts/python.exe -B site/build.py
.venv/Scripts/python.exe -m http.server 8000 --bind 127.0.0.1 --directory site/_build
```

Open [the preview](http://127.0.0.1:8000/). The preview includes local edits. The revision link points at HEAD, so commit the changes before comparing a preview with a pull request. On other platforms use the Python executable under `.venv/bin`.

The build checks project compatibility, table continuity, rendered links, page anchors, remote assets and search destinations. Keep the generated files under `site/_build` out of Git.

## Review on GitHub

The **Documentation website** workflow builds the proposed commit on development pushes and pull requests into `dev/tracknest`. Download the **tracknest-docs-preview** artifact to review that commit. The workflow has read-only repository permissions. Publishing the standalone website from `main` remains a separate action.
