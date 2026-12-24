# rsined

Interactive network map on nmap, after scotty and tkined. An application
on the [wimp](https://git.int.m11s.de/slaxor/wimp) toolkit, like rstext,
rsdraw, rsscore and rsfiler. Pages are NetMap files (filetype &A9E,
`name,a9e`).

- **Discover** (Ctrl-D): targets, options and Start. Hosts appear on
  the page while nmap runs, below the network they belong to; routers
  that `--traceroute` finds are connected to what is behind them.
- **Look closer**: click a host or network, then one of the scans in the
  details pane, or double-click it to change the options first. Results
  go into the pane and stay with the host: a later scan replaces only
  what it looked at.
- **Keep it**: Save writes the page, results and positions included, as
  JSON that diffs well; `rsined network.json` opens it again. Hosts that
  a later scan of their network does not see turn grey.

Select picks, Adjust adds, dragging moves nodes or draws a selection
rectangle, Menu has everything else. `rsined --help` lists keys, commands
and scans.

## Configuration

Files in `~/.config/rsined` replace the bundled ones in `lib/assets`:
`keys`, `menus`, and `scans` for what the pane and menus offer:

```text
command nmap --privileged
network "Ping sweep"   -sn
host    "TLS"          -p 443,8443 --script ssl-cert,ssl-enum-ciphers
any     "Services"     -T4 -sV
```

None of the bundled scans tells anyone outside the network what it
finds. Your own can: nmap's `external` scripts ask servers elsewhere, and
`vuln` includes some, so write `--script "vuln and not external"`. nmap
also asks your DNS server for the names of the hosts it finds; `-n` keeps
it from that.

`command` is anything that ends up running nmap: `command ssh taz nmap`
maps the network as taz sees it.

## Privileges

Without raw sockets nmap finds hosts and TCP services, but no hardware
addresses, routes, operating systems or UDP ports. On NixOS a wrapper
grants them to a group, without root:

```nix
users.groups.nmap.members = [ "slaxor" ];
security.wrappers.nmap = {
  source = "${pkgs.nmap}/bin/nmap";
  owner = "root";
  group = "nmap";
  permissions = "u+rx,g+x";
  capabilities = "cap_net_raw,cap_net_admin,cap_net_bind_service+eip";
};
```

with `command nmap --privileged` in `scans`. Whoever is in that group can
read and forge packets on this machine.

## First steps

rsined needs a wimp with `wimp::program`.

```sh
nix develop
cargo generate-lockfile     # Cargo.lock, wimp from git.int.m11s.de
just hashes                 # outputHashes.json for the Nix package
just lint test run
```

## In the browser

Scans run on your own computer there too, through `wimp-agent`, which
asks before the first one (see wimp's `agent/README.md`); neither targets
nor results go anywhere else. It knows the bundled scans. For your own,
or another `command`, give it exactly those of your `scans` file:

```sh
rsined --agent-config >> ~/.config/wimp/agent
```

After changing `scans`, replace the `[nmap]` section with a new one. What
is typed into Options runs in the browser only if it is one of these
scans.

## Where things go

| | |
|---|---|
| `lib/src/page.rs` | networks, hosts, how scans add to them, the file format |
| `lib/src/nmap.rs` | nmap's XML, read as it arrives |
| `lib/src/scan.rs` | a running nmap, and the agent's configuration |
| `lib/src/profiles.rs` | the `scans` file |
| `lib/src/map.rs` | where everything goes on the page |
| `lib/src/window/` | mouse, commands, files, scans, drawing |
| `gui/src/main.rs` | configuration, arguments, `wimp::frontend::run_restoring` |
| `packaging/` | `release.env` for wimp's `release.sh`, `.desktop`, icon |

## License

GPLv3, see [LICENSE](./LICENSE). The font is Spleen, see
[LICENSE.spleen](./LICENSE.spleen).
