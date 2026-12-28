set shell := ["bash", "-c"]

export PATH := env("PATH") + ":/opt/homebrew/opt/rustup/bin:" + env("HOME") + "/.cargo/bin"

# List the commands
default:
    @just --list

# The fast set, before every push
check:
    @sh scripts/install-hooks.sh
    @node scripts/check.mjs

# The heavy set, before a merge. Posts the result on the pull request.
merge-check:
    @node scripts/merge-check.mjs

# The release set, then the tag
release version:
    @node scripts/release.mjs {{ version }}

# Plant small bugs and list the ones no test caught. About once a week.
mutants:
    cargo mutants --package redthread-core --package redthread-script --package redthread-analysis --output .dev

# Start this worktree's environment
dev:
    @sh scripts/install-hooks.sh
    @node scripts/dev/dev.mjs start

# Stop this worktree's environment. `--remove` also drops its database and bucket.
dev-stop *flags:
    @node scripts/dev/dev.mjs stop {{ flags }}

# List the environments of all worktrees
dev-list:
    @node scripts/dev/dev.mjs list

# Start the local Grafana, one for all worktrees
grafana:
    @node scripts/dev/dev.mjs grafana

# Stop it. What it holds is lost.
grafana-stop:
    @node scripts/dev/dev.mjs grafana --stop
