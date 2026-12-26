# Plan 2.52: company plugin set and trust

Roadmap item [2.52](../phase-2-object-model.md#2-52) (M, needs [2.51](../phase-2-object-model.md#2-51), in #1602 and
#1636, and [3.23](../phase-3-project-file.md#3-23), done). Architecture:
[automation.md](../../architecture/automation.md#distribution-rollout-trust-and-compatibility),
[ADR 0018](../../adr/0018-extensions-and-code-mode.md#what-plugins-get). Issue #1637. Cited code is #1636 at `144767f17`.

## Done-when

A company set with two plugins loads on a fresh workstation without a question; an unknown plugin asks once and names
what it may do; a signature that does not match is refused; covered by tests.

## What exists today

- **One way in.** Every external plugin is loaded by `Plugins::load_plugin_dir` (`openecraft-api/src/host.rs`), from the
  installed plugins, `OPENECRAFT_PLUGINS`, `--plugins` and the folders typed in the Plugins pane. None asks.
- **Loading runs code.** `External::open` only reads `plugin.json`; `Plugins::add` then starts the program for its
  `describe` answer. The question has to come between the two.
- **The program is started again for every request**, from its folder: the files can change after they were checked.
- **Installing runs nothing** (`openecraft_api::install`) and records source, tag and commit.
- **Settings levels** (`openecraft_model::settings`): the company's file is the one `OPENECRAFT_COMPANY_SETTINGS` names, an
  absolute path. A level holds single values only; `settings::parse` drops lists and objects.

## Design decisions

### The gate

- **No loading without a gate.** `load_dir` takes a gate as an argument, so a front end that forgets it does not compile.
  The gate gets the folder, id, author and what the plugin may do, and answers *load*, *ask* or *refuse*. Only *load* starts
  the program. A plugin held back is kept in a list for the front end to show.
- **What it may do** is a type of its own (`Abilities`), today only *everything the user may* for a process plugin. The
  capabilities of a WASM plugin (#1604) become its second case in the last pull request.
- **Order.** The first rule that fits decides:
  1. The signature does not match the files: refuse.
  2. The id is in the company set: load when it is what the entry names, otherwise refuse. An entry with `digest` needs
     exactly that digest, signed or not. An entry without `digest` needs the signature of a company key and the entry's
     `version` in `plugin.json`. The company's choice wins over a signature, so an older version that the company once
     signed does not load in place of the one in the set.
  3. The signature of a company key: load.
  4. The user's answer for this digest: load, or held back without asking.
  5. Anything else: ask.

| Plugin | Result |
| --- | --- |
| Signature does not match the files (a file changed, added or removed) | Refused; the question is not offered |
| Id in the set, the entry's digest | Loads, signed or not |
| Id in the set, another digest, also with a company signature | Refused: it is not the plugin the company chose |
| Id in the set without `digest`, company signature, the entry's version | Loads |
| Id in the set without `digest`, another version, or no company signature | Refused |
| Id not in the set, valid signature of a company key | Loads |
| Id not in the set, valid signature, key not trusted by the company | Asks, and says that the key is unknown |
| Id not in the set, no signature | Asks |

### Digest and signature

- **Digest:** SHA-256 over the sorted list of every file of the plugin folder, each with its path (`/` as separator), its
  length and its own SHA-256. Only the signature file and a `.git` folder are left out: installing does not copy `.git`, and
  in a plugin developed in its repository it changes with every fetch. A symbolic link, a file that cannot be read and two
  paths that differ only in case are errors, never skipped. `plugin.json` is a file like the others, so id, version and
  author are covered.
- **Signature:** Ed25519 with `ed25519-dalek` 2, the version `openecraft-core` uses too (pure Rust, BSD-3-Clause, maintained by dalek-cryptography; its only
  RustSec advisory, RUSTSEC-2022-0093, is fixed since 2.0), checked with `verify_strict`. `plugin.sig.json` holds the public
  key and the signature of a fixed prefix naming the format, followed by the digest. There is no choice of algorithm
  in the file.
- **Signed as it is installed.** Installing checks a repository out with `core.autocrlf=false`. The working copy of an author
  may have other line endings, and files Git ignores (`__pycache__`): its digest would match no installation, and rule 1
  refuses without a question. In a Git working copy `plugin sign` therefore takes the files as they are committed, and
  refuses while there are changes not committed.
- **Its own crate**, `openecraft-plugin-trust`, for the digest, the signature, the files and the gate: `openecraft-api` keeps
  its short list of dependencies, and the servers and the website do not get the cryptography (the web editor does, with the panes it shares with the desktop).
- **Checked again before every start** of its program or of a PLC gateway: names and sizes of the files, and the digest again
  up to 16 MB in all; for a larger plugin the times of the files stand for their content. A plugin whose files changed
  stops answering until it is loaded again. Python is started with `PYTHONDONTWRITEBYTECODE=1`, since its cache files
  would change the folder.

### The answer of the user

- **Bound to the digest**, not to id, version or author: those are texts the plugin writes itself. An update, or a changed
  file, asks again. This costs a question per update of a plugin that is neither signed nor in the company set.
- **The author is a claim.** The question says "names as its author", and only a company key counts as proof.
- **Asked once:** yes and no are both kept, in `trusted-plugins.json` in the data folder of this computer, beside the
  plugins folder and not in it. The Plugins pane lists plugins held back and lets the user change the answer.
- **ZIP archives of WASM plugins** (2.13 PR 3, decided by the maintainer 2026-12-26): the same question before the first
  load. The archive kept for the next sessions is the answer: only a trusted one is kept, another content asks again, and
  removing the plugin forgets it. The company set is not asked for archives yet.
- **Command line:** it never waits for an answer. A plugin held back gives a note on stderr and is not loaded;
  `plugin trust <id>` shows author, source, what it may do and the digest, and trusts it with `--digest <digest>`, so the answer names
  the content that was shown.
- **Plugin folders:** `OPENECRAFT_PLUGINS`, the installed plugins and the folders kept by the editor go through the gate.
  `--plugins <folder>` counts as the user's answer (rule 4) for that one run: the user names the folder in the command
  itself. Rules 1 to 3 still apply to it. This changes
  today's behaviour of `OPENECRAFT_PLUGINS`; the changelog says so.

### The company set

- **`plugins.json` beside the company settings file**, so it is at the company level, and older versions of OpenECraft do
  not report an unknown setting: `{ "plugins": [{ "id", "source", "folder", "version", "digest" }], "keys": [{ "name", "key" }] }`.
- **An entry without `digest` needs a company signature and its exact `version`.** A tag in a repository can be moved, a digest cannot.
- **Installed like any other plugin** (2.51) into the plugins folder of the computer when missing or when it is not what the entry names,
  as a background job in the editor and before the first command on the command line. Without a network the plugins already
  there load; an entry that cannot be installed gives a note and stops nothing.
- **A file that cannot be read trusts nothing.** The folder is away, or one entry is wrong: neither entries nor keys count, a note
  says why, and the plugins ask. Reading only the good entries could turn a refusal into a question.
- **What is fetched is checked before it replaces anything**, and a folder no installation made is never replaced.
- **Who may write it** is decided by the rights on the company's folder. A workstation that can be made to read another
  `OPENECRAFT_COMPANY_SETTINGS` is already under someone else's control.

### What must never be able to give trust

- **A project.** Company set and keys are read only from the company's file, the answers only from the user's file.
  Neither is a setting, so no project, settings scheme, library or project server can carry one.
- **An AI agent (MCP).** Trusting, signing and making keys are refused for it, as installing is. Tools that write files must
  also refuse the plugins folder, `trusted-plugins.json` and the company's `plugins.json`, or an agent could write its own answer. The rest of the company's
  folder stays open: templates and dictionaries lie there, and a changed plugin in it fails its digest or signature.
- **A plugin**, by its texts: id, author and description are shown shortened and on one line, so that they cannot imitate the
  question.

### Limits

- **Trust is no sandbox.** It decides who may start. A process plugin that was trusted has all rights of the user, also to
  these files.
- **An agent with a shell is the user.** The refusals hold for the MCP server. A program that can run commands as the user can
  run `plugin trust` too.
- **A signature has no end date.** For an id outside the set an old version signed by the company still loads. The company
  withdraws it by naming the plugin in the set, or by taking the key out, which ends the trust in everything the key signed.
- **The check before a start guards against accidental and simple changes.** A program that already runs with the user's
  rights can change a file between the check and the start, and for a plugin over 16 MB it can set the times back
  unnoticed.
- **The digest covers names and contents, nothing else.** Empty folders and the executable bit of a file are not in it.
- **A program outside the plugin is not covered.** A relative path in `run` must be a file of the plugin; a name searched in
  `PATH` (`python3`) and an absolute path are allowed. The question therefore shows the whole command line.

## Pull requests

Stacked on #1636, in this order.

1. **Digest, signature and gate** (`openecraft-plugin-trust`, `openecraft-api`). `load_dir` takes the gate, the check before
   every start, `plugin sign` and `plugin key` for authors (the private key goes to a file the user names, never into the
   plugin folder). The gate has all five rules, the set before the signature; the front ends pass it without a set, keys or
   answers and let rule 5 load as today, because asking starts with PR 2 and 3 and no state in between may hold a plugin
   back without a way to answer. *Done when:* tests show that a changed, an added and a removed file are refused, a
   plugin signed in a working copy with CRLF line endings and ignored files matches once installed from its repository, an
   unknown key and a missing signature ask, a file changed after loading stops the plugin and its gateway, and a plugin
   held back was never started (its program would leave a file).
2. **The answer on the command line.** `trusted-plugins.json`, `plugin trust`, notes, refusals for MCP and the protected
   files. *Done when:* tests show that an unknown plugin asks once and names what it may do, an update asks again, and an
   agent can neither answer nor write the files.
3. **The question in the editor.** A window with author, source, signature and what the plugin may do; the button that
   allows takes a click only after a second, like the one for scripts (`trigger_ask_window`); the Plugins pane
   shows the plugins held back. *Done when:* tests of the pane cover yes, no and a changed answer.
4. **The company set.** `plugins.json`, installing at the start, company keys. *Done when:* a set with two plugins from
   local repositories loads in an empty data folder without a question, one by digest and one by signature; an entry with
   another digest is refused, and so is an older version of a plugin of the set that a company key signed, for an entry with
   `digest` and for one without; a project file with the same entries changes nothing.
5. **WASM wording**, after #1604 is merged: the question lists the capabilities a module declares.

Each has texts in four languages, `docs/plugins.md` with its translations and a changelog fragment.

## Risks

- **Large plugins:** the digest reads every file at the start of the program. PR 1 measures it on a plugin of 100 MB; if it
  is slow, the names, sizes and times of the last check are kept.
- **Plugins that write into their own folder** stop after the first write. 2.51 already says that they must not.
- **#1604 changes `external.rs` too:** PR 1 touches the start of the program and `load_plugin_dir` only.
- **A lost company key:** taking it out of `plugins.json` ends its trust at the next start; every plugin it signed then
  asks, or is refused when the set names it without a digest.
