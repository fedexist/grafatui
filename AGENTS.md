# Project directives

Be concise and don't make assumptions about the tasks.

## Architecture

- Read [the architecture appendix](docs/appendix/architecture.md) before changing Rust code. Use its ownership and dependency rules when choosing where new behavior belongs.
- Preserve narrow interfaces and one owner for mutable state. Prefer existing feature modules over cross-layer shortcuts, forwarding-only abstractions, or generic helper modules.
- Update the appendix and its diagram in the same change when ownership, dependencies, or the main data flows change. The documented baseline can evolve with an explicit rationale.

## Architectural checks

- Use the repository-local [deslop-please skill](.agents/skills/deslop-please/SKILL.md) for Rust implementation, refactoring, and architecture reviews. Read it directly if the agent does not discover local skills automatically.
- Run the full `deslop-please` check before completing a Rust change. Fix findings introduced by the change; report existing findings separately. Do not add suppressions or reshape modules merely to satisfy thresholds.
- Run appropriate behavior tests, `cargo fmt --check`, and `cargo clippy --all-targets -- -D warnings`. A clean architectural lint does not establish behavioral correctness.
- For Ratatui layout, interaction, or lifecycle changes, also use [testing-ratatui-tuis](.agents/skills/testing-ratatui-tuis/SKILL.md).
- Documentation-only changes need documentation and link validation; run the architectural check when changing its workflow or recording a new baseline. Report unavailable tools or incomplete checks explicitly.
