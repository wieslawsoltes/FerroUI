//! The preset shapes as they are offered to choose from: in groups, with names for people.

use super::PresetShape;

/// A group of preset shapes of a gallery.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShapeCategory {
    Rectangles,
    BasicShapes,
    BlockArrows,
    EquationShapes,
    Flowchart,
    StarsAndBanners,
    Callouts,
    ActionButtons,
}

use ShapeCategory as C;

/// The shapes of each group in the order they are shown, by the name of the schema. Lines are not
/// here: they are connectors, which are drawn from a point to another one.
const SHAPES: [(ShapeCategory, &[(&str, &str)]); 8] = [
    (
        C::Rectangles,
        &[
            ("rect", "Rectangle"),
            ("roundRect", "Rectangle: Rounded Corners"),
            ("snip1Rect", "Rectangle: Single Corner Snipped"),
            ("snip2SameRect", "Rectangle: Top Corners Snipped"),
            ("snip2DiagRect", "Rectangle: Diagonal Corners Snipped"),
            ("snipRoundRect", "Rectangle: Top Corners, One Rounded and One Snipped"),
            ("round1Rect", "Rectangle: Single Corner Rounded"),
            ("round2SameRect", "Rectangle: Top Corners Rounded"),
            ("round2DiagRect", "Rectangle: Diagonal Corners Rounded"),
        ],
    ),
    (
        C::BasicShapes,
        &[
            ("ellipse", "Oval"),
            ("triangle", "Isosceles Triangle"),
            ("rtTriangle", "Right Triangle"),
            ("parallelogram", "Parallelogram"),
            ("trapezoid", "Trapezoid"),
            ("nonIsoscelesTrapezoid", "Trapezoid: Unequal Sides"),
            ("diamond", "Diamond"),
            ("pentagon", "Regular Pentagon"),
            ("hexagon", "Hexagon"),
            ("heptagon", "Heptagon"),
            ("octagon", "Octagon"),
            ("decagon", "Decagon"),
            ("dodecagon", "Dodecagon"),
            ("pie", "Partial Circle"),
            ("pieWedge", "Quarter Circle"),
            ("chord", "Chord"),
            ("teardrop", "Teardrop"),
            ("frame", "Frame"),
            ("halfFrame", "Half Frame"),
            ("corner", "L-Shape"),
            ("diagStripe", "Diagonal Stripe"),
            ("plus", "Cross"),
            ("plaque", "Plaque"),
            ("can", "Cylinder"),
            ("cube", "Cube"),
            ("bevel", "Rectangle: Beveled"),
            ("donut", "Circle: Hollow"),
            ("noSmoking", "\"Not Allowed\" Symbol"),
            ("blockArc", "Block Arc"),
            ("foldedCorner", "Rectangle: Folded Corner"),
            ("smileyFace", "Smiley Face"),
            ("heart", "Heart"),
            ("lightningBolt", "Lightning Bolt"),
            ("sun", "Sun"),
            ("moon", "Moon"),
            ("cloud", "Cloud"),
            ("gear6", "Gear: 6 Teeth"),
            ("gear9", "Gear: 9 Teeth"),
            ("funnel", "Funnel"),
            ("arc", "Arc"),
            ("bracketPair", "Double Bracket"),
            ("bracePair", "Double Brace"),
            ("leftBracket", "Left Bracket"),
            ("rightBracket", "Right Bracket"),
            ("leftBrace", "Left Brace"),
            ("rightBrace", "Right Brace"),
            ("cornerTabs", "Corner Tabs: Triangular"),
            ("squareTabs", "Corner Tabs: Square"),
            ("plaqueTabs", "Corner Tabs: Round"),
            ("chartPlus", "Plus in a Square"),
            ("chartStar", "Star in a Square"),
            ("chartX", "Cross in a Square"),
        ],
    ),
    (
        C::BlockArrows,
        &[
            ("rightArrow", "Arrow: Right"),
            ("leftArrow", "Arrow: Left"),
            ("upArrow", "Arrow: Up"),
            ("downArrow", "Arrow: Down"),
            ("leftRightArrow", "Arrow: Left-Right"),
            ("upDownArrow", "Arrow: Up-Down"),
            ("quadArrow", "Arrow: Quad"),
            ("leftRightUpArrow", "Arrow: Left-Right-Up"),
            ("bentArrow", "Arrow: Bent"),
            ("uturnArrow", "Arrow: U-Turn"),
            ("leftUpArrow", "Arrow: Left-Up"),
            ("bentUpArrow", "Arrow: Bent-Up"),
            ("curvedRightArrow", "Arrow: Curved Right"),
            ("curvedLeftArrow", "Arrow: Curved Left"),
            ("curvedUpArrow", "Arrow: Curved Up"),
            ("curvedDownArrow", "Arrow: Curved Down"),
            ("stripedRightArrow", "Arrow: Striped Right"),
            ("notchedRightArrow", "Arrow: Notched Right"),
            ("homePlate", "Arrow: Pentagon"),
            ("chevron", "Arrow: Chevron"),
            ("rightArrowCallout", "Callout: Right Arrow"),
            ("downArrowCallout", "Callout: Down Arrow"),
            ("leftArrowCallout", "Callout: Left Arrow"),
            ("upArrowCallout", "Callout: Up Arrow"),
            ("leftRightArrowCallout", "Callout: Left-Right Arrow"),
            ("upDownArrowCallout", "Callout: Up-Down Arrow"),
            ("quadArrowCallout", "Callout: Quad Arrow"),
            ("circularArrow", "Arrow: Circular"),
            ("leftCircularArrow", "Arrow: Circular Left"),
            ("leftRightCircularArrow", "Arrow: Circular Left-Right"),
            ("swooshArrow", "Arrow: Swoosh"),
        ],
    ),
    (
        C::EquationShapes,
        &[
            ("mathPlus", "Plus Sign"),
            ("mathMinus", "Minus Sign"),
            ("mathMultiply", "Multiplication Sign"),
            ("mathDivide", "Division Sign"),
            ("mathEqual", "Equals"),
            ("mathNotEqual", "Not Equal"),
        ],
    ),
    (
        C::Flowchart,
        &[
            ("flowChartProcess", "Flowchart: Process"),
            ("flowChartAlternateProcess", "Flowchart: Alternate Process"),
            ("flowChartDecision", "Flowchart: Decision"),
            ("flowChartInputOutput", "Flowchart: Data"),
            ("flowChartPredefinedProcess", "Flowchart: Predefined Process"),
            ("flowChartInternalStorage", "Flowchart: Internal Storage"),
            ("flowChartDocument", "Flowchart: Document"),
            ("flowChartMultidocument", "Flowchart: Multidocument"),
            ("flowChartTerminator", "Flowchart: Terminator"),
            ("flowChartPreparation", "Flowchart: Preparation"),
            ("flowChartManualInput", "Flowchart: Manual Input"),
            ("flowChartManualOperation", "Flowchart: Manual Operation"),
            ("flowChartConnector", "Flowchart: Connector"),
            ("flowChartOffpageConnector", "Flowchart: Off-page Connector"),
            ("flowChartPunchedCard", "Flowchart: Card"),
            ("flowChartPunchedTape", "Flowchart: Punched Tape"),
            ("flowChartSummingJunction", "Flowchart: Summing Junction"),
            ("flowChartOr", "Flowchart: Or"),
            ("flowChartCollate", "Flowchart: Collate"),
            ("flowChartSort", "Flowchart: Sort"),
            ("flowChartExtract", "Flowchart: Extract"),
            ("flowChartMerge", "Flowchart: Merge"),
            ("flowChartOnlineStorage", "Flowchart: Stored Data"),
            ("flowChartOfflineStorage", "Flowchart: Offline Storage"),
            ("flowChartDelay", "Flowchart: Delay"),
            ("flowChartMagneticTape", "Flowchart: Sequential Access Storage"),
            ("flowChartMagneticDisk", "Flowchart: Magnetic Disk"),
            ("flowChartMagneticDrum", "Flowchart: Direct Access Storage"),
            ("flowChartDisplay", "Flowchart: Display"),
        ],
    ),
    (
        C::StarsAndBanners,
        &[
            ("irregularSeal1", "Explosion: 8 Points"),
            ("irregularSeal2", "Explosion: 14 Points"),
            ("star4", "Star: 4 Points"),
            ("star5", "Star: 5 Points"),
            ("star6", "Star: 6 Points"),
            ("star7", "Star: 7 Points"),
            ("star8", "Star: 8 Points"),
            ("star10", "Star: 10 Points"),
            ("star12", "Star: 12 Points"),
            ("star16", "Star: 16 Points"),
            ("star24", "Star: 24 Points"),
            ("star32", "Star: 32 Points"),
            ("ribbon2", "Ribbon: Tilted Up"),
            ("ribbon", "Ribbon: Tilted Down"),
            ("ellipseRibbon2", "Ribbon: Curved and Tilted Up"),
            ("ellipseRibbon", "Ribbon: Curved and Tilted Down"),
            ("leftRightRibbon", "Ribbon: Arrows at Both Ends"),
            ("verticalScroll", "Scroll: Vertical"),
            ("horizontalScroll", "Scroll: Horizontal"),
            ("wave", "Wave"),
            ("doubleWave", "Double Wave"),
        ],
    ),
    (
        C::Callouts,
        &[
            ("wedgeRectCallout", "Speech Bubble: Rectangle"),
            ("wedgeRoundRectCallout", "Speech Bubble: Rectangle with Corners Rounded"),
            ("wedgeEllipseCallout", "Speech Bubble: Oval"),
            ("cloudCallout", "Thought Bubble: Cloud"),
            ("borderCallout1", "Callout: Line"),
            ("borderCallout2", "Callout: Bent Line"),
            ("borderCallout3", "Callout: Double Bent Line"),
            ("accentCallout1", "Callout: Line with Accent Bar"),
            ("accentCallout2", "Callout: Bent Line with Accent Bar"),
            ("accentCallout3", "Callout: Double Bent Line with Accent Bar"),
            ("callout1", "Callout: Line with No Border"),
            ("callout2", "Callout: Bent Line with No Border"),
            ("callout3", "Callout: Double Bent Line with No Border"),
            ("accentBorderCallout1", "Callout: Line with Border and Accent Bar"),
            ("accentBorderCallout2", "Callout: Bent Line with Border and Accent Bar"),
            ("accentBorderCallout3", "Callout: Double Bent Line with Border and Accent Bar"),
        ],
    ),
    (
        C::ActionButtons,
        &[
            ("actionButtonBackPrevious", "Action Button: Go Back or Previous"),
            ("actionButtonForwardNext", "Action Button: Go Forward or Next"),
            ("actionButtonBeginning", "Action Button: Go to Beginning"),
            ("actionButtonEnd", "Action Button: Go to End"),
            ("actionButtonHome", "Action Button: Go Home"),
            ("actionButtonInformation", "Action Button: Get Information"),
            ("actionButtonReturn", "Action Button: Return"),
            ("actionButtonMovie", "Action Button: Video"),
            ("actionButtonDocument", "Action Button: Document"),
            ("actionButtonSound", "Action Button: Sound"),
            ("actionButtonHelp", "Action Button: Help"),
            ("actionButtonBlank", "Action Button: Blank"),
        ],
    ),
];

impl ShapeCategory {
    /// The groups in the order they are shown.
    pub fn all() -> impl ExactSizeIterator<Item = Self> {
        SHAPES.iter().map(|(category, _)| *category)
    }

    /// The name of the group for people.
    pub fn label(self) -> &'static str {
        match self {
            C::Rectangles => "Rectangles",
            C::BasicShapes => "Basic Shapes",
            C::BlockArrows => "Block Arrows",
            C::EquationShapes => "Equation Shapes",
            C::Flowchart => "Flowchart",
            C::StarsAndBanners => "Stars and Banners",
            C::Callouts => "Callouts",
            C::ActionButtons => "Action Buttons",
        }
    }

    /// The shapes of the group in the order they are shown.
    pub fn shapes(self) -> impl Iterator<Item = PresetShape> {
        let shapes = SHAPES.iter().find(|(category, _)| *category == self).map_or(&[][..], |(_, shapes)| shapes);
        shapes.iter().filter_map(|(name, _)| PresetShape::from_name(name))
    }
}

impl PresetShape {
    /// The name of the shape for people, such as “Oval”. That of a line is its name in the schema.
    pub fn label(self) -> &'static str {
        let name = self.name();
        SHAPES.iter().flat_map(|(_, shapes)| *shapes).find(|(known, _)| *known == name).map_or(name, |(_, label)| label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_shape_but_the_lines_is_in_one_group() {
        let shown: Vec<PresetShape> = ShapeCategory::all().flat_map(ShapeCategory::shapes).collect();
        let listed: usize = SHAPES.iter().map(|(_, shapes)| shapes.len()).sum();
        assert_eq!(shown.len(), listed, "a name is not a preset shape");
        assert_eq!(shown.iter().collect::<HashSet<_>>().len(), listed, "a shape is twice in the gallery");
        let missing: Vec<_> =
            PresetShape::all().filter(|shape| !shape.is_connector() && !shown.contains(shape)).collect();
        assert_eq!(missing, []);
    }
}
