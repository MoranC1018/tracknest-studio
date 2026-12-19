# Tracknest Studio documentation website

The website builds the public Feature wiki, User guide and Workflow coverage from one reviewed Git revision. Update the Markdown in the app source branch; do not copy it into this directory. The explicit pin in **source.txt** keeps the site on a coherent public development checkpoint while application work continues. It is not a release channel.

## Preview

Use Python 3.12 from the repository root:

    python -m venv .venv
    # Activate the virtual environment before the following commands.
    python -m pip install -r site/requirements.txt
    python -B site/test_build.py
    python -B site/build.py
    python -m http.server 8000 --directory site/_build

Open http://localhost:8000. Browsing and search require only the built files. The current Material theme is in maintenance through May 2027; its maintainers document a gradual move to [Zensical](https://zensical.org/docs/compatibility/mkdocs/migration/) using the same configuration. If you already have the pinned public commit locally, add `--public-mirror PATH` to the build command to build without fetching it again. The strict build validates Markdown links and headings, then checks rendered links and the search index. The artifact includes a built-in notice if the Guide's numeric compatibility claim differs from the selected source's reader, without changing its Markdown.

## Update or publish

1. Publish and review the documentation changes on the app's public development branch; copy the full public source SHA into **source.txt** on a docs-only branch.
2. Open a PR into **main**. Check **Documentation website** and download **tracknest-docs-preview** from the run for an independent preview. Do not merge the app branch to change the website.
3. For the first deployment only, the repository administrator selects **Settings → Pages → Source → GitHub Actions**. The production job runs only on **main**, including a manual run after enabling Pages. It publishes only the built HTML and its assets. Verify the deployment URL, then check navigation and search from the live site.

Neither editing the site nor advancing its pin tags a release of the native app.
