//! Suite 4: Collections, Virtualized Lists, Grids, Trees, LiveCharts, and MapControl.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    ctx.run_case("collections", "listbox_add_select_and_scroll", |c| {
        c.navigate("ListBox")?;
        c.step("Click Add and Select Random Item", |s| {
            let _ = s
                .find(by::type_name("Button").and(by::text("Add")))
                .click()?;
            let _ = s
                .find(by::type_name("Button").and(by::contains("Select Random")))
                .click()?;
            Ok(())
        })?;
        c.step("Scroll ListBox with mouse wheel", |s| {
            let lb = s.find(by::type_name("ListBox")).resolve()?;
            s.mouse()
                .wheel_at(lb.bounds.center(), 0.0, -240.0)
                .wheel_at(lb.bounds.center(), 0.0, 120.0)
                .perform()?;
            Ok(())
        })?;
        c.capture_and_verify(Some("30_listbox"), "ListBox interaction", 5)?;
        Ok(())
    });

    ctx.run_case("collections", "treeview_add_and_expand", |c| {
        c.navigate("TreeView")?;
        c.step("Add node and select random in TreeView", |s| {
            let _ = s
                .find(by::type_name("Button").and(by::text("Add")))
                .click()?;
            let _ = s
                .find(by::type_name("Button").and(by::contains("Select Random")))
                .click()?;
            if let Some(item) = s.find(by::type_name("TreeViewItem")).try_first()? {
                let _ = s.mouse().click_at(item.bounds.center().x, item.bounds.center().y).perform();
            }
            Ok(())
        })?;
        c.capture_and_verify(Some("31_treeview"), "TreeView interaction", 5)?;
        Ok(())
    });

    ctx.run_case("collections", "listview_gridview_repeater_table_treedatagrid", |c| {
        for page in [
            "ListView",
            "GridView",
            "ItemsRepeater",
            "TableView",
            "TreeDataGrid",
            "Carousel",
            "PagerControl",
            "PipsPager",
            "RefreshContainer",
            "SwipeControl",
            "SemanticZoom",
        ] {
            c.navigate(page)?;
            c.step(&format!("Scroll & interact on {page}"), |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let center = PointF::new(w.bounds.width * 0.6, w.bounds.height * 0.55);
                    let _ = s.mouse().wheel_at(center, 0.0, -180.0).perform();
                }
                Ok(())
            })?;
            let save = if page == "TreeDataGrid" {
                Some("32_treedatagrid")
            } else {
                None
            };
            c.capture_and_verify(save, page, 4)?;
        }
        c.record_video_frame("Collections & TreeDataGrid", 300);
        Ok(())
    });

    ctx.run_case("collections", "livecharts_and_mapcontrol", |c| {
        for page in [
            "CartesianChart",
            "PieChart",
            "PolarChart",
            "SankeyChart",
            "TreemapChart",
            "GeoMap",
            "MapControl",
        ] {
            c.navigate(page)?;
            c.step(&format!("Hover/pan over {page}"), |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let from = PointF::new(w.bounds.width * 0.55, w.bounds.height * 0.5);
                    let to = PointF::new(w.bounds.width * 0.65, w.bounds.height * 0.52);
                    let _ = s.mouse().move_to(from.x, from.y).move_to(to.x, to.y).perform();
                }
                Ok(())
            })?;
            let save = match page {
                "CartesianChart" => Some("33_cartesian_chart"),
                "GeoMap" => Some("34_geomap"),
                _ => None,
            };
            c.capture_and_verify(save, page, 5)?;
            if page == "CartesianChart" || page == "GeoMap" {
                c.record_video_frame(format!("DataViz: {page}"), 350);
            }
        }
        Ok(())
    });
}
