---
title: Every trigger_error site and every HTML engine warning go through one runtime report
author: Guillaume
date: 2026-12-22
branch: m5-sec-web
id: l-57050388
scope: repo
status: active
src: agent
touches:
  - src/codegen_support/runtime/warning_dispatch.rs
---

## Decided
The category, message, file and line of a diagnostic are formatted by one shared runtime routine, not inline at each call site. It cut a trigger_error site from about 360 assembly lines to 245 and gave engine warnings the html_errors layout for free.
In the code: __rt_user_error_report and __rt_error_display in src/codegen_support/runtime/warning_dispatch.rs.

## Tried and ruled out
Emitting both the plain and the HTML layout inline at each site: 58 extra assembly lines per site.
Deciding fileinfo's message escaping at runtime with ini_get: the in-process fileinfo test harness then printed nothing at all, cause not investigated, while a CLI build worked. It also pulled PCRE2 into programs without it when the UTF-8 check was emitted unconditionally.

## Watch out
Interpreter (eval) warnings do not go through this routine and stay plain.
