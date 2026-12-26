---
title: "Persistent Web Applications"
description: "Bootstrap one typed PHP application per worker and reuse it across isolated HTTP requests."
sidebar:
  order: 8
---

`--web-lifecycle=application` gives each native web worker its own retained PHP
application. It is opt-in and initially requires `--web-isolation=worker`.
The default `--web-lifecycle=request` retains the existing behavior in every
isolation mode: execute the top level and reset PHP state for each request.

```bash
elephc build --web --web-isolation=worker --web-lifecycle=application bootstrap.php
./bootstrap --listen 127.0.0.1:8080 --workers 4
```

Lifecycle is a compiler option. `pool` and `request` isolation reject application
lifecycle rather than silently changing its semantics.

Projects declaring hosted PHP extensions in `[extension.dependencies]` currently
require request lifecycle. Compilation rejects application lifecycle for those
projects because the hosted Zend request storage cannot preserve application-owned
values across requests. Built-in Elephc bridge crates keep their existing support.

## Typed API

The shared contract uses ordinary PHP:

```php
namespace Elephc\Web;

interface WorkerApplication
{
    public function handle(Request $request): void;
    public function shutdown(): void;
}
```

`Request` is an owned snapshot with four public string properties: `method`,
`uri`, `path`, and `body`. Its constructor accepts those fields in that order.
It contains no borrowed HTTP-buffer pointer or connection handle. The standard
request superglobals remain available for query parameters, forms, cookies,
uploads, server metadata, environment variables, and sessions.

The ElephC-specific bootstrap registers one application:

```php
<?php
require_once __DIR__ . '/application.php';

Elephc\Web\Worker::register(new MyApplication());
```

`Worker::register(WorkerApplication $application): void` owns its argument and
rejects duplicate registration. Registration occurs during bootstrap, before
the entry script finishes. The other `Worker` methods and the generated
`__elephc_web_*` callbacks are reserved adapter implementation details.

Keep native registration in this entry point. Shared framework and application
sources implement the PHP interface and receive the PHP `Request` object.
For execution with the PHP interpreter, load
`src/web_prelude/application/contract.php` from a PHP-specific entry point,
construct the application, call `handle()`, and call `shutdown()` in `finally`.
The ElephC entry gets the contract from the compiler prelude automatically.

See `examples/web-application/`: `application.php` contains the portable counter
application; `main.php` contains its native bootstrap.

From a source checkout:

```bash
target/debug/elephc build --web --web-lifecycle=application examples/web-application/main.php
examples/web-application/main --listen 127.0.0.1:8080 --workers 1
```

Two requests to `/first?value=one` and `/second` show the same worker PID, an
increasing application counter, and the retained previous path. The second
request reports `query value=absent` because its query data is fresh.

## Worker and request lifetime

Each worker runs the original entry script once after fork, before creating
its HTTP listener. Successful registration and normal completion commit the
bootstrap. The application is private to that worker PID; different workers
have independent counters, containers, and caches.

During bootstrap, all superglobals are valid arrays. `$_ENV` and `$_SERVER`
contain the process environment, and request-specific arrays start empty.
Cleanup replaces each request array with a valid empty container before retiring
its old owner. Destructors and shutdown hooks may read or write those containers;
their contents do not describe an active HTTP request and are replaced when the
next request is prepared.

Every request prepares fresh metadata and superglobals, invokes `handle()`,
finishes an active session, and releases request owners. Output buffers and
temporary formatting buffers are drained or retired before returning to the
server. PHP exceptions remain inside generated native callbacks.

The compiler omits per-request environment population when source and autoloaded
code cannot observe `$_ENV`, using the same conservative demand check as the
request lifecycle. Direct access, global or variable-table inspection, eval, and
unknown callable targets retain population. `getenv()` reads the process
environment independently. Bootstrap always receives the complete environment
in both `$_ENV` and `$_SERVER`; request preparation still resets `$_ENV` to a
valid array for internal session storage even when population is omitted.
Opaque calls inside unreferenced callback helpers do not force population.
Referenced and escaped helper names remain conservative, along with implicit
lifecycle methods, inheritance, interfaces, traits, and runtime symbol discovery.

Ordinary globals, function statics, static properties, and application-owned
objects live for the worker. Process registrations, including error handlers
and stream wrapper/filter definitions, also remain worker state. Applications
that install a registration temporarily must restore it in `finally`.
Native extern callback bindings also remain worker state. Final teardown releases
them after PHP and resource cleanup, then collects cycles detached by their captures.
Session deployment settings, request parser controls, `include_path` and `max_execution_time`
are prepared afresh: a request starts from their startup values (`--ini`), whatever bootstrap or
an earlier request set. The application lifecycle records `set_time_limit()` but arms no timer.
Ambient stream-context options and notification callbacks are request scoped;
create them inside `handle()` when needed. Replacing those registrations and
ending a request release their preceding owners.

The heap is non-moving and remains valid across requests. Saving a string,
array, object, or request snapshot in application state preserves its owned
storage, including values constructed during a request. Array copy-on-write
and object identity retain their normal PHP semantics. Replacing a retained
value releases its preceding owner. Request-end cycle collection handles
unreachable managed container/object cycles, and resource inventory pruning
preserves handles whose canonical PHP cell remains owned.
Native closures and arrow functions participate in this ownership graph, including
value and reference captures, nested closures, bound receivers, and Fiber-owned
callbacks. Generator argument and yield/return owners and internal storage in
SplDoublyLinkedList, SplStack, SplQueue and SplFixedArray also participate.
Property hashes in incomplete objects created by `unserialize()` are traced,
including when `allowed_classes` rejects a class.
Suspended Generator and Fiber frames also own their initialized locals. Releasing
an abandoned, suspended coroutine runs its `finally` blocks and releases those
locals before unmapping its stack. Breaking out of an otherwise unretained
generator therefore finishes cleanup in the same request. A temporary generator
used by `yield from` closes before the outer `finally`; a shared generator keeps
its own lifetime. A coroutine retained by the application keeps its frame valid
until it resumes or its last owner releases it.

Errors from `finally` follow the protected request cleanup rules below. Internal
cancellation cannot be caught by PHP or eval catch clauses and is never exposed
as a previous PHP exception. Yield during forced
Generator close and suspension of a force-closed Fiber raise PHP-compatible
errors. Other Fibers can still run from `finally` code. These coroutine
destruction rules also apply in CLI and request lifecycle modes.
A temporary object retaining a callback that captures that object is
collected at the same request boundary. An application-owned callback keeps its
captures alive until the callback's last owner is released.
Application workers collect candidate graphs whose owner counts decreased.
A non-owning cache records paths from retained values to global/static roots.
Validation checks the current owning slots along the path, including array
and service-map entries, and typed value/reference captures in native closures.
Successful and unproved shared prefixes are memoized
only within one callback-free collector preparation pass. Recounts after PHP
destructors start a fresh pass. Reading a retained service does not require tracing
all of its descendants. Detached, replaced, or retagged paths fall back to
ordinary candidate collection. Cyclic destructors, including resurrection
and exceptions, are resolved in the same cleanup pass. Collection is not
deferred to a later request or an allocation threshold.

Bootstrap builds the cache once. Later reconstruction is amortized against
structural scan work on candidate nodes that survived collection. The charge
includes inspected slots, even empty hash entries and scalar or string values.
The runtime rebuilds after earning the previous cache's complete scan cost
(with a minimum of 256 units). A small retained write or saved Request therefore
does not independently rebuild the whole application cache. Unproved values
continue through immediate candidate collection while the cache earns its
rebuild budget; cycle cleanup and destructor timing stay unchanged.

Cache construction visits and sorts the rooted graph. During a preparation
pass, binary searches validate each distinct cached path prefix once, and later
lookups reuse its result. Detached paths are also memoized for that pass, so a
changed ancestor does not cause every descendant to repeat the failed walk.
New or changed large graphs can still require substantial work, and an earned
rebuild can make an individual request slower. The cache owns no PHP values
and uses reusable native metadata outside the configured PHP arena: three
machine words per forest record plus one memo word, with geometric capacity.

An implicitly released stream uses the same descriptor teardown as `fclose()`,
including wrapper/filter callbacks and descriptor metadata. Application-owned
streams retain their handles and metadata until their final owner releases them.

There is no implicit rollback of application state after a failed request.
Retaining an ever-growing request history consumes memory intentionally;
bounded caches should replace or remove old values. Raw pointers and
extern-owned storage keep their existing explicit ownership requirements.

## Declared handler

A front controller that never calls `Elephc\Web\Worker::register()` can still serve through an
application worker when the build names the method that handles one request. Under
`--web --web-lifecycle=application`, the build config carries `Class::method`, either as
`--web-handler Class::method` or as the project's `elephc.toml`:

```toml
[web]
handler = "Vendor\\Runtime\\RunnerInterface::run"
```

`Class` may be a class or an interface. elephc rewrites that method in the class and in every
class that extends or implements it:

- During the bootstrap, a call to the method does not execute. The receiver is registered as the
  worker's application, the bootstrap commits at that point, and the call returns `0`, so an
  `exit(0)` that follows it leaves a committed worker instead of a failed bootstrap.
- For each request the worker calls the method again. Superglobals, output buffers and headers
  are fresh per request, an escaping exception fails only its own request (see
  [failure](#failure-shutdown-and-recycling)) and the next request is served normally.
- `Worker::register()` keeps working; a declared handler never replaces an application that
  already registered. Without a declared handler, nothing is added to the program.

### What stays application-scoped and what is rebuilt per request

A handler is often built from the request it will answer (`new Runner($kernel,
Request::createFromGlobals())`). Replaying the method on the object built at bootstrap would
answer every client with the bootstrap's request, so elephc derives the rule from the program:

- At compile time every `new C(...)` site whose class is the declared class, or extends or
  implements it, has its constructor arguments classified. An argument is request-dependent when
  it reads `$_GET`, `$_POST`, `$_COOKIE`, `$_FILES`, `$_REQUEST`, `$_SESSION`, a per-request
  `$_SERVER` key (`HTTP_*`, `REQUEST_*`, `QUERY_STRING`, `REMOTE_*`, ...) or the whole of
  `$_SERVER`, reads `php://input`, `getallheaders()` and similar, or reaches such code through
  the functions, methods and constructors it calls (methods are matched by name over every
  class). A call through a variable or a dynamic class counts as request-dependent. A plain
  variable argument assigned exactly once in its scope takes the classification of that
  assignment. A parameter takes the classification of the arguments its callers pass (every call
  site of the program is inspected, an unnamed callee does not count there), and a variable
  assigned several times is request-dependent if any assignment is. Those two cannot be
  re-evaluated at the `new` site, so the build fails with a diagnostic naming the site; build the
  request-dependent argument directly in the constructor call. Known limit: for the values
  callers pass through a parameter, a request read that only happens inside a closure or other
  callee the program does not name is not seen, so such a value keeps its bootstrap state.
- The request-independent arguments (the booted kernel, flags, configuration) are evaluated
  once, at bootstrap, and stay application-scoped.
- The request-dependent arguments are re-evaluated for every request from that request's
  superglobals, and a fresh handler is constructed from them and the retained values before the
  method is called. Constructors of such handlers are expected to be cheap.
- A site with no request-dependent argument, or with named or spread arguments, is left alone:
  the object built at bootstrap serves every request.
- A runtime that caches the request in application-scoped storage (`$this->request ??= ...`, a
  static property, a `static` variable) would hand the next request the previous one. The slots
  written from a request-dependent value on the rebuild path are reset before the arguments are
  re-evaluated: a property with a default returns to it, an untyped one to `null`, a typed one
  without a default (readonly included) is emptied back to uninitialized and the old value is
  released, so its destructor runs once. Only the generated factory may empty a readonly
  property; a user's `unset()` of an initialised one still throws, as in php.

#### The freshness check of debug builds

A compiler built with debug assertions (the one the test suite uses) also checks that every
request-dependent argument is a new object for each request. If an argument evaluates to the
very object an earlier request, or the bootstrap, was served, the request fails with:

```
web handler: argument #2 of `App\Runner` is the very object an earlier request was served:
the request-derived value is cached where the per-request reset does not reach
```

Read it as: argument number 2 (counting from 1) of the constructor call of that class was
cached somewhere the reset above cannot see, for instance behind a closure or `call_user_func`
that the analysis does not follow. Release builds skip the check. It can also fire on an argument
the analysis only conservatively treats as request-dependent but that really is an
application-wide singleton (a service locator read through a global, say): then the argument is
not request state, and the fix is to stop that value reaching a request-dependent source (a
superglobal read, a call through a variable) in the code the site's argument runs.

## What persists between requests

An application worker keeps PHP object and static state (the point of the lifecycle) and
resets request input and output: superglobals, headers, status, output buffers, sessions.
Engine settings a request changes are restored to their bootstrap values before the next
request, as php-fpm would start each request fresh: `error_reporting()`, `umask()` and the
working directory (`chdir()`), the default timezone, the values `ini_set()` / `ini_restore()` changed (journalled by the
`ini_set()` wrapper, replayed before the request runs) and the `set_error_handler()` /
`set_exception_handler()` stacks (a request's registrations are unwound to what the bootstrap
left; a request that pops a handler the bootstrap registered is not reinstated). The restore is flag-driven and costs one load and one
branch when nothing changed. Constants a request creates are forgotten too, whether
`define()` names them literally or at run time, and whether compiled code or `eval()` defined them
(the bootstrap's stay), so a later request can test and define the same name afresh. `precision`
and `serialize_precision` are restored with the other `ini_set()` values.

As in every `--web` program and under php-fpm, `html_errors` is on unless `--ini html_errors=0` is given, so warnings, fatal
errors and the uncaught-exception report use php's HTML layout; `ini_set('html_errors', …)`
switches it for the rest of the request.

A PHP fatal error in one request (`E_USER_ERROR`, a `memory_limit` exhaustion) is contained: the
failing request gets its response, with status `500` when `display_errors` is off and the fatal
message when it is on,
and the worker then recycles gracefully (the response says `Connection: close`, the worker stops
accepting and the supervisor starts a fresh one that re-runs the bootstrap). Other requests are not
dropped. A worker that dies outside a request, or before it is ready, is respawned after a short
backoff; only a worker that dies before it is ready counts toward the give-up limit, and a master
that gives up exits non-zero.

## Failure, shutdown, and recycling

- An uncaught PHP `Throwable` is answered as php-fpm answers it: before response commitment the
  status is 500 when `display_errors` is off and the script chose no other status, and otherwise
  the response keeps its status (200 by default) and shows the report. An already-committed
  response is aborted. Request cleanup still runs, and the
  next request can use the same application. Earlier application mutations
  remain visible.
- Failed bootstrap, missing registration, duplicate registration, or early
  return before bootstrap completion prevents that worker from accepting
  requests. Partial PHP state is released. The existing supervisor replaces
  failed workers and stops repeated bootstrap failures, including slow failures.
  Uncaught bootstrap exceptions are logged with their class, message, file,
  and line before the failed worker exits.
- A partially bootstrapped application is released without calling its
  application `shutdown()` hook. A successfully bootstrapped application gets
  one hook call during graceful worker termination or planned recycling.
- On `SIGTERM` or `SIGINT`, an application worker stops accepting and drains
  active connections before shutdown. `--max-requests` uses the same drain,
  then the supervisor starts a new PID with a new bootstrap.
  Termination signals are deferred while a PHP callback runs, including blocking
  socket reads with receive deadlines. The execution-timeout watchdog remains active.
  Processes created by native or evaluated PHP inherit the application's signal mask
  without the worker's added termination blocking, so child termination and shell
  timeout behavior remain available. Fork children also drop inherited cooperative
  worker handlers while preserving PHP-installed signal handlers and ignored signals.
  Changes to other signal-mask bits survive bootstrap and request callbacks.
- A throwing shutdown hook is logged; remaining teardown still runs. Fatal
  process errors, execution-timeout termination, and `SIGKILL` cannot guarantee
  application hooks. The operating system reclaims the terminated process.

Final teardown detaches and releases remaining global/static owners under protected
cleanup. It keeps the heap and exception frames valid until callbacks finish; process
exit reclaims the final arena.

`opcache.preload` remains independent: it executes once in the master before
fork. Its PHP objects are not the application's retained context. Each worker
performs its own application bootstrap after retiring inherited PHP request
state. Existing request-lifecycle web modes retain their full arena reset.
