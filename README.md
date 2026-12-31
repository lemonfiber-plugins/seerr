# Seerr for lemonfiber

**Where the household asks for things.**
Seerr is one of the parts the stack lemonfiber ships is built from.
Without it: Requests come to you in person.

## How lemonfiber carries it

The default bundle in
[lemonfiber-plugins](https://github.com/lemonfiber/lemonfiber-plugins) pins this
repository by a revision and the digests of its manifest and its tree, and
lemonfiber compiles that tree in.
lemonfiber reaches Seerr through the adapter this repository holds, which
speaks lemonfiber's `request.intake` contract in front of it: a Rust crate built
on the core's adapter kit, into the image `ghcr.io/lemonfiber-plugins/seerr`,
published from every commit on `main` and from each tag the release train cuts.
Seerr leaves the machine only through its egress, which carries it to the hosts
`plugin.toml` names and refuses every other. The adapter writes that proxy into Seerr's
own settings, and switches off the artwork cache, TheTVDB and the look for a newer release
wherever the egress does not carry Seerr to them. Seerr holds no switch for these
fetches of its own, so the egress is what refuses them: a call to `www.google.com` each
time Seerr starts with a proxy, to see whether that works; a look for a newer release at
`api.github.com` where a call to its status asks for one; and the ratings a film's or a
series' page shows, from `79frdp12pn-dsn.algolia.net` and `api.radarr.video`, which
`seerr:ratings` opens.
lemonfiber mints the key Seerr answers its API to, hands it to Seerr as
`API_KEY` and to the adapter in its `upstream.json`, and to nothing else.
Seerr starts from `config/seerr/settings.json`, which turns its version check
off: lemonfiber moves Seerr's release by its pin. Where somebody switches it on in
Seerr, the next seed switches it off again.
The adapter shares Seerr's own configuration directory and writes two things there.
While Seerr stands stopped, it empties the secret Seerr signs its sessions with in
`settings.json`, which signs everybody out. Every other byte of that file stays.
While `seerr:anime_list` is off, it keeps an `anime-list.xml` there that names
nothing, or dates the one that is there far ahead, so Seerr looks through its
libraries without fetching that list. Once the setting is on, it takes its own away
and that date off another.
On every seed the adapter has Seerr look in each library of films and series it has
not seen there before, and scan the curators lemonfiber handed it. A library somebody
switched off in Seerr stays off.

## What is here

| Path | What it is |
| --- | --- |
| `plugin.toml` | The part's manifest |
| `config/seerr/` | The files Seerr starts with, written into its configuration directory |
| `recordings/seerr/` | The responses its proofs are held to |
| `src/` | The adapter |
| `conformance/request.intake@1/` | The adapter's answer to each conformance case, in front of the pinned Seerr |
| `Dockerfile` | The adapter's image |
| `targets.toml` | The lemonfiber its checks run against, and the core the adapter is built on |
| `proofs.json` | What those checks said, committed |

## Checks

The plugin verdict is one job of spec's
[`first-party-plugin`](https://github.com/lemonfiber/spec/blob/main/.github/workflows/first-party-plugin.yml)
workflow: the manifest as the lemonfiber `targets.toml` names reads it, every
proof against its recording, and every pinned digest. The adapter is held to its
format, its lints, its tests, full line coverage and its dependency policy, its
image runs as lemonfiber runs it, and `recordings` takes every conformance case
again against the pinned Seerr. `just ci` runs the gates that need nothing but
this tree.

## Licence

The code and data in this repository are under the licence in `LICENSE`.
Seerr itself is under MIT and is not distributed here: this
repository names an image, it does not contain one.
