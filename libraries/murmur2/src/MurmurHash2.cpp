//-----------------------------------------------------------------------------
// MurmurHash2 was written by Austin Appleby, and is placed in the public
// domain. The author hereby disclaims copyright to this source code.
//
// This was modified as to possibilitate it's usage incrementally.
// Those modifications are also placed in the public domain, and the author of
// such modifications hereby disclaims copyright to this source code.

#include "MurmurHash2.h"
#include <vector>
#include "prismfork_rust.h"

namespace Murmur2 {

uint32_t hash(Reader* file_stream, std::size_t buffer_size, std::function<bool(char)> filter_out)
{
    std::vector<char> buffer(buffer_size);
    std::vector<uint8_t> filtered;

    do {
        int read = file_stream->read(buffer.data(), static_cast<int>(buffer_size));
        for (int i = 0; i < read; i++) {
            if (!filter_out(buffer[i]))
                filtered.push_back(static_cast<uint8_t>(buffer[i]));
        }
    } while (!file_stream->eof());

    return pf_murmur2_hash_bytes(filtered.data(), filtered.size());
}

void FourBytes_MurmurHash2(const unsigned char* data, IncrementalHashInfo& prev)
{
    pf_murmur2_four_bytes(data, &prev.h, &prev.len);
}

}  // namespace Murmur2