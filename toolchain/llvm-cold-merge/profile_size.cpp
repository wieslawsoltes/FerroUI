#include "profile_cold.h"
#include "llvm/IR/Module.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Plugins/PassPlugin.h"
#include "llvm/Support/raw_ostream.h"

using namespace llvm;

namespace {
struct FerroUIProfileSizePass : OptionalPassInfoMixin<FerroUIProfileSizePass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &MAM) {
    const auto &Summary = MAM.getResult<ProfileSummaryAnalysis>(M);
    if (!Summary.hasInstrumentationProfile())
      return PreservedAnalyses::all();

    auto &FAM = MAM.getResult<FunctionAnalysisManagerModuleProxy>(M).getManager();
    unsigned AnnotatedFunctions = 0;
    for (Function &F : M) {
      if (F.isDeclaration() || F.hasMinSize() || F.hasOptNone() ||
          !isProfiledCold(F, Summary, FAM))
        continue;

      F.addFnAttr(Attribute::OptimizeForSize);
      F.addFnAttr(Attribute::MinSize);
      ++AnnotatedFunctions;
    }
    errs() << "FerroUI profile size: " << AnnotatedFunctions << " annotated functions\n";
    return AnnotatedFunctions ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};
} // namespace

extern "C" ::llvm::PassPluginLibraryInfo llvmGetPassPluginInfo() {
  return {LLVM_PLUGIN_API_VERSION, "FerroUIProfileSize", LLVM_VERSION_STRING,
          [](PassBuilder &PB) {
            PB.registerFullLinkTimeOptimizationEarlyEPCallback(
                [](ModulePassManager &MPM, OptimizationLevel) {
                  MPM.addPass(FerroUIProfileSizePass());
                });
          }};
}
