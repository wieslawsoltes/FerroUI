#include "profile_cold.h"
#include "llvm/ADT/SmallVector.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/Module.h"
#include "llvm/Passes/PassBuilder.h"
#include "llvm/Plugins/PassPlugin.h"
#include "llvm/Transforms/IPO/FunctionMerging.h"

using namespace llvm;

namespace {
// This experiment covers ordinary cold Rust functions. Leave extension
// calling conventions, intrinsic operands, and EH to their original code.
bool isOrdinary(Function &F) {
  if (!F.hasLocalLinkage() || F.hasPersonalityFn() || F.hasSection() ||
      F.isVarArg() || F.hasGC() || F.size() > 32 ||
      F.getInstructionCount() > 256)
    return false;
  for (auto &BB : F) {
    if (BB.hasAddressTaken() || BB.isEHPad())
      return false;
    for (auto &I : BB) {
      if (auto *Call = dyn_cast<CallBase>(&I)) {
        auto *Callee = Call->getCalledFunction();
        if (!Callee || Callee->isIntrinsic() || Call->hasOperandBundles() ||
            !isa<CallInst>(Call) || cast<CallInst>(Call)->isMustTailCall())
          return false;
      }
      if (isa<AtomicCmpXchgInst, AtomicRMWInst, FenceInst, IndirectBrInst>(I))
        return false;
    }
  }
  return true;
}

struct FerroUINextFMPass : OptionalPassInfoMixin<FerroUINextFMPass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &MAM) {
    const auto &Summary = MAM.getResult<ProfileSummaryAnalysis>(M);
    if (!Summary.hasInstrumentationProfile())
      return PreservedAnalyses::all();
    auto &FAM = MAM.getResult<FunctionAnalysisManagerModuleProxy>(M).getManager();
    SmallVector<Function *, 0> Protected;
    for (Function &F : M) {
      if (F.isDeclaration() || F.hasFnAttribute(Attribute::NoMerge))
        continue;
      if (isOrdinary(F) && isProfiledCold(F, Summary, FAM))
        continue;
      F.addFnAttr(Attribute::NoMerge);
      Protected.push_back(&F);
    }
    auto Result = FunctionMergingPass().run(M, MAM);
    for (Function *F : Protected)
      F->removeFnAttr(Attribute::NoMerge);
    return Result;
  }
};
} // namespace

extern "C" ::llvm::PassPluginLibraryInfo llvmGetPassPluginInfo() {
  return {LLVM_PLUGIN_API_VERSION, "FerroUIF3M", LLVM_VERSION_STRING,
          [](PassBuilder &PB) {
            PB.registerFullLinkTimeOptimizationLastEPCallback(
                [](ModulePassManager &MPM, OptimizationLevel) {
                  MPM.addPass(FerroUINextFMPass());
                });
          }};
}
