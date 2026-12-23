// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

/* A C99 consumer with a fallible staging allocator. */
#include "isotrip_v1.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct stage {
    void *(*allocate)(size_t);
    uint8_t *data;
    size_t length;
};

static uint32_t accept(void *context, const uint8_t *data, size_t length) {
    struct stage *stage = context;
    if (!stage || stage->data) return ISOTRIP_OUTPUT;
    stage->data = stage->allocate(length);
    if (!stage->data) return ISOTRIP_ALLOC;
    memcpy(stage->data, data, length);
    stage->length = length;
    return ISOTRIP_OK;
}

static void *exhausted(size_t length) {
    (void)length;
    return NULL;
}

static int check_failure(void) {
    IsotripV1 *call = isotrip_v1_new();
    if (!call) return 1;
    struct stage stage = { exhausted, NULL, 0 };
    int failed = isotrip_v1_discover(call, accept, &stage) != ISOTRIP_ALLOC
        || stage.data || stage.length
        || isotrip_v1_discover(call, accept, NULL) != ISOTRIP_OUTPUT
        || isotrip_v1_execute(call, NULL, 1, accept, &stage) != ISOTRIP_INVALID
        || isotrip_v1_discover(call, NULL, NULL) != ISOTRIP_INVALID;
    return isotrip_v1_release(call) != ISOTRIP_OK || failed;
}

int main(int argc, char **argv) {
    if (isotrip_v1_abi_version() != ISOTRIP_ABI || check_failure()) return 1;
    uint8_t command[65536];
    size_t length = fread(command, 1, sizeof command, stdin);
    if (ferror(stdin) || !feof(stdin)) return 2;
    IsotripV1 *call = isotrip_v1_new();
    if (!call) return 3;
    struct stage stage = { malloc, NULL, 0 };
    uint32_t status = ISOTRIP_OK;
    if (argc == 2 && !strcmp(argv[1], "--cancel"))
        status = isotrip_v1_cancel(call);
    if (status == ISOTRIP_OK)
        status = isotrip_v1_execute(call, command, length, accept, &stage);
    int failed = isotrip_v1_release(call) != ISOTRIP_OK
        || status != ISOTRIP_OK || !stage.data
        || fwrite(stage.data, 1, stage.length, stdout) != stage.length
        || fflush(stdout);
    free(stage.data);
    return failed ? 4 : 0;
}
