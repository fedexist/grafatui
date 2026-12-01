---
name: deslop-please
description: Use when implementing or refactoring Rust code in Grafatui, reviewing its architecture, or investigating deslop-please architectural lint findings.
---

# Deslop Please

Run architectural checks from the Cargo workspace root. Read
[the architecture appendix](../../../docs/appendix/architecture.md) for the
project's ownership and dependency contracts.

## Commands

```sh
deslop-please                  # full workspace; required final Rust-change check
deslop-please grafatui::app     # optional focused feedback while working
```

Use `deslop-please --help` for configuration flags. The executable must be on
`PATH`; if missing, report that the check could not run. Do not silently install
or substitute another tool.

The tool checks `module-cycle`, `tangle`, `field-leak`, `shallow-module`,
`wide-directory`, and `long-file`. For each finding, inspect the owner and its
callers, then address the responsibility or dependency that caused it. Keep
review tasks read-only; report proposed corrections instead of applying them.

Keep one owner for mutable state and expose operations or read-only views at
boundaries. Avoid suppression files, forwarding-only facades, mechanical file
splits, and accessor pairs that preserve the same broad mutation surface.
Separate pre-existing findings from those introduced by the current diff.

After relevant changes, rerun the full workspace check and the applicable
behavior tests, formatting, and Clippy checks. Record the command, configuration,
exit status, and findings in the completion report. This tool checks one Cargo
configuration at a time; check additional targets/features when the change
affects them. Zero findings is evidence for the checked configuration, not proof
of sound design or preserved behavior.
