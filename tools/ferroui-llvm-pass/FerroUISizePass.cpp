// FerroUI Whole-Program LLVM LTO Size Optimization Plugin
//
// Provides three New Pass Manager ModulePasses targeting Rust OOP generics and
// metadata root retention in FerroUI executables and WebAssembly modules:
//
//   1. `ferroui-merge-similar`:
//      Constant-parameterized generic function merging. Standard LLVM
//      MergeFunctions only folds bit-for-bit identical functions; Rust OOP
//      monomorphizations (AnyValue::any_value_eq, StyledCodec, EffectiveValue,
//      ValueStore, ValueTypes::register_object, OnceLock::initialize, etc.)
//      differ only in a few constant operands (TypeId i128s, &'static TypeInfo,
//      property/vtable statics). This pass factors those differing constants
//      into a shared `internal fastcc` core function and rewrites each member
//      into a tiny thunk.
//
//   2. `ferroui-oop-trim`:
//      Whole-program OOP reflection & dead-root trimming. Inspects the LTO
//      call graph for runtime reflection consumers (`TypeInfo::markup`,
//      `MarkupType::find_*`, `ValueTypes` untyped lookups) and provably dead
//      `PropertyRoutes::route_unregister` / `StyledCodec::unregister` slots,
//      nulling unreachable constant pointers so GlobalDCE cascades away dead
//      metadata tables, closure wrappers, and converters.
//
//   3. `ferroui-size-pipeline`:
//      Convenience pipeline running `ferroui-oop-trim`, `globaldce`,
//      `ferroui-merge-similar`, `globaldce`, `strip-dead-prototypes`.
//
// Usage with `opt`:
//   opt --load-pass-plugin=libferroui_size_pass.dylib \
//       -passes="ferroui-size-pipeline" input.ll -o output.bc
//
// Usage with `rustc` (when LLVM major version matches rustc's LLVM):
//   rustc -Z llvm-plugins=/path/to/libferroui_size_pass.dylib ...

#include "llvm/ADT/DenseMap.h"
#include "llvm/ADT/DenseSet.h"
#include "llvm/ADT/Hashing.h"
#include "llvm/ADT/SmallVector.h"
#include "llvm/ADT/StringRef.h"
#include "llvm/Config/llvm-config.h"
#include "llvm/Demangle/Demangle.h"
#include "llvm/IR/Constants.h"
#include "llvm/IR/DataLayout.h"
#include "llvm/IR/Function.h"
#include "llvm/IR/GlobalVariable.h"
#include "llvm/IR/IRBuilder.h"
#include "llvm/IR/Instructions.h"
#include "llvm/IR/IntrinsicInst.h"
#include "llvm/IR/Module.h"
#include "llvm/IR/PassManager.h"
#include "llvm/IR/Verifier.h"
#include "llvm/Passes/PassBuilder.h"
#if __has_include("llvm/Plugins/PassPlugin.h")
#include "llvm/Plugins/PassPlugin.h"
#else
#include "llvm/Passes/PassPlugin.h"
#endif
#include "llvm/Support/CommandLine.h"
#include "llvm/Support/FileSystem.h"
#include "llvm/Support/raw_ostream.h"
#include "llvm/TargetParser/Triple.h"
#include "llvm/Transforms/IPO/GlobalDCE.h"
#include "llvm/Transforms/IPO/StripDeadPrototypes.h"
#include "llvm/Transforms/Utils/Cloning.h"

#include <algorithm>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

using namespace llvm;

namespace {

static cl::opt<unsigned> MaxMergeParams(
    "ferroui-merge-max-params",
    cl::desc("Maximum constant parameters to factor out in ferroui-merge-similar"),
    cl::init(8));

static cl::opt<unsigned> MinMergeInsts(
    "ferroui-merge-min-insts",
    cl::desc("Minimum instruction count for a candidate function in ferroui-merge-similar"),
    cl::init(10));

static cl::opt<unsigned> MinMergeSavings(
    "ferroui-merge-min-savings",
    cl::desc("Minimum net IR instruction savings to merge a group"),
    cl::init(12));

static cl::opt<bool> MergeCalleePtrs(
    "ferroui-merge-callees",
    cl::desc("Also parameterize differing direct function callees with identical ABI"),
    cl::init(false));

static cl::opt<std::string> TrimMarkupMode(
    "ferroui-oop-trim-markup",
    cl::desc("Trim TypeInfo::markup / MarkupTyped::MARKUP roots: auto, force, off"),
    cl::init("auto"));

static cl::opt<std::string> TrimValueTypesMode(
    "ferroui-oop-trim-value-types",
    cl::desc("Trim TypeInfo::handle_registration roots: auto, force, off"),
    cl::init("auto"));

static cl::opt<bool> TrimDeadUnregister(
    "ferroui-oop-trim-unregister",
    cl::desc("Trim dead PropertyRoutes/StyledCodec unregister slots when unregister_by_module is uncalled"),
    cl::init(true));

static cl::opt<bool> PrintSizeStats(
    "ferroui-size-stats",
    cl::desc("Print FerroUI LLVM size-optimization statistics to stderr"),
    cl::init(true));

static cl::opt<uint64_t> PgoHotThreshold(
    "ferroui-pgo-hot-threshold",
    cl::desc("Skip merging functions with PGO entry count >= threshold (0 disables PGO gating)"),
    cl::init(1));

static cl::opt<bool> PgoColdMinSize(
    "ferroui-pgo-cold-minsize",
    cl::desc("Mark local functions with PGO entry count == 0 as minsize + cold in ferroui-pgo-cold-opt"),
    cl::init(true));

static cl::opt<std::string> EmitOrderFile(
    "ferroui-emit-order-file",
    cl::desc("Write post-pass hot symbol order file (entry count > 0, sorted descending) to this path"),
    cl::init(""));

static cl::opt<std::string> OrderSymbolPrefix(
    "ferroui-order-prefix",
    cl::desc("Symbol prefix for -ferroui-emit-order-file ('auto' adds '_' for Mach-O, '' for ELF/COFF)"),
    cl::init("auto"));

static cl::opt<bool> EnableVfeWpdInPipeline(
    "ferroui-enable-vfe-wpd",
    cl::desc("Run ferroui-vfe-wpd (dead VTable slot elimination + monomorphic/noop devirtualization) inside ferroui-size-pipeline"),
    cl::init(false));

static cl::opt<bool> EnableRelativeVTablesInPipeline(
    "ferroui-relative-vtables",
    cl::desc("Run ferroui-relative-vtables (PC-relative i32 VTable lowering) inside ferroui-size-pipeline"),
    cl::init(false));

// ---------------------------------------------------------------------------
// Pass 1: Constant-Parameterized Generic Function Merging
// ---------------------------------------------------------------------------

struct OperandSlot {
  enum Kind : uint8_t {
    Arg,
    Inst,
    BB,
    FixedConst,
    ParamConst,
  } kind;
  uint32_t id = 0;
  const Constant *fixedConst = nullptr;
};

struct ParamUse {
  unsigned bbIdx;
  unsigned instIdx;
  unsigned opIdx;
  unsigned paramIdx;
};

struct CandidateFunc {
  Function *F = nullptr;
  unsigned numInsts = 0;
  uint64_t hash = 0;
  SmallVector<Constant *, 8> paramConsts;
  SmallVector<Type *, 8> paramTypes;
  SmallVector<ParamUse, 16> paramUses;
};

static bool isParameterizableOperand(const Instruction &I, unsigned OpIdx,
                                     const Value *V) {
  auto *C = dyn_cast<Constant>(V);
  if (!C)
    return false;

  // Never parameterize null, undef, poison, or aggregate zeros (keep cheap fixed).
  if (isa<ConstantPointerNull>(C) || isa<UndefValue>(C) ||
      isa<ConstantAggregateZero>(C))
    return false;

  // Instruction-specific positions that MUST remain compile-time constants.
  if (isa<SwitchInst>(&I) || isa<AllocaInst>(&I) ||
      isa<ShuffleVectorInst>(&I) || isa<ExtractElementInst>(&I) ||
      isa<InsertElementInst>(&I) || isa<GetElementPtrInst>(&I) ||
      isa<LandingPadInst>(&I) || isa<CatchSwitchInst>(&I) ||
      isa<FuncletPadInst>(&I) || isa<AtomicCmpXchgInst>(&I) ||
      isa<AtomicRMWInst>(&I)) {
    // Allow pointer base (op 0) of GEP only if it's a GlobalVariable, not indices.
    if (isa<GetElementPtrInst>(&I)) {
      if (OpIdx == 0 && isa<GlobalVariable>(C))
        return true;
    }
    return false;
  }

  if (auto *CB = dyn_cast<CallBase>(&I)) {
    // Never touch intrinsic callees, threadlocal_address globals, or immarg operands.
    if (auto *II = dyn_cast<IntrinsicInst>(&I)) {
      if (II->getIntrinsicID() == Intrinsic::threadlocal_address)
        return false;
      if (CB->isCallee(&I.getOperandUse(OpIdx)))
        return false;
      if (CB->paramHasAttr(OpIdx, Attribute::ImmArg))
        return false;
      // Keep memcpy/memset alignment/volatile flags fixed.
      if (OpIdx >= 2)
        return false;
    }
    if (CB->isCallee(&I.getOperandUse(OpIdx))) {
      if (!MergeCalleePtrs)
        return false;
      auto *CalleeF = dyn_cast<Function>(C);
      if (!CalleeF || CalleeF->isIntrinsic() || CalleeF->isVarArg())
        return false;
      // Only parameterize callees with plain calling conventions and no byval/sret.
      for (unsigned a = 0; a < CB->arg_size(); ++a) {
        if (CB->paramHasAttr(a, Attribute::ByVal) ||
            CB->paramHasAttr(a, Attribute::StructRet) ||
            CB->paramHasAttr(a, Attribute::InAlloca) ||
            CB->paramHasAttr(a, Attribute::Preallocated))
          return false;
      }
      return true;
    }
    // Don't parameterize arguments that carry ABI-sensitive struct/imm attributes.
    if (OpIdx < CB->arg_size() &&
        (CB->paramHasAttr(OpIdx, Attribute::ImmArg) ||
         CB->paramHasAttr(OpIdx, Attribute::ByVal) ||
         CB->paramHasAttr(OpIdx, Attribute::StructRet) ||
         CB->paramHasAttr(OpIdx, Attribute::InAlloca)))
      return false;
  }

  // Parameterize GlobalVariables (TypeInfo, vtables, statics) and large integer
  // literals (TypeId i128s, hashes >= 64-bit, non-trivial values).
  // Never parameterize thread-local globals (must stay direct for TLS relocations).
  if (auto *GV = dyn_cast<GlobalVariable>(C)) {
    if (GV->isThreadLocal())
      return false;
    return true;
  }
  if (auto *GA = dyn_cast<GlobalAlias>(C)) {
    if (GA->isThreadLocal())
      return false;
    return true;
  }
  if (auto *CE = dyn_cast<ConstantExpr>(C)) {
    // Allow GEP/bitcast constant expressions referencing a non-TLS GlobalVariable.
    if (!CE->getType()->isPointerTy())
      return false;
    if (auto *GV = dyn_cast<GlobalVariable>(CE->getOperand(0))) {
      if (GV->isThreadLocal())
        return false;
    }
    return true;
  }
  if (auto *CI = dyn_cast<ConstantInt>(C)) {
    unsigned BW = CI->getBitWidth();
    if (BW >= 64) {
      // Keep tiny constants (-1, 0, 1, 2, 4, 8, 16) fixed for better codegen.
      if (BW == 64) {
        int64_t Val = CI->getSExtValue();
        if (Val >= -1 && Val <= 32)
          return false;
      }
      return true;
    }
    return false;
  }
  return false;
}

static bool isEligibleFunction(const Function &F) {
  if (F.isDeclaration() || !F.hasLocalLinkage() || F.isVarArg())
    return false;
  if (F.hasFnAttribute(Attribute::AlwaysInline) ||
      F.hasFnAttribute(Attribute::Naked) ||
      F.hasFnAttribute(Attribute::NoMerge) ||
      F.hasFnAttribute(Attribute::NoDuplicate) ||
      F.hasFnAttribute(Attribute::Convergent))
    return false;
  if (F.getName().starts_with("__ferroui_merged_"))
    return false;
  // Skip functions with swifterror/inalloca/preallocated params or EH pads.
  for (const Argument &Arg : F.args()) {
    if (Arg.hasSwiftErrorAttr() || Arg.hasInAllocaAttr() ||
        Arg.hasPreallocatedAttr())
      return false;
  }
  unsigned InstCount = 0;
  for (const BasicBlock &BB : F) {
    if (BB.hasAddressTaken())
      return false;
    for (const Instruction &I : BB) {
      ++InstCount;
      if (isa<LandingPadInst>(&I) || isa<ResumeInst>(&I) ||
          isa<CatchSwitchInst>(&I) || isa<FuncletPadInst>(&I) ||
          isa<CallBrInst>(&I))
        return false;
      if (auto *CB = dyn_cast<CallBase>(&I)) {
        if (CB->isInlineAsm())
          return false;
        if (auto *CI = dyn_cast<CallInst>(&I)) {
          if (CI->isMustTailCall())
            return false;
        }
      }
      for (const Value *Op : I.operands()) {
        if (isa<BlockAddress>(Op))
          return false;
      }
    }
  }
  return InstCount >= MinMergeInsts;
}

static bool buildCandidate(Function &F, CandidateFunc &Out) {
  Out.F = &F;
  DenseMap<const BasicBlock *, uint32_t> BBIds;
  DenseMap<const Value *, uint32_t> ValIds;
  DenseMap<Constant *, unsigned> ConstSlot;

  uint32_t NextBB = 0;
  for (const BasicBlock &BB : F)
    BBIds[&BB] = NextBB++;

  uint32_t NextVal = 0;
  for (const Argument &Arg : F.args())
    ValIds[&Arg] = NextVal++;
  for (const BasicBlock &BB : F)
    for (const Instruction &I : BB)
      ValIds[&I] = NextVal++;

  hash_code H = hash_combine(
      F.getFunctionType(), static_cast<unsigned>(F.getCallingConv()),
      F.hasPersonalityFn() ? F.getPersonalityFn() : nullptr, NextBB);

  unsigned BBIdx = 0;
  unsigned InstTotal = 0;
  for (const BasicBlock &BB : F) {
    unsigned InstIdx = 0;
    for (const Instruction &I : BB) {
      ++InstTotal;
      H = hash_combine(H, I.getOpcode(), I.getType(), I.getNumOperands());
      if (auto *Cmp = dyn_cast<CmpInst>(&I))
        H = hash_combine(H, static_cast<unsigned>(Cmp->getPredicate()));
      if (auto *GEP = dyn_cast<GetElementPtrInst>(&I))
        H = hash_combine(H, GEP->getSourceElementType(), GEP->isInBounds());
      if (auto *EV = dyn_cast<ExtractValueInst>(&I))
        H = hash_combine(H, hash_combine_range(EV->idx_begin(), EV->idx_end()));
      if (auto *IV = dyn_cast<InsertValueInst>(&I))
        H = hash_combine(H, hash_combine_range(IV->idx_begin(), IV->idx_end()));
      if (auto *LI = dyn_cast<LoadInst>(&I))
        H = hash_combine(H, LI->getAlign().value(), LI->isVolatile(),
                         static_cast<unsigned>(LI->getOrdering()));
      if (auto *SI = dyn_cast<StoreInst>(&I))
        H = hash_combine(H, SI->getAlign().value(), SI->isVolatile(),
                         static_cast<unsigned>(SI->getOrdering()));
      if (auto *AI = dyn_cast<AllocaInst>(&I))
        H = hash_combine(H, AI->getAllocatedType(), AI->getAlign().value());
      if (auto *CB = dyn_cast<CallBase>(&I))
        H = hash_combine(H, CB->getFunctionType(),
                         static_cast<unsigned>(CB->getCallingConv()));

      for (unsigned OpIdx = 0, E = I.getNumOperands(); OpIdx < E; ++OpIdx) {
        Value *Op = I.getOperand(OpIdx);
        if (auto *OpBB = dyn_cast<BasicBlock>(Op)) {
          H = hash_combine(H, 1u, BBIds.lookup(OpBB));
        } else if (isa<Argument>(Op) || isa<Instruction>(Op)) {
          H = hash_combine(H, 2u, ValIds.lookup(Op));
        } else if (isParameterizableOperand(I, OpIdx, Op)) {
          auto *C = cast<Constant>(Op);
          auto It = ConstSlot.find(C);
          unsigned Slot;
          if (It == ConstSlot.end()) {
            Slot = Out.paramConsts.size();
            if (Slot >= MaxMergeParams)
              return false;
            ConstSlot[C] = Slot;
            Out.paramConsts.push_back(C);
            Out.paramTypes.push_back(C->getType());
          } else {
            Slot = It->second;
          }
          Out.paramUses.push_back({BBIdx, InstIdx, OpIdx, Slot});
          H = hash_combine(H, 3u, Slot, C->getType());
        } else {
          H = hash_combine(H, 4u, Op);
        }
      }
      ++InstIdx;
    }
    ++BBIdx;
  }

  // Only merge functions that actually have >= 1 parameterizable constant
  // (0-constant identical functions are already folded by standard MergeFunctions).
  if (Out.paramConsts.empty())
    return false;

  Out.numInsts = InstTotal;
  Out.hash = static_cast<uint64_t>(H);
  return true;
}

static bool structurallyEqual(const CandidateFunc &A, const CandidateFunc &B) {
  Function &FA = *A.F;
  Function &FB = *B.F;
  if (FA.getFunctionType() != FB.getFunctionType())
    return false;
  if (FA.getCallingConv() != FB.getCallingConv())
    return false;
  if (FA.hasPersonalityFn() != FB.hasPersonalityFn())
    return false;
  if (FA.hasPersonalityFn() && FA.getPersonalityFn() != FB.getPersonalityFn())
    return false;
  if (A.paramTypes != B.paramTypes)
    return false;
  if (A.paramUses.size() != B.paramUses.size())
    return false;
  if (FA.size() != FB.size())
    return false;

  // Verify parameter attributes match for ABI safety (byval, sret, zext, sext).
  for (unsigned i = 0; i < FA.arg_size(); ++i) {
    const Argument *ArgA = FA.getArg(i);
    const Argument *ArgB = FB.getArg(i);
    if (ArgA->hasByValAttr() != ArgB->hasByValAttr() ||
        ArgA->hasStructRetAttr() != ArgB->hasStructRetAttr() ||
        ArgA->hasZExtAttr() != ArgB->hasZExtAttr() ||
        ArgA->hasSExtAttr() != ArgB->hasSExtAttr())
      return false;
    if (ArgA->hasByValAttr() && ArgA->getParamByValType() != ArgB->getParamByValType())
      return false;
    if (ArgA->hasStructRetAttr() && ArgA->getParamStructRetType() != ArgB->getParamStructRetType())
      return false;
  }

  DenseMap<const BasicBlock *, uint32_t> BBA, BBB;
  DenseMap<const Value *, uint32_t> ValA, ValB;
  uint32_t Id = 0;
  for (const BasicBlock &BB : FA) BBA[&BB] = Id++;
  Id = 0;
  for (const BasicBlock &BB : FB) BBB[&BB] = Id++;
  Id = 0;
  for (const Argument &Arg : FA.args()) ValA[&Arg] = Id++;
  for (const BasicBlock &BB : FA)
    for (const Instruction &I : BB) ValA[&I] = Id++;
  Id = 0;
  for (const Argument &Arg : FB.args()) ValB[&Arg] = Id++;
  for (const BasicBlock &BB : FB)
    for (const Instruction &I : BB) ValB[&I] = Id++;

  size_t UseCursor = 0;
  unsigned BBIdx = 0;
  auto ItA = FA.begin(), ItB = FB.begin();
  for (; ItA != FA.end(); ++ItA, ++ItB, ++BBIdx) {
    if (ItA->size() != ItB->size())
      return false;
    unsigned InstIdx = 0;
    auto IA = ItA->begin(), IB = ItB->begin();
    for (; IA != ItA->end(); ++IA, ++IB, ++InstIdx) {
      if (IA->getOpcode() != IB->getOpcode() || IA->getType() != IB->getType() ||
          IA->getNumOperands() != IB->getNumOperands())
        return false;
      if (auto *CA = dyn_cast<CmpInst>(&*IA)) {
        if (CA->getPredicate() != cast<CmpInst>(&*IB)->getPredicate())
          return false;
      }
      if (auto *GA = dyn_cast<GetElementPtrInst>(&*IA)) {
        auto *GB = cast<GetElementPtrInst>(&*IB);
        if (GA->getSourceElementType() != GB->getSourceElementType() ||
            GA->isInBounds() != GB->isInBounds())
          return false;
      }
      if (auto *EA = dyn_cast<ExtractValueInst>(&*IA)) {
        if (EA->getIndices() != cast<ExtractValueInst>(&*IB)->getIndices())
          return false;
      }
      if (auto *IVA = dyn_cast<InsertValueInst>(&*IA)) {
        if (IVA->getIndices() != cast<InsertValueInst>(&*IB)->getIndices())
          return false;
      }
      if (auto *LA = dyn_cast<LoadInst>(&*IA)) {
        auto *LB = cast<LoadInst>(&*IB);
        if (LA->getAlign() != LB->getAlign() || LA->isVolatile() != LB->isVolatile() ||
            LA->getOrdering() != LB->getOrdering() ||
            LA->getSyncScopeID() != LB->getSyncScopeID())
          return false;
      }
      if (auto *SA = dyn_cast<StoreInst>(&*IA)) {
        auto *SB = cast<StoreInst>(&*IB);
        if (SA->getAlign() != SB->getAlign() || SA->isVolatile() != SB->isVolatile() ||
            SA->getOrdering() != SB->getOrdering() ||
            SA->getSyncScopeID() != SB->getSyncScopeID())
          return false;
      }
      if (auto *AA = dyn_cast<AllocaInst>(&*IA)) {
        auto *AB = cast<AllocaInst>(&*IB);
        if (AA->getAllocatedType() != AB->getAllocatedType() ||
            AA->getAlign() != AB->getAlign() ||
            AA->getAddressSpace() != AB->getAddressSpace())
          return false;
      }
      if (auto *PA = dyn_cast<PHINode>(&*IA)) {
        auto *PB = cast<PHINode>(&*IB);
        for (unsigned k = 0; k < PA->getNumIncomingValues(); ++k) {
          if (BBA.lookup(PA->getIncomingBlock(k)) != BBB.lookup(PB->getIncomingBlock(k)))
            return false;
        }
      }
      if (auto *SWA = dyn_cast<SwitchInst>(&*IA)) {
        auto *SWB = cast<SwitchInst>(&*IB);
        if (SWA->getNumCases() != SWB->getNumCases())
          return false;
        auto Ca = SWA->case_begin(), Cb = SWB->case_begin();
        for (; Ca != SWA->case_end(); ++Ca, ++Cb) {
          if (Ca->getCaseValue() != Cb->getCaseValue() ||
              BBA.lookup(Ca->getCaseSuccessor()) != BBB.lookup(Cb->getCaseSuccessor()))
            return false;
        }
      }
      if (auto *CBA = dyn_cast<CallBase>(&*IA)) {
        auto *CBB = cast<CallBase>(&*IB);
        if (CBA->getFunctionType() != CBB->getFunctionType() ||
            CBA->getCallingConv() != CBB->getCallingConv() ||
            CBA->getAttributes() != CBB->getAttributes())
          return false;
      }
      if (auto *SHA = dyn_cast<ShuffleVectorInst>(&*IA)) {
        if (SHA->getShuffleMask() != cast<ShuffleVectorInst>(&*IB)->getShuffleMask())
          return false;
      }

      for (unsigned OpIdx = 0, E = IA->getNumOperands(); OpIdx < E; ++OpIdx) {
        bool IsParamA = UseCursor < A.paramUses.size() &&
                        A.paramUses[UseCursor].bbIdx == BBIdx &&
                        A.paramUses[UseCursor].instIdx == InstIdx &&
                        A.paramUses[UseCursor].opIdx == OpIdx;
        bool IsParamB = UseCursor < B.paramUses.size() &&
                        B.paramUses[UseCursor].bbIdx == BBIdx &&
                        B.paramUses[UseCursor].instIdx == InstIdx &&
                        B.paramUses[UseCursor].opIdx == OpIdx;
        if (IsParamA != IsParamB)
          return false;
        if (IsParamA) {
          if (A.paramUses[UseCursor].paramIdx != B.paramUses[UseCursor].paramIdx)
            return false;
          ++UseCursor;
          continue;
        }
        Value *OpA = IA->getOperand(OpIdx);
        Value *OpB = IB->getOperand(OpIdx);
        if (auto *OpBBA = dyn_cast<BasicBlock>(OpA)) {
          auto *OpBBB = dyn_cast<BasicBlock>(OpB);
          if (!OpBBB || BBA.lookup(OpBBA) != BBB.lookup(OpBBB))
            return false;
        } else if (isa<Argument>(OpA) || isa<Instruction>(OpA)) {
          if (!(isa<Argument>(OpB) || isa<Instruction>(OpB)) ||
              ValA.lookup(OpA) != ValB.lookup(OpB))
            return false;
        } else if (OpA != OpB) {
          return false;
        }
      }
    }
  }
  return UseCursor == A.paramUses.size();
}

struct FerroMergeSimilarFunctionsPass
    : public PassInfoMixin<FerroMergeSimilarFunctionsPass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    std::vector<CandidateFunc> Candidates;
    unsigned HotSkipped = 0;
    for (Function &F : M) {
      if (!isEligibleFunction(F))
        continue;
      if (PgoHotThreshold > 0) {
        if (auto EC = F.getEntryCount(); EC && EC->getCount() >= PgoHotThreshold) {
          ++HotSkipped;
          continue;
        }
      }
      CandidateFunc Cand;
      if (buildCandidate(F, Cand))
        Candidates.push_back(std::move(Cand));
    }

    // Bucket by structural hash.
    DenseMap<uint64_t, SmallVector<size_t, 4>> Buckets;
    for (size_t i = 0; i < Candidates.size(); ++i)
      Buckets[Candidates[i].hash].push_back(i);

    unsigned GroupsMerged = 0;
    unsigned FuncsMerged = 0;
    uint64_t InstsSaved = 0;
    unsigned MergedCounter = 0;

    for (auto &KV : Buckets) {
      auto &Indices = KV.second;
      if (Indices.size() < 2)
        continue;

      // Partition each hash bucket into exact structurally-equal equivalence classes.
      SmallVector<SmallVector<size_t, 4>, 2> Classes;
      for (size_t Idx : Indices) {
        bool Placed = false;
        for (auto &Cls : Classes) {
          if (structurallyEqual(Candidates[Cls[0]], Candidates[Idx])) {
            Cls.push_back(Idx);
            Placed = true;
            break;
          }
        }
        if (!Placed)
          Classes.push_back({Idx});
      }

      for (auto &Cls : Classes) {
        if (Cls.size() < 2)
          continue;

        const CandidateFunc &Proto = Candidates[Cls[0]];
        // Determine which param slots ACTUALLY vary across members of this class.
        SmallVector<unsigned, 8> VaryingSlots;
        for (unsigned s = 0; s < Proto.paramConsts.size(); ++s) {
          Constant *First = Proto.paramConsts[s];
          bool Varies = false;
          for (size_t k = 1; k < Cls.size(); ++k) {
            if (Candidates[Cls[k]].paramConsts[s] != First) {
              Varies = true;
              break;
            }
          }
          if (Varies)
            VaryingSlots.push_back(s);
        }

        // If 0 slots vary, standard MergeFunctions handles it (or merge anyway with 0 extra params).
        unsigned ExtraParams = VaryingSlots.size();
        unsigned ThunkCost = 2 + ExtraParams;
        if (Proto.numInsts <= ThunkCost)
          continue;
        uint64_t NetSavings =
            static_cast<uint64_t>(Cls.size() - 1) * (Proto.numInsts - ThunkCost);
        if (NetSavings < MinMergeSavings)
          continue;

        // Build mapping from old param slot -> new extra argument index.
        DenseMap<unsigned, unsigned> SlotToExtraArg;
        for (unsigned i = 0; i < VaryingSlots.size(); ++i)
          SlotToExtraArg[VaryingSlots[i]] = i;

        Function *Canon = Proto.F;
        FunctionType *OrigFTy = Canon->getFunctionType();
        SmallVector<Type *, 16> NewParams(OrigFTy->param_begin(),
                                          OrigFTy->param_end());
        for (unsigned Slot : VaryingSlots)
          NewParams.push_back(Proto.paramTypes[Slot]);

        FunctionType *CoreFTy =
            FunctionType::get(OrigFTy->getReturnType(), NewParams, false);
        Function *Core = Function::Create(
            CoreFTy, GlobalValue::InternalLinkage,
            "__ferroui_merged_" + std::to_string(MergedCounter++), &M);
        Core->setCallingConv(CallingConv::Fast);
        Core->setUnnamedAddr(GlobalValue::UnnamedAddr::Global);
        if (Canon->hasPersonalityFn())
          Core->setPersonalityFn(Canon->getPersonalityFn());

        // Map original arguments to Core's first arguments.
        ValueToValueMapTy VMap;
        unsigned ArgIdx = 0;
        for (Argument &Arg : Canon->args()) {
          VMap[&Arg] = Core->getArg(ArgIdx++);
        }

        SmallVector<ReturnInst *, 8> Returns;
        CloneFunctionInto(Core, Canon, VMap,
                          CloneFunctionChangeType::LocalChangesOnly, Returns);
        // CloneFunctionInto copies calling conv & attributes from Canon; restore FastCC
        // and strip any attrs that could conflict with parameterized constants.
        Core->setCallingConv(CallingConv::Fast);
        Core->removeFnAttr(Attribute::InlineHint);
        Core->addFnAttr(Attribute::NoInline);

        // Replace varying constant uses inside Core with the new extra Arguments.
        unsigned OrigArgCount = OrigFTy->getNumParams();
        SmallVector<BasicBlock *, 16> CoreBBs;
        for (BasicBlock &BB : *Core)
          CoreBBs.push_back(&BB);

        for (const ParamUse &PU : Proto.paramUses) {
          auto It = SlotToExtraArg.find(PU.paramIdx);
          if (It == SlotToExtraArg.end())
            continue;
          BasicBlock *BB = CoreBBs[PU.bbIdx];
          auto IIt = BB->begin();
          std::advance(IIt, PU.instIdx);
          IIt->setOperand(PU.opIdx, Core->getArg(OrigArgCount + It->second));
        }

        // Verify Core before mutating member functions.
        if (verifyFunction(*Core, &errs())) {
          Core->eraseFromParent();
          continue;
        }

        // Propagate aggregate PGO entry count onto Core so hot/warm shared cores
        // are ordered beside their callers in ferroui-emit-order.
        uint64_t TotalEntryCount = 0;
        bool AnyEntryCount = false;
        for (size_t Idx : Cls) {
          if (auto EC = Candidates[Idx].F->getEntryCount()) {
            AnyEntryCount = true;
            TotalEntryCount += EC->getCount();
          }
        }
        if (AnyEntryCount) {
          Core->setEntryCount(TotalEntryCount);
        }

        // Check if tail call is safe for members.
        bool CanTailCall = true;
        for (const Argument &Arg : Canon->args()) {
          if (Arg.hasByValAttr() || Arg.hasStructRetAttr()) {
            CanTailCall = false;
            break;
          }
        }

        // Rewrite every member function into a minimal thunk calling Core.
        for (size_t Idx : Cls) {
          const CandidateFunc &Cand = Candidates[Idx];
          Function *MF = Cand.F;
          auto SavedEC = MF->getEntryCount();
          MF->deleteBody();
          if (SavedEC) {
            MF->setEntryCount(*SavedEC);
          }
          BasicBlock *Entry = BasicBlock::Create(M.getContext(), "entry", MF);
          IRBuilder<> Builder(Entry);

          SmallVector<Value *, 16> CallArgs;
          for (Argument &Arg : MF->args())
            CallArgs.push_back(&Arg);
          for (unsigned Slot : VaryingSlots)
            CallArgs.push_back(Cand.paramConsts[Slot]);

          CallInst *CI = Builder.CreateCall(CoreFTy, Core, CallArgs);
          CI->setCallingConv(CallingConv::Fast);
          if (CanTailCall)
            CI->setTailCall(true);
          // Propagate byval/sret attributes on original arguments.
          for (unsigned i = 0; i < MF->arg_size(); ++i) {
            const Argument *Arg = MF->getArg(i);
            if (Arg->hasByValAttr())
              CI->addParamAttr(i, Attribute::getWithByValType(
                                      M.getContext(), Arg->getParamByValType()));
            if (Arg->hasStructRetAttr())
              CI->addParamAttr(i, Attribute::getWithStructRetType(
                                      M.getContext(), Arg->getParamStructRetType()));
          }
          if (OrigFTy->getReturnType()->isVoidTy())
            Builder.CreateRetVoid();
          else
            Builder.CreateRet(CI);
        }

        ++GroupsMerged;
        FuncsMerged += static_cast<unsigned>(Cls.size());
        InstsSaved += NetSavings;
      }
    }

    if (PrintSizeStats) {
      errs() << "[ferroui-merge-similar] merged " << FuncsMerged
             << " functions into " << GroupsMerged << " shared cores (~"
             << InstsSaved << " IR insts saved, hot_skipped=" << HotSkipped
             << ")\n";
    }
    return GroupsMerged > 0 ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};

// ---------------------------------------------------------------------------
// Pass 2: Whole-Program FerroUI OOP Root & Dead VTable Slot Trimming
// ---------------------------------------------------------------------------

static std::string demangleSymbol(StringRef Raw) {
  return llvm::demangle(Raw.str());
}

static bool symbolMatches(StringRef Raw, StringRef Sub1, StringRef Sub2 = "") {
  auto matches = [&](StringRef Name) {
    return Name.contains(Sub1) && (Sub2.empty() || Name.contains(Sub2));
  };
  if (matches(Raw))
    return true;
  std::string Dem = demangleSymbol(Raw);
  return matches(Dem);
}

static bool constantContainsSubstr(const Constant *C, StringRef Needle,
                                   DenseSet<const Constant *> &Visited) {
  if (!C || !Visited.insert(C).second)
    return false;
  if (auto *GV = dyn_cast<GlobalValue>(C))
    return symbolMatches(GV->getName(), Needle);
  for (unsigned i = 0, E = C->getNumOperands(); i < E; ++i) {
    if (auto *OpC = dyn_cast<Constant>(C->getOperand(i))) {
      if (constantContainsSubstr(OpC, Needle, Visited))
        return true;
    }
  }
  return false;
}

static Constant *replaceMatchingPtrsInConstant(Constant *C, StringRef Needle,
                                               Constant *Replacement,
                                               unsigned &ReplacedCount) {
  if (!C)
    return C;
  if (auto *GV = dyn_cast<GlobalValue>(C)) {
    if (symbolMatches(GV->getName(), Needle)) {
      ++ReplacedCount;
      return Replacement;
    }
    return C;
  }
  if (auto *CE = dyn_cast<ConstantExpr>(C)) {
    DenseSet<const Constant *> Visited;
    if (CE->getType()->isPointerTy() && constantContainsSubstr(CE, Needle, Visited)) {
      ++ReplacedCount;
      return Replacement;
    }
    return C;
  }
  if (auto *CS = dyn_cast<ConstantStruct>(C)) {
    SmallVector<Constant *, 16> Elems;
    bool Changed = false;
    for (unsigned i = 0, E = CS->getNumOperands(); i < E; ++i) {
      Constant *Op = CS->getOperand(i);
      Constant *NewOp = replaceMatchingPtrsInConstant(Op, Needle, Replacement, ReplacedCount);
      Changed |= (NewOp != Op);
      Elems.push_back(NewOp);
    }
    return Changed ? ConstantStruct::get(CS->getType(), Elems) : C;
  }
  if (auto *CA = dyn_cast<ConstantArray>(C)) {
    SmallVector<Constant *, 16> Elems;
    bool Changed = false;
    for (unsigned i = 0, E = CA->getNumOperands(); i < E; ++i) {
      Constant *Op = CA->getOperand(i);
      Constant *NewOp = replaceMatchingPtrsInConstant(Op, Needle, Replacement, ReplacedCount);
      Changed |= (NewOp != Op);
      Elems.push_back(NewOp);
    }
    return Changed ? ConstantArray::get(CA->getType(), Elems) : C;
  }
  return C;
}

static bool hasFunctionMatching(const Module &M, StringRef Sub1,
                                StringRef Sub2 = "") {
  for (const Function &F : M) {
    if (F.isDeclaration())
      continue;
    if (symbolMatches(F.getName(), Sub1, Sub2))
      return true;
  }
  return false;
}

static bool isTypeInfoGlobal(const GlobalVariable &GV) {
  StringRef Raw = GV.getName();
  if (Raw.contains("FERRO_OBJECT_TYPE") ||
      (Raw.contains("StaticType") && Raw.contains("TYPE")))
    return true;
  std::string Dem = demangleSymbol(Raw);
  StringRef D(Dem);
  return D.contains("FERRO_OBJECT_TYPE") ||
         (D.contains("StaticType") && D.contains("::TYPE"));
}

struct FerroOopRootTrimPass : public PassInfoMixin<FerroOopRootTrimPass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    bool Changed = false;
    unsigned MarkupSlotsNulled = 0;
    unsigned RegisterMarkupCallsCut = 0;
    unsigned HandleRegSlotsNulled = 0;
    unsigned UnregisterSlotsCut = 0;

    // 1. Check whether runtime MarkupType reflection is consumed anywhere in the module.
    //    Uses `llvm::demangle` so both legacy Rust mangling and `v0` (`_R...`) match.
    bool HasMarkupConsumer =
        hasFunctionMatching(M, "MarkupType::find") ||
        hasFunctionMatching(M, "metadata", "MarkupType4find") ||
        hasFunctionMatching(M, "metadata", "MarkupType12find_by_name") ||
        hasFunctionMatching(M, "MarkupType::members") ||
        hasFunctionMatching(M, "ferroui_markup_xaml_loader") ||
        hasFunctionMatching(M, "ferroui_diagnostics") ||
        hasFunctionMatching(M, "ferroui_hot_reload") ||
        hasFunctionMatching(M, "ferroui_capi");

    bool DoTrimMarkup =
        (TrimMarkupMode == "force") ||
        (TrimMarkupMode == "auto" && !HasMarkupConsumer);

    if (DoTrimMarkup) {
      Constant *NullPtr = ConstantPointerNull::get(PointerType::getUnqual(M.getContext()));
      // Null `MARKUP` pointers inside `StaticType::TYPE` and `FERRO_OBJECT_TYPE` globals.
      for (GlobalVariable &GV : M.globals()) {
        if (!GV.hasInitializer() || !isTypeInfoGlobal(GV))
          continue;
        Constant *Orig = GV.getInitializer();
        unsigned Count = 0;
        Constant *Updated = replaceMatchingPtrsInConstant(Orig, "MARKUP", NullPtr, Count);
        if (Count > 0) {
          GV.setInitializer(Updated);
          MarkupSlotsNulled += Count;
          Changed = true;
        }
      }
      // Rewrite `MarkupType::register_used` / `register_table` to no-ops and erase
      // all direct calls to them so inlined callers (`__property_first_use`) drop
      // their references to `MarkupTyped::MARKUP` statics.
      SmallVector<CallBase *, 64> DeadMarkupCalls;
      for (Function &F : M) {
        if (F.isDeclaration())
          continue;
        if (symbolMatches(F.getName(), "MarkupType", "register_used") ||
            symbolMatches(F.getName(), "MarkupType", "register_table")) {
          if (F.getReturnType()->isVoidTy()) {
            for (User *U : F.users()) {
              if (auto *CB = dyn_cast<CallBase>(U)) {
                if (CB->getCalledFunction() == &F && isa<CallInst>(CB))
                  DeadMarkupCalls.push_back(CB);
              }
            }
            F.deleteBody();
            BasicBlock *Entry = BasicBlock::Create(M.getContext(), "entry", &F);
            IRBuilder<>(Entry).CreateRetVoid();
            ++RegisterMarkupCallsCut;
            Changed = true;
          }
        }
      }
      for (CallBase *CB : DeadMarkupCalls) {
        CB->eraseFromParent();
      }
    }

    // 2. Check whether ValueTypes untyped conversion lookups are consumed anywhere.
    bool HasValueTypesConsumer =
        hasFunctionMatching(M, "value_type", "try_convert") ||
        hasFunctionMatching(M, "value_type", "convert_to") ||
        hasFunctionMatching(M, "value_type", "try_cast") ||
        hasFunctionMatching(M, "value_type", "display_value") ||
        hasFunctionMatching(M, "value_type", "parse_value");

    bool DoTrimValueTypes =
        (TrimValueTypesMode == "force") ||
        (TrimValueTypesMode == "auto" && !HasValueTypesConsumer);

    if (DoTrimValueTypes) {
      Constant *NullPtr = ConstantPointerNull::get(PointerType::getUnqual(M.getContext()));
      for (GlobalVariable &GV : M.globals()) {
        if (!GV.hasInitializer() || !isTypeInfoGlobal(GV))
          continue;
        Constant *Orig = GV.getInitializer();
        unsigned Count = 0;
        Constant *Updated =
            replaceMatchingPtrsInConstant(Orig, "register_object", NullPtr, Count);
        if (Count > 0) {
          GV.setInitializer(Updated);
          HandleRegSlotsNulled += Count;
          Changed = true;
        }
      }
    }

    // 3. Dead PropertyRoutes::route_unregister / StyledCodec::unregister trimming:
    //    `MetadataTable<T>::unregister` is only reachable via `unregister_by_module`,
    //    which no standalone application calls (docs/binary-size.md §5.5).
    //    Matches both legacy and Rust `v0` mangling via `symbolMatches`.
    if (TrimDeadUnregister && !hasFunctionMatching(M, "unregister_by_module")) {
      for (Function &F : M) {
        if (F.isDeclaration() || !F.getReturnType()->isVoidTy())
          continue;
        bool IsUnregister =
            symbolMatches(F.getName(), "StyledCodec", "::unregister") ||
            symbolMatches(F.getName(), "StyledCodec", "10unregister") ||
            symbolMatches(F.getName(), "PropertyRoutes", "route_unregister");
        if (IsUnregister) {
          F.deleteBody();
          BasicBlock *Entry = BasicBlock::Create(M.getContext(), "entry", &F);
          IRBuilder<>(Entry).CreateRetVoid();
          ++UnregisterSlotsCut;
          Changed = true;
        }
      }
    }

    if (PrintSizeStats) {
      errs() << "[ferroui-oop-trim] markup_consumer=" << HasMarkupConsumer
             << " valuetypes_consumer=" << HasValueTypesConsumer
             << " | nulled_markup_slots=" << MarkupSlotsNulled
             << " cut_register_markup=" << RegisterMarkupCallsCut
             << " nulled_handle_reg=" << HandleRegSlotsNulled
             << " cut_unregister_routes=" << UnregisterSlotsCut << "\n";
    }
    return Changed ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};

// ---------------------------------------------------------------------------
// Pass 2b: Whole-Program FerroUI VTable VFE + Devirtualization (`ferroui-vfe-wpd`)
// ---------------------------------------------------------------------------

static bool isFerroVTableGlobal(const GlobalVariable &GV) {
  if (!GV.hasInitializer() || !GV.isConstant() || !GV.hasLocalLinkage())
    return false;
  if (!isa<ConstantStruct>(GV.getInitializer()) &&
      !isa<ConstantArray>(GV.getInitializer()))
    return false;
  StringRef Raw = GV.getName();
  if (Raw.contains("VTABLE") || Raw.contains("VTable") || Raw.contains("vtable"))
    return true;
  std::string Dem = demangleSymbol(Raw);
  StringRef D(Dem);
  return D.contains("::VTABLE") || D.contains("VTable");
}

static bool isNoOpVoidFunction(const Function *F) {
  if (!F || F->isDeclaration() || !F->getReturnType()->isVoidTy())
    return false;
  if (F->size() != 1)
    return false;
  const BasicBlock &BB = F->getEntryBlock();
  for (const Instruction &I : BB) {
    if (isa<ReturnInst>(&I))
      return true;
    if (!I.isDebugOrPseudoInst())
      return false;
  }
  return false;
}

static void collectVTableSlots(Constant *C, const DataLayout &DL,
                               uint64_t BaseOffset,
                               DenseMap<uint64_t, SmallVector<Function *, 4>> &SlotTargets,
                               bool &AllPtrLeaves) {
  if (auto *CS = dyn_cast<ConstantStruct>(C)) {
    const StructLayout *SL = DL.getStructLayout(CS->getType());
    for (unsigned i = 0, E = CS->getNumOperands(); i < E; ++i) {
      collectVTableSlots(CS->getOperand(i), DL,
                         BaseOffset + SL->getElementOffset(i), SlotTargets,
                         AllPtrLeaves);
    }
    return;
  }
  if (auto *CA = dyn_cast<ConstantArray>(C)) {
    uint64_t ElemSize = DL.getTypeAllocSize(CA->getType()->getElementType());
    for (unsigned i = 0, E = CA->getNumOperands(); i < E; ++i) {
      collectVTableSlots(CA->getOperand(i), DL, BaseOffset + i * ElemSize,
                         SlotTargets, AllPtrLeaves);
    }
    return;
  }
  if (auto *F = dyn_cast<Function>(C->stripPointerCasts())) {
    SlotTargets[BaseOffset].push_back(F);
    return;
  }
  if (isa<ConstantPointerNull>(C)) {
    SlotTargets[BaseOffset]; // record slot existence
    return;
  }
  // Sub-table pointers (e.g. cold VTable pointer) or other pointer constants are allowed
  // without breaking VTable slot collection; non-pointer scalars are ignored for slot calls.
  if (!C->getType()->isPointerTy()) {
    AllPtrLeaves = false;
  }
}

static Constant *nullDeadSlotsInConstant(Constant *C, const DataLayout &DL,
                                         uint64_t BaseOffset,
                                         const DenseSet<uint64_t> &DeadOffsets,
                                         Constant *NullPtr,
                                         unsigned &NulledCount) {
  if (auto *CS = dyn_cast<ConstantStruct>(C)) {
    const StructLayout *SL = DL.getStructLayout(CS->getType());
    SmallVector<Constant *, 16> Elems;
    bool Changed = false;
    for (unsigned i = 0, E = CS->getNumOperands(); i < E; ++i) {
      Constant *Op = CS->getOperand(i);
      Constant *NewOp = nullDeadSlotsInConstant(
          Op, DL, BaseOffset + SL->getElementOffset(i), DeadOffsets, NullPtr,
          NulledCount);
      Changed |= (NewOp != Op);
      Elems.push_back(NewOp);
    }
    return Changed ? ConstantStruct::get(CS->getType(), Elems) : C;
  }
  if (auto *CA = dyn_cast<ConstantArray>(C)) {
    uint64_t ElemSize = DL.getTypeAllocSize(CA->getType()->getElementType());
    SmallVector<Constant *, 16> Elems;
    bool Changed = false;
    for (unsigned i = 0, E = CA->getNumOperands(); i < E; ++i) {
      Constant *Op = CA->getOperand(i);
      Constant *NewOp = nullDeadSlotsInConstant(
          Op, DL, BaseOffset + i * ElemSize, DeadOffsets, NullPtr, NulledCount);
      Changed |= (NewOp != Op);
      Elems.push_back(NewOp);
    }
    return Changed ? ConstantArray::get(CA->getType(), Elems) : C;
  }
  if (DeadOffsets.contains(BaseOffset) &&
      isa<Function>(C->stripPointerCasts())) {
    ++NulledCount;
    return NullPtr;
  }
  return C;
}

/// Checks if a pointer value is loaded at a known constant byte offset from a VTable root
/// (either a direct VTable global or a loaded VTable pointer from a known VTable family).
static bool traceConstantByteOffset(const Value *V, const DataLayout &DL,
                                    const Value *&Root, int64_t &ByteOffset) {
  ByteOffset = 0;
  const Value *Cur = V;
  for (unsigned Depth = 0; Depth < 8; ++Depth) {
    if (auto *GEP = dyn_cast<GEPOperator>(Cur)) {
      APInt Off(DL.getIndexSizeInBits(GEP->getPointerAddressSpace()), 0);
      if (!GEP->accumulateConstantOffset(DL, Off))
        return false;
      ByteOffset += Off.getSExtValue();
      Cur = GEP->getPointerOperand();
      continue;
    }
    if (auto *BC = dyn_cast<BitCastOperator>(Cur)) {
      Cur = BC->getOperand(0);
      continue;
    }
    break;
  }
  Root = Cur;
  return true;
}

struct FerroVfeWpdPass : public PassInfoMixin<FerroVfeWpdPass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    const DataLayout &DL = M.getDataLayout();
    SmallVector<GlobalVariable *, 64> VTables;
    DenseSet<const GlobalVariable *> VTableSet;
    DenseMap<uint64_t, SmallVector<Function *, 4>> SlotTargets;

    for (GlobalVariable &GV : M.globals()) {
      if (!isFerroVTableGlobal(GV))
        continue;
      VTables.push_back(&GV);
      VTableSet.insert(&GV);
      bool AllPtr = true;
      collectVTableSlots(GV.getInitializer(), DL, 0, SlotTargets, AllPtr);
    }

    if (VTables.empty())
      return PreservedAnalyses::all();

    // Track every pointer SSA value that may hold a VTable address (direct VTable globals,
    // selects/PHIs of VTables, or loads from memory locations that received a VTable store).
    DenseSet<const Value *> VTablePtrs;
    DenseSet<const Value *> VTableSlotAddrs;
    for (GlobalVariable *GV : VTables)
      VTablePtrs.insert(GV);

    // Track offsets read from any VTable pointer and detect any opaque escape (e.g. passed
    // to an external function or dynamically indexed GEP) that makes VFE unsafe.
    DenseSet<uint64_t> LiveOffsets;
    DenseSet<uint64_t> NonCallLiveOffsets;
    bool OpaqueVTableEscape = false;
    SmallVector<std::pair<CallBase *, uint64_t>, 32> VirtualCalls;

    // Seed: identify loads that may read a VTable pointer stored into an object header or
    // global, and walk direct uses of VTable globals.
    auto checkUseOfVTableRoot = [&](const Value *VRoot) {
      for (const User *U : VRoot->users()) {
        if (auto *GEP = dyn_cast<GEPOperator>(U)) {
          const Value *Root = nullptr;
          int64_t Off = 0;
          if (!traceConstantByteOffset(GEP, DL, Root, Off) || Off < 0) {
            OpaqueVTableEscape = true;
            continue;
          }
          for (const User *GU : GEP->users()) {
            if (auto *LI = dyn_cast<LoadInst>(GU)) {
              uint64_t UOff = static_cast<uint64_t>(Off);
              LiveOffsets.insert(UOff);
              for (const User *LU : LI->users()) {
                if (auto *CB = dyn_cast<CallBase>(LU)) {
                  if (CB->getCalledOperand() == LI) {
                    VirtualCalls.push_back({const_cast<CallBase *>(CB), UOff});
                    continue;
                  }
                }
                NonCallLiveOffsets.insert(UOff);
              }
            } else {
              OpaqueVTableEscape = true;
            }
          }
        } else if (auto *LI = dyn_cast<LoadInst>(U)) {
          LiveOffsets.insert(0);
          for (const User *LU : LI->users()) {
            if (auto *CB = dyn_cast<CallBase>(LU)) {
              if (CB->getCalledOperand() == LI) {
                VirtualCalls.push_back({const_cast<CallBase *>(CB), 0});
                continue;
              }
            }
            NonCallLiveOffsets.insert(0);
          }
        } else if (auto *SI = dyn_cast<StoreInst>(U)) {
          if (SI->getValueOperand() == VRoot) {
            // VTable pointer stored into an object/slot: check all loads from that pointer
            // or mark conservatively if it escapes beyond local analysis.
            if (auto *AI = dyn_cast<AllocaInst>(SI->getPointerOperand())) {
              VTableSlotAddrs.insert(AI);
            } else {
              OpaqueVTableEscape = true;
            }
          }
        } else if (isa<Constant>(U)) {
          // Reference from another constant (e.g. StaticType::TYPE, ConstantStruct, or parent
          // VTable embedding a cold sub-table): conservatively mark as escaping because loads
          // through the enclosing aggregate are not traced here.
          if (isa<ConstantAggregate>(U) || isa<ConstantExpr>(U)) {
            OpaqueVTableEscape = true;
          } else if (auto *ParentGV = dyn_cast<GlobalVariable>(U)) {
            if (!ParentGV->hasLocalLinkage())
              OpaqueVTableEscape = true;
          } else {
            OpaqueVTableEscape = true;
          }
        } else if (auto *Sel = dyn_cast<SelectInst>(U)) {
          if (Sel->getTrueValue() == VRoot || Sel->getFalseValue() == VRoot)
            VTablePtrs.insert(Sel);
        } else if (auto *PN = dyn_cast<PHINode>(U)) {
          VTablePtrs.insert(PN);
        } else {
          OpaqueVTableEscape = true;
        }
      }
    };

    // Fixed-point over VTablePtrs (including selects/PHIs and local alloca reloads).
    SmallVector<const Value *, 64> Worklist(VTablePtrs.begin(), VTablePtrs.end());
    DenseSet<const Value *> Visited;
    while (!Worklist.empty()) {
      const Value *V = Worklist.pop_back_val();
      if (!Visited.insert(V).second)
        continue;
      size_t PrevSize = VTablePtrs.size();
      checkUseOfVTableRoot(V);
      for (const Value *SlotAddr : VTableSlotAddrs) {
        for (const User *SU : SlotAddr->users()) {
          if (auto *LI = dyn_cast<LoadInst>(SU)) {
            if (VTablePtrs.insert(LI).second)
              Worklist.push_back(LI);
          }
        }
      }
      if (VTablePtrs.size() != PrevSize) {
        for (const Value *NP : VTablePtrs) {
          if (!Visited.contains(NP))
            Worklist.push_back(NP);
        }
      }
    }

    bool Changed = false;
    unsigned NoOpCallsElided = 0;
    unsigned DevirtCalls = 0;
    unsigned DeadSlotsNulled = 0;

    // 1. WPD: devirtualize calls whose slot has 1 unique non-null target (or all no-ops)
    //    when no opaque escape could synthesize an unknown VTable at that slot.
    if (!OpaqueVTableEscape) {
      SmallVector<CallBase *, 16> CallsToErase;
      for (auto &[CB, Off] : VirtualCalls) {
        auto It = SlotTargets.find(Off);
        if (It == SlotTargets.end() || It->second.empty())
          continue;
        DenseSet<Function *> Unique;
        bool AllNoOp = true;
        for (Function *Target : It->second) {
          Unique.insert(Target);
          if (!isNoOpVoidFunction(Target))
            AllNoOp = false;
        }
        if (AllNoOp && CB->getType()->isVoidTy() && isa<CallInst>(CB)) {
          CallsToErase.push_back(CB);
          ++NoOpCallsElided;
          Changed = true;
          continue;
        }
        if (Unique.size() == 1) {
          Function *OnlyTarget = *Unique.begin();
          if (OnlyTarget->getFunctionType() == CB->getFunctionType() &&
              OnlyTarget->getCallingConv() == CB->getCallingConv()) {
            CB->setCalledFunction(OnlyTarget);
            ++DevirtCalls;
            Changed = true;
          }
        }
      }
      for (CallBase *CB : CallsToErase)
        CB->eraseFromParent();

      // Recompute live offsets after devirtualization/noop elision while ALWAYS preserving
      // slots observed by non-call reads (e.g. function-pointer identity comparisons).
      if (Changed) {
        LiveOffsets = NonCallLiveOffsets;
        for (auto &[CB, Off] : VirtualCalls) {
          if (std::find(CallsToErase.begin(), CallsToErase.end(), CB) != CallsToErase.end())
            continue;
          if (!CB->getCalledFunction())
            LiveOffsets.insert(Off);
        }
      }

      // 2. VFE: null every VTable function slot that has zero live reads anywhere.
      DenseSet<uint64_t> DeadOffsets;
      for (auto &KV : SlotTargets) {
        if (!LiveOffsets.contains(KV.first))
          DeadOffsets.insert(KV.first);
      }
      if (!DeadOffsets.empty()) {
        Constant *NullPtr = ConstantPointerNull::get(PointerType::getUnqual(M.getContext()));
        for (GlobalVariable *GV : VTables) {
          unsigned Count = 0;
          Constant *Updated = nullDeadSlotsInConstant(
              GV->getInitializer(), DL, 0, DeadOffsets, NullPtr, Count);
          if (Count > 0) {
            GV->setInitializer(Updated);
            DeadSlotsNulled += Count;
            Changed = true;
          }
        }
      }
    }

    if (PrintSizeStats) {
      errs() << "[ferroui-vfe-wpd] vtables=" << VTables.size()
             << " opaque_escape=" << OpaqueVTableEscape
             << " | dead_slots_nulled=" << DeadSlotsNulled
             << " noop_calls_elided=" << NoOpCallsElided
             << " devirt_calls=" << DevirtCalls << "\n";
    }
    return Changed ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};

// ---------------------------------------------------------------------------
// Pass 2c: PC-Relative 32-bit VTable Lowering (`ferroui-relative-vtables`)
// ---------------------------------------------------------------------------

struct FerroRelativeVTablePass : public PassInfoMixin<FerroRelativeVTablePass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    // PC-relative 32-bit VTables rely on ELF PC-relative relocations and small/medium code
    // model (<= +-2 GiB displacement); skip Mach-O (ARM64e PAC / Mach-O relocs) and COFF.
    Triple TT(M.getTargetTriple());
    if (!TT.isOSBinFormatELF())
      return PreservedAnalyses::all();
    if (auto CM = M.getCodeModel(); CM && *CM == CodeModel::Large)
      return PreservedAnalyses::all();

    const DataLayout &DL = M.getDataLayout();
    LLVMContext &Ctx = M.getContext();
    Type *I32Ty = Type::getInt32Ty(Ctx);
    Type *I64Ty = Type::getInt64Ty(Ctx);
    uint64_t PtrSize = DL.getPointerSize();
    if (PtrSize != 8)
      return PreservedAnalyses::all();

    auto isEligibleSlot = [](Constant *Op) -> bool {
      if (isa<ConstantPointerNull>(Op))
        return true;
      auto *Fn = dyn_cast<Function>(Op->stripPointerCasts());
      return Fn && Fn->isDSOLocal() && !Fn->isDeclaration();
    };

    SmallVector<GlobalVariable *, 32> Candidates;
    for (GlobalVariable &GV : M.globals()) {
      if (!isFerroVTableGlobal(GV))
        continue;
      if (GV.hasSection() || GV.isExternallyInitialized() || !GV.isDSOLocal())
        continue;
      auto *Init = GV.getInitializer();
      // Only lower flat constant structs/arrays of dso_local function/null slots.
      SmallVector<Constant *, 32> Slots;
      bool FlatPtrTable = true;
      if (auto *CS = dyn_cast<ConstantStruct>(Init)) {
        const StructLayout *SL = DL.getStructLayout(CS->getType());
        if (SL->getSizeInBytes() != CS->getNumOperands() * PtrSize)
          FlatPtrTable = false;
        for (unsigned i = 0, E = CS->getNumOperands(); i < E && FlatPtrTable; ++i) {
          Constant *Op = CS->getOperand(i);
          if (SL->getElementOffset(i) != i * PtrSize || !Op->getType()->isPointerTy())
            FlatPtrTable = false;
          else if (!isEligibleSlot(Op))
            FlatPtrTable = false;
          else
            Slots.push_back(Op);
        }
      } else if (auto *CA = dyn_cast<ConstantArray>(Init)) {
        if (!CA->getType()->getElementType()->isPointerTy())
          FlatPtrTable = false;
        for (unsigned i = 0, E = CA->getNumOperands(); i < E && FlatPtrTable; ++i) {
          Constant *Op = CA->getOperand(i);
          if (!isEligibleSlot(Op))
            FlatPtrTable = false;
          else
            Slots.push_back(Op);
        }
      } else {
        FlatPtrTable = false;
      }
      if (!FlatPtrTable || Slots.size() < 2)
        continue;

      // Verify every user of GV is a constant-offset GEP -> non-volatile ptr load, or a
      // direct non-volatile ptr load at offset 0 (no escaping pointer stores/casts).
      bool SafeUsers = !GV.use_empty();
      for (const User *U : GV.users()) {
        if (auto *LI = dyn_cast<LoadInst>(U)) {
          if (LI->isVolatile() || !LI->getType()->isPointerTy()) {
            SafeUsers = false;
            break;
          }
        } else if (auto *GEP = dyn_cast<GEPOperator>(U)) {
          const Value *Root = nullptr;
          int64_t Off = 0;
          if (!traceConstantByteOffset(GEP, DL, Root, Off) || Root != &GV ||
              Off < 0 || (static_cast<uint64_t>(Off) % PtrSize) != 0 ||
              (static_cast<uint64_t>(Off) / PtrSize) >= Slots.size()) {
            SafeUsers = false;
            break;
          }
          for (const User *GU : GEP->users()) {
            auto *LI = dyn_cast<LoadInst>(GU);
            if (!LI || LI->isVolatile() || !LI->getType()->isPointerTy()) {
              SafeUsers = false;
              break;
            }
          }
          if (!SafeUsers)
            break;
        } else {
          SafeUsers = false;
          break;
        }
      }
      if (SafeUsers)
        Candidates.push_back(&GV);
    }

    unsigned TablesLowered = 0;
    unsigned SlotsLowered = 0;

    for (GlobalVariable *GV : Candidates) {
      SmallVector<Constant *, 32> Slots;
      if (auto *CS = dyn_cast<ConstantStruct>(GV->getInitializer())) {
        for (unsigned i = 0, E = CS->getNumOperands(); i < E; ++i)
          Slots.push_back(CS->getOperand(i));
      } else {
        auto *CA = cast<ConstantArray>(GV->getInitializer());
        for (unsigned i = 0, E = CA->getNumOperands(); i < E; ++i)
          Slots.push_back(CA->getOperand(i));
      }

      ArrayType *RelArrTy = ArrayType::get(I32Ty, Slots.size());
      GlobalVariable *RelGV = new GlobalVariable(
          M, RelArrTy, /*isConstant=*/true, GlobalValue::InternalLinkage,
          /*Initializer=*/nullptr, GV->getName() + ".relvt");
      RelGV->setUnnamedAddr(GlobalValue::UnnamedAddr::Global);
      RelGV->setAlignment(Align(4));

      Constant *BaseI64 = ConstantExpr::getPtrToInt(RelGV, I64Ty);
      SmallVector<Constant *, 32> RelEntries;
      RelEntries.reserve(Slots.size());
      for (Constant *Slot : Slots) {
        if (isa<ConstantPointerNull>(Slot)) {
          RelEntries.push_back(ConstantInt::get(I32Ty, 0));
        } else {
          Constant *TargetI64 = ConstantExpr::getPtrToInt(Slot, I64Ty);
          Constant *DiffI64 = ConstantExpr::getSub(TargetI64, BaseI64);
          RelEntries.push_back(ConstantExpr::getTrunc(DiffI64, I32Ty));
        }
      }
      RelGV->setInitializer(ConstantArray::get(RelArrTy, RelEntries));

      Function *LoadRelFn = Intrinsic::getOrInsertDeclaration(
          &M, Intrinsic::load_relative, {I32Ty});
      auto rewriteLoad = [&](LoadInst *LI, uint64_t SlotIdx) {
        IRBuilder<> B(LI);
        Value *Idx[] = {ConstantInt::get(I64Ty, 0), ConstantInt::get(I64Ty, SlotIdx)};
        Value *ElemPtr = B.CreateInBoundsGEP(RelArrTy, RelGV, Idx, "relvt.slot");
        LoadInst *RelOff = B.CreateLoad(I32Ty, ElemPtr, "relvt.off");
        RelOff->setAlignment(Align(4));
        Value *ByteOffset = ConstantInt::get(I32Ty, static_cast<uint32_t>(SlotIdx * 4));
        Value *TargetPtr = B.CreateCall(LoadRelFn, {RelGV, ByteOffset}, "relvt.fn");
        Value *IsNull = B.CreateICmpEQ(RelOff, ConstantInt::get(I32Ty, 0), "relvt.isnull");
        Value *Resolved = B.CreateSelect(
            IsNull, ConstantPointerNull::get(cast<PointerType>(LI->getType())),
            TargetPtr, "relvt.resolved");
        LI->replaceAllUsesWith(Resolved);
        LI->eraseFromParent();
      };

      SmallVector<User *, 16> Users(GV->users().begin(), GV->users().end());
      for (User *U : Users) {
        if (auto *LI = dyn_cast<LoadInst>(U)) {
          rewriteLoad(LI, 0);
        } else if (auto *GEP = dyn_cast<GEPOperator>(U)) {
          const Value *Root = nullptr;
          int64_t Off = 0;
          traceConstantByteOffset(GEP, DL, Root, Off);
          uint64_t SlotIdx = static_cast<uint64_t>(Off) / PtrSize;
          SmallVector<User *, 8> GUsers(GEP->users().begin(), GEP->users().end());
          for (User *GU : GUsers) {
            rewriteLoad(cast<LoadInst>(GU), SlotIdx);
          }
          if (auto *GEPI = dyn_cast<Instruction>(GEP)) {
            if (GEPI->use_empty())
              GEPI->eraseFromParent();
          }
        }
      }

      if (GV->use_empty())
        GV->eraseFromParent();
      ++TablesLowered;
      SlotsLowered += static_cast<unsigned>(Slots.size());
    }

    if (PrintSizeStats && TablesLowered > 0) {
      errs() << "[ferroui-relative-vtables] lowered " << TablesLowered
             << " VTables (" << SlotsLowered << " ptr->i32 slots, ~"
             << (SlotsLowered * 4) << " B table + " << (SlotsLowered * 24)
             << " B .rela.dyn saved)\n";
    }
    return TablesLowered > 0 ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};

// ---------------------------------------------------------------------------
// Pass 3: PGO Cold Function MinSize/Cold Marking (#2236)
// ---------------------------------------------------------------------------

struct FerroPgoColdOptPass : public PassInfoMixin<FerroPgoColdOptPass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    if (!PgoColdMinSize)
      return PreservedAnalyses::all();

    unsigned ColdMarked = 0;
    unsigned HotPreserved = 0;
    for (Function &F : M) {
      if (F.isDeclaration())
        continue;
      auto EC = F.getEntryCount();
      if (!EC)
        continue;
      if (EC->getCount() > 0) {
        ++HotPreserved;
        continue;
      }
      if (!F.hasLocalLinkage())
        continue;
      if (F.hasFnAttribute(Attribute::AlwaysInline) ||
          F.hasFnAttribute(Attribute::OptimizeNone) ||
          F.hasFnAttribute(Attribute::Naked))
        continue;

      F.removeFnAttr(Attribute::InlineHint);
      F.addFnAttr(Attribute::MinSize);
      F.addFnAttr(Attribute::Cold);
      ++ColdMarked;
    }

    if (PrintSizeStats && (ColdMarked > 0 || HotPreserved > 0)) {
      errs() << "[ferroui-pgo-cold-opt] marked " << ColdMarked
             << " cold local functions minsize+cold (hot_preserved="
             << HotPreserved << ")\n";
    }
    return ColdMarked > 0 ? PreservedAnalyses::none() : PreservedAnalyses::all();
  }
};

// ---------------------------------------------------------------------------
// Pass 4: Exact Post-Pass Startup/Hot Symbol Order-File Emission (#2236)
// ---------------------------------------------------------------------------

struct FerroEmitOrderFilePass : public PassInfoMixin<FerroEmitOrderFilePass> {
  PreservedAnalyses run(Module &M, ModuleAnalysisManager &) {
    if (EmitOrderFile.empty())
      return PreservedAnalyses::all();

    std::string Prefix = OrderSymbolPrefix;
    if (Prefix == "auto") {
      Triple T(M.getTargetTriple());
      Prefix = T.isOSBinFormatMachO() ? "_" : "";
    }

    std::vector<std::pair<uint64_t, std::string>> HotFuncs;
    for (const Function &F : M) {
      if (F.isDeclaration() || F.getName().empty())
        continue;
      auto EC = F.getEntryCount();
      if (!EC || EC->getCount() == 0)
        continue;
      HotFuncs.emplace_back(EC->getCount(), F.getName().str());
    }

    std::sort(HotFuncs.begin(), HotFuncs.end(),
              [](const auto &A, const auto &B) {
                if (A.first != B.first)
                  return A.first > B.first;
                return A.second < B.second;
              });

    std::error_code EC;
    raw_fd_ostream OS(EmitOrderFile, EC, sys::fs::OF_Text);
    if (EC) {
      errs() << "[ferroui-emit-order] failed to open '" << EmitOrderFile
             << "': " << EC.message() << "\n";
      return PreservedAnalyses::all();
    }
    for (const auto &Entry : HotFuncs) {
      OS << Prefix << Entry.second << "\n";
    }
    OS.flush();

    if (PrintSizeStats) {
      errs() << "[ferroui-emit-order] wrote " << HotFuncs.size()
             << " hot symbols (prefix='" << Prefix << "') to "
             << EmitOrderFile << "\n";
    }
    return PreservedAnalyses::all();
  }
};

static void addFerroSizePipeline(ModulePassManager &MPM) {
  MPM.addPass(FerroOopRootTrimPass());
  if (EnableVfeWpdInPipeline) {
    MPM.addPass(FerroVfeWpdPass());
  }
  MPM.addPass(GlobalDCEPass());
  MPM.addPass(FerroPgoColdOptPass());
  MPM.addPass(FerroMergeSimilarFunctionsPass());
  if (EnableRelativeVTablesInPipeline) {
    MPM.addPass(FerroRelativeVTablePass());
  }
  MPM.addPass(GlobalDCEPass());
  MPM.addPass(StripDeadPrototypesPass());
  MPM.addPass(FerroEmitOrderFilePass());
}

} // namespace

extern "C" LLVM_ATTRIBUTE_WEAK ::llvm::PassPluginLibraryInfo
llvmGetPassPluginInfo() {
  return {
      LLVM_PLUGIN_API_VERSION,
      "FerroUISizePass",
      LLVM_VERSION_STRING,
      [](PassBuilder &PB) {
        PB.registerPipelineParsingCallback(
            [](StringRef Name, ModulePassManager &MPM,
               ArrayRef<PassBuilder::PipelineElement>) {
              if (Name == "ferroui-merge-similar") {
                MPM.addPass(FerroMergeSimilarFunctionsPass());
                return true;
              }
              if (Name == "ferroui-oop-trim") {
                MPM.addPass(FerroOopRootTrimPass());
                return true;
              }
              if (Name == "ferroui-vfe-wpd") {
                MPM.addPass(FerroVfeWpdPass());
                return true;
              }
              if (Name == "ferroui-relative-vtables") {
                MPM.addPass(FerroRelativeVTablePass());
                return true;
              }
              if (Name == "ferroui-pgo-cold-opt") {
                MPM.addPass(FerroPgoColdOptPass());
                return true;
              }
              if (Name == "ferroui-emit-order") {
                MPM.addPass(FerroEmitOrderFilePass());
                return true;
              }
              if (Name == "ferroui-size-pipeline") {
                addFerroSizePipeline(MPM);
                return true;
              }
              return false;
            });
        // Also hook into rustc's LTO end when loaded via `-Z llvm-plugins`.
#if LLVM_VERSION_MAJOR >= 20
        PB.registerOptimizerLastEPCallback(
            [](ModulePassManager &MPM, OptimizationLevel Level, ThinOrFullLTOPhase Phase) {
              if (Phase == ThinOrFullLTOPhase::FullLTOPostLink ||
                  (Phase == ThinOrFullLTOPhase::None && Level.isOptimizingForSize())) {
                addFerroSizePipeline(MPM);
              }
            });
#else
        PB.registerOptimizerLastEPCallback(
            [](ModulePassManager &MPM, OptimizationLevel Level) {
              if (Level.isOptimizingForSize()) {
                addFerroSizePipeline(MPM);
              }
            });
#endif
      }};
}
