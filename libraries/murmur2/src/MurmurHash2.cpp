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
    char data[4]{};

    uint32_t size = 0;
    do {
        int read = file_stream->read(buffer.data(), static_cast<int>(buffer_size));
        for (int i = 0; i < read; i++) {
            if (!filter_out(buffer[i]))
                size += 1;
        }
    } while (!file_stream->eof());

    file_stream->goToBeginning();

    int index = 0;
    IncrementalHashInfo info{ static_cast<uint32_t>(1) ^ size, size };
    do {
        int read = file_stream->read(buffer.data(), static_cast<int>(buffer_size));
        for (int i = 0; i < read; i++) {
            char c = buffer[i];
            if (filter_out(c))
                continue;

            data[index] = c;
            index = (index + 1) % 4;
            if (index == 0)
                FourBytes_MurmurHash2(reinterpret_cast<const unsigned char*>(data), info);
        }
    } while (!file_stream->eof());

    FourBytes_MurmurHash2(reinterpret_cast<const unsigned char*>(data), info);
    return info.h;
}

void FourBytes_MurmurHash2(const unsigned char* data, IncrementalHashInfo& prev)
{
    pf_murmur2_four_bytes(data, &prev.h, &prev.len);
}

}  // namespace Murmur2