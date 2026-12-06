# Contributing

## Report a bug

Open a bug report and include the output of `xref --version`, your operating system, the command you ran, and its full output. Describe what you expected and what happened. Say whether you can share the binary needed to reproduce the issue.

## Propose a feature

Open a feature request describing the problem, your proposed behavior, and an example of how you would use it.

## Build and test

XRef requires Rust 1.88 or newer and uses Rust edition 2024. Run the following from the repository root:

```sh
cargo build
cargo test
cargo fmt --all
cargo clippy --all-targets -- -D warnings
```

Keep source files under 400 lines, follow the header comments in neighboring files, and put tests next to the change. The pages in `docs/cli` contain recorded blocks that the maintainer regenerates; describe changes to those blocks in your contribution.

## License

Contributions are licensed under MIT OR Apache-2.0.
