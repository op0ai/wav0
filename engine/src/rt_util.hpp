// Small helpers that are safe to use on the real-time thread.
#pragma once

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstring>

#if defined(__ARM_NEON) || defined(__ARM_NEON__)
#include <arm_neon.h>
#elif defined(__SSE__) || defined(_M_X64)
#include <xmmintrin.h>
#if defined(__SSE2__) || defined(_M_X64)
#include <emmintrin.h>
#endif
#endif

namespace dstudio {

// Enables flush-to-zero / denormals-are-zero for the scope, restoring the
// previous FP control state on exit. Denormals in decaying signals can cost
// 10-100x per operation on some CPUs.
class ScopedFlushDenormals {
public:
    ScopedFlushDenormals() noexcept {
#if defined(__aarch64__)
        // Inline asm rather than __builtin_arm_rsr64/wsr64, which GCC lacks.
        asm volatile("mrs %0, fpcr" : "=r"(saved_));
        const uint64_t fz = saved_ | (uint64_t{1} << 24); // FZ
        asm volatile("msr fpcr, %0" : : "r"(fz));
#elif defined(__SSE__) || defined(_M_X64)
        saved_ = _mm_getcsr();
        _mm_setcsr(static_cast<unsigned>(saved_) | 0x8040u); // FTZ | DAZ
#endif
    }
    ~ScopedFlushDenormals() {
#if defined(__aarch64__)
        asm volatile("msr fpcr, %0" : : "r"(saved_));
#elif defined(__SSE__) || defined(_M_X64)
        _mm_setcsr(static_cast<unsigned>(saved_));
#endif
    }
    ScopedFlushDenormals(const ScopedFlushDenormals&) = delete;
    ScopedFlushDenormals& operator=(const ScopedFlushDenormals&) = delete;

private:
    uint64_t saved_ = 0;
};

// Monotonic nanoseconds. steady_clock maps to clock_gettime/mach time on the
// platforms we target: no allocation, no locks.
inline uint64_t now_ns() noexcept {
    return static_cast<uint64_t>(std::chrono::duration_cast<std::chrono::nanoseconds>(
                                     std::chrono::steady_clock::now().time_since_epoch())
                                     .count());
}

// Single-writer "raise to max" for a float atomic that a reader may reset
// with exchange(0). Lock-free; the CAS only retries if the reader raced us.
// Always inlined: it sits in the per-track meter path of render_block().
#if defined(_MSC_VER)
__forceinline
#else
[[gnu::always_inline]] inline
#endif
void atomic_store_max(std::atomic<float>& a, float v) noexcept {
    float cur = a.load(std::memory_order_relaxed);
    while (v > cur && !a.compare_exchange_weak(cur, v, std::memory_order_relaxed)) {
    }
}

// True if any sample in l[0..frames) or r[0..frames) is NaN or +/-Inf (RT-safe).
// Fast path sums with SIMD without branches; IEEE-754 addition keeps any NaN/Inf
// non-finite in the accumulator (diff = s - s produces NaN), falling back to an
// exact scan only when a non-finite lane occurs (e.g. NaN, Inf, or large sum overflow).
inline bool has_non_finite_stereo(const float* l, const float* r, uint32_t frames) noexcept {
    if (frames == 0) return false;
    uint32_t i = 0;
    bool suspect = false;
#if defined(__ARM_NEON) || defined(__ARM_NEON__)
    float32x4_t s0 = vdupq_n_f32(0.0f), s1 = vdupq_n_f32(0.0f);
    float32x4_t s2 = vdupq_n_f32(0.0f), s3 = vdupq_n_f32(0.0f);
    for (; i + 8 <= frames; i += 8) {
        s0 = vaddq_f32(s0, vld1q_f32(l + i));
        s1 = vaddq_f32(s1, vld1q_f32(r + i));
        s2 = vaddq_f32(s2, vld1q_f32(l + i + 4));
        s3 = vaddq_f32(s3, vld1q_f32(r + i + 4));
    }
    for (; i + 4 <= frames; i += 4) {
        s0 = vaddq_f32(s0, vld1q_f32(l + i));
        s1 = vaddq_f32(s1, vld1q_f32(r + i));
    }
    const float32x4_t s = vaddq_f32(vaddq_f32(s0, s2), vaddq_f32(s1, s3));
    const float32x4_t diff = vsubq_f32(s, s);
    if (vminvq_u32(vceqq_f32(diff, diff)) == 0u) suspect = true;
#elif defined(__SSE__) || defined(_M_X64)
    __m128 s0 = _mm_setzero_ps(), s1 = _mm_setzero_ps();
    __m128 s2 = _mm_setzero_ps(), s3 = _mm_setzero_ps();
    if (((reinterpret_cast<std::uintptr_t>(l) | reinterpret_cast<std::uintptr_t>(r)) & 15u) == 0u) {
        for (; i + 16 <= frames; i += 16) {
            s0 = _mm_add_ps(s0, _mm_load_ps(l + i));
            s1 = _mm_add_ps(s1, _mm_load_ps(r + i));
            s2 = _mm_add_ps(s2, _mm_load_ps(l + i + 4));
            s3 = _mm_add_ps(s3, _mm_load_ps(r + i + 4));
            s0 = _mm_add_ps(s0, _mm_load_ps(l + i + 8));
            s1 = _mm_add_ps(s1, _mm_load_ps(r + i + 8));
            s2 = _mm_add_ps(s2, _mm_load_ps(l + i + 12));
            s3 = _mm_add_ps(s3, _mm_load_ps(r + i + 12));
        }
        for (; i + 4 <= frames; i += 4) {
            s0 = _mm_add_ps(s0, _mm_load_ps(l + i));
            s1 = _mm_add_ps(s1, _mm_load_ps(r + i));
        }
    } else {
        for (; i + 8 <= frames; i += 8) {
            s0 = _mm_add_ps(s0, _mm_loadu_ps(l + i));
            s1 = _mm_add_ps(s1, _mm_loadu_ps(r + i));
            s2 = _mm_add_ps(s2, _mm_loadu_ps(l + i + 4));
            s3 = _mm_add_ps(s3, _mm_loadu_ps(r + i + 4));
        }
        for (; i + 4 <= frames; i += 4) {
            s0 = _mm_add_ps(s0, _mm_loadu_ps(l + i));
            s1 = _mm_add_ps(s1, _mm_loadu_ps(r + i));
        }
    }
    const __m128 s = _mm_add_ps(_mm_add_ps(s0, s2), _mm_add_ps(s1, s3));
    const __m128 diff = _mm_sub_ps(s, s);
    if (_mm_movemask_ps(_mm_cmpunord_ps(diff, diff)) != 0) suspect = true;
#endif
    float tail = 0.0f;
    for (; i < frames; ++i) tail += l[i] + r[i];
    if (!std::isfinite(tail)) suspect = true;
    if (!suspect) [[likely]] return false;
    for (uint32_t k = 0; k < frames; ++k) {
        if (!std::isfinite(l[k]) || !std::isfinite(r[k])) return true;
    }
    return false;
}

// Replace any NaN or +/-Inf samples in p[0..n) with 0.0f.
inline void sanitize_non_finite(float* p, std::size_t n) noexcept {
    if (p == nullptr || n == 0) return;
    std::size_t i = 0;
    bool suspect = false;
#if defined(__ARM_NEON) || defined(__ARM_NEON__)
    float32x4_t s0 = vdupq_n_f32(0.0f), s1 = vdupq_n_f32(0.0f);
    for (; i + 8 <= n; i += 8) {
        s0 = vaddq_f32(s0, vld1q_f32(p + i));
        s1 = vaddq_f32(s1, vld1q_f32(p + i + 4));
    }
    for (; i + 4 <= n; i += 4) s0 = vaddq_f32(s0, vld1q_f32(p + i));
    const float32x4_t s = vaddq_f32(s0, s1);
    const float32x4_t diff = vsubq_f32(s, s);
    if (vminvq_u32(vceqq_f32(diff, diff)) == 0u) suspect = true;
#elif defined(__SSE__) || defined(_M_X64)
    __m128 s0 = _mm_setzero_ps(), s1 = _mm_setzero_ps();
    if ((reinterpret_cast<std::uintptr_t>(p) & 15u) == 0u) {
        for (; i + 16 <= n; i += 16) {
            s0 = _mm_add_ps(s0, _mm_load_ps(p + i));
            s1 = _mm_add_ps(s1, _mm_load_ps(p + i + 4));
            s0 = _mm_add_ps(s0, _mm_load_ps(p + i + 8));
            s1 = _mm_add_ps(s1, _mm_load_ps(p + i + 12));
        }
        for (; i + 4 <= n; i += 4) s0 = _mm_add_ps(s0, _mm_load_ps(p + i));
    } else {
        for (; i + 8 <= n; i += 8) {
            s0 = _mm_add_ps(s0, _mm_loadu_ps(p + i));
            s1 = _mm_add_ps(s1, _mm_loadu_ps(p + i + 4));
        }
        for (; i + 4 <= n; i += 4) s0 = _mm_add_ps(s0, _mm_loadu_ps(p + i));
    }
    const __m128 s = _mm_add_ps(s0, s1);
    const __m128 diff = _mm_sub_ps(s, s);
    if (_mm_movemask_ps(_mm_cmpunord_ps(diff, diff)) != 0) suspect = true;
#endif
    float tail = 0.0f;
    for (; i < n; ++i) tail += p[i];
    if (!std::isfinite(tail)) suspect = true;
    if (!suspect) [[likely]] return;
    for (std::size_t k = 0; k < n; ++k) {
        if (!std::isfinite(p[k])) p[k] = 0.0f;
    }
}

} // namespace dstudio
