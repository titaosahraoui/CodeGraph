# Contributing to Maintrail

Thanks for helping out. Bug reports, small fixes, new language support and better docs are all welcome.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ways to contribute

| You want to… | Do this |
| --- | --- |
| Report a bug | Open a [bug report](https://github.com/titaosahraoui/Maintrail/issues/new?template=bug_report.yml). A small code sample that produces the wrong graph is the most useful thing you can attach. |
| Suggest a feature | Open a [feature request](https://github.com/titaosahraoui/Maintrail/issues/new?template=feature_request.yml) and describe the problem before the solution. |
| Fix something small | Open a pull request directly. |
| Build something larger | Comment on the issue, or open one, and agree on the approach first. This saves you from writing code that can't be merged. |
| Report a security problem | Don't open a public issue. Follow [SECURITY.md](SECURITY.md). |

Issues labelled [`good first issue`](https://github.com/titaosahraoui/Maintrail/labels/good%20first%20issue) and [`help wanted`](https://github.com/titaosahraoui/Maintrail/labels/help%20wanted) are good places to start.

## Set up

Install the [prerequisites](README.md#prerequisites), fork the repository, then:

```powershell
git clone https://github.com/<your-username>/Maintrail.git
cd Maintrail
pnpm install
pnpm tauri dev
```

The first run compiles the Rust workspace, which takes a few minutes. Later runs are much faster.

## Find your way around

| Path | What lives there |
| --- | --- |
| `crates/maintrail-core/` | The engine: file walking, language analyzers, call resolution, graph building, structural views. It must not depend on Tauri or Tokio. |
| `crates/maintrail-lsp/` | Starting, installing and querying language servers. |
| `src-tauri/` | The desktop shell. Commands and events only, no analysis logic. |
| `src/` | The React interface. |
| `docs/design.md` | How the product is meant to behave. |
| `docs/adr/` | Decisions and the reasons for them. Read the ones that touch your area. |
| `GLOSSARY.md` | What the project's terms mean. Use these words in code, UI text and docs. |

### Adding a language

1. Implement the `LanguageAnalyzer` trait in `crates/maintrail-core/src/analyzers/<language>/`.
2. Add name-based call matching in `crates/maintrail-core/src/resolve/`.
3. Describe its language server in `crates/maintrail-lsp/src/servers.rs`.
4. Add fixtures and tests like the existing `py_file.rs` and `py_project.rs`.

Open an issue first, because a new language touches the shared graph model.

## Test your change

```powershell
pnpm build                # Type-check and build the frontend
pnpm test                 # Frontend unit tests
cargo test --workspace    # Rust tests
```

Pull requests run the same three commands in CI, and all of them must pass.

- **Snapshot tests.** Some Rust tests compare against files in `crates/maintrail-core/tests/snapshots/`. When you change output on purpose, review and accept the new snapshots with [`cargo insta review`](https://insta.rs/docs/cli/), and commit the `.snap` files. Never commit `.snap.new` files.
- **Real language servers.** These tests are skipped by default because they download the servers. Run them when you change `maintrail-lsp`:

  ```powershell
  cargo test -p maintrail-lsp -- --ignored
  ```

## Pull request rules

1. **Branch from `dev` and open the pull request against `dev`**, with a branch name such as `feat/go-analyzer`, `fix/missing-back-edge` or `docs/install-steps`. `main` is production and only accepts pull requests from `dev`.
2. **Keep it to one topic.** Send unrelated fixes separately.
3. **Test behaviour changes.** A bug fix should come with a test that fails without it.
4. **Write [Conventional Commits](https://www.conventionalcommits.org/)** and reference the issue, as in `fix(ts): keep back-edges in grouped view (#123)`.
5. **Show UI changes.** Attach a screenshot in both the dark and light themes.
6. **Update the docs you affect:** `README.md` for user-facing changes, `docs/design.md` for behaviour, `GLOSSARY.md` for new terms, and a new ADR for a decision that would be hard to reverse.
7. **Don't bulk-reformat.** Parts of the Rust code aren't `cargo fmt`-clean yet, and mixing that cleanup into a feature makes it hard to review.
8. **Explain new dependencies** in the pull request description.

### Two rules that protect users

- **Opening a project must not run its code.** Anything that can execute project code, such as build scripts, procedural macros or compiler plugins, stays off until the user trusts the project.
- **Say when a link is a guess.** Edges not proven by source scope/syntax or confirmed by a language server stay marked as `heuristic` (ADR 0013).

## Release a new version

For maintainers. The version is written in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and each `crates/*/Cargo.toml`.

1. In a pull request to `dev`, set the new version in all of those files, run `cargo check` to update `Cargo.lock`, and merge it. Then open a pull request from `dev` to `main` and merge that.
2. From an up-to-date `main`, check the version, then tag it and push the tag:

   ```powershell
   node scripts/check-release-version.mjs v0.2.0
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. The [Release workflow](.github/workflows/release.yml) runs the tests, builds the installer and creates a draft on the [Releases page](https://github.com/titaosahraoui/Maintrail/releases).
4. Download the installer from the draft, install it and open a project.
5. Edit the notes if needed, leave **Set as a pre-release** off, and publish. The website's download button always points to the latest full release, so it skips pre-releases.

The workflow refuses a tag whose commit isn't on `main`. Only the owner can create or delete tags, and a tag can't be moved.

If the draft doesn't work, delete it and its tag, bring the fix to `main` through `dev`, and tag again. Once a version is published, don't replace it: release a new one.

## Review

The owner reviews, approves and merges each pull request, and may ask for changes. Push follow-up commits to the same branch. If your pull request goes quiet, a polite comment is welcome.

Using a coding agent? Point it at [AGENTS.md](AGENTS.md). You are responsible for understanding and testing what you submit.

## License

Maintrail is released under the [MIT License](LICENSE). By contributing, you agree that your contribution is licensed under the same terms.
