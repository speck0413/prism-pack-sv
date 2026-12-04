# sv: the SystemVerilog (ASIC, Linux) pack for PRISM

A domain pack that teaches PRISM how to run a SystemVerilog block through spec, bench, RTL, static
checks, simulation, seeded bugs, integration, regression and sign-off. The goal is to make a
mistake unlikely **before** a simulation that takes hours or days.

- ASIC, Linux only.
- Every tool is a command you configure: lint, elaboration, CDC, synthesis, formal and simulation.
  When you configure nothing, lint and elaboration use bundled Verible and slang. Verilator is
  yours; the pack never bundles it.
- The pack never starts a tool, an agent or a model. PRISM runs every command, and a gate passes
  or fails on that command's exit code. The pack never reads a tool's log: agents grep the full
  logs PRISM saves to disk. The pack recognises a project (`detect`), describes itself
  (`describe`) and answers file-only helpers (`run`).
- Prompts are markdown. Nothing a model reads is written in Rust.

Version 0.1.0 is a first cut: see "Not in v0".

## Install

Linux x86_64 only. Download `prism-pack-sv-<tag>-linux-x86_64.tar.gz` from the releases page (its
`.sha256` file is next to it) and unpack it into a packs folder PRISM discovers, so the pack is a
folder named `sv` (the folder name must equal the pack id):

```sh
cd <folder holding the prism executable>/packs   # or ~/.local/share/prism/packs (or $PRISM_PACKS_DIR)
tar -xzf prism-pack-sv-<tag>-linux-x86_64.tar.gz   # creates sv/
prism pack check sv        # the conformance suite; every line must say PASS
prism pack approve sv      # a person approves it (see below)
prism pack list            # shows: sv 0.1.0
```

PRISM finds packs in `<prism exe dir>/packs/<id>/`, in the per-user folder (`$PRISM_PACKS_DIR`, else
`$XDG_DATA_HOME/prism/packs`, else `~/.local/share/prism/packs`) and, for data-plus-script packs
only, in a project's `.prism/packs/`. A native library such as this one is never loaded from a
project folder. `prism pack check` takes a folder, so run it where `sv/` is (or give the path).

### Approval

A native pack runs code on your computer as you, so PRISM runs it only after a person approves it,
**both when it is installed and again after every change**. Run `prism pack approve sv` in a
terminal (it shows the SHA-256 of the whole folder and asks you to type `yes`), or press Approve in
Settings. Any change to the folder (an update, or an AI editing its own files) changes the hash and
asks again; until then PRISM behaves as if the pack were not installed. An agent's shell cannot
approve: there is no terminal.

## Building

```sh
scripts/fetch-tools.sh     # Verible and slang into tools/bin (SHA-256 checked; nothing system-wide)
scripts/package.sh         # builds the release library and assembles dist/sv/
```

`Cargo.toml` takes `prism-pack-sdk` from the PRISM repository at a release tag. To build against a
local PRISM checkout instead (next to this one, say), add an untracked `.cargo/config.toml`
(`.gitignore` lists it):

```toml
[patch."https://github.com/speck0413/prism-orchestrator"]
prism-pack-sdk = { path = "../prism-starter/crates/prism-pack-sdk" }
```

or pass the same once with `cargo build --config 'patch."https://github.com/speck0413/prism-orchestrator".prism-pack-sdk.path="<checkout>/crates/prism-pack-sdk"'`.

A tag `v*` runs `.github/workflows/release.yml`: build and test on Ubuntu with the pinned tools,
`scripts/package.sh`, and a tarball of `dist/sv` with its SHA-256 on a GitHub release (a tag with a
hyphen makes a prerelease). Every push runs `ci.yml`: fmt, clippy and tests.

## Setup questions

Asked once by the interview (`prompts/interview.md`) and stored in `.prism/sv/setup.toml`; each
command is shown back and confirmed before it is stored. An empty answer uses the default.

| # | Question | When empty |
|---|---|---|
| 1 | What sets up your tools (module load, licence variables)? | nothing added |
| 2 | Testbench style: UVM, cocotb or plain SystemVerilog | plain |
| 3 | Command that compiles and runs one block's quick tests | **required**: block tickets wait |
| 4 | Your lint or post-code-edit command (strictness lives in that command) | bundled Verible |
| 5 | Where do your tools write logs, if not to stdout? (`logs = [...]` on the command) | stdout only |
| 6 | How do you elaborate? | bundled slang |
| 7 | How do you run CDC and RDC? | the pack lists every crossing and fails until a person approves the list |
| 8 | Quick synthesis command? | skipped, and the skip is listed |
| 9 | Formal command? | skipped, and the skip is listed |
| 10 | Regression smoke command (the same simulator as the long run) | **required** for regression tickets |
| 11 | Who runs the long simulation: PRISM on this machine, or you? | you (`sv-regression-manual`) |
| 12 | If PRISM: the command and the longest it may run | 7 days |
| 13 | Coverage merge and report command, and the target | skipped, and the skip is listed |
| 14 | Synthesis-and-timing command, and where its reports land | sign-off waits |

Your commands may use `SV_BLOCK`, `SV_TOP`, `SV_RTL_F`, `SV_STUB_F`, `SV_TB_F`, `SV_BUILD` and
`SV_PACK`; the first step of every command is the ticket env (`prism pack run sv ticket-env`),
which sets them from the ticket's owned paths and puts `tools/bin` on `PATH`. A gate passes or
fails on its command's exit code only, so a command must exit non-zero when it finds a problem or
a test fails; how strict a check is lives in your command, not in the pack. PRISM saves each
command's full output to disk; a tool that writes its own log files names them with
`{ command = "...", logs = ["build/**/*.log"] }` in `prism.config.toml`, and agents grep them.

## The flows

Nine workflow folders in `workflows/`, each an ordinary `workflow.toml` with its agent files:

| Flow | One ticket per | What it does |
|---|---|---|
| `sv-spec` | block | micro-architecture, contract and verification plan; reviewer; **you approve** |
| `sv-block` | single-clock block | bench from the contract first (it must fail on the empty stub), RTL, lint, elaboration, quick synthesis, "one clock" proof, quick simulation, formal, three seeded bugs the bench must catch, review. RTL author: **Haiku** tier |
| `sv-block-mc` | block with 2+ clocks or resets | as above with CDC/RDC blocking; RTL author: **Sonnet** tier |
| `sv-bugfix` | bug | the only failing-test-first flow: reproducer fails, fix, checks, and the cheaper check that should have caught it |
| `sv-coverage` | hole group | tests for named holes; never an exclusion |
| `sv-integration` | subsystem or top | connect by contract, connectivity, crossings, synthesis, smoke test |
| `sv-regression` | milestone | preflight, smoke on the long run's simulator, **Launch**, the long run by PRISM, read-back, report |
| `sv-regression-manual` | milestone | as above; you run the simulation and press **Results are in** |
| `sv-signoff` | milestone | synthesis and timing with real constraints, a checklist built from evidence, **you sign** |

Cheapest check first; a check with no tool is recorded as "skipped" (never a silent pass) and a
required tool that is missing keeps its gate closed. Experts (11) and their tiers are in
`pack.toml`; the pack names tiers (`fast`, `planning`, `high_stakes`), never models.

## The three messages

| Message | What it does |
|---|---|
| `describe` | returns `pack.toml` as the manifest: experts with agent and skill files, the flows, the setup questions, planner fragments, the layer vocabulary, gate-lint patterns (inline lint suppressions are forbidden), evidence per step, bundled tools |
| `detect` | scores a folder 0-100 with the RTL signals R1-R11 of the detection spec (bounded walk, no process started) and returns reasons and the globs plan lint uses |
| `run` | `prism pack run sv <tool>`: file-only helpers, below. Reply `{exit_code, stdout, stderr}`; `{"unsupported":true}` for `wave-slice` |

### Pack tools (`run`)

Built: `ticket-env`, `skip`, `need`, `no-inline-waivers`, `waiver-audit`, `contract-lint`,
`vplan-lint`, `vplan-check`, `gen-stub`, `contract-check`, `single-domain-check`, `crossings`,
`hier`, `mutants`, `escape-note`, `launch-brief`, plus `version`, `tools`, `block`,
`evidence-list`. `contract-check`, `single-domain-check`, `crossings` and `hier` read the
elaborated design (`$SV_BUILD/ast.json`, which the bundled slang script writes). Crossing analysis
is per module: a flop that reads a variable written in another clock domain.

### Not in v0

`wave-slice` answers `unsupported` (no waveform reader is bundled). `connect-check`,
`smoke-check`, `readback`, `cover-hit`, `sta-check` and `signoff-checklist` are not built: they
exit 2 and say so, so their gates stay **closed** instead of passing. Until they exist,
`sv-integration`, `sv-regression*` and `sv-signoff` stop at those steps. No CDC tool is bundled;
crossings are listed for a person to approve.

## Bundled tools and licences

`scripts/fetch-tools.sh` pins and checks (SHA-256) two Linux x86_64 downloads into `tools/bin`:

| Tool | Version | Licence | Used for |
|---|---|---|---|
| Verible | `v0.0-4306-g230db676` (`linux-static-x86_64`) | Apache-2.0 | default `sv_lint` |
| slang | `v12.2` (`slang-linux-x86_64`) | MIT | default `sv_elab` and `sv_tb_compile` |

The slang build is not fully static (it needs glibc). Notices are in `THIRD_PARTY_LICENSES`. The
pack's own code is MIT (`LICENSE`). The SHA-256 pins were taken from the first download of those
release assets, not from a publisher-signed checksum.

## Layout and tests

```
pack.toml        manifest and PRISM discovery keys     src/        the native library and sidecar
agents/ skills/  prompts (markdown)                    workflows/  the nine flows
prompts/         planner and interview fragments       defaults/   bundled Verible and slang scripts
tests/           fixtures with seeded bugs, recorded elaborated designs (AST JSON)
```

`cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`. Tests cover
`detect`, the manifest, every pack tool, protocol conformance through the C ABI and the sidecar,
and the real tools' exit codes on the seeded-bug designs. Live-tool tests skip when a tool is
missing.
