# Every task in this repository. `just` lists them; `just <task>` runs one.
# Install just: `cargo install just`, or your package manager (https://just.systems).

# List the tasks.
default:
    @just --list --unsorted

# --- Start here ------------------------------------------------------------------------------

# A tour built from the repository: the map, recent work, open work, your machine. Or one area:
# serving, rules, app.
brief area="":
    @python3 scripts/brief.py {{area}}

# What this machine can do already, and the command that fixes each gap. Changes nothing.
[no-exit-message]
doctor:
    @python3 scripts/doctor.py

# Format and lint-fix Python (ruff), then the Rust workspace (cargo fmt).
fix:
    ruff format .
    ruff check --fix .
    cargo fmt --all

# --- Checks (CI runs check, check-torch, check-apps, check-desktop) ---------------------------

# The fast tier: Rust workspace, Python model tests, contract, layering and doc-link checks.
check:
    cargo fmt --all -- --check
    ruff format --check .
    ruff check .
    cargo clippy --workspace --all-targets --locked -j 2 -- -D warnings
    # Rust tests through cargo-nextest (.config/nextest.toml); doctests need cargo test.
    cargo nextest run --workspace --locked --build-jobs 2
    cargo nextest run --workspace --all-features --locked --build-jobs 2
    cargo test --workspace --all-features --doc --locked -j 2
    cargo build --locked -j 2
    # One runner so every skip (module and reason) is printed at the end, not hidden in "skipped=N".
    python3 scripts/run_py_tests.py \
        model.tests.test_prompt model.serve.test_serve model.serve.test_play model.serve.test_chat \
        model.serve.test_coach model.serve.test_head
    python3 scripts/test_run_py_tests.py
    python3 scripts/check_cli.py
    python3 scripts/test_check_pins.py
    python3 scripts/check_pins.py
    python3 scripts/test_check_layers.py
    python3 scripts/test_check_model_runtime_files.py
    python3 scripts/check_model_runtime_files.py
    python3 scripts/check_layers.py
    python3 scripts/test_publish_checkpoint.py
    python3 scripts/test_check_release.py
    python3 scripts/test_docs_tools.py
    python3 scripts/test_doctor.py
    python3 scripts/test_brief.py
    python3 scripts/test_check_python_pins.py
    python3 scripts/check_doc_links.py
    typos

# python: one with the `ci` group installed (uv sync --group ci). CI also forbids "not built|not installed".
# The two GPU tests (KNIGHTLM_BASE_DIR, CUDA) skip by design and name themselves.
# The bundled model server's tests; a skip for a missing dependency fails. Pass a venv python.
check-torch python="python3" forbid="torch|transformers|peft|Pillow|numpy|fastapi|httpx|openai":
    {{ python }} scripts/run_py_tests.py --forbid-skip '{{ forbid }}' \
        model.serve.test_serve model.serve.test_play model.serve.test_chat model.serve.test_coach \
        model.serve.test_head

# The application crates, which the workspace excludes: the server and the wasm frontend.
check-apps:
    ./scripts/check_apps.sh

# fmt, clippy and the virtual-display smoke test for the desktop shell (Linux).
check-desktop:
    cd apps/rusty-brick-chess/src-tauri && cargo fmt --all -- --check && cargo clippy --locked --all-targets -- -D warnings && cargo build --locked
    ./scripts/rbc_desktop_smoke.sh

# Unused or misplaced Rust dependencies, in the workspace and each app. Needs cargo-shear.
# `cargo shear --fix` removes them; a dependency kept on purpose goes in
# [package.metadata.cargo-shear] ignored = [...], with a comment saying why.
check-deps:
    cargo shear
    for app in apps/rusty-brick-chess apps/rusty-brick-chess/src-tauri; do \
        (cd "$app" && cargo shear) || exit 1; \
    done

# Shell scripts (shellcheck, warnings and up) and GitHub workflows (zizmor: pinned actions,
# token scope, template injection). Needs shellcheck and uv.
check-scripts:
    shellcheck -S warning $(git ls-files '*.sh')
    uvx zizmor@1.33.1 --offline .github/workflows

# Committed credentials anywhere in history; CI runs the same policy as `secret-scan`. Needs gitleaks.
check-secrets:
    gitleaks detect --source . --config .gitleaks.toml --redact --no-banner --log-opts="--all"

# Dependencies (deny.toml): licences, duplicate crates and sources for the workspace, and known
# security advisories for it and every app's lockfile. Needs cargo-deny. Fetches the advisory database.
deny:
    cargo deny check
    for app in apps/rusty-brick-chess apps/rusty-brick-chess/frontend apps/rusty-brick-chess/src-tauri; do \
        echo "advisories: $app"; cargo deny --manifest-path "$app/Cargo.toml" --config deny.toml check advisories || exit 1; \
    done

# Everything a release rests on: the fast tier, the app crates and every browser suite.
gate: check check-apps
    ./scripts/check_all.sh --cdp

# --- The chess app ---------------------------------------------------------------------------

# Run the desktop app (Tauri). Needs the frontend built (apps/rusty-brick-chess/frontend/deploy.sh).
rbc-desktop:
    cd apps/rusty-brick-chess/src-tauri && cargo run --release

# Installers for this platform (needs `cargo install tauri-cli --version "^2"`).
rbc-desktop-bundle:
    cd apps/rusty-brick-chess/src-tauri && cargo tauri build

# Run one bounded verification lane against RBC_CHECK_PACKAGE.
rbc-parity lane evidence:
    bash scripts/parity/run.sh {{quote(lane)}} {{quote(evidence)}}
