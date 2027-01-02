/-!
  # FerroUI.DrawingML: the names of preset shapes

  The tables of `geometry/preset_names.rs`, which `from_name` in `geometry/preset.rs` searches by
  halves. That finds a name only in a table that is in order.
-/

namespace FerroLean.Src.OpenXml.FerroUIDrawingML.PresetNames

def shapes : List String := [
  "accentBorderCallout1", "accentBorderCallout2", "accentBorderCallout3", "accentCallout1", "accentCallout2",
  "accentCallout3", "actionButtonBackPrevious", "actionButtonBeginning", "actionButtonBlank",
  "actionButtonDocument", "actionButtonEnd", "actionButtonForwardNext", "actionButtonHelp", "actionButtonHome",
  "actionButtonInformation", "actionButtonMovie", "actionButtonReturn", "actionButtonSound", "arc", "bentArrow",
  "bentConnector2", "bentConnector3", "bentConnector4", "bentConnector5", "bentUpArrow", "bevel", "blockArc",
  "borderCallout1", "borderCallout2", "borderCallout3", "bracePair", "bracketPair", "callout1", "callout2",
  "callout3", "can", "chartPlus", "chartStar", "chartX", "chevron", "chord", "circularArrow", "cloud",
  "cloudCallout", "corner", "cornerTabs", "cube", "curvedConnector2", "curvedConnector3", "curvedConnector4",
  "curvedConnector5", "curvedDownArrow", "curvedLeftArrow", "curvedRightArrow", "curvedUpArrow", "decagon",
  "diagStripe", "diamond", "dodecagon", "donut", "doubleWave", "downArrow", "downArrowCallout", "ellipse",
  "ellipseRibbon", "ellipseRibbon2", "flowChartAlternateProcess", "flowChartCollate", "flowChartConnector",
  "flowChartDecision", "flowChartDelay", "flowChartDisplay", "flowChartDocument", "flowChartExtract",
  "flowChartInputOutput", "flowChartInternalStorage", "flowChartMagneticDisk", "flowChartMagneticDrum",
  "flowChartMagneticTape", "flowChartManualInput", "flowChartManualOperation", "flowChartMerge",
  "flowChartMultidocument", "flowChartOfflineStorage", "flowChartOffpageConnector", "flowChartOnlineStorage",
  "flowChartOr", "flowChartPredefinedProcess", "flowChartPreparation", "flowChartProcess",
  "flowChartPunchedCard", "flowChartPunchedTape", "flowChartSort", "flowChartSummingJunction",
  "flowChartTerminator", "foldedCorner", "frame", "funnel", "gear6", "gear9", "halfFrame", "heart", "heptagon",
  "hexagon", "homePlate", "horizontalScroll", "irregularSeal1", "irregularSeal2", "leftArrow",
  "leftArrowCallout", "leftBrace", "leftBracket", "leftCircularArrow", "leftRightArrow",
  "leftRightArrowCallout", "leftRightCircularArrow", "leftRightRibbon", "leftRightUpArrow", "leftUpArrow",
  "lightningBolt", "line", "lineInv", "mathDivide", "mathEqual", "mathMinus", "mathMultiply", "mathNotEqual",
  "mathPlus", "moon", "noSmoking", "nonIsoscelesTrapezoid", "notchedRightArrow", "octagon", "parallelogram",
  "pentagon", "pie", "pieWedge", "plaque", "plaqueTabs", "plus", "quadArrow", "quadArrowCallout", "rect",
  "ribbon", "ribbon2", "rightArrow", "rightArrowCallout", "rightBrace", "rightBracket", "round1Rect",
  "round2DiagRect", "round2SameRect", "roundRect", "rtTriangle", "smileyFace", "snip1Rect", "snip2DiagRect",
  "snip2SameRect", "snipRoundRect", "squareTabs", "star10", "star12", "star16", "star24", "star32", "star4",
  "star5", "star6", "star7", "star8", "straightConnector1", "stripedRightArrow", "sun", "swooshArrow",
  "teardrop", "trapezoid", "triangle", "upArrow", "upArrowCallout", "upDownArrow", "upDownArrowCallout",
  "uturnArrow", "verticalScroll", "wave", "wedgeEllipseCallout", "wedgeRectCallout", "wedgeRoundRectCallout"]

def warps : List String := [
  "textArchDown", "textArchDownPour", "textArchUp", "textArchUpPour", "textButton", "textButtonPour",
  "textCanDown", "textCanUp", "textCascadeDown", "textCascadeUp", "textChevron", "textChevronInverted",
  "textCircle", "textCirclePour", "textCurveDown", "textCurveUp", "textDeflate", "textDeflateBottom",
  "textDeflateInflate", "textDeflateInflateDeflate", "textDeflateTop", "textDoubleWave1", "textFadeDown",
  "textFadeLeft", "textFadeRight", "textFadeUp", "textInflate", "textInflateBottom", "textInflateTop",
  "textPlain", "textRingInside", "textRingOutside", "textSlantDown", "textSlantUp", "textStop", "textTriangle",
  "textTriangleInverted", "textWave1", "textWave2", "textWave4"]

/-- Each name is less than the next one. -/
def isInOrder (names : List String) : Bool := (names.zip (names.drop 1)).all fun (a, b) => decide (a < b)

set_option maxRecDepth 20000 in
/-- `geometry/preset_names.rs`: both tables are in order, and no name is there twice. -/
theorem drawing_preset_names_are_in_order : isInOrder shapes = true ∧ isInOrder warps = true := by
  decide

set_option maxRecDepth 20000 in
/-- `geometry/preset.rs`: a preset is a number of eight bits, which is enough for all of them. -/
theorem drawing_presets_fit_their_number : shapes.length = 187 ∧ warps.length = 40 ∧
    shapes.length ≤ 256 ∧ warps.length ≤ 256 := by
  decide

end FerroLean.Src.OpenXml.FerroUIDrawingML.PresetNames
