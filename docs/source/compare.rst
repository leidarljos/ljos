:description: ljos sits between agent memory and git-backed trackers for agents. The first table sets it beside memory tools that run a model: Mem0, Letta and Zep.
:cover: https://leidarljos.github.io/ljos/_static/og.png

=================
How ljos compares
=================


ljos sits between agent memory and git-backed trackers for agents. The
first table sets it beside memory tools that run a model: Mem0, Letta and
Zep. The second sets it beside tools that keep plain files or git: Basic
Memory, beads and git-bug. Each claim about another tool links to
that tool's own documentation, read on 2026-11-10. A cell that says
"not documented" means the linked pages do not describe the feature. It
does not mean the tool cannot do it.

No shared benchmark covers both memory and coordination, so this page
compares designs, not scores. ljos's own numbers are on
:doc:`What ljos does <introduction>`.

Against model-driven memory
===========================

=================================== ====================================================== =========================================================== ================================================== =======================================================
\                                   ljos                                                   `Mem0 <https://docs.mem0.ai/open-source/overview>`__        `Letta <https://docs.letta.com/concepts/memgpt>`__ `Zep / Graphiti <https://github.com/getzep/graphiti>`__
=================================== ====================================================== =========================================================== ================================================== =======================================================
What it is                          memory, tracker and votes for agents                   memory layer for apps                                       stateful agents                                    temporal context graph
A model writes the memory           no: stored as written                                  yes by default (``infer=True``); ``infer=False`` stores raw the agent edits its own memory                     yes: ingestion runs through a model
Runs with no model or API key       yes                                                    no for the default ``add``                                  no: each agent names a model                       no: you supply a model and an embedder
Where the data lives                Org files, JSON lines and a content-addressed store    Qdrant and SQLite (library defaults)                        MemFS, tracked in git (Agent SDK)                  Neo4j, FalkorDB or Neptune
Review or forgetting                a Free Spaced Repetition Scheduler (FSRS) review clock the model updates or deletes                                "dreaming" in MemFS                                fact invalidation with a time
Record of what work produced        deeds with inclusion receipts                          not documented                                              not documented                                     provenance to source episodes
Agents vote and settle              yes: ``ljos vote``, ``ljos consensus``                 not documented                                              not documented                                     not documented
Model Context Protocol (MCP) server yes, 22 core tools                                     guides per coding agent                                     not documented                                     not documented
Licence                             MIT                                                    Apache-2.0                                                  Apache-2.0                                         Apache-2.0
=================================== ====================================================== =========================================================== ================================================== =======================================================

Against file and git tools
==========================

=================================== =================================================== =================================================================== =============================================== ================================================
\                                   ljos                                                `Basic Memory <https://github.com/basicmachines-co/basic-memory>`__ `beads <https://github.com/steveyegge/beads>`__ `git-bug <https://github.com/git-bug/git-bug>`__
=================================== =================================================== =================================================================== =============================================== ================================================
What it is                          memory, tracker and votes for agents                Markdown notes over MCP                                             issue tracker for agents                        bug tracker in git
A model writes the memory           no: stored as written                               no: people and agents write the files                               no: ``bd remember`` stores the text             not a memory tool
Where the data lives                Org files, JSON lines and a content-addressed store Markdown files                                                      Dolt, a version-controlled SQL database         git objects in the repository
Tickets with a claim                yes: one live claim a ticket                        not documented                                                      yes: ``bd update --claim``                      issues; claim not documented
Blockers between tickets            yes: ``ljos block``                                 not documented                                                      yes: ``bd dep add``                             not documented
Sync between machines               a git remote                                        optional cloud                                                      Dolt remotes                                    a git remote
Agents vote and settle              yes: ``ljos vote``, ``ljos consensus``              not documented                                                      not documented                                  not documented
Mail between agents                 yes: ``ljos send``                                  not documented                                                      yes: message issues with threads                not documented
Checked handover between machines   a BagIt bag, signed when the sender has a key       not documented                                                      not documented                                  not documented
Model Context Protocol (MCP) server yes, 22 core tools                                  yes                                                                 yes: ``beads-mcp``                              not documented
Licence                             MIT                                                 AGPL-3.0                                                            MIT                                             GPL-3.0
=================================== =================================================== =================================================================== =============================================== ================================================

Where each one is ahead
=======================

- **Mem0** extracts facts from a conversation nobody said to remember, then
  adds, updates or deletes them (`add <https://docs.mem0.ai/core-concepts/memory-operations/add>`__).
  ljos keeps only what someone wrote, so it misses those facts.
- **Zep and Graphiti** keep a temporal graph: each fact has the window it
  was true in, and a new fact invalidates an old one with its time kept
  (`concepts <https://help.getzep.com/concepts>`__). ljos keeps the same two
  times on a claim but has no entity graph.
- **Letta** gives the agent tools to edit its own memory and a git-tracked
  memory file system (`SDK page <https://docs.letta.com/concepts/memgpt>`__).
  ljos has no model in the loop, so nothing reorganises memory between turns.
- **Basic Memory** stores Markdown notes with wikilinks that people and
  agents edit together, with semantic search
  (`README <https://github.com/basicmachines-co/basic-memory>`__). ljos's
  memory is short claims, not documents.
- **beads** stores tickets in Dolt, a SQL database with cell-level merge
  and hash-based ids that avoid merge collisions
  (`README <https://github.com/steveyegge/beads>`__). ljos merges Org text
  through git.
- **git-bug** keeps issues inside the project's own git objects and bridges
  them to other trackers (`README <https://github.com/git-bug/git-bug>`__).
  ljos keeps its tracker in a separate repository and has no bridges.

Against Linear, CLAUDE.md memory files and GitHub issues
========================================================

Teams moving to ljos often arrive from one of these three. Each is better than ljos
at something, and the lists below say what. Read on 2026-11-19.

Linear
------

Linear is a hosted tracker for teams. It has cycles, projects, triage, a
GitHub integration, its own agent and an MCP server
(`docs <https://linear.app/docs>`__).

- Why ljos: a ticket is an Org heading in a git repository you own. There
  is no account and no server to run. A claim on a held ticket is refused
  and names the holder, and the tickets sit beside the memory and the
  votes.
- Where Linear is better: it has a web app people open regularly, planning
  views across a team, triage of work nobody planned, integrations with
  GitHub, Slack, Sentry and Jira, and roles and permissions. ljos has no
  web app and no planning views. If people use the tracker more than
  agents do, use Linear.

CLAUDE.md memory files
----------------------

A CLAUDE.md file is Markdown that Claude Code loads at the start of each
session. Claude Code also keeps auto memory, notes it writes itself.
Claude treats both as context, not as enforced configuration
(`docs <https://code.claude.com/docs/en/memory>`__).

- Why ljos: a lesson is one sentence with a review date, shown when a
  prompt bears on it instead of on every session. One store serves Claude
  Code, Cursor and Codex. A lesson an agent writes is labelled
  agent-derived until a person accepts it, and a claim nobody reviews
  sinks in search.
- Where CLAUDE.md is better: it needs no install, lives in the repository,
  and is reviewed in a pull request like code. The model reads all of it
  each session, so nothing depends on a hook picking the right lesson,
  and ljos can miss one that bears on the prompt. It keeps standing
  instructions and architecture as prose, which short claims do not. With
  one runner, one repository and rules that fit on a page, a CLAUDE.md is
  enough.

Plain GitHub issues
-------------------

GitHub Issues tracks bugs, ideas and tasks with sub-issues, projects,
labels, milestones and links to pull requests
(`docs <https://docs.github.com/en/issues/tracking-your-work-with-issues/learning-about-issues/about-issues>`__).

- Why ljos: an agent files, reads and claims tickets from the command line
  with no token and no API call. Only one seat can claim a ticket at a time, and
  ``ljos block`` records what a ticket waits on. The tracker sits in a
  git repository next to the memory and the votes.
- Where GitHub is better: your contributors and users are already there,
  and strangers can file an issue. A pull request can close an issue with
  a keyword, and the web and mobile apps and notifications are done. The
  ljos tracker is a separate repository with no bridge to GitHub issues.

Using them together is reasonable: keep public reports in GitHub Issues
and standing rules in a CLAUDE.md, and put what agents claim and learn in
ljos.

What only ljos does here
========================

Of the seven tools in the table, ljos is the one whose docs describe all
three of these together:

- A ballot per agent and a settle that weighs voters by who turned out
  right (``ljos vote``, ``ljos consensus``, ``ljos learn``).
- A memory written as said, labelled by who said it, with a review clock
  and no model.
- A handover the receiving machine checks before it imports.

Code maps
=========

graphify maps the code.
It writes a knowledge graph of the repository to ``graphify-out/graph.json``, with a source file and line on each node and EXTRACTED or INFERRED on each edge.
ljos remembers what agents learned and tracks their work.
It does not build that graph.
When the file is present, ``ljos recall`` adds the matching nodes.
See :doc:`Use ljos with graphify <howto-graphify>`.

Pick by job
===========

===================================================================== =====================
You want                                                              Look at
===================================================================== =====================
an app that learns facts from chat logs                               Mem0, Zep
an agent that edits its own long-term memory                          Letta
a shared notebook of Markdown for you and the agent                   Basic Memory
a ticket queue for agents with a SQL store                            beads
bugs that travel with the code in git                                 git-bug
a map of the code in this repository                                  graphify
a tracker people plan in, with a web app                              Linear, GitHub Issues
standing instructions the model reads every session                   CLAUDE.md
two or more agents on one tracker, voting, with memory a person wrote ljos
===================================================================== =====================

Sources
=======

Read on 2026-11-10.

- beads: `README <https://github.com/steveyegge/beads>`__ (features, commands, licence), `docs <https://beads.gascity.com/>`__.
- Mem0: `open-source overview <https://docs.mem0.ai/open-source/overview>`__ (default components), `add <https://docs.mem0.ai/core-concepts/memory-operations/add>`__ (extraction, ``infer``), `licence <https://github.com/mem0ai/mem0/blob/main/LICENSE>`__.
- Letta: `SDK page <https://docs.letta.com/concepts/memgpt>`__ (memory blocks, MemFS, channels, self-hosting), `letta-code <https://github.com/letta-ai/letta-code>`__ (current source, Apache-2.0).
- Zep and Graphiti: `Zep concepts <https://help.getzep.com/concepts>`__ (fact invalidation, provenance), `Graphiti README <https://github.com/getzep/graphiti>`__ (graph databases, model and embedder, Apache-2.0).
- Basic Memory: `README <https://github.com/basicmachines-co/basic-memory>`__ (Markdown files, Model Context Protocol server, semantic search, optional cloud, AGPL-3.0).
- git-bug: `README <https://github.com/git-bug/git-bug>`__ (issues in git, bridges, GPL-3.0).
- Linear, read on 2026-11-19: `docs <https://linear.app/docs>`__ (cycles, projects, triage, integrations, agent, MCP server).
- Claude Code memory, read on 2026-11-19: `How Claude remembers your project <https://code.claude.com/docs/en/memory>`__ (CLAUDE.md, auto memory, context not enforced configuration).
- GitHub Issues, read on 2026-11-19: `About issues <https://docs.github.com/en/issues/tracking-your-work-with-issues/learning-about-issues/about-issues>`__ (sub-issues, projects, linked pull requests).
- graphify, read on 2026-11-13: `README <https://github.com/Graphify-Labs/graphify>`__ (``graphify-out/graph.json``, ``graph.schema_version``, the ``/graphify`` skill, Apache-2.0).
