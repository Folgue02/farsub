# For AI agents working on FarSub

This folder is the handoff between work sessions: whoever picks up the work next (another
model, another tool, the same person on another computer) reads it first. It isn't part
of the product: nothing here is built, shipped or read by FarSub. Product decisions live
in `docs/` (see below), not here.

## Read in this order

1. [CONVENTIONS.md](CONVENTIONS.md): how the owner wants the work done. Binding.
2. [STATE.md](STATE.md): where the work stands right now (branches, what's unpushed,
   what's next, open questions).
3. [ARCHITECTURE.md](ARCHITECTURE.md): a map of the code and its main mechanisms.
4. [LOG.md](LOG.md): what was done in each session, newest first.
5. Then the product docs: `docs/SPEC.md` (index of `docs/spec/*.md`, how FarSub behaves
   and why) and `docs/ROADMAP.md` (the road to 1.0).

## Keeping this folder up to date (the standard)

These files are only useful if they're true. Every session that changes the repo:

- **Before ending the session** (or before the owner switches computers), update
  `STATE.md` so it describes the repo as you leave it: current branch, which branches are
  merged or not, what's committed but unpushed, work in progress, the next step, open
  questions waiting on the owner.
- **Add an entry at the top of `LOG.md`**: date, branch, what was done and why, decisions
  the owner made, anything surprising found on the way, what was verified and how. Keep it
  short; the commits hold the details.
- **`CONVENTIONS.md` changes only when the owner states a new preference or rule** (or
  withdraws one). Write down the rule and the reason. Don't record guesses about taste.
- **`ARCHITECTURE.md` changes when a mechanism is added or reshaped**, not for every
  feature.
- Commit these files with the work they describe (or in a separate "Update agent notes"
  commit on the same branch). They follow the same branch rules as everything else.
- Write for a reader with no memory of the conversation: no "as discussed", no "the
  earlier fix"; name files, branches, commands and dates (absolute, `YYYY-MM-DD`).
- Never put secrets, tokens, or the owner's personal details (email, accounts) here.

## Root pointers

`AGENTS.md` and `CLAUDE.md` at the repository root only point here, so tools that read
those files automatically find this folder. Keep them that small.
