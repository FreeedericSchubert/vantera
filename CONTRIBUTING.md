# Contributing to Vantera

Thanks for helping. Bug reports, file samples, analysis checks against published data and
code are all welcome.

## Report a bug or ask for a feature

Open an issue on GitHub. For a bug, please include:

- the Vantera version (Help ▸ About Vantera) and your operating system;
- what you did, what you expected and what happened;
- for a file that doesn't open or reads wrongly: the instrument and software that wrote it,
  and if you can, a sample file you are allowed to share publicly.

Please share only data you have the right to publish. Don't attach unpublished data from
collaborators or files that contain personal information.

## Check an analysis

A useful kind of contribution is a comparison with published values: a public dataset, the
values its authors report, and what Vantera gives. Open an issue with the dataset DOI, its
licence and the numbers. Cases that differ are the most valuable.

## Change the code

Vantera is written in Rust (1.95 or newer) as one program.

```bash
git clone https://github.com/FreeedericSchubert/vantera
cd vantera
cargo test --release
cargo clippy --release --all-targets
cargo run --release
```

Where things are:

| Path | Contents |
|---|---|
| `src/engine/` | file readers, fitting, baselines, XPS, AFM, maps (no GUI code) |
| `src/app/`, `src/app.rs` | the egui interface |
| `src/graph.rs`, `src/figure.rs` | plotting and figure export |
| `site/` | the website |

Workflow:

1. For anything bigger than a small fix, open an issue first so we can agree on the approach.
2. Work on a branch and open a pull request against `main`.
3. Add a unit test for new analysis code or a new file reader. For a reader, a small synthetic
   file in the test is best; real files need a licence that allows redistribution.
4. Make sure `cargo test` and `cargo clippy` pass. CI runs both, plus `cargo audit`, on every push.
5. Add a line to the `Unreleased` section of [CHANGELOG.md](CHANGELOG.md).

Keep the engine free of GUI code, so analyses stay testable without a window.

### AI-assisted contributions

AI tools are fine to use. Say in the pull request which tools you used and for what, and
make sure you have read, understood and tested every line you submit.

## Licence

By contributing you agree that your contribution is released under the project's
[MIT licence](LICENSE).
