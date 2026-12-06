#pragma once

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

void pf_murmur2_four_bytes(const uint8_t* data, uint32_t* h, uint32_t* len);
uint32_t pf_murmur2_hash_bytes(const uint8_t* data, size_t len);

#ifdef __cplusplus
}
#endif
