// The images a recorder of Graphite is given that are no textures (`RecorderOptions::fImageProvider`).
//
// Graphite draws textures only. It asks the provider of its recorder for one wherever a draw has
// another image: the image itself, a shader or a filter of it, an atlas, a picture that is played.
// The Skia binding in use has the option as a field and no way to make a provider, so this file
// has the class, and what it answers is a function of Rust (`image_provider.rs`).
//
// Like `pipeline_executor.cpp` it declares what it uses of Skia itself, because the headers of
// Skia are not on the include path of this crate. The names here are not those of Skia, so that no
// symbol of it is made twice; the members are in the order of `include/core/SkRefCnt.h` and
// `include/gpu/graphite/ImageProvider.h`.

#include <atomic>
#include <cstdint>

// The name of the function that makes a provider: a library with two of them (`build.rs` of the
// C ABI of Skia) gives one another name.
#ifndef FERROUI_IMAGE_PROVIDER_NEW
#define FERROUI_IMAGE_PROVIDER_NEW ferroui_skia_image_provider_new
#endif

namespace {

// `SkRefCntBase` and `SkRefCnt`. Skia counts with the field and calls the second virtual member at the end.
class Counted {
public:
    Counted() : fRefCnt(1) {}
    virtual ~Counted() {}

private:
    virtual void internal_dispose() const { delete this; }

    mutable std::atomic<int32_t> fRefCnt;
};

// `sk_sp<SkImage>` as a result: one pointer in a class with a destructor of its own, for which the
// caller has the place (`SK_TRIVIAL_ABI` is empty, as Skia is built here).
class Given {
public:
    explicit Given(void* image) : fPtr(image) {}
    Given(const Given& other) : fPtr(other.fPtr) {}
    ~Given() {}

private:
    void* fPtr;
};

// `SkImage::RequiredProperties`.
struct RequiredProperties {
    bool fMipmapped;
};

// The texture of `image` on `recorder` with one reference for the caller, or null: nothing is drawn then.
using Find = void* (*)(void* images, void* recorder, const void* image, bool mipmapped);
// The last recorder that asked is gone.
using Gone = void (*)(void* images);

// `skgpu::graphite::ImageProvider`.
class ImageProvider : public Counted {
public:
    ImageProvider(void* images, Find find, Gone gone) : fImages(images), fFind(find), fGone(gone) {}
    ~ImageProvider() override { fGone(fImages); }

    virtual Given findOrCreate(void* recorder, const void* image, RequiredProperties properties) {
        return Given(fFind(fImages, recorder, image, properties.fMipmapped));
    }

private:
    void* fImages;
    Find fFind;
    Gone fGone;
};

}  // namespace

// A provider with one reference, for `RecorderOptions::fImageProvider`. It has `images` until `gone`.
extern "C" void* FERROUI_IMAGE_PROVIDER_NEW(void* images, Find find, Gone gone) {
    return new ImageProvider(images, find, gone);
}
