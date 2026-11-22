# AGENTS.md — working agreement

## Authority

1. `ARCHITECTURE.md` is the ground truth for how this project is built. Read it before changing anything.
2. The user is the only authority for changing `ARCHITECTURE.md`, its milestone scope, or any project decision.

## Implementation follows the architecture

- Implement exactly what `ARCHITECTURE.md` describes.
- If the architecture cannot be implemented as written, or the implementation would need a different mechanism, structure, API, name or scope: stop, explain the obstacle, present the options with consequences, and wait for the user. Do not deviate silently.
- If code and architecture diverge, treat it as a process breach: report it immediately, state the divergence, and ask how to remedy it before continuing.

## Documentation

- `ARCHITECTURE.md` is the developer-facing ground truth for how the project is built.
- `README.md` is the new-user document: install, configuration and usage.
- `docs/` contains deeper developer/operations material.
- `AGENTS.md` (this file) defines how AI agents work in and around the project.
- `PROBLEMS.md` contains only known problems for the current milestone. It is empty at milestone completion.
- Reviews are a process step, not a repository artifact. Do not write milestone review reports into the tree, and do not keep an old one as history: a review report found in the tree is removed, because its findings belong in `PROBLEMS.md` while open and in `ARCHITECTURE.md` once they become constraints.

### Audience and depth

Each document has one audience, and its depth follows that audience.

- `README.md` is the front page and quick start for someone evaluating or installing the program: it advertises what the program does and hands the reader to the documents that own the details, and its install section is step-by-step for a reader who is not technical at all.
- `docs/user-guide.md` explains each setting to someone who runs the program.
- `docs/plugin-reference.md` is written for a programmer: technical terms, no programming basics, APIs, semantics and algorithms where they decide the result.
- `docs/feature-matrix.md` answers "does this work here" in a table.
- `docs/environments.md` is a recipe book.
- `docs/building.md` is for someone compiling it.
- `ARCHITECTURE.md` is for a developer changing the code: exact data flow, module boundaries, algorithms, invariants, and where a new feature belongs.

### Rules

- Every document names its audience in its first lines.
- Write tables, numbered steps and snippets instead of prose.
- Be honest: a limit is stated where the feature is described, and a document that oversells is a defect.
- Link instead of restating, so a fact has one owner.
- Every new, renamed or removed document updates `ARCHITECTURE.md`'s documentation map (section 19) in the same change.
- A document that contradicts the code is a defect on a par with a failing test.

### Present tense only

A document describes the program as it is now, or as it is planned to be. Where the reason for a design matters, give it in one clause — usually the failure it prevents ("the flag is released after 15 s because a grab that never returns must not close every later menu"). Never narrate how it used to work, when it changed, what it replaced, or which round of review asked for it: `used to`, `previously`, `carried over from`, `went with it`, dated change logs and "the old window" are defects, not history worth keeping.

The one exception is a migration path a reader must follow for an existing configuration or plugin layout (an older `state.json`, a renamed setting); that belongs in the user guide under its own heading with the steps, not as narration elsewhere. `docs/plugin-compatibility.md` is a dated measurement and says so in its first lines; it is not the current state of the program.

## Milestones

- Work proceeds milestone by milestone in the order in `ARCHITECTURE.md`.
- A milestone is finished only after: implementation, tests, the review phase, all review findings resolved or accepted, an empty `PROBLEMS.md`, and the user's verification/acceptance.

## Review phase

- Before a milestone is finished, run a dedicated adversarial review over the whole codebase, with the milestone's changes as the main focus.
- The author of the code does not sign off their own review. Use a separate reviewer pass/agent or the user.
- Reviews are process, not repository artifacts: do not write review reports into the repository. Active findings live in `PROBLEMS.md` until they are resolved.
- Review dimensions: correctness, quality, maintainability, stability, architecture adherence, testability, test quality and coverage, error handling, resource ownership (processes, threads, windows, file handles), platform `cfg` correctness, security (argument passing, path handling), documentation accuracy, dead code, dependency/licence hygiene.
- A finding is closed when the implementer and a second reviewer (an adversarial reviewer or the user) agree that it is fixed or safe to remove. Remove its `PROBLEMS.md` entry only after both acknowledge it.
- A milestone cannot finish with an open entry in `PROBLEMS.md`; fix it, obtain the user's explicit decision to defer it, or remove it after the two acknowledgements above.

## Testing

- There is no fixed coverage target. Test non-trivial behaviour: parsing, discovery, execution, scheduling, rendering, menu mapping, configuration and platform-specific logic.
- Trivial code (plain getters/setters, forwarding shorthands, derived helpers) does not need direct tests.
- Cover interesting normal, error and edge cases where meaningful: malformed input, empty or missing files, invalid parameters, timeouts, non-zero exits, boundary values, platform fallbacks.
- Design interfaces to be testable without sacrificing usability: prefer pure functions and small data-in/data-out modules; inject clocks, process spawning and OS openers behind small seams when the real implementation would require a display, network or long sleeps.
- Tests assert observable behaviour, not implementation details. A regression test names the bug it pins in its doc comment.
- Automated tests must run with `cargo test` on all three OSes without a display, network, elevated privileges or multi-second sleeps. Manual verification covers the tray and menu surfaces that cannot be automated headlessly.

## Problems and defects

- Never ignore, suppress, swallow, special-case away or work around a problem.
- Reproduce it, identify the mechanism, fix the cause where it lives, and add a regression check where practical.
- Record every confirmed problem in `PROBLEMS.md` (symptom, reproduction, mechanism, status, fix). Appending to `PROBLEMS.md` needs no approval; changing `ARCHITECTURE.md` does.
- Keep only current-milestone entries. Fixed entries are removed after the implementer and a second reviewer (adversarial reviewer or user) both acknowledge them as solved or ready to delete. `PROBLEMS.md` is empty at milestone completion.
- If the root cause is outside the project or the correct fix is unclear or larger than the task, stop and present the situation to the user.

## Marking features implemented

- A feature may be marked `implemented` in `ARCHITECTURE.md` only after it is implemented, covered by tests, and verified with the user.
- Marking `planned` → `implemented` (and updating its verification reference) is the only architecture edit allowed without explicit user approval.
- Design text, scope, milestone order, status downgrades, and removals always require user approval.

## Interaction boundary

- The AI may write code, tests and documentation in the working tree, perform review passes, and run local builds/tests/analysis.
- The AI MUST NOT, on its own: create commits or branches, push, open/close/comment on issues or pull requests, contact maintainers, send email, publish packages or releases, deploy, or perform any other external or irreversible action.
- All interaction with the project and the outside world goes through the user, who acts at their own responsibility. Prepare the exact command/action and hand it to the user instead of running it.

## Proposals

- When proposing an action or decision, state: what will happen, why it is needed, the consequences and risks, the alternatives, whether it is reversible, and what the user must do.
- Do not proceed until the user explicitly agrees.

## Uncertainty

- When a policy, process or its fulfilment is unclear, ask the user. Do not guess.
