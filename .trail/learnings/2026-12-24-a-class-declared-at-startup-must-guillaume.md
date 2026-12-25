---
title: "A class declared at startup must have every parent declared before it, wherever that parent's declaration happens"
author: Guillaume
date: 2026-12-24
branch: m5-intl-release
id: l-31239702
scope: repo
status: active
src: agent
touches:
  - src/autoload/parents_first.rs
  - src/pipeline.rs
---

## Decided
Every parent, trait and interface of a startup class is declared before the program starts, even when the only event that declares it sits in a function body or later in the preload script. A class stays lazy only when something it names is not in the build at all, and the build prints a note for it.

## Tried and ruled out
Leaving such a class lazy until first use. A file may declare several classes and only the one with the file's name can be found by an autoloader, so the others were reported as not found (Symfony's extension-merging pass). Ordering only the autoload-spliced classes also missed the classes the preload script brings.

## Watch out
The ordering must run after the conditional declaration passes, or some activation events do not exist yet. A moved name must have every other event deactivated.

In the code: src/autoload/parents_first.rs, called from src/pipeline.rs.
