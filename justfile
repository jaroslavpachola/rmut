default: run

run *ARGS:
    cargo run -p rmut -- {{ARGS}}

# the window (rmut-egui), same flags
gui *ARGS:
    cargo run -p rmut-egui -- {{ARGS}}

test:
    cargo test --workspace

lint:
    cargo clippy --workspace --all-targets -- -D warnings
    cargo fmt --all --check
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --quiet

fmt:
    cargo fmt --all

# just e2e urls signals: only the scenarios with those words in the name;
# -j N runs N at once (the CPU count by default), -j 1 one after another
e2e *NAMES:
    cargo build
    python3 tests/e2e/run.py {{NAMES}}

check: test lint e2e

# crates.io: in dependency order, core first, the tui last; only from
# a clean checkout of the version's tag (2.0.1 once went out from one
# 14 commits behind)
publish:
    #!/usr/bin/env bash
    set -euo pipefail
    version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
    if [ -n "$(git status --porcelain)" ]; then
        echo "the checkout has changes: publish from a clean checkout of v$version" >&2
        exit 1
    fi
    if [ "$(git describe --exact-match --tags HEAD 2>/dev/null)" != "v$version" ]; then
        echo "HEAD is not v$version: publish from a clean checkout of the tag" >&2
        exit 1
    fi
    for crate in rmut-core rmut-session rmut-front rmut rmut-egui; do
        cargo publish -p "$crate"
    done

# the window's desktop entry, Exec pinned to the installed binary:
# a GUI session rarely has ~/.cargo/bin on PATH
install-desktop:
    #!/usr/bin/env bash
    set -euo pipefail
    bin="$(command -v rmut-egui || true)"
    [ -n "$bin" ] || bin="$HOME/.cargo/bin/rmut-egui"
    [ -x "$bin" ] || { echo "no rmut-egui binary: cargo install rmut-egui" >&2; exit 1; }
    apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
    mkdir -p "$apps"
    sed "s|^Exec=rmut-egui |Exec=$bin |; s|^TryExec=rmut-egui$|TryExec=$bin|" \
        crates/rmut-egui/dist/rmut-egui.desktop > "$apps/rmut-egui.desktop"
    # a rewritten file leaves the directory's mtime alone, and that mtime is
    # what invalidates GLib's app-info cache: without this a running
    # gnome-shell keeps serving the entry it read at login
    touch "$apps"
    command -v update-desktop-database >/dev/null && update-desktop-database "$apps" || true
    echo "installed $apps/rmut-egui.desktop -> $bin"
