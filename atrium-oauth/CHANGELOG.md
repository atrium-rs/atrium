# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.0](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.2.0...atrium-oauth-v0.3.0) - 2026-12-16

### Added

- [**breaking**] Update API, based on the latest lexicon schemas ([#352](https://github.com/atrium-rs/atrium/pull/352))

### Fixed

- *(oauth)* [**breaking**] Support multiple redirect URIs in callback ([#360](https://github.com/atrium-rs/atrium/pull/360))
- *(oauth)* Return errors instead of panicking in authorize and callback ([#356](https://github.com/atrium-rs/atrium/pull/356))

## [0.2.0](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.7...atrium-oauth-v0.2.0) - 2026-10-27

### Added

- Update API, based on the latest lexicon schemas ([#346](https://github.com/atrium-rs/atrium/pull/346))

### Changed

- [**breaking**] Update `atrium-api` to 0.26 and `atrium-identity` to 0.2, whose types are part of this crate's public API

## [0.1.7](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.6...atrium-oauth-v0.1.7) - 2026-03-25

### Other

- updated the following local packages: atrium-common, atrium-api, atrium-api, atrium-identity

## [0.1.6](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.5...atrium-oauth-v0.1.6) - 2025-11-28

### Added

- *(oauth)* add missing derives ([#333](https://github.com/atrium-rs/atrium/pull/333))

## [0.1.5](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.4...atrium-oauth-v0.1.5) - 2025-10-01

### Fixed

- Apply clippy suggestions and skip stable clippy in CI ([#330](https://github.com/atrium-rs/atrium/pull/330))

## [0.1.4](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.3...atrium-oauth-v0.1.4) - 2025-08-16

### Other

- updated the following local packages: atrium-api, atrium-api, atrium-identity

## [0.1.3](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.2...atrium-oauth-v0.1.3) - 2025-05-25

### Other

- updated the following local packages: atrium-api, atrium-api, atrium-identity

## [0.1.2](https://github.com/atrium-rs/atrium/compare/atrium-oauth-v0.1.1...atrium-oauth-v0.1.2) - 2025-04-27

### Other

- update Cargo.toml dependencies

## [0.1.1](https://github.com/sugyan/atrium/compare/atrium-oauth-v0.1.0...atrium-oauth-v0.1.1) - 2025-04-02

### Other

- updated the following local packages: atrium-api, atrium-api, atrium-identity

## [0.1.0](https://github.com/sugyan/atrium/releases/tag/atrium-oauth-v0.1.0) - 2025-04-02

### Other

- release atrium-oauth ([#299](https://github.com/sugyan/atrium/pull/299))
