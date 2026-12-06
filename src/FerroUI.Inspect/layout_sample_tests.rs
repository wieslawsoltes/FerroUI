use super::*;

#[test]
fn layout_sample_reads_measured_boxes_source_and_the_winning_value_together() {
    run(|| {
        let (window, button, _, mut tester) = fixture();
        tester.permissions = Permissions::default();
        let window_id = tester.node_id(&window);
        let node_id = tester.node_id(&button);
        let args = json!({"node_id": node_id, "window_id": window_id});
        button.set_width(92.0);
        button.set_margin(Thickness::uniform(4.0));
        button.set_padding(Thickness::uniform(6.0));
        let animated = button
            .set_value_with_priority(
                Layoutable::width_property(),
                108.0,
                BindingPriority::Animation,
            )
            .unwrap();
        let boxed: BoxedValue = Rc::new(button.clone());
        XamlSourceInfo::set_xaml_source_info(
            &boxed,
            Some(XamlSourceInfo::new(4, 6, Some("/source/View.xaml")).with_source_revision(43)),
        );
        window.capture_rendered_frame();

        let report = tester.execute("get_layout_sample", &args).unwrap();
        assert_eq!(report["window_id"], window_id);
        assert_eq!(report["node_id"], node_id);
        assert_eq!(report["type"], "Button");
        assert_eq!(report["source"]["revision"], "000000000000002b");
        assert_eq!(
            report["source"],
            tester
                .execute("get_source", &json!({"node_id": node_id}))
                .unwrap()
        );
        let sample: LayoutSample = serde_json::from_value(report["sample"].clone()).unwrap();
        assert_eq!(sample.viewport.width, window.bounds().width);
        assert_eq!(sample.viewport.height, window.bounds().height);
        assert_eq!(sample.border.width, 108.0);
        assert_eq!(sample.margin.width, sample.border.width + 8.0);
        assert_eq!(sample.content.width, sample.padding.width - 12.0);
        assert!(sample.visible);

        let width = sample
            .properties
            .iter()
            .find(|row| row.name == "Width")
            .unwrap();
        assert_eq!(width.value, "108");
        let origin = width.origin.as_ref().unwrap();
        assert_eq!(origin.kind, "animation");
        assert_eq!(origin.priority, "Animation");
        assert!(!origin.binding);

        animated.dispose();
        window.capture_rendered_frame();
        let current = tester.execute("get_layout_sample", &args).unwrap();
        let current: LayoutSample = serde_json::from_value(current["sample"].clone()).unwrap();
        assert_eq!(current.border.width, 92.0);
        let width = current
            .properties
            .iter()
            .find(|row| row.name == "Width")
            .unwrap();
        assert_eq!(width.value, "92");
        assert_eq!(width.origin.as_ref().unwrap().kind, "local");
        window.close();
    });
}

#[test]
fn layout_sample_rejects_foreign_or_retired_objects_and_unsettled_layout() {
    run(|| {
        let (window, button, text, mut tester) = fixture();
        let window_id = tester.node_id(&window);
        let node_id = tester.node_id(&button);
        let other = Window::new();
        other.show();
        tester.inspector.register_root(&other);
        let other_id = tester.node_id(&other);
        let sample = |tester: &mut Tester, node_id: NodeId, window_id: NodeId| {
            tester.execute(
                "get_layout_sample",
                &json!({"node_id": node_id, "window_id": window_id}),
            )
        };
        assert!(
            sample(&mut tester, node_id, other_id)
                .unwrap_err()
                .contains("outside")
        );
        assert!(Inspector::layout_sample(&button.clone().upcast(), &text.upcast()).is_err());
        let retired_id = {
            let detached = Border::new();
            tester.node_id(&detached)
        };
        assert!(
            sample(&mut tester, retired_id, window_id)
                .unwrap_err()
                .contains("expired")
        );
        assert!(validate("get_layout_sample", &json!({"node_id": node_id})).is_err());
        button.set_width(97.0);
        assert!(
            sample(&mut tester, node_id, window_id)
                .unwrap_err()
                .contains("current native layout")
        );
        window.capture_rendered_frame();
        assert!(sample(&mut tester, node_id, window_id).is_ok());
        window.close();
        assert!(
            sample(&mut tester, node_id, window_id)
                .unwrap_err()
                .contains("live window")
        );
        other.close();
    });
}
