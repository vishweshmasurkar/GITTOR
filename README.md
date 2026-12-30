# GITTOR v0.1.1
Decentralised code hosting over BitTorrent, with issues and pull requests. Apache-2.0.

## Install
Download from [Releases](https://github.com/vishweshmasurkar/gittor/releases):
- Linux: `sh install-linux.sh`
- macOS: `bash install-macos.command`
- Windows: run `gittor-windows-setup.exe`

From source: install git, 7-Zip, aria2 and Rust, then `cargo install --path . --locked`.

## Use
    gittor tracker add <repo> <url>
    gittor publish <repo>        # prints the permanent link and a snapshot link
    gittor seed <repo>           # keep running; picks up new publishes
    gittor clone <link> <dir>
    gittor pull <repo>           # same link every time
    gittor web <repo>            # http://127.0.0.1:7878

Contributors open a PR, publish, seed and send their link to the host, who syncs, merges and publishes.

## How the permanent link works
Each publish adds a version sub folder to the torrent. A record signed with your key, stored in the DHT, points to the newest one (BEP 44/46). Seeders refresh it, so someone must be online.

## Without GITTOR
Open the snapshot link in a torrent client, extract the newest folder's `snapshot.7z` using the `x.key` value, then `git clone repo.bundle`.

## Limits
- Anyone with a link can read the repository.
- Every version is a full copy, so downloads grow with each publish.
- Back up `~/.gittor/key`: it is your identity.

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

## Changes
See [CHANGELOG.md](CHANGELOG.md).
