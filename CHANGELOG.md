# Changelog

## [0.1.1] - 2026-12-30

### Security
- Fixed a file-write vulnerability through crafted pull requests. Do not use 0.1.0.
- Downloads unpack into a private, randomly named folder.
- Approvals and hides are tied to one repository.

### Changed
- Publishing shares only the official branch, tags, and signed issues and PRs.
- Pull stays on the official branch and refuses older versions.
- Approvals and hides made with 0.1.0 must be redone.

### Fixed
- Publishing with Windows paths.
- Clones now keep the trackers from the link.
- The web UI no longer starts a second seeder for the same folder.
- A failed merge in the web UI is undone.

## [0.1.0] - 2026-12-30

### Added
- Publish, clone, pull and seed Git repositories over BitTorrent.
- Permanent repository links using signed DHT records.
- Signed issues, pull requests and comments.
- Local web UI and tracker management.
- AES-256 encrypted snapshots.
- Installers for Linux, macOS and Windows.
