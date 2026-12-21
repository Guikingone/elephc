/* Thread-lifecycle harness for the embedded PCRE2 shim: thread exit must free the exiting
 * thread's cache, handle pool and match state (heap growth per exited thread stays tiny), and an
 * offset-pair vector lent on one thread must be releasable on another. Linked against the shim
 * source and the managed/host PCRE2 archives by tests/native_pcre2_shim_tests.rs. */
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#if defined(__APPLE__)
#include <malloc/malloc.h>
#else
#include <malloc.h>
#endif

int32_t elephc_pcre2_v1_compile(void **handle_out, const char *pattern_z, uint32_t cflags, uint64_t *slots_out);
int32_t elephc_pcre2_v1_exec(void *handle, const char *subject_z, uint64_t slots, int64_t *pairs, uint32_t eflags);
void elephc_pcre2_v1_free(void *handle);
void *elephc_pcre2_v1_pairs_acquire(uint64_t bytes);
void elephc_pcre2_v1_pairs_release(void *pairs);

#define CHECK(condition, message)                                                      \
    do {                                                                               \
        if (!(condition)) {                                                            \
            fprintf(stderr, "threads harness failure at line %d: %s\n", __LINE__, message); \
            exit(1);                                                                   \
        }                                                                              \
    } while (0)

/* Bytes currently allocated from the process heap. */
static size_t heap_in_use(void) {
#if defined(__APPLE__)
    malloc_statistics_t stats;
    malloc_zone_statistics(NULL, &stats);
    return stats.size_in_use;
#else
    return mallinfo2().uordblks;
#endif
}

/* Fills the thread's pattern cache and handle pool: 17 distinct patterns compiled, matched and
 * released together, so the 16-entry handle pool is full when the thread exits. */
static void *churn(void *unused) {
    void *handles[17];
    uint64_t slots;
    char pattern[96];
    int64_t pairs[8];
    int index;

    (void)unused;
    for (index = 0; index < 17; ++index) {
        snprintf(pattern, sizeof pattern, "(a%d)|(b+)c[0-9]{%d}x*[a-z]{2,%d}", index, index + 1, index + 5);
        CHECK(elephc_pcre2_v1_compile(&handles[index], pattern, 0, &slots) == 0, "compile");
        (void)elephc_pcre2_v1_exec(handles[index], "bbbc1x", 3, pairs, 0);
    }
    for (index = 0; index < 17; ++index) {
        elephc_pcre2_v1_free(handles[index]);
    }
    return NULL;
}

static void *release_on_other_thread(void *vector) {
    elephc_pcre2_v1_pairs_release(vector);
    return NULL;
}

int main(void) {
    enum { ROUNDS = 8, WIDTH = 8 };
    pthread_t threads[WIDTH];
    size_t before, after;
    void *lent, *again, *nested, *big;
    pthread_t other;
    int round, index;

    /* One thread first, so one-time process state (key creation) is not counted. */
    CHECK(pthread_create(&threads[0], NULL, churn, NULL) == 0, "create");
    pthread_join(threads[0], NULL);

    before = heap_in_use();
    for (round = 0; round < ROUNDS; ++round) {
        for (index = 0; index < WIDTH; ++index) {
            CHECK(pthread_create(&threads[index], NULL, churn, NULL) == 0, "create");
        }
        for (index = 0; index < WIDTH; ++index) {
            pthread_join(threads[index], NULL);
        }
    }
    after = heap_in_use();
    if (after > before && (after - before) / (ROUNDS * WIDTH) > 2048) {
        fprintf(stderr, "exited threads leaked %zu bytes each\n", (after - before) / (ROUNDS * WIDTH));
        return 1;
    }

    /* A vector lent here and released on another thread frees the lender's buffer again. */
    lent = elephc_pcre2_v1_pairs_acquire(64);
    CHECK(lent != NULL, "acquire");
    nested = elephc_pcre2_v1_pairs_acquire(64);
    CHECK(nested != NULL && nested != lent, "a nested lend while the buffer is out gets its own block");
    big = elephc_pcre2_v1_pairs_acquire(1 << 16);
    CHECK(big != NULL && big != lent, "an oversized lend is a separate block");
    memset(big, 0, 1 << 16);
    CHECK(pthread_create(&other, NULL, release_on_other_thread, lent) == 0, "create");
    pthread_join(other, NULL);
    CHECK(pthread_create(&other, NULL, release_on_other_thread, nested) == 0, "create");
    pthread_join(other, NULL);
    CHECK(pthread_create(&other, NULL, release_on_other_thread, big) == 0, "create");
    pthread_join(other, NULL);
    again = elephc_pcre2_v1_pairs_acquire(64);
    CHECK(again == lent, "the lender's own buffer is free again after a cross-thread release");
    elephc_pcre2_v1_pairs_release(again);
    elephc_pcre2_v1_pairs_release(NULL);

    puts("pcre2 shim threads: ok");
    return 0;
}
