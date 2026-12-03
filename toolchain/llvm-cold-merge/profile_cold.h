#ifndef FERROUI_PROFILE_COLD_H
#define FERROUI_PROFILE_COLD_H

#include "llvm/Analysis/BlockFrequencyInfo.h"
#include "llvm/Analysis/ProfileSummaryInfo.h"
#include "llvm/IR/Attributes.h"
#include "llvm/IR/Function.h"

inline bool isProfiledCold(llvm::Function &F, const llvm::ProfileSummaryInfo &Summary,
                           llvm::FunctionAnalysisManager &FAM) {
  // A cold entry alone is insufficient when a function contains a hot loop.
  return !F.hasFnAttribute(llvm::Attribute::NoIPA) &&
         Summary.isFunctionEntryCold(&F) &&
         Summary.isFunctionColdInCallGraph(&F, FAM.getResult<llvm::BlockFrequencyAnalysis>(F));
}

#endif
