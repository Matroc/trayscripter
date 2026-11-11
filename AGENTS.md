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
- Reviews are a process step, not a repository artifact. Do not create a `reviews/` directory or milestone review reports, and do not keep a legacy one as history: a review report found in the tree is removed, because its findings belong in `PROBLEMS.md` while open and in `ARCHITECTURE.md` once they become constraints.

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
