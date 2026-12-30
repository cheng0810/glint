#include <libheif/heif.h>
#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <stdexcept>

#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT
// build-linux.sh lets the decoder call this instead of __cxa_atexit.
extern "C" int photoviewer_heif_keep(void (*)(void*), void*, void*) { return 0; }
#endif

struct PhotoViewerImage {
    uint8_t* pixels;
    size_t length;
    uint32_t width;
    uint32_t height;
};

static void check(heif_error error) {
    if (error.code != heif_error_Ok) {
        throw std::runtime_error(error.message ? error.message : "HEIC decoding failed");
    }
}

struct LibrarySession {
    LibrarySession() { check(heif_init(nullptr)); }
    ~LibrarySession() { heif_deinit(); }
};

extern "C" EXPORT
int pv_heif_decode(const uint8_t* data, size_t length, PhotoViewerImage* output,
                   char* error, size_t error_capacity) noexcept {
    *output = {};
    try {
        // C++ synchronizes first initialization. Keep libheif's global registry stable
        // while independent viewer and editor contexts decode concurrently.
        static LibrarySession session;
        std::unique_ptr<heif_context, decltype(&heif_context_free)> context(heif_context_alloc(), heif_context_free);
        if (!context) { throw std::bad_alloc(); }
        auto* limits = heif_context_get_security_limits(context.get());
        limits->max_image_size_pixels = 96ULL * 1024 * 1024;
        limits->max_memory_block_size = 384ULL * 1024 * 1024;
        limits->max_total_memory = 512ULL * 1024 * 1024;
        check(heif_context_read_from_memory_without_copy(context.get(), data, length, nullptr));
        heif_image_handle* raw_handle = nullptr;
        check(heif_context_get_primary_image_handle(context.get(), &raw_handle));
        std::unique_ptr<heif_image_handle, decltype(&heif_image_handle_release)> handle(raw_handle, heif_image_handle_release);
        const int declared_width = heif_image_handle_get_width(handle.get());
        const int declared_height = heif_image_handle_get_height(handle.get());
        if (declared_width <= 0 || declared_height <= 0 || declared_width > 24000 || declared_height > 24000) {
            throw std::runtime_error("Image dimensions exceed 24000 pixels per side");
        }
        heif_image* raw_image = nullptr;
        check(heif_decode_image(handle.get(), &raw_image, heif_colorspace_RGB, heif_chroma_interleaved_RGBA, nullptr));
        std::unique_ptr<heif_image, decltype(&heif_image_release)> image(raw_image, heif_image_release);
        // Use decoded plane dimensions, which include HEIF crop/rotation/mirror transforms.
        const int width = heif_image_get_width(image.get(), heif_channel_interleaved);
        const int height = heif_image_get_height(image.get(), heif_channel_interleaved);
        if (width <= 0 || height <= 0 || width > 24000 || height > 24000) {
            throw std::runtime_error("Invalid decoded dimensions");
        }
        const size_t row_bytes = static_cast<size_t>(width) * 4;
        const size_t bytes = row_bytes * static_cast<size_t>(height);
        if (bytes > 384ULL * 1024 * 1024) { throw std::runtime_error("Decoded image exceeds 384 MiB"); }
        size_t stride = 0;
        const uint8_t* plane = heif_image_get_plane_readonly2(image.get(), heif_channel_interleaved, &stride);
        if (!plane || stride < row_bytes) { throw std::runtime_error("Invalid RGBA plane"); }
        std::unique_ptr<uint8_t, decltype(&std::free)> pixels(static_cast<uint8_t*>(std::malloc(bytes)), std::free);
        if (!pixels) { throw std::bad_alloc(); }
        for (int y = 0; y < height; ++y) {
            std::memcpy(pixels.get() + static_cast<size_t>(y) * row_bytes, plane + static_cast<size_t>(y) * stride, row_bytes);
        }
        if (heif_image_is_premultiplied_alpha(image.get())) {
            for (size_t i = 0; i < bytes; i += 4) {
                const unsigned alpha = pixels.get()[i + 3];
                for (size_t channel = 0; channel < 3; ++channel) {
                    pixels.get()[i + channel] = alpha ? static_cast<uint8_t>(std::min(255U, (pixels.get()[i + channel] * 255U + alpha / 2) / alpha)) : 0;
                }
            }
        }
        output->pixels = pixels.release(); output->length = bytes;
        output->width = static_cast<uint32_t>(width); output->height = static_cast<uint32_t>(height);
        return 0;
    } catch (const std::exception& exception) {
        std::snprintf(error, error_capacity, "%s", exception.what());
    } catch (...) {
        std::snprintf(error, error_capacity, "%s", "Unknown HEIC decoding error");
    }
    return 1;
}

extern "C" EXPORT
void pv_heif_free(PhotoViewerImage* image) noexcept {
    std::free(image->pixels);
    *image = {};
}
