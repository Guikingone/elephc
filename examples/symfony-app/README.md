# Symfony fixture

A real Symfony application is the large end-to-end target for elephc. The `--web` and
`bin/console` compilations are measured against it and verified on it.

**No application code lives in this repository.** The application is Symfony's code, not
elephc's, so this directory holds only this README. Recreate the app here with the steps
below. Everything you create in this directory is git-ignored, except this file.

## 1. Install Symfony

Requirements:
- **PHP >= 8.4** (developed against 8.5.10), with `ext-ctype` and `ext-iconv`;
- [Composer](https://getcomposer.org/).

`composer create-project` needs an empty target, so create the app next to this directory, then
move it in:

```sh
# from the repository root
composer create-project symfony/skeleton:"8.1.*" /tmp/symfony-app
cp -R /tmp/symfony-app/. examples/symfony-app/
cd examples/symfony-app
composer require "symfony/twig-bundle:8.1.*"
```

The measurements in this repository were taken with the following versions:
- `symfony/framework-bundle` 8.1.4;
- `symfony/console` 8.1.4;
- `symfony/runtime` 8.1.0;
- `symfony/twig-bundle` 8.1.7;
- `symfony/yaml` 8.1.2;
- `twig/twig` 3.28.0.

## 2. Add the fixture's controller and templates

Create one controller, `src/Controller/HelloController.php`. It is a `final` class extending
`AbstractController`, with one action per route, each declared through a `#[Route]` attribute.
The skeleton's `config/routes.yaml` already imports attribute routes. Each route is chosen to
exercise one part of Symfony that the 404 path never reaches.

| Route | Methods | Response |
|---|---|---|
| `/` | GET | renders `hello.html.twig` with `greeting` = `Hello from Symfony`, `engine` = `Twig`, `words` = `['compiled', 'ahead', 'of', 'time']` |
| `/plain` | GET | a plain `Response`: `hello from a compiled controller` followed by a newline |
| `/greet/{name}` | GET | a plain `Response`: `hello `, then the upper-cased `{name}`, then a newline (route argument resolution) |
| `/echo` | GET, POST | a `JsonResponse` with `method`, `query` (all query parameters), `post` (all request parameters) and `path` (the path info) |

The `/` route needs two templates in `templates/`:
- `base.html.twig`: the layout the skeleton's Twig recipe creates.
- `hello.html.twig`: extends `base.html.twig`. Its title block is `Hello`. Its body block has an
  `<h1>` showing `greeting`, a paragraph `Rendered by <engine>.`, and a list with one item per
  word, rendered as `<loop.index>. <word upper-cased>`.

Twig compiles each template to a PHP class at run time and `require`s it. Rendering `/` therefore
also exercises the interpreted-include path.

The default environment is `dev`, and in `dev` the routes are not wired: `php -S` itself answers
404 on every one of them. Pass `APP_ENV=prod APP_DEBUG=0` to exercise the routes.

## 3. Check it with php

Build the production cache, then serve the app with php's built-in server:

```sh
APP_ENV=prod APP_DEBUG=0 php bin/console cache:clear
APP_ENV=prod APP_DEBUG=0 php bin/console cache:warmup
APP_ENV=prod APP_DEBUG=0 php -d variables_order=EGPCS -S 127.0.0.1:8000 -t public public/index.php
curl -s http://127.0.0.1:8000/plain     # -> "hello from a compiled controller"
```

`cache:clear` alone is not enough. Run on a warm cache, it can leave `var/cache/prod` without the
container class and its `.preload.php` (php writes them again at the next boot): the
`cache:warmup` after it always leaves them there.

`php -S` on this app is the reference that every elephc measurement is compared against: byte for
byte for responses, and interleaved for latency. `/no-such-route` exercises the 404 path, through
Symfony's `ErrorHandler`.

## 4. Compile it with elephc

### Native packages

The app links managed native packages, and elephc needs them declared by the project itself.
Declare them once, from the app directory (the first command creates the manifest
`native add` writes into):

```sh
printf '[native]\nschema = 1\n\n[native.dependencies]\n' > elephc.toml
for package in pcre2 libmagic libsodium curl libssh2 nghttp2 openssl zlib libxml2 gmp \
    oniguruma libpq libzip bzip2 xz icu; do
  elephc native add "$package"
done
```

A build that misses one stops before code generation and names every missing package, with the
`elephc native add` command that declares them.

### Build

Symfony's own `config/preload.php` is the only preload a build needs. Add the two settings php
itself reads, and the directory of generated PHP files, to the `elephc.toml` of the app:

```toml
[ini]
"opcache.enable_cli" = true
"opcache.preload" = "config/preload.php"

[build]
include = ["var/cache/prod"]
```

Rebuild the cache, then compile from the app directory. With `elephc` on the `PATH`:

```sh
cd examples/symfony-app
export APP_ENV=prod APP_DEBUG=0
php bin/console cache:clear
php bin/console cache:warmup
elephc build --web --timings --php-version "$(php -r 'echo PHP_VERSION;')" public/index.php
```

The binary is `public/index`. Run it from the app directory with the same `APP_ENV` and
`APP_DEBUG`. `var/cache/prod` must have been generated in that same directory: the cache holds
absolute paths, so a cache copied from another checkout does not build a working binary.

Generate `var/cache` with the PHP version the binary targets. elephc takes that version from
`--php-version`, then from `composer.lock` / `composer.json` (`config.platform.php`),
`.php-version` and `require.php`; `elephc.toml` has no key for it. A project that pins an older
version than the `php` that dumped the cache is refused ("this program needs PHP 8.5") unless
`--php-version` names the one that did, as above.

`php -S -t public` also serves the files of `public/` (the installed assets, for instance). The
binary does so when the build asks for it, with `--web-static=public` or in `elephc.toml`:

```toml
[web]
static = "public"
```

See [Static files](../../docs/beyond-php/web.md#static-files) for what differs from `php -S`; a
front server such as nginx works as well.

### Build the console

The same `elephc.toml` builds `bin/console` for the `prod` environment:

```sh
export APP_ENV=prod APP_DEBUG=0
php bin/console cache:clear
php bin/console cache:warmup
elephc build --timings --php-version "$(php -r 'echo PHP_VERSION;')" --output-dir build bin/console
./build/console about
```

`--output-dir` is required: without it the binary would overwrite the `bin/console` script, and the
build refuses. The binary prints its own path where php prints
`bin/console`, as both print the path they were started with.

`cache:clear` works in the compiled console as long as what it writes is what the build compiled,
up to the values of the container (its build id and time) and the directory it is written in.
After a change of code or configuration the new container holds other code, which the binary
refuses by file name: clear the cache with php, then rebuild.

A file the binary holds no code for is a failed open to `include`: a warning and `false`. Symfony's
file-backed cache pools take that as a miss: a value holding objects and written after the build is
a miss, also right after `save()`. It is computed again: correct, but slower, unless the pools
already exist at build time under `[build] include`.

For a console that answers both `dev` and `prod`, give the build both preloads on the command
line, the `dev` one first and the `prod` one last. They replace the `opcache.preload` of
`elephc.toml`, which holds a single one. Keep `var/cache/dev` out of `[build] include`: the two
environments compile the same Twig templates to classes of the same name. Clear both caches
before every build, because a stale container dump from another debug mode is compiled too.

```sh
APP_ENV=dev APP_DEBUG=0 php bin/console cache:clear
APP_ENV=dev APP_DEBUG=0 php bin/console cache:warmup
APP_ENV=prod APP_DEBUG=0 php bin/console cache:clear
APP_ENV=prod APP_DEBUG=0 php bin/console cache:warmup
APP_ENV=prod APP_DEBUG=0 elephc build --timings --php-version "$(php -r 'echo PHP_VERSION;')" \
  --ini opcache.preload="$PWD/var/cache/dev/App_KernelDevContainer.preload.php" \
  --ini opcache.preload="$PWD/var/cache/prod/App_KernelProdContainer.preload.php" \
  --output-dir build bin/console
```

## What is never committed

- `vendor/**`, from `composer install`.
- `var/cache/**`, generated and environment-specific.
- Compiled elephc output (`public/index*`, `*.s`, `*.o`). A single `.s` for this app is over a
  gigabyte.
- The application's own files: the controller, the templates and the configuration.
