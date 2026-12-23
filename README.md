# nined

A network visualizer. An application on the
[wimp](https://git.int.m11s.de/slaxor/wimp) toolkit, like zap,
drawplus, stich and filer: natively on Linux, and in the browser on the
desktop at <https://riscos.m11s.de>.

## First steps

```sh
nix develop
cargo generate-lockfile     # Cargo.lock, wimp from git.int.m11s.de
just hashes                 # outputHashes.json for the Nix package
just lint test run
```

Then:

- create the repository on Gitea and give it the CI's secrets and
  variables (`REGISTRY_TOKEN`, `TESTING_KUBECONFIG`, `CRASH_REPORTS_*`),
  as for the other wimp applications
- replace `packaging/icon.svg`, the icon on the desktop page and in the
  Linux menus
- for the desktop page: `k8s/nined.yaml` into mpk8s,
  `{ "name": "nined", "title": "nined" }` into
  `apps.json`, an Ingress path and a middleware prefix
  `/nined`

## Where things go

| | |
|---|---|
| `lib/src/window.rs` | the window: input, drawing, what wimp asks of a view |
| `lib/src/window/commands.rs` | commands for keys and menus |
| `lib/assets/keys`, `menus` | bundled; `~/.config/nined/` overrides |
| `gui/src/main.rs` | configuration, arguments, `wimp::frontend::run_restoring` |
| `packaging/` | `release.env` for wimp's `release.sh`, `.desktop`, icon |

## Build & test

```sh
just lint
just test
just run
just web
just release 0.1.0
```

## License

(c) Sascha Teske
[LICENSE.spleen](./LICENSE.spleen).
