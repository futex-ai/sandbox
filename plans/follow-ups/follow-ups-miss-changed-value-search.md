# Follow-up items keep old copied values

- **Severity:** Low. **Effort:** Small. **Confidence:** High. **Harder later:** No.
- **Kind:** Needs decision.
- **Category:** Process.
- **Added:** 2026-12-05, from branch
  `calummoore/instabox-terminal-budgets-8jhk`, review round 1, finding 3. It
  holds the blocked wider fix of that finding: option C of its finding
  check, which is option A here. It changes the shared skills repository
  `futex-ai/skills`.
- **Location:** `futex-ai/skills`, as read at its commit `797e97b`:
  `skills/plans/references/follow-up-items.md:157-171` (section "Keeping an
  item current"), `skills/plans/SKILL.md:202-204` (the sentence that sends
  such a change to that section), and `skills/finish-work/SKILL.md:49-60`
  (step 3, "Keep the spec aligned").
- **Reason:** The fix changes the shared skills repository `futex-ai/skills`,
  so it cannot merge with a branch of this repository.

- **Terms:**
  - **Follow-up item:** one file under `plans/follow-ups/` that records work
    that waits until after a merge. It copies every fact that its work needs,
    so that it stands alone.
  - **Shared skills:** the agent rules of the repository `futex-ai/skills`.
    `AGENTS.md` of this repository takes its always-on rules and its
    procedures from them.
  - **Copied value:** a number from the code, such as a limit or a budget,
    that an item states, often with the name of its constant.
  - **Design call:** a choice that an agent makes and records in a plan,
    with its reason and date, when the decision test does not send the
    question to the user.
- **Background:**
  - "Writing an item" in `skills/plans/references/follow-up-items.md` says:
    "Copy every fact that the work needs into the item". So the items of
    this repository copy limits and budgets from the code, for example "the
    2-second `CLEANUP_TIMEOUT`".
  - The first rule of "Keeping an item current" in the same file says: "A
    change that replaces a decision, or edits a protocol section, also
    updates each item that names that decision or section." Its search looks
    in `plans/follow-ups/` for the path and the heading of each edited
    protocol section. It also looks for "the words of each decision that the
    change replaces: its subject and its old choice."
    `skills/plans/SKILL.md:202-204` gives the same trigger.
  - Step 3 of `skills/finish-work/SKILL.md`, "Keep the spec aligned",
    searches `docs/`, `plans/`, and every `README.md` only "When the change
    removes or renames anything".
  - Commit `00d302a` of branch `calummoore/instabox-terminal-budgets-8jhk`
    changed seven InstaBox limits and budgets after a live run. For example,
    `CLEANUP_TIMEOUT` went from 2 to 5 seconds, and `READ_ALLOWANCE` went
    from 5 to 20 seconds. The commit replaced one design call of the plan.
    That call named only three of the seven values, and no recorded decision
    named the others, such as `CLEANUP_TIMEOUT`.
  - The same commit updated two items for a removed function name, as step 3
    asks. It updated no item for a changed value.
  - Review round 1 of that branch found eight open items with the old
    values. One item rejected an option because it assumed that InstaBox
    still shared the 5-second read allowance of Boat. The fix found the
    items with a search of `plans/follow-ups/` for each changed constant name
    and each old value, such as `CLEANUP_TIMEOUT`, "2-second", and "wait plus
    5".
- **Problem:** Neither rule starts when a change edits a value that items
  copy, and neither rule searches for the old value. So eight items kept the
  old InstaBox values until a review found them.
- **Impact if no action:** Each later change of a limit can leave items with
  old values. The next implementer can then size a fix against a wrong limit,
  or reject an option for a reason that is gone. Each case costs a review
  finding and a fix round, and a review can miss an item.
- **Root question:** How does a change that edits a value find each follow-up
  item that copies that value, before the commit?
- **Options:**
  - **A.** Add a search for changed values to the shared rules. Effort:
    Small.
    - In "Keeping an item current", add a trigger: a change to a limit, a
      budget, or another value that an item copies. Its search looks in
      `plans/follow-ups/` for the constant name and the old value. Each item
      that it finds gets the new value with its date. The old value stays
      only as a dated observation.
    - Add the same trigger to the sentence at `skills/plans/SKILL.md:202-204`.
      Add the same search to step 3 of `skills/finish-work/SKILL.md`.
    - Make the change in one pull request in `futex-ai/skills`. Follow its
      `writing-skills` skill, and pass its `tests/run.sh` check.
    - Cost: one more search for each changed value. The rule applies to
      every repository that uses the shared skills.
  - **B.** Change nothing, and leave the search to each review. Effort:
    Small.
    - Cost: each case costs a review finding and a fix round, and a review
      can miss an item.
- **Left out:**
  - A rule under `## Repository rules` of the `AGENTS.md` of this
    repository. That file holds only the rules that are specific to this
    repository, and the procedures live in the shared skills. The gap is in
    a shared procedure.
  - A script or a lint that compares the values in items with the code. It
    is a new check, which only the user can add. The `testing` skill says
    that plans never get a test, except a link check. A script also cannot
    tell which code value an item copies.
  - Items that name only the constant, without its value. "Writing an item"
    requires that each item copies every fact that its work needs.
  - A search step in the `implementation-review` skill only. It finds the
    items after the push, as that review did, so each case still costs a
    fix round. A finds them before the commit with the same search.
- **Wider fix:** A. It moves the search into the change that edits a value,
  in every repository that uses the shared skills. B prevents nothing.
- **Previous examples:**
  - Commit `00d302a` of branch `calummoore/instabox-terminal-budgets-8jhk`:
    eight items kept the old InstaBox budgets, and review round 1 of that
    branch found them.
  - Commit `ed39660` of 4 December 2026: after a merge, it updated 34
    follow-up items for removed code names, moved lines, and a changed wake
    rule.
- **Related:**
  - `plans/follow-ups/follow-ups-cite-pre-split-contract.md`: the same
    section of the shared rules. Its option B also changes "Keeping an item
    current" in `futex-ai/skills`, with a search for each quoted sentence
    that a change edits or moves. One pull request in `futex-ai/skills` can
    carry both changes. Neither item waits for the other.
- **Recommendation:** A. It finds each copied value at the change that edits
  it, before the commit, for the cost of one search.
- **Action:** ask the user, because A changes a shared rule in force in
  another repository, `futex-ai/skills`, and no recorded user decision covers
  that change.
