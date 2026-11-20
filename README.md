# DLabsOS

A **single-user** personal desktop in the browser: a Svelte window manager at `/`, with apps
(plugins) and surfaces (widgets) that can be installed and removed one by one. The control
plane is Laravel on a localhost macOS machine.

> Not multi-tenant. Not remote. Localhost, one machine, one user. There is no auth, RBAC or
> tenancy by design, not by omission (see [`docs/00-reference/00-architecture.md`](docs/00-reference/00-architecture.md)).

---

## What is in this repo

This repo is the **core**: the desktop kernel plus the built-in packages. Built-in packages are
marked `"protected": true` in their manifest. They ship with the core and are the recovery path,
so they cannot be uninstalled.

**Custom packages have their own repo** in the [`dlabs-os`](https://git.dlabs.id/dlabs-os) org,
one repo per package. Repo content = installed folder content = `.zip` content, so installing
one for development is:

```bash
git clone git@git.dlabs.id:dlabs-os/{Name}.git plugins/{Name}
npm run build && php artisan octane:reload
```

The folder name **must** match the repo name: the PSR-4 namespace is derived from it, and a
mismatch fails silently (the manifest is read but the provider never runs). On an end-user
machine the path is `plugin:pack` → `.zip` → `plugin:install`.

The list of installed apps is **not** written in any document: the catalog is the filesystem
(`plugins/*/manifest.json`), enforced by `tests/Feature/DocsBoundaryTest.php`.

---

## Stack

- **Backend**: Laravel 13 (PHP 8.3+), Octane/FrankenPHP on `:5758`, SQLite (`database/database.sqlite`)
- **Frontend**: Svelte 5 island architecture (not Inertia) + Tailwind CSS 4, Vite
- **Tests**: Pest 4. `tests/` for the core, `plugins/*/Tests/` for packages
- **Daemons**: all run by `drunnerd` (Go, `daemons/drunner/`), which scans manifests itself so
  installed packages start without manual steps. The P2P kernel `p2pd` (Rust + iroh,
  `daemons/p2p/`) is always on. A package's daemon lives **inside the package**
  (`{package}/daemon/{slug}/`); per-machine build artifacts go to `storage/daemons/{slug}/`.

---

## Quick start

Fresh clone, once:

```bash
composer install && npm install
cp .env.example .env && php artisan key:generate   # without this every test fails with
                                                   # "No application encryption key"
touch database/database.sqlite && php artisan migrate
```

Then:

```bash
composer run dev   # artisan serve + queue:listen + pail + vite, one window
composer test      # Pest: core + every installed package
npm run build      # must be clean after any Svelte/CSS change
```

After `npm run build` on a machine running Octane, run `php artisan octane:reload`, otherwise
the page renders blank.

### Fresh install from source (developer machine, macOS)

```bash
./bin/install.sh
```

The script is idempotent: it installs Homebrew packages, bootstraps Laravel, serves the app via
launchd and writes the `/etc/hosts` entry. It builds from source (`composer install`,
`npm install`, then compiles every daemon), so it needs the full toolchain and time.

> Warning: on a machine already running in production, do **not** run `install.sh` without
> review. It is idempotent but touches system services.

### Installing on another machine

Do not use the path above. Two artifacts already carry their dependencies:

```bash
php artisan core:bundle          # build the native artifact for this machine's OS
docker pull git.dlabs.id/dlabs-os/core:latest   # or the container path
```

The native artifact is unpacked, then `./install.sh` runs it, with no build step. Details in
[`docs/00-reference/75-native-release.md`](docs/00-reference/75-native-release.md).

---

## Code layout

```
app/                       # Core, zero dependency on packages. Only what every node needs:
                           # Licensing/, KeyVault/, Commerce/, Mcp/, Support/
resources/js/kernel/       # Svelte desktop shell: desktop/ (window manager, dock, dialogs),
                           # components/ (@dlabsos/ui library), lib/, license/, p2p/
plugins/{Name}/            # One folder per dock app: flat PHP + manifest.json + frontend/
                           # (+ daemon/, config/, Tests/, docs/). Folder = .zip = repo
widgets/{Name}/            # Same for persistent desktop surfaces
daemons/                   # Core daemons ONLY: drunner/ (runner) and p2p/ (P2P kernel)
storage/daemons/{slug}/    # Daemon build + runtime artifacts, gitignored, per-machine
deploy/                    # launchd plists + service.sh
```

---

## Infra notes

- **Supervisor via Homebrew**, not system: `/opt/homebrew/opt/supervisor/bin/supervisorctl`.
  It runs per-project processes, not DLabsOS daemons; daemons are owned by `drunnerd`.
- **Sudoers is pre-configured** at `/etc/sudoers.d/server-manager` for `sudo -n`.
- **The control plane does not depend on the services it manages**: SQLite + file
  session/cache + database queue, not Redis/MariaDB. A panel that dies with the service being
  repaired cannot be used to repair it.

---

## Further documentation

Start at [`docs/README.md`](docs/README.md), the index of core documentation with its reading
order. Read it before proposing architecture changes.

Package documentation is **not** in the core `docs/`: it lives in the package repo
(`plugins/{Name}/docs/`, package README) along with its open-work register. Open work for the
core and built-in packages is in `.dlabs/handovers/pending-work.yml`, local to this machine and
unversioned.
