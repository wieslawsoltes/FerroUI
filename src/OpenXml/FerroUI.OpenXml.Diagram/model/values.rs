//! The simple types of the vocabulary (ECMA-376 Part 1, 21.4.7).

use ferroui_drawingml::xml::named_enum;

named_enum! {
    /// What a point of the data is (`ST_PtType`).
    pub enum PointKind {
        /// A box with a text.
        Node = "node",
        /// A node that helps its parent, beside the others.
        Assistant = "asst",
        /// The root of the data.
        Document = "doc",
        /// A piece of the layout that shows other points.
        Presentation = "pres",
        /// The way from a parent to its child.
        ParentTransition = "parTrans",
        /// The way from a child to the next one.
        SiblingTransition = "sibTrans",
    }
}

named_enum! {
    /// What a connection of the data means (`ST_CxnType`).
    pub enum ConnectionKind {
        /// From a parent to its child.
        ParentOf = "parOf",
        /// From a point to the presentation point that shows it.
        PresentationOf = "presOf",
        /// From a presentation point to one inside it.
        PresentationParentOf = "presParOf",
        Unknown = "unknownRelationship",
    }
}

named_enum! {
    /// How a layout node places what is in it (`ST_AlgorithmType`).
    pub enum AlgorithmKind {
        Composite = "composite",
        Connector = "conn",
        Cycle = "cycle",
        HierarchyChild = "hierChild",
        HierarchyRoot = "hierRoot",
        Pyramid = "pyra",
        Linear = "lin",
        Space = "sp",
        Text = "tx",
        Snake = "snake",
    }
}

named_enum! {
    /// A direction to walk in the data (`ST_AxisType`).
    pub enum AxisKind {
        Itself = "self",
        Child = "ch",
        Descendant = "des",
        DescendantOrSelf = "desOrSelf",
        Parent = "par",
        Ancestor = "ancst",
        AncestorOrSelf = "ancstOrSelf",
        FollowingSibling = "followSib",
        PrecedingSibling = "precedSib",
        Following = "follow",
        Preceding = "preced",
        Root = "root",
        None = "none",
    }
}

named_enum! {
    /// Which points of an axis count (`ST_ElementType`).
    pub enum ElementKind {
        All = "all",
        Document = "doc",
        /// The nodes, assistants among them.
        Node = "node",
        /// The nodes that are not assistants.
        Normal = "norm",
        NotNormal = "nonNorm",
        Assistant = "asst",
        NotAssistant = "nonAsst",
        ParentTransition = "parTrans",
        Presentation = "pres",
        SiblingTransition = "sibTrans",
    }
}

named_enum! {
    /// Where the layout nodes of a constraint are (`ST_ConstraintRelationship`).
    pub enum Relationship { Itself = "self", Child = "ch", Descendant = "des" }
}

named_enum! {
    /// How a constraint compares (`ST_BoolOperator`).
    pub enum ConstraintOperator { None = "none", Equal = "equ", AtLeast = "gte", AtMost = "lte" }
}

impl ConstraintOperator {
    /// Whether the constraint gives a measure, and is not a limit for it.
    pub fn is_plain(self) -> bool {
        matches!(self, Self::None | Self::Equal)
    }
}

named_enum! {
    /// What a condition asks for (`ST_FunctionType`).
    pub enum Function {
        Count = "cnt",
        Position = "pos",
        ReversePosition = "revPos",
        PositionEven = "posEven",
        PositionOdd = "posOdd",
        Variable = "var",
        Depth = "depth",
        MaximumDepth = "maxDepth",
    }
}

named_enum! {
    /// How a condition compares (`ST_FunctionOperator`).
    pub enum ConditionOperator {
        Equal = "equ",
        NotEqual = "neq",
        Greater = "gt",
        Less = "lt",
        AtLeast = "gte",
        AtMost = "lte",
    }
}

named_enum! {
    /// The variable that [`Function::Variable`] asks for (`ST_FunctionArgument`).
    pub enum VariableKind {
        None = "none",
        OrganizationChart = "orgChart",
        ChildMaximum = "chMax",
        ChildPreference = "chPref",
        BulletEnabled = "bulEnabled",
        Direction = "dir",
        HierarchyBranch = "hierBranch",
        AnimateOne = "animOne",
        AnimationLevel = "animLvl",
        ResizeHandles = "resizeHandles",
    }
}

named_enum! {
    /// How an organization chart hangs the children of a node (`ST_HierBranchStyle`).
    pub enum HierarchyBranch {
        Left = "l",
        Right = "r",
        /// On both sides.
        Hanging = "hang",
        Standard = "std",
        /// As the layout has it.
        Initial = "init",
    }
}

named_enum! {
    /// Which of the children of a layout node is on top (`ST_ChildOrderType`).
    pub enum ChildOrder {
        /// The last one: the first one is at the bottom.
        Bottom = "b",
        /// The first one.
        Top = "t",
    }
}

named_enum! {
    /// A measure of a layout node (`ST_ConstraintType`).
    pub enum ConstraintKind {
        None = "none",
        AlignmentOffset = "alignOff",
        BeginMargin = "begMarg",
        BendDistance = "bendDist",
        BeginPadding = "begPad",
        Bottom = "b",
        BottomMargin = "bMarg",
        BottomOffset = "bOff",
        CenterX = "ctrX",
        CenterXOffset = "ctrXOff",
        CenterY = "ctrY",
        CenterYOffset = "ctrYOff",
        ConnectionDistance = "connDist",
        Diameter = "diam",
        EndMargin = "endMarg",
        EndPadding = "endPad",
        Height = "h",
        ArrowheadHeight = "hArH",
        HeightOffset = "hOff",
        Left = "l",
        LeftMargin = "lMarg",
        LeftOffset = "lOff",
        Right = "r",
        RightMargin = "rMarg",
        RightOffset = "rOff",
        PrimaryFontSize = "primFontSz",
        PyramidAccentRatio = "pyraAcctRatio",
        SecondaryFontSize = "secFontSz",
        SiblingSpacing = "sibSp",
        SecondarySiblingSpacing = "secSibSp",
        Spacing = "sp",
        StemThickness = "stemThick",
        Top = "t",
        TopMargin = "tMarg",
        TopOffset = "tOff",
        UserA = "userA",
        UserB = "userB",
        UserC = "userC",
        UserD = "userD",
        UserE = "userE",
        UserF = "userF",
        UserG = "userG",
        UserH = "userH",
        UserI = "userI",
        UserJ = "userJ",
        UserK = "userK",
        UserL = "userL",
        UserM = "userM",
        UserN = "userN",
        UserO = "userO",
        UserP = "userP",
        UserQ = "userQ",
        UserR = "userR",
        UserS = "userS",
        UserT = "userT",
        UserU = "userU",
        UserV = "userV",
        UserW = "userW",
        UserX = "userX",
        UserY = "userY",
        UserZ = "userZ",
        Width = "w",
        ArrowheadWidth = "wArH",
        WidthOffset = "wOff",
    }
}

named_enum! {
    /// A setting of an algorithm (`ST_ParameterId`).
    pub enum ParameterKind {
        HorizontalAlignment = "horzAlign",
        VerticalAlignment = "vertAlign",
        ChildDirection = "chDir",
        ChildAlignment = "chAlign",
        SecondaryChildAlignment = "secChAlign",
        LinearDirection = "linDir",
        SecondaryLinearDirection = "secLinDir",
        StartElement = "stElem",
        BendPoint = "bendPt",
        ConnectionRoute = "connRout",
        BeginStyle = "begSty",
        EndStyle = "endSty",
        Dimension = "dim",
        RotationPath = "rotPath",
        CenterShapeMapping = "ctrShpMap",
        NodeHorizontalAlignment = "nodeHorzAlign",
        NodeVerticalAlignment = "nodeVertAlign",
        Fallback = "fallback",
        TextDirection = "txDir",
        PyramidAccentPosition = "pyraAcctPos",
        PyramidAccentTextMargin = "pyraAcctTxMar",
        TextBlockDirection = "txBlDir",
        TextAnchorHorizontal = "txAnchorHorz",
        TextAnchorVertical = "txAnchorVert",
        TextAnchorHorizontalWithChildren = "txAnchorHorzCh",
        TextAnchorVerticalWithChildren = "txAnchorVertCh",
        ParentTextAlignment = "parTxLTRAlign",
        ParentTextRightToLeftAlignment = "parTxRTLAlign",
        ShapeTextAlignment = "shpTxLTRAlignCh",
        ShapeTextRightToLeftAlignment = "shpTxRTLAlignCh",
        AutoTextRotation = "autoTxRot",
        GrowDirection = "grDir",
        FlowDirection = "flowDir",
        ContinueDirection = "contDir",
        Breakpoint = "bkpt",
        Offset = "off",
        HierarchyAlignment = "hierAlign",
        BreakpointFixedValue = "bkPtFixedVal",
        StartBulletLevel = "stBulletLvl",
        StartAngle = "stAng",
        SpanAngle = "spanAng",
        AspectRatio = "ar",
        LineSpacingParent = "lnSpPar",
        LineSpacingChildren = "lnSpCh",
        ParagraphSpacingParent = "lnSpAfParP",
        ParagraphSpacingChildren = "lnSpAfChP",
        RouteShortestDistance = "rtShortDist",
        TextAlignment = "alignTx",
        PyramidLevelNode = "pyraLvlNode",
        PyramidAccentBackgroundNode = "pyraAcctBkgdNode",
        PyramidAccentTextNode = "pyraAcctTxNode",
        SourceNode = "srcNode",
        DestinationNode = "dstNode",
        BeginPoints = "begPts",
        EndPoints = "endPts",
    }
}

named_enum! {
    /// How the colors of a list go over the shapes (`ST_ClrAppMethod`).
    pub enum ColorMethod {
        /// From the first to the last, with the colors between them.
        Span = "span",
        /// Back and forth.
        Cycle = "cycle",
        /// One after the other, and again from the first.
        Repeat = "repeat",
    }
}

named_enum! {
    /// The way around the hues between two colors (`ST_HueDir`).
    pub enum HueDirection { Clockwise = "cw", Counterclockwise = "ccw" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_drawingml::xml::Named;
    use ferroui_openxml::schema::Schema;
    use ferroui_openxml::Ns;

    /// The names of an enumeration are those of the schema.
    fn check<T: Named>(path: &[&str], attribute: &str) {
        let mut at = Schema::get().root(Ns::DGM, path[0]).unwrap();
        for name in &path[1..] {
            at = at
                .child(Ns::DGM, name)
                .unwrap_or_else(|| panic!("{path:?}"));
        }
        let values = at
            .values(attribute)
            .unwrap_or_else(|| panic!("{path:?} {attribute}"));
        let mut known: Vec<&str> = T::NAMES.iter().map(|(_, name)| *name).collect();
        let mut wanted: Vec<&str> = values.iter().map(|value| &**value).collect();
        known.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(known, wanted, "{path:?} {attribute}");
    }

    #[test]
    fn the_names_are_those_of_the_schema() {
        let node = ["layoutDef", "layoutNode"];
        let at = |rest: &[&'static str]| [&node[..], rest].concat();
        check::<PointKind>(&["dataModel", "ptLst", "pt"], "type");
        check::<ConnectionKind>(&["dataModel", "cxnLst", "cxn"], "type");
        check::<AlgorithmKind>(&at(&["alg"]), "type");
        check::<ParameterKind>(&at(&["alg", "param"]), "type");
        check::<ConstraintKind>(&at(&["constrLst", "constr"]), "type");
        check::<Relationship>(&at(&["constrLst", "constr"]), "for");
        check::<ConstraintOperator>(&at(&["constrLst", "constr"]), "op");
        check::<Function>(&at(&["choose", "if"]), "func");
        check::<ConditionOperator>(&at(&["choose", "if"]), "op");
        check::<HierarchyBranch>(&at(&["varLst", "hierBranch"]), "val");
        check::<ChildOrder>(&node, "chOrder");
        check::<ColorMethod>(&["colorsDef", "styleLbl", "fillClrLst"], "meth");
        check::<HueDirection>(&["colorsDef", "styleLbl", "fillClrLst"], "hueDir");
    }
}
