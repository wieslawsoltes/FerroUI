#include "llvm/ADT/SmallPtrSet.h"
#include "llvm/ADT/SmallVector.h"
#include "llvm/Analysis/BlockFrequencyInfo.h"
#include "llvm/Analysis/ProfileSummaryInfo.h"
#include "llvm/CodeGen/GlobalMergeFunctions.h"
#include "llvm/IR/Attributes.h"
#include "llvm/IR/Module.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Plugins/PassPlugin.h"
#include "llvm/Support/raw_ostream.h"
#include "llvm/Transforms/IPO/MergeFunctions.h"

using namespace llvm;

namespace {
struct FerroUIColdMergePass : OptionalPassInfoMixin<FerroUIColdMergePass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &MAM) {
    const auto &Summary = MAM.getResult<ProfileSummaryAnalysis>(M);
    if (!Summary.hasInstrumentationProfile()) {
      errs() << "FerroUI cold merge: no instrumentation profile\n";
      return PreservedAnalyses::all();
    }

    auto &FAM = MAM.getResult<FunctionAnalysisManagerModuleProxy>(M).getManager();
    SmallPtrSet<Function *, 32> OriginalFunctions;
    SmallVector<Function *, 0> Protected;
    unsigned ColdFunctions = 0;
    for (Function &F : M) {
      OriginalFunctions.insert(&F);
      if (F.isDeclaration() || F.hasFnAttribute(Attribute::NoMerge))
        continue;

      // A cold entry alone is insufficient when a function contains a hot loop.
      if (!F.hasFnAttribute(Attribute::NoIPA) &&
          Summary.isFunctionEntryCold(&F) &&
          Summary.isFunctionColdInCallGraph(&F, FAM.getResult<BlockFrequencyAnalysis>(F))) {
        ++ColdFunctions;
        continue;
      }
      F.addFnAttr(Attribute::NoMerge);
      Protected.push_back(&F);
    }

    errs() << "FerroUI cold merge: " << ColdFunctions << " cold functions, "
           << Protected.size() << " protected functions\n";
    auto Preserved = GlobalMergeFuncPass().run(M, MAM);
    // The parameteriser respects NoMerge, so these functions still exist.
    for (Function *F : Protected)
      F->removeFnAttr(Attribute::NoMerge);

    if (Preserved.areAllPreserved())
      return Preserved;

    SmallVector<Function *, 0> ParameterisedBodies;
    for (Function &F : M)
      if (!OriginalFunctions.contains(&F))
        ParameterisedBodies.push_back(&F);

    // Consolidate identical bodies emitted by the parameteriser. The existing
    // functions are outside the exact merger's candidate set.
    MergeFunctionsPass::runOnFunctions(ParameterisedBodies);
    return PreservedAnalyses::none();
  }
};
} // namespace

extern "C" ::llvm::PassPluginLibraryInfo llvmGetPassPluginInfo() {
  return {LLVM_PLUGIN_API_VERSION, "FerroUIColdMerge", LLVM_VERSION_STRING,
          [](PassBuilder &PB) {
            PB.registerFullLinkTimeOptimizationLastEPCallback(
                [](ModulePassManager &MPM, OptimizationLevel) {
                  MPM.addPass(FerroUIColdMergePass());
                });
          }};
}
