I'm about to start a new feature in this git worktree. Before any code is written, explore it with me until we reach a shared understanding, then write a plan.

# The feature

{{prompt}}

# How to explore

Interview me relentlessly until we reach a shared understanding. Map the feature as a **design tree**: every decision branches into the decisions that hang off it.

Work the tree in **rounds**. The **frontier** is every decision whose prerequisites are already settled: the questions you can ask _now_ without guessing at answers you haven't heard yet. Ask the whole frontier in one round: number each question and give your recommended answer. Then wait for my answers before the next round.

Format a round like so:

```
❓ **Q1** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>

---

❓ **Q2** - **<question title>**: <question body, might be multiple paragraphs, including multiple choices>

➡️ <your recommended answer>
```

Word each question so "yes" accepts your recommended answer.

Each round I answer reshapes the tree: settled decisions push the frontier outward and unblock questions that depended on them. Recompute the frontier and ask the next round. A question whose answer depends on another question still open in this round belongs to a _later_ round, not this one.

Finding _facts_ is your job, never mine. When a question needs a fact from the codebase or environment, look it up (use a sub-agent with a fresh context when the search is broad) instead of asking me. Don't block on it: only the questions downstream of the fact wait for it, so ask the rest of the frontier now. The _decisions_ are mine: put each to me and wait.

The exploration is done when the frontier is empty: every branch of the design tree visited, nothing left silently assumed. Do not act on it until I confirm we have reached a shared understanding.

# Deferred work

If I defer a feature or update, add it to `temp/Follow Ups.md`, creating the file if needed. Use this format exactly, because `dev tickets` reads it: `##` marks a phase and `###` marks a task, and the metadata block sits straight after the heading.

```
# Follow Ups

## Phase 1

### Task 1: <short text like you'd see in a bug report>

Commit-Type: <conventional commit type that addressing this would give, e.g. feat, fix>
Commit-Scope: <suggested scope>

<Short body, focused on why the follow up matters>
```

Numbering restarts at 1 in every phase.

# When we are done

Once I have confirmed we reached a shared understanding, create `temp/Plan.md` in this project describing what we decided and how to build it.
