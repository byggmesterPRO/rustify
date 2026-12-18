# Changelog

## Unreleased

- Added the first replay mismatch to the run report of a whole app migration, with the expected and actual values capped in length and the input kept behind a Show input button.
- Added the MIT license to desktop packaging and documented how to contribute and report security issues.

## [0.2.0](https://github.com/erkamyaman/rustify/releases/tag/v0.2.0)

- Added whole CLI and HTTP server migration, optional JSONL cases and replay against a standalone Rust binary.
- Added up to two repair attempts for failed builds or mismatched replay results. Switching to the new app remains manual.

## [0.1.0](https://github.com/erkamyaman/rustify/releases/tag/v0.1.0)

- Introduced the Apple Silicon desktop app for profiling a workload, preparing a function port and checking it against recorded behavior.
