# Tracknest Studio development

Work on **dev/tracknest**. Keep **main** stable and review any merge separately. A source checkpoint does not announce a release. This repository contains no packaged application, recorded projects or private references.

## Change and test

- Keep each commit focused on a testable change. Review the staged diff and include the test that reproduces a defect. Keep unrelated edits separate.
- Use the Windows build and verification instructions in the [README](../README.md). For a visible change, inspect the actual UI at compact and normal widths. For an audio change, compare rendered samples and check saving and reopening. Record which checks still need hardware or a listener.
- Use original synthesized fixtures or material with documented permission. The verification command creates its own projects and audio locally. Keep personal recordings and reference music outside this checkout.
- Update the guide, workflow coverage, changelog and third-party notices when their subject changes. Keep the product name Tracknest in the app and Tracknest Studio in formal documentation.

## Share a checkpoint

Aim for a tested source checkpoint about every ten focused commits, or earlier for a meaningful verified milestone. If testing or provenance is incomplete, finish that work before pushing.

1. Confirm the authenticated GitHub account and repository, fetch the active branch, compare its current tip and review the outgoing history. Check the working tree and index for unrelated edits.
2. Inspect every newly reachable commit, path and blob. Review the complete diff including binaries, file metadata, examples, documentation and test material. Exclude credentials, personal paths, device settings, generated projects, captures, build outputs, caches and media lacking redistribution rights. Ignore rules alone do not cover history.
3. Run verification on the exact source being shared. Push only a fast-forward update to **dev/tracknest**. Stop and review remote changes if the expected tip has moved. Verify the upstream commit and record its identifier, tests, scope and limitations.
4. Tags, release packages, file associations and updates to the default branch require their own decisions.
