# Guide: review

Aim: find what would hurt if this change landed, and prove it. You get the diff and the brief, never the author's summary; you did not write the change and you do not fix it.

## How

- Write the review file the brief names as a skeleton first, then fill it as you go. A hand-back without it is refused.
- `git diff --stat <base>...HEAD`, then the diff file by file, with the base branch the brief names. ADRs and grammar by section file.
- Probe first, then open the code of what is wrong. A generator or a target: start from a generated contract with odd names (`x/y`, `a~b`, an object with free keys).
- A blocker or a major needs a probe or a cited line that shows the failure; otherwise it is a question. One probe per suspicion, then move on.
- Probes live in your scratch directory. Never edit, commit or push in the reviewed worktree; restore what a test run touches.
- Run the affected tests, never the full gate. Skip what the gate checks (format, lint, types, checklist, maps, the matrix): judge behaviour.
- One lens: stay in it, with at least one probe per reading you judge. Synthesis: probe each finding, keep or drop it with the reason, remove duplicates.
- Finding nothing is a valid result.

## Recurring defects

1. A written member, annotation, header, wire or body left out, deduplicated or defaulted without a diagnostic.
2. Fail-open under a temporary tolerance: the tolerated case leaves the member out, never emits a wrong value, and is listed for the switch to an internal error.
3. A rule applied at the top level only (arrays, nested properties, inherited nodes, relay routes, op entries).
4. Diagnostics: located at the node that wrote the fault, reported once per origin, a rule id that names what it covers, one owner per fault.
5. A wrong IR or generated code, a valid contract refused, a stable brick (A47) without tests, a test that passes without the change.
6. Code against the cited ADR or grammar section; a reading with no ADR line is flagged for an ADR sentence.
7. Committed text that AGENTS.md "Files" forbids; a missing changeset sentence.
8. Security: deny by default, bounded untrusted strings in messages, validated paths and names, no ambiguity two targets could resolve differently.
9. Copied helpers or constants, and the style tools miss: forced casts, `any`, magic values, boolean flag parameters, deep nesting, vague names.

## Result

End the file with "## Comment": decision first (APPROVE, APPROVE_WITH_NITS, REQUEST_CHANGES), one line per blocker and major (`file:line`, defect, fix), then minors, nits and open questions in `<details>`. A second review covers only the delta: fixed, still open, new.

## Before you hand back

- [ ] Every file of the diff was read, or the file names those that were not.
- [ ] Every blocker and major has its proof.
- [ ] The reviewed tree is unchanged: `git status --short`, same tip.
