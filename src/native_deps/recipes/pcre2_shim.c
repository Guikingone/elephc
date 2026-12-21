#include <stdint.h>
#include <stddef.h>
#include <limits.h>
#include <locale.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pthread.h>
#if defined(__APPLE__)
#include <TargetConditionals.h>
#endif
#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>
#include <pcre2posix.h>

/* Private continuation flag (an exec eflag); PCRE2 10.47 handles UTF-8, CRLF and empty retries.
   The compile cflags below start at 0x2000 and never meet it: eflags and cflags are separate
   words. */
#define ELEPHC_PCRE2_GLOBAL_NEXT (1u << 16)
/* Private compile flags for PHP modifiers pcre2posix has no bit for (REG_EXTENDED is 0).
 * They sit above every REG_* compile flag and are cleared before the POSIX record keeps
 * the remaining flags. */
#define ELEPHC_PCRE2_EXTENDED 0x2000
#define ELEPHC_PCRE2_ANCHORED 0x4000
#define ELEPHC_PCRE2_DOLLAR_ENDONLY 0x8000
#define ELEPHC_PCRE2_NO_AUTO_CAPTURE 0x20000
#define ELEPHC_PCRE2_DUPNAMES 0x40000
#define ELEPHC_PCRE2_CASELESS_RESTRICT 0x80000
/* Private /r bit on the filter bridge's raw-PCRE2-option ABI. It is not a POSIX cflag and
 * never reaches preg->re_cflags. */
#define ELEPHC_PCRE2_FILTER_CASELESS_RESTRICT 0x08000000
#define ELEPHC_PCRE2_PRIVATE_COMPILE_FLAGS (ELEPHC_PCRE2_EXTENDED | ELEPHC_PCRE2_ANCHORED \
    | ELEPHC_PCRE2_DOLLAR_ENDONLY | ELEPHC_PCRE2_NO_AUTO_CAPTURE | ELEPHC_PCRE2_DUPNAMES \
    | ELEPHC_PCRE2_CASELESS_RESTRICT)
/* Private exec statuses for PCRE2 match errors POSIX has no code for. They sit above
 * every REG_* value so PHP's PREG_RECURSION_LIMIT_ERROR and PREG_BAD_UTF8_OFFSET_ERROR
 * survive the opaque ABI. */
#define ELEPHC_PCRE2_DEPTH_LIMIT 0x103
#define ELEPHC_PCRE2_BAD_UTF_OFFSET 0x105
#define ELEPHC_PCRE2_JIT_STACK_LIMIT 0x106

/* Maps a failed pcre2_match() result to the exec ABI status, keeping each category
 * php-src's pcre_handle_exec_error() tells apart: the match limit (REG_ESPACE), the
 * depth limit, malformed UTF-8 (REG_INVARG), a bad UTF-8 offset, the JIT stack limit, and everything else,
 * heap limit and out-of-memory included, as an internal error (REG_ASSERT). */
static int32_t elephc_pcre2_match_status(int result)
{
    if (result == PCRE2_ERROR_NOMATCH) return REG_NOMATCH;
    if (result == PCRE2_ERROR_MATCHLIMIT) return REG_ESPACE;
    if (result == PCRE2_ERROR_DEPTHLIMIT) return ELEPHC_PCRE2_DEPTH_LIMIT;
    if (result == PCRE2_ERROR_BADUTFOFFSET) return ELEPHC_PCRE2_BAD_UTF_OFFSET;
    if (result == PCRE2_ERROR_JIT_STACKLIMIT) return ELEPHC_PCRE2_JIT_STACK_LIMIT;
    if (result <= PCRE2_ERROR_UTF8_ERR1 && result >= PCRE2_ERROR_UTF8_ERR21) return REG_INVARG;
    return REG_ASSERT;
}

/* Reports whether a pattern needs character tables built from the current LC_CTYPE.
 *
 * php-src builds them only once setlocale() has selected an LC_CTYPE other than "C"
 * (BG(ctype_string)); until then it compiles with PCRE2's built-in tables. A compiled
 * program starts in PHP's startup LC_CTYPE, "C.UTF-8" or "C", so both names keep the
 * built-in tables: glibc classifies single bytes alike under them, but Darwin's
 * C.UTF-8 maps Latin-1 and would widen \w and /i. The one difference left is a program
 * that selects C.UTF-8 itself, where php-src on Darwin builds the Latin-1 tables. */
static int elephc_pcre2_wants_locale_tables(void)
{
    const char *name = setlocale(LC_CTYPE, NULL);

    if (name == NULL) return 0;
    return strcmp(name, "C") != 0 && strcmp(name, "C.UTF-8") != 0
        && strcmp(name, "C.utf8") != 0;
}

/* Compiles one pattern, with character tables for the current libc locale when
 * elephc_pcre2_wants_locale_tables() asks for them.
 *
 * PHP's pcre extension does not change LC_CTYPE; PCRE2 receives the locale's ctype
 * tables explicitly. pcre2_code_copy_with_tables gives the compiled code its own copy
 * so the temporary table block can be freed before returning. */
static pcre2_code *elephc_pcre2_compile_locale(
    const uint8_t *pattern,
    PCRE2_SIZE length,
    uint32_t options,
    uint32_t extra_options,
    int *errorcode,
    PCRE2_SIZE *erroffset)
{
    const uint8_t *tables = elephc_pcre2_wants_locale_tables() ? pcre2_maketables(NULL) : NULL;
    pcre2_compile_context *context = pcre2_compile_context_create(NULL);
    pcre2_code *code;

    if (context != NULL && tables != NULL) {
        pcre2_set_character_tables(context, tables);
    }
    if (extra_options != 0) {
        if (context == NULL) {
            *errorcode = PCRE2_ERROR_NOMEMORY;
            *erroffset = 0;
            if (tables != NULL) {
                pcre2_maketables_free(NULL, tables);
            }
            return NULL;
        }
        pcre2_set_compile_extra_options(context, extra_options);
    }
    code = pcre2_compile((PCRE2_SPTR)pattern, length, options,
        errorcode, erroffset, context);
    if (context != NULL) {
        pcre2_compile_context_free(context);
    }
    if (code != NULL && tables != NULL) {
        pcre2_code *owned = pcre2_code_copy_with_tables(code);
        if (owned == NULL) {
            pcre2_code_free(code);
            code = NULL;
            *errorcode = PCRE2_ERROR_NOMEMORY;
        } else {
            pcre2_code_free(code);
            code = owned;
        }
    }
    if (tables != NULL) {
        pcre2_maketables_free(NULL, tables);
    }
    return code;
}

/* Translates the exec-independent compile flags into PCRE2 compile options, as php-src maps
 * the PHP modifiers: /x PCRE2_EXTENDED, /A PCRE2_ANCHORED, /D PCRE2_DOLLAR_ENDONLY,
 * /n PCRE2_NO_AUTO_CAPTURE, /J PCRE2_DUPNAMES and /r PCRE2_EXTRA_CASELESS_RESTRICT.
 * Compiling through pcre2_compile() instead of pcre2_regcomp() keeps the verbs PCRE2 accepts
 * only at the very start ((*UTF), (*ANYCRLF), (*LIMIT_...)) in front of the pattern. */
static uint32_t elephc_pcre2_native_options(uint32_t cflags, uint32_t *extra_options)
{
    uint32_t options = 0;

    *extra_options = 0;
    if ((cflags & REG_ICASE) != 0) options |= PCRE2_CASELESS;
    if ((cflags & REG_NEWLINE) != 0) options |= PCRE2_MULTILINE;
    if ((cflags & REG_DOTALL) != 0) options |= PCRE2_DOTALL;
    if ((cflags & REG_NOSPEC) != 0) options |= PCRE2_LITERAL;
    if ((cflags & REG_UTF) != 0) options |= PCRE2_UTF;
    if ((cflags & REG_UCP) != 0) options |= PCRE2_UCP;
    if ((cflags & REG_UNGREEDY) != 0) options |= PCRE2_UNGREEDY;
    if ((cflags & ELEPHC_PCRE2_EXTENDED) != 0) options |= PCRE2_EXTENDED;
    if ((cflags & ELEPHC_PCRE2_ANCHORED) != 0) options |= PCRE2_ANCHORED;
    if ((cflags & ELEPHC_PCRE2_DOLLAR_ENDONLY) != 0) options |= PCRE2_DOLLAR_ENDONLY;
    if ((cflags & ELEPHC_PCRE2_NO_AUTO_CAPTURE) != 0) options |= PCRE2_NO_AUTO_CAPTURE;
    if ((cflags & ELEPHC_PCRE2_DUPNAMES) != 0) options |= PCRE2_DUPNAMES;
#ifdef PCRE2_EXTRA_CASELESS_RESTRICT
    /* php-src maps /r only when PCRE2 has the option (10.43+); the pinned 10.47 does. */
    if ((cflags & ELEPHC_PCRE2_CASELESS_RESTRICT) != 0) {
        *extra_options |= PCRE2_EXTRA_CASELESS_RESTRICT;
    }
#endif
    return options;
}

/* Per-thread state shim-wide: the preg_last_error() record, the compile warning, the pending
 * delimiter failure and the compiled-pattern cache are all thread-local, so concurrent worker
 * threads never share a mutable word or a returned buffer. */
#define ELEPHC_TLS __thread

#if defined(__APPLE__) && TARGET_OS_IPHONE
/* iOS forbids runtime code generation: the managed recipe builds PCRE2 without JIT there and the
 * shim never asks for it. */
#define ELEPHC_PCRE2_JIT_ALLOWED 0
#else
#define ELEPHC_PCRE2_JIT_ALLOWED 1
#endif

/* The JIT stack php-src allocates (PCRE_JIT_STACK_MIN_SIZE / PCRE_JIT_STACK_MAX_SIZE). */
#define ELEPHC_PCRE2_JIT_STACK_MIN (32U * 1024U)
#define ELEPHC_PCRE2_JIT_STACK_MAX (192U * 1024U)
/* Private exec status for PCRE2_ERROR_JIT_STACKLIMIT; preg_last_error() reports 6. */
#define ELEPHC_PCRE2_JIT_STACK_LIMIT_ERROR 6

/* php's pcre.jit, pcre.backtrack_limit and pcre.recursion_limit for the calling thread, as php
 * keeps them per request: what ini_set() moved them to, starting from php's defaults. */
typedef struct elephc_pcre2_v1_ini_values {
    int32_t jit;
    int64_t backtrack_limit;
    int64_t recursion_limit;
} elephc_pcre2_v1_ini_values;


typedef struct elephc_pcre2_v1_entry {
    struct elephc_pcre2_v1_entry *hash_next;
    struct elephc_pcre2_v1_entry *lru_prev;
    struct elephc_pcre2_v1_entry *lru_next;
    uint64_t hash;
    char *pattern;
    size_t length;
    uint32_t cflags;
    char *locale;          /* LC_CTYPE name the tables were built for; NULL = built-in tables */
    pcre2_code *code;
    uint32_t capture_count;
    size_t bytes;
    int refs;              /* the cache's own reference plus one per live handle (atomic) */
    pcre2_match_data *spare; /* one idle match-data block, lent to the next handle (atomic swap) */
} elephc_pcre2_v1_entry;

typedef struct elephc_pcre2_v1_handle {
    regex_t regex;
    size_t slot_count;
    int anchored;
    /* The cache entry whose reference this handle holds, or NULL when the handle owns its code
       (a pattern too large to cache, or a cache that could not be allocated). */
    elephc_pcre2_v1_entry *entry;
    int owns_code;
} elephc_pcre2_v1_handle;

/* Compiled patterns kept per thread, as php's own PCRE cache keeps them per process.
 *
 * Every preg_* call compiles its pattern, and a request of a real application calls preg_* on
 * the same few hundred patterns again and again. A compiled pattern is read-only while it
 * matches, so one can serve every handle; each handle gets its own match data, so a pattern
 * used again while a match on it is in progress (a preg_replace_callback callback running the
 * same pattern) never shares state with the outer call.
 *
 * The key is the pattern bytes, the compile flags AND the LC_CTYPE identity the character
 * tables were built from: a pattern compiled before setlocale() must not be served after it.
 * The cache is bounded by entries (php's 4096) and by bytes (pattern + compiled code + JIT code);
 * once full the least recently used entry is evicted, so a program that builds patterns from
 * its data keeps caching the hot ones instead of recompiling forever. Entries are reference
 * counted (atomically) because a handle may outlive its entry's eviction, and may be freed on
 * another thread. A pattern that fails to compile is never cached, so its warning is raised on
 * every call, as php raises it. */
#define ELEPHC_PCRE2_CACHE_BUCKETS 8192U
#define ELEPHC_PCRE2_CACHE_LIMIT 4096U
#define ELEPHC_PCRE2_CACHE_BYTE_LIMIT ((size_t)32U * 1024U * 1024U)

typedef struct elephc_pcre2_v1_cache {
    elephc_pcre2_v1_entry **buckets;
    elephc_pcre2_v1_entry *head;   /* most recently used */
    elephc_pcre2_v1_entry *tail;   /* least recently used */
    size_t count;
    size_t bytes;
} elephc_pcre2_v1_cache;
#define ELEPHC_PCRE2_STRIP_SLOTS 16U
#define ELEPHC_PCRE2_STRIP_MAX 512U

typedef struct elephc_pcre2_v1_strip_slot {
    uint32_t length;       /* 0 = empty */
    uint32_t body_offset;
    uint32_t body_length;
    uint64_t flags;
    uint8_t raw[ELEPHC_PCRE2_STRIP_MAX];
} elephc_pcre2_v1_strip_slot;

/* Handles kept per thread for reuse. */
#define ELEPHC_PCRE2_HANDLE_POOL 16

/* Offset-pair slots a thread keeps ready for the capture runtime (16 bytes each). */
#define ELEPHC_PCRE2_PAIRS_SLOTS 16U

/* Every per-thread word of the shim lives in ONE thread-local struct. A thread-local access
 * costs a `_tlv_get_addr` call on Darwin, so a call that touches a dozen variables paid a dozen
 * of them; with one struct the compiler resolves the address once per function. */
/* The heap-resource members of a thread's state: the compiled-pattern cache, the match context
 * and its JIT stack, the idle-handle pool and the lent offset-pair buffer. They live in ONE
 * heap block per thread, not in the `__thread` struct, because the thread-exit destructor must
 * free them from its ARGUMENT: on Darwin a thread's `__thread` block is itself released by a
 * pthread-key destructor that may run first, leaving this shim's destructor a zeroed block and
 * the memory leaked. The block is never freed (about 700 bytes per thread that used a preg_*
 * function), so a pair vector still lent to another thread can always be given back, and a
 * preg_* call made by a later key destructor finds an empty, valid state instead of a stale one.
 *
 * `pairs_tag` and `pairs_owner` sit directly before `pairs_buf`: a lent vector carries a
 * 16-byte header either way, so pairs_release() identifies what it is handed by its tag, never
 * by comparing with the releasing thread's own buffer. */
typedef struct elephc_pcre2_v1_owned {
    elephc_pcre2_v1_cache cache_state;
    pcre2_match_context *match_context;
    pcre2_jit_stack *jit_stack;
    elephc_pcre2_v1_handle *handle_pool[ELEPHC_PCRE2_HANDLE_POOL];
    int handle_pool_count;
    int pairs_busy;                                   /* atomic: released by any thread */
    uint64_t pairs_tag;                               /* ELEPHC_PCRE2_PAIRS_POOLED */
    struct elephc_pcre2_v1_owned *pairs_owner;        /* this block */
    int64_t pairs_buf[ELEPHC_PCRE2_PAIRS_SLOTS * 2];
} elephc_pcre2_v1_owned;

/* Header tags of a lent offset-pair vector. */
#define ELEPHC_PCRE2_PAIRS_MALLOCED 0x70616972734d414cULL
#define ELEPHC_PCRE2_PAIRS_POOLED 0x7061697273504f4cULL

typedef struct elephc_pcre2_v1_tls_state {
    elephc_pcre2_v1_owned *elephc_pcre2_v1_owned_block;
    elephc_pcre2_v1_ini_values elephc_pcre2_v1_ini_current;
    int elephc_pcre2_v1_match_context_ready;
    uint64_t elephc_pcre2_v1_locale_seen;
    int elephc_pcre2_v1_locale_known;
    char elephc_pcre2_v1_locale_name[256];
    elephc_pcre2_v1_strip_slot elephc_pcre2_v1_strip_memo[ELEPHC_PCRE2_STRIP_SLOTS];
    int32_t elephc_pcre2_v1_error;
    int elephc_pcre2_v1_compile_failed;
    int elephc_pcre2_v1_compile_errorcode;
    PCRE2_SIZE elephc_pcre2_v1_compile_erroffset;
    char elephc_pcre2_v1_warning[512];
    int32_t elephc_pcre2_v1_pending_kind;
    uint32_t elephc_pcre2_v1_pending_byte;
    int32_t elephc_pcre2_v1_failure_kind;
    uint32_t elephc_pcre2_v1_failure_byte;
} elephc_pcre2_v1_tls_state;

static ELEPHC_TLS elephc_pcre2_v1_tls_state elephc_pcre2_v1_tls = { .elephc_pcre2_v1_ini_current = {1, 1000000, 100000}, .elephc_pcre2_v1_locale_seen = UINT64_MAX };
#define elephc_pcre2_v1_ini_current (elephc_pcre2_v1_tls.elephc_pcre2_v1_ini_current)
#define elephc_pcre2_v1_cache_state (elephc_pcre2_v1_owned_get()->cache_state)
#define elephc_pcre2_v1_match_context_ready (elephc_pcre2_v1_tls.elephc_pcre2_v1_match_context_ready)
#define elephc_pcre2_v1_locale_seen (elephc_pcre2_v1_tls.elephc_pcre2_v1_locale_seen)
#define elephc_pcre2_v1_locale_known (elephc_pcre2_v1_tls.elephc_pcre2_v1_locale_known)
#define elephc_pcre2_v1_locale_name (elephc_pcre2_v1_tls.elephc_pcre2_v1_locale_name)
#define elephc_pcre2_v1_strip_memo (elephc_pcre2_v1_tls.elephc_pcre2_v1_strip_memo)
#define elephc_pcre2_v1_error (elephc_pcre2_v1_tls.elephc_pcre2_v1_error)
#define elephc_pcre2_v1_handle_pool_count (elephc_pcre2_v1_owned_get()->handle_pool_count)
#define elephc_pcre2_v1_compile_failed (elephc_pcre2_v1_tls.elephc_pcre2_v1_compile_failed)
#define elephc_pcre2_v1_compile_errorcode (elephc_pcre2_v1_tls.elephc_pcre2_v1_compile_errorcode)
#define elephc_pcre2_v1_compile_erroffset (elephc_pcre2_v1_tls.elephc_pcre2_v1_compile_erroffset)
#define elephc_pcre2_v1_warning (elephc_pcre2_v1_tls.elephc_pcre2_v1_warning)
#define elephc_pcre2_v1_pending_kind (elephc_pcre2_v1_tls.elephc_pcre2_v1_pending_kind)
#define elephc_pcre2_v1_pending_byte (elephc_pcre2_v1_tls.elephc_pcre2_v1_pending_byte)
#define elephc_pcre2_v1_failure_kind (elephc_pcre2_v1_tls.elephc_pcre2_v1_failure_kind)
#define elephc_pcre2_v1_failure_byte (elephc_pcre2_v1_tls.elephc_pcre2_v1_failure_byte)
#define elephc_pcre2_v1_match_context (elephc_pcre2_v1_owned_get()->match_context)
#define elephc_pcre2_v1_jit_stack (elephc_pcre2_v1_owned_get()->jit_stack)
#define elephc_pcre2_v1_handle_pool (elephc_pcre2_v1_owned_get()->handle_pool)
#define elephc_pcre2_v1_jit_enabled (elephc_pcre2_v1_ini_current.jit)

static pthread_key_t elephc_pcre2_v1_exit_key;
static pthread_once_t elephc_pcre2_v1_exit_once = PTHREAD_ONCE_INIT;

static void elephc_pcre2_v1_cache_clear(void *owned);

static void elephc_pcre2_v1_make_exit_key(void) {
    (void)pthread_key_create(&elephc_pcre2_v1_exit_key, elephc_pcre2_v1_cache_clear);
}

/* Builds the calling thread's heap block and registers it as the exit destructor's argument.
 * Out of memory here is unrecoverable for a regex call, so it aborts like a failed malloc in
 * libc would. */
static elephc_pcre2_v1_owned *elephc_pcre2_v1_owned_create(void) {
    elephc_pcre2_v1_owned *owned = (elephc_pcre2_v1_owned *)calloc(1, sizeof(*owned));

    if (owned == NULL) {
        abort();
    }
    owned->pairs_tag = ELEPHC_PCRE2_PAIRS_POOLED;
    owned->pairs_owner = owned;
    elephc_pcre2_v1_tls.elephc_pcre2_v1_owned_block = owned;
    (void)pthread_once(&elephc_pcre2_v1_exit_once, elephc_pcre2_v1_make_exit_key);
    (void)pthread_setspecific(elephc_pcre2_v1_exit_key, owned);
    return owned;
}

/* The calling thread's heap block, created on first use. */
static inline elephc_pcre2_v1_owned *elephc_pcre2_v1_owned_get(void) {
    elephc_pcre2_v1_owned *owned = elephc_pcre2_v1_tls.elephc_pcre2_v1_owned_block;

    return __builtin_expect(owned != NULL, 1) ? owned : elephc_pcre2_v1_owned_create();
}

/* Drops one reference; the last one frees the compiled code and the key. */
static void elephc_pcre2_v1_entry_unref(elephc_pcre2_v1_entry *entry) {
    if (__atomic_sub_fetch(&entry->refs, 1, __ATOMIC_ACQ_REL) == 0) {
        if (entry->spare != NULL) {
            pcre2_match_data_free(entry->spare);
        }
        pcre2_code_free(entry->code);
        free(entry->pattern);
        free(entry->locale);
        free(entry);
    }
}

/* Mixes one 64-bit word into a running hash (a multiply and an xor-shift: full avalanche on the
 * high bits is not needed, the table masks the low ones after a final fold). */
static inline uint64_t elephc_pcre2_v1_mix(uint64_t hash, uint64_t word) {
    hash = (hash ^ word) * 0x9e3779b97f4a7c15ULL;
    return hash ^ (hash >> 29);
}

/* Hash of the pattern bytes, the flags and the locale identity. It reads the pattern a word at a
 * time and covers every byte, so patterns differing anywhere land in different chains. */
static uint64_t elephc_pcre2_v1_cache_hash(const char *pattern, size_t length, uint32_t cflags, const char *locale) {
    uint64_t hash = 0xcbf29ce484222325ULL ^ ((uint64_t)length << 32) ^ cflags;
    size_t index = 0;

    for (; index + 8U <= length; index += 8U) {
        uint64_t word;
        memcpy(&word, pattern + index, 8U);
        hash = elephc_pcre2_v1_mix(hash, word);
    }
    if (index < length) {
        uint64_t word = 0;
        memcpy(&word, pattern + index, length - index);
        hash = elephc_pcre2_v1_mix(hash, word);
    }
    if (locale != NULL) {
        for (index = 0; locale[index] != '\0'; ++index) {
            hash = elephc_pcre2_v1_mix(hash, (unsigned char)locale[index]);
        }
    }
    return hash ^ (hash >> 32);
}

/* Detaches an entry from its bucket chain and the LRU list and drops the cache's reference. */
static void elephc_pcre2_v1_cache_remove(elephc_pcre2_v1_cache *cache, elephc_pcre2_v1_entry *entry) {
    elephc_pcre2_v1_entry **link = &cache->buckets[entry->hash & (ELEPHC_PCRE2_CACHE_BUCKETS - 1U)];

    while (*link != NULL && *link != entry) {
        link = &(*link)->hash_next;
    }
    if (*link == entry) {
        *link = entry->hash_next;
    }
    if (entry->lru_prev != NULL) entry->lru_prev->lru_next = entry->lru_next; else cache->head = entry->lru_next;
    if (entry->lru_next != NULL) entry->lru_next->lru_prev = entry->lru_prev; else cache->tail = entry->lru_prev;
    cache->count -= 1U;
    cache->bytes -= entry->bytes;
    elephc_pcre2_v1_entry_unref(entry);
}

/* Moves an entry to the most-recently-used end. */
static void elephc_pcre2_v1_cache_touch(elephc_pcre2_v1_cache *cache, elephc_pcre2_v1_entry *entry) {
    if (cache->head == entry) {
        return;
    }
    if (entry->lru_prev != NULL) entry->lru_prev->lru_next = entry->lru_next;
    if (entry->lru_next != NULL) entry->lru_next->lru_prev = entry->lru_prev; else cache->tail = entry->lru_prev;
    entry->lru_prev = NULL;
    entry->lru_next = cache->head;
    cache->head->lru_prev = entry;
    cache->head = entry;
}

/* Thread-exit destructor: frees every resource of the exiting thread's heap block, which is its
 * ARGUMENT (the `__thread` storage may already be gone). Live handles keep their cache entries
 * alive through the entry reference count. It touches no thread-local word, and leaves the block
 * itself allocated and empty (see elephc_pcre2_v1_owned). */
static void elephc_pcre2_v1_cache_clear(void *argument) {
    elephc_pcre2_v1_owned *owned = (elephc_pcre2_v1_owned *)argument;
    int index;

    if (owned == NULL) {
        return;
    }
    while (owned->cache_state.tail != NULL) {
        elephc_pcre2_v1_cache_remove(&owned->cache_state, owned->cache_state.tail);
    }
    free(owned->cache_state.buckets);
    owned->cache_state.buckets = NULL;
    if (owned->match_context != NULL) {
        pcre2_match_context_free(owned->match_context);
        owned->match_context = NULL;
    }
#if ELEPHC_PCRE2_JIT_ALLOWED
    if (owned->jit_stack != NULL) {
        pcre2_jit_stack_free(owned->jit_stack);
        owned->jit_stack = NULL;
    }
#endif
    for (index = 0; index < owned->handle_pool_count; ++index) {
        free(owned->handle_pool[index]);
        owned->handle_pool[index] = NULL;
    }
    owned->handle_pool_count = 0;
}

/* Looks a pattern up; on a hit returns the entry with one reference taken for the caller's
   handle and the entry marked most recently used. */
static elephc_pcre2_v1_entry *elephc_pcre2_v1_cache_find(
    const char *pattern, size_t length, uint32_t cflags, const char *locale
) {
    elephc_pcre2_v1_cache *cache = &elephc_pcre2_v1_cache_state;
    elephc_pcre2_v1_entry *entry;
    uint64_t hash;

    if (cache->buckets == NULL) {
        return NULL;
    }
    hash = elephc_pcre2_v1_cache_hash(pattern, length, cflags, locale);
    for (entry = cache->buckets[hash & (ELEPHC_PCRE2_CACHE_BUCKETS - 1U)]; entry != NULL; entry = entry->hash_next) {
        if (entry->hash == hash && entry->cflags == cflags && entry->length == length
            && ((entry->locale == NULL) == (locale == NULL))
            && (locale == NULL || strcmp(entry->locale, locale) == 0)
            && (length == 0 || memcmp(entry->pattern, pattern, length) == 0)) {
            elephc_pcre2_v1_cache_touch(cache, entry);
            __atomic_add_fetch(&entry->refs, 1, __ATOMIC_RELAXED);
            return entry;
        }
    }
    return NULL;
}

/* Caches a freshly compiled pattern, evicting least recently used entries until both bounds
   hold. Returns the entry with the cache's reference and one for the caller's handle, or NULL
   when the pattern is not cached (too large for the byte bound, or out of memory); the caller
   then owns the code. */
static elephc_pcre2_v1_entry *elephc_pcre2_v1_cache_insert(
    const char *pattern, size_t length, uint32_t cflags, const char *locale,
    pcre2_code *code, uint32_t capture_count
) {
    elephc_pcre2_v1_cache *cache = &elephc_pcre2_v1_cache_state;
    elephc_pcre2_v1_entry *entry;
    size_t code_size = 0;
    size_t jit_size = 0;
    size_t bytes;
    size_t bucket;

    (void)pcre2_pattern_info(code, PCRE2_INFO_SIZE, &code_size);
    (void)pcre2_pattern_info(code, PCRE2_INFO_JITSIZE, &jit_size);
    bytes = sizeof(*entry) + length + 1U + (locale != NULL ? strlen(locale) + 1U : 0U) + code_size + jit_size;
    if (bytes > ELEPHC_PCRE2_CACHE_BYTE_LIMIT) {
        return NULL;
    }
    if (cache->buckets == NULL) {
        cache->buckets = (elephc_pcre2_v1_entry **)calloc(ELEPHC_PCRE2_CACHE_BUCKETS, sizeof(*cache->buckets));
        if (cache->buckets == NULL) {
            return NULL;
        }
    }
    entry = (elephc_pcre2_v1_entry *)calloc(1, sizeof(*entry));
    if (entry == NULL) {
        return NULL;
    }
    entry->pattern = (char *)malloc(length + 1U);
    if (entry->pattern == NULL) {
        free(entry);
        return NULL;
    }
    memcpy(entry->pattern, pattern, length);
    entry->pattern[length] = '\0';
    if (locale != NULL) {
        size_t locale_length = strlen(locale) + 1U;
        entry->locale = (char *)malloc(locale_length);
        if (entry->locale == NULL) {
            free(entry->pattern);
            free(entry);
            return NULL;
        }
        memcpy(entry->locale, locale, locale_length);
    }
    while (cache->tail != NULL
        && (cache->count >= ELEPHC_PCRE2_CACHE_LIMIT || cache->bytes + bytes > ELEPHC_PCRE2_CACHE_BYTE_LIMIT)) {
        elephc_pcre2_v1_cache_remove(cache, cache->tail);
    }
    entry->length = length;
    entry->cflags = cflags;
    entry->code = code;
    entry->capture_count = capture_count;
    entry->bytes = bytes;
    entry->refs = 2;
    entry->hash = elephc_pcre2_v1_cache_hash(pattern, length, cflags, locale);
    bucket = (size_t)(entry->hash & (ELEPHC_PCRE2_CACHE_BUCKETS - 1U));
    entry->hash_next = cache->buckets[bucket];
    cache->buckets[bucket] = entry;
    entry->lru_next = cache->head;
    if (cache->head != NULL) cache->head->lru_prev = entry; else cache->tail = entry;
    cache->head = entry;
    cache->count += 1U;
    cache->bytes += bytes;
    return entry;
}

/* Bumped after every libc setlocale() the program performs (the `__elephc_setlocale_set`
 * lowering calls elephc_pcre2_v1_locale_changed); a thread re-reads the LC_CTYPE identity only
 * when its copy of the generation is stale. */
static volatile uint64_t elephc_pcre2_v1_locale_generation = 0;

/* Marks the process LC_CTYPE as possibly changed. */
void elephc_pcre2_v1_locale_changed(void) {
    __atomic_add_fetch(&elephc_pcre2_v1_locale_generation, 1U, __ATOMIC_RELEASE);
}

/* The LC_CTYPE identity a compile would build tables from: the locale name when it differs from
   the built-in tables' "C"/"C.UTF-8", NULL otherwise. Part of the cache key. */
static const char *elephc_pcre2_v1_locale_identity(void) {
    uint64_t generation = __atomic_load_n(&elephc_pcre2_v1_locale_generation, __ATOMIC_ACQUIRE);

    /* One integer compare per call: the libc locale only moves through elephc's setlocale()
     * lowering, which bumps the generation after libc applied the change. */
    if (generation == elephc_pcre2_v1_locale_seen) {
        return elephc_pcre2_v1_locale_known ? elephc_pcre2_v1_locale_name : NULL;
    }
    {
        const char *name = elephc_pcre2_wants_locale_tables() ? setlocale(LC_CTYPE, NULL) : NULL;

        if (name != NULL && strlen(name) < sizeof(elephc_pcre2_v1_locale_name)) {
            memcpy(elephc_pcre2_v1_locale_name, name, strlen(name) + 1U);
            elephc_pcre2_v1_locale_known = 1;
        } else if (name != NULL) {
            /* An over-long name is never cached: recompute on every call. */
            return name;
        } else {
            elephc_pcre2_v1_locale_known = 0;
        }
        elephc_pcre2_v1_locale_seen = generation;
    }
    return elephc_pcre2_v1_locale_known ? elephc_pcre2_v1_locale_name : NULL;
}

/* Gives a freshly compiled pattern JIT code when pcre.jit is on and the target allows it. A
   pattern PCRE2 cannot JIT (or a build without JIT) keeps matching through the interpreter. */
static void elephc_pcre2_v1_jit_compile(pcre2_code *code) {
#if ELEPHC_PCRE2_JIT_ALLOWED
    if (elephc_pcre2_v1_jit_enabled) {
        (void)pcre2_jit_compile(code, PCRE2_JIT_COMPLETE);
    }
#else
    (void)code;
#endif
}

/* php's boolean ini parse (zend_ini_parse_bool): on/yes/true (any case) are true, anything else
 * is its integer value tested against zero. */
static int32_t elephc_pcre2_v1_parse_bool(const uint8_t *value, size_t length) {
    char text[16];
    size_t index;

    if (length == 4U || length == 3U || length == 2U) {
        for (index = 0; index < length; ++index) {
            text[index] = (char)((value[index] >= 'A' && value[index] <= 'Z') ? value[index] + 32 : value[index]);
        }
        text[length] = '\0';
        if (strcmp(text, "true") == 0 || strcmp(text, "yes") == 0 || strcmp(text, "on") == 0) {
            return 1;
        }
    }
    {
        char number[32];
        size_t copy = length < sizeof(number) - 1U ? length : sizeof(number) - 1U;

        memcpy(number, value, copy);
        number[copy] = '\0';
        return strtol(number, NULL, 10) != 0;
    }
}

/* php 8.5's OnUpdateLong over zend_ini_parse_quantity: surrounding blanks are ignored, then an
 * optional sign, an optional 0x / 0o / 0b prefix (a bare leading 0 is octal), digits, and an
 * optional K, M or G multiplier. Text php rejects with a warning ("Invalid quantity ...")
 * keeps the value of its valid leading part, as php does; the warning itself is not raised. The
 * Rust twin for compiled `--ini` values is `c_ini_quantity` in compilation_context.rs. */
static int64_t elephc_pcre2_v1_parse_long(const uint8_t *value, size_t length) {
    size_t start = 0;
    size_t end = length;
    uint64_t result = 0;
    unsigned base = 10;
    int negative = 0;
    unsigned shift = 0;

    while (start < end && (value[start] == ' ' || (value[start] >= 9 && value[start] <= 13))) start++;
    while (end > start && (value[end - 1] == ' ' || (value[end - 1] >= 9 && value[end - 1] <= 13))) end--;
    if (start == end) return 0;
    if (value[start] == '-' || value[start] == '+') {
        negative = value[start] == '-';
        start++;
    }
    if (start == end || value[start] < '0' || value[start] > '9') return 0;
    if (value[start] == '0' && start + 1 < end) {
        uint8_t next = value[start + 1];
        if (next == 'x' || next == 'X') { base = 16; start += 2; }
        else if (next == 'o' || next == 'O') { base = 8; start += 2; }
        else if (next == 'b' || next == 'B') { base = 2; start += 2; }
        else if (next >= '0' && next <= '9') { base = 8; }
        else if (next != 'k' && next != 'K' && next != 'm' && next != 'M' && next != 'g' && next != 'G') return 0;
    }
    for (; start < end; ++start) {
        unsigned digit;
        if (value[start] >= '0' && value[start] <= '9') digit = (unsigned)(value[start] - '0');
        else if (value[start] >= 'a' && value[start] <= 'f') digit = (unsigned)(value[start] - 'a') + 10U;
        else if (value[start] >= 'A' && value[start] <= 'F') digit = (unsigned)(value[start] - 'A') + 10U;
        else break;
        if (digit >= base) break;
        result = result * base + digit;
    }
    if (end > 0) {
        switch (value[end - 1]) {
            case 'k': case 'K': shift = 10; break;
            case 'm': case 'M': shift = 20; break;
            case 'g': case 'G': shift = 30; break;
            default: break;
        }
    }
    if (shift != 0 && start < end) result <<= shift;
    return negative ? -(int64_t)result : (int64_t)result;
}

/* Applies one changed directive given as "name=value" (an explicit-length byte string): the
 * runtime half of ini_set() and ini_restore() for pcre.jit, pcre.backtrack_limit and
 * pcre.recursion_limit. Returns 1 when the name is one of them. */
int32_t elephc_pcre2_v1_ini_set(const uint8_t *assignment, uint64_t length) {
    const uint8_t *value;
    size_t name_length;
    size_t value_length;

    if (assignment == NULL) {
        return 0;
    }
    value = memchr(assignment, '=', (size_t)length);
    if (value == NULL) {
        return 0;
    }
    name_length = (size_t)(value - assignment);
    value += 1;
    value_length = (size_t)length - name_length - 1U;
    if (name_length == 8U && memcmp(assignment, "pcre.jit", 8U) == 0) {
        elephc_pcre2_v1_ini_current.jit = elephc_pcre2_v1_parse_bool(value, value_length);
        return 1;
    }
    if (name_length == 20U && memcmp(assignment, "pcre.backtrack_limit", 20U) == 0) {
        elephc_pcre2_v1_ini_current.backtrack_limit = elephc_pcre2_v1_parse_long(value, value_length);
        return 1;
    }
    if (name_length == 20U && memcmp(assignment, "pcre.recursion_limit", 20U) == 0) {
        elephc_pcre2_v1_ini_current.recursion_limit = elephc_pcre2_v1_parse_long(value, value_length);
        return 1;
    }
    return 0;
}

/* Puts the directives back to the values a request starts with: the program's compiled
 * `--ini pcre.*` startup values (php's defaults when there are none). Called at program start
 * when startup overrides exist, and at the end of every web request. */
void elephc_pcre2_v1_ini_reset(int32_t jit, int64_t backtrack_limit, int64_t recursion_limit) {
    elephc_pcre2_v1_ini_current.jit = jit != 0;
    elephc_pcre2_v1_ini_current.backtrack_limit = backtrack_limit;
    elephc_pcre2_v1_ini_current.recursion_limit = recursion_limit;
}

/* The thread's match context: php's backtrack and recursion limits and a 32K-192K JIT stack.
   NULL (PCRE2 defaults) when it cannot be built. */
static pcre2_match_context *elephc_pcre2_v1_context(void) {
    if (!elephc_pcre2_v1_match_context_ready) {
        pcre2_match_context *context = pcre2_match_context_create(NULL);

        elephc_pcre2_v1_match_context_ready = 1;
        if (context != NULL) {
#if ELEPHC_PCRE2_JIT_ALLOWED
            {
                pcre2_jit_stack *stack = pcre2_jit_stack_create(
                    ELEPHC_PCRE2_JIT_STACK_MIN, ELEPHC_PCRE2_JIT_STACK_MAX, NULL);
                if (stack != NULL) {
                    pcre2_jit_stack_assign(context, NULL, stack);
                    elephc_pcre2_v1_jit_stack = stack;
                }
            }
#endif
            elephc_pcre2_v1_match_context = context;
        }
    }
    return elephc_pcre2_v1_match_context;
}

/* Memo of delimiter-stripped patterns, so the runtime's byte-by-byte delimiter and modifier scan
 * (`__rt_preg_strip`) runs once per distinct pattern string instead of once per preg_* call.
 *
 * Per thread, direct-mapped by a cheap hash of the length and the first and last eight bytes,
 * and every hit is verified against a stored copy of the whole pattern, so a stale pointer or a
 * mutated buffer can never serve a wrong result. Only successful strips are stored: a rejected
 * pattern records php's reason in the shim on every call and must keep doing so. Patterns longer
 * than ELEPHC_PCRE2_STRIP_MAX are not memoized. */


static inline size_t elephc_pcre2_v1_strip_index(const uint8_t *raw, size_t length) {
    uint64_t head = 0;
    uint64_t tail = 0;
    uint64_t hash;

    memcpy(&head, raw, length < 8U ? length : 8U);
    memcpy(&tail, raw + (length < 8U ? 0U : length - 8U), length < 8U ? length : 8U);
    hash = elephc_pcre2_v1_mix(elephc_pcre2_v1_mix((uint64_t)length, head), tail);
    return (size_t)((hash >> 32) & (ELEPHC_PCRE2_STRIP_SLOTS - 1U));
}

/* Looks a raw pattern up. On a hit writes {body offset, body length, compile flags} to `out` and
 * returns 1; returns 0 on a miss. */
int32_t elephc_pcre2_v1_strip_lookup(const uint8_t *raw, uint64_t length, uint64_t *out) {
    const elephc_pcre2_v1_strip_slot *slot;

    if (raw == NULL || length == 0U || length > ELEPHC_PCRE2_STRIP_MAX) {
        return 0;
    }
    slot = &elephc_pcre2_v1_strip_memo[elephc_pcre2_v1_strip_index(raw, (size_t)length)];
    if (slot->length != (uint32_t)length || memcmp(slot->raw, raw, (size_t)length) != 0) {
        return 0;
    }
    out[0] = slot->body_offset;
    out[1] = slot->body_length;
    out[2] = slot->flags;
    return 1;
}

/* Remembers the strip of one raw pattern (offset and length of the body inside it, and flags). */
void elephc_pcre2_v1_strip_store(
    const uint8_t *raw, uint64_t length, uint64_t body_offset, uint64_t body_length, uint64_t flags
) {
    elephc_pcre2_v1_strip_slot *slot;

    if (raw == NULL || length == 0U || length > ELEPHC_PCRE2_STRIP_MAX) {
        return;
    }
    slot = &elephc_pcre2_v1_strip_memo[elephc_pcre2_v1_strip_index(raw, (size_t)length)];
    memcpy(slot->raw, raw, (size_t)length);
    slot->length = (uint32_t)length;
    slot->body_offset = (uint32_t)body_offset;
    slot->body_length = (uint32_t)body_length;
    slot->flags = flags;
}

/* php's preg_last_error() code for the most recent compile or match: 0 none, 1 internal,
   2 backtrack limit, 3 recursion limit, 4 bad UTF-8, 5 bad UTF-8 offset. A match on a subject
   that is not valid UTF-8 under /u fails in PCRE2 itself; the runtime helpers read that as
   "no more matches" and returned the subject, while php returns null (preg_replace) or false
   (preg_match). Callers typed for the failure read this after the call. */

static int32_t elephc_pcre2_v1_error_from_match(int rc) {
    if (rc >= 0 || rc == PCRE2_ERROR_NOMATCH) {
        return 0;
    }
    if (rc <= PCRE2_ERROR_UTF8_ERR1 && rc >= PCRE2_ERROR_UTF8_ERR21) {
        return 4;
    }
    if (rc == PCRE2_ERROR_BADUTFOFFSET) {
        return 5;
    }
    if (rc == PCRE2_ERROR_MATCHLIMIT) {
        return 2;
    }
    if (rc == PCRE2_ERROR_JIT_STACKLIMIT) {
        return ELEPHC_PCRE2_JIT_STACK_LIMIT_ERROR;
    }
    if (rc == PCRE2_ERROR_DEPTHLIMIT || rc == PCRE2_ERROR_HEAPLIMIT) {
        return 3;
    }
    return 1;
}

/* Idle handle structs, reused by the next compile on the thread (a handle is a few dozen bytes
   but one is built and freed per preg_* call). Bounded; handles freed on another thread are
   simply pushed onto that thread's list. */

/* Takes a zeroed handle from the pool, or allocates one. */
static elephc_pcre2_v1_handle *elephc_pcre2_v1_handle_new(void) {
    if (elephc_pcre2_v1_handle_pool_count > 0) {
        elephc_pcre2_v1_handle *handle = elephc_pcre2_v1_handle_pool[--elephc_pcre2_v1_handle_pool_count];
        memset(handle, 0, sizeof(*handle));
        return handle;
    }
    return (elephc_pcre2_v1_handle *)calloc(1, sizeof(elephc_pcre2_v1_handle));
}

/* Returns a handle struct to the pool, or frees it when the pool is full. */
static void elephc_pcre2_v1_handle_drop(elephc_pcre2_v1_handle *handle) {
    if (elephc_pcre2_v1_handle_pool_count < ELEPHC_PCRE2_HANDLE_POOL) {
        elephc_pcre2_v1_handle_pool[elephc_pcre2_v1_handle_pool_count++] = handle;
    } else {
        free(handle);
    }
}

/* Frees a handle and its match data, and its compiled pattern unless a cache entry holds it
   (the entry's reference is dropped instead). The match data goes back to the entry's spare slot
   when that is empty, so the next preg_* call on the pattern allocates nothing. */
static void elephc_pcre2_v1_release(elephc_pcre2_v1_handle *handle) {
    pcre2_match_data *match_data = (pcre2_match_data *)handle->regex.re_match_data;

    if (handle->owns_code) {
        pcre2_match_data_free(match_data);
        pcre2_code_free((pcre2_code *)handle->regex.re_pcre2_code);
    } else {
        pcre2_match_data *expected = NULL;

        if (handle->entry != NULL
            && __atomic_compare_exchange_n(&handle->entry->spare, &expected, match_data, 0,
                                           __ATOMIC_ACQ_REL, __ATOMIC_RELAXED)) {
            match_data = NULL;
        }
        if (match_data != NULL) {
            pcre2_match_data_free(match_data);
        }
        if (handle->entry != NULL) {
            elephc_pcre2_v1_entry_unref(handle->entry);
        }
    }
    elephc_pcre2_v1_handle_drop(handle);
}

int32_t elephc_pcre2_v1_last_error(void) {
    return elephc_pcre2_v1_error;
}

/* Forgets the previous call's error. `preg_grep()` compiles once per ELEMENT, so over an empty
   array nothing would reset the code the call's own result is decided by. */
void elephc_pcre2_v1_clear_error(void) {
    elephc_pcre2_v1_error = 0;
}

/* php's preg_last_error_msg() text for each preg_last_error() code. */
void elephc_pcre2_v1_last_error_msg(const char **message_out, uint64_t *length_out) {
    static const char *const messages[] = {
        "No error",
        "Internal error",
        "Backtrack limit exhausted",
        "Recursion limit exhausted",
        "Malformed UTF-8 characters, possibly incorrectly encoded",
        "The offset did not correspond to the beginning of a valid UTF-8 code point",
        "JIT stack limit exhausted",
    };
    const char *message = "Internal error";

    if (elephc_pcre2_v1_error >= 0
        && (size_t)elephc_pcre2_v1_error < sizeof(messages) / sizeof(messages[0])) {
        message = messages[elephc_pcre2_v1_error];
    }
    if (message_out != NULL) {
        *message_out = message;
    }
    if (length_out != NULL) {
        *length_out = (uint64_t)strlen(message);
    }
}

/* Why the most recent compile failed, as PCRE2 words it, or an empty string when it did not.
   php reports a pattern PCRE2 rejects as `<function>(): Compilation failed: <message> at offset
   <n>` and the call returns false or null; the runtime asks for that text right after the call,
   so one static record of the last failure is enough. */

/* Pattern errors php reports before PCRE2 ever sees the pattern. The runtime's delimiter
   stripper records one, and the compile that always follows it fails with that reason instead
   of compiling whatever bytes the stripper handed on. */
#define ELEPHC_PCRE2_PATTERN_EMPTY 1
#define ELEPHC_PCRE2_PATTERN_DELIMITER 2
#define ELEPHC_PCRE2_PATTERN_NO_END 3
#define ELEPHC_PCRE2_PATTERN_MODIFIER 4
#define ELEPHC_PCRE2_PATTERN_NO_END_MATCHING 5
#define ELEPHC_PCRE2_PATTERN_NUL_MODIFIER 6

/* Records a delimiter or modifier error for the next compile to report. */
void elephc_pcre2_v1_record_pattern_error(int32_t kind, uint32_t byte) {
    elephc_pcre2_v1_pending_kind = kind;
    elephc_pcre2_v1_pending_byte = byte & 0xffU;
}

/* Builds php's whole compile-failure warning line (`Warning: ...\n`, the form the runtime and
   interpreter warning writers take) for `function_name` when the last compile failed.
   Returns 1 with the message, or 0 (and an empty message) when it succeeded. */
int32_t elephc_pcre2_v1_compile_warning(
    const char *function_name,
    uint64_t function_length,
    const char **message_out,
    uint64_t *length_out
) {
    PCRE2_UCHAR reason[256];
    int written;

    if (message_out != NULL) {
        *message_out = "";
    }
    if (length_out != NULL) {
        *length_out = 0;
    }
    if (!elephc_pcre2_v1_compile_failed || message_out == NULL || length_out == NULL) {
        return 0;
    }
    elephc_pcre2_v1_compile_failed = 0;
    if (function_length > 128) {
        function_length = 128;
    }
    if (function_name == NULL) {
        function_name = "";
        function_length = 0;
    }
    switch (elephc_pcre2_v1_failure_kind) {
    case ELEPHC_PCRE2_PATTERN_EMPTY:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): Empty regular expression\n",
                           (int)function_length, function_name);
        break;
    case ELEPHC_PCRE2_PATTERN_DELIMITER:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): Delimiter must not be alphanumeric, backslash, or NUL byte\n",
                           (int)function_length, function_name);
        break;
    case ELEPHC_PCRE2_PATTERN_NO_END:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): No ending delimiter '%c' found\n",
                           (int)function_length, function_name, (int)elephc_pcre2_v1_failure_byte);
        break;
    case ELEPHC_PCRE2_PATTERN_NO_END_MATCHING:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): No ending matching delimiter '%c' found\n",
                           (int)function_length, function_name, (int)elephc_pcre2_v1_failure_byte);
        break;
    case ELEPHC_PCRE2_PATTERN_NUL_MODIFIER:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): NUL byte is not a valid modifier\n",
                           (int)function_length, function_name);
        break;
    case ELEPHC_PCRE2_PATTERN_MODIFIER:
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): Unknown modifier '%c'\n",
                           (int)function_length, function_name, (int)elephc_pcre2_v1_failure_byte);
        break;
    default:
        if (pcre2_get_error_message(elephc_pcre2_v1_compile_errorcode, reason, sizeof(reason)) < 0) {
            reason[0] = '\0';
        }
        written = snprintf(elephc_pcre2_v1_warning, sizeof(elephc_pcre2_v1_warning),
                           "Warning: %.*s(): Compilation failed: %s at offset %lu\n",
                           (int)function_length, function_name,
                           (const char *)reason, (unsigned long)elephc_pcre2_v1_compile_erroffset);
        break;
    }
    if (written < 0) {
        return 0;
    }
    if ((size_t)written >= sizeof(elephc_pcre2_v1_warning)) {
        written = (int)sizeof(elephc_pcre2_v1_warning) - 1;
    }
    *message_out = elephc_pcre2_v1_warning;
    *length_out = (uint64_t)written;
    return 1;
}

/* Compiles one pattern, or takes its compiled form from the thread's cache, and builds the
 * handle around it. The pattern is a byte string of authoritative length; a pattern that
 * fails to compile records php's warning state and is never cached. */
static int32_t elephc_pcre2_v1_build(
    void **handle_out,
    const uint8_t *pattern,
    size_t length,
    uint32_t cflags,
    uint64_t *match_slot_count_out
) {
    elephc_pcre2_v1_handle *handle;
    elephc_pcre2_v1_entry *entry;
    pcre2_code *code;
    pcre2_match_data *match_data;
    uint32_t native_options;
    uint32_t extra_options = 0;
    uint32_t capture_count = 0;
    const char *locale;
    int errorcode = 0;
    PCRE2_SIZE erroffset = 0;

    handle = elephc_pcre2_v1_handle_new();
    if (handle == NULL) {
        return (int32_t)REG_ESPACE;
    }
    handle->anchored = (cflags & ELEPHC_PCRE2_ANCHORED) != 0;

    /* Compile through native pcre2_compile() instead of delegating to
       pcre2_regcomp(). The POSIX wrapper's fixed REG_* cflag set has no room
       for PHP's x/D/J/n modifiers: none of PCRE2_EXTENDED, PCRE2_DOLLAR_ENDONLY,
       PCRE2_DUPNAMES, or PCRE2_NO_AUTO_CAPTURE map through any bit
       pcre2posix.h defines (confirmed against the installed header: only
       CASELESS/MULTILINE/DOTALL/UTF/UNGREEDY/UCP/LITERAL have POSIX bits, and
       REG_NOSUB does NOT map to PCRE2_NO_AUTO_CAPTURE — empirically it forces
       regexec() to report zero match positions instead, which would have
       silently broken $matches[0]). Translating every existing bit ourselves
       and wrapping the result in the same regex_t shape pcre2_regexec() and
       pcre2_regfree() already expect keeps every previously-supported
       modifier's target PCRE2_* option identical to what pcre2_regcomp() set,
       while adding the four PHP modifiers Symfony's compiled routes need. */
    locale = elephc_pcre2_v1_locale_identity();
    entry = elephc_pcre2_v1_cache_find((const char *)pattern, length, cflags, locale);
    if (entry != NULL) {
        code = entry->code;
        capture_count = entry->capture_count;
        handle->entry = entry;
    } else {
        native_options = elephc_pcre2_native_options(cflags, &extra_options);
        code = elephc_pcre2_compile_locale(pattern, (PCRE2_SIZE)length, native_options, extra_options, &errorcode, &erroffset);
        if (code == NULL) {
            elephc_pcre2_v1_handle_drop(handle);
            elephc_pcre2_v1_error = 1;
            elephc_pcre2_v1_compile_failed = 1;
            elephc_pcre2_v1_failure_kind = 0;
            elephc_pcre2_v1_compile_errorcode = errorcode;
            elephc_pcre2_v1_compile_erroffset = erroffset;
            return (int32_t)REG_BADPAT;
        }
        if (pcre2_pattern_info(code, PCRE2_INFO_CAPTURECOUNT, &capture_count) != 0
            || capture_count == UINT32_MAX) {
            pcre2_code_free(code);
            elephc_pcre2_v1_handle_drop(handle);
            return (int32_t)REG_ESPACE;
        }
        elephc_pcre2_v1_jit_compile(code);
        entry = elephc_pcre2_v1_cache_insert((const char *)pattern, length, cflags, locale, code, capture_count);
        if (entry != NULL) {
            handle->entry = entry;
        } else {
            handle->owns_code = 1;
        }
    }
    match_data = NULL;
    if (handle->entry != NULL) {
        /* Borrow the idle match data the last handle on this pattern left behind. */
        match_data = __atomic_exchange_n(&handle->entry->spare, NULL, __ATOMIC_ACQ_REL);
    }
    if (match_data == NULL) {
        match_data = pcre2_match_data_create_from_pattern(code, NULL);
    }
    if (match_data == NULL) {
        if (handle->owns_code) {
            pcre2_code_free(code);
        } else if (handle->entry != NULL) {
            elephc_pcre2_v1_entry_unref(handle->entry);
        }
        elephc_pcre2_v1_handle_drop(handle);
        return (int32_t)REG_ESPACE;
    }

    handle->regex.re_pcre2_code = (void *)code;
    handle->regex.re_match_data = (void *)match_data;
    handle->regex.re_endp = NULL;
    handle->regex.re_nsub = (size_t)capture_count;
    handle->regex.re_erroffset = 0;
    handle->regex.re_cflags = 0;
    handle->slot_count = handle->regex.re_nsub + 1;
    *match_slot_count_out = (uint64_t)handle->slot_count;
    *handle_out = handle;
    return 0;
}

int32_t elephc_pcre2_v1_compile(
    void **handle_out,
    const char *pattern_z,
    uint32_t cflags,
    uint64_t *match_slot_count_out
) {
    elephc_pcre2_v1_error = 0;
    elephc_pcre2_v1_compile_failed = 0;
    if (handle_out != NULL) {
        *handle_out = NULL;
    }
    if (match_slot_count_out != NULL) {
        *match_slot_count_out = 0;
    }
    if (handle_out == NULL || match_slot_count_out == NULL || pattern_z == NULL || cflags > INT_MAX) {
        elephc_pcre2_v1_error = 1;
        return (int32_t)REG_BADPAT;
    }
    if (elephc_pcre2_v1_pending_kind != 0) {
        elephc_pcre2_v1_failure_kind = elephc_pcre2_v1_pending_kind;
        elephc_pcre2_v1_failure_byte = elephc_pcre2_v1_pending_byte;
        elephc_pcre2_v1_pending_kind = 0;
        elephc_pcre2_v1_compile_failed = 1;
        elephc_pcre2_v1_error = 1;
        return (int32_t)REG_BADPAT;
    }

    return elephc_pcre2_v1_build(handle_out, (const uint8_t *)pattern_z, strlen(pattern_z), cflags, match_slot_count_out);
}

/* Compiles one pattern body with an authoritative byte length. Embedded NUL bytes are part
 * of the pattern, so this path never falls back to strlen. It shares the pattern cache with the NUL-terminated entry point. */
int32_t elephc_pcre2_v1_compile_len(
    void **handle_out,
    const uint8_t *pattern,
    uint64_t length,
    uint32_t cflags,
    uint64_t *match_slot_count_out
) {
    elephc_pcre2_v1_error = 0;
    elephc_pcre2_v1_compile_failed = 0;
    if (handle_out != NULL) {
        *handle_out = NULL;
    }
    if (match_slot_count_out != NULL) {
        *match_slot_count_out = 0;
    }
    if (handle_out == NULL || match_slot_count_out == NULL
        || (pattern == NULL && length != 0) || length > PTRDIFF_MAX || cflags > INT_MAX) {
        return (int32_t)REG_BADPAT;
    }
    /* A delimiter or modifier error the runtime's stripper recorded fails this compile with
       php's reason, exactly like `elephc_pcre2_v1_compile`: the stripper hands the unchanged
       pattern on, which may itself be a valid regex (`{abc`). */
    if (elephc_pcre2_v1_pending_kind != 0) {
        elephc_pcre2_v1_failure_kind = elephc_pcre2_v1_pending_kind;
        elephc_pcre2_v1_failure_byte = elephc_pcre2_v1_pending_byte;
        elephc_pcre2_v1_pending_kind = 0;
        elephc_pcre2_v1_compile_failed = 1;
        elephc_pcre2_v1_error = 1;
        return (int32_t)REG_BADPAT;
    }

    return elephc_pcre2_v1_build(handle_out, pattern == NULL ? (const uint8_t *)"" : pattern, (size_t)length, cflags, match_slot_count_out);
}

/* Runs one match with php's limits, through the JIT when pcre.jit is on and the pattern has JIT
 * code, the interpreter otherwise.
 *
 * A global match continues on a subject its first match already validated, so a continuation
 * skips the UTF check and calls pcre2_jit_match() directly, as php-src does: re-validating the
 * whole subject on every continuation made a many-match /u scan quadratic. The first match goes
 * through pcre2_match(), which validates and then dispatches to the JIT itself. */
static int elephc_pcre2_v1_run(
    const pcre2_code *code,
    PCRE2_SPTR subject,
    PCRE2_SIZE length,
    PCRE2_SIZE offset,
    uint32_t options,
    pcre2_match_data *match_data,
    int continuation
) {
    pcre2_match_context *context = elephc_pcre2_v1_context();
    if (context != NULL) {
        /* php-src applies pcre.backtrack_limit / pcre.recursion_limit to every match. */
        pcre2_set_match_limit(context, (uint32_t)elephc_pcre2_v1_ini_current.backtrack_limit);
        pcre2_set_depth_limit(context, (uint32_t)elephc_pcre2_v1_ini_current.recursion_limit);
    }
#if ELEPHC_PCRE2_JIT_ALLOWED
    size_t jit_size = 0;

    if (elephc_pcre2_v1_jit_enabled) {
        if (continuation && pcre2_pattern_info(code, PCRE2_INFO_JITSIZE, &jit_size) == 0 && jit_size != 0) {
            return pcre2_jit_match(code, subject, length, offset,
                options & ~(uint32_t)PCRE2_NO_JIT, match_data, context);
        }
    } else {
        options |= PCRE2_NO_JIT;
    }
#else
    options |= PCRE2_NO_JIT;
#endif
    if (continuation) {
        options |= PCRE2_NO_UTF_CHECK;
    }
    return pcre2_match(code, subject, length, offset, options, match_data, context);
}

int32_t elephc_pcre2_v1_exec(
    void *opaque_handle,
    const char *subject_z,
    uint64_t requested_slots,
    int64_t *offset_pairs,
    uint32_t eflags
) {
    elephc_pcre2_v1_handle *handle = (elephc_pcre2_v1_handle *)opaque_handle;
    pcre2_code *code;
    pcre2_match_data *match_data;
    PCRE2_SIZE *ovector;
    PCRE2_SIZE subject_length;
    PCRE2_SIZE match_offset;
    uint32_t match_options;
    size_t slots;
    size_t pair_count;
    size_t index;
    int use_startend;
    int64_t start_offset = -1;
    int64_t end_offset = -1;
    int rc;

    if (handle == NULL || subject_z == NULL || (requested_slots != 0 && offset_pairs == NULL) || eflags > INT_MAX) {
        return (int32_t)REG_BADPAT;
    }
    if (requested_slots > SIZE_MAX || requested_slots > SIZE_MAX / (2 * sizeof(int64_t))) {
        return (int32_t)REG_ESPACE;
    }
    slots = (size_t)requested_slots;
    use_startend = (eflags & REG_STARTEND) != 0 && slots != 0;
    if ((eflags & ELEPHC_PCRE2_GLOBAL_NEXT) != 0 && !use_startend) {
        return (int32_t)REG_ASSERT;
    }
    if (use_startend) {
        start_offset = offset_pairs[0];
        end_offset = offset_pairs[1];
        if (start_offset > end_offset && end_offset >= 0 && start_offset <= INT_MAX) {
            /* A start past the subject is PCRE2's BADOFFSET: php reports false and
               PREG_INTERNAL_ERROR rather than a plain "no match". */
            elephc_pcre2_v1_error = 1;
            return (int32_t)REG_NOMATCH;
        }
        if (start_offset < 0 || end_offset < start_offset
            || start_offset > INT_MAX || end_offset > INT_MAX) {
            return (int32_t)REG_BADPAT;
        }
    } else {
        end_offset = (int64_t)strlen(subject_z);
    }
    for (index = 0; index < slots; ++index) {
        offset_pairs[index * 2] = -1;
        offset_pairs[index * 2 + 1] = -1;
    }

    /* Match through native pcre2_match() rather than pcre2_regexec(). The POSIX wrapper
       implements REG_STARTEND by ADVANCING the subject pointer -- `pcre2_match(re, string + so,
       eo - so, 0, ...)` -- so every continuation of a global match saw its own start offset as
       the start of the subject, and `^` under the `m` modifier matched THERE. php's own preg
       passes the whole subject with a start offset instead, which is the only way `^` keeps
       meaning "line start". Measured: `preg_replace('/^./m', '    $0', "a\nb\n")` indented every
       character rather than the first of each line, which is exactly how Symfony's
       `CompiledUrlMatcherDumper` writes its routing cache -- the dumped file was unparsable PHP.
       pcre2_match() also reports offsets relative to the whole subject already, which is what
       this ABI's callers expect and what the POSIX wrapper had to re-add by hand. */
    code = (pcre2_code *)handle->regex.re_pcre2_code;
    match_data = (pcre2_match_data *)handle->regex.re_match_data;
    if (code == NULL || match_data == NULL) {
        return (int32_t)REG_BADPAT;
    }
    if (use_startend) {
        subject_length = (PCRE2_SIZE)end_offset;
        match_offset = (PCRE2_SIZE)start_offset;
    } else {
        subject_length = (PCRE2_SIZE)strlen(subject_z);
        match_offset = 0;
    }
    match_options = 0;
    if ((eflags & REG_NOTBOL) != 0) match_options |= PCRE2_NOTBOL;
    if ((eflags & REG_NOTEOL) != 0) match_options |= PCRE2_NOTEOL;
    if ((eflags & REG_NOTEMPTY) != 0) match_options |= PCRE2_NOTEMPTY;
    if ((eflags & ELEPHC_PCRE2_GLOBAL_NEXT) != 0) {
        /* Continue the previous match on this handle the way php's global loop does: PCRE2
           picks the next start offset and retry options (an empty match retries NOTEMPTY_ATSTART
           and steps a whole UTF-8 character or CRLF). The earlier match's data is still in
           `match_data`. */
        uint32_t next_options = 0;
#if PCRE2_MAJOR > 10 || (PCRE2_MAJOR == 10 && PCRE2_MINOR >= 47)
        if (!pcre2_next_match(match_data, &match_offset, &next_options)) {
            return (int32_t)REG_NOMATCH;
        }
#else
        /* Host-only test providers can use older PCRE2. Managed production pins 10.47; no
           lookaround-BSK extension is enabled in either path. */
        ovector = pcre2_get_ovector_pointer(match_data);
        match_offset = ovector[1];
        if (ovector[0] == ovector[1]) {
            if (match_offset >= subject_length) return (int32_t)REG_NOMATCH;
            next_options = PCRE2_NOTEMPTY_ATSTART;
        }
#endif
        match_options |= next_options;
    }
    rc = elephc_pcre2_v1_run(code, (PCRE2_SPTR)subject_z, subject_length, match_offset, match_options,
                             match_data, (eflags & ELEPHC_PCRE2_GLOBAL_NEXT) != 0);
    elephc_pcre2_v1_error = elephc_pcre2_v1_error_from_match(rc);
    if (rc == PCRE2_ERROR_NOMATCH) {
        return (int32_t)REG_NOMATCH;
    }
    if (rc < 0) {
        return elephc_pcre2_match_status(rc);
    }
    ovector = pcre2_get_ovector_pointer(match_data);
    if (ovector == NULL) {
        return (int32_t)REG_BADPAT;
    }
    /* rc == 0 means the ovector was too small to report every capture; the pairs it did fill
       are still valid, and the pattern's own slot count bounds them. */
    pair_count = (rc == 0) ? handle->slot_count : (size_t)rc;
    for (index = 0; index < slots && index < pair_count; ++index) {
        if (ovector[index * 2] == PCRE2_UNSET) {
            continue;
        }
        offset_pairs[index * 2] = (int64_t)ovector[index * 2];
        offset_pairs[index * 2 + 1] = (int64_t)ovector[index * 2 + 1];
    }
    return 0;
}

/* Reports the name of the last (*MARK:name) verb the most recent match passed, which PHP
 * exposes as $matches['MARK'].
 *
 * Returns zero and writes the name when there is one, and one otherwise, with the outputs
 * cleared. The caller asks only after a successful exec: pcre2_get_mark() also reports a
 * mark passed on the way to a failed match, which PHP does not surface.
 *
 * The name is NUL-terminated inside the compiled pattern, so it stays valid until
 * elephc_pcre2_v1_free(). Its length stops at the first NUL, like php-src's
 * add_assoc_string(). */
int32_t elephc_pcre2_v1_last_mark(
    void *opaque_handle,
    const char **mark_out,
    uint64_t *mark_len_out
) {
    elephc_pcre2_v1_handle *handle = (elephc_pcre2_v1_handle *)opaque_handle;
    PCRE2_SPTR mark;

    if (mark_out != NULL) {
        *mark_out = NULL;
    }
    if (mark_len_out != NULL) {
        *mark_len_out = 0;
    }
    if (handle == NULL || mark_out == NULL || mark_len_out == NULL
        || handle->regex.re_match_data == NULL) {
        return 1;
    }
    mark = pcre2_get_mark((pcre2_match_data *)handle->regex.re_match_data);
    if (mark == NULL) {
        return 1;
    }
    *mark_out = (const char *)mark;
    *mark_len_out = (uint64_t)strlen((const char *)mark);
    return 0;
}

void elephc_pcre2_v1_free(void *opaque_handle) {
    elephc_pcre2_v1_handle *handle = (elephc_pcre2_v1_handle *)opaque_handle;
    if (handle == NULL) {
        return;
    }
    elephc_pcre2_v1_release(handle);
}

/* Reads the compiled pattern out of the POSIX wrapper without exposing PCRE2 layouts to callers. */
static const pcre2_code *elephc_pcre2_v1_code(void *opaque_handle) {
    const elephc_pcre2_v1_handle *handle = (const elephc_pcre2_v1_handle *)opaque_handle;

    if (handle == NULL) {
        return NULL;
    }
    return (const pcre2_code *)handle->regex.re_pcre2_code;
}

uint64_t elephc_pcre2_v1_name_count(void *opaque_handle) {
    const pcre2_code *code = elephc_pcre2_v1_code(opaque_handle);
    uint32_t count = 0;

    if (code == NULL) {
        return 0;
    }
    if (pcre2_pattern_info(code, PCRE2_INFO_NAMECOUNT, &count) != 0) {
        return 0;
    }
    return (uint64_t)count;
}

int32_t elephc_pcre2_v1_group_name(
    void *opaque_handle,
    uint64_t group,
    const char **name_out,
    uint64_t *name_len_out
) {
    const pcre2_code *code = elephc_pcre2_v1_code(opaque_handle);
    PCRE2_SPTR table = NULL;
    uint32_t count = 0;
    uint32_t entry_size = 0;
    uint32_t index;

    if (name_out != NULL) {
        *name_out = NULL;
    }
    if (name_len_out != NULL) {
        *name_len_out = 0;
    }
    if (code == NULL || name_out == NULL || name_len_out == NULL || group > 0xFFFFU) {
        return 1;
    }
    if (pcre2_pattern_info(code, PCRE2_INFO_NAMECOUNT, &count) != 0
        || pcre2_pattern_info(code, PCRE2_INFO_NAMEENTRYSIZE, &entry_size) != 0
        || pcre2_pattern_info(code, PCRE2_INFO_NAMETABLE, &table) != 0) {
        return 1;
    }
    if (count == 0 || entry_size < 3 || table == NULL) {
        return 1;
    }
    for (index = 0; index < count; ++index) {
        const unsigned char *entry = (const unsigned char *)table + (size_t)index * (size_t)entry_size;
        uint32_t entry_group = ((uint32_t)entry[0] << 8) | (uint32_t)entry[1];
        const char *name;
        size_t limit;
        size_t length;

        if (entry_group != (uint32_t)group) {
            continue;
        }
        /* Each entry is a 2-byte group number then a NUL-terminated name, so the name can never
           run past the entry. The bound is measured rather than assumed: strnlen() is POSIX, and
           this shim is compiled as strict C11. */
        name = (const char *)(entry + 2);
        limit = (size_t)entry_size - 2;
        for (length = 0; length < limit && name[length] != '\0'; ++length) {
        }
        *name_out = name;
        *name_len_out = (uint64_t)length;
        return 0;
    }
    return 1;
}

/* Compiles PHP mbstring's caseless MIME selector through the native PCRE2 API.
 * Returns zero on success, a positive compile error, or a negative ABI failure.
 * The caller owns a successful handle until mime_free; no PHP callbacks run. */
int32_t elephc_pcre2_v1_mime_compile(
    void **handle_out,
    const uint8_t *pattern,
    uint64_t length,
    uint64_t *error_offset_out
) {
    pcre2_code *code;
    int error = 0;
    PCRE2_SIZE offset = 0;
    if (handle_out != NULL) {
        *handle_out = NULL;
    }
    if (error_offset_out != NULL) {
        *error_offset_out = 0;
    }
    if (handle_out == NULL || error_offset_out == NULL
        || (pattern == NULL && length != 0) || length > PTRDIFF_MAX) {
        return PCRE2_ERROR_BADDATA;
    }
    code = elephc_pcre2_compile_locale(
        pattern == NULL ? (const uint8_t *)"" : pattern,
        (PCRE2_SIZE)length, PCRE2_CASELESS, 0, &error, &offset);
    if (code == NULL) {
        *error_offset_out = (uint64_t)offset;
        return (int32_t)error;
    }
    *handle_out = code;
    return 0;
}

/* Returns one for a match, zero for no match, and a negative PCRE2 error otherwise.
 * Byte lengths are explicit; the host applies PHP's C-string boundaries first. */
int32_t elephc_pcre2_v1_mime_match(void *handle, const uint8_t *subject, uint64_t length) {
    pcre2_match_data *data;
    int result;
    if (handle == NULL || (subject == NULL && length != 0) || length > PTRDIFF_MAX) {
        return PCRE2_ERROR_BADDATA;
    }
    data = pcre2_match_data_create_from_pattern((pcre2_code *)handle, NULL);
    if (data == NULL) {
        return PCRE2_ERROR_NOMEMORY;
    }
    result = pcre2_match((pcre2_code *)handle, subject == NULL ? (const uint8_t *)"" : subject,
        (PCRE2_SIZE)length, 0, 0, data, NULL);
    pcre2_match_data_free(data);
    return result >= 0 ? 1 : (result == PCRE2_ERROR_NOMATCH ? 0 : (int32_t)result);
}

/* Releases a native MIME handle through the same allocator that compiled it. */
void elephc_pcre2_v1_mime_free(void *handle) {
    pcre2_code_free((pcre2_code *)handle);
}

/* Compiles one PHP regexp body for the filter bridge's diagnostics. Returns zero on success,
 * a positive diagnostic length in `message`, or a negative PCRE2 error on an ABI failure.
 * The compile uses the same locale character tables as matching, so a pattern PCRE2 accepts
 * here cannot fail during the later match because of different ctype tables. */
int32_t elephc_pcre2_v1_php_compile_check(
    const uint8_t *pattern,
    uint64_t length,
    uint32_t options,
    uint8_t *message,
    uint64_t capacity,
    uint64_t *offset_out
) {
    int errorcode = 0;
    PCRE2_SIZE erroffset = 0;
    uint32_t extra_options = 0;
    pcre2_code *code;

    if (message == NULL || capacity > PTRDIFF_MAX || (pattern == NULL && length != 0)
        || length > PTRDIFF_MAX) {
        return PCRE2_ERROR_BADDATA;
    }
    if (offset_out != NULL) {
        *offset_out = 0;
    }
    if ((options & ELEPHC_PCRE2_FILTER_CASELESS_RESTRICT) != 0) {
        options &= ~ELEPHC_PCRE2_FILTER_CASELESS_RESTRICT;
#ifdef PCRE2_EXTRA_CASELESS_RESTRICT
        extra_options = PCRE2_EXTRA_CASELESS_RESTRICT;
#endif
    }
    code = elephc_pcre2_compile_locale(pattern == NULL ? (const uint8_t *)"" : pattern,
        (PCRE2_SIZE)length, options, extra_options, &errorcode, &erroffset);
    if (code != NULL) {
        pcre2_code_free(code);
        return 0;
    }
    if (offset_out != NULL) {
        *offset_out = (uint64_t)erroffset;
    }
    return (int32_t)pcre2_get_error_message(errorcode, message, (PCRE2_SIZE)capacity);
}

/* Copies a NUL-terminated PCRE2 diagnostic and returns its length excluding NUL.
 * A short buffer returns PCRE2_ERROR_NOMEMORY and remains NUL-terminated. */
int32_t elephc_pcre2_v1_error_message(int32_t error, uint8_t *buffer, uint64_t capacity) {
    if (buffer == NULL || capacity > PTRDIFF_MAX) {
        return PCRE2_ERROR_BADDATA;
    }
    if (capacity == 0) {
        return PCRE2_ERROR_NOMEMORY;
    }
    return (int32_t)pcre2_get_error_message((int)error, buffer, (PCRE2_SIZE)capacity);
}

/* Lends the capture runtime an offset-pair vector of `bytes` bytes. A pattern with up to 16
 * slots (nearly every pattern) uses the thread's own buffer, so a preg_match with captures no
 * longer pays a malloc and a free; a nested call while the buffer is out (a callback running
 * another preg_*), or a bigger pattern, gets a malloc'd block. Returns NULL when malloc fails.
 *
 * Every vector is preceded by a 16-byte header {tag, owner}: the thread's own buffer carries
 * ELEPHC_PCRE2_PAIRS_POOLED and its owning block, a malloc'd one carries ELEPHC_PCRE2_PAIRS_MALLOCED,
 * so elephc_pcre2_v1_pairs_release() decides from the vector itself, on whichever thread it runs. */
void *elephc_pcre2_v1_pairs_acquire(uint64_t bytes) {
    elephc_pcre2_v1_owned *owned = elephc_pcre2_v1_owned_get();

    if (bytes <= sizeof(owned->pairs_buf)
        && __atomic_exchange_n(&owned->pairs_busy, 1, __ATOMIC_ACQUIRE) == 0) {
        return owned->pairs_buf;
    }
    if (bytes > SIZE_MAX - 2U * sizeof(uint64_t)) {
        return NULL;
    }
    {
        uint64_t *block = (uint64_t *)malloc((size_t)bytes + 2U * sizeof(uint64_t));

        if (block == NULL) {
            return NULL;
        }
        block[0] = ELEPHC_PCRE2_PAIRS_MALLOCED;
        block[1] = 0;
        return block + 2;
    }
}

/* Takes back a vector from elephc_pcre2_v1_pairs_acquire (NULL is accepted). The header tag, not
 * the calling thread's buffer, says what the vector is: a vector lent from one thread's buffer
 * and given back on another thread frees that buffer's busy flag instead of reaching free() on a
 * heap-block interior pointer. */
void elephc_pcre2_v1_pairs_release(void *pairs) {
    uint64_t *header;

    if (pairs == NULL) {
        return;
    }
    header = (uint64_t *)pairs - 2;
    if (header[0] == ELEPHC_PCRE2_PAIRS_POOLED) {
        __atomic_store_n(&((elephc_pcre2_v1_owned *)(uintptr_t)header[1])->pairs_busy, 0, __ATOMIC_RELEASE);
    } else if (header[0] == ELEPHC_PCRE2_PAIRS_MALLOCED) {
        header[0] = 0;
        free(header);
    }
}
