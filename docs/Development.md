# Tracknest Studio development

Work on **dev/tracknest**. Keep **main** stable and review any merge separately. A source checkpoint does not announce a release. This repository contains no packaged application, recorded projects or private references.

## Change and test

- For each change to a visible control, add or update the label, shortcut, guide link and example in the [feature wiki](Features.md) in the same pull request. Document the steps and limits once in the [guide](Guide.md). Keep gaps and acceptance exercises in [workflow coverage](Workflows.md) and implementation details in architecture or API notes. Run `python -B packaging/check_help.py` to check local links. The Windows checkpoint also checks every command label and shortcut against Help and exercises a link from the live reader.
- Keep each commit focused on a testable change. Review the staged diff and include the test that reproduces a defect. Keep unrelated edits separate.
- Use the Windows build and verification instructions in the [README](../README.md). For a visible change, inspect the actual UI at compact and normal widths. For an audio change, compare rendered samples and check saving and reopening. Record which checks still need hardware or a listener.
- Use original synthesized fixtures or material with documented permission. The verification command creates its own projects and audio locally. Keep personal recordings and reference music outside this checkout.
- Update the guide, workflow coverage, changelog and third-party notices when their subject changes. Keep the product name Tracknest in the app and Tracknest Studio in formal documentation.

## Commit credit

Conor Power-Moran (`MoranC1018`) directs the project and is the accountable maintainer. On work he co-develops with a coding agent, record him as the primary Git author using his verified GitHub no-reply address. After a blank line at the end of the message, add this trailer only when an agent contributed to the implementation or repository work.

```text
Co-authored-by: Tracknest Development <tracknest-development@tracknest.invalid>
```

Tracknest Development is a disclosure of agent participation. It has no mailbox or separate GitHub account. The trailer remains part of the commit even when GitHub displays only one linked profile. Human-only commits omit it. Other contributors use their own identities. The account used to push is independent of commit credit. This convention describes participation and changes no licence or ownership terms.

## Enable the Windows push check

Use a full Git for Windows checkout with Git 2.52 or newer, PowerShell 7, Python 3.11 or newer, FFmpeg and FFprobe, Rust with rustfmt and Clippy, and the MSVC tools in the [build instructions](../README.md#rebuild-from-source). Run the following in the repository root. Check for an existing hooks path before configuring the local hook. Preserve any local hooks you already use.

```powershell
git config --get core.hooksPath
git config --local core.hooksPath .githooks
. ./dev.ps1
cargo fetch --manifest-path app/Cargo.toml --locked --target x86_64-pc-windows-msvc
```

The helper uses this checkout's ignored `.build` directory. To reuse an already provisioned cache from a trusted checkout, use `git config --local tracknest.buildRoot <absolute-build-directory>` once. This checkout will use the shared Cargo registry, target cache and toolchain. To return to the default, use `git config --local --unset tracknest.buildRoot`. Verification logs and disposable package files stay under the current checkout's `.build/proof`.

## Share a checkpoint

Aim for about ten focused commits or an earlier tested milestone. Fetch the active tip and count the commits **before** cleanup.

```powershell
git fetch origin dev/tracknest
git rev-list --count origin/dev/tracknest..HEAD
git log --oneline origin/dev/tracknest..HEAD
git diff --stat origin/dev/tracknest..HEAD
```

1. Check the authenticated account, repository and proposed tip. Read each outgoing commit, including intermediate versions, binaries, assets, licence notices and messages. Verify rights and keep recordings, private reference material, local paths and credentials out of history. An automated scan cannot establish rights.
2. Keep the individual commits. Fix actual cleanup findings in a separate **Tidy up the last N commits** commit, with the findings and scope in the body. If nothing needs cleanup, report the count without an empty commit.
3. With the hook enabled, run `git push origin dev/tracknest`. The hook accepts a single fast-forward from the checked-out branch to this project's existing development branch. A failed check blocks that push. For the same verification without a push, use the command below.
4. Verify the resulting upstream SHA, GitHub author and raw co-author trailer where applicable. Record what passed and what remains untested.

```powershell
./packaging/verify-windows.ps1 -Checkpoint -BaseCommit (git rev-parse origin/dev/tracknest) -HeadCommit (git rev-parse HEAD)
```

The command requires a clean checkout, a complete history and at least one outgoing commit. It scans reachable paths, contents and messages, checks artwork hashes, checks whitespace per outgoing commit, runs negative regression tests, then runs formatting, Clippy with warnings denied, debug and release tests for all four packages, audio-format and timing checks, a release build, and the staged and extracted package checks. It rechecks the exact source at the end. See the run log directory printed by the command. Correct failures and rerun. Windows CI repeats the same command with read-only repository access. Normal candidate folders are left intact.

## Review the exact source revision

The [Windows workflow](../.github/workflows/checkpoint.yml) runs on pushes to `dev/**` and pull requests into `main` or `dev/**`. It checks out the proposed commit explicitly. A pull request uses the merge base with the target. An existing development branch uses its previous tip. A new branch uses its common ancestor with `main`. The workflow checks the event head before the build and at the end, requires the named format and recovery regressions in both profiles, then verifies the native launch from both staged and extracted packages. The optional historical archives in [Validation](Validation.md) stay local.

Open or update a draft pull request for review. In **Actions**, confirm separate push and pull request runs for the exact proposed head. Inspect the job and packaging logs on failure. After a fix, check both outcomes at the new SHA. Record the run links, commit and limits in the handoff. A green source run leaves merge approval to a reviewer.

Hosted Windows runners lack the OpenGL version required by the app. For the disposable CI checkpoint only, the workflow downloads [Qt's software OpenGL build](https://download.qt.io/development_releases/prebuilt/llvmpipe/windows/sha256sums.txt) and checks the archive and DLL against pinned SHA-256 hashes. The native open checks use the same staged and extracted executables. The test DLL is removed before archiving and the Windows ZIP is rejected if it includes one. Local pushes and candidate builds still use Windows graphics. CI cannot validate an artist's GPU or audio device.

A passing source checkpoint leaves native interaction, a real song from blank through reopening and export, listening and participant-led recording to the [release review](Validation.md). Publishing a package, creating a tag, changing file associations and updating the default branch are separate decisions.
