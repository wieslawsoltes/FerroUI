//! Live chart controls using FerroUI's property, input and drawing services: the Cartesian and
//! pie charts (L2), the polar chart (L4), the Sankey and treemap charts (L4b), the geographic map
//! (L4c), the OHLC series, date and time axes and angular gauge visuals (L5), and the heat legend
//! (#624) of the LiveCharts2 port (docs/porting/livecharts2.md); see NOTICE.md for the source
//! attribution.

pub use ferroui_livecharts as core;

mod axis;
mod chart;
mod chart_automation_peer;
mod chart_classes;
mod chart_point;
mod chart_properties;
mod chart_series;
mod collections;
mod decorations;
mod enums;
mod gauges;
mod geo_models;
mod identity;
mod legends;
mod node_models;
mod register_types;
pub mod renderer;
pub mod scene_transition;
mod series_classes;
mod tooltip_motion;
mod visual_elements;
#[cfg(test)]
mod animation_tests;

pub use axis::{LiveAxis, LiveDateTimeAxis, TimeSpanAxis};
pub use chart::{LiveChart, ChartPointerEventArgs};
pub use chart_automation_peer::ChartAutomationPeer;
pub use chart_classes::*;
pub use chart_point::ChartPoint;
pub use chart_series::ChartSeries;
pub use collections::{
    Axes, ChartPoints, LiveChartSeriesCollection, ChartVisualElements, GeoMarkers, HeatLands,
    SankeyLinks, SankeyNodes, TreemapNodes,
};
pub use enums::{ChartKind, LegendPosition, MapInteractionMode, TooltipPosition, ZoomAndPanMode};
pub use ferroui_livecharts::{
    AxisPosition, BrushSpace, ChartEasing, ChartPointFormatter, DataLabelsPosition, DrawnMap,
    EasingFunctions, FindingStrategy,
    GeoLand, GeoTooltipFormatter, GeoTooltipValue, Labeler, Labelers, MapProjection, MapViewport,
    Maps, NodeTooltipFormatter, NodeTooltipPoint, PolarLabelsPosition, PolarScale, RadialAlignment,
    SankeyLabelPosition, SankeyLayoutKind, SeriesKind, ZoomDirection,
};
pub use gauges::{GaugeGenerator, GaugeItem};
pub use geo_models::{GeoMarker, HeatLand};
pub use legends::{ChartLegend, HeatLegend};
pub use node_models::{SankeyLink, SankeyNode, TreemapNode};
pub use register_types::{register_types, ASSEMBLY};
pub use series_classes::*;
pub use visual_elements::{AngularTicksVisual, ChartVisualElement, NeedleVisual};
