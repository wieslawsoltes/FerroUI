// The thread pool Graphite compiles its pipelines on (`ContextOptions::fExecutor`), and what each of its jobs does
// before and after it compiles.
//
// This file declares what it uses of `SkExecutor` itself, with the virtual members in the order and with the
// bodies of `include/core/SkExecutor.h`: the headers of Skia are not on the include path of this crate (a build
// that takes Skia's published binaries has none). It is compiled without the types of the classes, as Skia is,
// and so is linked with either.

#include <functional>
#include <memory>
#include <utility>

class SkExecutor {
public:
    virtual ~SkExecutor();
    static std::unique_ptr<SkExecutor> MakeMultiListFIFOThreadPool(int numWorkLists, int threads, bool allowBorrowing);
    virtual void add(std::function<void(void)> fn, int /* workList */) { this->add(std::move(fn)); }
    virtual void add(std::function<void(void)>) = 0;
    virtual int discardAllPendingWork() { return 0; }
    virtual void borrow() {}

protected:
    SkExecutor() = default;
    SkExecutor(const SkExecutor&) = delete;
    SkExecutor& operator=(const SkExecutor&) = delete;
};

namespace {

class GatedExecutor;

// A job, with the list it came on; none for one that came without.
struct Call {
    std::function<void(void)> fn;
    int workList;
    GatedExecutor* executor;
};

extern "C" {
// What can be done with a job, for `pipeline_gate.rs`.
struct JobCalls {
    // Compiles.
    void (*run)(void* call);
    // Takes it from the thread that has it, to be done later.
    void* (*keep)(void* call);
    // Hands one that was kept to the pool again.
    void (*again)(void* kept);
};
// In Rust: runs a job that compiles a pipeline of the context with this gate, or keeps it.
typedef void (*Compile)(const JobCalls*, void* call, const void* gate);
}

// Hands every call on to the pool, and has each job run by `compile`.
class GatedExecutor final : public SkExecutor {
public:
    GatedExecutor(SkExecutor* pool, Compile compile, const void* gate) : fPool(pool), fCompile(compile), fGate(gate) {}

    void add(std::function<void(void)> fn, int workList) override { this->add(Call{std::move(fn), workList, this}); }
    void add(std::function<void(void)> fn) override { this->add(Call{std::move(fn), -1, this}); }
    int discardAllPendingWork() override { return fPool->discardAllPendingWork(); }
    void borrow() override { fPool->borrow(); }

    void add(Call call) {
        int workList = call.workList;
        auto job = [this, call = std::move(call)]() mutable { fCompile(&kCalls, &call, fGate); };
        if (workList < 0) {
            fPool->add(std::move(job));
        } else {
            fPool->add(std::move(job), workList);
        }
    }

private:
    static const JobCalls kCalls;

    SkExecutor* fPool;
    Compile fCompile;
    const void* fGate;
};

extern "C" {
static void run(void* call) { static_cast<Call*>(call)->fn(); }
static void* keep(void* call) { return new Call(std::move(*static_cast<Call*>(call))); }
static void again(void* kept) {
    std::unique_ptr<Call> call(static_cast<Call*>(kept));
    GatedExecutor* executor = call->executor;
    executor->add(std::move(*call));
}
}

const JobCalls GatedExecutor::kCalls = {run, keep, again};

}  // namespace

extern "C" {

#ifdef FERROUI_MAKES_THE_POOL
// An executor with two work lists, as Graphite's pipeline manager uses them: the pipelines a
// recording waits for before those made ahead. `threads` is at least 1. The caller owns it.
SkExecutor* ferroui_skia_pipeline_executor_new(int threads) {
    // Not borrowing: the thread that waits for a pipeline does not run other compiles meanwhile.
    return SkExecutor::MakeMultiListFIFOThreadPool(2, threads < 1 ? 1 : threads, false).release();
}
#endif

// An executor in front of `pool`, whose jobs `compile` runs with `gate`. Neither is ever deleted: Skia asks that an
// executor outlive every context made with it.
SkExecutor* ferroui_skia_pipeline_executor_gated(SkExecutor* pool, Compile compile, const void* gate) {
    return new GatedExecutor(pool, compile, gate);
}

}  // extern "C"
